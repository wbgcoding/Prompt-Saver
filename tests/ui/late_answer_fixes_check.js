// What the user did last wins over an answer that comes later: colour picks over a cleared
// selection, a tile drop over a view switch, Shift let go while a chain pick still asks, a chain
// strip redrawn under a drag, a recording saved while a question is open. Real extracted source.
// Run:  node tests/ui/late_answer_fixes_check.js      Exit: 0 = clean, 1 = problems.
// UI_CHECK_DIR points it at another copy of ui/.
const { read, extractBlock, problems, check, pending, later, run } = require("./main_window_fixes_lib.js");
const finished = require("../finish_guard.js")();
const plain = (src, marker) => extractBlock(src, marker).replace(/^export /, "");
const tick = () => new Promise((r) => setImmediate(r));
const deferred = () => { let resolve; const promise = new Promise((r) => { resolve = r; }); return { promise, resolve }; };

// A second colour in the same open picker recolours the same prompts, although the first one
// cleared the selection.
later(async () => {
  for (const wrapId of ["lib-batch-colors", "grid-batch-colors"]) {
    const sent = [];
    const selected = new Set(["a", "b"]);
    let pick = null;
    let open = null;
    const batch = async (action, extra, ids) => { sent.push(`${extra.color}:${[...(ids || selected)]}`); selected.clear(); };
    const sb = run(plain(read("libraryBatch.js"), "export function buildBatchColors("), {
      $: () => ({ dataset: {} }), COLORS: ["#111"], gridSelected: selected, libSelected: selected, doGridBatch: batch, doBatch: batch,
      setTimeout, clearTimeout, buildSwatches: (wrap, cur, onPick, onFree) => { open = onFree; },
      openColorPop: (anchor, cur, onPick) => { pick = onPick; },
    });
    sb.buildBatchColors(wrapId);
    const settle = () => new Promise((r) => setTimeout(r, 260));
    open({}, "");
    pick("A");
    await settle();
    pick("B");
    await settle();
    check(sent.join(" ") === "A:a,b B:a,b", `${wrapId}: two colours in one opening sent: ${sent.join(" ")}`);
    open({}, "");
    pick("C");
    await settle();
    check(sent.length === 2, `${wrapId}: an opening without a selection must send nothing: ${sent.join(" ")}`);
  }
});

// A tile dropped on a folder cell belongs to the view it was dropped on, even when another view
// is opened before the folder has made room.
later(async () => {
  for (const gone of [false, true]) {
    const calls = [];
    const saved = deferred();
    const make = (id) => ({ id, cols: 3, rows: 3, members: ["a"], layouts: { k: { a: [0, 0] } } });
    const views = [make("A"), make("B")];
    let active = views[0];
    const sb = run(plain(read("tiles.js"), "export async function placeTile("), {
      settings: { views }, gridEl: { querySelector: () => ({ dataset: { folderId: "f" } }) },
      activeView: () => active, layoutOf: (v) => v.layouts.k, gridKeyOf: () => "k", optFlag: () => false,
      viewsContaining: (id, except) => sb.settings.views.filter((v) => v.id !== except && v.members.includes(id)),
      foldersOfView: () => [{ id: "f", members: [], cell: [1, 1] }], folderById: () => ({ id: "f" }), saveFolder: () => saved.promise,
      cellHolders: () => new Map(), spareCell: () => null, cellKey: (c, r) => c + "," + r,
      invoke: async (cmd, args) => { calls.push([cmd, args.viewId]); return {}; }, writeState: (write) => write(),
      moveTileDom: () => { calls.push(["dom", active.id]); return true; }, flipRows: (box, change) => change(),
      renderGrid: async () => { calls.push(["render", active.id]); }, errToast() {}, assignSettings() {}, takeOutOfFolder: async () => true,
    });
    const placing = sb.placeTile("a", 1, 1, { put: () => calls.push(["put"]) });
    active = views[1];
    if (gone) sb.settings.views = [views[1]];
    saved.resolve(true);
    const ok = await placing;
    const said = JSON.stringify(calls);
    check(!calls.some(([cmd, view]) => cmd === "dom" || (cmd === "batch_prompts" && view === "A") || (cmd === "set_layout" && view !== "A")),
      `a drop must not land in the view opened meanwhile (view gone: ${gone}): ${said}`);
    check(calls.some(([cmd]) => cmd === "put"), `the held tile is put down (view gone: ${gone}): ${said}`);
    if (gone) check(ok === false && !calls.some(([cmd]) => cmd === "set_layout"), `a view deleted meanwhile takes no tile: ${said}`);
    else check(ok === true && calls.some(([cmd, view]) => cmd === "set_layout" && view === "A"), `the drop is stored in its own view: ${said}`);
  }
});

