"""Tooltip inventory: every icon-only control has to say what it does.

A button whose whole content is an SVG shows no words, so without a tooltip and an
accessible name it is a mystery box. The themed hint takes the title off a control on the
first hover, so an icon-only button or a field with a title also needs an aria name. This walks the real markup of every window
(every ui/*.html, so a new window is covered the day it exists) and fails on any
such control that carries neither.

A control named only after load counts when the code makes that visible to a
static read, in one of these forms and no other: a variable bound with
getElementById that later gets .title or aria-label, a direct $("id").title or
$("id").setAttribute("aria-label", ...), a for-of loop over id lists whose body
names $(id), or an empty labelled child (<span id="x"></span> inside the button)
whose text the code sets.

Run:  python tests/tooltip_check.py
Exit: 0 = clean, 1 = problems found.
"""
import functools
import re
import sys
from pathlib import Path

REPO = Path(__file__).resolve().parents[1]
PAGES = sorted(p.name for p in (REPO / "ui").glob("*.html"))

BUTTON = re.compile(r"<button\b(?P<attrs>[^>]*)>(?P<body>.*?)</button>", re.S | re.I)
TAG = re.compile(r"<[^>]+>")

# Dynamically created buttons: ui/*.js builds ~60 of them via createElement rather
# than static markup. Each one is scoped to the enclosing block: from its own
# creation line to wherever the brace depth first drops below where it started,
# i.e. the rest of the function/arrow body it was created in.
CREATE_BTN = re.compile(r'(?:const|let|var)\s+(\w+)\s*=\s*document\.createElement\("(button|span)"\)')
# A span becomes a button through one of these helpers.
KEYABLE = r"\b(?:makeKeyboardActivatable|libIconKeyable)\(\s*"


def attr(attrs, name):
    m = re.search(rf'{name}\s*=\s*"([^"]*)"', attrs)
    return m.group(1) if m else None


@functools.lru_cache(maxsize=None)
def ui_sources():
    return [js.read_text(encoding="utf-8") for js in sorted((REPO / "ui").glob("*.js"))]


GET_EL = r'(?:\$|document\.getElementById)'
# for (const [idVar, ...] of [["a", ...], ["b", ...]]) { ... $(idVar).title = ... }
LOOP_RE = re.compile(r'for\s*\(\s*const\s*\[\s*(\w+)[^\]]*\]\s*of\s*\[')


def balanced(text, start, opener, closer):
    """The text from text[start] (an opener) to its matching closer, or the rest."""
    depth = 0
    for j in range(start, len(text)):
        if text[j] == opener:
            depth += 1
        elif text[j] == closer:
            depth -= 1
            if depth == 0:
                return text[start:j + 1]
    return text[start:]


def names_element(src, target):
    """True when `target` (an expression) gets a title or an aria-label in src."""
    t = re.escape(target)
    return bool(re.search(rf"{t}\.title\s*=", src)
                or re.search(rf'{t}\.setAttribute\(\s*"aria-label"', src))


def loop_named_ids(src):
    """Ids a for-of loop over id lists names inside its body."""
    ids = set()
    for m in LOOP_RE.finditer(src):
        var = m.group(1)
        lst = balanced(src, m.end() - 1, "[", "]")
        body_start = src.find("{", m.end() + len(lst))
        if body_start < 0:
            continue
        body = balanced(src, body_start, "{", "}")
        if re.search(rf"{GET_EL}\(\s*{var}\s*\)\.title\s*=", body) or \
           re.search(rf'{GET_EL}\(\s*{var}\s*\)\.setAttribute\(\s*"aria-label"', body):
            ids.update(re.findall(r'\[\s*"([\w-]+)"', lst))
    return ids


def named_at_runtime(ident):
    """True when JS gives this id a title or an accessible name after load (the forms in the header)."""
    if not ident:
        return False
    for src in ui_sources():
        for m in re.finditer(rf'(?:const|let|var)\s+(\w+)\s*=\s*document\.getElementById\("{re.escape(ident)}"\)', src):
            if names_element(src, m.group(1)):
                return True
        if names_element(src, f'$("{ident}")') or names_element(src, f'document.getElementById("{ident}")'):
            return True
        if ident in loop_named_ids(src):
            return True
    return False


def labelled_by_runtime_text(body):
    """True when the button's body holds an empty element with an id whose text JS sets."""
    for m in re.finditer(r'<(\w+)\b[^>]*\bid="([\w-]+)"[^>]*></\1>', body):
        ident = re.escape(m.group(2))
        for src in ui_sources():
            if re.search(rf'{GET_EL}\(\s*"{ident}"\s*\)\.(?:textContent|innerText|innerHTML)\s*=', src):
                return True
    return False


def enclosing_block(lines, start):
    """Lines from `start` to where brace depth first drops below its starting level."""
    depth = 0
    for j in range(start, len(lines)):
        depth += lines[j].count("{") - lines[j].count("}")
        if depth < 0 and j > start:
            return lines[start:j + 1]
    return lines[start:]


