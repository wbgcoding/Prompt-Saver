// Editor and list fixes, real extracted source in node vms: copied Office text pastes as text, a late
// file preview never replaces a newer one, a version restore asks before it overwrites unsaved typing
// and leaves Advanced open, reordering entries and ticking views keep the keyboard focus, and an
// edited prompt makes the open search ask the index again.
// Run:  node tests/ui/editor_restore_fixes_check.js      Exit: 0 = clean, 1 = problems.
// UI_CHECK_DIR points it at another copy of ui/.
const { read, extractBlock, problems, check, run } = require("./main_window_fixes_lib.js");
const { makeDoc } = require("./mini_dom.js");

const tick = () => new Promise((r) => setTimeout(r, 5));

async function checkPaste() {
  const src = extractBlock(read("editorBind.js"), 'inputEl.addEventListener("paste", async (e) => {') + ");";
  const paste = async (text) => {
    const calls = [];
    let handler = null;
    run(src, {
      inputEl: { addEventListener: (_, fn) => { handler = fn; } }, t: (k) => k, toast() {},
      withDialog: (fn) => fn(), openFileCreate() {}, openModal: () => calls.push("open"), modalSession: 1,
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
      modal, modalState: state, modalSession: 1, PDF_EXT: /\.pdf$/, mediaKind: () => "", withDialog: (fn) => fn(), syncModalImageUi() {}, trackFilePreview() {}, reportEditorFile() {},
      invoke: async () => next, loadFilePreview: (p) => new Promise((r) => waiting.push(() => r("preview of " + p))),
    };
    run("let previewReq = 0, replacing = null;\n" + extractBlock(src, 'modal.replaceFile.addEventListener("click", async () => {') + ");\n"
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
      assignModalInitial(x) { sb.modalInitial = x; }, rebaseSaveBase(p) { sb.saveBase = p.text; }, assignMdLastText() {}, updateLenCounter() {}, invalidateLibrarySearch() {}, rotateState: new Map(), editorLocked: () => false,
      syncModalImageUi: (mode, opening) => calls.push("sync:" + !!opening), t: (k) => k, toast() {}, errToast(e) { problems.push(String(e)); }, renderGrid: async () => {},
      confirmDiscardIfDirty: async () => { calls.push("ask"); return answer; },
      invoke: async (cmd) => { calls.push(cmd); return { id: "p", name: "n", text: "old" }; },
      loadHistory: async () => { body.innerHTML = ""; await tick(); const b = doc.createElement("button"); b.className = "hist-restore"; body.append(b); },
    };
    const library = libraryStubs(calls);
    Object.assign(sb, library.stubs, { libraryEl: { classList: { contains: () => true } } });
    run(helper + "\n" + library.helper + "\n" + extractBlock(src, 'restore.addEventListener("click", async () => {') + ");", sb);
    await restore.on.click();
    await tick(); await tick();
    return { calls, modal, focus: doc.activeElement, saveBase: sb.saveBase };
  };
  const clean = await restoreWith({});
  check(clean.calls.join() === "restore_version,sync:false", `an unchanged editor restores without a question (got ${clean.calls})`);
  check(clean.focus.className === "hist-restore", "the focus stays in the history after a restore");
  const kept = await restoreWith({ typed: "new typing", answer: false });
  check(kept.calls.join() === "ask" && kept.modal.text.value === "new typing", `unsaved typing is kept when the question is declined (got ${kept.calls})`);
  const dropped = await restoreWith({ typed: "new typing", answer: true });
  check(dropped.calls[0] === "ask" && dropped.modal.text.value === "old", "after a yes the version is restored");
  check(dropped.saveBase === "old", "the next save starts from the restored version");
}

async function checkSaveAsNew() {
  const src = extractBlock(read("editorHistory.js"), "const saveAsNew = async () => {");
  const press = async (answer) => {
    const calls = [];
    const sb = {
      id: "p", v: { id: 7, ts: 0 }, LANG: "en", modalState: { id: "p" }, t: (k) => k, toast() {}, errToast(e) { problems.push(String(e)); },
      renderGrid: async () => {}, focusTile() {}, closeModal: () => calls.push("close"),
      confirmDiscardIfDirty: async () => { calls.push("ask"); return answer; },
      invoke: async (cmd) => { calls.push(cmd); return { id: "copy" }; },
    };
    const library = libraryStubs(calls);
    Object.assign(sb, library.stubs, { libraryEl: { classList: { contains: () => true } } });
    run(library.helper + "\n" + src + ";\nsaveAsNew();", sb);
    await tick();
    return calls.join();
  };
  const kept = await press(false), dropped = await press(true);
  check(kept === "ask", `saving a version as a new entry keeps the editor and its typing when declined (got ${kept})`);
  check(dropped === "ask,restore_version_as_new,close", `after a yes the copy is made and the editor closes (got ${dropped})`);
}

// The library under the editor: the two version actions draw its rows again.
function libraryStubs(calls) {
  const src = read("editorHistory.js");
  const helper = src.includes("async function refreshOpenLibraryViews(") ? extractBlock(src, "async function refreshOpenLibraryViews(") : "";
  return {
    helper,
    stubs: {
      libraryEl: { classList: { contains: () => false } }, isHistoryTabOpen: () => true, refreshLastEdited: async () => {},
      renderLibrary: (o) => calls.push("library:" + !!o?.keepPlace), renderJournal: () => calls.push("journal"),
    },
  };
}

async function checkLibraryFollows() {
  const src = read("editorHistory.js");
  const calls = [];
  const { helper, stubs } = libraryStubs(calls);
  const sb = {
    ...stubs, id: "p", v: { id: 7, ts: 0 }, LANG: "en", modalState: { id: "p" }, t: (k) => k, toast() {}, errToast(e) { problems.push(String(e)); },
    renderGrid: async () => {}, focusTile() {}, closeModal() {}, confirmDiscardIfDirty: async () => true, invoke: async () => ({ id: "copy" }),
  };
  run(helper + "\n" + extractBlock(src, "const saveAsNew = async () => {") + ";\nsaveAsNew();", sb);
  await tick();
  check(calls.join() === "library:true,journal", `a copy made from a version shows in the open library (got ${calls})`);
}

async function checkHistoryError() {
  const src = read("editorHistory.js");
  const doc = makeDoc();
  const body = doc.createElement("div");
  const errors = [];
  const sb = {
    document: doc, $: () => body, t: (k) => k, modalState: { id: "p" }, errToast: (e) => errors.push(String(e)),
    invoke: async () => { throw "secret-locked"; },
  };
  run("let historySeq = 0;\n" + extractBlock(src, "export async function loadHistory(").replace(/^export /, ""), sb);
  await sb.loadHistory("p");
  check(errors.join() === "secret-locked" && !body.children.length, `a failed version list is reported, not shown as empty (got ${errors}, ${body.children.length} rows)`);
}

// A window that hides or closes writes both drafts at once.
function checkDraftFlush() {
  const src = read("main.js");
  const at = src.indexOf("// A hiding or closing window");
  const block = src.slice(at, src.indexOf("autoGrow(inputEl);", at));
  const on = {}, calls = [];
  const document = { hidden: true, addEventListener: (k, f) => { on[k] = f; } };
  run(block, {
    document, window: { addEventListener: (k, f) => { on[k] = f; } },
    saveComposerDraftNow: () => calls.push("composer"), saveDraftNow: () => calls.push("editor"),
  });
  for (const kind of ["pagehide", "visibilitychange"]) {
    calls.length = 0;
    on[kind]?.();
    check(calls.sort().join() === "composer,editor", `${kind} writes the composer and the editor draft (got ${calls})`);
  }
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
    movePop: pop, id: "p", v: { id: "v2" }, on: false, settings: {}, assignSettings() {}, batchErrorToast() {}, refreshOpenLibrary() {}, invoke: async () => ({}),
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
    gridEl: { querySelectorAll: () => [tile] }, isArchived: () => false, hideTileTip() {}, buildTile: () => ({}), armVaultRelock() {}, updateExamplesBanner() {}, pruneVideoCache() {}, fitAllTiles() {}, redrawKbFocus() {},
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

const finished = require("../finish_guard.js")();
// The newest row compares with what the editor holds now, on every expand.
async function checkLiveDiff() {
  const rotate = read("editorRotate.js").split("\n").filter((l) => /^export const rotation(Active|UiOn) =/.test(l)).join("\n");
  const src = (rotate + "\n" + read("editorHistory.js")).replace(/^import .*$/gm, "").replace(/^export /gm, "");
  const run1 = async (entries, variants) => {
    const doc = makeDoc();
    doc.createTextNode = (text) => Object.assign(doc.createElement("text"), { textContent: text });
    const body = doc.createElement("div");
    const sb = {
      document: doc, $: () => body, t: (k) => k, LANG: "en", HISTORY_PREVIEW_LEN: 40, flag: () => false,
      modalState: { id: "p", rotateEntries: entries }, modal: { name: { value: "n" }, text: { value: "alpha" } },
      invoke: async () => [{ id: 1, ts: 0, name: "n", text: "alpha", variants }],
      unroll: (el, open) => el.classList.toggle("hidden", !open), errToast(e) { problems.push(String(e)); },
    };
    run(src, sb);
    await sb.loadHistory("p");
    const expand = body.querySelector(".hist-expand");
    const added = () => body.querySelectorAll(".diff-add").map((e) => e.textContent).join("").trim();
    return { sb, expand, added };
  };
  for (const [what, entries, variants] of [["a plain entry", [], []], ["rotation switched off", ["alpha", "two"], ["two"]]]) {
    const { sb, expand, added } = await run1(entries, variants);
    sb.modal.text.value = "alpha beta";
    expand.on.click();
    check(added() === "beta", `history of ${what}: typing after the section opened shows as added (got "${added()}")`);
    expand.on.click();
    sb.modal.text.value = "alpha gamma";
    expand.on.click();
    check(added() === "gamma", `history of ${what}: the next expand compares with the new text (got "${added()}")`);
  }
}

// A recovery question that was only closed keeps its draft: it goes away by its own id, after
// Discard or once the restored editor has written its own draft.
async function checkDraftRecovery() {
  const src = extractBlock(read("main.js"), "async function maybeOfferEditorDraftRecovery(");
  const offer = async (answer, writes = true) => {
    const calls = [];
    const sb = {
      t: (k) => k, LANG: "en", draftLastSaved: null, confirmDialog: async () => answer,
      openModal: () => calls.push("open"), promptToModal: () => ({}), rebaseModalOnStored() {},
      saveDraftNow: async () => { calls.push("save"); if (writes) sb.draftLastSaved = "written"; },
      invoke: async (cmd, args) => {
        if (cmd === "load_editor_draft") return { id: "kept:1", promptId: "neu", name: "n", text: "x", variants: "[]", updatedAt: 0 };
        calls.push(cmd + ":" + (args?.id ?? ""));
        return null;
      },
    };
    run(src, sb);
    await sb.maybeOfferEditorDraftRecovery();
    return calls.join();
  };
  const got = [await offer(false), await offer("alt"), await offer(true), await offer(true, false)];
  check(got[0] === "", `a closed question touches nothing (got ${got[0]})`);
  check(got[1] === "discard_editor_draft:kept:1", `Discard drops the kept draft (got ${got[1]})`);
  check(got[2] === "open,save,discard_editor_draft:kept:1", `a restored draft is written again before the kept one goes (got ${got[2]})`);
  check(got[3] === "open,save", `a failed write keeps the kept draft (got ${got[3]})`);
}

(async () => {
  for (const fn of [checkPaste, checkPreviewOrder, checkRestore, checkSaveAsNew, checkLibraryFollows, checkHistoryError, checkLiveDiff, checkDraftRecovery, checkDraftFlush, checkSectionsStay, checkRotateFocus, checkViewTicks, checkSearchStale]) {
    try { await fn(); } catch (e) { problems.push(`${fn.name}: ${e.message}`); }
  }
  finished();
  if (problems.length) {
    console.error("editor_restore_fixes_check: FAILED\n  " + problems.join("\n  "));
    process.exit(1);
  }
  console.log("editor_restore_fixes_check: ok");
})();
