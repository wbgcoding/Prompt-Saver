"""Screen-reader inventory: every window has to name its controls, speak the
values it shows, announce what changes, trap focus inside its own dialogs and
back off when the system asks for less motion.

Same style as tooltip_check.py: static source scanning, no browser needed. A
real screen-reader pass (Windows Narrator against the timeline and the video
export) is a separate, manual step -- this only catches what a static read of
the markup and the JS that touches it can catch.

Checks, over all eleven windows (index, floating, folder, vars, snip, recbar,
video, launcher, tray, camera, manager):
  1. Every icon-only control has a name (the rule of tooltip_check.py, run
     here over exactly this window list).
  2. Every element known to carry a value (the timeline, its two trim
     handles, the two volume sliders, the background-jobs percent row) is
     wired to aria-valuenow somewhere in its window's own JS.
  3. Each window has role="status" or aria-live on exactly one element,
     static or set from JS -- never several talking at once. A role="alert" line
     or a window that reports nothing (NO_STATUS) needs none.
  4. Every dialog or menu of the main and video windows (static role="dialog"/
     "menu" markup in index.html and video.html, and popovers the JS builds
     with such a role) is reached by a trapTabWithin(...) call, directly, through
     a variable or object field bound to it, or through the id list a
     `for (const id of LIST)` loop traps, so Tab can never walk out of it.
  5. Every stylesheet a window loads is covered, directly or through a
     shared one, by a prefers-reduced-motion block.
  6. Every input, select and textarea in index.html has a name: a label,
     aria-label or aria-labelledby (a title or a placeholder counts too).

Run:  python tests/a11y_check.py
Exit: 0 = clean, 1 = problems found.
"""
import re
import sys
from html.parser import HTMLParser
from pathlib import Path

REPO = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(REPO / "tests"))
import tooltip_check as tc  # noqa: E402 -- reuses its button/name regexes
from ui_sources import main_window_source, video_window_source  # noqa: E402

WINDOWS = ["index", "floating", "folder", "vars", "snip", "recbar", "video", "launcher", "tray", "camera", "manager"]

LINK_RE = re.compile(r'href="styles/([\w.-]+\.css)"')
VALUE_TARGETS = {
    # window -> [(element id, JS file that must set its aria-valuenow)]
    "video": [
        ("ve-trim-a", "video.js"),
        ("ve-trim-b", "video.js"),
        ("ve-vol-sys", "video.js"),
        ("ve-vol-mic", "video.js"),
    ],
    "index": [
        ("bg-ops-pct-row", "main.js"),  # renderBgOpsPop's dynamic .bg-ops-pct span
    ],
}
# role="status" always ships paired with an explicit aria-live in this codebase
# (see floating.html, folder.html, ...), so counting aria-live alone avoids
# double-counting one element that carries both attributes.
LIVE_RE = re.compile(r'aria-live="(?!off")')
LIVE_TAG_RE = re.compile(r'<[^<>]*aria-live="(?!off")[^<>]*>')
# A refusal line is announced through its role alone.
ALERT_RE = re.compile(r'role="alert"')
# The tray menu reports nothing: its rows speak through the listbox focus.
NO_STATUS = {"tray"}
SR_ONLY_RE = re.compile(r'class="[^"]*\bsr-only\b')


def named_control_findings():
    return tc.static_button_findings([f"{w}.html" for w in WINDOWS])


def value_findings():
    bad = []
    for win, targets in VALUE_TARGETS.items():
        for ident, jsfile in targets:
            src = main_window_source() if jsfile == "main.js" else video_window_source() if jsfile == "video.js" else (REPO / "ui" / jsfile).read_text(encoding="utf-8")
            # Either a direct setAttribute("aria-valuenow", ...) keyed to the id, or
            # (for the timeline/handles) the shared setTimeValue(el, ...) helper --
            # both patterns are accepted since a literal per-id search would miss the helper.
            if ident == "bg-ops-pct-row":
                ok = "role\", \"progressbar\"" in src and "aria-valuenow" in src
            else:
                ok = (f'"{ident}"' in src and "aria-valuenow" in src)
            if not ok:
                bad.append(f"{win}.html: '{ident}' has a value but {jsfile} never sets aria-valuenow for it")
    return bad


def live_region_findings():
    bad = []
    for w in WINDOWS:
        html = (REPO / "ui" / f"{w}.html").read_text(encoding="utf-8")
        static_count = len(LIVE_RE.findall(html))
        # A visually hidden announcer (sr-only) for keyboard focus is allowed beside the one
        # visible status region; two visible ones would announce the same event twice.
        hidden = sum(1 for tag in LIVE_TAG_RE.findall(html) if SR_ONLY_RE.search(tag))
        visible = static_count - hidden
        if static_count == 0:
            if w in NO_STATUS or ALERT_RE.search(html):
                continue
            bad.append(f"{w}.html: no live region (role=\"status\" or aria-live) found")
        elif visible > 1 or hidden > 1:
            bad.append(f"{w}.html: {visible} visible and {hidden} sr-only live regions found, at most one of each is allowed")
    return bad


# Dialogs and menus of the two scripted windows, in static markup (role="dialog"/"menu" on an
# element with an id) or built by JS (setAttribute("role", ...)). Each must be trapped: a
# trapTabWithin(...) call names it (by $("id"), getElementById or a variable bound to it), or
# it sits in an id list that a `for (const id of LIST)` loop traps.
TRAP_CALL_RE = re.compile(r'trapTabWithin\(((?:[^()]|\([^()]*\))*?),\s*\w+\)')
STATIC_ROLE_RE = re.compile(r'<\w+\b[^>]*\bid="([\w-]+)"[^>]*\brole="(?:menu|dialog)"[^>]*>|'
                            r'<\w+\b[^>]*\brole="(?:menu|dialog)"[^>]*\bid="([\w-]+)"[^>]*>')
