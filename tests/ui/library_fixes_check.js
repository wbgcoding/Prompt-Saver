// Library and grid follow-up behaviour (real extracted source of ui/*.js in node vms).
// Run:  node tests/ui/library_fixes_check.js      Exit: 0 = clean, 1 = problems.
// UI_CHECK_DIR points it at another copy of ui/.
const fs = require("fs");
const path = require("path");
const vm = require("vm");

const UI = process.env.UI_CHECK_DIR || path.join(__dirname, "..", "..", "ui");
const read = (rel) => fs.readFileSync(path.join(UI, rel), "utf8").replace(/\r\n/g, "\n");
const stripExport = (s) => s.replace(/^export /, "");

// The text from `marker` to the end of the brace block that follows its parameter list.
function extractBlock(src, marker) {
  const start = src.indexOf(marker);
  if (start === -1) throw new Error(`could not find (source text changed?): ${marker}`);
  let i = src.indexOf("(", start), depth = 0;
  for (; i < src.length; i++) {
    if (src[i] === "(") depth++;
    else if (src[i] === ")" && --depth === 0) break;
  }
  if (marker.endsWith("{")) i = start + marker.length - 1;
  else i = src.indexOf("{", i);
  for (depth = 0; i < src.length; i++) {
    if (src[i] === "{") depth++;
    else if (src[i] === "}" && --depth === 0) break;
  }
  return src.slice(start, i + 1);
}
const fn = (file, name) => stripExport(extractBlock(read(file), name));

const problems = [];
const check = (ok, msg) => { if (!ok) problems.push(msg); };
const classList = () => {
  const set = new Set();
  return {
    set, contains: (c) => set.has(c), add: (c) => set.add(c), remove: (c) => set.delete(c),
    toggle(c, on) { if (on ?? !set.has(c)) set.add(c); else set.delete(c); },
  };
};
const plainEl = () => ({ style: { setProperty() {} }, dataset: {}, classList: classList(), children: [], value: "", textContent: "", appendChild(c) { this.children.push(c); return c; } });

// ---- A grid redraw drops the ticks of tiles that are no longer on it
async function checkGridSelectionPruned() {
  const gridEl = plainEl();
  let tiles = [];
  Object.defineProperty(gridEl, "innerHTML", { set() { tiles = []; } });
  gridEl.appendChild = (frag) => { tiles = frag.children.flatMap((cell) => cell.children); };
  gridEl.querySelectorAll = () => tiles;
  const els = new Map();
  const view = { id: "v", color: "", cols: 2, rows: 1, members: ["a", "b"] };
  let layout = { a: [0, 0], b: [1, 0] };
  const bar = { updates: 0 };
  const sandbox = {
    gridEl, gridSelected: new Set(["a", "b"]),
    $: (id) => els.get(id) || (els.set(id, plainEl()), els.get(id)),
    document: { documentElement: plainEl(), body: plainEl(), createDocumentFragment: plainEl, createElement: plainEl },
    prompts: [{ id: "a" }, { id: "b" }],
    hideTileTip() {}, armVaultRelock() {}, activeView: () => view, normalizeLayout: () => false, layoutOf: () => layout,
    val: () => 8, foldersOfView: () => [], flag: () => false, isArchived: () => false, cellKey: (c, r) => `${c},${r}`,
    placedPrompts: (l) => sandbox.prompts.filter((p) => l[p.id]), gridMemberIds: () => [],
    buildTile: (p) => ({ dataset: { id: p.id } }), t: (k) => k, syncBannerStack() {}, pruneVideoCache() {}, pruneThumbCache() {}, redrawKbFocus() {},
    libThumbCache: {}, journalThumbCache: {}, renderViews() {}, fitAllTiles() {}, resumeDragVideos() {}, refreshTileFolderPop() {},
    updateGridBatchBar: () => { bar.updates++; }, pruneChain() {},
  };
  sandbox.document.body.classList.add("grid-selecting");
  vm.createContext(sandbox);
  const batch = read("libraryBatch.js");
  const prune = batch.includes("function pruneGridSelection(") ? fn("libraryBatch.js", "export function pruneGridSelection(") : "function pruneGridSelection() {}";
  vm.runInContext(`let renderGridSeq = 0, renderGridNewest = null;\n${prune}\n${fn("views.js", "export async function renderGrid(")}\nthis.render = renderGrid;`, sandbox);
  await sandbox.render(true);
  check(sandbox.gridSelected.size === 2 && bar.updates === 0, `a redraw keeps the ticks of tiles still shown (got ${[...sandbox.gridSelected]})`);
  layout = { b: [1, 0] };
  await sandbox.render(true);
  check([...sandbox.gridSelected].join() === "b", `a tile that left the grid leaves the selection (got ${[...sandbox.gridSelected]})`);
  check(bar.updates === 1, `the grid batch bar follows (updates ${bar.updates})`);
  layout = {};
  await sandbox.render(true);
  check(sandbox.gridSelected.size === 0 && !sandbox.document.body.classList.contains("grid-selecting"), "the last tick gone ends the grid selection state");
}

