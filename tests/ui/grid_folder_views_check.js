// Grid, grid folders, view actions and the dialogs that write what the grid shows: the real
// extracted functions run in a node vm.
// Run:  node tests/ui/grid_folder_views_check.js      Exit: 0 = clean, 1 = problems.
const { read, extractBlock, problems, check, pending, later, section, run } = require("./main_window_fixes_lib.js");
const finished = require("../finish_guard.js")();
const vm = require("vm");
const { makeDoc } = require("./mini_dom.js");

const plain = (src, marker) => extractBlock(src, marker).replace(/^export /, "");
const rect = (left, top, right, bottom) => ({ left, top, right, bottom, width: right - left, height: bottom - top });
const classes = () => {
  const set = new Set();
  return { add: (...c) => c.forEach((x) => set.add(x)), remove: (...c) => c.forEach((x) => set.delete(x)), contains: (c) => set.has(c) };
};

// A library row dropped on the grid for a prompt that sits in a folder of this view takes it out.
section(() => {
  const place = plain(read("tiles.js"), "export async function placeTile(");
  later(async () => {
    for (const onFolderCell of [false, true]) {
      const log = [];
      const view = { id: "v1", members: ["a", "b", "c"], layouts: {}, cols: 3, rows: 3 };
      const sb = run(place, {
        gridEl: { querySelector: () => (onFolderCell ? { dataset: { folderId: "f1" } } : null) },
        activeView: () => view, optFlag: () => false, viewsContaining: () => [], layoutOf: (v) => v.layouts.k || (v.layouts.k = {}),
        gridKeyOf: () => "k", cellHolders: () => new Map(), spareCell: () => null, cellKey: (c, r) => c + "," + r,
        foldersOfView: () => [{ id: "f1", members: ["a", "b", "c"], cell: [0, 0] }], folderById: () => ({ id: "f1" }),
        saveFolder: async () => { log.push("saveFolder"); return true; },
        takeOutOfFolder: async (id, cell) => { log.push("takeOut " + id + " " + cell); return true; },
        invoke: async (cmd) => { log.push(cmd); return {}; }, writeState: (write) => write(), moveTileDom: () => false,
        flipRows: (box, change) => change(), renderGrid: async () => {}, errToast() {}, assignSettings() {},
      });
      const held = { put: () => log.push("put") };
      const ok = await sb.placeTile("a", 2, 2, held);
      if (onFolderCell) check(ok === false && !log.some((l) => /set_layout|saveFolder|takeOut/.test(l)), "a folder member dropped on a folder cell changes nothing: " + log);
      else check(ok === true && log.includes("takeOut a 2,2") && !log.includes("set_layout"), "a folder member placed from the library is taken out of its folder: " + log);
    }
  });
});

// A folder member released over its own open folder stays in it.
section(() => {
  const wire = plain(read("gridFolders.js"), "export function wireGridFolders(");
  later(async () => {
    for (const [x, y, takes] of [[60, 60, false], [300, 300, true]]) {
      const taken = [];
      const hovered = [];
      const on = {};
      const sb = run(wire, {
        DRAG_THRESHOLD: 5, tileFolderBackdrop: { classList: classes() },
        tileFolderPop: { classList: classes(), setAttribute() {}, getBoundingClientRect: () => rect(40, 40, 200, 200) },
        document: { body: { appendChild() {}, classList: classes() } },
        window: { addEventListener: (type, fn) => { on[type] = fn; } },
        memberDrag: { id: "a", moved: true, offX: 0, offY: 0, el: { classList: classes() }, ghost: { style: {}, remove() {} } },
        assignMemberDrag: (v) => { sb.memberDrag = v; }, setHoverCell: (c) => hovered.push(c), endDragVisuals() {}, endMemberDragLayers() {},
        prompts: [], copyFolderMember: async () => {}, cellAt: () => ({ dataset: { col: "1", row: "1" } }),
        takeOutOfFolder: async (id, cell) => taken.push(id + " " + cell),
      });
      sb.wireGridFolders();
      on.pointermove({ clientX: x, clientY: y });
      await on.pointerup({ clientX: x, clientY: y });
      check(taken.length === (takes ? 1 : 0), `release at ${x},${y} must ${takes ? "" : "not "}take the member out: ${taken}`);
      check(!!hovered[0] === takes, `the cell under ${x},${y} must ${takes ? "" : "not "}be highlighted`);
    }
  });
});

