// Library, editor and view guards (real extracted source of ui/library.js and ui/views.js in
// node vms): a single-row change keeps the paged rows and scroll position, the panel opens its
// two reads in parallel, a batch delete leaves the batch bar in the state of an empty selection,
// a trash call and a view delete ignore a second click, a busy clipboard reaches the user.
// Run:  node tests/ui/library_guards_check.js      Exit: 0 = clean, 1 = problems.
const fs = require("fs");
const path = require("path");
const vm = require("vm");

const read = (rel) => fs.readFileSync(path.join(__dirname, "..", "..", "ui", rel), "utf8").replace(/\r\n/g, "\n");
// The editor is split into several modules; its checks read the parts as one text, in source order.
const readEditor = () => ["editorKernel.js", "editorFields.js", "editorDraft.js", "editorSession.js", "editorVault.js", "editorMd.js", "editorHistory.js", "editorFile.js", "editorRotate.js", "editorBind.js", "editor.js"]
  .map((n) => read(n)).join("\n");
// The library is split into several modules; its checks read the parts as one text, in source order.
const readLibrary = () => ["libraryKernel.js", "libraryThumbs.js", "libraryFilters.js", "librarySearch.js", "libraryList.js", "libraryBatch.js", "libraryCopy.js", "libraryBind.js"]
  .map((n) => read(n)).join("\n").replace(/^import .*$/gm, "");
