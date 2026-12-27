// Library, grid and editor behaviour around the keyboard, tags, the chain and local search
// (real extracted source of ui/*.js in node vms).
// Run:  node tests/ui/library_keyboard_check.js      Exit: 0 = clean, 1 = problems.
// UI_CHECK_DIR points it at another copy of ui/.
const fs = require("fs");
const path = require("path");
const vm = require("vm");

const UI = process.env.UI_CHECK_DIR || path.join(__dirname, "..", "..", "ui");
const read = (rel) => fs.readFileSync(path.join(UI, rel), "utf8").replace(/\r\n/g, "\n");

// The text from `marker` to the end of the brace block that follows its parameter list.
function extractBlock(src, marker) {
  const start = src.indexOf(marker);
  if (start === -1) throw new Error(`could not find (source text changed?): ${marker}`);
  let i = src.indexOf("(", start), depth = 0;
  for (; i < src.length; i++) {
    if (src[i] === "(") depth++;
    else if (src[i] === ")" && --depth === 0) break;
  }
  for (i = src.indexOf("{", i), depth = 0; i < src.length; i++) {
    if (src[i] === "{") depth++;
    else if (src[i] === "}" && --depth === 0) break;
  }
  return src.slice(start, i + 1);
}
// A top-level function of a UI file, without its export keyword.
const fn = (file, name) => {
  const src = read(file);
  const marker = [`async function ${name}(`, `function ${name}(`].find((m) => src.includes(m));
  if (!marker) throw new Error(`no function ${name} in ${file}`);
  return extractBlock(src, marker);
};
// Runs the code in a fresh context over `globals` and hands back the context.
const load = (globals, code) => {
  const sandbox = vm.createContext(globals);
  vm.runInContext(code, sandbox);
  return sandbox;
};

const problems = [];
const check = (ok, msg) => { if (!ok) problems.push(msg); };
const cases = [];
const test = (name, run) => cases.push({ name, run });

const finished = require("../finish_guard.js")();
setImmediate(async () => {
  for (const c of cases) {
    try { await c.run(); } catch (e) { problems.push(`${c.name}: ${e.stack || e}`); }
  }
  finished();
  if (problems.length) {
    console.error("library_keyboard_check: FAILED\n  " + problems.join("\n  "));
    process.exit(1);
  }
  console.log("library_keyboard_check: ok");
});

// ---- A tag's length is counted in characters, as the backend counts it
test("tag length in characters", () => {
  const sb = load({
    modalState: { tags: [] }, TAG_MAX_LEN: 60, tagKey: (s) => s.toLowerCase(),
    allTags: () => [], renderTagChips() {},
  }, fn("tags.js", "addTagToModal"));
  const emoji = "\u{1F600}".repeat(31); // 31 characters, 62 UTF-16 units
  check(sb.addTagToModal(emoji) === true, "a tag of 31 emoji is added");
  check(sb.modalState.tags[0] === emoji, "it is stored unchanged");
  check(sb.addTagToModal("a".repeat(61)) === false, "61 characters are still refused");
});

// ---- A video tile's cached player is rebuilt when a video setting changes
test("video tile follows the video settings", () => {
  const state = { videoControls: true, videoAutoplay: false, videoMuted: true, videoLoop: false, videoVolume: 100 };
  const el = () => ({ children: [], append(...c) { this.children.push(...c); }, play: () => Promise.resolve() });
  const sb = load({
    videoCache: new Map(), settings: {}, document: { createElement: el },
    flag: (k) => state[k], optFlag: (k) => state[k], val: (k) => state[k],
    buildMediaBar: () => ({ bar: true }), mediaBarLabels: () => ({}), applyVideoPrefs() {}, invoke: async () => {},
  }, fn("tiles.js", "getVideoWrap"));
  const get = () => sb.getVideoWrap({ id: "v" }, "asset://a.mp4");
  let wrap = get();
  check(get() === wrap, "an unchanged video tile keeps its player");
  for (const key of Object.keys(state)) {
    state[key] = key === "videoVolume" ? 40 : !state[key];
    const next = get();
    check(next !== wrap, `changing ${key} rebuilds the player`);
    wrap = next;
  }
  const config = read("expertConfig.js");
  const set = (name) => config.slice(config.indexOf(`const ${name} = `)).split("]);")[0];
  for (const key of ["videoControls", "videoAutoplay", "videoMuted", "videoLoop"]) {
    check(set("TILE_DOM_FLAGS").includes(`"${key}"`), `switching ${key} redraws the grid`);
  }
  check(set("GRID_DOM_VALUES").includes('"videoVolume"'), "a changed video volume redraws the grid");
});

