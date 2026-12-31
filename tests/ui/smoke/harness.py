"""Shared setup for the smoke suites: paths, window sizes, the Chrome call, helpers."""
import hashlib
import json
import os
import re
import subprocess
import sys
from pathlib import Path
from urllib.parse import urlsplit
from urllib.request import url2pathname

REPO = Path(__file__).resolve().parents[3]
HERE = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(REPO / "tests"))
from browser_path import feed_clock, headless_args, is_shell  # noqa: E402
# A dynamic import that was not preloaded never resolves under --virtual-time-budget,
# and the language passes switch the UI language at run time, so every language file
# is preloaded in the staged main page.
LANG_PRELOADS = "".join(
    f'<link rel="modulepreload" href="i18n/{c}.js" />'
    for c in ("en", "de", "es", "it", "pt", "pl", "zh", "ja", "nl", "tr", "ro", "fr"))

_STATIC_IMPORT = re.compile(r'^\s*import\b[^;]*?from\s+"\./([\w.]+)"|^\s*import\s+"\./([\w.]+)"', re.M)


def module_preloads(*entries):
    """modulepreload links for every ui module the entries reach by static import. A probe
    that keeps a module lazy still has it fetched up front, so its first dynamic import
    resolves under virtual time; preloading never runs the module."""
    seen, todo = [], list(entries)
    while todo:
        name = todo.pop(0)
        path = REPO / "ui" / name
        if name in seen or not path.exists():
            continue
        seen.append(name)
        todo += [a or b for a, b in _STATIC_IMPORT.findall(path.read_text(encoding="utf-8"))]
    return "".join(f'<link rel="modulepreload" href="{n}" />' for n in seen)

# The floor is the app's own minimum window size: read it, so this sweep follows
# tauri.conf.json instead of drifting away from it.
_WIN = json.loads((REPO / "src-tauri" / "tauri.conf.json").read_text(encoding="utf-8"))["app"]["windows"][0]
MIN_W, MIN_H = _WIN["minWidth"], _WIN["minHeight"]
SIZES = [(1280, 800), (1366, 768), (900, 650), (620, 500), (MIN_W + 60, MIN_H + 40), (MIN_W, MIN_H)]

# Headless Chrome refuses to make its window narrower than ~500px, so the page is
# loaded in an iframe of the exact size instead; the wrapper republishes the probe
# result because --dump-dom only prints the top document.
WRAPPER = """<!doctype html><meta charset="utf-8">
<style>html,body{margin:0}iframe{border:0;display:block}</style>
<iframe id="f" src="ui/index.html" style="width:%dpx;height:%dpx"></iframe><pre id="SMOKE"></pre>
<script>
setInterval(() => {
  try {
    const p = f.contentDocument.getElementById('SMOKE');
    const own = document.getElementById('SMOKE');
    if (p && !own.textContent) own.textContent = p.textContent;
  } catch (e) {}
}, 200);
</script>"""

# The secondary windows are small by nature, so they get the same "nothing escapes the
# window" rule as the main one. Their own scroll containers are allowed to clip.
SIDE_SCAN = """
  const sideScan = (errs, where) => {
    for (const el of document.querySelectorAll('body *')) {
      const s = getComputedStyle(el);
      if (s.display === 'none' || s.visibility === 'hidden' || s.position === 'fixed' ||
          !el.getClientRects().length) continue;
      let clipped = false;
      for (let p = el.parentElement; p; p = p.parentElement) {
        const ps = getComputedStyle(p);
        if (ps.overflowX !== 'visible' || ps.overflowY !== 'visible') { clipped = true; break; }
      }
      if (clipped) continue;
      const r = el.getBoundingClientRect();
      if (!r.width || !r.height) continue;
      if (r.right > innerWidth + 1 || r.left < -1) {
        errs.push(where + ': ' + (el.id || el.className || el.tagName) + ' is outside the window (x ' +
          Math.round(r.left) + '..' + Math.round(r.right) + ' of ' + innerWidth + ')');
      }
    }
  };
"""