// A redrawn tile is still the dragged prompt: no folder of one prompt with itself.
section(() => {
  const arm = plain(read("gridFolders.js"), "export function armFolderDrop(");
  let armed = 0;
  const host = { dataset: { id: "a" }, classList: classes(), style: { setProperty() {} }, getBoundingClientRect: () => rect(0, 0, 100, 100) };
  const sb = run(arm, {
    tileFoldersOn: () => true, drag: { id: "a", el: { dataset: { id: "a" } } }, TILE_FOLDER_ZONE: 50, TILE_FOLDER_HOVER_MS: 300,
    cellAt: () => ({ firstElementChild: host }), disarmFolder() {}, showFolderHint() {}, folderArm: null,
    assignFolderArm: () => { armed++; }, setTimeout: () => 0,
  });
  sb.armFolderDrop({ clientX: 50, clientY: 50, shiftKey: true });
  check(armed === 0, "a tile resting on its own cell must not arm a folder");
});

// Escape ends a running tile drag before anything else, so the release moves nothing.
section(() => {
  const main = read("main.js");
  const at = main.indexOf('document.addEventListener("keydown", (e) => {\n    if (e.key !== "Escape") return;');
  const end = main.indexOf('listen("theme-changed"', at);
  let cancelled = 0;
  let handler = null;
  run(main.slice(at, end), { drag: { moved: true }, cancelTileDrag: () => { cancelled++; }, document: { addEventListener: (t, fn) => { handler = fn; } } });
  handler({ key: "Escape", preventDefault() {} });
  check(cancelled === 1, "Escape during a drag must cancel it");
});

section(() => {
  const log = [];
  const el = { classList: classes() };
  el.classList.add("dragging");
  const sb = run(plain(read("tiles.js"), "export function cancelTileDrag("), {
    drag: { el, ghost: { remove: () => log.push("ghost") } }, memberDrag: null, resumeDragVideos: () => log.push("videos"),
    clearViewDropHover: () => log.push("tab"), disarmFolder: () => log.push("arm"), endMemberDragLayers() {}, endDragVisuals: () => log.push("visuals"),
    assignDrag: (v) => { sb.drag = v; }, assignMemberDrag() {},
  });
  sb.cancelTileDrag();
  check(sb.drag === null && !el.classList.contains("dragging") && log.join() === "ghost,videos,tab,arm,visuals", "a cancelled drag leaves nothing behind: " + log);
});

// A redraw of the grid: the open folder follows it, and a playing video goes on when it returns.
const gridSandbox = (parts) => {
  const node = () => ({ dataset: {}, style: { setProperty() {} }, classList: { toggle() {} }, children: [], appendChild(c) { this.children.push(c); return c; } });
  const sb = {
    renderGridSeq: 0, hideTileTip() {}, armVaultRelock() {}, activeView: () => ({ id: "v1", color: "", cols: 1, rows: 1 }),
    document: { hidden: false, documentElement: node(), createElement: node, createDocumentFragment: node },
    normalizeLayout: () => false, layoutOf: () => ({}), $: node, val: () => 10, foldersOfView: () => [], flag: () => false,
    placedPrompts: () => [], cellKey: (c, r) => c + "," + r, pruneGridSelection() {}, pruneChain() {}, redrawKbFocus() {}, prompts: [],
    gridMemberIds: () => [], syncBannerStack() {}, pruneVideoCache() {}, pruneThumbCache() {}, libThumbCache: 0, journalThumbCache: 0,
    renderViews() {}, fitAllTiles() {}, refreshTileFolderPop() {}, resumeDragVideos() {}, ...parts,
  };
  return run(plain(read("views.js"), "export async function renderGrid("), sb);
};
section(() => {
  later(async () => {
    let refreshed = 0;
    const gridEl = { style: {}, set innerHTML(v) {}, appendChild() {}, querySelectorAll: () => [] };
    await gridSandbox({ gridEl, refreshTileFolderPop: () => { refreshed++; } }).renderGrid(true);
    check(refreshed === 1, "a redraw must refresh the open folder");

    for (const [f, anchor, want] of [[{ id: "f1" }, {}, "open"], [undefined, null, "close"]]) {
      const log = [];
      const sb = run(plain(read("gridFolders.js"), "export function refreshTileFolderPop("), {
        tileFolderPopId: "f1", memberDrag: null, CSS: { escape: (x) => x }, gridEl: { querySelector: () => anchor }, folderById: () => f,
        tileFolderPop: { contains: () => false }, document: {}, closeTileFolderPop: () => log.push("close"),
        openTileFolderPop: () => log.push("open"),
      });
      sb.refreshTileFolderPop();
      check(log.join() === want, `an open folder must ${want} after a redraw: ${log}`);
    }
  });
});

