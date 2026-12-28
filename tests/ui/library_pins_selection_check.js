// Pinned searches and the batch bar (real source of ui/recentSearches.js, ui/tags.js,
// ui/librarySearch.js and ui/libraryBatch.js in a node vm): a renamed or merged tag takes its
// pins along, a pin whose tag is gone finds nothing, the bar says how many selected prompts are
// not listed, and a free colour lands on the prompts that were selected when it was picked.
// Run:  node tests/ui/library_pins_selection_check.js      Exit: 0 = clean, 1 = problems.
const fs = require("fs");
const path = require("path");
const vm = require("vm");

const read = (rel) => fs.readFileSync(path.join(__dirname, "..", "..", "ui", rel), "utf8").replace(/\r\n/g, "\n")
  .replace(/^import .*$/gm, "").replace(/^export /gm, "");
function block(src, marker) {
  const start = src.indexOf(marker);
  if (start === -1) throw new Error(`could not find (source text changed?): ${marker}`);
  let depth = 0;
  for (let i = src.indexOf("{", src.indexOf(")", start)); i < src.length; i++) {
    if (src[i] === "{") depth++;
    else if (src[i] === "}" && --depth === 0) return src.slice(start, i + 1);
  }
  throw new Error(`unbalanced braces after: ${marker}`);
}
const problems = [];
const check = (ok, msg) => { if (!ok) problems.push(msg); };
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

function el() {
  const e = {
    children: [], className: "", dataset: {}, textContent: "", value: "", on: {}, disabled: false,
    classList: { toggle() {}, add() {}, remove() {}, contains: () => false },
    setAttribute() {}, addEventListener(type, fn) { e.on[type] = fn; }, focus() {}, querySelectorAll: () => [],
    appendChild(c) { e.children.push(c); return c; }, append(...cs) { e.children.push(...cs); },
    all() { return e.children.flatMap((c) => [c, ...c.all()]); },
  };
  Object.defineProperty(e, "innerHTML", { get: () => "", set() { e.children = []; } });
  return e;
}

const els = new Map();
const $ = (id) => (els.has(id) ? els.get(id) : (els.set(id, el()), els.get(id)));
const state = {};
const flags = { searchSuggest: true, tags: true };
let answer = "";
let toastUndo = null;
const picks = [];
const sandbox = {
  console, setTimeout, clearTimeout, $, LANG: "en", document: { createElement: el },
  prompts: [], settings: {}, flag: (k) => !!flags[k], val: () => 10, toast() {}, errToast(e) { problems.push(String(e)); },
  stateText: (k) => state[k] || "", saveState: (k, v) => { state[k] = v; },
  t: (k) => (k.startsWith("selectedCount") ? `${k} {n} {h}` : k), txt: () => "",
  invoke: async () => ({}), writeState: (write) => write(), assignSettings() {}, undoToast: (msg, fn) => { toastUndo = fn; },
  tagsOn: () => flags.tags, tagKey: (n) => String(n).trim().toLowerCase(), allTags: () => [...new Set(sandbox.prompts.flatMap((p) => p.tags || []))],
  tagUsage: () => new Map(), tagChipEl: (name) => { const c = el(); c.textContent = name; return c; }, openTagManager() {},
  putIcon() {}, ICON_EDIT: "", ICON_MERGE: "", ICON_TRASH: "", confirmDialog: async () => answer,
  invalidateLibrarySearch() {}, renderGrid: async () => {}, renderLibrary() {}, flipRows: (box, fn) => fn(),
  assignLibQuery(v) { sandbox.libQuery = v; }, libQuery: "", libTags: new Set(), libDeadTags: new Set(),
  libSelected: new Set(), gridSelected: new Set(), libDisplayOrder: [], partial: false, libraryHitsPartial: () => sandbox.partial,
  COLORS: ["a"], buildSwatches(wrap, cur, run, custom) { picks.push((color) => custom(null, "").call(null, color)); },
  openColorPop(anchor, cur, onPick) { sandbox.lastPick = onPick; },
};
sandbox.buildSwatches = (wrap, cur, run, custom) => { custom(null, ""); picks.push(sandbox.lastPick); };
vm.createContext(sandbox);
const tags = read("tags.js");
const batch = read("libraryBatch.js");
const search = read("librarySearch.js");
vm.runInContext([
  read("recentSearches.js"),
  "let _lastTagFilterSig = null;",
  block(tags, "function renderTagFilter("), block(tags, "function renderTagBar("),
  block(tags, "function mergeTagWithUndo("), "async " + block(tags, "function undoTagMerge("),
  block(tags, "function renderTagManager("),
  block(search, "function applyPinnedSearch("), block(search, "function tagMatches("),
  block(batch, "function updateBatchBar("),
  (batch.match(/^let batchColorDebounce.*$/m) || [""])[0],
  block(batch, "function buildBatchColors("),
  "const colorCalls = []; const doBatch = async (a, extra, ids) => colorCalls.push(['lib', ids && [...ids], extra.color]);",
  "const doGridBatch = async (a, extra, ids) => colorCalls.push(['grid', ids && [...ids], extra.color]);",
  "this.api = { pinSearch, pinnedList, applyPinnedSearch, tagMatches, renderTagFilter, renderTagManager, mergeTagWithUndo, updateBatchBar, buildBatchColors, colorCalls };",
].join("\n").replace(/^function (undoTagMerge|mergeTagWithUndo)/gm, "async function $1").replace("async async", "async"), sandbox);
const api = sandbox.api;
const pins = () => api.pinnedList().map((p) => p.tags.join("+")).join(" ");
const found = () => sandbox.prompts.filter((p) => api.tagMatches(p)).map((p) => p.id).join();
const setTags = (...lists) => { sandbox.prompts.length = 0; lists.forEach((l, i) => sandbox.prompts.push({ id: `p${i}`, tags: l })); };

