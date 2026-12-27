// The copy history list and the thumbnails it shares with the library (real source of
// ui/journal.js and ui/libraryThumbs.js in a node vm): every row of a prompt keeps its picture,
// a copy made elsewhere in the app reloads the open history, the count and the empty text fit
// the list, and no media is measured while the media details are switched off.
// Run:  node tests/ui/history_list_check.js      Exit: 0 = clean, 1 = problems.
const fs = require("fs");
const path = require("path");
const vm = require("vm");

const read = (rel) => fs.readFileSync(path.join(__dirname, "..", "..", "ui", rel), "utf8").replace(/\r\n/g, "\n")
  .replace(/^import .*$/gm, "").replace(/^export /gm, "");
const problems = [];
const check = (ok, msg) => { if (!ok) problems.push(msg); };
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

function el(tag) {
  const e = {
    tag, children: [], parent: null, className: "", dataset: {}, style: { setProperty() {} }, textContent: "", value: "", on: {},
    classList: { toggle() {}, add() {}, remove() {}, contains: () => false },
    setAttribute() {}, addEventListener(type, fn) { e.on[type] = fn; }, focus() {},
    // Appending moves a node, as in a browser.
    appendChild(c) { if (c.parent) c.parent.children = c.parent.children.filter((x) => x !== c); c.parent = e; e.children.push(c); return c; },
    append(...cs) { cs.forEach((c) => e.appendChild(c)); },
    all() { return e.children.flatMap((c) => [c, ...c.all()]); },
  };
  Object.defineProperty(e, "innerHTML", { get: () => "", set() { e.children.forEach((c) => { c.parent = null; }); e.children = []; } });
  return e;
}

function world({ log = [], inbox = [], usage = {}, mode = "new", flags = {} } = {}) {
  const els = new Map();
  const $ = (id) => (els.has(id) ? els.get(id) : (els.set(id, el("div")), els.get(id)));
  const calls = [];
  const listeners = {};
  const state = { log, inbox };
  const sandbox = {
    console, setTimeout, clearTimeout, $, document: { createElement: el, getElementById: () => null },
    prompts: ["p0", "p1", "p2", "p3", "p4"].map((id) => ({ id, name: `name ${id}`, text: id, image: "data:x" })),
    settings: { usage, last_used: {}, ui_texts: { journalSort: mode } },
    invoke: async (cmd) => { calls.push(cmd); return cmd === "recent_copies" ? state.log : cmd === "clip_inbox_list" ? state.inbox : null; },
    listen: (name, fn) => { listeners[name] = fn; },
    debounced: (fn) => { let timer = 0; const run = () => { clearTimeout(timer); timer = setTimeout(fn, 5); }; run.cancel = () => clearTimeout(timer); return run; },
    flag: (k) => flags[k] ?? k === "imagePreview", optFlag: () => false, val: () => 100, t: (k) => k,
    libraryEl: el("div"), libraryTab: "history", journalThumbCache: new Map(), JOURNAL_ROWS_MAX: 1000, LANG: "en",
    ICON_EDIT: "", ICON_TRASH: "", ICON_ADD_SQUARE: "", IMG_WAIT: "imgWait", PDF_EXT: /\.pdf$/i,
    putIcon() {}, makeKeyboardActivatable() {}, hasImage: (p) => !!p.image, imageOf: (p) => p.image || "", mediaKind: () => "",
    convertFileSrc: (s) => s, openLightbox() {}, _activeVidObs: null, _journalObs: null,
    assignJournalObs() {}, assignActiveVidObs() {}, IntersectionObserver: class { observe() {} disconnect() {} },
    tagsOn: () => false, notesOn: () => false, typeAllowed: () => true, attachSelectPicker() {}, wireSearchSuggest() {}, flipRows: (box, fn) => fn(),
    journalSortMode: (v) => v || "new", journalSortGroups: () => false, journalOrder: (rows) => rows,
    fmtStamp: () => "", fmtRelativeStamp: () => "", dynLocale: () => "en", swapIcon() {},
  };
  vm.createContext(sandbox);
  vm.runInContext([read("libraryThumbs.js"), read("journal.js"),
    "this.api = { renderJournal, loadJournal, bindJournal, maybeBackfillMediaMeta, search: (q) => { journalQuery = q; renderJournal(); } };"].join("\n"), sandbox);
  const body = $("journal-body");
  const rows = () => body.all().filter((e) => e.className.includes("journal-item"));
  const hint = () => body.all().find((e) => e.className === "hint")?.textContent;
  return { api: sandbox.api, $, calls, listeners, state, rows, hint };
}
const entries = (ids) => ids.map((id, i) => ({ id, ts: 1000 - i, rowid: i + 1 }));