section(() => {
  const resume = plain(read("tiles.js"), "export function resumeDragVideos(");
  later(async () => {
    for (const playing of [true, false]) {
      // The video leaves the page on the first redraw (and is paused there), then comes back.
      const video = { paused: !playing, dataset: {}, play() { this.paused = false; return Promise.resolve(); } };
      let shown = [video];
      let next = [];
      const gridEl = {
        style: {}, querySelectorAll: () => shown,
        set innerHTML(v) { shown.forEach((x) => { x.paused = true; }); shown = []; },
        appendChild() { shown = next; },
      };
      const sb = gridSandbox({ gridEl });
      sb.resumeDragVideos = run(resume, {}).resumeDragVideos;
      await sb.renderGrid(true);
      next = [video];
      await sb.renderGrid(true);
      check(video.paused === !playing, `a video that was ${playing ? "playing must go on" : "paused must stay paused"} after a view switch`);
    }
  });
});

// A command that changes what the grid shows runs inside writeState, so a state answer that is
// already on its way is not laid over it.
const WRITES = [
  ["management.js", ['"batch_prompts", { ids: remove', '"update_prompt", {', '"restore_prompt"']],
  ["gridMenus.js", ['"batch_prompts", {\n          ids: [id], action: already']],
  ["tags.js", ['"rename_tag", { old: from', '"batch_prompts", { ids: fromIds', '"batch_prompts", { ids: onlyMerged',
    '"batch_prompts", { ids, action: "tag-add"', '"rename_tag", { old: name', '"delete_tag"']],
  ["hotkeys.js", ['"update_prompt", { id, hotkey', '"update_prompt", { id, rotateAuto']],
  ["libraryBatch.js", ['"delete_prompt"', '"restore_prompts_batch"', '"restore_prompt"']],
];
section(() => {
  for (const [file, calls] of WRITES) {
    const src = read(file);
    for (const call of calls) {
      const at = src.indexOf("invoke(" + call);
      check(at >= 0 && src.slice(at - 17, at) === "writeState(() => ", `${file}: ${call} must run inside writeState`);
    }
  }
});

// Archiving while a state answer is on its way keeps the archive tag once that answer arrives.
section(() => {
  const views = read("views.js");
  const main = read("gridMenus.js");
  const from = main.indexOf('} else if (act === "archive") {');
  const to = main.indexOf("// Right-click anywhere in the header actions", from);
  const branch = main.slice(main.indexOf("{", from + 2) + 1, main.lastIndexOf("}", main.lastIndexOf("});", to) - 1));
  later(async () => {
    let answer = null;
    const state = { prompts: [{ id: "a", tags: [] }], settings: {} };
    const gridEl = { style: {}, set innerHTML(v) {}, appendChild() {}, querySelectorAll: () => [] };
    const sb = gridSandbox({
      gridEl, id: "a", prompts: [{ id: "a", tags: [] }], settings: {}, updateExamplesBanner: async () => {},
      assignPrompts: (p) => { sb.prompts = p; }, assignSettings() {}, tagKey: (x) => x, ensureArchiveTagName: async () => "arch",
      invalidateLibrarySearch() {}, libraryEl: { classList: { contains: () => true } }, errToast() {},
      invoke: (cmd) => {
        if (cmd === "get_state") return answer ? Promise.resolve(state) : new Promise((r) => { answer = () => r({ prompts: [{ id: "a", tags: [] }], settings: {} }); });
        state.prompts = [{ id: "a", tags: ["arch"] }];
        return Promise.resolve({});
      },
    });
    vm.runInContext("var renderGridNewest = null, renderGridFetches = 0, renderGridOwed = false, stateWrites = 0, writesStarted = 0; const writeWaiters = [];\n"
      + plain(views, "function cutFetches(") + "\n" + plain(views, "export async function writeState("), sb);
    const stale = sb.renderGrid();
    await vm.runInContext("(async () => {" + branch + "})()", sb);
    answer();
    await stale;
    await new Promise((r) => setImmediate(r));
    check(sb.prompts[0].tags.join() === "arch", "an older state answer must not undo the archive tag: " + sb.prompts[0].tags);
  });
});

