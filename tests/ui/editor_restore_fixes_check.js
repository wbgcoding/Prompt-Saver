// Editor and list fixes, real extracted source in node vms: copied Office text pastes as text, a late
// file preview never replaces a newer one, a version restore asks before it overwrites unsaved typing
// and leaves Advanced open, reordering entries and ticking views keep the keyboard focus, and an
// edited prompt makes the open search ask the index again.
// Run:  node tests/ui/editor_restore_fixes_check.js      Exit: 0 = clean, 1 = problems.
// UI_CHECK_DIR points it at another copy of ui/.
const { read, extractBlock, problems, check, run } = require("./main_window_fixes_lib.js");

const tick = () => new Promise((r) => setTimeout(r, 5));

// The small part of the DOM the extracted code touches.
class El {
  constructor(doc, tag) { this.doc = doc; this.tag = tag; this.children = []; this.className = ""; this.attrs = {}; this.on = {}; this.disabled = false; this.value = ""; this.style = {}; this.dataset = {}; }
  get classList() {
    const set = () => new Set(this.className.split(" ").filter(Boolean));
    const save = (s) => { this.className = [...s].join(" "); };
    return {
      add: (...c) => { const s = set(); c.forEach((x) => s.add(x)); save(s); },
      remove: (...c) => { const s = set(); c.forEach((x) => s.delete(x)); save(s); },
      contains: (c) => set().has(c),
      toggle: (c, on) => { const s = set(); const want = on ?? !s.has(c); if (want) s.add(c); else s.delete(c); save(s); return want; },
    };
  }
  setAttribute(k, v) { this.attrs[k] = v; }
  removeAttribute(k) { delete this.attrs[k]; }
  getAttribute(k) { return this.attrs[k] ?? null; }
  addEventListener(type, fn) { this.on[type] = fn; }
  append(...els) { this.children.push(...els); }
  appendChild(el) { this.children.push(el); return el; }
  set innerHTML(v) { this._html = v; this.children = []; if (!this.doc.attached()) this.doc.activeElement = this.doc.body; }
  get innerHTML() { return this._html || ""; }
  all() { return this.children.flatMap((c) => [c, ...c.all()]); }
  match(sel) { return sel.startsWith(".") ? this.classList.contains(sel.slice(1)) : this.attrs.role === /role="(\w+)"/.exec(sel)[1]; }
  querySelectorAll(sel) { return this.all().filter((c) => c.match(sel)); }
  querySelector(sel) { return this.querySelectorAll(sel)[0] || null; }
  focus() { this.doc.activeElement = this; }
  pause() {}
  load() {}
}
function makeDoc() {
  const doc = { roots: [], attached: () => doc.roots.some((r) => r === doc.activeElement || r.all().includes(doc.activeElement)) };
  doc.createElement = (tag) => new El(doc, tag);
  doc.body = new El(doc, "body");
  doc.activeElement = doc.body;
  return doc;
}

async function checkPaste() {
  const src = extractBlock(read("editorBind.js"), 'inputEl.addEventListener("paste", async (e) => {') + ");";
  const paste = async (text) => {
    const calls = [];
    let handler = null;
    run(src, {
      inputEl: { addEventListener: (_, fn) => { handler = fn; } }, t: (k) => k, toast() {},
      withDialog: (fn) => fn(), openFileCreate() {}, openModal: () => calls.push("open"),
      invoke: async () => "data:image/png;base64,x",
    });
    await handler({ clipboardData: { files: [{}], items: [], getData: () => text }, preventDefault: () => calls.push("prevent") });
    return calls.join();
  };
  check(await paste("Cells") === "", "text that comes with a picture pastes as text");
  check(await paste("") === "prevent,open", "a picture alone still opens the save dialog");
}

async function checkPreviewOrder() {
  const src = read("editorBind.js");
  const field = () => ({ on: null, value: "", addEventListener(_, fn) { this.on = fn; } });
  const make = () => {
    const waiting = [];
    const modal = { replaceFile: field(), pdfPage: field(), img: {} };
    const state = { filePath: "a.pdf", mode: "edit", image: "" };
    let next = "";
    const sb = {
      modal, modalState: state, modalSession: 1, PDF_EXT: /\.pdf$/, mediaKind: () => "", withDialog: (fn) => fn(), syncModalImageUi() {},
      invoke: async () => next, loadFilePreview: (p) => new Promise((r) => waiting.push(() => r("preview of " + p))),
    };
    run("let previewReq = 0, pdfPageReq = 0;\n" + extractBlock(src, 'modal.replaceFile.addEventListener("click", async () => {') + ");\n"
      + extractBlock(src, 'modal.pdfPage.addEventListener("change", async () => {') + ");", sb);
    return { modal, state, waiting, pick: async (p) => { next = p; modal.replaceFile.on(); await tick(); } };
  };
  const two = make();
  await two.pick("b.pdf"); await two.pick("c.pdf");
  two.waiting[1](); await tick(); two.waiting[0](); await tick();
  check(two.state.image === "preview of c.pdf", `two file changes keep the newest preview (got ${two.state.image})`);
  const page = make();
  page.modal.pdfPage.value = "2"; page.modal.pdfPage.on(); await page.pick("b.pdf");
  page.waiting[1](); await tick(); page.waiting[0](); await tick();
  check(page.state.image === "preview of b.pdf", `a late page of the old file does not replace the new file's preview (got ${page.state.image})`);
}

