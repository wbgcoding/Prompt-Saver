"""Look and behaviour of the backups page, German, against tests/ui/tauri_stub.js.

  * retention: one table without group headings, column heads, an intro line with the time of
    measuring, seven rows with control and clean-up button each on one vertical line, rows at
    most 56 px high, the effect line as tooltip, focus kept after a change,
  * under 640 px a row takes two lines: name and button, then the control at full width.

Run:  python tests/ui/backup_page_test.py
Exit: 0 = clean, 1 = problems found. Skips cleanly when no Chromium is installed.
"""
import json
import os
import re
import shutil
import subprocess
import sys
import tempfile
from pathlib import Path

REPO = Path(__file__).resolve().parents[2]
HERE = Path(__file__).parent
sys.path.insert(0, str(REPO / "tests"))
from browser_path import find_browser, headless_args  # noqa: E402

BROWSER_FLAGS = (0x00004000 | 0x08000000) if os.name == "nt" else 0

# The page runs inside an iframe of the exact size (headless Chrome will not make its own
# window narrower than ~500 px) and the wrapper republishes the result.
WRAPPER = """<!doctype html><meta charset="utf-8">
<style>html,body{margin:0}iframe{border:0;display:block}</style>
<iframe id="f" src="%s" style="width:%dpx;height:%dpx"></iframe><pre id="SMOKE"></pre>
<script>
const f = document.getElementById("f");
const poll = () => {
  const r = f.contentDocument && f.contentDocument.getElementById("SMOKE");
  if (r && r.textContent) document.getElementById("SMOKE").textContent = r.textContent;
  else setTimeout(poll, 100);
};
f.addEventListener("load", poll);
</script>
"""

COMMON = """
const errs = [], info = [];
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const until = async (pred) => { for (let i = 0; i < 100 && !pred(); i++) await sleep(100); return pred(); };
const $ = (s, r = document) => r.querySelector(s);
const $$ = (s, r = document) => [...r.querySelectorAll(s)];
const box = (e) => e.getBoundingClientRect();
const near = (a, b) => Math.abs(a - b) <= 1;
const check = (ok, msg) => { if (!ok) errs.push(msg); };
const finish = () => {
  const pre = document.createElement("pre");
  pre.id = "SMOKE";
  pre.textContent = JSON.stringify({ errs, info });
  document.body.appendChild(pre);
};
const openPage = async () => {
  const cm = $("#confirm-modal");
  await until(() => !cm.classList.contains("hidden") || $("#grid")?.children.length);
  if (!cm.classList.contains("hidden")) { $("#confirm-cancel").click(); await sleep(300); }
  $("#gear").click();
  await sleep(150);
  $("#settings-backup-btn").click();
  await until(() => $$('#retention-panel [data-setting-row^="retention-"]').length === 7);
  await sleep(600);
};
const rows = () => $$('#retention-panel [data-setting-row^="retention-"]');
const row = (key) => $(`#retention-panel [data-setting-row="retention-${key}"]`);
"""

RETENTION = """
  await openPage();
  const order = "trash,copyHistory,clipInbox,recordings,discardedRecordings,tempExports,editStates";
  const got = rows().map((r) => r.dataset.settingRow.replace("retention-", "")).join(",");
  check(got === order, "row order: " + got);
  check(!$("#retention-panel .ret-group, #retention-panel .ret-group-title"), "group headings are still there");
  const colhead = $("#retention-panel .ret-colhead")?.textContent || "";
  check(colhead.includes("Daten") && colhead.includes("Wird behalten"), "column heads: " + colhead);
  const intro = $("#retention-panel .ret-intro")?.textContent || "";
  check(intro.includes("Hier legst du fest") && intro.includes("gemessen"), "intro line: " + intro);
  check(!$("#retention-panel .backup-split").title, "the section head still has a tooltip");

  const cells = rows().map((r) => $(".ret-cell", r));
  const btns = rows().map((r) => $(".retention-clean", r));
  if (cells.some((c) => !c)) { errs.push("a row has no control cell"); return; }
  check(cells.every((c) => near(box(c).right, box(cells[0]).right)), "control column is not one line");
  check(btns.every((b) => near(box(b).left, box(btns[0]).left) && near(box(b).width, box(btns[0]).width)), "buttons differ in place or width");
  check(btns.every((b) => b.scrollWidth <= b.clientWidth + 1), "a button label is cut");
  for (const r of rows()) {
    const key = r.dataset.settingRow.replace("retention-", "");
    info.push(`${key} h=${r.offsetHeight}`);
    check(r.offsetHeight <= 56, `${key}: row is ${r.offsetHeight} px high`);
    check(box($(".retention-clean", r)).left - box($(".ret-cell", r)).right >= 4, `${key}: control touches the button`);
    const fill = $(".ret-fill, select.retention-keep", r);
    if (fill) {
      check(near(fill.offsetWidth, 176), `${key}: control is ${fill.offsetWidth} px wide`);
      check(near(box(fill).right, box($(".ret-cell", r)).right), `${key}: control is not right aligned`);
    }
    const hint = $("p.sr-only", r);
    check(!!hint && r.title === hint.textContent, `${key}: effect line is not the tooltip`);
    check(!$(".ret-hint", r), `${key}: effect line is still visible`);
    const ctl = $("input, select", r);
    check(!ctl || ctl.getAttribute("aria-describedby") === hint?.id, `${key}: control does not name its effect line`);
  }
  const history = row("copyHistory");
  check($(".ret-unit", history)?.textContent === "Einträge", "copy history shows no unit");
  const input = $("input[type=number]", history);
  check(input.scrollWidth <= input.clientWidth + 1, "copy history number is cut");
  input.value = "1000000";
  check(input.scrollWidth <= input.clientWidth + 1, `a seven digit limit is cut (${input.scrollWidth} > ${input.clientWidth})`);
  input.value = "100";
  const label = (key) => $(".ret-label", row(key)).textContent;
  check(label("clipInbox") === "Kopien aus anderen Apps", "clip inbox name: " + label("clipInbox"));
  const amount = (key) => $(".ret-meta", row(key)).textContent;
  check(amount("clipInbox").startsWith("1 Element, "), "one item: " + amount("clipInbox"));
  check(amount("discardedRecordings") === "Nichts gespeichert", "no item: " + amount("discardedRecordings"));
  check($(".ret-cell", row("tempExports")).textContent === "60 Minuten", "fixed period: " + $(".ret-cell", row("tempExports")).textContent);

  const sel = $("select", row("trash"));
  sel.focus();
  sel.value = "7";
  sel.dispatchEvent(new Event("change", { bubbles: true }));
  await sleep(300);
  check(document.activeElement?.closest("[data-setting-row]")?.dataset.settingRow === "retention-trash", "focus left the changed control");
  check(row("trash").title.includes("7"), "tooltip did not follow the new value: " + row("trash").title);
"""

