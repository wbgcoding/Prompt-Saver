"""Gate for the smoke harness's Chrome call (tests/ui/smoke/harness.py).

A headless start that hangs gets one retry on a fresh profile. When that retry hangs as
well, run_chrome has to hand back an empty dump so the caller counts one "no probe result";
an exception would abort every remaining probe and suite.

Run:  python tests/smoke_harness_check.py
"""
import os
import subprocess
import sys
import tempfile
from pathlib import Path

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
sys.path.insert(0, ROOT)
from tests.ui.smoke import harness  # noqa: E402

problems = []
real_run = subprocess.run


def fake(outputs):
    """subprocess.run stand-in: each call pops the next item, an exception is raised."""
    calls = []

    def run(argv, **kw):
        calls.append(argv)
        item = outputs.pop(0)
        if isinstance(item, Exception):
            raise item
        return subprocess.CompletedProcess(argv, 0, stdout=item, stderr="")
    return run, calls


def chrome(outputs, **kw):
    run, calls = fake(outputs)
    subprocess.run = run
    try:
        return harness.run_chrome("chrome", "prof", "100,100", 1000, "file:///x.html", 5, **kw), calls
    finally:
        subprocess.run = real_run


hang = subprocess.TimeoutExpired("chrome", 5)

# Both runs hang: an empty dump, no exception, exactly two attempts.
try:
    proc, calls = chrome([hang, hang])
    if proc.stdout != "" or len(calls) != 2:
        problems.append(f"two hangs: stdout {proc.stdout!r}, {len(calls)} calls, expected '' and 2")
except subprocess.TimeoutExpired:
    problems.append("two hangs: run_chrome raised TimeoutExpired instead of returning an empty dump")

# First run hangs, the retry dumps the page: that dump is the result.
try:
    proc, calls = chrome([hang, "<html>ok</html>"])
    if "ok" not in proc.stdout or len(calls) != 2:
        problems.append("hang then dump: the retry's dump was not returned")
except subprocess.TimeoutExpired:
    problems.append("hang then dump: run_chrome raised")

# A finished page is never run twice.
proc, calls = chrome(["<html>done</html>"])
if len(calls) != 1:
    problems.append(f"finished page ran {len(calls)} times, expected 1")

# Both kinds of page name their motion setting, so the one of the machine never decides.
for motion, flag in ((False, "--force-prefers-reduced-motion"), (True, "--force-prefers-no-reduced-motion")):
    proc, calls = chrome(["<html></html>"], motion=motion)
    if [a for a in calls[0] if a.startswith("--force-prefers")] != [flag]:
        problems.append(f"motion={motion}: the browser is not started with {flag} alone")

# A generated page gets the clock feed once, in front of its first script, and only when it
# writes a verdict; the feed looks for exactly that verdict.
with tempfile.TemporaryDirectory(prefix="ps-smoke-feed-") as folder:
    page = Path(folder) / "a page.html"
    for marker, times in (("<html", 0), ('<pre id="SMOKE">', 1), ('<pre id="SMOKE">', 1)):
        if not times:
            page.write_text("<html><body><script>1</script></body></html>", encoding="utf-8")
        run, calls = fake(['<html><pre id="SMOKE">[]</pre></html>'])
        subprocess.run = run
        try:
            harness.run_chrome("chrome", "prof", "100,100", 1000, page.as_uri() + "#880x600", 5, done_marker=marker)
        finally:
            subprocess.run = real_run
        html = page.read_text(encoding="utf-8")
        if html.count("data-clock-feed") != times:
            problems.append(f"marker {marker}: the page holds {html.count('data-clock-feed')} clock feeds, expected {times}")
    if html.find("data-clock-feed") > html.find("<script>1") or 'getElementById("SMOKE")' not in html:
        problems.append("the clock feed does not come first or does not look for the verdict")

# A dump without the verdict marker is retried once.
proc, calls = chrome(["<html></html>", '<html><pre id="SMOKE">[]</pre></html>'],
                     done_marker='<pre id="SMOKE">')
if len(calls) != 2 or '<pre id="SMOKE">' not in proc.stdout:
    problems.append("early dump without the verdict marker was not retried")

# A suite whose page writes a verdict has to pass the marker of that verdict, or an early dump
# (the page rendered, the probe not finished) counts as done and skips the retry.
VERDICT = "done_marker='<pre id=\"SMOKE\">"
VERDICT_MARKERS = {
    "logic.py": VERDICT + "'",
    "side_windows.py": VERDICT + "'",
    "video.py": VERDICT + "'",
    "video_edit.py": VERDICT + "'",
    "boots.py": VERDICT + "'",
    # The wrapper page always holds an empty verdict pre, so the marker must include the JSON start.
    "main_walk.py": VERDICT + "{'",
}
for fname, marker in VERDICT_MARKERS.items():
    src = open(os.path.join(ROOT, "tests", "ui", "smoke", fname), encoding="utf-8").read()
    calls = src.count("run_chrome(")
    if src.count(marker) != calls:
        problems.append(f"{fname}: {calls} run_chrome call(s) but {src.count(marker)} with {marker}")

# Suites at once: one per four cores, so a four-core CI runner never runs browsers side by side.
sys.path.insert(0, os.path.join(ROOT, "tests", "ui"))
import smoke_test  # noqa: E402
for cores, want in ((1, 1), (4, 1), (7, 1), (8, 2), (12, 3), (28, 3)):
    got = smoke_test.default_jobs(cores)
    if got != want:
        problems.append(f"default_jobs({cores}) = {got}, expected {want}")

# The translated labels of a SMOKE_LANGS run must survive a pipe that follows the Windows code page.
PRINT_JA = ("import sys; sys.path.insert(0, 'tests/ui'); import smoke_test as s; "
            "s.check_probe_ids = lambda: print('\\u30bf\\u30d6') or 0; s.find_browser = lambda: None; "
            "sys.argv = ['smoke_test']; s.main()")
piped = real_run([sys.executable, "-c", PRINT_JA], cwd=ROOT, capture_output=True,
                 env=dict(os.environ, PYTHONIOENCODING="cp1252", PYTHONUTF8="0"))
if "\u30bf\u30d6".encode("utf-8") not in piped.stdout or b"UnicodeEncodeError" in piped.stderr:
    problems.append("smoke_test.main() cannot print translated text into a cp1252 pipe")

if problems:
    print("smoke harness check: %d problem(s)" % len(problems))
    for p in problems:
        print("  - " + p)
    sys.exit(1)
print("smoke harness check ok")
