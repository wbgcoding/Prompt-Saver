"""Welcome hints (ui/tourContent.js) consistency check.

Every hint names a text key and the selector of the real control it points at. Nothing
catches a hint whose key is missing in one of the languages (the hint would show a raw i18n
key), a target that no longer exists in the main window markup, or a drift in how the hints
are wired (the old title/lines slides, a leftover whisper line, the seen flags).

    python tests/tour_check.py

Exit code 1 on a missing key, an unknown target, a wrong hint count or a leftover.
"""

import re
import sys
from pathlib import Path

from i18n_files import LANGS

ROOT = Path(__file__).resolve().parent.parent
EXPECTED = {
    "#input": "Type here and press Enter to save it as a tile",
    "#grid .tile:not(.folder-tile)": "Click copies, right-click for more",
    "#library-btn": "Search and filter all prompts",
}


def lang_text(code):
    return (ROOT / "ui" / "i18n" / f"{code}.js").read_text(encoding="utf-8")


def main():
    src = (ROOT / "ui" / "tourContent.js").read_text(encoding="utf-8")
    steps = re.findall(r'hintKey:\s*"([^"]+)",\s*target:\s*"([^"]+)"', src)
    problems = []
    if len(steps) != 3:
        problems.append(f"expected 3 hints, found {len(steps)}")
    if "titleKey" in src or "lineKeys" in src or "svg" in src.lower():
        problems.append("tourContent.js still carries the old slide structure (titleKey, lineKeys, drawings)")

    html = (ROOT / "ui" / "index.html").read_text(encoding="utf-8")
    markup = {"#input": 'id="input"', "#library-btn": 'id="library-btn"', "#grid .tile:not(.folder-tile)": 'id="grid"'}
    for key, target in steps:
        if target not in EXPECTED:
            problems.append(f"hint {key!r}: unexpected target {target!r}")
        elif markup[target] not in html:
            problems.append(f"hint {key!r}: target {target!r} is not in ui/index.html")

    for code in LANGS:
        text = lang_text(code)
        for key, _ in steps:
            if not re.search(rf"^\s+{key}:", text, flags=re.M):
                problems.append(f"{code}: hint key {key!r} is missing")
        for gone in ("tourWhisper", "tourStep1Title", "tourBack"):
            if re.search(rf"^\s+{gone}:", text, flags=re.M):
                problems.append(f"{code}: leftover key {gone!r}")
        for keep in ("tourNext", "tourSkip", "tourFinish", "tourSkippedToast"):
            if not re.search(rf"^\s+{keep}:", text, flags=re.M):
                problems.append(f"{code}: key {keep!r} is missing")
    en = lang_text("en")
    for text in EXPECTED.values():
        if f'"{text}"' not in en:
            problems.append(f"en: wording {text!r} not found")

    main_js = (ROOT / "ui" / "main.js").read_text(encoding="utf-8")
    tour_js = (ROOT / "ui" / "tour.js").read_text(encoding="utf-8")
    if 'stateFlag("tourSeen")' not in main_js or 'flag("firstRunTour")' not in main_js:
        problems.append("main.js no longer gates the first-run open on tourSeen and firstRunTour")
    if 'saveUiState("tourSeen", true)' not in tour_js:
        problems.append("tour.js no longer writes tourSeen")

    if problems:
        for p in problems:
            print(p)
        sys.exit(1)
    print(f"Welcome hints: {len(steps)} hints, all keys present in {len(LANGS)} languages. PASS")


if __name__ == "__main__":
    main()