async function checkRestore() {
  const src = read("editorHistory.js");
  const helper = src.includes("function restoreWouldOverwrite(") ? extractBlock(src, "function restoreWouldOverwrite(") : "";
  const restoreWith = async ({ typed, answer }) => {
    const doc = makeDoc();
    const calls = [];
    const body = doc.createElement("div"), restore = doc.createElement("button");
    restore.className = "hist-restore";
    body.append(restore); doc.roots.push(body); restore.focus();
    const modal = { name: { value: "n" }, text: { value: typed || "saved" } };
    const sb = {
      document: doc, body, restore, modal, id: "p", v: { id: 7 }, prompts: [{ id: "p" }], modalState: { id: "p", mode: "edit", rotateEntries: [] },
      modalInitial: JSON.stringify(["n", "saved"]), SNAP_RESTORED: { name: 0, text: 1 },
      modalSnapshot: () => JSON.stringify([modal.name.value, modal.text.value]),
      assignModalInitial(x) { sb.modalInitial = x; }, assignMdLastText() {}, updateLenCounter() {}, invalidateLibrarySearch() {},
      syncModalImageUi: (mode, opening) => calls.push("sync:" + !!opening), t: (k) => k, toast() {}, errToast(e) { problems.push(String(e)); }, renderGrid: async () => {},
      confirmDiscardIfDirty: async () => { calls.push("ask"); return answer; },
      invoke: async (cmd) => { calls.push(cmd); return { id: "p", name: "n", text: "old" }; },
      loadHistory: async () => { body.innerHTML = ""; await tick(); const b = doc.createElement("button"); b.className = "hist-restore"; body.append(b); },
    };
    run(helper + "\n" + extractBlock(src, 'restore.addEventListener("click", async () => {') + ");", sb);
    await restore.on.click();
    await tick(); await tick();
    return { calls, modal, focus: doc.activeElement };
  };
  const clean = await restoreWith({});
  check(clean.calls.join() === "restore_version,sync:false", `an unchanged editor restores without a question (got ${clean.calls})`);
  check(clean.focus.className === "hist-restore", "the focus stays in the history after a restore");
  const kept = await restoreWith({ typed: "new typing", answer: false });
  check(kept.calls.join() === "ask" && kept.modal.text.value === "new typing", `unsaved typing is kept when the question is declined (got ${kept.calls})`);
  const dropped = await restoreWith({ typed: "new typing", answer: true });
  check(dropped.calls[0] === "ask" && dropped.modal.text.value === "old", "after a yes the version is restored");
}

function checkSectionsStay() {
  const src = extractBlock(read("editorFile.js"), "export function syncModalImageUi(").replace(/^export /, "");
  const state = (opening) => {
    const doc = makeDoc();
    const els = new Map();
    const el = (k) => { if (!els.has(k)) els.set(k, doc.createElement("div")); return els.get(k); };
    const modal = new Proxy({}, { get: (_, k) => el(k) });
    el("advanced").className = "open";
    el("modal-history-body").append(doc.createElement("div"));
    const base = { modal, $: el, document: doc, modalState: { mode: "edit", image: "", iconPath: "", filePath: "", rotateEntries: [], tags: [] }, flag: () => true, t: (k) => k };
    const noop = () => "";
    const sb = new Proxy(base, { has: () => true, get: (o, k) => (k in o ? o[k] : k in globalThis ? globalThis[k] : noop) });
    new Function("sb", `with (sb) { ${src}\nsyncModalImageUi("edit", ${opening}); }`)(sb);
    return { open: el("advanced").classList.contains("open") && !el("advancedBody").classList.contains("hidden"), rows: el("modal-history-body").children.length };
  };
  const later = state(false), first = state(true);
  check(later.open && later.rows === 1, "a redraw of the open editor leaves Advanced and the history as they are");
  check(!first.open && first.rows === 0, "a freshly opened editor starts with Advanced closed");
}

