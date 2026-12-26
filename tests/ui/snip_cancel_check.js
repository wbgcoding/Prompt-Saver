// Screenshot editor (ui/snipEditor.js), real extracted source in a node vm:
//   1. The live clipboard copy encodes asynchronously (toBlob) and drops a result that went stale:
//      an edit or the close that arrives while the image is still being encoded must not let that
//      copy reach the clipboard (a live copy never lands after the copy made on close).
//   2. A pointercancel (the browser claiming a touch or pen gesture) drops the half-drawn shape and
//      leaves a shape that was being moved at its original geometry; a cancelled pan still ends.
//      Without a cancel handler the file falls back to the pointerup handler, which the old
//      wiring used, so the checks show the difference.
// Run:  node tests/ui/snip_cancel_check.js      Exit: 0 = clean, 1 = problems.
const vm = require("vm");
const CTX_SHIM = require("../snip_ctx_shim.js");
const src = require("../ui_sources.js").mainWindowSource().replace(/\r\n/g, "\n");

function extractBlock(marker) {
  const start = src.indexOf(marker);
  if (start === -1) throw new Error(`could not find ${marker} (source text changed?)`);
  const braceStart = src.indexOf("{", start);
  let depth = 0;
  for (let i = braceStart; i < src.length; i++) {
    if (src[i] === "{") depth++;
    else if (src[i] === "}" && --depth === 0) return src.slice(start, i + 1);
  }
  throw new Error(`unbalanced braces extracting ${marker}`);
}

const problems = [];
const check = (label, actual, expected) => {
  const a = JSON.stringify(actual), e = JSON.stringify(expected);
  if (a !== e) problems.push(`${label}: got ${a}, expected ${e}`);
};
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

// ---- 1. live copy -------------------------------------------------------------------------
function liveSandbox() {
  const timers = [];
  const sb = {
    SE: { active: true, drag: null, textEdit: null, showRaw: false, rev: 0, mode: "", ops: [] },
    calls: [], timers,
    setTimeout: (fn) => { timers.push(fn); return timers.length; },
    clearTimeout: (id) => { if (id) timers[id - 1] = null; },
    errToast() {},
    snipEditSyncDirty() {},
    // The raw-bytes call the editor uses: the blob is the body, the rest are header fields.
    invokeImage: (cmd, blob, fields) => { sb.calls.push({ cmd, args: { blob, ...fields } }); return Promise.resolve(); },
    // An export whose encode answers later, like a real one.
    snipEditExportCanvas: () => ({}),
    canvasToPngBlob: () => new Promise((res) => setTimeout(() => res({ size: 1 }), 20)),
    Promise, Error,
  };
  vm.createContext(sb);
  vm.runInContext(CTX_SHIM, sb);
  vm.runInContext("let snipCopyChain = Promise.resolve();" + extractBlock("function snipCopyImage(image, transient) {"), sb);
  const from = src.indexOf("  const SNIP_LIVE_COPY_MS");
  const to = src.indexOf("  function snipEditNoteChange()");
  if (from === -1 || to === -1) throw new Error("could not find the live copy state (source text changed?)");
  vm.runInContext(src.slice(from, to), sb);
  vm.runInContext(extractBlock("function snipEditNoteChange() {"), sb);
  vm.runInContext(extractBlock("async function snipEditLiveCopy() {"), sb);
  // The editor's export runs as ctx.snipEditExportBlob; the shim's ctx reads it from the sandbox.
  vm.runInContext(extractBlock("function snipEditExportBlob(commitCrop = true) {"), sb);
  return sb;
}