// ---- A deleted prompt leaves the library selection, whichever route deleted it
async function checkDeletedLeavesSelection() {
  const batch = read("libraryBatch.js");
  const bar = { updates: 0 };
  const sandbox = {
    libSelected: new Set(["a", "b", "c"]), libLastId: "a", prompts: [{ id: "a", text: "x" }],
    invoke: async () => true, writeState: (write) => write(), errToast() {}, undoToast() {}, t: (k) => k, restoreBatchDelete() {},
    updateBatchBar: () => { bar.updates++; }, pruneChain() {},
    assignLibLastId: (v) => { sandbox.libLastId = v; },
  };
  vm.createContext(sandbox);
  const drop = batch.includes("function dropFromLibSelection(") ? fn("libraryBatch.js", "export function dropFromLibSelection(") : "function dropFromLibSelection() {}";
  vm.runInContext(`const trashing = new Set();\n${drop}\n${fn("libraryBatch.js", "export async function trashPromptWithUndo(")}\nthis.trash = trashPromptWithUndo;`, sandbox);
  await sandbox.trash("a", "");
  check([...sandbox.libSelected].join() === "b,c", `a single delete unticks the prompt (got ${[...sandbox.libSelected]})`);
  check(bar.updates === 1 && sandbox.libLastId === null, "the library batch bar and the range anchor follow");

  Object.assign(sandbox, {
    assignSettings() {}, assignPrompts() {}, closeCompareView() {}, renderViews() {}, renderGrid: async () => {},
    renderLibrary() {}, scanDupes() {}, libraryEl: { classList: classList() },
  });
  vm.runInContext(`${fn("management.js", "async function keepOneDupRun(")}\nthis.keep = keepOneDupRun;`, sandbox);
  await sandbox.keep(["b"]);
  check([...sandbox.libSelected].join() === "c", `deleting the other duplicate unticks it (got ${[...sandbox.libSelected]})`);
}

// ---- A batch change keeps the paged rows and the scroll position, like the same change on one row
async function checkBatchKeepsPlace() {
  const places = [];
  const kept = (options) => places.push(!!options?.keepPlace);
  const sandbox = {
    libSelected: new Set(["a"]), prompts: [{ id: "a" }], libraryEl: { classList: classList() },
    mirrorBatch: async () => true, assignGridDirty() {}, renderViews() {}, updateBatchBar() {}, glideLibrary: kept,
    invoke: async () => ({ prompts: [], settings: {} }), assignPrompts() {}, assignSettings() {}, errToast() {},
    adoptRestored() {}, renderGrid: async () => {}, tagKey: (s) => s, invalidateLibrarySearch() {}, writeState: (write) => write(),
  };
  vm.createContext(sandbox);
  const names = ["export async function doBatch(", "export async function restoreBatchDelete(", "export async function restoreBatchTag("];
  vm.runInContext(names.map((n) => fn("libraryBatch.js", n)).join("\n") + "\nthis.batch = doBatch; this.undoDelete = restoreBatchDelete; this.undoTag = restoreBatchTag;", sandbox);
  await sandbox.batch("color", { color: "#fff" });
  await sandbox.undoTag("tag-remove", ["a"], "x");
  await sandbox.undoDelete(["a"], [{ id: "a" }]);
  await sandbox.undoDelete(["a"], null);
  check(places.length === 4 && places.every(Boolean), `a batch change and its undos keep the place (got ${places})`);
}

