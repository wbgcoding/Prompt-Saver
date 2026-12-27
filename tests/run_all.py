"""Run every suite listed in the table of tests/README.md and report the result.

The README table is the authority: this runner reads its commands instead of
keeping a second list. Commands that are tools rather than gates are skipped
(see SKIP). Node checks run in parallel, at most half the CPU cores at a time; the Python
suites (several of them start a browser) run one after another. The runner lowers
its own priority class (TEST_PRIORITY=normal keeps it) and starts every child
without a console window, so a run never lags the desktop.

Every row of the table names its group (logic, ui or integration, see GROUPS);
`cargo test --lib` is the Rust half of the logic group and stays its own command.

Usage: python tests/run_all.py [--quick] [--filter text] [--group names]
  --quick   leave out the slow browser walks (smoke, perf, layout)
  --filter  run only commands containing this text
  --group   run only these groups, comma separated (logic, ui, integration)
Exit code 0 only when every command that ran passed.
"""
import argparse
import concurrent.futures
import os
import re
import subprocess
import sys
import time

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))

# Parallel jobs never exceed half the cores, so a run leaves the machine usable.
JOBS = max(1, min(6, (os.cpu_count() or 2) // 2))
NO_WINDOW = getattr(subprocess, "CREATE_NO_WINDOW", 0)
BELOW_NORMAL = 0x00004000


def lower_priority():
    """Below-normal priority for this process; children inherit it. Never raises."""
    if os.name != "nt" or (os.environ.get("TEST_PRIORITY") or "").lower() == "normal":
        return
    try:
        import ctypes
        k = ctypes.WinDLL("kernel32")
        k.GetCurrentProcess.restype = ctypes.c_void_p
        k.SetPriorityClass.argtypes = (ctypes.c_void_p, ctypes.c_uint32)
        k.SetPriorityClass(k.GetCurrentProcess(), BELOW_NORMAL)
    except Exception:  # noqa: BLE001  a priority call never breaks a run
        pass


# Commands in the table that are no pass/fail gate.
SKIP = {
    "python tests/vm/cdp.py list": "VM helper, needs the test VM",
    "python tests/contrast_check.py": "known findings, not part of the suite",
}
SLOW = ("smoke_test.py", "perf_hot_paths.py", "tests/layout/", "expert_rows_test.py",
        "select_picker_test.py", "minor_layout_test.py", "backup_page_test.py")


GROUPS = ("logic", "ui", "integration")


def table_commands(readme=None):
    """(command, group) per table row; a row without a valid group is an error."""
    with open(readme or os.path.join(ROOT, "tests", "README.md"), encoding="utf-8") as fh:
        text = fh.read()
    rows = re.findall(r"^\| `([^`]+)` \| (\w+) \|", text, re.M)
    if not rows:
        sys.exit("tests/README.md: no suite rows found in the table")
    if len(rows) != len(re.findall(r"^\| `", text, re.M)):
        sys.exit("tests/README.md: a table row has no group column")
    seen, out = set(), []
    for c, g in rows:
        if g not in GROUPS + ("none",):
            sys.exit(f"tests/README.md: unknown group '{g}' for {c}")
        if c not in seen:
            seen.add(c)
            out.append((c, g))
    return out


def run(cmd):
    argv = cmd.split()
    if argv[0] == "python":
        argv[0] = sys.executable
    t0 = time.time()
    try:
        p = subprocess.run(argv, cwd=ROOT, capture_output=True, text=True,
                           encoding="utf-8", errors="replace", timeout=1800,
                           env=dict(os.environ, PYTHONIOENCODING="utf-8:replace"),
                           creationflags=NO_WINDOW)
        code, out = p.returncode, (p.stdout + p.stderr)
    except subprocess.TimeoutExpired:
        code, out = 124, "timeout after 1800 s"
    if code == 0 and cmd.startswith("node ") and not out.strip():
        # Node exits 0 without a word when a check waits on something that never settles.
        code, out = 1, "FAIL: ended without a verdict"
    return cmd, code, time.time() - t0, out


def verdict(result):
    """ok, FAIL, or skip for a suite that left out its work (no browser, no release build)."""
    if result[1] != 0:
        return "FAIL"
    return "skip" if re.search(r"^SKIP\b", result[3], re.M) else "ok"


def show(result):
    print(f"{verdict(result):<5}{result[2]:6.1f}s  {result[0]}", flush=True)


def failure_summary(out):
    """The lines of a failed suite worth keeping: every problem line together with the
    probe or case label printed above it ("-- label", "[label]"), so a failure in a long
    walk still names what failed after the output is cut."""
    lines = out.strip().splitlines()
    keep, label = [], None
    for ln in lines:
        if ln.startswith("-- ") or re.match(r"^\s*(ok|FAIL)\s+\[", ln):
            label = ln
        if re.search(r"\b(FAIL|FAILED|Error|problem|no probe result|no measurement)", ln):
            if label and label is not ln and (not keep or keep[-1] != label):
                keep.append(label)
            keep.append(ln)
    if not keep:
        return lines[-25:]
    return keep[-40:] + ["..."] + lines[-10:]


def main():
    # A redirected stream follows the Windows code page, which cannot hold the translated texts.
    for stream in (sys.stdout, sys.stderr):
        stream.reconfigure(encoding="utf-8", errors="replace")
    lower_priority()
    ap = argparse.ArgumentParser()
    ap.add_argument("--quick", action="store_true")
    ap.add_argument("--filter", default="")
    ap.add_argument("--group", default="")
    args = ap.parse_args()

    want = [g for g in args.group.split(",") if g]
    for g in want:
        if g not in GROUPS:
            sys.exit(f"unknown group '{g}', expected one of {', '.join(GROUPS)}")
    group_of = dict(table_commands())
    cmds = [c for c in group_of if c not in SKIP and args.filter in c
            and (not want or group_of[c] in want)]
    if args.quick:
        cmds = [c for c in cmds if not any(s in c for s in SLOW)]
    if not cmds:
        sys.exit("no suite matches this choice")
    node = [c for c in cmds if c.startswith("node ")]
    py = [c for c in cmds if not c.startswith("node ")]

    results = []
    with concurrent.futures.ThreadPoolExecutor(max_workers=JOBS) as pool:
        for r in pool.map(run, node):
            results.append(r)
            show(r)
    for c in py:
        r = run(c)
        results.append(r)
        show(r)

    failed = [r for r in results if r[1] != 0]
    for cmd, code, _, out in failed:
        print(f"\n--- {cmd} (exit {code}) ---")
        print("\n".join(failure_summary(out)))
    slow = sorted(results, key=lambda r: -r[2])[:10]
    print("\nslowest: " + ", ".join(f"{r[0].split('/')[-1]} {r[2]:.0f}s" for r in slow))
    per = ", ".join(f"{g} {n}" for g in GROUPS
                    if (n := sum(1 for r in results if group_of[r[0]] == g)))
    skipped = [r[0] for r in results if verdict(r) == "skip"]
    if skipped:
        print("\nskipped, nothing proven: " + ", ".join(skipped))
    print(f"\n{len(results) - len(failed) - len(skipped)}/{len(results)} passed ({per}), "
          f"{len(skipped)} skipped, {len(SKIP)} not part of the run")
    return 1 if failed else 0


if __name__ == "__main__":
    sys.exit(main())