def install_manifest_recorder(tmp):
    """Refactor proof, off unless SMOKE_MANIFEST names a file: one line per Chrome call
    (masked args, timeout, hash of the staged temp tree). SMOKE_MANIFEST_DRY=1 skips
    the browser, so a run finishes in seconds."""
    target = os.environ.get("SMOKE_MANIFEST")
    if not target:
        return
    target = Path(target)
    target.parent.mkdir(parents=True, exist_ok=True)
    target.write_text("", encoding="utf-8")
    dry = os.environ.get("SMOKE_MANIFEST_DRY") == "1"
    original = subprocess.run
    count = [0]

    def tree_hash():
        digest = hashlib.sha256()
        for f in sorted(p for p in tmp.rglob("*") if p.is_file()):
            rel = f.relative_to(tmp)
            if any(part.startswith("profile-") for part in rel.parts):
                continue
            digest.update(rel.as_posix().encode("utf-8") + b"\0" + f.read_bytes())
        return digest.hexdigest()

    def mask(arg):
        arg = str(arg)
        return arg.replace(tmp.as_uri(), "<TMP-URI>").replace(str(tmp), "<TMP>").replace(tmp.as_posix(), "<TMP>")

    def recorded(*args, **kwargs):
        argv = args[0] if args else kwargs.get("args")
        line = json.dumps({"i": count[0], "args": [mask(a) for a in argv],
                           "timeout": kwargs.get("timeout"), "tree": tree_hash()}, sort_keys=True)
        count[0] += 1
        with open(target, "a", encoding="utf-8", newline="\n") as fh:
            fh.write(line + "\n")
        if dry:
            return subprocess.CompletedProcess(argv, 0, stdout="", stderr="")
        return original(*args, **kwargs)

    subprocess.run = recorded


def unescape(s):
    for a, b in (("&quot;", '"'), ("&lt;", "<"), ("&gt;", ">"), ("&amp;", "&")):
        s = s.replace(a, b)
    return s


# Virtual time also runs on while a probe polls for real work (a module fetch, a file read),
# so a slow runner can spend a page's whole budget before the verdict lands. An idle page
# burns the rest of its budget in well under a second, so the slack costs no real time.
BUDGET_SCALE = 3

# The window sizes in these suites include the frame a full browser's headless mode takes out of
# --window-size. A headless shell has no frame, so it is taken off here and every page keeps the
# viewport the sizes were written for. Smaller windows are pills and pop-ups, passed as they are.
FRAME_W, FRAME_H = 16, 95
FRAMED_MIN_W, FRAMED_MIN_H = 500, 400


def viewport_window(browser, window_size):
    w, h = (int(n) for n in window_size.split(","))
    if not is_shell(browser) or w < FRAMED_MIN_W or h < FRAMED_MIN_H:
        return window_size
    return f"{w - FRAME_W},{h - FRAME_H}"


def _generated_page(uri):
    """The file behind a page address, but never one of the repository's own."""
    path = Path(url2pathname(urlsplit(uri).path))
    return path if path.is_file() and REPO not in path.resolve().parents else None


def run_chrome(browser, profile, window_size, budget_ms, uri, timeout, done_marker="<html", motion=False):
    budget_ms *= BUDGET_SCALE
    page = _generated_page(uri)
    if page and 'id="SMOKE"' in done_marker:
        feed_clock(page)

    def once(prof):
        return subprocess.run(
            [browser, *headless_args(browser), "--disable-gpu", "--no-first-run",
             f"--user-data-dir={prof}", "--allow-file-access-from-files",
             f"--window-size={viewport_window(browser, window_size)}", f"--virtual-time-budget={budget_ms}",
             # Transitions stand still under virtual time, so the pages run with reduced motion and
             # show every end state at once. "motion" is for a page that checks an animation itself; it
             # is asked for by name, because a Windows with animations off would switch it off too.
             "--force-prefers-no-reduced-motion" if motion else "--force-prefers-reduced-motion",
             "--dump-dom", uri],
            capture_output=True, text=True, encoding="utf-8", errors="replace", timeout=timeout)
    # On a loaded machine a headless start can hang or end without dumping the page. That is a
    # browser failure, not a page verdict (it hits a random page each time), so it gets exactly
    # one more run on a fresh profile. A caller whose page writes a verdict passes that verdict's
    # marker: headless Chrome now and then dumps a rendered page before its virtual time ran
    # out, which is the same browser failure. A page that finished is never run twice, and a
    # probe that really hangs fails on the second run as well.
    try:
        proc = once(profile)
        if done_marker in proc.stdout:
            return proc
    except subprocess.TimeoutExpired:
        pass
    try:
        return once(f"{profile}-retry")
    except subprocess.TimeoutExpired:
        # No dump at all: the caller counts one "no probe result", the other probes still run.
        return subprocess.CompletedProcess([browser], -1, stdout="", stderr="timed out")
