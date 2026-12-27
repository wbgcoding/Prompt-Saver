// Grid, grid folders, view actions and the dialogs that write what the grid shows: the real
// extracted functions run in a node vm.
// Run:  node tests/ui/grid_folder_views_check.js      Exit: 0 = clean, 1 = problems.
const { read, extractBlock, problems, check, pending, later, section, run } = require("./main_window_fixes_lib.js");
const finished = require("../finish_guard.js")();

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

Promise.all(pending).then(() => {
  finished();
  problems.forEach((p) => console.log("FAIL " + p));
  console.log(problems.length ? `${problems.length} problem(s)` : "OK");
  process.exitCode = problems.length ? 1 : 0;
});