// ---- A rebuilt library list hands keyboard focus back to the same control
test("library rebuild keeps keyboard focus", () => {
  const document = { activeElement: null, body: {}, createDocumentFragment: () => [], createElement: () => ({ style: {} }) };
  let rows = [];
  const node = (cls) => {
    const el = { cls, classList: { contains: (c) => c === cls }, focus() { document.activeElement = el; } };
    return el;
  };
  const row = (id, icons) => {
    const r = node("lib-item");
    r.dataset = { id };
    r.icons = icons.map((c) => { const i = node(c); i.closest = () => r; return i; });
    r.closest = () => r;
    r.querySelector = (sel) => r.icons.find((i) => `.${i.cls}` === sel) || null;
    return r;
  };
  const list = {
    scrollTop: 0, contains: (el) => rows.includes(el), querySelectorAll: () => rows,
    appendChild(frag) { rows.push(...frag); },
    set innerHTML(v) { rows = []; document.activeElement = document.body; },
  };
  const box = { closest: () => ({}), classList: { toggle() {} } };
  const sb = load({
    document, prompts: ["a", "b", "c"].map((id) => ({ id })),
    $: (id) => (id === "library-list" ? list : box),
    libQuery: "", libShown: 0, libItems: [], libCtx: null, libById: new Map(), libMoreObs: null, _libObs: null,
    invalidateLibrarySearch() {}, assignLibIndexedScores() {}, t: (k) => k, archiveTagName: () => "",
    libScoreCache: new Map(), fillLibrarySort() {}, fillLibraryType() {}, syncLibraryCols() {},
    assignLibObs() {}, assignActiveVidObs() {}, makeVideoObserver: () => null, renderTagFilter() {},
    flag: () => true, tagsOn: () => false, libraryItems: () => sb.prompts.slice(), updateLibraryCount() {},
    libraryHitsPartial: () => false, layoutOf: () => ({}), activeView: () => ({ id: "v" }), foldersOfView: () => [],
    assignLibDisplayOrder() {}, libSelected: new Set(), updateBatchBar() {}, libTags: new Set(), assignLibItems(items) { sb.libItems = items; }, assignLibShown(n) { sb.libShown = n; },
  }, "");
  sb.appendLibRows = () => {
    rows = sb.libItems.map((p) => row(p.id, p.placed ? ["lib-delete", "lib-fav"] : ["lib-add", "lib-delete", "lib-fav"]));
    sb.libShown = rows.length;
  };
  const src = read("libraryList.js");
  const hold = src.includes("function holdRowFocus(") ? fn("libraryList.js", "holdRowFocus") : "";
  vm.runInContext(`${hold}\n${fn("libraryList.js", "renderLibrary")}`, sb);
  const at = () => {
    const r = rows.find((x) => x === document.activeElement || x.icons.includes(document.activeElement));
    return r ? `${r.dataset.id} ${document.activeElement.cls}` : "nothing";
  };
  const focusOn = (i, cls) => (cls ? rows[i].querySelector(`.${cls}`) : rows[i]).focus();
  sb.renderLibrary();
  focusOn(1, "lib-fav");
  sb.renderLibrary({ keepPlace: true });
  check(at() === "b lib-fav", `the star keeps focus over a redraw (got ${at()})`);
  focusOn(1, "lib-delete");
  sb.prompts = sb.prompts.filter((p) => p.id !== "b");
  sb.renderLibrary({ keepPlace: true });
  check(at() === "c lib-delete", `after a delete the next row takes focus (got ${at()})`);
  focusOn(1, "lib-delete");
  sb.prompts = sb.prompts.filter((p) => p.id !== "c");
  sb.renderLibrary({ keepPlace: true });
  check(at() === "a lib-delete", `deleting the last row focuses the one before (got ${at()})`);
  focusOn(0, "lib-add");
  sb.prompts[0].placed = true;
  sb.renderLibrary({ keepPlace: true });
  check(at() === "a lib-item", `a control that is gone leaves focus on its row (got ${at()})`);
  document.activeElement = document.body;
  sb.renderLibrary({ keepPlace: true });
  check(at() === "nothing", "a redraw takes no focus from elsewhere");
});

