"""Look and behaviour of the backups page, German, against tests/ui/tauri_stub.js.

  * retention: one table without group headings, column heads, an intro line with the time of
    measuring, seven rows with control and clean-up button each on one vertical line, rows at
    most 56 px high, the effect line as tooltip, focus kept after a change,
  * under 640 px a row takes two lines: name and button, then the control at full width,
  * snapshot list: months fold completely, the newest starts open with three rows and a
    "show more" button, a delete keeps the month state and moves the focus on,
  * the list is a section of its own above troubleshooting: open by default, counted in its
    title, shown after a new backup and opened by the settings search.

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
from browser_path import feed_clock, find_browser, headless_args  # noqa: E402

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
    check(hint?.offsetParent === r, `${key}: the effect line is placed outside its row`);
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

# 14 snapshots over three months (9 / 4 / 1), newest first.
FIXTURE = """
  const snap = (day) => ({ name: day + "_09-15-00", size: 1000000, prompts: 3, items: [] });
  const days = (month, n) => Array.from({ length: n }, (_, i) => snap(`2026-${month}-${String(20 - i).padStart(2, "0")}`));
  window.__BACKUPS_TEST__ = [...days("11", 9), ...days("10", 4), ...days("09", 1)];
"""

MONTHS = FIXTURE + """
  await openPage();
  const host = $("#backup-list-host");
  const heads = () => $$(".backup-group-head", host);
  const group = (i) => $$(".backup-group-rows", host)[i];
  const shown = (i) => $$(".backup-row", group(i)).filter((r) => r.offsetHeight > 0).length;
  const more = (i) => $(".backup-more", group(i));
  if (heads().length !== 3 || !group(0)) { errs.push("month heads: " + heads().length); return; }
  check(heads().every((h) => h.tagName === "BUTTON" && h.type === "button" && h.parentElement.tagName === "H4"), "a month head is no button inside a heading");
  check(heads().map((h) => h.getAttribute("aria-expanded")).join() === "true,false,false", "start state: " + heads().map((h) => h.getAttribute("aria-expanded")));
  check(group(0).getAttribute("role") === "group" && group(0).getAttribute("aria-labelledby") === heads()[0].id, "the rows are not a group named by the head");
  check(heads()[0].textContent.includes("November 2026") && $(".backup-group-count", heads()[0]).textContent === "9", "head: " + heads()[0].textContent);
  check(/MB/.test($(".backup-group-size", heads()[0])?.textContent || ""), "head shows no total size");
  check(!!$("svg", heads()[0]), "head has no chevron");
  check(shown(0) === 3, "newest month shows " + shown(0) + " rows");
  check(more(0)?.textContent === "6 weitere anzeigen", "button: " + more(0)?.textContent);
  check($$(".backup-row", group(1)).length === 0, "a closed month already built its rows");

  heads()[1].click(); await sleep(600);
  check(shown(1) === 3 && more(1)?.textContent === "1 weitere anzeigen", "a month of four shows " + shown(1) + " rows, button: " + more(1)?.textContent);
  heads()[1].click(); await sleep(600);
  check(group(1).classList.contains("hidden") && heads()[1].getAttribute("aria-expanded") === "false", "the second month does not fold");

  more(0).click(); await sleep(600);
  check(shown(0) === 9 && more(0).textContent === "Weniger anzeigen", `after show more: ${shown(0)} rows, ${more(0).textContent}`);
  more(0).click(); await sleep(600);
  check(shown(0) === 3 && more(0).textContent === "6 weitere anzeigen", "show less left " + shown(0) + " rows");
  more(0).click(); await sleep(600);

  const del = () => $$(".backup-row .danger-btn", group(0));
  del()[4].focus(); del()[4].click(); del()[4].click();
  await until(() => $$(".backup-row", group(0)).length === 8); await sleep(600);
  check(shown(0) === 8, "after one delete the month shows " + shown(0) + " rows");
  check(document.activeElement === del()[4], "focus is not on the next row's delete button");
  del()[7].focus(); del()[7].click(); del()[7].click();
  await until(() => $$(".backup-row", group(0)).length === 7); await sleep(600);
  check(document.activeElement === heads()[0], "after deleting the last row the focus is not on the month head");

  heads()[0].click(); await sleep(600);
  check(group(0).classList.contains("hidden"), "the open month does not fold completely");
  $("#settings-close").click(); await sleep(400);
  $("#gear").click(); await sleep(200); $("#settings-backup-btn").click(); await sleep(900);
  check(heads()[0].getAttribute("aria-expanded") === "true" && shown(0) === 3, "reopening the dialog does not start afresh");

  // Dragging a prompt onto the grid from a library raised over the statistics closes the
  // settings too: that is a close like any other.
  heads()[0].click(); await sleep(600);
  const lib = await import("./libraryList.js");
  document.body.classList.add("library-front");
  lib.dropLibraryFront(true);
  check($("#settings").classList.contains("hidden"), "the settings stayed open behind the grid");
  $("#gear").click(); await sleep(200); $("#settings-backup-btn").click(); await sleep(900);
  check(heads()[0].getAttribute("aria-expanded") === "true", "a month stayed folded over a close from the library");