// ---- A batch delete during a partly answered search asks again instead of counting the loaded hits
async function checkBatchDeletePartialSearch() {
  const run = async (partial) => {
    const seen = { renders: [], counts: [] };
    const rows = [{ dataset: { id: "a" }, remove() {} }];
    const sandbox = {
      libSelected: new Set(["a"]), prompts: [{ id: "b" }], libDisplayOrder: ["a", "b"], libItems: [{ id: "a" }, { id: "b" }],
      libShown: 2, libLastId: null, $: () => ({ querySelectorAll: () => rows }), flipRows: (box, change) => change(),
      mirrorBatch: async () => true, assignGridDirty() {}, assignLibDisplayOrder: (v) => { sandbox.libDisplayOrder = v; },
      assignLibShown() {}, assignLibItems() {}, assignLibLastId() {}, updateBatchBar() {}, libMatches: () => true,
      libraryHitsPartial: () => partial, renderLibrary: (o) => seen.renders.push(!!o?.keepPlace),
      updateLibraryCount: (n) => seen.counts.push(n), pruneChain() {},
    };
    vm.createContext(sandbox);
    vm.runInContext(`${fn("libraryBatch.js", "export async function doBatch(")}\nthis.batch = doBatch;`, sandbox);
    await sandbox.batch("delete", {}, ["a"]);
    return seen;
  };
  const partial = await run(true);
  check(partial.renders.join() === "true" && !partial.counts.length, `a partly answered search is asked again (renders ${partial.renders}, counts ${partial.counts})`);
  const whole = await run(false);
  check(!whole.renders.length && whole.counts.join() === "1", `a complete list only recounts (renders ${whole.renders}, counts ${whole.counts})`);
}

// ---- The grid size box: Escape puts the value back, a value typed afterwards still applies
function checkGridPickerEscape() {
  const on = {}, onDoc = {};
  const doc = { activeElement: null, addEventListener: (type, f) => { onDoc[type] = f; } };
  const input = {
    value: "4", addEventListener: (type, f) => { on[type] = f; },
    focus() { doc.activeElement = input; on.focus(); },
    blur() { doc.activeElement = null; on.blur(); },
  };
  const applied = [];
  const sandbox = {
    document: doc,
    popInput: null, popApply: null,
    renderNumPop() {}, placePopover() {}, clampGrid: (v) => Math.max(1, v),
    numPop: { classList: classList() },
  };
  input.getBoundingClientRect = () => ({});
  vm.createContext(sandbox);
  vm.runInContext(["export function openNumPop(", "export function closeNumPop(", "export function attachGridPicker("]
    .map((n) => fn("views.js", n)).join("\n") + "\nthis.attach = attachGridPicker;", sandbox);
  sandbox.attach(input, () => applied.push(input.value));
  const wheel = () => on.wheel({ preventDefault() {}, deltaY: 1 });
  // The document hears a key first, in its capture phase.
  const key = (k) => {
    let stopped = false;
    const e = { key: k, preventDefault() {}, stopImmediatePropagation() { stopped = true; } };
    onDoc.keydown?.(e);
    if (!stopped) on.keydown(e);
  };

  input.focus();
  wheel(); wheel();
  key("Escape");
  check(input.value === "4" && !applied.length, `Escape puts the value of before back (box ${input.value}, applied ${applied})`);
  input.blur();
  check(!applied.length, "leaving the box after Escape applies nothing");

  input.value = "3"; on.input();
  key("Enter");
  check(applied.join() === "3", `a value typed after Escape applies on Enter (applied ${applied})`);
  on.blur();
  check(applied.length === 1, "and only once");

  applied.length = 0;
  wheel();
  key("Escape");
  check(input.value === "3", `a wheel step that opened the picker is undone too (box ${input.value})`);
  on.focus();
  wheel();
  key("Enter");
  check(applied.join() === "4", `a picked value still applies (applied ${applied})`);

  // The wheel over a box nobody clicked: it takes the focus, so leaving it applies and closes.
  applied.length = 0;
  doc.activeElement = null;
  wheel(); wheel();
  check(doc.activeElement === input, "the wheel focuses the box it changes");
  if (doc.activeElement === input) input.blur();
  check(applied.join() === "6" && sandbox.numPop.classList.contains("hidden"), `leaving the box applies the wheel steps once (applied ${applied})`);
  wheel();
  key("Escape");
  check(String(input.value) === "6", `Escape still puts the value back (box ${input.value})`);
}