// ---- A redrawn grid tile keeps the keyboard ring, a vanished one gives it up
test("keyboard ring over a grid redraw", async () => {
  const classes = () => {
    const set = new Set();
    return { add: (c) => set.add(c), remove: (c) => set.delete(c), contains: (c) => set.has(c), toggle: (c, on) => (on ? set.add(c) : set.delete(c)) };
  };
  let tiles = [];
  const el = () => ({ dataset: {}, children: [], style: { setProperty() {} }, classList: classes(), appendChild(c) { this.children.push(c); return c; } });
  const tile = (p) => Object.assign(el(), {
    dataset: { id: p.id }, attrs: {}, parentElement: { className: "cell" },
    setAttribute(k, v) { this.attrs[k] = v; },
    replaceWith(next) { tiles[tiles.indexOf(this)] = next; },
  });
  const gridEl = Object.assign(el(), {
    querySelectorAll: () => tiles,
    querySelector: (sel) => tiles.find((x) => sel === `.tile[data-id="${x.dataset.id}"]`) || null,
    appendChild(frag) { tiles = frag.children.flatMap((c) => c.children); },
  });
  Object.defineProperty(gridEl, "innerHTML", { set() { tiles = []; } });
  const boxes = new Map();
  const view = { id: "v", cols: 2, rows: 1 };
  let layout = { a: [0, 0], b: [1, 0] };
  const cleared = [];
  const sb = load({
    gridEl, kbFocus: "b", CSS: { escape: (s) => s }, clearKbFocus: () => { cleared.push(sb.kbFocus); sb.kbFocus = null; },
    $: (id) => boxes.get(id) || (boxes.set(id, el()), boxes.get(id)),
    document: { documentElement: el(), createDocumentFragment: el, createElement: el },
    prompts: [{ id: "a" }, { id: "b" }], settings: {},
    hideTileTip() {}, armVaultRelock() {}, activeView: () => view, normalizeLayout: () => false, layoutOf: () => layout,
    val: () => 8, foldersOfView: () => [], flag: () => false, isArchived: () => false, cellKey: (c, r) => `${c},${r}`,
    placedPrompts: (l) => sb.prompts.filter((p) => l[p.id]), gridMemberIds: () => [], buildTile: tile, t: (k) => k,
    syncBannerStack() {}, pruneVideoCache() {}, pruneThumbCache() {}, pruneGridSelection() {}, pruneChain() {},
    libThumbCache: {}, journalThumbCache: {}, renderViews() {}, fitAllTiles() {}, markLibrarySearchStale() {},
    resumeDragVideos() {}, refreshTileFolderPop() {},
    updateExamplesBanner() {},
  }, "");
  const redraw = read("copyFlow.js").includes("function redrawKbFocus(")
    ? `const FOLDER_KEY = "folder:";\nconst kbElOf = ${read("copyFlow.js").split("const kbElOf = ")[1].split(";\n")[0]};\n${fn("copyFlow.js", "redrawKbFocus")}` : "";
  vm.runInContext(`let renderGridSeq = 0, renderGridNewest = null;\n${redraw}\n${fn("views.js", "renderGrid")}\n${fn("views.js", "patchPromptTile")}`, sb);
  const ringed = () => tiles.filter((x) => x.classList.contains("kb-focus")).map((x) => `${x.dataset.id}:${x.attrs["aria-current"]}`).join();
  await sb.renderGrid(true);
  check(ringed() === "b:true", `a full redraw keeps the ring (got ${ringed()})`);
  check(sb.patchPromptTile({ id: "b", text: "new" }) === true && ringed() === "b:true", `a patched tile keeps the ring (got ${ringed()})`);
  layout = { a: [0, 0] };
  await sb.renderGrid(true);
  check(cleared.join() === "b" && sb.kbFocus === null, "a tile that left the grid takes the ring with it");
});

// ---- A deleted prompt leaves the chain; a locked confidential one stays
test("chain follows deletions", async () => {
  const log = [];
  const sb = load({
    prompts: [{ id: "a" }, { id: "b" }], chainSel: ["a", "b", "locked"], chainSecret: new Set(["locked"]),
    chainTexts: new Map([["a", "A"], ["b", "B"], ["locked", "L"]]), chainRaw: new Map([["a", "A"]]),
    lockedSteps: () => [], drawnLocked: "", refreshChainUi: () => log.push("ui"), pushChainClipboard: () => log.push("copied"),
  }, fn("chain.js", "pruneChain"));
  sb.pruneChain();
  check(log.length === 0 && sb.chainSel.length === 3, "nothing deleted, nothing copied again");
  sb.prompts = [{ id: "b" }];
  sb.pruneChain();
  check(sb.chainSel.join() === "b,locked" && !sb.chainTexts.has("a") && !sb.chainRaw.has("a"), `the deleted step goes (got ${sb.chainSel})`);
  check(log.join() === "ui", `a delete from elsewhere leaves the clipboard alone (got ${log})`);
  sb.pruneChain(["locked"]);
  check(log.join() === "ui,ui,copied", `a delete made here copies the shorter chain once (got ${log})`);
  check(sb.chainSel.join() === "b" && !sb.chainTexts.has("locked"), "a confidential step goes when it is named as deleted");
});