async function liveCopyChecks() {
  // The encode result reaches the clipboard as the png blob itself (raw bytes), transient.
  {
    const sb = liveSandbox();
    await vm.runInContext("snipEditLiveCopy()", sb);
    check("one live copy", sb.calls.length, 1);
    const a = sb.calls[0] && sb.calls[0].args;
    check("the encoded blob is copied, not a data URL", !!(a && a.blob && a.blob.size === 1) && !("dataUrl" in a), true);
    check("the live copy is transient", a && a.transient, "1");
  }
  // An edit during the encode: the stale result is dropped, the new timer makes the one copy.
  {
    const sb = liveSandbox();
    const run = vm.runInContext("snipEditLiveCopy()", sb);
    await sleep(5);
    vm.runInContext("snipEditNoteChange()", sb);
    await run;
    check("a copy encoded before a newer edit is dropped", sb.calls.length, 0);
    const pending = sb.timers.filter(Boolean);
    check("the edit armed one new live copy", pending.length, 1);
    await pending[0]();
    check("exactly one copy after the edit's own timer", sb.calls.length, 1);
  }
  // The close during the encode: nothing is copied at all.
  {
    const sb = liveSandbox();
    const run = vm.runInContext("snipEditLiveCopy()", sb);
    await sleep(5);
    sb.SE.active = false;
    vm.runInContext("snipEditCancelLiveCopy()", sb);
    await run;
    check("a close during the encode leaves the clipboard alone", sb.calls.length, 0);
  }
}

// ---- 2. pointercancel --------------------------------------------------------------------
function pointerSandbox() {
  const sb = {
    SE: { active: true, tool: "arrow", spaceDown: false, drag: null, panState: null, selOp: null, ops: [], eyedropArm: null, w: 1000, h: 1000 },
    log: [], pans: 0,
    SNIP_SHAPE_TOOLS: ["rect", "ellipse", "line", "arrow"],
    hit: null,
    snipEditLiveCv: { setPointerCapture() {} },
    snipEditWrap: { style: {}, classList: { remove() {} } },
    snipEditFinishTextIfOpen() {}, snipEditHandKeysBack() {}, snipEditUpdateNudgeHint() {},
    snipEditToImage: (e) => ({ x: e.x, y: e.y }),
    snipEditToImageRaw: (e) => ({ x: e.x, y: e.y }),
    snipEditApplySnap: (pt) => pt,
    snipEditApplyShiftConstraint: (d, pt) => pt,
    snipEditClamp: (v, lo, hi) => Math.max(lo, Math.min(hi, v)),
    snipEditHitShapeHandle: () => null,
    snipEditHitTestShape: () => sb.hit,
    snipEditSelectShape(op) { sb.SE.selOp = op; },
    snipEditDeselectShape() { sb.SE.selOp = null; },
    snipEditDrawLiveLineArrow() {}, snipEditDrawLiveRectEllipse() {}, snipEditDrawShapeDragLive() {},
    snipEditShowMeasure() {}, snipEditHideMeasure() { sb.log.push("hideMeasure"); },
    snipEditClearLive() { sb.log.push("clearLive"); },
    snipEditToolState: () => ({ color: "#f00", width: 4 }),
    snipEditDist: (a, b) => Math.hypot(b.x - a.x, b.y - a.y),
    snipEditNormRect: (d) => ({ x: Math.min(d.a.x, d.b.x), y: Math.min(d.a.y, d.b.y), w: Math.abs(d.b.x - d.a.x), h: Math.abs(d.b.y - d.a.y) }),
    snipEditPushOp(op) { sb.SE.ops.push(op); },
    snipEditGeom: (op) => JSON.stringify(op.points || op.rect),
    snipEditCommitGeomEdit() { sb.log.push("commitGeom"); },
    snipEditRedrawBase() {}, snipEditDrawShapeSelectionLive() {}, snipEditShowTextSelection() {},
    snipEditCropPointerUp() { sb.log.push("cropUp"); },
    snipEditEndPan() { sb.pans++; sb.SE.panState = null; },
    JSON, Math,
  };
  vm.createContext(sb);
  vm.runInContext(CTX_SHIM, sb);
  for (const marker of [
    "function snipEditOnPointerDown(e) {", "function snipEditOnPointerMove(e) {", "function snipEditOnPointerUp() {",
    "function snipEditOnPointerCancel() {",
  ]) {
    if (src.indexOf(marker) === -1 && marker.includes("Cancel")) { sb.noCancel = true; continue; }
    vm.runInContext(extractBlock(marker), sb);
  }
  return sb;
}
const ptr = (x, y) => ({ button: 0, x, y, pointerId: 1, altKey: false, shiftKey: false, preventDefault() {} });
const call = (sb, fn, ...a) => vm.runInContext(fn, sb)(...a);