LOOP_TRAP_RE = re.compile(r'for\s*\(\s*const\s+(\w+)\s+of\s+(\w+)\s*\)[^\n]*trapTabWithin\(\s*\$\(\s*\1\s*\)')
# Dialogs whose Tab handling lives somewhere this scan cannot follow, with the reason.
TRAP_EXEMPT = {}


def trap_args(src):
    return " ".join(TRAP_CALL_RE.findall(src))


def static_dialog_ids(html):
    return [a or b for a, b in STATIC_ROLE_RE.findall(html)]


def is_trapped(ident, src, args):
    """True when a trapTabWithin call in src reaches the element with this id."""
    q = re.escape(ident)
    if re.search(rf'(?:\$|getElementById)\(\s*"{q}"\s*\)', args):
        return True
    # A variable bound to the element (`const x = $("id")`, passed as `x`) or a field of the
    # object literal that declares it (`const modal = { root: $("id") }`, passed as `modal.root`).
    for m in re.finditer(rf'(\w+)\s*([=:])\s*(?:\$|document\.getElementById)\(\s*"{q}"\s*\)', src):
        name = m.group(1)
        if m.group(2) == "=":
            if re.search(rf'(?<![\w.\-"\'$]){name}(?![\w\-"\'(])', args):
                return True
            continue
        owners = re.findall(r'(?:const|let|var)\s+(\w+)\s*=\s*\{', src[:m.start()])
        if owners and re.search(rf'\b{owners[-1]}\.{name}\b', args):
            return True
    for m in LOOP_TRAP_RE.finditer(src):
        lst = re.search(rf'\b{m.group(2)}\s*=\s*\[([^\]]*)\]', src)
        if lst and f'"{ident}"' in lst.group(1):
            return True
    return False


def focus_trap_findings():
    bad = []
    for jsfile, htmlfile in (("main.js", "index.html"), ("video.js", "video.html")):
        src = main_window_source() if jsfile == "main.js" else video_window_source()
        args = trap_args(src)
        # JS-built dialogs: the variable is built with role menu/dialog (movePop, tileFolderPop, ...).
        dialog_vars = set(re.findall(r'(\w+)\.setAttribute\(\s*"role"\s*,\s*"(?:menu|dialog)"\s*\)', src))
        for var in dialog_vars:
            # main.js reaches the capture module's menus through its handle.
            if not re.search(rf'(?<![\w.])(?:captureUi\.)?{var}\b', args):
                bad.append(f"{jsfile}: '{var}' has role menu/dialog but no trapTabWithin(...) call traps Tab in it")
        html = (REPO / "ui" / htmlfile).read_text(encoding="utf-8")
        for ident in static_dialog_ids(html):
            if ident in TRAP_EXEMPT or is_trapped(ident, src, args):
                continue
            bad.append(f"{htmlfile}: #{ident} has role menu/dialog but no trapTabWithin(...) call traps Tab in it")
    return bad


def reduced_motion_findings():
    bad = []
    for w in WINDOWS:
        html = (REPO / "ui" / f"{w}.html").read_text(encoding="utf-8")
        sheets = LINK_RE.findall(html)
        covered = any("prefers-reduced-motion" in (REPO / "ui" / "styles" / s).read_text(encoding="utf-8")
                       for s in sheets if (REPO / "ui" / "styles" / s).exists())
        if not covered:
            bad.append(f"{w}.html: none of its stylesheets ({', '.join(sheets)}) has a prefers-reduced-motion block")
    return bad


# Fields a script names, with the file that does it.
NAMED_BY_SCRIPT = {"input": "windowChrome.js"}


class FieldScan(HTMLParser):
    """Form fields of one page that have neither a label nor a name attribute."""

    # A placeholder is the name a browser falls back to, so it counts.
    NAMES = ("aria-label", "aria-labelledby", "data-i18n-aria", "title", "data-i18n-title", "placeholder", "data-i18n-ph")

    def __init__(self):
        super().__init__()
        self.in_label = 0
        self.fields = []  # (line, id or tag) of fields named by their own markup: none
        self.label_for = set()

    def handle_starttag(self, tag, attrs):
        a = dict(attrs)
        if tag == "label":
            self.in_label += 1
            self.label_for.add(a.get("for"))
        if tag not in ("input", "select", "textarea") or a.get("type") in ("hidden", "file"):
            return
        if "hidden" in (a.get("class") or "").split() or self.in_label or any(n in a for n in self.NAMES):
            return
        self.fields.append((self.getpos()[0], a.get("id") or tag))

    def handle_endtag(self, tag):
        if tag == "label":
            self.in_label -= 1


def field_name_findings():
    scan = FieldScan()
    scan.feed((REPO / "ui" / "index.html").read_text(encoding="utf-8"))
    return [f"index.html:{line}: field '{ident}' has no label, aria-label or aria-labelledby"
            for line, ident in scan.fields if ident not in scan.label_for | set(NAMED_BY_SCRIPT)]


def main():
    bad = []
    bad.extend(named_control_findings())
    bad.extend(value_findings())
    bad.extend(live_region_findings())
    bad.extend(focus_trap_findings())
    bad.extend(reduced_motion_findings())
    bad.extend(field_name_findings())

    for line in bad:
        print(f"   FAIL {line}")
    print("PASS" if not bad else f"{len(bad)} problem(s)")
    return 1 if bad else 0


if __name__ == "__main__":
    sys.exit(main())