NARROW = """
  await openPage();
  for (const r of rows()) {
    const key = r.dataset.settingRow.replace("retention-", "");
    const name = box($(".ret-text", r)), btn = box($(".retention-clean", r)), cell = box($(".ret-cell", r));
    check(btn.top < name.bottom && btn.left >= name.right, `${key}: button is not beside the name`);
    check(cell.top >= Math.max(name.bottom, btn.bottom) - 1, `${key}: control is not below`);
    check(cell.width >= box(r).width - 2, `${key}: control line is ${cell.width} of ${box(r).width} px`);
    const fill = $(".ret-fill, select.retention-keep", r);
    if (fill) check(box(fill).width >= cell.width - 40, `${key}: control does not use the line (${box(fill).width})`);
    check(box(r).right <= document.documentElement.clientWidth, `${key}: row leaves the window`);
  }
"""

CASES = [
    ("retention", RETENTION, 1000, 800),
    ("retention-760", RETENTION, 760, 640),
    ("retention-narrow", NARROW, 600, 700),
]


def run(browser, tmp, name, body, w, h):
    probe = ("<script>(async () => {" + COMMON +
             "try {" + body + "} catch (e) { errs.push('probe: ' + (e && e.stack || e)); }"
             "finally { finish(); } })();</script>")
    page = tmp / "ui" / f"index-{name}.html"
    pre = '<script src="tauri_stub.js"></script>\n<script>SETTINGS.language = "de";</script>'
    page.write_text(
        (REPO / "ui" / "index.html").read_text(encoding="utf-8")
        .replace("<script", pre + "\n<script", 1)
        .replace("</body>", probe + "</body>"),
        encoding="utf-8")
    wrapper = tmp / f"wrap-{name}.html"
    wrapper.write_text(WRAPPER % (f"ui/{page.name}", w, h), encoding="utf-8")
    proc = subprocess.run(
        [browser, *headless_args(browser), "--disable-gpu", "--no-first-run",
         f"--user-data-dir={tmp / ('profile-' + name)}", "--allow-file-access-from-files",
         f"--window-size={max(w + 30, 520)},{h + 140}", "--virtual-time-budget=60000",
         "--dump-dom", wrapper.as_uri()],
        capture_output=True, text=True, encoding="utf-8", errors="replace", timeout=240,
        creationflags=BROWSER_FLAGS)
    m = re.search(r'<pre id="SMOKE">(\{.*?\})</pre>', proc.stdout, re.S)
    if not m:
        return ["no probe result"], []
    raw = m.group(1).replace("&quot;", '"').replace("&lt;", "<").replace("&gt;", ">").replace("&amp;", "&")
    data = json.loads(raw)
    return data["errs"], data["info"]


def main():
    browser = find_browser()
    if not browser:
        if os.environ.get("CI"):
            print("FAIL: no Chromium browser found on a CI runner")
            return 1
        print("SKIP: no Chromium browser found")
        return 0
    tmp = Path(tempfile.mkdtemp(prefix="ps-backup-page-"))
    failed = 0
    try:
        shutil.copytree(REPO / "ui", tmp / "ui")
        shutil.copy(HERE / "tauri_stub.js", tmp / "ui" / "tauri_stub.js")
        # `python tests/ui/backup_page_test.py narrow` runs the matching cases only
        for name, body, w, h in CASES:
            if sys.argv[1:] and not any(a in name for a in sys.argv[1:]):
                continue
            errs, info = run(browser, tmp, name, body, w, h)
            print(f"-- {name} ({w}x{h})")
            if os.environ.get("MINOR_VERBOSE"):
                print("   " + "; ".join(info))
            for e in errs:
                print(f"   FAIL: {e}")
            failed += len(errs)
            if not errs:
                print("   ok")
    finally:
        shutil.rmtree(tmp, ignore_errors=True)
    return 1 if failed else 0


if __name__ == "__main__":
    sys.exit(main())
