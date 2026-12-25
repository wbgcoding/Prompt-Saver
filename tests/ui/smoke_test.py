"""Headless smoke test: boot the real UI with a stubbed Tauri backend.

Catches the class of defect that only shows when the app actually runs:
  * a JS error during startup or while opening a dialog,
  * an element that overflows the window horizontally (layout bug),
  * a control parked outside the window, covered, or crushed to no height,
  * a string that renders as its raw i18n key (missing translation).

It walks the library, the copy history, the tile menu and every expert tab, down
to the smallest window the app itself allows, and once more with the appearance
scales raised. Two extra boots cover the store-sealing warning in both
directions, since it only ever appears during startup. Skips cleanly when no
Chromium browser is installed.

The suites live in the smoke/ folder next to this file: main_walk, side_windows,
video, video_edit, boots, video_expert (video.run_expert), composer, manager_view and findings.

Run:  python tests/ui/smoke_test.py [--only SUITE]... [--jobs N]  (3 suites at a time by default)
Exit: 0 = clean, 1 = problems found.
"""
import argparse
import os
import re
import shutil
import subprocess
import sys
import tempfile
import time
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

from smoke import boots, capture_tools, composer, copy_history, dictation, findings, logic, logic_focus, main_walk, manager_view, pill_update, scenes, side_windows, tile_patch, video, video_edit, voice_boot, whisper
from smoke.harness import REPO, HERE, CHROME_CANDIDATES, install_manifest_recorder

# Run order: the single boots come before the video expert boot, the generated findings last.
SUITES = (
    ("main_walk", main_walk.run),
    ("side_windows", side_windows.run),
    ("video", video.run),
    ("video_edit", video_edit.run),
    ("boots", boots.run),
    ("logic", logic.run),
    ("logic_focus", logic_focus.run),
    ("video_expert", video.run_expert),
    ("composer", composer.run),
    ("manager_view", manager_view.run),
    ("findings", findings.run),
    ("copy_history", copy_history.run),
    ("capture_tools", capture_tools.run),
    ("dictation", dictation.run),
    ("whisper", whisper.run),
    ("voice_boot", voice_boot.run),
    ("pill_update", pill_update.run),
    ("tile_patch", tile_patch.run),
    ("scenes", scenes.run),
)

# Ids reused before probes had to be unique. New probes take a fresh id.
LEGACY_DUP_IDS = {
    "17": 2, "21": 2, "28": 2, "32": 2, "33": 3, "43": 2, "58": 2, "67": 2, "70": 4, "76": 2,
    "79": 2, "81": 2, "108": 2, "125": 2, "171": 2, "181": 2, "188": 2, "230": 8, "275": 2,
    "277": 2, "339": 2, "343": 2, "363": 2, "365": 2, "389": 2, "405": 2, "414": 3, "425": 3,
    "427": 3, "429": 2, "434": 7, "456": 3, "500": 2, "508": 4, "510": 3, "516": 4, "521": 2,
    "677": 2,
}

PROBE_ID_RE = re.compile(r"^\s*// ([0-9]+[A-Za-z]?(?:-[A-Za-z0-9]+)*):", re.M)


def check_probe_ids():
    """A probe block starts with "// <id>:" and an id belongs to one block only.
    Returns the number of ids used more often than allowed."""
    counts = {}
    for f in sorted((HERE / "smoke").rglob("*.py")):
        for m in PROBE_ID_RE.finditer(f.read_text(encoding="utf-8")):
            counts[m.group(1)] = counts.get(m.group(1), 0) + 1
    bad = 0
    for pid, n in sorted(counts.items()):
        if n > LEGACY_DUP_IDS.get(pid, 1):
            print(f"FAIL probe id {pid} used {n} times")
            bad += 1
    return bad


# At most this many browsers at once, whatever --jobs asks for: more would starve the
# machine and make the page timeouts flaky.
MAX_JOBS = 3
# A headless Chrome keeps about four cores busy while a probe runs; a small machine (a
# four-core CI runner) gets one suite at a time, otherwise its probes miss their verdicts.
CORES_PER_JOB = 4