// ---- Undo of a deleted view puts its tab back where it was
async function checkViewUndoKeepsTabPlace() {
  const src = read("views.js");
  const view = (id) => ({ id, name: id, color: "", cols: 2, rows: 2, members: [] });
  const state = { active_view: "v1", views: ["v1", "v2", "v3"].map(view) };
  const answer = () => JSON.parse(JSON.stringify(state));
  let handler = null;
  let undo = null;
  const sandbox = {
    viewModal: { delete: { addEventListener: (_, f) => { handler = f; } } },
    prompts: [], settings: answer(), viewModalId: "v1", libraryEl: { classList: { contains: () => true } },
    closeViewModal() {}, renderViews() {}, renderGrid: async () => {}, renderLibrary() {}, errToast() {},
    undoToast(_, f) { undo = f; }, t: (k) => k, val: () => 8,
    assignSettings(v) { sandbox.settings = v; }, writeState: (write) => write(),
    invoke: async (cmd, a) => {
      if (cmd === "delete_view") { state.views = state.views.filter((v) => v.id !== a.id); state.active_view = "v2"; }
      else if (cmd === "add_view") { state.views.push(view("new")); state.active_view = "new"; }
      else if (cmd === "reorder_views") state.views.sort((x, y) => a.order.indexOf(x.id) - a.order.indexOf(y.id));
      return answer();
    },
  };
  vm.createContext(sandbox);
  vm.runInContext(`let viewDeleting = false;\n${fn("views.js", "async function restoreViewFolders(")}\n${fn("views.js", "export async function restoreDeletedView(")}\n`
    + `${extractBlock(src, 'viewModal.delete.addEventListener("click", async () => {')});`, sandbox);
  await handler();
  await undo();
  const order = state.views.map((v) => v.id).join();
  check(order === "new,v2,v3", `the restored view takes its old tab place (got ${order})`);
}

// ---- The duplicate check after adding names how many prompts were added
async function checkDupCheckNamesAdded() {
  const calls = [];
  const sandbox = {
    flag: () => true, val: () => 80, t: (k) => k, toast() {}, renderGrid: async () => {}, errToast() {},
    importedMessage: () => "imported", invoke: async (cmd, a) => { calls.push([cmd, a]); return []; },
  };
  vm.createContext(sandbox);
  vm.runInContext(`${fn("management.js", "export async function maybeDupImportToast(")}\n${fn("settingsPanel.js", "async function showImported(")}\nthis.imported = showImported;`, sandbox);
  await sandbox.imported({ count: 3 });
  await new Promise((done) => setImmediate(done));
  const [cmd, args] = calls[0] || [];
  check(cmd === "find_duplicates" && args.threshold === 80 && args.added === 3, `an import asks about its own prompts only (got ${cmd} ${JSON.stringify(args)})`);
  check(/if \(saved && wasCreate\) maybeDupImportToast\(1\);/.test(read("editorSession.js")), "a create asks about the one new prompt");
}