// The kernel setters, for a vm that stands in for the kernel by plain globals.
const librarySetters = () => read("libraryKernel.js").split("\n").filter((l) => /^export function (assign\w+|presetLibQuery)\(/.test(l))
  .map((l) => l.replace(/^export /, "")).join("\n");
const librarySrc = readLibrary();

// The text from `marker` to the end of the brace block that follows its parameter list.
function extractBlock(src, marker) {
  const start = src.indexOf(marker);
  if (start === -1) throw new Error(`could not find (source text changed?): ${marker}`);
  const braceStart = src.indexOf("{", src.indexOf(")", start));
  let depth = 0;
  for (let i = braceStart; i < src.length; i++) {
    if (src[i] === "{") depth++;
    else if (src[i] === "}" && --depth === 0) return src.slice(start, i + 1);
  }
  throw new Error(`unbalanced braces after: ${marker}`);
}
const stripExport = (s) => s.replace(/^export /, "");
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

const problems = [];
const check = (ok, msg) => { if (!ok) problems.push(msg); };

// ---- A fake element tree, enough for renderLibrary and appendLibRows.
function fakeEl() {
  const el = {
    children: [], style: { setProperty() {} }, dataset: {}, scrollTop: 0, textContent: "", title: "",
    classList: { toggle() {}, add() {}, remove() {}, contains: () => false },
    setAttribute() {}, remove() {}, querySelector: () => null, closest() { return el; },
    appendChild(c) { el.children.push(...(c.isFrag ? c.children : [c])); return c; },
  };
  let html = "";
  Object.defineProperty(el, "innerHTML", {
    get: () => html,
    set(v) { html = v; el.children = []; el.scrollTop = 0; }, // a browser resets the scroll with the content
  });
  return el;
}

// ---- 149: renderLibrary({ keepPlace })
function pagedRender() {
  const list = fakeEl();
  const els = new Map();
  const sandbox = {
    $: (id) => (id === "library-list" ? list : (els.has(id) ? els.get(id) : (els.set(id, fakeEl()), els.get(id)))),
    document: { createDocumentFragment: () => ({ isFrag: true, children: [], appendChild(c) { this.children.push(c); } }), createElement: () => fakeEl() },
    IntersectionObserver: class { observe() {} unobserve() {} disconnect() {} },
    prompts: Array.from({ length: 1000 }, (_, i) => ({ id: `p${i}`, name: `n${i}` })),
    archiveTagName: () => "arch", t: (k) => k, libScoreCache: new Map(), fillLibrarySort() {}, fillLibraryType() {}, syncLibraryCols() {}, showRowCheck() {}, flipRows: (box, change) => change(),
    makeVideoObserver: () => ({ disconnect() {} }), holdRowFocus: () => () => {},
    flag: () => false, val: () => 100, renderTagFilter() {}, libMatches: () => true,
    updateLibraryCount() {}, sortLibraryItems() {}, layoutOf: () => ({}), activeView: () => ({ id: "v" }),
    foldersOfView: () => [], libQuery: "", libSelected: new Set(), updateBatchBar() {}, tagsOn: () => false, buildLibRow: (p) => ({ id: p.id }),
    prepareIndexedSearch: () => false,
    optFlag: () => false, libFav: false, libTypes: new Set(), libTags: new Set(), LIB_HIT_PAGE: 300,
    libraryHitsPartial: () => false, libraryMatchCount: () => 0, libSortMode: () => "default",
  };
  vm.createContext(sandbox);
  const code = [
    librarySetters(),
    "const LIB_PAGE = 100; let libItems = [], libShown = 0, libCtx = null, libById = new Map(), libMoreObs = null;",
    "let libDisplayOrder = [], _libObs = null, _activeVidObs = null, libIndexedScores = null;",
    "function invalidateLibrarySearch() {}",
    "const LIB_STARRED_MAX = 5000;",
    extractBlock(librarySrc, "function searchPaging("),
    extractBlock(librarySrc, "function libraryItems("),
    stripExport(extractBlock(librarySrc, "export function renderLibrary(")),
    extractBlock(librarySrc, "function appendLibRows("),
    "this.api = { renderLibrary, appendLibRows, shown: () => libShown, built: () => libById.size, order: () => libItems.map((p) => p.id) };",
  ].join("\n");
  vm.runInContext(code, sandbox);
  return { api: sandbox.api, list, sandbox };
}

function checkKeepPlace() {
  const { api, list } = pagedRender();
  api.renderLibrary();
  check(api.shown() === 100, `a plain render shows the first page (got ${api.shown()})`);
  check(api.built() === 100, `only the built rows are looked up by id (got ${api.built()})`);
  api.appendLibRows(); api.appendLibRows(); api.appendLibRows();
  check(api.shown() === 400, `paging three times shows 400 rows (got ${api.shown()})`);
  list.scrollTop = 5400;
  api.renderLibrary({ keepPlace: true });
  check(api.shown() >= 400, `keepPlace keeps the paged rows (libShown ${api.shown()}, want >= 400)`);
  check(list.scrollTop === 5400, `keepPlace restores the scroll position (got ${list.scrollTop})`);
  api.renderLibrary();
  check(api.shown() === 100 && list.scrollTop === 0, `a plain render still resets (libShown ${api.shown()}, scrollTop ${list.scrollTop})`);
  // Favorites lead, each group keeps its order.
  const starred = pagedRender();
  for (const i of [7, 3, 900]) starred.sandbox.prompts[i].favorite = true;
  starred.api.renderLibrary();
  const order = starred.api.order();
  check(order.slice(0, 4).join() === "p3,p7,p900,p0" && order.length === 1000, `favorites float to the top in order (got ${order.slice(0, 4)})`);
  // A shrunken result: the target is clamped to what exists, no endless paging.
  const fewer = pagedRender();
  fewer.sandbox.prompts.length = 300;
  fewer.api.renderLibrary();
  fewer.api.appendLibRows();
  fewer.api.appendLibRows();
  fewer.sandbox.prompts.length = 250;
  fewer.api.renderLibrary({ keepPlace: true });
  check(fewer.api.shown() === 250, `keepPlace clamps to the remaining items (got ${fewer.api.shown()})`);
  // Callers that pass something else than an options object (tag bar, debounce) still work.
  check((() => { try { api.renderLibrary(undefined); api.renderLibrary({}); return true; } catch { return false; } })(), "renderLibrary accepts no options");
  const indexed = pagedRender();
  let requests = 0;
  indexed.sandbox.prepareIndexedSearch = () => { requests++; return false; };
  indexed.sandbox.libQuery = "match";
  indexed.sandbox.prompts.length = 3;
  indexed.api.renderLibrary();
  check(requests === 1 && indexed.api.shown() === 0, "even 3 prompts wait for the indexed scores");
  indexed.sandbox.libQuery = "";
  indexed.api.renderLibrary();
  check(requests === 1 && indexed.api.shown() === 3, "a blank query never asks the index");

  // A big library lets the index answer with its best hits only, when the list needs nothing more.
  const pagingOf = (setup) => {
    const big = pagedRender();
    big.sandbox.tagsOn = () => true;
    big.sandbox.prompts[4].favorite = true;
    big.sandbox.prompts[5].favorite = true;
    big.sandbox.prompts[5].secret = true;
    let seen = "none";
    big.sandbox.prepareIndexedSearch = (keep, paging) => { seen = paging; return false; };
    big.sandbox.libQuery = "a";
    if (setup) setup(big.sandbox);
    big.api.renderLibrary();
    return seen;
  };
  check(JSON.stringify(pagingOf()) === '{"favorites":["p4"]}', "a big library in relevance order pages and names its starred prompts");
  check(pagingOf((sb) => { sb.prompts.length = 500; }) === null, "a small library keeps the whole answer");
  check(pagingOf((sb) => { sb.libFav = true; }) === null, "the favorites filter needs the whole answer");
  check(pagingOf((sb) => { sb.libTypes.add("text"); }) === null, "a type filter needs the whole answer");
  check(pagingOf((sb) => { sb.libTags.add("x"); }) === null, "a tag filter needs the whole answer");
  check(pagingOf((sb) => { sb.optFlag = () => true; }) === null, "picture hits need the whole answer");
  check(pagingOf((sb) => { sb.libSortMode = () => "name"; }) === null, "another sort order needs the whole answer");
}

// ---- 150: opening the library starts both reads at once
async function checkOpenParallel() {
  let inFlight = 0, maxInFlight = 0;
  const slow = () => new Promise((resolve) => {
    inFlight++; maxInFlight = Math.max(maxInFlight, inFlight);
    setTimeout(() => { inFlight--; resolve(); }, 40);
  });
  let handler = null, selectMode = null;
  const el = () => ({ value: "", classList: { add() {}, remove() {}, toggle() {} }, setAttribute() {}, focus() {}, addEventListener() {} });
  const sandbox = {
    $: (id) => (id === "library-btn" ? { addEventListener: (_, fn) => { handler = fn; } } : el()),
    refreshLastEdited: slow, refreshClipInbox: slow,
    libPresetQuery: null, libTypes: new Set(), libSelected: new Set(), libraryEl: { classList: { remove() {} } },
    typeFilterOf: () => [], paintTypeChips() {}, fillLibraryType() {}, syncLibraryToggle() {}, setLibraryTab() {},
    libraryTab: "history", flag: () => false,
    setLibSelectMode(on) { selectMode = on; },
  };
  vm.createContext(sandbox);
  const marker = '$("library-btn").addEventListener("click", async () => {';
  const block = extractBlock(librarySrc, marker);
  vm.runInContext(`${librarySetters()}
let libQuery = "", libFav = false, libShowArchive = false, libSelectMode = false, libLastId = null;\n${block});`, sandbox);
  await handler();
  check(maxInFlight === 2, `the library open starts both reads before either finishes (max in flight ${maxInFlight}, want 2)`);
  check(selectMode === false, "the library opens with the select mode fully off, checkbox column included");
}

// ---- 151: the batch bar state after a batch delete
async function checkBatchBar() {
  // Library: the delete empties the selection, so the bar must read as "nothing selected".
  {
    let handler = null;
    const btn = { disabled: false };
    const sandbox = {
      $: () => ({ addEventListener: (_, fn) => { handler = fn; } }),
      invoke: async () => null, undoToast() {}, t: (k) => k, restoreBatchDelete() {},
      doBatch: async () => { sandbox.libSelected.clear(); return true; },
      updateBatchBar: () => { btn.disabled = sandbox.libSelected.size === 0; },
      libSelected: new Set(["a", "b"]),
    };
    vm.createContext(sandbox);
    vm.runInContext(extractBlock(librarySrc, '$("lib-batch-delete").addEventListener("click", async (e) => {') + ");", sandbox);
    await handler({ currentTarget: btn });
    check(btn.disabled === true, "after a library batch delete the bar button reads as disabled (empty selection)");
  }
  // Grid: the bar hides itself for an empty selection; the button stays enabled for the next one.
  {
    let handler = null, barUpdates = 0;
    const btn = { disabled: false };
    const sandbox = {
      $: () => ({ addEventListener: (_, fn) => { handler = fn; } }),
      invoke: async () => null, undoToast() {}, t: (k) => k, restoreBatchDelete() {},
      doGridBatch: async () => { sandbox.gridSelected.clear(); return true; },
      updateGridBatchBar: () => { barUpdates++; },
      gridSelected: new Set(["a", "b"]),
    };
    vm.createContext(sandbox);
    vm.runInContext(extractBlock(librarySrc, '$("grid-batch-delete").addEventListener("click", async (e) => {') + ");", sandbox);
    await handler({ currentTarget: btn });
    check(barUpdates === 1, `the grid batch bar is refreshed once after the delete (got ${barUpdates})`);
    check(btn.disabled === false, "the grid delete button is enabled again for the next selection");
  }
}

// ---- 153: a second trash call for the same prompt is ignored while the first runs
async function checkTrashOnce() {
  const code = `const trashing = new Set();\n${stripExport(extractBlock(librarySrc, "export async function trashPromptWithUndo("))}\nthis.trash = trashPromptWithUndo;`;
  const make = (deleteResult) => {
    const sb = {
      toasts: 0, deletes: 0, prompts: [{ id: "p1", name: "N", text: "x" }],
      invoke: async (cmd) => {
        if (cmd === "placement_snapshot") return [];
        sb.deletes++;
        await sleep(30);
        return deleteResult;
      },
      writeState: (write) => write(), undoToast() { sb.toasts++; }, errToast() {}, t: (k) => k, restoreBatchDelete() {}, dropFromLibSelection() {},
    };
    vm.createContext(sb);
    vm.runInContext(code, sb);
    return sb;
  };
  const twice = make(true);
  const results = await Promise.all([twice.trash("p1", "N"), twice.trash("p1", "N")]);
  check(twice.toasts === 1, `two quick trash calls show one undo toast (got ${twice.toasts})`);
  check(twice.deletes === 1, `two quick trash calls send one delete (got ${twice.deletes})`);
  check(results[0] === true && results[1] === false, `first call true, second false (got ${results})`);
  await twice.trash("p1", "N"); // the guard is released afterwards
  check(twice.deletes === 2, "a later trash call for the same id goes through again");
  const gone = make(false);
  const r = await gone.trash("p1", "N");
  check(r === "gone" && gone.toasts === 0, `an already trashed prompt gives no toast and "gone" (result ${r}, toasts ${gone.toasts})`);
  const failing = make(true);
  failing.invoke = async (cmd) => { if (cmd === "placement_snapshot") return []; throw new Error("save failed"); };
  const failed = await failing.trash("p1", "N");
  check(failed === false && failing.toasts === 0, `a failed delete answers false without an undo toast (result ${failed})`);
}

// A delete that finds the prompt already gone (the second of a double click, or another window
// deleted it) counts as done for the callers: the editor closes, the row and the grid refresh,
// and neither an undo toast nor an error toast shows.
async function checkAlreadyGoneIsDone() {
  const trashCode = `const trashing = new Set();\n${stripExport(extractBlock(librarySrc, "export async function trashPromptWithUndo("))}\nthis.trash = trashPromptWithUndo;`;
  const world = (extra) => {
    const sb = {
      undo: 0, errors: 0, closed: 0, grids: 0, renders: 0, prompts: [{ id: "p1", name: "N", text: "x" }],
      invoke: async (cmd) => (cmd === "placement_snapshot" ? [] : false),
      writeState: (write) => write(), undoToast() { sb.undo++; }, errToast() { sb.errors++; }, t: (k) => k, restoreBatchDelete() {}, dropFromLibSelection() {},
      closeModal() { sb.closed++; }, renderGrid: async () => { sb.grids++; }, renderLibrary() { sb.renders++; }, glideLibrary() { sb.renders++; }, flipRows: (box, change) => change(),
      libraryEl: { classList: { contains: () => false } },
      assignPrompts(list) { sb.prompts = list; }, ...extra,
    };
    vm.createContext(sb);
    vm.runInContext(trashCode, sb);
    sb.trashPromptWithUndo = sb.trash;
    return sb;
  };

  // The editor's delete button.
  let handler = null;
  const ed = world({ modalState: { mode: "edit", id: "p1" }, modal: { name: { value: "N" }, delete: { addEventListener: (_, fn) => { handler = fn; } } } });
  vm.runInContext(extractBlock(readEditor(), 'modal.delete.addEventListener("click", async () => {') + ");", ed);
  await handler();
  check(ed.closed === 1, `the editor closes when the prompt was already gone (closed ${ed.closed})`);
  check(ed.grids === 1 && ed.renders === 1, `the grid and the library refresh (grid ${ed.grids}, library ${ed.renders})`);
  check(ed.undo === 0 && ed.errors === 0, `no undo or error toast (undo ${ed.undo}, error ${ed.errors})`);

  // The library row's delete icon.
  const lib = world({
    libById: new Map([["p1", { id: "p1", name: "N" }]]),
    icon: { classList: { contains: (c) => c === "lib-delete" } },
  });
  vm.runInContext(extractBlock(librarySrc, "async function libIconAction(") + "\nthis.act = libIconAction;", lib);
  await lib.act(lib.icon, "p1");
  check(lib.prompts.length === 0 && lib.renders === 1 && lib.grids === 1, `the library row and the grid refresh (prompts ${lib.prompts.length}, library ${lib.renders}, grid ${lib.grids})`);
  check(lib.undo === 0 && lib.errors === 0, `the library delete shows no toast (undo ${lib.undo}, error ${lib.errors})`);
}

// ---- 154: a second click on the view delete is ignored while the first runs
async function checkViewDeleteUndoFolders() {
  const src = read("views.js");
  const folder = { id: "tf1", name: "Mails", color: "#aa3300", view_id: "v1", cell: [1, 0], members: ["a", "b"] };
  const far = { id: "tf2", name: "Far", color: "", view_id: "v1", cell: [7, 7], members: ["c", "d"] };
  const other = { id: "tf3", name: "Other", color: "", view_id: "v2", cell: [0, 0], members: ["e", "f"] };
  const state = {
    active_view: "v1",
    views: [{ id: "v1", name: "V", color: "", cols: 3, rows: 2, members: ["a", "b", "c", "d"] }, { id: "v2", name: "W", cols: 3, rows: 2, members: [] }],
    tile_folders: [folder, far, other],
  };
  const answer = () => JSON.parse(JSON.stringify(state));
  const calls = [];
  let handler = null;
  let undo = null;
  const sandbox = {
    viewModal: { delete: { addEventListener: (_, fn) => { handler = fn; } } },
    prompts: ["a", "b", "c", "d", "e", "f"].map((id) => ({ id })),
    settings: answer(), viewModalId: "v1", libraryEl: { classList: { contains: () => true } },
    closeViewModal() {}, renderViews() {}, renderGrid: async () => {}, renderLibrary() {}, errToast() {}, batchErrorToast() {},
    undoToast(_, fn) { undo = fn; }, t: (k) => k, val: () => 8,
    assignSettings(v) { sandbox.settings = v; }, writeState: (write) => write(),
    invoke: async (cmd, a) => {
      calls.push(cmd);
      if (cmd === "delete_view") {
        state.views = state.views.filter((v) => v.id !== a.id);
        state.tile_folders = state.tile_folders.filter((f) => f.view_id !== a.id);
        state.active_view = "v2";
      } else if (cmd === "add_view") {
        state.views.push({ id: "v3", name: a.name, color: a.color, cols: 5, rows: 4, members: [] });
        state.active_view = "v3";
      } else if (cmd === "save_tile_folder") {
        state.tile_folders.push({ id: `new${calls.length}`, name: a.name, color: a.color, view_id: a.viewId, cell: a.cell, members: a.members });
      } else if (cmd === "batch_prompts") {
        state.views.find((v) => v.id === a.viewId).members = a.ids;
      }
      return answer();
    },
  };
  vm.createContext(sandbox);
  const helper = src.includes("async function restoreViewFolders(")
    ? extractBlock(src, "async function restoreViewFolders(") : "";
  vm.runInContext(`let viewDeleting = false;\n${helper}\n${stripExport(extractBlock(src, "export async function restoreDeletedView("))}\n`
    + `${extractBlock(src, 'viewModal.delete.addEventListener("click", async () => {')});`, sandbox);
  await handler();
  await undo();
  const back = state.tile_folders.filter((f) => f.view_id === "v3").map((f) => [f.name, f.color, f.cell, f.members]);
  check(JSON.stringify(back) === JSON.stringify([["Mails", "#aa3300", [1, 0], ["a", "b"]], ["Far", "", [0, 0], ["c", "d"]]]),
    `undo of a deleted view brings its grid folders back (got ${JSON.stringify(back)})`);
  check(calls.indexOf("save_tile_folder") >= 0 && calls.indexOf("save_tile_folder") < calls.indexOf("batch_prompts"),
    `folders are recreated before the members are added (got ${calls.join(",")})`);
}

async function checkViewDeleteOnce() {
  const viewsSrc = read("views.js");
  let handler = null, calls = 0;
  const sandbox = {
    viewModal: { delete: { addEventListener: (_, fn) => { handler = fn; } } },
    settings: { views: [{ id: "v1", name: "V" }], active_view: "" }, viewModalId: "v1",
    closeViewModal() {}, renderViews() {}, renderGrid: async () => {}, undoToast() {}, assignSettings() {}, errToast() {},
    restoreDeletedView() {}, t: (k) => k, writeState: (write) => write(),
    invoke: async () => { calls++; await sleep(30); return {}; },
  };
  vm.createContext(sandbox);
  const block = extractBlock(viewsSrc, 'viewModal.delete.addEventListener("click", async () => {');
  vm.runInContext(`let viewDeleting = false;\n${block});`, sandbox);
  await Promise.all([handler(), handler()]);
  check(calls === 1, `two quick clicks on the view delete send one delete_view (got ${calls})`);
  await handler();
  check(calls === 2, "the guard is released: a later delete goes through");

  // The dialog of another view opened while the delete is on its way stays open.
  let closed = 0, sent = null;
  sandbox.closeViewModal = () => { closed++; };
  sandbox.invoke = async (_, args) => { sandbox.viewModalId = "v2"; sent = args.id; return {}; };
  await handler();
  check(sent === "v1" && closed === 0, `another view's dialog opened meanwhile: deleted ${sent}, closed ${closed}`);
  sandbox.viewModalId = "v1";
  sandbox.invoke = async () => ({});
  await handler();
  check(closed === 1, `the dialog of the deleted view closes (closed ${closed})`);
}

// ---- 155: a busy clipboard in a library copy reaches the user
async function checkBusyClipboard() {
  const checkedSrc = stripExport(extractBlock(read("floatShared.js"), "export async function copyTextChecked("));
  const make = (copyTextAnswer) => {
    const sb = {
      toasts: [], copyTextCalls: 0,
      readyForCopy: async (p) => p, varTokens: () => ["x"], resolveVars: async (s) => s, flag: () => false,
      invoke: async (cmd) => { if (cmd === "copy_text") { sb.copyTextCalls++; return copyTextAnswer; } return true; },
      errToast: (e) => { sb.toasts.push(String(e)); },
    };
    vm.createContext(sb);
    vm.runInContext(`${checkedSrc}\n${stripExport(extractBlock(librarySrc, "export async function copyResolved("))}\nthis.copyResolved = copyResolved;`, sb);
    return sb;
  };
  const prompt = () => ({ id: "p1", text: "{{x}}", variants: [] });
  const busy = make(false);
  const out = {};
  const ok = await busy.copyResolved(prompt(), out);
  check(ok === false, `a busy clipboard makes the library copy report false (got ${ok})`);
  check(busy.toasts.length === 1 && busy.toasts[0] === "clipboard write failed", `a busy clipboard shows one error toast (got ${JSON.stringify(busy.toasts)})`);
  check(out.text === undefined, "a failed copy leaves no copied text behind");
  const fine = make(true);
  const out2 = {};
  const ok2 = await fine.copyResolved(prompt(), out2);
  check(ok2 === true && fine.toasts.length === 0 && out2.text === "{{x}}", `a successful copy stays silent and reports the text (ok ${ok2}, toasts ${fine.toasts.length}, text ${out2.text})`);
}

// ---- select-all on a search answered with its best hits only: every match or nothing
async function checkSelectAllPartial() {
  const run = async (fetchWorks) => {
    let handler = null, partial = true;
    const sb = {
      $: () => ({ addEventListener: (_, fn) => { handler = fn; } }),
      libDisplayOrder: ["a", "b", "c"], libSelected: new Set(), errors: [], renders: 0,
      libraryHitsPartial: () => partial,
      loadMoreSearchHits: async () => { if (fetchWorks) partial = false; return fetchWorks; },
      renderLibrary() { sb.renders++; }, glideLibrary() { sb.renders++; }, flipRows: (box, change) => change(), applyLibSelectionDom() {}, updateBatchBar() {},
      errToast(e) { sb.errors.push(String(e)); },
    };
    vm.createContext(sb);
    vm.runInContext(extractBlock(librarySrc, '$("lib-batch-all").addEventListener("click", async () => {') + ");", sb);
    await handler();
    return sb;
  };
  const ok = await run(true);
  check([...ok.libSelected].join() === "a,b,c" && ok.errors.length === 0 && ok.renders === 1, `select-all with the rest fetched selects every id (got ${[...ok.libSelected]}, errors ${ok.errors})`);
  const failed = await run(false);
  check(failed.libSelected.size === 0, `select-all selects nothing when the rest did not arrive (got ${[...failed.libSelected]})`);
  check(failed.errors.join() === "search-hits-incomplete", `a failed fetch shows the error toast (got ${failed.errors})`);
  check(/"search-hits-incomplete": "errSearchHitsIncomplete"/.test(read("errors.js")), "the failure code has a translated text");
}

const finished = require("../finish_guard.js")();
async function main() {
  checkKeepPlace();
  await checkBusyClipboard();
  await checkViewDeleteOnce();
  await checkViewDeleteUndoFolders();
  await checkOpenParallel();
  await checkBatchBar();
  await checkSelectAllPartial();
  await checkTrashOnce();
  await checkAlreadyGoneIsDone();
  finished();
  if (problems.length) {
    console.error("library_guards_check: FAILED\n  " + problems.join("\n  "));
    process.exit(1);
  }
  console.log("library_guards_check: ok");
}
main().catch((e) => { console.error(e); process.exit(1); });
