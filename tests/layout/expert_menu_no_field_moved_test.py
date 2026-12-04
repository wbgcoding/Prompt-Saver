"""No existing settings row may change which expert-menu group (and therefore
which tab) it lives in, and the backup window's sections must stay in the
order backups, storage, retention (the usage statistics have their own
dialog). New rows are fine; a MOVED or REMOVED one is not, unless it is listed
as retired in model_ui_values.rs.

The baseline is the checked-in snapshot tests/layout/expert_menu_groups.json
(key -> group). A committed move therefore fails against the snapshot instead
of passing against itself. When a release adds rows or deliberately moves or
retires one, refresh it with `--update` and commit the new snapshot with the
release; the diff of the snapshot is the review of what moved.

Run:  python tests/layout/expert_menu_no_field_moved_test.py [--update]
Exit: 0 = nothing moved, 1 = a field's group changed or disappeared.
"""
import json
import re
import sys
from pathlib import Path

REPO = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(REPO / "tests"))
from ui_sources import main_window_source  # noqa: E402
INDEX = REPO / "ui" / "index.html"
SNAPSHOT = Path(__file__).resolve().parent / "expert_menu_groups.json"

KINDS = ("flags", "values", "selects", "dropdowns", "paths")


def balanced(text, start, opener, closer):
    depth, j = 0, start
    while True:
        if text[j] == opener:
            depth += 1
        elif text[j] == closer:
            depth -= 1
            if depth == 0:
                return text[start:j + 1]
        j += 1


def strip_comments(src):
    src = re.sub(r"/\*.*?\*/", "", src, flags=re.S)
    return "\n".join(l for l in src.splitlines() if not l.lstrip().startswith("//"))


def group_membership(src):
    """(kind, key) -> group title, for every key EXPERT_TABS lists."""
    src = strip_comments(src)
    i = src.index("const EXPERT_TABS")
    tabs = balanced(src, src.index("[", i), "[", "]")
    membership = {}
    for m in re.finditer(r'\{\s*title:\s*"(expGroup\w+)"', tabs):
        title = m.group(1)
        text = balanced(tabs, m.start(), "{", "}")
        for kind in KINDS:
            km = re.search(kind + r':\s*\[', text)
            if not km:
                continue
            lst = balanced(text, km.end() - 1, "[", "]")
            for entry in re.finditer(r'\{\s*key:\s*"([^"]+)"[^}]*\}|"([^"]+)"', lst):
                key = entry.group(1) or entry.group(2)
                membership[(kind, key)] = title
    return membership


def retired_keys():
    """Keys the app drops on purpose: model_ui_values.rs lists them so an older store loses them once."""
    src = (REPO / "src-tauri" / "src" / "model_ui_values.rs").read_text(encoding="utf-8")
    keys = set()
    for fn in ("removed_ui_flag_keys", "removed_ui_value_keys"):
        i = src.find("fn " + fn)
        if i >= 0:
            body = balanced(src, src.index("&[", i) + 1, "[", "]")
            keys.update(re.findall(r'"([^"]+)"', body))
    return keys


def panel_order(html):
    ids = re.findall(r'id="(backup-panel|retention-panel|troubleshooting-panel|storage-panel|backup-list-host)"', html)
    return ids


def load_snapshot():
    raw = json.loads(SNAPSHOT.read_text(encoding="utf-8"))
    return {tuple(k.split(":", 1)): v for k, v in raw.items()}


def write_snapshot(membership):
    raw = {f"{kind}:{key}": group for (kind, key), group in sorted(membership.items())}
    SNAPSHOT.write_text(json.dumps(raw, indent=1, ensure_ascii=False) + "\n", encoding="utf-8", newline="\n")


def compare(baseline, current, retired):
    """Problem lines for every baseline key that moved or vanished (unless retired)."""
    problems = []
    for (kind, key), old_group in baseline.items():
        new_group = current.get((kind, key))
        if new_group is None and key in retired:
            continue
        if new_group is None:
            problems.append(f"{kind} '{key}' was in group {old_group} in the snapshot and is now gone entirely")
        elif new_group != old_group:
            problems.append(f"{kind} '{key}' moved from group {old_group} to {new_group}")
    return problems


def self_check():
    """The comparison must catch a move and a removal, and let a retired key and a new key pass."""
    base = {("flags", "a"): "expGroupOne", ("flags", "b"): "expGroupOne", ("values", "c"): "expGroupTwo"}
    moved = {("flags", "a"): "expGroupTwo", ("flags", "b"): "expGroupOne", ("values", "c"): "expGroupTwo"}
    gone = {("flags", "a"): "expGroupOne", ("values", "c"): "expGroupTwo"}
    fine = {**base, ("flags", "new"): "expGroupThree"}
    return (len(compare(base, moved, set())) == 1
            and len(compare(base, gone, set())) == 1
            and compare(base, gone, {"b"}) == []
            and compare(base, fine, set()) == [])


def main():
    problems = []

    if not self_check():
        print("FAIL: the group comparison no longer catches a moved or removed key")
        return 1

    current = group_membership(main_window_source())
    if "--update" in sys.argv:
        write_snapshot(current)
        print(f"snapshot rewritten: {len(current)} keys")
        return 0

    baseline = load_snapshot()
    problems.extend(compare(baseline, current, retired_keys()))

    current_html = INDEX.read_text(encoding="utf-8")
    order = panel_order(current_html)
    if order != ["backup-panel", "retention-panel", "troubleshooting-panel", "storage-panel", "backup-list-host"]:
        problems.append(f"the backup page's panels are not backups, retention, then troubleshooting with storage and the list: {order}")
    if 'id="stats-panel"' not in current_html[current_html.index('id="settings-stats"'):]:
        problems.append("the usage statistics panel is not inside the statistics page")

    added = sorted(k for k in current if k not in baseline)
    print(f"expert-menu keys in the snapshot: {len(baseline)}, now: {len(current)} ({len(added)} added)")
    for kind, key in added:
        print(f"   + {kind} '{key}' -> {current[(kind, key)]}")

    if problems:
        for p in problems:
            print(f"FAIL: {p}")
        print(f"{len(problems)} problem(s)")
        return 1
    print("PASS: every pre-existing field kept its group, panel order unchanged")
    return 0


if __name__ == "__main__":
    sys.exit(main())