// ---- A tag typed in another case is the tag the library already has, for the batch and its undo
async function checkBatchTagSpelling() {
  const sent = [];
  let undo = null;
  const sandbox = {
    prompts: [{ id: "a", tags: ["Work"] }, { id: "b", tags: [] }], t: (k) => k, answer: "work",
    confirmDialog: async () => sandbox.answer, undoToast: (_, f) => { undo = f; }, restoreBatchTag: (action, ids, tag) => sent.push(`undo ${tag}`),
    tagKey: (s) => String(s).trim().toLowerCase(), allTags: () => ["Work"],
  };
  vm.createContext(sandbox);
  const batch = read("libraryBatch.js");
  const known = batch.includes("function knownTag(") ? fn("libraryBatch.js", "function knownTag(") : "";
  vm.runInContext(`${known}\n${fn("libraryBatch.js", "export async function batchTagAdd(")}\n${fn("libraryBatch.js", "export async function batchTagRemove(")}\nthis.add = batchTagAdd; this.drop = batchTagRemove;`, sandbox);
  const run = async (action, extra) => { sent.push(`${action} ${extra.tag}`); return true; };
  await sandbox.drop(["a"], run); undo();
  await sandbox.add(["b"], run); undo();
  sandbox.answer = " new one ";
  await sandbox.add(["b"], run);
  check(sent.join() === "tag-remove Work,undo Work,tag-add Work,undo Work,tag-add new one", `the known spelling is used throughout (got ${sent})`);
}

// ---- Measuring a medium writes into the entry the open list holds, so a star set meanwhile stays
async function checkMeasureKeepsRow() {
  const row = { id: "a", favorite: false };
  const sandbox = { prompts: [row], invoke: async () => ({ media_width: 640 }), toast() {}, t: (k) => k };
  vm.createContext(sandbox);
  vm.runInContext(`let backfillOfferedFfmpeg = false;\n${fn("libraryThumbs.js", "async function measureOne(")}\nthis.measure = measureOne;`, sandbox);
  await sandbox.measure({ p: row, rerender() {} });
  check(sandbox.prompts[0] === row && row.media_width === 640, "the measured size lands in the entry the list shows");
}

// ---- Undoing a merge of the archive tag makes it the archive again
async function checkMergeUndoKeepsArchive() {
  const run = async (from, tagged) => {
    const calls = [];
    let undo = null;
    const sandbox = {
      prompts: tagged ? [{ id: "a", tags: [from] }] : [], settings: { ui_texts: { archiveTag: "Archive" } },
      tagKey: (s) => String(s).trim().toLowerCase(), txt: (k) => sandbox.settings.ui_texts[k] || "",
      assignSettings: (s) => { sandbox.settings = s; }, errToast() {}, writeState: (write) => write(), t: (k) => k, undoToast: (_, f) => { undo = f; }, retagPins: () => () => {},
      invoke: async (cmd, a) => {
        calls.push(cmd === "set_ui_text" ? `${cmd} ${a.key}=${a.value}` : `${cmd} ${a.action || ""}`.trim());
        return { ui_texts: { archiveTag: "Other" } };
      },
    };
    vm.createContext(sandbox);
    vm.runInContext(`${fn("tags.js", "export async function mergeTagWithUndo(")}\n${fn("tags.js", "export async function undoTagMerge(")}\nthis.merge = mergeTagWithUndo;`, sandbox);
    await sandbox.merge(from, "Other", async () => {});
    await undo();
    return calls.join();
  };
  const archive = await run("archive", true);
  check(archive === "rename_tag,set_ui_text archiveTag=Archive,batch_prompts tag-add,batch_prompts tag-remove", `the archive tag comes back first (got ${archive})`);
  const unused = await run("archive", false);
  check(unused === "rename_tag,set_ui_text archiveTag=Archive", `also without a tagged prompt (got ${unused})`);
  const other = await run("home", true);
  check(!other.includes("set_ui_text"), `another tag leaves the archive alone (got ${other})`);
}