def dynamic_button_findings():
    """Icon-only buttons built with createElement, never given a title/aria-label."""
    bad = []
    for js in sorted((REPO / "ui").glob("*.js")):
        src = js.read_text(encoding="utf-8")
        lines = src.split("\n")
        for i, l in enumerate(lines):
            m = CREATE_BTN.match(l.strip())
            if not m:
                continue
            var, tag = m.groups()
            scope = "\n".join(enclosing_block(lines, i))
            if tag == "span" and not re.search(rf"{KEYABLE}{re.escape(var)}\s*\)", scope):
                continue
            named = (
                re.search(rf"\b{re.escape(var)}\.title\s*=", scope)
                or re.search(rf'\b{re.escape(var)}\.setAttribute\(\s*["\']aria-label["\']', scope)
                or re.search(rf"\b{re.escape(var)}\.textContent\s*=", scope)
                or re.search(rf"\b{re.escape(var)}\.(?:append|appendChild)\(", scope)
                or re.search(rf'\b{re.escape(var)}\.(?:dataset\.i18n\w*|setAttribute\(\s*["\']data-i18n)', scope)
                # A factory that returns the bare element hands naming duty to
                # its caller (e.g. mkBtn(svg) in media.js), out of this check's reach.
                or re.search(rf"return\s+{re.escape(var)}\s*;", scope)
            )
            icon_only = re.search(rf"\b{re.escape(var)}\.innerHTML\s*=|\bputIcon\(\s*{re.escape(var)}\s*,", scope)
            if icon_only and not named:
                bad.append(f"{js.name}:{i + 1}: button '{var}' gets only an icon and is never given a title or aria-label")
            elif (icon_only and re.search(rf"\b{re.escape(var)}\.title\s*=", scope)
                    and not re.search(rf'\b{re.escape(var)}\.setAttribute\(\s*["\']aria-label["\']', scope)
                    and not re.search(rf"\b{re.escape(var)}\.(?:textContent\s*=|append\(|appendChild\()", scope)):
                bad.append(f"{js.name}:{i + 1}: button '{var}' is named by its title only, which the first hover removes")
    return bad


CONTROL = re.compile(r"<(?:input|select|textarea)\b(?P<attrs>[^>]*)>", re.S | re.I)
ARIA = ("aria-label", "data-i18n-aria", "aria-labelledby")


def aria_at_runtime(ident):
    """True when JS gives this id an aria-label after load, bound or through $("id")."""
    if not ident:
        return False
    for src in ui_sources():
        targets = [f'$("{ident}")', f'document.getElementById("{ident}")']
        targets += [m.group(1) for m in re.finditer(rf'(?:const|let|var)\s+(\w+)\s*=\s*{GET_EL}\("{re.escape(ident)}"\)', src)]
        if any(re.search(rf'{re.escape(t)}\.setAttribute\(\s*"aria-label"', src) for t in targets):
            return True
    return False


def title_only_findings(pages):
    """Icon-only buttons and fields in the pages whose only name is the title."""
    bad = []
    for page in pages:
        src = (REPO / "ui" / page).read_text(encoding="utf-8")
        found = [m.group("attrs") for m in BUTTON.finditer(src)
                 if "<svg" in m.group("body") and not TAG.sub("", m.group("body")).strip()
                 and not labelled_by_runtime_text(m.group("body"))]
        for m in CONTROL.finditer(src):
            ident = attr(m.group("attrs"), "id")
            before = src[:m.start()]
            wrapped = before.rfind("<label") > before.rfind("</label>")
            if not wrapped and not (ident and f'for="{ident}"' in src):
                found.append(m.group("attrs"))
        for attrs in found:
            titled = any(attr(attrs, a) is not None for a in ("title", "data-i18n-title"))
            if titled and not any(attr(attrs, a) for a in ARIA) and not aria_at_runtime(attr(attrs, "id")):
                ident = attr(attrs, "id") or attr(attrs, "class") or "?"
                bad.append(f"{page}: <{ident}> is named by its title only, which the first hover removes")
    return bad


def static_button_findings(pages):
    """Icon-only <button>s in the given ui/*.html pages with neither a name nor a runtime name."""
    bad = []
    for page in pages:
        src = (REPO / "ui" / page).read_text(encoding="utf-8")
        for m in BUTTON.finditer(src):
            attrs, body = m.group("attrs"), m.group("body")
            words = TAG.sub("", body).strip()
            has_svg = "<svg" in body
            if words or not has_svg:
                continue  # it says something in writing
            named = any(attr(attrs, a) for a in
                        ("title", "data-i18n-title", "aria-label", "data-i18n-aria", "data-i18n"))
            if not named and not named_at_runtime(attr(attrs, "id")) and not labelled_by_runtime_text(body):
                ident = attr(attrs, "id") or attr(attrs, "class") or "?"
                bad.append(f"{page}: <button {ident}> shows only an icon and has no tooltip or name")
    return bad


def main():
    bad = static_button_findings(PAGES)
    bad.extend(dynamic_button_findings())
    bad.extend(title_only_findings(PAGES))

    for line in bad:
        print(f"   FAIL {line}")
    print("PASS" if not bad else f"{len(bad)} problem(s)")
    return 1 if bad else 0


if __name__ == "__main__":
    sys.exit(main())