(async () => {
  // A picture prompt copied three times keeps its thumbnail on every row, also on the next render.
  const a = world({ log: entries(["p0", "p0", "p0"]) });
  await a.api.loadJournal();
  for (const round of [1, 2]) {
    const have = a.rows().map((r) => r.all().filter((e) => e.className === "lib-thumb").length);
    check(have.join() === "1,1,1", `render ${round}: thumbnails per row of one prompt: ${have}`);
    a.api.renderJournal();
  }

  // A copy recorded elsewhere in the app reloads the open history.
  const b = world({ log: entries(["p0"]) });
  b.api.bindJournal();
  await b.api.loadJournal();
  b.state.log = entries(["p1", "p0"]);
  b.listeners["usage-changed"]?.({ payload: { id: "p1" } });
  await sleep(40);
  check(b.rows().length === 2, `usage-changed left the history at ${b.rows().length} row(s)`);
  // A reload that follows the event directly is not repeated afterwards.
  const before = b.calls.filter((c) => c === "recent_copies").length;
  b.listeners["usage-changed"]?.({ payload: { id: "p1" } });
  await b.api.loadJournal();
  await sleep(40);
  check(b.calls.filter((c) => c === "recent_copies").length === before + 1, "the history was loaded twice for one copy");

  // "Most used" counts prompts, not log entries.
  const usage = { p0: 9, p1: 8, p2: 7, p3: 6, p4: 5, gone: 3 };
  const c = world({ log: entries(Array.from({ length: 100 }, (_, i) => `p${i % 5}`)), usage, mode: "used" });
  await c.api.loadJournal();
  check(c.$("journal-count").textContent === "5", `most used count: "${c.$("journal-count").textContent}", want "5"`);
  c.api.search("name p1");
  check(c.$("journal-count").textContent === "libraryCount", "most used count while searching reads shown of all");

  // A filter without hits does not claim that nothing was ever copied.
  for (const [label, w] of [["recent", world({ log: entries(["p0"]) })], ["used", world({ usage: { p0: 1 }, mode: "used" })]]) {
    await w.api.loadJournal();
    w.api.search("zzz");
    check(w.hint() === "libraryNoResults", `${label}: empty search reads ${w.hint()}`);
  }
  const d = world();
  await d.api.loadJournal();
  check(d.hint() === "journalEmpty", `no entries at all reads ${d.hint()}`);

  // Media details off: nothing is measured, and switching them on measures at once.
  const flags = { mediaMeta: false };
  const m = world({ flags });
  const video = { id: "v", file_path: "C:/a.mp4" };
  m.api.maybeBackfillMediaMeta(video, () => {});
  check(!m.calls.includes("backfill_media_meta"), "media was measured although the details are off");
  flags.mediaMeta = true;
  m.api.maybeBackfillMediaMeta(video, () => {});
  check(m.calls.includes("backfill_media_meta"), "switching the details on does not measure");

  if (problems.length) {
    console.error(problems.join("\n"));
    process.exit(1);
  }
  console.log("history list check: ok");
})().catch((e) => { console.error(e); process.exit(1); });