// ---- Switching the view while prompts are being fetched fetches them again
async function checkSwitchKeepsFetch() {
  const src = read("views.js");
  const start = src.indexOf("let renderGridSeq = 0;");
  const code = src.slice(start, src.indexOf("  armVaultRelock();", start)) + "  drawn.push(prompts.length + settings.active_view);\n}\n" + fn("views.js", "export async function switchToView(");
  const open = [];
  let gate; // holds set_active_view back
  const store = { prompts: ["old"], settings: { active_view: "v1" } };
  const sandbox = {
    drawn: [], prompts: store.prompts, settings: store.settings, gridEl: {}, gridSelected: new Set(), $: () => null,
    hideTileTip() {}, errToast() {}, updateExamplesBanner: async () => {}, clearGridSelection() {},
    viewOrder: () => [{ id: "v1" }, { id: "v2" }], pushContent: (page, dir, change) => change(),
    assignPrompts: (v) => { sandbox.prompts = v; }, assignSettings: (v) => { sandbox.settings = v; },
    invoke: async (cmd, a) => {
      if (cmd === "set_active_view") { await gate; store.settings = { active_view: a.id }; return store.settings; }
      return new Promise((done) => open.push(() => done({ ...store })));
    },
  };
  vm.createContext(sandbox);
  vm.runInContext(`${code.replace(/^export /gm, "")}\nthis.render = renderGrid; this.go = switchToView;`, sandbox);
  const settle = () => new Promise((done) => setImmediate(done));
  store.prompts = ["old", "new"];
  const first = sandbox.render();
  const go = sandbox.go("v2");
  await settle();
  while (open.length) { open.shift()(); await settle(); }
  await Promise.all([first, go]);
  check(sandbox.prompts.length === 2 && sandbox.settings.active_view === "v2", `the new prompt is there after the switch (${sandbox.prompts}, ${sandbox.settings.active_view})`);
  check(!sandbox.drawn.includes("1v2"), `the new view is never laid out with the old prompts (${sandbox.drawn})`);
  sandbox.drawn.length = 0;
  await sandbox.go("v1");
  check(!open.length && sandbox.drawn.join() === "2v1", `a switch with nothing under way fetches nothing (${sandbox.drawn})`);
  // The fetch cut short by a first switch is still owed when a second one follows at once.
  sandbox.drawn.length = 0;
  store.prompts = ["old", "new", "newest"];
  const cut = sandbox.render();
  let release;
  gate = new Promise((done) => { release = done; });
  const quick = sandbox.go("v2");
  await settle();
  open.shift()();
  await settle();
  sandbox.drawn.length = 0; // the cut render drew the old state, prompts and view alike
  const last = sandbox.go("v1");
  release();
  await settle();
  while (open.length) { open.shift()(); await settle(); }
  await Promise.all([cut, quick, last]);
  check(!sandbox.drawn.some((d) => d.startsWith("2")), `a second switch does not lay out the old prompts either (${sandbox.drawn})`);
  check(sandbox.prompts.length === 3 && sandbox.settings.active_view === "v1", `the last switch wins with the new prompts (${sandbox.prompts}, ${sandbox.settings.active_view})`);
}

const finished = require("../finish_guard.js")();
async function main() {
  await checkGridSelectionPruned();
  await checkSwitchKeepsFetch();
  await checkMergeUndoKeepsArchive();
  await checkMeasureKeepsRow();
  await checkBatchTagSpelling();
  await checkDeletedLeavesSelection();
  await checkBatchKeepsPlace();
  await checkBatchDeletePartialSearch();
  checkGridPickerEscape();
  await checkViewUndoKeepsTabPlace();
  await checkDupCheckNamesAdded();
  finished();
  if (problems.length) {
    console.error("library_fixes_check: FAILED\n  " + problems.join("\n  "));
    process.exit(1);
  }
  console.log("library_fixes_check: ok");
}
main().catch((e) => { console.error(e); process.exit(1); });