"""

NO_DATE = FIXTURE + """
  window.__BACKUPS_TEST__.unshift({ name: "manual-copy", size: 5, prompts: 1, items: [] });
  window.__BACKUPS_TEST__.push({ name: "0-copy", size: 5, prompts: 1, items: [] });
  await openPage();
  const heads = $$("#backup-list-host .backup-group-head");
  check(heads.length === 4, "one unreadable name switched the months off: " + heads.length);
  check(heads.at(-1)?.textContent.includes("Ohne Datum"), "last group: " + heads.at(-1)?.textContent);
  // Names without a date sort to either end: the figures come from the readable ones.
  const card = $("#backup-panel .backup-overview-cards .stat-card");
  check(!!$(".dt-date", card), "newest card: " + card.textContent);
  const badges = $$("#backup-list-host .backup-badge");
  check(badges.length === 1 && badges[0].closest(".backup-row").textContent.includes("20.11.2026"), "newest badges: " + badges.length);
  const details = $("#settings-backup .backup-details").textContent;
  check(details.includes("20.9.2026") && details.includes("61"), "oldest and span: " + details);
"""

SECTION = FIXTURE + """
  await openPage();
  const host = $("#backup-list-host");
  const trouble = $("#troubleshooting-body");
  check(!host.closest("#troubleshooting-body"), "the list is still inside troubleshooting");
  const order = [...$("#settings-backup").children].map((e) => e.id).join();
  check(order === "backup-panel,retention-panel,backup-list-host,troubleshooting-panel", "section order: " + order);
  check(trouble.classList.contains("hidden") && !!$("#storage-panel", trouble), "troubleshooting does not start closed around the storage panel");
  const head = () => $(".backup-list-head", host);
  const title = () => head()?.textContent;
  const shown = () => $$(".backup-row", host).filter((r) => r.offsetHeight > 0);
  check(head()?.classList.contains("open"), "the list does not start open");
  check(title() === "Sicherungen (14)", "title: " + title());
  check(shown().length === 3, "rows shown at the start: " + shown().length);

  const del = $(".backup-row .danger-btn", host);
  del.click(); del.click();
  await until(() => title() === "Sicherungen (13)"); await sleep(600);
  check(title() === "Sicherungen (13)", "title after a delete: " + title());
  check(trouble.classList.contains("hidden"), "a delete opened troubleshooting");

  $(".backup-group-head", host).click(); await sleep(600);
  head().click(); await sleep(600);
  check(shown().length === 0, "the section does not close");
  $("#backup-panel .backup-now-btn").click();
  await until(() => title() === "Sicherungen (14)"); await sleep(900);
  check(title() === "Sicherungen (14)", "title after a new backup: " + title());
  check(head().classList.contains("open"), "a new backup leaves the section closed");
  check(!!shown()[0]?.querySelector(".backup-badge") && shown()[0].textContent.includes("21"), "the new backup is not visible");
  check(trouble.classList.contains("hidden"), "a new backup opened troubleshooting");

  head().click(); await sleep(600);
  $("#settings-close").click(); await sleep(400);
  const search = await import("./settingsSearch.js");
  const entry = search.SETTINGS_DIRECTORY.find((e) => e.key === "backup-list");
  if (!entry) { errs.push("the settings search has no entry for the list"); return; }
  check(search.settingsDirectoryHit(entry, "sicherungen"), "the entry does not match its name");
  await search.openSettingsDirectoryEntry(entry);
  await sleep(300);
  check(head().classList.contains("open") && shown().length === 3, "the search hit does not open the list: " + shown().length);
  check(head().classList.contains("settings-search-hit"), "the search hit does not mark the section");
  check(trouble.classList.contains("hidden"), "the search hit opened troubleshooting");
  // Nothing inside the dialog may make the area behind it scroll: a scroll into view (or the
  // wheel) would push the dialog off the window.
  const overlay = $("#settings");
  const loose = [...overlay.querySelectorAll(".sr-only")].filter((el) => el.offsetParent === overlay);
  check(!loose.length, "hidden lines are placed outside the dialog: " + loose.map((el) => el.parentElement.className).join(", "));
  check(overlay.scrollHeight <= overlay.clientHeight, "the area behind the dialog scrolls: " + overlay.scrollHeight);
  $("#backup-list-host").scrollIntoView({ block: "start" }); await sleep(300);
  check(overlay.scrollTop === 0, "a scroll into view pushes the dialog up by " + overlay.scrollTop);
