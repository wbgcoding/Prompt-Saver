// Screenshot editor undo floor and keyboard routing (ui/snipEditor.js): replacing or
// discarding a crop/spotlight only shifts the undo floor for an entry that sat BELOW
// it, a nudge on top of an undone branch ends the redo branch, and typing in a field
// inside the editor never triggers a tool shortcut.
// Runs the real extracted source in a node vm. Run:  node tests/snip_edit_ops_check.js
const vm = require("vm");
const CTX_SHIM = require("./snip_ctx_shim.js");
const src = require("./ui_sources.js").mainWindowSource().replace(/\r\n/g, "\n");

function extractBlock(marker) {
  const start = src.indexOf(marker);
  if (start === -1) throw new Error(`could not find ${marker} (source text changed?)`);
  // A marker that ends in the opening brace of the body may hold braces of its own (a destructured parameter).
  const braceStart = marker.endsWith("{") ? start + marker.length - 1 : src.indexOf("{", start);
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

// The editor modules reach each other through one shared object: a function called there that no
// module publishes fails only once the editor opens.
function unpublishedCalls() {
  const { readdirSync, readFileSync } = require("fs");
  const dir = require("path").join(__dirname, "..", "ui");
  const code = readdirSync(dir).filter((f) => /^snipEditor\w*\.js$/.test(f))
    .map((f) => readFileSync(`${dir}/${f}`, "utf8")).join("\n");
  const published = new Set([...code.matchAll(/Object\.assign\(ctx, \{([\s\S]*?)\}\);/g)].flatMap((m) => m[1].match(/\w+/g)));
  for (const m of code.matchAll(/\bctx\.(\w+) = /g)) published.add(m[1]);
  const called = new Set([...code.matchAll(/\bctx\.(\w+)\(/g)].map((m) => m[1]));
  return [...called].filter((name) => !published.has(name));
}
check("every shared editor function is published", unpublishedCalls(), []);

function sandbox() {
  const sb = {
    SE: { ops: [], redo: [], floor: 0, tool: "rect", cropRect: null, drag: null },
    tools: [],
    snipEditPushOp(op) { sb.SE.ops.push(op); },
    snipEditDeselectShape() {},
    snipEditUpdateUndoRedoButtons() {}, snipEditClearLive() {}, snipEditRedrawBase() {},
    measureHidden: 0, snipEditHideMeasure() { sb.measureHidden++; },
    snipEditFit() {}, snipEditDrawCropOverlayLive() {}, snipEditFullCropRect: () => ({ x: 0, y: 0, w: 10, h: 10 }),
    snipEditSetTool(id) { sb.tools.push(id); },
    snipEditToolList: () => [{ id: "rect", key: "r" }],
    snipEditCropIsFull: (r) => r.w === 10 && r.h === 10,
    cropCommits: 0, snipEditCropCommit() { sb.cropCommits++; },
    snipColorPop: { name: "color" }, snipScalePop: { name: "scale" },
    trapTabWithin(container) { sb.trapped = container.name || "editor"; },
    snipEdit: { name: "editor", classList: { contains: () => false } },
    snipCtxPop: { classList: { contains: () => true } },
    snipSavePop: { classList: { contains: () => true } }, closeSnipSavePop() {},
    snipEditTextInput: {}, document: { activeElement: null, body: { classList: { contains: () => false } } },
    $: () => ({ classList: { contains: () => true } }),
    snipEditContextIsOpen: () => false, snipColorPopIsOpen: () => false,
    snipEditDrawShapeSelectionLive() {}, snipEditUpdateNudgeHint() {}, snipEditNoteChange() {},
    scalePopOpen: false, snipScalePopIsOpen() { return sb.scalePopOpen; }, closeSnipScalePop() { sb.scalePopOpen = false; sb.scaleClosed = true; },
    numPopEsc: false, numPopClosedByEscape: () => sb.numPopEsc,
    colorPop: { classList: { contains: () => true } }, closeColorPop() {},
    SNIP_EDIT_OVER_DIALOGS: ["ocr-modal", "ocr-langs-modal", "modal", "rec-modal"],
    applied: false, snipEditRequestClose() { sb.applied = true; }, pressed: 0,
    NUM_FIELD_BIG_STEP: 10, snipOriginalToggle: { press() { sb.pressed++; } }, snipEditWrap: { style: {}, classList: { add() {} } },
  };
  vm.createContext(sb);
  vm.runInContext(CTX_SHIM, sb);
  vm.runInContext(extractBlock("function snipEditPushUniqueOp(tool, op) {"), sb);
  vm.runInContext(extractBlock("function snipEditCropDiscard() {"), sb);
  vm.runInContext(extractBlock("function snipEditRemoveOp(op) {"), sb);
  vm.runInContext(extractBlock("function snipEditFieldOwnsKeys(tgt) {"), sb);
  vm.runInContext(extractBlock("function snipEditKeydown(e) {"), sb);
  vm.runInContext(extractBlock("function snipEditNudge(op, key, amount, resize) {"), sb);
  vm.runInContext(extractBlock("function snipEditGeom(op) {"), sb);
  vm.runInContext(extractBlock("function snipEditExportCanvas(commitCrop) {"), sb);
  vm.runInContext(extractBlock("function snipEditExportBlob(commitCrop = true) {"), sb);
  return sb;
}

// A crop above the floor leaving must not raise the floor over an undoable op.
{
  const sb = sandbox();
  sb.SE.ops = [{ tool: "rect" }, { tool: "rect" }, { tool: "crop", rect: {} }];
  sb.SE.floor = 1;
  sb.snipEditPushUniqueOp("crop", { tool: "crop", rect: {} });
  check("replace crop above the floor: floor kept", sb.SE.floor, 1);
}
// A crop below the floor leaving shifts it down by one.
{
  const sb = sandbox();
  sb.SE.ops = [{ tool: "crop", rect: {} }, { tool: "rect" }, { tool: "rect" }];
  sb.SE.floor = 2;
  sb.snipEditPushUniqueOp("crop", { tool: "crop", rect: {} });
  check("replace crop below the floor: floor shifts", sb.SE.floor, 1);
}
{
  const sb = sandbox();
  sb.SE.ops = [{ tool: "rect" }, { tool: "rect" }, { tool: "crop", rect: {} }];
  sb.SE.floor = 2;
  sb.snipEditCropDiscard();
  check("discard crop above the floor: floor kept", sb.SE.floor, 2);
  check("discard crop above the floor: crop gone", sb.SE.ops.filter((o) => o.tool === "crop").length, 0);
  check("discard crop is undoable", sb.SE.ops.some((o) => o.tool === "edit" && o.kind === "remove" && o.op.tool === "crop"), true);
}
{
  const sb = sandbox();
  sb.SE.ops = [{ tool: "crop", rect: {} }, { tool: "rect" }];
  sb.SE.floor = 1;
  sb.snipEditCropDiscard();
  check("discard crop below the floor: floor shifts", sb.SE.floor, 0);
}
// Discarding the crop detaches its op: the arrow keys must not nudge it back to life.
{
  const sb = sandbox();
  const crop = { tool: "crop", rect: { x: 1, y: 1, w: 5, h: 5 } };
  sb.SE.ops = [crop];
  sb.SE.lastNudged = crop;
  sb.snipEditCropDiscard();
  check("discard crop: nudge target cleared", sb.SE.lastNudged, null);
  const shape = { tool: "rect", rect: {} };
  sb.SE.ops = [shape, { tool: "crop", rect: {} }];
  sb.SE.lastNudged = shape;
  sb.snipEditCropDiscard();
  check("discard crop: a shape's nudge target stays", sb.SE.lastNudged === shape, true);
}
// Escape closes the resize popover first, and leaves the editor open.
{
  const sb = sandbox();
  sb.scalePopOpen = true;
  sb.snipEditKeydown({ key: "Escape", target: { tagName: "BODY" }, preventDefault() {}, ctrlKey: false, metaKey: false, repeat: false });
  check("Escape closes the resize popover", sb.scaleClosed, true);
}
// Escape on the canvas is Close (asks to save when edits are not in a file); while a text recognition or other dialog
// sits over the editor, the editor ignores the key so the dialog gets it.
{
  const sb = sandbox();
  const esc = { key: "Escape", target: { tagName: "BODY" }, preventDefault() {}, ctrlKey: false, metaKey: false, repeat: false };
  sb.$ = (id) => ({ classList: { contains: () => id !== "ocr-modal" } });
  sb.snipEditKeydown(esc);
  check("Escape with a dialog over the editor: the editor does nothing", sb.applied, false);
  sb.$ = () => ({ classList: { contains: () => true } });
  sb.snipEditKeydown(esc);
  check("Escape on the canvas asks to close the editor", sb.applied, true);
}
// Escape during a drag gives up only that drag, never the editor.
{
  const sb = sandbox();
  let cancels = 0;
  sb.snipEditOnPointerCancel = () => { cancels++; sb.SE.drag = null; };
  sb.SE.drag = { kind: "rect" };
  sb.SE.lastNudged = null;
  sb.snipEditKeydown({ key: "Escape", target: { tagName: "BODY" }, preventDefault() {}, ctrlKey: false, metaKey: false, repeat: false });
  check("Escape during a drag: drag dropped, editor not asked to close", [cancels, sb.applied], [1, false]);
}
// Keys typed in a field never switch tools; the same key on the canvas does.
{
  const sb = sandbox();
  sb.snipCtxPop.classList.contains = () => true;
  const ev = (target) => ({ key: "r", target, preventDefault() {}, ctrlKey: false, metaKey: false, repeat: false });
  sb.snipEditKeydown(ev({ tagName: "INPUT" }));
  sb.snipEditKeydown(ev({ tagName: "SELECT" }));
  sb.snipEditKeydown(ev({ tagName: "DIV", isContentEditable: true }));
  check("typing in a field: no tool switch", sb.tools, []);
  sb.snipEditKeydown(ev({ tagName: "BODY" }));
  check("canvas key: tool switches", sb.tools, ["rect"]);
}

// The editor's own toggles and sliders keep the focus after a click: undo and the
// tool letters still work there, while a text field keeps them.
{
  const sb = sandbox();
  const ev = (target, key = "r", ctrlKey = false) => ({ key, target, preventDefault() {}, ctrlKey, metaKey: false, repeat: false });
  sb.snipEditKeydown(ev({ tagName: "INPUT", type: "range" }));
  sb.snipEditKeydown(ev({ tagName: "INPUT", type: "checkbox" }));
  check("focused slider or toggle: tool switches", sb.tools, ["rect", "rect"]);
  sb.snipEditKeydown(ev({ tagName: "INPUT", type: "text" }));
  sb.snipEditKeydown(ev({ tagName: "INPUT", type: "number" }));
  sb.snipEditKeydown(ev({ tagName: "TEXTAREA" }));
  check("text entry keeps its keys", sb.tools, ["rect", "rect"]);
}
// An Escape that only closed a preset list does nothing else; Enter on a button reached
// by keyboard presses that button instead of applying; Ctrl+V is no original toggle.
{
  const sb = sandbox();
  sb.scalePopOpen = true;
  sb.numPopEsc = true;
  sb.snipEditKeydown({ key: "Escape", target: { tagName: "BODY" }, preventDefault() {}, ctrlKey: false, metaKey: false, repeat: false });
  check("Escape spent on a preset list: popover stays", sb.scaleClosed, undefined);
  const ev = (target, key, extra = {}) => ({ key, target, preventDefault() {}, ctrlKey: false, metaKey: false, altKey: false, repeat: false, ...extra });
  sb.snipEditKeydown(ev({ tagName: "BUTTON", matches: () => true }, "Enter"));
  check("Enter on a keyboard-focused button: no apply", sb.applied, false);
  sb.snipEditKeydown(ev({ tagName: "BUTTON", matches: () => false }, "Enter"));
  check("Enter after a mouse click on a button: still no close", sb.applied, false);
  sb.snipEditKeydown(ev({ tagName: "BODY" }, "v", { ctrlKey: true }));
  check("Ctrl+V: no original toggle", sb.pressed, 0);
  sb.snipEditKeydown(ev({ tagName: "BODY" }, "v"));
  check("plain V: original toggle", sb.pressed, 1);
}
// Enter with the crop tool never closes the editor; a box that differs from the crop op (or has
// none yet) is committed.
{
  const sb = sandbox();
  const ev = (key, extra = {}) => ({ key, target: { tagName: "BODY" }, preventDefault() {}, ctrlKey: false, metaKey: false, altKey: false, repeat: false, ...extra });
  sb.SE.tool = "crop";
  sb.SE.cropRect = { x: 1, y: 1, w: 5, h: 5 };
  sb.SE.ops = [{ tool: "crop", rect: { x: 1, y: 1, w: 5, h: 5 } }];
  sb.snipEditKeydown(ev("Enter"));
  check("Enter with a committed crop: no close, no commit", [sb.applied, sb.cropCommits], [false, 0]);
  sb.applied = false;
  sb.SE.cropRect = { x: 2, y: 1, w: 5, h: 5 };
  sb.snipEditKeydown(ev("Enter"));
  check("Enter with a changed crop box: commits, no apply", [sb.applied, sb.cropCommits], [false, 1]);
  sb.SE.ops = [];
  sb.snipEditKeydown(ev("Enter"));
  check("Enter with an uncommitted crop box: commits, no apply", [sb.applied, sb.cropCommits], [false, 2]);
}
// Tab stays inside the open size or colour popover, which live on the body outside the editor.
{
  const sb = sandbox();
  const tab = { key: "Tab", target: { tagName: "BODY" }, preventDefault() {}, shiftKey: false };
  sb.snipEditKeydown(tab);
  check("Tab with no popover: trapped in the editor", sb.trapped, "editor");
  sb.scalePopOpen = true;
  sb.snipEditKeydown(tab);
  check("Tab with the size popover open: trapped in it", sb.trapped, "scale");
  sb.snipColorPopIsOpen = () => true;
  sb.snipEditKeydown(tab);
  check("Tab with the colour popover open: trapped in it", sb.trapped, "color");
}
// A nudge folded into the entry below the top is a new edit: it ends the redo branch.
{
  const sb = sandbox();
  const op = { tool: "rect", rect: { x: 1, y: 1, w: 10, h: 10 } };
  sb.SE.ops = [op, { tool: "edit", kind: "geom", op, before: {}, after: {}, nudgeOf: op, nudgeTool: "rect" }];
  sb.SE.tool = "rect";
  sb.SE.lastNudged = op;
  sb.SE.redo = [{ tool: "rect" }];
  sb.snipEditNudge(op, "ArrowRight", 1, false);
  check("merged nudge: rect moved", op.rect.x, 2);
  check("merged nudge: redo branch ended", sb.SE.redo.length, 0);
  check("merged nudge: still one undo entry", sb.SE.ops.length, 2);
}
// Ctrl+Arrow on a line or arrow moves its end point only (the hint promises it); on a pen
// stroke it does nothing, and the hint offers no Ctrl there.
{
  const sb = sandbox();
  const line = { tool: "arrow", points: [{ x: 10, y: 10 }, { x: 50, y: 10 }] };
  sb.SE.ops = []; sb.SE.tool = "arrow"; sb.SE.redo = [];
  sb.snipEditNudge(line, "ArrowDown", 10, true);
  check("ctrl nudge line: start point stays", line.points[0], { x: 10, y: 10 });
  check("ctrl nudge line: end point moved", line.points[1], { x: 50, y: 20 });
  const pen = { tool: "pen", points: [{ x: 1, y: 1 }, { x: 5, y: 5 }] };
  sb.snipEditNudge(pen, "ArrowRight", 1, true);
  check("ctrl nudge pen: unchanged", pen.points, [{ x: 1, y: 1 }, { x: 5, y: 5 }]);
}
{
  const hintSb = { SE: {}, t: (k) => k, snipEditNudgeHintEl: { firstElementChild: { dataset: {}, textContent: "", classList: { toggle() {} } } } };
  vm.createContext(hintSb);
  vm.runInContext(CTX_SHIM, hintSb);
  vm.runInContext(extractBlock("function snipEditUpdateNudgeHint() {"), hintSb);
  const hintFor = (op) => { hintSb.SE.lastNudged = op; hintSb.snipEditUpdateNudgeHint(); return hintSb.snipEditNudgeHintEl.firstElementChild.dataset.i18n; };
  check("hint: line", hintFor({ tool: "line", points: [] }), "snipEditNudgeHintLine");
  check("hint: arrow", hintFor({ tool: "arrow", points: [] }), "snipEditNudgeHintLine");
  check("hint: rect", hintFor({ tool: "rect", rect: {} }), "snipEditNudgeHint");
  check("hint: pen", hintFor({ tool: "pen", points: [] }), "snipEditNudgeHintMove");
  check("hint: step", hintFor({ tool: "step", point: {} }), "snipEditNudgeHintMove");
  check("hint: text", hintFor({ tool: "text", point: {} }), "snipEditNudgeHintText");
}
// Export draws the cropped image from the bare base, never the dimmed one.
{
  const sb = sandbox();
  const calls = [];
  sb.snipEditRedrawBase = (bare) => calls.push(bare ? "bare" : "dimmed");
  sb.SE.ops = [{ tool: "crop", rect: { x: 0, y: 0, w: 20, h: 20 } }];
  sb.SE.w = 100; sb.SE.h = 100; sb.SE.tool = "rect";
  sb.snipEditClamp = (v, lo, hi) => Math.max(lo, Math.min(hi, v));
  sb.snipOriginalToggle = { reset() {} };
  sb.snipEditBaseCv = {};
  sb.document = { activeElement: null, createElement: () => ({ getContext: () => ({ drawImage: () => calls.push("draw") }) }) };
  sb.Promise = Promise; sb.Error = Error;
  sb.canvasToPngBlob = () => { calls.push("encode"); return Promise.resolve({ size: 1 }); };
  sb.snipEditExportBlob();
  check("export crop: bare redraw before the draw, dimmed one after, then the encode", calls, ["bare", "draw", "dimmed", "encode"]);
}
// Without a crop the export is the base canvas itself (its snapshot is taken by the encoder); a
// crop gets a canvas of its own with just the cropped part.
{
  const sb = sandbox();
  const calls = [];
  sb.snipEditRedrawBase = (bare) => calls.push(bare ? "bare" : "dimmed");
  sb.SE.ops = [{ tool: "rect" }];
  sb.SE.w = 100; sb.SE.h = 60; sb.SE.tool = "rect";
  sb.snipEditClamp = (v, lo, hi) => Math.max(lo, Math.min(hi, v));
  sb.snipOriginalToggle = { reset() {} };
  sb.snipEditBaseCv = { tag: "base" };
  sb.document = { createElement: () => { calls.push("copy"); return { getContext: () => ({ drawImage() {} }) }; } };
  check("export without a crop is the base canvas", sb.snipEditExportCanvas(false).tag, "base");
  check("export without a crop makes no copy and no redraw", calls, []);
  sb.SE.ops = [{ tool: "crop", rect: { x: 10, y: 10, w: 50, h: 30 } }];
  check("export with a crop is a canvas of its own", sb.snipEditExportCanvas(false).tag, undefined);
  sb.SE.ops = [{ tool: "crop", rect: { x: 0, y: 0, w: 100, h: 60 } }];
  calls.length = 0;
  check("a crop that covers the whole image is still bare-drawn from the base", sb.snipEditExportCanvas(false).tag, undefined);
}
// A duplicate at the border moves as a whole: a line or arrow keeps its length and direction.
{
  const sb = sandbox();
  sb.SE.w = 1000; sb.SE.h = 600;
  sb.SNIP_DUP_OFFSET_PX = 16;
  sb.snipEditClamp = (v, lo, hi) => Math.max(lo, Math.min(hi, v));
  vm.runInContext(extractBlock("function snipEditShapeBounds(op) {"), sb);
  vm.runInContext(extractBlock("function snipEditDuplicateOp(op) {"), sb);
  const dup = (points) => { sb.snipEditDuplicateOp({ tool: "arrow", points }); return sb.SE.ops.pop().points; };
  check("duplicate at the right edge", dup([{ x: 900, y: 500 }, { x: 1000, y: 500 }]), [{ x: 900, y: 516 }, { x: 1000, y: 516 }]);
  check("duplicate in the bottom right corner", dup([{ x: 990, y: 590 }, { x: 1000, y: 600 }]), [{ x: 990, y: 590 }, { x: 1000, y: 600 }]);
  check("duplicate of a line drawn backwards", dup([{ x: 1000, y: 100 }, { x: 950, y: 130 }]), [{ x: 1000, y: 116 }, { x: 950, y: 146 }]);
  check("duplicate with room to spare", dup([{ x: 10, y: 20 }, { x: 40, y: 60 }]), [{ x: 26, y: 36 }, { x: 56, y: 76 }]);
}
// A snap guide belongs to a running drag only, never to the crop box at rest.
{
  const sb = sandbox();
  let guides = 0;
  sb.snipEditDrawGuides = () => { guides++; };
  sb.snipEditDrawCropDim = () => {};
  sb.snipEditLiveCtx = {};
  sb.snipEditShowHandles = () => {};
  sb.snipEditCropHandlePoints = () => [];
  vm.runInContext(extractBlock("function snipEditDrawCropOverlayLive() {"), sb);
  sb.SE.cropRect = { x: 1, y: 1, w: 5, h: 5 };
  sb.SE.drag = { kind: "crop-resize" };
  sb.snipEditDrawCropOverlayLive();
  check("guides are drawn while the crop is dragged", guides, 1);
  sb.SE.drag = null;
  sb.snipEditDrawCropOverlayLive();
  check("no guide on the crop box at rest", guides, 1);
}
// The eyedropper reads the pixel under the pointer, also in its right or lower half.
{
  const sb = sandbox();
  sb.SE.w = 2; sb.SE.h = 2;
  sb.snipEditClamp = (v, lo, hi) => Math.max(lo, Math.min(hi, v));
  sb.snipEditBaseCtx = { getImageData: (x, y) => ({ data: [x === 0 ? 255 : 0, y === 0 ? 0 : 255, x === 0 ? 0 : 255, 255] }) };
  vm.runInContext(extractBlock("function snipEditGetPixelColor(pt) {"), sb);
  check("right half of the first pixel", sb.snipEditGetPixelColor({ x: 0.7, y: 0 }), "#ff0000");
  check("lower half of the first pixel", sb.snipEditGetPixelColor({ x: 0, y: 0.7 }), "#ff0000");
  check("a point past the edge takes the last pixel", sb.snipEditGetPixelColor({ x: 2.4, y: 2.4 }), "#00ffff");
}
// Shift+wheel and a sideways swipe report only deltaX; the zoom follows that direction.
{
  const sb = sandbox();
  const zooms = [];
  sb.SE.active = true; sb.SE.zoom = 1;
  sb.snipZoomStepFactor = 2;
  sb.snipEditZoomAt = (z) => zooms.push(z);
  const marker = 'snipEditWrap.addEventListener("wheel", (e) => {';
  const block = extractBlock(marker);
  const onWheel = vm.runInContext(`(${block.slice(block.indexOf("(e) =>"))})`, sb);
  const wheel = (deltaX, deltaY) => onWheel({ deltaX, deltaY, clientX: 0, clientY: 0, preventDefault() {} });
  wheel(-100, 0);
  wheel(100, 0);
  wheel(0, -100);
  wheel(0, 0);
  check("wheel zoom follows either axis", zooms, [2, 0.5, 2]);
  const fs = require("fs"), dir = require("path").join(__dirname, "..", "ui");
  const oneAxis = fs.readdirSync(dir).filter((f) => f.endsWith(".js") && /\bdeltaY\s*[<>]\s*0\s*\?/.test(fs.readFileSync(require("path").join(dir, f), "utf8")));
  check("no wheel step decides its direction from deltaY alone", oneAxis, []);
}
// Escape or closing ends a drag, so the later release no longer hides the size readout.
{
  const sb = sandbox();
  sb.SE.tool = "crop"; sb.SE.drag = { kind: "crop-resize" }; sb.SE.cropRect = { x: 0, y: 0, w: 5, h: 5 };
  sb.snipEditCropDiscard();
  check("a discarded crop drag hides the readout", sb.measureHidden, 1);
}
{
  const sb = sandbox();
  Object.assign(sb, {
    snipEditCancelLiveCopy() {}, snipOriginalToggle: { reset() {} }, snipEditCancelTextInput() {},
    closeSnipCtxPop() {}, closeSnipEditContext() {}, closeSnipSavePop() {}, closeSnipColorPop() {},
    snipEditBaseCv: {}, snipEditLiveCv: {}, snipEditReleaseMarkerLayer() {}, snipEditSyncDirty() {},
  });
  sb.snipEdit = { classList: { add() {} } };
  sb.snipEditWrap = { style: {}, classList: { remove() {} } };
  vm.runInContext(extractBlock("function snipEditClose() {"), sb);
  sb.SE.drag = { kind: "rect" };
  sb.snipEditClose();
  check("closing the editor hides the readout", sb.measureHidden, 1);
}
// The dashed text frame is sized in screen pixels, so a zoom has to draw it again.
{
  const sb = sandbox();
  const drawn = [];
  Object.assign(sb, {
    snipZoomMax: 8, snipEditScale: () => sb.SE.zoom, snipEditClamp: (v, lo, hi) => Math.max(lo, Math.min(hi, v)),
    snipEditStage: { classList: { toggle() {} }, style: {} }, snipEditMoveTextInput() {},
    snipEditShowTextSelection() { drawn.push(sb.SE.zoom); },
  });
  sb.snipEditWrap = { clientWidth: 100, clientHeight: 100 };
  sb.$ = () => ({});
  vm.runInContext(extractBlock("function snipEditSetZoom(z) {"), sb);
  sb.SE.active = true; sb.SE.tool = "text"; sb.SE.w = 10; sb.SE.h = 10;
  sb.snipEditSetZoom(8);
  check("the text frame is drawn at the new zoom", drawn, [8]);
}
// A crop shrunk to a few pixels (nudge, resize) still exports that part, never the whole image.
{
  const size = (rect) => {
    const sb = sandbox();
    sb.SE.ops = [{ tool: "crop", rect }];
    sb.SE.w = 400; sb.SE.h = 300; sb.SE.tool = "rect";
    sb.snipEditClamp = (v, lo, hi) => Math.max(lo, Math.min(hi, v));
    sb.snipOriginalToggle = { reset() {} };
    sb.snipEditBaseCv = { width: 400, height: 300 };
    sb.document = { createElement: () => ({ getContext: () => ({ drawImage() {} }) }) };
    const out = sb.snipEditExportCanvas(false);
    return [out.width, out.height];
  };
  check("a flat crop stays flat", size({ x: 10, y: 10, w: 200, h: 6 }), [200, 6]);
  check("a narrow crop stays narrow", size({ x: 10, y: 10, w: 4, h: 100 }), [4, 100]);
  check("a crop rounded to nothing keeps one pixel", size({ x: 400, y: 300, w: 0.2, h: 0.2 }), [1, 1]);
}
// A fractional crop is cut where its edges round to, so the far edge does not move by a pixel.
{
  const sb = sandbox();
  sb.SE.ops = [{ tool: "crop", rect: { x: 10.4, y: 20.4, w: 50.4, h: 30.4 } }];
  sb.SE.w = 400; sb.SE.h = 300; sb.SE.tool = "rect";
  sb.snipEditClamp = (v, lo, hi) => Math.max(lo, Math.min(hi, v));
  sb.snipOriginalToggle = { reset() {} };
  sb.snipEditBaseCv = { width: 400, height: 300 };
  sb.document = { createElement: () => ({ getContext: () => ({ drawImage() {} }) }) };
  const out = sb.snipEditExportCanvas(false);
  check("crop export: both edges rounded", [out.width, out.height], [51, 31]);
}
// Pen and marker points stay under the pointer; shapes keep snapping.
{
  const stroke = (tool) => {
    const sb = sandbox();
    Object.assign(sb, {
      SNIP_SHAPE_TOOLS: [], snipEditToImage: (e) => e.pt, snipEditApplySnap: () => ({ x: 0, y: 0 }),
      snipEditHandKeysBack() {}, snipEditFinishTextIfOpen() {}, snipEditLiveCv: { setPointerCapture() {} },
      snipEditScheduleLivePenStroke() {}, snipEditDrawLivePixelatePreview() {},
    });
    vm.runInContext(extractBlock("function snipEditOnPointerDown(e) {"), sb);
    vm.runInContext(extractBlock("function snipEditOnPointerMove(e) {"), sb);
    sb.SE.active = true; sb.SE.tool = tool;
    const ev = (pt) => ({ button: 0, pt, preventDefault() {} });
    sb.snipEditOnPointerDown(ev({ x: 3, y: 4 }));
    sb.snipEditOnPointerMove(ev({ x: 5, y: 6 }));
    return sb.SE.drag.points || [sb.SE.drag.a, sb.SE.drag.b];
  };
  for (const tool of ["pen", "marker"]) check(`${tool}: points do not snap`, stroke(tool), [{ x: 3, y: 4 }, { x: 5, y: 6 }]);
  check("a shape still snaps", stroke("pixelate"), [{ x: 0, y: 0 }, { x: 0, y: 0 }]);
}
const asyncChecks = [];
// Close with a picture the caller just exported: it is reused while nothing changed, and a change
// since then (the editor stays open during the save) takes a fresh export.
{
  const make = (rev) => {
    const exports = [];
    const sb = sandbox();
    sb.SE.ops = [{ tool: "rect" }]; sb.SE.rev = rev; sb.SE.onClose = async (bytes) => { const blob = await bytes; exports.push(["close", blob && blob.tag]); };
    sb.snipEditFinishTextIfOpen = () => {};
    sb.snipEditClose = () => {};
    sb.errToast = () => {};
    sb.Promise = Promise;
    sb.snipEditExportBlob = () => { exports.push(["export"]); return Promise.resolve({ tag: "fresh" }); };
    vm.runInContext(extractBlock("async function snipEditApply(after, { writeFile = true, done: ready = null } = {}) {"), sb);
    return { sb, exports };
  };
  asyncChecks.push((async () => {
    const same = make(5);
    await same.sb.snipEditApply(undefined, { writeFile: false, done: { blob: { tag: "saved" }, rev: 5 } });
    check("close reuses the picture just saved", same.exports, [["close", "saved"]]);
    const changed = make(6);
    await changed.sb.snipEditApply(undefined, { writeFile: false, done: { blob: { tag: "saved" }, rev: 5 } });
    check("close encodes again after a change", changed.exports, [["export"], ["close", "fresh"]]);
    const plain = make(6);
    await plain.sb.snipEditApply();
    check("a plain close encodes", plain.exports, [["export"], ["close", "fresh"]]);
  })());
}
// A resize keeps its own snapshot of the surviving ops: later ops, a spotlight swap and
// undo/redo must never leak into it (undo x3 then redo must not bring the marker back).
{
  const sb = {
    SE: { ops: [], redo: [], floor: 0, tool: "rect", w: 100, h: 100, img: {}, rawCanvas: {}, drag: null },
    SNIP_EDIT_UNDO_MAX: 50, SNIP_SCALE_MAX_AREA: 1e9,
    toast() {}, t: (k) => k, snipOriginalToggle: { reset() {} },
    snipEditCropCommit() {}, snipEditFinishTextIfOpen() {}, snipEditRedrawBase() {},
    snipEditScaleCanvas: (c, w, h) => ({ width: w, height: h }),
    snipEditBaseCv: {}, snipEditLiveCv: {}, snipEditDeselectShape() {}, snipEditSyncCropFromOps() {},
    snipEditFit() {}, snipEditUpdateNudgeHint() {}, snipEditUpdateUndoRedoButtons() {}, snipEditNoteChange() {},
    snipEditFitToCrop() {},
  };
  vm.createContext(sb);
  vm.runInContext(CTX_SHIM, sb);
  for (const m of ["function snipEditApplyScale(targetW, targetH) {", "function snipEditRestoreScaleState(w, h, img, rawCanvas, ops) {",
    "function snipEditUndo() {", "function snipEditRedo() {", "function snipEditPushOp(op, nudge) {",
    "function snipEditPushUniqueOp(tool, op) {", "function snipEditReleaseBelowFloor() {", "function snipEditReleaseResize(op) {",
    "function snipEditTrimResizeChain(newest) {", "function snipEditReinsert(op, prev, next) {"]) {
    vm.runInContext(extractBlock(m), sb);
  }
  const SE = sb.SE;
  sb.snipEditApplyScale(50, 50);
  sb.snipEditPushOp({ tool: "step", point: { x: 1, y: 1 } });
  sb.snipEditPushUniqueOp("spotlight", { tool: "spotlight", rect: {} });
  sb.snipEditUndo(); sb.snipEditUndo(); sb.snipEditUndo();
  check("resize undo x3: nothing left", SE.ops.map((o) => o.tool), []);
  sb.snipEditRedo();
  check("redo of the resize: only the resize", SE.ops.map((o) => o.tool), ["scale"]);
  check("redo list after that: marker and spotlight", SE.redo.map((o) => o.tool), ["spotlight", "step"]);
  sb.snipEditRedo(); sb.snipEditRedo();
  check("full redo: each op once", SE.ops.map((o) => o.tool), ["scale", "step", "spotlight"]);
}

// The dashed frame goes with its text: undo and delete leave no frame behind.
{
  const sb = sandbox();
  let frame = false;
  Object.assign(sb, {
    SNIP_EDIT_UNDO_MAX: 50,
    snipEditClearLive() { frame = false; },
    snipEditScale: () => 1,
    snipEditMeasureTextWidth: () => 40,
    getComputedStyle: () => ({ getPropertyValue: () => "" }),
    snipEditLiveCtx: { save() {}, restore() {}, setLineDash() {}, strokeRect() { frame = true; } },
    snipEditFinishTextIfOpen() {}, snipEditReleaseBelowFloor() {}, snipEditSyncCropFromOps() {},
  });
  sb.document.documentElement = {};
  for (const m of ["function snipEditTextTarget() {", "function snipEditShowTextSelection() {", "function snipEditUndo() {",
    "function snipEditRedo() {", "function snipEditPushOp(op, nudge) {", "function snipEditRemoveOp(op) {"]) {
    vm.runInContext(extractBlock(m), sb);
  }
  sb.SE.tool = "text";
  const text = { tool: "text", point: { x: 1, y: 1 }, fontPx: 20 };
  sb.snipEditPushOp(text);
  sb.snipEditShowTextSelection();
  check("a placed text has its frame", frame, true);
  sb.snipEditUndo();
  check("undo takes the frame along", frame, false);
  let error = "";
  try { sb.snipEditRedo(); } catch (e) { error = e.message; }
  check("redo of the text runs", error, "");
  sb.SE.lastNudged = text;
  sb.snipEditShowTextSelection();
  sb.snipEditRemoveOp(text);
  check("delete takes the frame along", frame, false);
}

const finished = require("./finish_guard.js")();
Promise.all(asyncChecks).then(() => {
  // Resize with the aspect kept: the 20000 limit stops both sides together.
  {
    const node = () => {
      const n = { children: [], classList: { add() {}, remove() {}, contains: () => true }, on: {},
        append(...c) { n.children.push(...c); }, appendChild(c) { n.children.push(c); },
        addEventListener(ev, fn) { n.on[ev] = fn; } };
      return n;
    };
    const fields = [];
    const made = [];
    const sb = {
      SE: { w: 4000, h: 1000 }, t: (k) => k, snipWheelOn: () => false,
      snipScalePop: node(), closeSnipScalePop() {}, placePopover() {},
      document: { createElement: () => { const n = node(); made.push(n); return n; }, createTextNode: (s) => s },
      numberField: (o) => {
        const clamp = (v) => Math.min(o.max, Math.max(o.min, v));
        const f = { value: o.value, setValue(v) { f.value = clamp(v); }, type(v) { f.value = clamp(v); o.onChange(f.value); },
          querySelector: () => f };
        fields.push(f);
        return f;
      },
    };
    vm.createContext(sb);
    vm.runInContext(CTX_SHIM, sb);
    vm.runInContext(extractBlock("function openSnipScalePop(anchor) {"), sb);
    sb.openSnipScalePop({ getBoundingClientRect: () => ({}) });
    const [width, height, percent] = fields;
    const sizes = () => [width.value, height.value];
    const press = (label) => made.find((n) => n.textContent === label).on.click();
    width.type(20000);
    check("scale: a wide width within the limit", [...sizes(), percent.value], [20000, 5000, 500]);
    height.type(8000);
    check("scale: typed height stops with the width", [...sizes(), percent.value], [20000, 5000, 500]);
    percent.type(1000);
    check("scale: percent stops at the limit", [...sizes(), percent.value], [20000, 5000, 500]);
    sb.SE.w = 1000; sb.SE.h = 20000;
    fields.length = 0; made.length = 0;
    sb.openSnipScalePop({ getBoundingClientRect: () => ({}) });
    fields[0].type(5000);
    check("scale: typed width stops with the height", [fields[0].value, fields[1].value], [1000, 20000]);
    press("200%");
    check("scale: a preset stops at the limit", [fields[0].value, fields[1].value, fields[2].value], [1000, 20000, 100]);
    press("snipScalePresetFit1920");
    check("scale: Fit 1920 keeps the aspect at the limit", [fields[0].value, fields[1].value, fields[2].value], [1000, 20000, 100]);
  }

  for (const p of problems) console.log("FAIL", p);
  finished();
  console.log(problems.length ? `${problems.length} problem(s)` : "PASS");
  process.exit(problems.length ? 1 : 0);
});