// ---- Enter on a folder member answers on that member and follows the auto-paste setting
test("keyboard copy of a folder member", async () => {
  const log = [];
  const btn = { id: "btn" };
  const sb = load({
    flag: () => true, prompts: [{ id: "m" }], gridEl: { querySelector: () => null }, CSS: { escape: (s) => s }, chainMode: false,
    blockedByCooldown: () => false, dialogTokens: () => [], peekRotatedText: async () => "", copyResolved: async () => true,
    showCopied: (el) => log.push("shown:" + el.id), recordCopy() {}, autoPasteNow: async (el) => log.push("paste:" + el.id), maybeCloseOnCopy() {},
  }, fn("copyFlow.js", "tellCopied") + "\n" + fn("copyFlow.js", "activateTile"));
  await sb.activateTile("m", true, btn);
  check(log.join() === "shown:btn,paste:btn", `the member shows the copy and it is pasted (got ${log})`);
});

// ---- A tag typed but not confirmed counts as unsaved and goes into the save
test("pending tag text is committed", async () => {
  const input = { value: "" };
  const toasts = [];
  let editorAbove = false, focused = 0;
  const tags = read("tags.js");
  const sb = load({
    $: (id) => (id === "snip-edit" ? { classList: { contains: () => !editorAbove } } : input), modalState: { mode: "edit", tags: ["old"] }, t: (k) => k, toast: (m) => toasts.push(m), failToast: (m) => toasts.push(m),
    closeTagSuggest() {}, editorLocked: () => false, TAG_MAX_LEN: 60, tagKey: (s) => s.toLowerCase(), allTags: () => [], renderTagChips() {},
    modalSaving: false, modalInitial: JSON.stringify(["old"]), voiceState: "idle",
    modalSnapshot: () => JSON.stringify(sb.modalState.tags), modal: { name: { value: "", focus() { focused++; } } },
    asked: 0, confirmDialog: async () => { sb.asked++; return "alt"; },
  }, tags.includes("function commitTagInput(") ? `${fn("tags.js", "commitTagInput")}\n${fn("tags.js", "addTagToModal")}` : "function commitTagInput() {}");
  vm.runInContext(`${fn("editorSession.js", "confirmDiscardIfDirty")}\n${fn("editorSession.js", "pointAtMissing")}\n${fn("editorSession.js", "confirmModal")}`, sb);
  input.value = "work";
  check((await sb.confirmDiscardIfDirty()) === true && sb.asked === 1, "typed tag text is an unsaved change");
  input.value = "later";
  await sb.confirmModal(); // stops at the empty name, after the tag is taken over
  check(sb.modalState.tags.join() === "old,work,later" && input.value === "", `Save takes the typed tag (got ${sb.modalState.tags})`);
  check(focused === 1 && !toasts.length, "an empty name gets the focus");
  editorAbove = true;
  await sb.confirmModal();
  check(focused === 1 && toasts.join() === "saveNeedsNameText", "under the screenshot editor a notice names the gap and the focus stays");
  editorAbove = false; toasts.length = 0;
  input.value = "x".repeat(61);
  await sb.confirmModal();
  check(input.value.length === 61 && toasts.join() === "tagInvalid", "a refused tag stays in the field and is named");
  check(!fn("editorFields.js", "modalSnapshot").includes("commitTagInput"), "the draft autosave does not commit half typed tags");
});

// ---- Delete from an open folder's member menu closes the folder that still shows the prompt
test("folder popover closes on delete", async () => {
  const log = [];
  const src = read("gridMenus.js");
  const sb = load({
    ctxId: "m", prompts: [{ id: "m", name: "n" }], closeCtx() {}, closeTileFolderPop: () => log.push("folder"),
    trashPromptWithUndo: async () => { log.push("trash"); return true; },
    renderGrid: async () => log.push("grid"), refreshOpenLibrary() {},
    ctxEl: { addEventListener: (type, run) => { sb.run = run; } },
  }, "");
  const click = src.slice(src.indexOf('ctxEl.addEventListener("click"'));
  vm.runInContext(`ctxEl.addEventListener("click", ${extractBlock(click, "async (e) =>")});`, sb);
  await sb.run({ target: { closest: () => ({ dataset: { act: "delete" } }) } });
  check(log.join() === "folder,trash,grid", `the folder closes before the delete (got ${log})`);
});