"""

# The cached figures say 40 copies, a fresh measurement says 41.
REMEASURED = """
  window.__FRESH_COPIES__ = 41;
  await openPage();
  await until(() => $(".ret-meta", row("copyHistory")).textContent.startsWith("41"));
  check($(".ret-meta", row("copyHistory")).textContent.startsWith("41"), "opening the page shows old figures: " + $(".ret-meta", row("copyHistory")).textContent);
"""

REFUSED = """
  await openPage();
  const select = () => $("select", row("trash"));
  const count = () => $("input[type=number]", row("copyHistory"));
  const before = { kept: select().value, tip: row("trash").title, entries: count().value };
  window.__REFUSE_SAVE__ = true;
  select().value = "7";
  select().dispatchEvent(new Event("change", { bubbles: true }));
  count().value = "500";
  count().dispatchEvent(new Event("change", { bubbles: true }));
  await sleep(600);
  check(select().value === before.kept, `a refused period stays in the select: ${select().value}, stored ${before.kept}`);
  check(row("trash").title === before.tip, "tooltip kept the refused period: " + row("trash").title);
  check(count().value === before.entries, `a refused limit stays in the field: ${count().value}, stored ${before.entries}`);
"""

# A delete and a new backup the stub really carries out, and a save it can refuse.
DELETES = """<script>(() => {
  const real = window.__TAURI__.core.invoke;
  window.__TAURI__.core.invoke = async (cmd, args, opts) => {
    if (cmd === "set_ui_value" && window.__REFUSE_SAVE__) throw "readonly";
    if (cmd === "retention_overview" && args.force && window.__FRESH_COPIES__) {
      const fresh = await real(cmd, args, opts);
      fresh.items.find((i) => i.key === "copyHistory").count = window.__FRESH_COPIES__;
      return fresh;
    }
    if (cmd === "delete_backup") window.__BACKUPS_TEST__ = window.__BACKUPS_TEST__.filter((b) => b.name !== args.name);
    if (cmd === "create_backup") window.__BACKUPS_TEST__.unshift({ name: "2026-11-21_10-00-00", size: 1000000, prompts: 3, items: [] });
    return real(cmd, args, opts);
  };
})();</script>"""

CASES = [
    ("retention", RETENTION, 1000, 800),
    ("retention-760", RETENTION, 760, 640),
    ("retention-narrow", NARROW, 600, 700),
    ("remeasured", REMEASURED, 1000, 800),
    ("refused", REFUSED, 1000, 800),
    ("months", MONTHS, 1000, 800),
    ("months-no-date", NO_DATE, 1000, 800),
    ("section", SECTION, 1000, 800),
]


def run(browser, tmp, name, body, w, h):
    probe = ("<script>(async () => {" + COMMON +
             "try {" + body + "} catch (e) { errs.push('probe: ' + (e && e.stack || e)); }"
             "finally { finish(); } })();</script>")
    page = tmp / "ui" / f"index-{name}.html"
    pre = '<script src="tauri_stub.js"></script>\n<script>SETTINGS.language = "de";</script>' + DELETES
    page.write_text(
        (REPO / "ui" / "index.html").read_text(encoding="utf-8")
        .replace("<script", pre + "\n<script", 1)
        .replace("</body>", probe + "</body>"),
        encoding="utf-8")
    feed_clock(page)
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