def default_jobs(cores=None):
    return max(1, min(MAX_JOBS, (cores or os.cpu_count() or 1) // CORES_PER_JOB))


PROBLEMS_RE = re.compile(r"^(\d+) problem\(s\)$")
BELOW_NORMAL_PRIORITY = 0x00004000
CREATE_NO_WINDOW = 0x08000000


def run_suite_child(name):
    """One suite in its own process (own temp tree, own browsers), below normal priority and
    hidden. Returns (output lines without the summary line, problem count, seconds)."""
    started = time.monotonic()
    flags = (BELOW_NORMAL_PRIORITY | CREATE_NO_WINDOW) if os.name == "nt" else 0
    proc = subprocess.run(
        [sys.executable, str(Path(__file__).resolve()), "--only", name, "--jobs", "1", "--skip-id-check"],
        capture_output=True, text=True, encoding="utf-8", errors="replace", creationflags=flags)
    lines = proc.stdout.splitlines()
    problems = None
    if lines and (m := PROBLEMS_RE.match(lines[-1])):
        problems = int(m.group(1))
        lines.pop()
    elif lines and lines[-1] == "PASS":
        problems = 0
        lines.pop()
    if problems is None or (problems == 0 and proc.returncode):
        lines.append(f"FAIL: suite {name} ended without a result (exit {proc.returncode})")
        lines.extend(proc.stderr.splitlines()[-5:])
        problems = max(problems or 0, 1)
    return lines, problems, time.monotonic() - started


def run_suites_parallel(names, jobs):
    """Runs the suites on a small pool and prints their output in declared order, so the log
    reads the same however the runs interleaved. Returns the total problem count."""
    failed = 0
    times = []
    with ThreadPoolExecutor(max_workers=jobs) as pool:
        futures = [(name, pool.submit(run_suite_child, name)) for name in names]
        for name, fut in futures:
            lines, problems, secs = fut.result()
            for line in lines:
                print(line)
            failed += problems
            times.append((name, secs))
    if os.environ.get("SMOKE_TIMES"):
        for name, secs in times:
            print(f"time {name}: {secs:.0f}s", file=sys.stderr)
    return failed


def main():
    # A redirected stream follows the Windows code page, which cannot hold the translated texts.
    for stream in (sys.stdout, sys.stderr):
        stream.reconfigure(encoding="utf-8", errors="replace")
    ap = argparse.ArgumentParser(description="Headless smoke test of the real UI.")
    ap.add_argument("--only", action="append", choices=[name for name, _ in SUITES],
                    help="run only this suite (repeatable); default is every suite")
    ap.add_argument("--jobs", type=int, default=default_jobs(),
                    help=f"suites run at once (default one per {CORES_PER_JOB} cores, cap {MAX_JOBS}; "
                         "1 = one after the other in this process)")
    ap.add_argument("--skip-id-check", action="store_true", help=argparse.SUPPRESS)
    args = ap.parse_args()
    only = args.only
    jobs = max(1, min(args.jobs, MAX_JOBS))

    id_problems = 0 if args.skip_id_check else check_probe_ids()
    browser = next((p for p in CHROME_CANDIDATES if Path(p).exists()), None)
    if not browser:
        # CI's runner image always ships Chrome (see ci.yml); a missing browser there
        # means the whole UI-smoke job silently stopped covering anything, which must
        # fail loudly instead of passing green with zero coverage.
        if os.environ.get("CI"):
            print("FAIL: no Chromium browser found on a CI runner")
            return 1
        print("SKIP: no Chromium browser found")
        return 1 if id_problems else 0

    selected = [name for name, _ in SUITES if not only or name in only]
    # The manifest recorder writes one shared file, so a recorded run stays in one process.
    if jobs > 1 and len(selected) > 1 and not os.environ.get("SMOKE_MANIFEST"):
        failed = id_problems + run_suites_parallel(selected, jobs)
        print("PASS" if not failed else f"{failed} problem(s)")
        return 1 if failed else 0

    tmp = Path(tempfile.mkdtemp(prefix="ps-smoke-"))
    install_manifest_recorder(tmp)
    failed = id_problems
    try:
        shutil.copytree(REPO / "ui", tmp / "ui")
        shutil.copy(HERE / "tauri_stub.js", tmp / "ui" / "tauri_stub.js")
        for name, run in SUITES:
            if only and name not in only:
                continue
            failed += run(browser, tmp)
        print("PASS" if not failed else f"{failed} problem(s)")
        return 1 if failed else 0
    finally:
        shutil.rmtree(tmp, ignore_errors=True)


if __name__ == "__main__":
    sys.exit(main())