function pointerChecks() {
  // A new arrow: down + two moves, then the cancel leaves no op; a pointerup would have added one.
  {
    const sb = pointerSandbox();
    call(sb, "snipEditOnPointerDown", ptr(10, 10));
    call(sb, "snipEditOnPointerMove", ptr(60, 60));
    call(sb, "snipEditOnPointerMove", ptr(100, 80));
    check("the arrow is being drawn", sb.SE.drag && sb.SE.drag.kind, "arrow");
    if (sb.noCancel) call(sb, "snipEditOnPointerUp"); else call(sb, "snipEditOnPointerCancel");
    check("a cancelled arrow adds no op", sb.SE.ops.length, 0);
    check("the drag state is cleared", sb.SE.drag, null);
    check("the live layer is cleared", sb.log.includes("clearLive"), true);
    const ctl = pointerSandbox();
    call(ctl, "snipEditOnPointerDown", ptr(10, 10));
    call(ctl, "snipEditOnPointerMove", ptr(100, 80));
    call(ctl, "snipEditOnPointerUp");
    check("control: pointerup commits the same arrow", ctl.SE.ops.length, 1);
  }
  // A move of an existing shape: the cancel keeps its original geometry and records no edit.
  {
    const sb = pointerSandbox();
    const op = { tool: "arrow", points: [{ x: 10, y: 10 }, { x: 50, y: 50 }], color: "#f00", width: 4 };
    sb.SE.ops.push(op);
    sb.hit = op;
    const orig = JSON.stringify(op.points);
    call(sb, "snipEditOnPointerDown", ptr(30, 30));
    call(sb, "snipEditOnPointerMove", ptr(80, 90));
    call(sb, "snipEditOnPointerMove", ptr(120, 130));
    check("the shape is being moved", sb.SE.drag && sb.SE.drag.kind, "shape-move");
    if (sb.noCancel) call(sb, "snipEditOnPointerUp"); else call(sb, "snipEditOnPointerCancel");
    check("a cancelled move restores the original geometry", JSON.stringify(op.points), orig);
    check("a cancelled move records no geometry edit", sb.log.includes("commitGeom"), false);
    check("the op list is unchanged", sb.SE.ops.length, 1);
    const ctl = pointerSandbox();
    const op2 = { tool: "arrow", points: [{ x: 10, y: 10 }, { x: 50, y: 50 }], color: "#f00", width: 4 };
    ctl.SE.ops.push(op2);
    ctl.hit = op2;
    call(ctl, "snipEditOnPointerDown", ptr(30, 30));
    call(ctl, "snipEditOnPointerMove", ptr(80, 90));
    call(ctl, "snipEditOnPointerUp");
    check("control: pointerup moves the shape", JSON.stringify(op2.points) !== orig, true);
  }
  // A cancelled pan still ends; a cancel with nothing going on does nothing.
  {
    const sb = pointerSandbox();
    sb.SE.panState = { x: 0, y: 0, sl: 0, st: 0 };
    if (!sb.noCancel) {
      call(sb, "snipEditOnPointerCancel");
      check("a cancelled pan ends", sb.pans, 1);
      call(sb, "snipEditOnPointerCancel");
      check("a cancel with no drag does nothing", sb.log.length, 0);
    }
  }
}

const finished = require("../finish_guard.js")();
(async () => {
  try {
    pointerChecks();
    await liveCopyChecks();
  } catch (e) {
    problems.push(String((e && e.stack) || e));
  }
  finished();
  if (problems.length) {
    console.error(problems.join("\n"));
    process.exit(1);
  }
  console.log("snip_cancel_check: ok");
})();
