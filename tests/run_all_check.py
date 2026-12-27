"""Gate for the suite runner itself: the job cap and the failure summary.

A failure deep inside a long walk used to reach the summary as a bare "no probe result"
with the probe's name cut off; the summary has to keep the label printed above a problem
line. The parallel job count must stay at half the cores or below.

Run:  python tests/run_all_check.py
"""
import os
import re
import subprocess
import sys
import tempfile

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import run_all  # noqa: E402

problems = []

cores = os.cpu_count() or 2
if not 1 <= run_all.JOBS <= max(1, cores // 2):
    problems.append(f"JOBS {run_all.JOBS} is outside 1..{max(1, cores // 2)} (half of {cores} cores)")

# A long walk: hundreds of passing probes, then one failing one, then a long tail of passing ones.
lines = []
for i in range(300):
    lines += [f"-- probe {i}", "   ok"]
lines += ["-- bx722: copy history time labels", "   FAIL: [bx722] no probe result (browser exit 0)"]
for i in range(300, 600):
    lines += [f"-- probe {i}", "   ok"]
summary = run_all.failure_summary("\n".join(lines))
text = "\n".join(summary)
if "-- bx722: copy history time labels" not in text:
    problems.append("the summary dropped the label of the failing probe")
if "no probe result" not in text:
    problems.append("the summary dropped the failing line")
if len(summary) > 60:
    problems.append(f"the summary is {len(summary)} lines, expected at most 60")

# No problem line at all: the tail is shown instead.
quiet = run_all.failure_summary("\n".join(f"line {i}" for i in range(100)))
if quiet[-1] != "line 99" or len(quiet) != 25:
    problems.append("a failure without a marked line must show the last 25 lines")

# Many failing probes: only the last 40 kept lines, every one still next to its label.
many = []
for i in range(80):
    many += [f"-- probe {i}", f"   FAIL: [p{i}] broken"]
kept = run_all.failure_summary("\n".join(many))
if "-- probe 79" not in kept or "   FAIL: [p79] broken" not in kept:
    problems.append("the last failing probe lost its label or its line")

# A README whose table has no readable suite row must stop the runner, not run zero suites.
with tempfile.TemporaryDirectory() as tmp:
    broken = os.path.join(tmp, "README.md")
    with open(broken, "w", encoding="utf-8") as fh:
        fh.write("| Command | Group |\n| --- | --- |\n|`node x.js`| logic |\n")
    try:
        found = run_all.table_commands(broken)
        problems.append(f"a table without suite rows returned {found!r} instead of stopping the runner")
    except SystemExit as stop:
        if not stop.code or "no suite rows" not in str(stop.code):
            problems.append(f"a table without suite rows stopped with {stop.code!r}")

# A failing suite may quote translated text: the runner has to print it into a cp1252 pipe, and its
# children have to write the UTF-8 it reads.
PRINT_JA = ("import sys; sys.path.insert(0, 'tests'); import run_all as r; "
            "r.table_commands = lambda: [('node x.js', 'logic')]; "
            "r.run = lambda c: (c, 1, 0.0, 'FAIL \\u30bf\\u30d6'); sys.argv = ['run_all']; r.main()")
piped = subprocess.run([sys.executable, "-c", PRINT_JA], cwd=run_all.ROOT, capture_output=True,
                       env=dict(os.environ, PYTHONIOENCODING="cp1252", PYTHONUTF8="0"),
                       creationflags=run_all.NO_WINDOW)
if "\u30bf\u30d6".encode("utf-8") not in piped.stdout:
    problems.append("the runner cannot print translated text into a cp1252 pipe")

# Every tracked check or test file has its row, or nobody ever starts it.
tracked = subprocess.run(["git", "ls-files", "tests"], cwd=run_all.ROOT, capture_output=True, text=True,
                         creationflags=run_all.NO_WINDOW).stdout.split()
listed = " ".join(c for c, _ in run_all.table_commands())
for name in tracked:
    if re.search(r"(_check\.(js|py)|_test\.py)$", name) and name not in listed:
        problems.append(f"{name} has no row in the table of tests/README.md")

# A suite that left out its work is no pass, a silent node check is a failure, a typo no success.
if run_all.verdict(("x", 0, 0.0, "SKIP: no browser")) != "skip" or run_all.verdict(("x", 0, 0.0, "all fine")) != "ok":
    problems.append("a skipped suite is not told apart from a passed one")
typo = subprocess.run([sys.executable, "tests/run_all.py", "--filter", "no_such_suite"], cwd=run_all.ROOT,
                      capture_output=True, creationflags=run_all.NO_WINDOW)
if typo.returncode == 0:
    problems.append("a filter that matches no suite counts as success")

seen = {}
real_run = subprocess.run
subprocess.run = lambda argv, **kw: seen.update(kw) or subprocess.CompletedProcess(argv, 0, "", "")
try:
    silent = run_all.run("node x.js")
finally:
    subprocess.run = real_run
if run_all.verdict(silent) != "FAIL":
    problems.append("a node check that ends without a word counts as passed")
if not seen.get("env", {}).get("PYTHONIOENCODING", "").startswith("utf-8"):
    problems.append("a child suite is not told to write UTF-8")

for p in problems:
    print("FAIL:", p)
print("PASS" if not problems else f"{len(problems)} problem(s)")
sys.exit(1 if problems else 0)