(async () => {
  // Merge carries the pins along, the undo brings them back.
  setTags(["a"], ["b"], ["c"]);
  api.pinSearch({ tags: ["b"] });
  api.pinSearch({ tags: ["a", "c"] });
  api.pinSearch({ tags: ["a"] });
  await api.mergeTagWithUndo("a", "b", async () => {});
  check(pins() === "b b+c", `pins after the merge: ${pins()}`);
  await toastUndo();
  check(pins() === "a a+c b", `pins after the undo: ${pins()}`);

  // So does a rename in the tag manager.
  setTags(["a"], ["c"]);
  api.renderTagManager();
  answer = "z";
  await $("tag-modal-list").all().find((e) => e.dataset.act === "rename").on.click();
  check(pins() === "z c+z b", `pins after the rename: ${pins()}`);

  // A pin whose tag is gone finds nothing and keeps a chip that switches it off.
  setTags(["x"], []);
  api.applyPinnedSearch({ tags: ["gone"] });
  api.renderTagFilter();
  check(found() === "", `a pin with a deleted tag lists: ${found()}`);
  const chip = $("library-tagbar").all().find((e) => e.textContent === "gone");
  check(!!chip, "the gone tag has no chip");
  chip?.on.click();
  api.renderTagFilter();
  check(found() === "p0,p1", `after the chip click: ${found()}`);
  flags.tags = false;
  api.applyPinnedSearch({ tags: ["x"] });
  api.renderTagFilter();
  check(found() === "", `a tag pin with tags switched off lists: ${found()}`);
  api.applyPinnedSearch({ tags: [] });
  check(found() === "p0,p1", "a pin without tags is narrowed by the one before");
  flags.tags = true;

  // The bar says how many selected prompts are not in the list.
  ["p0", "p1", "p2"].forEach((id) => sandbox.libSelected.add(id));
  sandbox.libDisplayOrder = ["p0"];
  api.updateBatchBar();
  check($("lib-batch-count").textContent === "selectedCountHidden 3 2", `batch bar: ${$("lib-batch-count").textContent}`);
  sandbox.partial = true;
  api.updateBatchBar();
  check($("lib-batch-count").textContent === "selectedCount 3 0", `batch bar with partial hits: ${$("lib-batch-count").textContent}`);

  // A free colour keeps the ids of the moment its picker was opened, one timer per bar.
  sandbox.gridSelected.add("g1");
  api.buildBatchColors("lib-batch-colors");
  api.buildBatchColors("grid-batch-colors");
  picks[0]("#111");
  picks[1]("#222");
  sandbox.libSelected.clear();
  sandbox.gridSelected.clear();
  await sleep(260);
  const got = JSON.stringify(api.colorCalls);
  check(got === JSON.stringify([["lib", ["p0", "p1", "p2"], "#111"], ["grid", ["g1"], "#222"]]), `colour calls: ${got}`);

  if (problems.length) {
    console.error(problems.join("\n"));
    process.exit(1);
  }
  console.log("library pins and selection check: ok");
})().catch((e) => { console.error(e); process.exit(1); });
