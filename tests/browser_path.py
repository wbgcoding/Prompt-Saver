"""Which browser the browser-driven tests start, and how it is started without a window.

The newest headless shell in the Playwright folder comes first: it leaves no trace in the
taskbar. An installed Chrome or Edge is the fallback (a CI runner has no Playwright folder).
TEST_BROWSER names another binary. tests/browser_path.js holds the same rules for node.
"""
import os
import sys
from pathlib import Path

OVERRIDE = "TEST_BROWSER"
# Newer builds first, then the folder layout of older ones.
SHELL_LAYOUTS = ("chrome-headless-shell-win64/chrome-headless-shell.exe", "chrome-win/headless_shell.exe")
INSTALLED = (
    r"C:\Program Files\Google\Chrome\Application\chrome.exe",
    r"C:\Program Files (x86)\Google\Chrome\Application\chrome.exe",
    r"C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe",
    r"C:\Program Files\Microsoft\Edge\Application\msedge.exe",
)


def _build(folder):
    number = folder.name.rsplit("-", 1)[-1]
    return int(number) if number.isdigit() else -1


def headless_shell():
    root = os.environ.get("PLAYWRIGHT_BROWSERS_PATH")
    if not root or root == "0":
        local = os.environ.get("LOCALAPPDATA")
        if not local:
            return None
        root = os.path.join(local, "ms-playwright")
    for folder in sorted(Path(root).glob("chromium_headless_shell-*"), key=_build, reverse=True):
        for layout in SHELL_LAYOUTS:
            exe = folder / layout
            if exe.is_file():
                return str(exe)
    return None


def find_browser():
    """Path of the browser to test with, or None when there is none."""
    named = os.environ.get(OVERRIDE)
    if named:
        if not os.path.isfile(named):
            sys.exit(f"{OVERRIDE} does not name a file: {named}")
        return named
    shell = headless_shell()
    if shell:
        return shell
    for path in INSTALLED:
        if os.path.isfile(path):
            print(f"note: no headless shell found, testing with {path}", file=sys.stderr, flush=True)
            return path
    return None


def is_shell(browser):
    """A headless shell, whose --window-size is the page's viewport: it has no window frame."""
    return "headless" in os.path.basename(browser).lower()


def headless_args(browser):
    if is_shell(browser):
        return ["--headless"]
    # edge-ok: a full browser is only started when no headless shell is installed
    return ["--headless=new"]
