#!/usr/bin/env python3
"""Source guard for the text-size floor and the high-contrast blocks of the UI stylesheets.

1. No `font-size` (and no size in a `font:` shorthand) below 12px: a plain px/pt value, the
   lower bound of a clamp(), or a rem value below 0.857 (12px at the 14px root). Sizes drawn
   from a custom property (a user-chosen tile size) and relative em values are left alone.
2. Every window stylesheet carries an `@media (forced-colors: active)` block, and the
   recording outline page does too (its frame must keep the user's colour).

Run: python tests/font_floor_check.py     Exit: 0 = clean, 1 = findings.
"""
import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
UI = ROOT / "ui"
FLOOR_PX = 12.0
ROOT_PX = 14.0
# Window stylesheets that need a forced-colors block (the shared main-* files each hold the
# block for their own components).
NEED_FORCED = [
    "camera.css", "floating.css", "main.css", "main-composer.css", "main-library.css",
    "main-popups.css", "main-search.css", "main-snip.css", "main-widgets.css", "manager.css",
    "media.css", "recbar.css", "snip.css", "video.css",
]


def px_of(value, unit):
    v = float(value)
    if unit == "pt":
        return v * 4 / 3
    if unit == "rem":
        return v * ROOT_PX
    return v


def findings_in(text, name):
    out = []
    text = re.sub(r"/\*.*?\*/", lambda m: re.sub(r"[^\n]", " ", m.group(0)), text, flags=re.S)
    for n, line in enumerate(text.splitlines(), 1):
        for m in re.finditer(r"(?<![\w-])font-size:\s*([^;}]*)", line):
            v = m.group(1).strip()
            lead = re.match(r"(?:clamp\(\s*)?(\d*\.?\d+)(px|pt|rem)\b", v)
            if lead and px_of(lead.group(1), lead.group(2)) < FLOOR_PX - 0.01:
                out.append(f"{name}:{n} font-size: {v}")
        for m in re.finditer(r"(?<![\w-])font:\s*((?:(?:italic|bold|normal|\d{3})\s+)*)(\d*\.?\d+)(px|pt|rem)\b", line):
            if px_of(m.group(2), m.group(3)) < FLOOR_PX - 0.01:
                out.append(f"{name}:{n} font: {m.group(2)}{m.group(3)}")
    return out


def main():
    bad = []
    for f in sorted((UI / "styles").glob("*.css")):
        bad += findings_in(f.read_text(encoding="utf-8"), f"ui/styles/{f.name}")
    for f in sorted(UI.glob("*.html")):
        text = f.read_text(encoding="utf-8")
        for block in re.findall(r"<style[^>]*>(.*?)</style>", text, flags=re.S):
            bad += findings_in(block, f"ui/{f.name}")
    for name in NEED_FORCED:
        text = (UI / "styles" / name).read_text(encoding="utf-8")
        if not re.search(r"@media\s*\(forced-colors:\s*active\)", text):
            bad.append(f"ui/styles/{name}: no @media (forced-colors: active) block")
    if not re.search(r"@media\s*\(forced-colors:\s*active\)", (UI / "recoutline.html").read_text(encoding="utf-8")):
        bad.append("ui/recoutline.html: no @media (forced-colors: active) block")
    if bad:
        print("font floor / high contrast findings:")
        for b in bad:
            print("  " + b)
        return 1
    print("ok: no font size below 12px; forced-colors blocks present")
    return 0


if __name__ == "__main__":
    sys.exit(main())