// More pictures on the view than the cache limit: none of them is asked for twice.
section(() => {
  later(async () => {
    const view = { members: Array.from({ length: 100 }, (_, i) => "p" + i) };
    let calls = 0;
    const sb = run(plain(read("tiles.js"), "export function imageOf("), {
      imgCache: new Map(), imgCacheRev: new Map(), imgPending: new Set(), IMG_CACHE_MAX: 80,
      activeView: () => view, scheduleImagePaint() {}, invoke: async (_, { id }) => { calls++; return "data:" + id; },
    });
    const draw = async (ids) => {
      calls = 0;
      ids.forEach((id) => sb.imageOf({ id, has_image: true }));
      await new Promise((r) => setImmediate(r));
      return calls;
    };
    await draw(view.members);
    check((await draw(view.members)) === 0, `a redraw of 100 picture tiles must not ask again (${calls} calls)`);
    await draw(Array.from({ length: 100 }, (_, i) => "other" + i));
    check(sb.imgCache.size === 180, `pictures outside the view stay capped at 80 (cache holds ${sb.imgCache.size})`);
    check((await draw(view.members)) === 0, "pictures of the view survive other ones being loaded");
  });
});

// A group of three in the duplicate finder shows every text of every prompt.
section(() => {
  const doc = makeDoc();
  const els = {};
  const sb = run("var compareState = { prompts: [{ id: 'a', t: ['A', 'B'] }, { id: 'b', t: ['A'] }, { id: 'c', t: ['A', 'C'] }], dupGroup: null };\n"
    + plain(read("management.js"), "export function renderCompareView("), {
    document: doc, $: (id) => els[id] || (els[id] = doc.createElement("div")), t: (k) => k, flag: () => false, lastEdited: {},
    compareEntryList: (p) => p.t, splitDiffSides: () => null, takeCompareSide() {}, closeCompareView() {},
  });
  sb.renderCompareView();
  const shown = els["compare-body"].querySelectorAll(".compare-entry").map((e) => e.textContent).join();
  check(shown === "A,B,A,A,C", "every entry of a group of three must be shown: " + shown);
});

// One opening of the duplicate finder counts as one use, however often it rescans.
section(() => {
  const src = read("management.js");
  const doc = makeDoc();
  const els = {};
  let uses = 0;
  const sb = run("var dupScanBusy = false, dupScanPending = false;\n" + plain(src, "export async function openDupes(") + "\n" + plain(src, "export async function scanDupes("), {
    document: doc, $: (id) => els[id] || (els[id] = doc.createElement("div")), t: (k) => k, val: () => 90, rememberOpener() {},
    errToast() {}, invoke: async () => [], recordToolUsage: () => { uses++; }, setTimeout,
  });
  later(async () => {
    await sb.openDupes();
    await sb.scanDupes();
    await sb.scanDupes();
    check(uses === 1, `one opening and two rescans must count one use, counted ${uses}`);
  });
});

// A duplicated view whose grid size is refused is still shown: it exists and is active.
section(() => {
  const log = [];
  const sb = run(plain(read("views.js"), "export async function duplicateView("), {
    writeState: (write) => write(), assignSettings() {}, settings: { active_view: "new" }, t: (k) => k,
    invoke: async (cmd) => { if (cmd === "set_view_grid") throw "locked"; return {}; },
    errToast: () => log.push("error"), renderViews: () => log.push("tabs"), renderGrid: async () => log.push("grid"),
  });
  later(async () => {
    await sb.duplicateView({ name: "v", color: "", cols: 2, rows: 2 });
    check(log.join() === "error,tabs,grid", "a half-made copy must be drawn: " + log);
  });
});

Promise.all(pending).then(() => {
  finished();
  problems.forEach((p) => console.log("FAIL " + p));
  console.log(problems.length ? `${problems.length} problem(s)` : "OK");
  process.exitCode = problems.length ? 1 : 0;
});
