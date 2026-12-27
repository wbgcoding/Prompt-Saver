#!/usr/bin/env python3
"""Source guard for the text size follow-up: text is set in rem so the Windows text size reaches it.

1. The shared, camera and small-window stylesheets measure text in rem (px / 14, the root being
   14px at a text size of 100 %). A plain `font-size: Npx` (or a px size in a `font:` shorthand)
   is allowed only in a rule for something that keeps its pixel size: tiles, folder cards and
   their badges, the favourite star glyph, and in the floating windows the pill captions, the
   pill menu, the size label and the tile badges. The recording bar and the capture overlay
   have only rem text; the media control bar (`media.css`) keeps its pixel geometry and is not
   covered.
2. `main.css`, `camera.css`, `floating.css` and `snip.css` set the root size from `--text-scale`:
   `calc(14px * var(--text-scale, 1))` (the recording bar page loads `floating.css` for it).

Run: python tests/text_scale_css_check.py     Exit: 0 = clean, 1 = findings.
"""
import re
import sys
from pathlib import Path

STYLES = Path(__file__).resolve().parent.parent / "ui" / "styles"
REM_SHEETS = [
    "main.css", "main-composer.css", "main-library.css", "main-popups.css", "main-search.css",
    "main-snip.css", "main-widgets.css", "manager.css", "video.css", "camera.css",
    "floating.css", "recbar.css", "snip.css",
]
ROOT_SHEETS = ["main.css", "camera.css", "floating.css", "snip.css"]
# Rules whose text keeps its pixel size.
PX_OK = re.compile(
    r"\.(tile|tile-name|tile-caption|tile-fav-badge|tile-rotate-badge|tile-select|tile-chain-badge|"
    r"tile-error|folder-card-name|folder-card-more|folder-count-badge|folder-title|"
    r"folder-member-tile|modal-fav-star|pill|pill-caption|feedback|file-error|menu button|size-label|"
    r"member-face|member-ok|rotate-badge)(?![\w-])|\.swatch\.more|^html(?:, body)?$"
)


def blank_comments(text):
    return re.sub(r"/\*.*?\*/", lambda m: re.sub(r"[^\n]", " ", m.group(0)), text, flags=re.S)


def px_declarations(text):
    """(line, selector, declaration) for every font-size / font declaration holding a px size."""
    text = blank_comments(text)
    stack, start, found = [], 0, []
    i = 0
    while i < len(text):
        c = text[i]
        if c in "\"'":
            end = text.find(c, i + 1)
            i = (end if end >= 0 else len(text)) + 1
            continue
        if text.startswith("url(", i):
            i = text.find(")", i) + 1
            continue
        if c == "{":
            stack.append(text[start:i].strip())
            start = i + 1
        elif c == "}":
            if stack:
                stack.pop()
            start = i + 1
        elif c == ";":
            start = i + 1
        elif stack and (i == 0 or not (text[i - 1].isalnum() or text[i - 1] == "-")):
            m = re.match(r"(font-size|font)\s*:\s*([^;}]*)", text[i:])
            if m:
                value = m.group(2)
                px = re.search(r"(?<![\w.-])\d*\.?\d+px(?=[\s/,)]|$)", value)
                # `font:` carries its size before a family; a px in a later part is not a size.
                if px and (m.group(1) == "font-size" or re.match(r"(?:(?:italic|bold|normal|\d{3})\s+)*\d*\.?\d+px", value)):
                    found.append((text.count("\n", 0, i) + 1, stack[-1], f"{m.group(1)}: {value.strip()}"))
                i += m.end()
                continue
        i += 1
    return found


def small_boxes(text):
    """(selector, declaration) for a px height that rem text cannot grow out of."""
    found = []
    for m in re.finditer(r"([^{}]+)\{([^{}]*)\}", blank_comments(text)):
        selector, body = m.group(1).strip(), m.group(2)
        size = re.search(r"(?<![\w-])font-size:\s*(\d*\.?\d+)rem", body)
        if not size:
            continue
        for decl in re.finditer(r"(?<![\w-])(line-height|height|min-height):\s*(\d*\.?\d+)px", body):
            fixed = float(decl.group(2))
            if decl.group(1) == "min-height" and "line-height" not in body:
                continue
            if fixed < 2 * float(size.group(1)) * 14:
                found.append((selector, decl.group(0)))
    return found


def main():
    bad = []
    for name in REM_SHEETS:
        text = (STYLES / name).read_text(encoding="utf-8")
        for line, selector, decl in px_declarations(text):
            if PX_OK.search(selector):
                continue
            bad.append(f"ui/styles/{name}:{line} [{selector}] {decl} (use rem: px / 14)")
    px_tokens = set()
    for name in REM_SHEETS:
        px_tokens |= set(re.findall(r"(--[\w-]+)\s*:\s*\d*\.?\d+px", blank_comments((STYLES / name).read_text(encoding="utf-8"))))
    for name in REM_SHEETS:
        text = (STYLES / name).read_text(encoding="utf-8")
        for token in re.findall(r"font-size\s*:\s*var\((--[\w-]+)", blank_comments(text)):
            if token in px_tokens:
                bad.append(f"ui/styles/{name}: font-size var({token}) is set in px")
        for selector, decl in small_boxes(text):
            if not PX_OK.search(selector):
                bad.append(f"ui/styles/{name} [{selector}] {decl} (rem text in a px box: use rem or em)")
    for name in ROOT_SHEETS:
        text = blank_comments((STYLES / name).read_text(encoding="utf-8"))
        if not re.search(r"html(?:,\s*body)?\s*\{[^}]*font-size:\s*calc\(14px\s*\*\s*var\(--text-scale,\s*1\)\)", text):
            bad.append(f"ui/styles/{name}: the root font size is not calc(14px * var(--text-scale, 1))")
    if bad:
        print("text size findings:")
        for b in bad:
            print("  " + b)
        return 1
    print("ok: text in rem, root size follows --text-scale")
    return 0


if __name__ == "__main__":
    sys.exit(main())