// Shift let go while a prompt still asks for its placeholders: the chain waits for the answer.
later(async () => {
  const chain = read("chain.js");
  const picks = chain.slice(chain.indexOf("export const chainPicking"), chain.indexOf("// The tile's own chain-start button")).replace(/^export /gm, "");
  const flow = read("copyFlow.js");
  const shift = flow.slice(flow.indexOf("let shiftChain = false;"), flow.indexOf('window.addEventListener("blur", endShiftChain);'));
  for (const [answer, lock] of [["filled", true], ["filled", false], [null, true]]) {
    const on = {};
    const log = [];
    const fill = deferred();
    const sb = run(`let chainMode = false; const chainSel = [];\n${picks}\n${shift}\nglobalThis.pick = toggleChainPick; globalThis.state = () => ({ chainMode, chainSel });
      function setChainMode(v) { chainMode = v; if (!v) chainSel.length = 0; log.push("mode " + v); }`, {
      log, chainTexts: new Map(), chainRaw: new Map(), chainSecret: new Set(), isTextPrompt: () => true, readyForCopy: async (p) => p,
      invoke: async () => null, varTokens: () => ["x"], resolveVars: () => fill.promise, refreshChainUi() {}, pushChainClipboard: () => log.push("push"),
      kbFocus: true, flag: (k) => k !== "chainLock" || lock, setChainLock: () => log.push("lock"),
      document: { addEventListener: (type, fn) => { on[type] = fn; }, querySelector: () => null },
    });
    const key = { key: "Shift", target: { closest: () => null } };
    on.keydown(key);
    const picking = sb.pick({ id: "a", text: "{?x}" });
    await tick();
    on.keyup(key);
    check(sb.state().chainMode, `Shift let go during the question must not end the chain (${answer}, ${lock})`);
    fill.resolve(answer);
    await picking;
    const now = sb.state();
    if (answer) check(now.chainMode && now.chainSel.join() === "a" && log.includes("push") && log.includes("lock") === lock, `the answered pick is in the chain (${lock}): ${log}`);
    else check(!now.chainMode && !now.chainSel.length && !log.includes("lock"), `a declined question ends the chain: ${log}`);
  }
});

// The strip was redrawn during the drag: the release must not move another step.
{
  const list = { isConnected: true };
  const on = {};
  const rowOf = () => ({ classList: { add() {}, remove() {} }, setPointerCapture() {}, releasePointerCapture() {}, getBoundingClientRect: () => ({ left: 0, width: 100 }) });
  const rows = [rowOf(), rowOf(), rowOf()];
  rows.forEach((r) => { r.closest = () => r; });
  list.querySelectorAll = () => rows;
  list.contains = (r) => rows.includes(r);
  const chainSel = ["a", "b", "c"];
  const sb = run(plain(read("chain.js"), "export function startChainStepDrag("), {
    chainSel, DRAG_THRESHOLD: 5, refreshChainUi() {}, pushChainClipboard() {},
    window: { addEventListener: (type, fn) => { on[type] = fn; }, removeEventListener() {} },
    document: { elementFromPoint: () => rows[0] },
  });
  const at = (x) => ({ pointerId: 1, clientX: x, clientY: 0, stopPropagation() {} });
  sb.startChainStepDrag(at(200), rows[2], list);
  on.pointermove(at(10));
  chainSel.splice(0, 1);
  list.isConnected = false;
  on.pointerup(at(10));
  check(chainSel.join() === "b,c", `a drag over a redrawn strip must change nothing: ${chainSel}`);
  list.isConnected = true;
  chainSel.unshift("a");
  sb.startChainStepDrag(at(200), rows[2], list);
  on.pointermove(at(10));
  on.pointerup(at(10));
  check(chainSel.join() === "c,a,b", `a normal drag still moves the step: ${chainSel}`);
}

// A save that finished while the unsaved-work question was open moved the file.
for (const [what, change, opens] of [
  ["nothing happened", () => {}, true],
  ["the take was saved", (sb) => { sb.recSavedOrAttached = true; }, false],
  ["a save is running", (sb) => { sb.recSaveBusy = true; }, false],
]) {
  const src = read("capture.js");
  const opened = [];
  let press = null;
  let go = null;
  const sb = run(extractBlock(src, "function recActionBusy() {") + extractBlock(src, '$("rec-modal-yes").addEventListener("click", () => {') + ");", {
    $: () => ({ addEventListener: (type, fn) => { press = fn; } }), confirmDiscardOrProceed: (fn) => { go = fn; },
    pendingRecPath: "old.mp4", recTakeKey: "1", recSavedOrAttached: false, recSaveBusy: false, recSaveAsBusy: false, recCopyBusy: false, recEditBusy: false,
    invoke: async () => {}, keepRecParts() {}, closeRecModal() {}, openFileCreate: (p) => opened.push(p),
  });
  press();
  change(sb);
  go();
  check(opened.join() === (opens ? "old.mp4" : ""), `"use as new button", ${what}: opened ${opened}`);
}

Promise.all(pending).then(() => {
  finished();
  if (problems.length) { console.error(problems.join("\n")); process.exit(1); }
  console.log("ok: late answers do not undo what came after them");
});
