"""Gate for the suite runner itself: the job cap and the failure summary.

A failure deep inside a long walk used to reach the summary as a bare "no probe result"
with the probe's name cut off; the summary has to keep the label printed above a problem
line. The parallel job count must stay at half the cores or below.

Run:  python tests/run_all_check.py
"""
import os
import sys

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

for p in problems:
    print("FAIL:", p)
print("PASS" if not problems else f"{len(problems)} problem(s)")
sys.exit(1 if problems else 0)
