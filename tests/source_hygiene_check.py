"""Gate for the hygiene gate itself: a tracked source file it cannot read is a violation.

A file in scope that is not valid UTF-8 or is missing on disk used to be skipped, so no
rule ran on it and the gate still printed "clean". The check builds a throwaway git repo
with one clean scope file and one broken one, and runs the real gate inside it.

Run:  python tests/source_hygiene_check.py
"""
import os
import subprocess
import sys
import tempfile

GATE = os.path.join(os.path.dirname(os.path.abspath(__file__)), "source_hygiene.py")
NO_WINDOW = getattr(subprocess, "CREATE_NO_WINDOW", 0)
problems = []


def git(cwd, *args):
    subprocess.run(["git", *args], cwd=cwd, check=True, capture_output=True,
                   creationflags=NO_WINDOW)


def gate(cwd):
    p = subprocess.run([sys.executable, GATE], cwd=cwd, capture_output=True, text=True,
                       encoding="utf-8", errors="replace", creationflags=NO_WINDOW)
    return p.returncode, p.stdout


def write(root, rel, data):
    path = os.path.join(root, *rel.split("/"))
    os.makedirs(os.path.dirname(path), exist_ok=True)
    with open(path, "wb") as fh:
        fh.write(data)


with tempfile.TemporaryDirectory() as tmp:
    git(tmp, "init", "-q")
    write(tmp, "ui/i18n/en.js", b"const en = {};\n")
    write(tmp, "ui/good.js", b"const a = 1;\n")
    git(tmp, "add", "-A")

    code, out = gate(tmp)
    if code != 0 or "clean" not in out:
        problems.append(f"the clean scratch repo did not pass (exit {code}): {out.strip()}")

    # A user folder in every serialisation is reported; the Public stand-in is not.
    planted = {
        "ui/p1.js": b'const p = "C:\\Users\\someone\\x";\n',
        "ui/p2.js": b'const p = "C:\\\\Users\\\\someone\\\\x";\n',
        "ui/p3.js": b'const p = "d:/users/someone/x";\n',
        "ui/p4.js": b'const p = "file:///C:%5CUsers%5Csomeone";\n',
    }
    for rel, data in planted.items():
        write(tmp, rel, data)
        git(tmp, "add", rel)
        code, out = gate(tmp)
        if code != 1 or rel not in out:
            problems.append(f"a user folder in {rel} was not reported (exit {code}): {out.strip()}")
        git(tmp, "rm", "-q", "-f", rel)
    write(tmp, "ui/pub.js", b'const p = "C:\\\\Users\\\\Public\\\\example\\\\x";\n')
    git(tmp, "add", "ui/pub.js")
    code, out = gate(tmp)
    if code != 0:
        problems.append(f"the Public stand-in path was reported (exit {code}): {out.strip()}")

    # A stray cp1252 byte: not valid UTF-8.
    write(tmp, "ui/bad.js", b"const b = '\xe4';\n")
    git(tmp, "add", "ui/bad.js")
    code, out = gate(tmp)
    if code != 1 or "ui/bad.js" not in out:
        problems.append(f"a non-UTF-8 tracked file was not reported (exit {code}): {out.strip()}")

    # Tracked but gone from disk.
    os.remove(os.path.join(tmp, "ui", "bad.js"))
    code, out = gate(tmp)
    if code != 1 or "ui/bad.js" not in out:
        problems.append(f"a tracked file missing on disk was not reported (exit {code}): {out.strip()}")

for p in problems:
    print("FAIL:", p)
print("PASS" if not problems else f"{len(problems)} problem(s)")
sys.exit(1 if problems else 0)