function checkRotateFocus() {
  const src = read("editorRotate.js");
  const helper = src.includes("function rerenderRotateFrom(") ? extractBlock(src, "function rerenderRotateFrom(") : "";
  const press = (row, button) => {
    const doc = makeDoc();
    const box = doc.createElement("div");
    doc.roots.push(box);
    const sb = run(helper + "\n" + extractBlock(src, "export function renderRotateEntries(").replace(/^export /, ""), {
      document: doc, modal: { rotateEntries: box, rotateAdd: {} }, modalState: { rotateEntries: ["a", "b", "c"] }, ROTATE_MAX_ENTRIES: 9,
      t: (k) => k, putIcon() {}, ICON_UP: "", ICON_DOWN: "", ICON_TRASH: "", autoGrow() {}, renderRotateAutoBtn() {}, requestAnimationFrame() {},
    });
    sb.renderRotateEntries();
    const btn = box.children[row].children[2].children[button];
    btn.focus(); btn.on.click();
    const at = box.children.findIndex((r) => r.all().includes(doc.activeElement));
    const slot = at < 0 ? -1 : box.children[at].children[2].children.indexOf(doc.activeElement);
    return `${at}:${slot < 0 ? doc.activeElement.tag : slot}`;
  };
  check(press(2, 0) === "1:0", `move up follows the entry (got ${press(2, 0)})`);
  check(press(1, 0) === "0:textarea", `at the top the entry's text takes the focus (got ${press(1, 0)})`);
  check(press(0, 1) === "1:1", `move down follows the entry (got ${press(0, 1)})`);
  check(press(2, 2) === "1:2", `deleting the last entry goes to the one before (got ${press(2, 2)})`);
}

async function checkViewTicks() {
  const doc = makeDoc();
  const pop = doc.createElement("div");
  doc.roots.push(pop);
  const sb = {
    movePop: pop, id: "p", v: { id: "v2" }, on: false, settings: {}, assignSettings() {}, batchErrorToast() {}, invoke: async () => ({}),
    renderMovePop: () => { pop.innerHTML = ""; fill(); },
  };
  const fill = () => { for (let i = 0; i < 3; i++) { const r = doc.createElement("button"); r.setAttribute("role", "menuitemcheckbox"); pop.append(r); } };
  fill();
  sb.row = pop.children[1];
  const src = read("gridMenus.js");
  const from = src.slice(src.indexOf('row.setAttribute("role", "menuitemcheckbox");'));
  run(extractBlock(from, 'row.addEventListener("click", async () => {') + ");", sb);
  sb.row.focus();
  await sb.row.on.click();
  check(pop.children.indexOf(doc.activeElement) === 1, "ticking a view keeps the focus on its row");
}

function checkSearchStale() {
  const search = read("librarySearch.js");
  const strip = (s) => s.replace(/^export /, "");
  const calls = [];
  const saved = { id: "a", text: "new" };
  const prompts = [{ id: "a", text: "old" }];
  const tile = { dataset: { id: "a" }, parentElement: { className: "cell" }, replaceWith() {} };
  const sb = {
    prompts, settings: {}, libIndexRequest: null, libQuery: "x", Promise, Map, Set, Math, LIB_HIT_PAGE: 300,
    assignLibIndexRequest(v) { sb.libIndexRequest = v; }, libQueryContext: () => ({ raw: "x", q: "x", fuzzy: false }),
    optFlag: () => false, flag: () => false, tagsOn: () => false, notesOn: () => false,
    invoke: (cmd, args) => { calls.push(args.limit); return new Promise(() => {}); },
    gridEl: { querySelectorAll: () => [tile] }, isArchived: () => false, hideTileTip() {}, buildTile: () => ({}), armVaultRelock() {}, updateExamplesBanner() {}, pruneVideoCache() {}, fitAllTiles() {},
  };
  const stale = search.includes("function markLibrarySearchStale(") ? strip(extractBlock(search, "export function markLibrarySearchStale(")) : "";
  run([strip(extractBlock(search, "export function invalidateLibrarySearch(")), stale,
    "function prepareIndexedSearch(keepPlace, paging) " + search.slice(search.indexOf("{", search.indexOf("paging = null)")), search.indexOf("\n}\n", search.indexOf("export function prepareIndexedSearch(")) + 2),
    strip(extractBlock(read("views.js"), "export function patchPromptTile("))].join("\n"), sb);
  sb.prepareIndexedSearch(false, { favorites: [] });
  sb.libIndexRequest.done = true; sb.libIndexRequest.loaded = 900;
  check(sb.prepareIndexedSearch(true, { favorites: [] }) === true, "an unchanged list reuses its hits");
  check(sb.patchPromptTile(saved) === true, "the tile is patched in place");
  check(sb.prepareIndexedSearch(true, { favorites: [] }) === false && calls.length === 2, "an edited prompt makes the search ask the index again");
  check(calls[1] === 900, `the new answer covers the rows already loaded (asked for ${calls[1]})`);
}

(async () => {
  for (const fn of [checkPaste, checkPreviewOrder, checkRestore, checkSectionsStay, checkRotateFocus, checkViewTicks, checkSearchStale]) {
    try { await fn(); } catch (e) { problems.push(`${fn.name}: ${e.message}`); }
  }
  if (problems.length) {
    console.error("editor_restore_fixes_check: FAILED\n  " + problems.join("\n  "));
    process.exit(1);
  }
  console.log("editor_restore_fixes_check: ok");
})();
