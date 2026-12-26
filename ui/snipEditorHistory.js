// Screenshot editor: coordinates, snapping, redraw, live clipboard copy, the operation list with
// undo and redo, scaling and nudging.
import { snapMove } from "./snap.js";
import { $, COLORS, errToast, invoke, t, toast, txt } from "./core.js";
import { invokeImage } from "./snipImageIpc.js";

export function initSnipHistory(ctx) {
  const { SE, SNIP_DEFAULT_SIZES, SNIP_EDIT_SNAP, SNIP_EDIT_SNAP_TOL, SNIP_EDIT_UNDO_MAX, SNIP_SCALE_MAX_AREA, SNIP_SIZE_LIMITS, SNIP_TEXT_BACK, SNIP_WIDTH_PRESETS_OF, snipEditBaseCtx, snipEditBaseCv, snipEditDrawCropDim, snipEditDrawOp, snipEditLiveCtx, snipEditLiveCv, snipEditNudgeHintEl, snipOriginalToggle } = ctx;
  function snipEditClamp(v, lo, hi) { return Math.min(hi, Math.max(lo, v)); }
  // One zoom step (20 %) for wheel, buttons and keys, and the 8x ceiling; same as the video
  // editor.
  const snipZoomStepFactor = 1.2;
  const snipZoomMax = 8;
  // Zoom is image pixels per device pixel (100 % = one image pixel on one screen pixel), so a
  // CSS length is zoom / devicePixelRatio per image pixel. Every conversion between client
  // (CSS) coordinates and image coordinates goes through this factor.
  function snipEditScale() { return SE.zoom / (window.devicePixelRatio || 1); }
  function snipEditDist(a, b) { return Math.hypot(b.x - a.x, b.y - a.y); }
  // The one place image-pixel coordinates are computed. Canvas backing stores are the image's
  // native size; the CSS display size is SE.w * snipEditScale().
  function snipEditToImageRaw(ev) {
    const r = snipEditBaseCv.getBoundingClientRect();
    const k = snipEditScale();
    return { x: (ev.clientX - r.left) / k, y: (ev.clientY - r.top) / k };
  }
  function snipEditToImage(ev) {
    const p = snipEditToImageRaw(ev);
    return { x: snipEditClamp(p.x, 0, SE.w), y: snipEditClamp(p.y, 0, SE.h) };
  }
  // Bounding rect of an op for snapping: a rect-shaped op has one, a two-point op (line, arrow,
  // pen, marker) gets the box around its points.
  function snipEditOpBoundingRect(op) {
    if (op.rect) return op.rect;
    if (op.points && op.points.length >= 2) {
      const xs = op.points.map((p) => p.x), ys = op.points.map((p) => p.y);
      return { x: Math.min(...xs), y: Math.min(...ys), w: Math.max(...xs) - Math.min(...xs), h: Math.max(...ys) - Math.min(...ys) };
    }
    return null;
  }
  // The canvas itself (four edges plus both centres) is one target; every placed shape adds
  // its own edges and centres.
  function snipEditSnapTargets() {
    const targets = [{ x: 0, y: 0, w: SE.w, h: SE.h }];
    for (const op of SE.ops) {
      const r = snipEditOpBoundingRect(op);
      if (r) targets.push(r);
    }
    return targets;
  }
  // Set by snipEditSnapPoint while a drag is snapped and read by the live-preview draw
  // functions for a thin guide line; cleared once nothing is snapped.
  let snipEditGuide = null;
  function snipEditSnapPoint(pt) {
    if (!SNIP_EDIT_SNAP()) { snipEditGuide = null; return pt; }
    const tol = SNIP_EDIT_SNAP_TOL / snipEditScale();
    const r = snapMove({ x: pt.x, y: pt.y, w: 0, h: 0 }, snipEditSnapTargets(), tol);
    snipEditGuide = (r.guideX != null || r.guideY != null) ? { x: r.guideX, y: r.guideY } : null;
    return { x: r.x, y: r.y };
  }
  // Alt disables snapping for the duration of the drag.
  function snipEditApplySnap(pt0, altKey) {
    if (altKey) { snipEditGuide = null; return pt0; }
    return snipEditSnapPoint(pt0);
  }
  function snipEditDrawGuides() {
    if (!snipEditGuide) return;
    const c2d = snipEditLiveCtx;
    const accent = getComputedStyle(document.documentElement).getPropertyValue("--accent").trim() || "#2563eb";
    c2d.save();
    c2d.strokeStyle = accent;
    c2d.lineWidth = 1 / snipEditScale();
    c2d.setLineDash([4 / snipEditScale(), 3 / snipEditScale()]);
    if (snipEditGuide.x != null) { c2d.beginPath(); c2d.moveTo(snipEditGuide.x, 0); c2d.lineTo(snipEditGuide.x, SE.h); c2d.stroke(); }
    if (snipEditGuide.y != null) { c2d.beginPath(); c2d.moveTo(0, snipEditGuide.y); c2d.lineTo(SE.w, snipEditGuide.y); c2d.stroke(); }
    c2d.restore();
  }

  function snipEditToolState(tool) {
    if (!SE.perTool[tool]) {
      const widths = SNIP_WIDTH_PRESETS_OF(tool);
      const saved = ctx.snipSizesRead()[tool];
      // A remembered size counts only when it is a number inside the field's range; anything else
      // falls back to the start size.
      const pick = (field, def) => {
        const lim = SNIP_SIZE_LIMITS[field];
        const v = saved && typeof saved === "object" ? Number(saved[field]) : NaN;
        return Number.isFinite(v) && v >= lim[0] && v <= lim[1] ? v : def;
      };
      SE.perTool[tool] = {
        // Text starts black (on the white box); the other tools share the default colour. Every
        // tool keeps its own colour for the rest of the session.
        color: tool === "text" ? "#000000" : (txt("snipDefaultColor") || COLORS[1] || "#ef4444"),
        width: pick("width", widths[1]),
        filled: false,
        fontPx: pick("fontPx", SNIP_DEFAULT_SIZES.textPx),
        back: SNIP_TEXT_BACK(),
        outlinePx: pick("outlinePx", SNIP_DEFAULT_SIZES.outlinePx),
        blockPx: pick("blockPx", SNIP_DEFAULT_SIZES.blockPx),
        dim: pick("dim", SNIP_DEFAULT_SIZES.dim),
      };
    }
    return SE.perTool[tool];
  }
  function snipEditGetPixelColor(pt) {
    const x = snipEditClamp(Math.floor(pt.x), 0, SE.w - 1);
    const y = snipEditClamp(Math.floor(pt.y), 0, SE.h - 1);
    // The crop dim sits on this canvas; the picked colour is the pixel's, not the dimmed one.
    snipEditRedrawBase(true);
    const d = snipEditBaseCtx.getImageData(x, y, 1, 1).data;
    snipEditRedrawBase();
    return "#" + [d[0], d[1], d[2]].map((v) => v.toString(16).padStart(2, "0")).join("");
  }

  // Full recomposite: base image, then every finished operation in sequence. Only called on
  // discrete events (undo/redo, crop or zoom change, finalize), never per mousemove, so a 4K
  // capture does not redraw its whole bitmap on a drag. `bare` leaves the crop dimming out for
  // the one caller that bakes this canvas into the image (a resize).
  function snipEditRedrawBase(bare) {
    if (!SE.img) return; // no session (the editor was closed)
    const c2d = snipEditBaseCtx;
    c2d.clearRect(0, 0, SE.w, SE.h);
    // "Original" means the untouched capture: SE.img is the last baked composite (a scale op
    // bakes every earlier annotation), so only SE.rawCanvas still holds the capture's pixels.
    if (SE.showRaw) { c2d.drawImage(SE.rawCanvas, 0, 0, SE.w, SE.h); return; }
    c2d.drawImage(SE.img, 0, 0, SE.w, SE.h);
    // A resize bakes the markers placed so far into SE.img; the scale op remembers how many, so
    // the next marker carries on from there.
    const baked = SE.ops.find((o) => o.tool === "scale");
    let stepN = baked ? baked.stepBase : 0;
    for (const op of SE.ops) {
      if (op.tool === "crop") continue; // drawn as an overlay pass below
      if (op.tool === "scale") continue; // already baked into SE.img, see snipEditApplyScale
      if (op.tool === "edit") continue; // an undo record for a moved/deleted shape, nothing to draw
      if (op.tool === "step") stepN++;
      snipEditDrawOp(c2d, op, stepN);
    }
    const crop = SE.ops.find((o) => o.tool === "crop");
    if (crop && SE.tool !== "crop" && !bare) snipEditDrawCropDim(c2d, crop.rect); // crop tool shows its own live overlay instead
  }
  function snipEditClearLive() {
    snipEditLiveCtx.clearRect(0, 0, SE.w, SE.h);
    ctx.snipEditHideHandles();
  }

  function snipEditUpdateUndoRedoButtons() {
    $("snip-edit-undo").disabled = SE.ops.length <= SE.floor;
    $("snip-edit-redo").disabled = !SE.redo.length;
  }
  // Live clipboard copy: every change of the image (an op added, edited, removed, undone, redone,
  // a crop or a resize) puts the edited result on the clipboard once editing has been quiet for a
  // moment, so a paste elsewhere always matches what the editor shows. Closing makes the final
  // copy itself (see the onClose of the caller), so this only cancels on close.
  const SNIP_LIVE_COPY_MS = 500;
  // Bumped by every cancel (a new edit, the close): a copy whose encode was already running
  // checks it afterwards and drops its result.
  let snipLiveCopyGen = 0;
  function snipEditCancelLiveCopy() {
    clearTimeout(ctx.snipLiveCopyTimer);
    ctx.snipLiveCopyTimer = 0;
    snipLiveCopyGen++;
  }
  function snipEditNoteChange() {
    SE.rev++;
    snipEditCancelLiveCopy();
    if (!SE.active || SE.mode === "ocr") return; // the crop view never touches the clipboard
    ctx.snipLiveCopyTimer = setTimeout(snipEditLiveCopy, SNIP_LIVE_COPY_MS);
    snipEditSyncDirty();
  }
  // Edits that are not in a file yet: some operation exists and changed since the last file save.
  // The crop view for text recognition has nothing to lose, so it is never dirty.
  function snipEditDirty() { return SE.active && SE.mode !== "ocr" && SE.ops.length > 0 && SE.rev !== SE.savedRev; }
  // The backend learns when unsaved edits exist, so a quit (tray, Alt+F4) can ask first.
  let snipSentDirty = false;
  function snipEditSyncDirty() {
    const d = snipEditDirty();
    if (d === snipSentDirty) return;
    snipSentDirty = d;
    invoke("snip_edit_close_ack", { state: d ? "dirty" : "clean" }).catch(() => {});
  }
  // Every editor copy waits for the one before it, so a live copy still running can never land
  // on the clipboard after the copy made on close.
  let snipCopyChain = Promise.resolve();
  // `image` is a PNG Blob; it goes to the backend as raw bytes.
  function snipCopyImage(image, transient) {
    const run = snipCopyChain.then(() => invokeImage("copy_image_data", image, { transient: transient ? "1" : "" }));
    snipCopyChain = run.catch(() => {});
    return run;
  }
  async function snipEditLiveCopy() {
    ctx.snipLiveCopyTimer = 0;
    if (!SE.active) return;
    // A drag, an open text box or the held "show original" means the image is mid-change: look
    // again after another quiet period instead of copying a half state.
    if (SE.drag || SE.textEdit || SE.showRaw) { ctx.snipLiveCopyTimer = setTimeout(snipEditLiveCopy, SNIP_LIVE_COPY_MS); return; }
    const gen = snipLiveCopyGen;
    try {
      const image = await ctx.snipEditExportBlob(false);
      // An edit or the close came in while the image was encoded: that result is stale, and a
      // late one must never land after the copy made on close.
      if (gen !== snipLiveCopyGen || !SE.active) return;
      // Set before the copy: one already under way still lands.
      SE.clipEdited = SE.ops.length > 0;
      // Transient: in-between states stay out of the Windows clipboard history.
      await snipCopyImage(image, true);
      ctx.snipLiveCopyFailed = false;
    } catch (err) {
      if (!ctx.snipLiveCopyFailed) errToast(err);
      ctx.snipLiveCopyFailed = true;
    }
  }
  // A resize keeps the image, raw capture and op list from before it so Undo can swap them
  // back. Once undo cannot reach the resize any more, those are released.
  function snipEditReleaseResize(op) {
    op.prevImg = null;
    op.prevRawCanvas = null;
    op.prevOps = [];
  }
  // Resizes that sit below the undo floor can never be undone.
  function snipEditReleaseBelowFloor() {
    const n = Math.min(SE.floor, SE.ops.length);
    for (let i = 0; i < n; i++) if (SE.ops[i].tool === "scale") snipEditReleaseResize(SE.ops[i]);
  }
  // Resizes bake the history into the image, so they chain through `prevOps` instead of piling
  // up in SE.ops, and the undo limit is applied along that chain. The resize past the limit is
  // released and the next newer one remembers it as permanent (its floor).
  function snipEditTrimResizeChain(newest) {
    let depth = 1;
    let cur = newest;
    for (;;) {
      const older = cur.prevOps.find((o) => o.tool === "scale");
      if (!older) return;
      depth++;
      if (depth > SNIP_EDIT_UNDO_MAX) {
        if (!older.prevImg) return; // this one and everything behind it was released already
        cur.prevFloor = Math.max(cur.prevFloor, cur.prevOps.indexOf(older) + 1);
        snipEditReleaseResize(older);
      }
      cur = older;
    }
  }
  // `nudge` is what the arrow keys act on afterwards: the op itself by default, or whatever the
  // caller names (an undo entry is not something to nudge).
  function snipEditPushOp(op, nudge) {
    SE.ops.push(op);
    // SE.ops is the render list, so a rendered op is never dropped. Past the undo window the
    // floor advances instead: the oldest op stays drawn but undo cannot walk back past it.
    if (SE.ops.length - SE.floor > SNIP_EDIT_UNDO_MAX) SE.floor = SE.ops.length - SNIP_EDIT_UNDO_MAX;
    snipEditReleaseBelowFloor();
    SE.redo.length = 0;
    SE.lastNudged = nudge === undefined ? op : nudge;
    snipEditUpdateNudgeHint();
    snipEditRedrawBase();
    snipEditUpdateUndoRedoButtons();
    snipEditNoteChange();
    if (SE.tool === "text") ctx.snipEditShowTextSelection();
  }
  // Moving, resizing, re-pointing or deleting a finished shape or text gets an undo entry of
  // its own: a {tool: "edit"} record that is never drawn, only applied backwards by undo and
  // forwards by redo (see snipEditUndoEdit / snipEditRedoEdit).
  function snipEditGeom(op) {
    const g = {};
    if (op.points) g.points = op.points.map((p) => ({ ...p }));
    if (op.rect) g.rect = { ...op.rect };
    if (op.point) g.point = { ...op.point };
    return g;
  }
  function snipEditApplyGeom(op, g) {
    if (g.points) op.points = g.points.map((p) => ({ ...p }));
    if (g.rect) op.rect = { ...g.rect };
    if (g.point) op.point = { ...g.point };
  }
  function snipEditCommitGeomEdit(op, before) {
    const after = snipEditGeom(op);
    if (JSON.stringify(before) === JSON.stringify(after)) return;
    snipEditPushOp({ tool: "edit", kind: "geom", op, before, after }, SE.lastNudged);
  }
  // Puts an op back next to the neighbours it had when it left SE.ops. Positions are never raw
  // indexes: a crop commit or discard in between would shift every index behind it.
  function snipEditReinsert(op, prev, next) {
    let i = next ? SE.ops.indexOf(next) : -1;
    if (i < 0) {
      const p = prev ? SE.ops.indexOf(prev) : -1;
      i = p >= 0 ? p + 1 : (prev || next) ? SE.ops.length : 0;
    }
    SE.ops.splice(i, 0, op);
  }
  function snipEditUndoEdit(e) {
    if (e.kind === "geom") snipEditApplyGeom(e.op, e.before);
    else if (e.kind === "remove") { snipEditReinsert(e.op, e.prev, e.next); SE.floor += e.floorShift; }
    else if (e.kind === "text") Object.assign(e.op, e.before);
  }
  function snipEditRedoEdit(e) {
    if (e.kind === "geom") snipEditApplyGeom(e.op, e.after);
    else if (e.kind === "text") Object.assign(e.op, e.after);
    else if (e.kind === "remove") {
      const i = SE.ops.indexOf(e.op);
      if (i >= 0) SE.ops.splice(i, 1);
      SE.floor = Math.max(0, SE.floor - e.floorShift);
    }
  }
  // Spotlight/crop: at most one exists; a new one replaces the old rather than stacking two
  // dimming layers.
  function snipEditPushUniqueOp(tool, op) {
    const at = SE.ops.findIndex((o) => o.tool === tool);
    // A replaced spotlight or crop is the user's work, so the new op remembers it and where it
    // sat, and Ctrl+Z on the replacement brings it back.
    if ((tool === "spotlight" || tool === "crop") && at >= 0) {
      op.replaced = { op: SE.ops[at], prev: SE.ops[at - 1] || null, next: SE.ops[at + 1] || null, floorShift: at < SE.floor ? 1 : 0 };
    }
    // floor is a count-based boundary into SE.ops; only an entry that sat below it shifts it.
    SE.floor = Math.max(0, SE.floor - SE.ops.slice(0, SE.floor).filter((o) => o.tool === tool).length);
    SE.ops = SE.ops.filter((o) => o.tool !== tool);
    snipEditPushOp(op);
  }
  // Halving-step resample: one drawImage straight down to a much smaller canvas aliases badly
  // (shrunk text turns to mush), so downscaling by more than 2x halves repeatedly first and
  // does only the final step non-halved. Upscaling is one step.
  function snipEditScaleCanvas(src, targetW, targetH) {
    let cur = src, curW = src.width, curH = src.height;
    while (curW > targetW * 2 && curH > targetH * 2) {
      const nextW = Math.max(targetW, Math.round(curW / 2));
      const nextH = Math.max(targetH, Math.round(curH / 2));
      const step = document.createElement("canvas");
      step.width = nextW;
      step.height = nextH;
      const sctx = step.getContext("2d");
      sctx.imageSmoothingEnabled = true;
      sctx.imageSmoothingQuality = "high";
      sctx.drawImage(cur, 0, 0, curW, curH, 0, 0, nextW, nextH);
      cur = step;
      curW = nextW;
      curH = nextH;
    }
    const out = document.createElement("canvas");
    out.width = targetW;
    out.height = targetH;
    const octx = out.getContext("2d");
    octx.imageSmoothingEnabled = true;
    octx.imageSmoothingQuality = "high";
    octx.drawImage(cur, 0, 0, curW, curH, 0, 0, targetW, targetH);
    return out;
  }
  // Scaling is an operation like any other, so undo/redo work the normal way. Every op stores
  // its coordinates in image pixels, so instead of rescaling each one this bakes the base
  // image and every op before it into a new canvas at the new size (see the "scale" skip in
  // snipEditRedrawBase and the undo/redo handling just below).
  function snipEditApplyScale(targetW, targetH) {
    targetW = Math.max(1, Math.round(targetW));
    targetH = Math.max(1, Math.round(targetH));
    // The size it already has: baking would only take the annotations away from editing.
    if (targetW === SE.w && targetH === SE.h) return true;
    if (targetW * targetH > SNIP_SCALE_MAX_AREA) { toast(t("snipScaleTooLarge")); return false; }
    if (SE.tool === "crop") ctx.snipEditCropCommit(); // same guard snipEditExportBlob uses for a drawn-but-uncommitted crop
    ctx.snipEditFinishTextIfOpen();
    // With the original locked on, the base canvas shows only the raw capture and the bake below
    // would drop every annotation; export resets it the same way.
    snipOriginalToggle.reset();
    const prevW = SE.w, prevH = SE.h, prevImg = SE.img, prevRawCanvas = SE.rawCanvas, prevOps = SE.ops.slice();
    const sx = targetW / SE.w, sy = targetH / SE.h;
    snipEditRedrawBase(true); // make sure snipEditBaseCv reflects every op (but crop) before it gets baked in
    const baked = snipEditScaleCanvas(snipEditBaseCv, targetW, targetH);
    const rawBaked = snipEditScaleCanvas(SE.rawCanvas, targetW, targetH);
    // Crop is never rasterized (it only dims an overlay preview); its rect is the one
    // image-pixel value that survives the bake, so it is rescaled by hand.
    const keptOps = SE.ops
      .filter((o) => o.tool === "crop")
      .map((o) => ({ ...o, rect: { x: o.rect.x * sx, y: o.rect.y * sy, w: o.rect.w * sx, h: o.rect.h * sy } }));
    const prevFloor = SE.floor;
    SE.floor = Math.max(0, SE.floor - (prevOps.length - keptOps.length));
    const prevScale = prevOps.find((o) => o.tool === "scale");
    const stepBase = (prevScale ? prevScale.stepBase : 0) + prevOps.filter((o) => o.tool === "step").length;
    const op = {
      tool: "scale", w: targetW, h: targetH, img: baked, rawCanvas: rawBaked, keptOps, stepBase,
      prevW, prevH, prevImg, prevRawCanvas, prevOps, prevFloor,
    };
    SE.img = baked;
    SE.rawCanvas = rawBaked;
    SE.w = targetW;
    SE.h = targetH;
    SE.ops = keptOps.slice(); // the op keeps keptOps as its own snapshot, never the live list
    snipEditBaseCv.width = targetW;
    snipEditBaseCv.height = targetH;
    snipEditLiveCv.width = targetW;
    snipEditLiveCv.height = targetH;
    // The selected shape was baked into the image: nothing of it is left to resize or nudge.
    ctx.snipEditDeselectShape();
    snipEditPushOp(op, null);
    snipEditTrimResizeChain(op);
    ctx.snipEditSyncCropFromOps(); // the crop op was rescaled above, the editable box must follow
    ctx.snipEditFit();
    return true;
  }
  // Scale replaces SE.img/SE.rawCanvas and SE.w/SE.h instead of being replayed like other ops,
  // so the op carries the before/after canvases and sizes needed to swap them back and forth.
  function snipEditRestoreScaleState(w, h, img, rawCanvas, ops) {
    SE.w = w;
    SE.h = h;
    SE.img = img;
    SE.rawCanvas = rawCanvas;
    SE.ops = ops.slice();
    snipEditBaseCv.width = w;
    snipEditBaseCv.height = h;
    snipEditLiveCv.width = w;
    snipEditLiveCv.height = h;
    ctx.snipEditFit();
  }
  function snipEditUndo() {
    // Mid-drag the dragged shape is still in the list: popping it would let the pointer-up
    // change a shape that is no longer there and leave a dead step in the history.
    if (SE.drag) return;
    ctx.snipEditFinishTextIfOpen(); // an open text is a step of its own
    if (SE.ops.length <= SE.floor) return;
    const op = SE.ops.pop();
    SE.redo.push(op);
    if (op.tool === "scale") {
      snipEditRestoreScaleState(op.prevW, op.prevH, op.prevImg, op.prevRawCanvas, op.prevOps);
      SE.floor = op.prevFloor; // the undo limit as it was before the resize
    } else if (op.tool === "edit") {
      snipEditUndoEdit(op);
    } else if ((op.tool === "spotlight" || op.tool === "crop") && op.replaced) {
      const r = op.replaced;
      snipEditReinsert(r.op, r.prev, r.next);
      SE.floor += r.floorShift;
    }
    ctx.snipEditDeselectShape();
    SE.lastNudged = null;
    snipEditUpdateNudgeHint();
    snipEditRedrawBase();
    ctx.snipEditSyncCropFromOps();
    if (SE.tool === "crop") ctx.snipEditFitToCrop();
    snipEditUpdateUndoRedoButtons();
    snipEditNoteChange();
    if (SE.tool === "text") ctx.snipEditShowTextSelection();
  }
  function snipEditRedo() {
    if (SE.drag) return;
    ctx.snipEditFinishTextIfOpen();
    if (!SE.redo.length) return;
    const op = SE.redo.pop();
    SE.ops.push(op);
    if (op.tool === "scale") {
      snipEditRestoreScaleState(op.w, op.h, op.img, op.rawCanvas, [...op.keptOps, op]);
      // The floor the resize itself produced, worked out the same way it was then.
      SE.floor = Math.max(0, op.prevFloor - (op.prevOps.length - op.keptOps.length));
      if (SE.ops.length - SE.floor > SNIP_EDIT_UNDO_MAX) SE.floor = SE.ops.length - SNIP_EDIT_UNDO_MAX;
      snipEditReleaseBelowFloor();
    } else if (op.tool === "edit") {
      snipEditRedoEdit(op);
    } else if ((op.tool === "spotlight" || op.tool === "crop") && op.replaced) {
      const i = SE.ops.indexOf(op.replaced.op);
      if (i >= 0) SE.ops.splice(i, 1);
      SE.floor = Math.max(0, SE.floor - op.replaced.floorShift);
    }
    ctx.snipEditDeselectShape();
    SE.lastNudged = null;
    snipEditUpdateNudgeHint();
    snipEditRedrawBase();
    ctx.snipEditSyncCropFromOps();
    if (SE.tool === "crop") ctx.snipEditFitToCrop();
    snipEditUpdateUndoRedoButtons();
    snipEditNoteChange();
    if (SE.tool === "text") ctx.snipEditShowTextSelection();
  }
  // Text shown only while something is nudgeable. The arrow keys have no other job in this
  // editor, but a short line always says what they currently do.
  function snipEditUpdateNudgeHint() {
    // The hint floats over the bottom edge of the image area (no row of its own); only its text
    // comes and goes. The crop tool shows its own hint until the first drag.
    const cropHint = SE.tool === "crop" && !SE.cropHintDismissed;
    snipEditNudgeHintEl.firstElementChild.classList.toggle("hidden", !SE.lastNudged && !cropHint && SE.mode !== "ocr");
    // The hint names only what works on this kind: Ctrl+Arrow resizes a box, moves a line's end
    // point and does nothing on the rest; a text box can also be opened again.
    const op = SE.lastNudged;
    const hintText = snipEditNudgeHintEl.firstElementChild;
    hintText.dataset.i18n = SE.mode === "ocr" ? "ocrCropHint"
      : cropHint ? "snipCropHint"
      : !op ? "snipEditNudgeHint"
      : op.tool === "text" ? "snipEditNudgeHintText"
      : op.tool === "line" || op.tool === "arrow" ? "snipEditNudgeHintLine"
      : op.rect ? "snipEditNudgeHint"
      : "snipEditNudgeHintMove";
    hintText.textContent = t(hintText.dataset.i18n);
  }
  function snipEditNudge(op, key, amount, resize) {
    const before = snipEditGeom(op);
    const dx = key === "ArrowLeft" ? -amount : key === "ArrowRight" ? amount : 0;
    const dy = key === "ArrowUp" ? -amount : key === "ArrowDown" ? amount : 0;
    if (resize) {
      // A rect changes its size, a line or arrow moves its end point (the tip); for the other
      // tools Ctrl+Arrow is a no-op.
      if (op.rect) {
        op.rect.w = Math.max(4, op.rect.w + dx);
        op.rect.h = Math.max(4, op.rect.h + dy);
      } else if ((op.tool === "line" || op.tool === "arrow") && op.points && op.points.length === 2) {
        const end = op.points[1];
        // Never onto the start point: a zero-length line has no direction to draw.
        if (end.x + dx === op.points[0].x && end.y + dy === op.points[0].y) return;
        end.x += dx;
        end.y += dy;
      } else return;
    } else {
      if (op.points) for (const p of op.points) { p.x += dx; p.y += dy; }
      if (op.point) { op.point.x += dx; op.point.y += dy; }
      if (op.rect) { op.rect.x += dx; op.rect.y += dy; }
    }
    // A crop stays inside the image, like the pointer drag keeps it; export clamps only the
    // origin, so a rect pushed past an edge would save a different region than the box shows.
    if (op.tool === "crop" && op.rect) {
      op.rect.w = Math.min(op.rect.w, SE.w);
      op.rect.h = Math.min(op.rect.h, SE.h);
      op.rect.x = snipEditClamp(op.rect.x, 0, SE.w - op.rect.w);
      op.rect.y = snipEditClamp(op.rect.y, 0, SE.h - op.rect.h);
    }
    // One undo step per run of nudges: a run on the same op and tool folds into the entry just
    // below the top; a different op or tool, or any other action in between, starts a new one.
    const last = SE.ops[SE.ops.length - 1];
    if (last && last.tool === "edit" && last.kind === "geom" && last.nudgeOf === op && last.nudgeTool === SE.tool) {
      last.after = snipEditGeom(op);
      // A new edit ends the redo branch, like every pushed op does.
      if (SE.redo.length) { SE.redo.length = 0; snipEditUpdateUndoRedoButtons(); }
      snipEditRedrawBase();
      snipEditNoteChange();
    } else {
      const after = snipEditGeom(op);
      if (JSON.stringify(before) === JSON.stringify(after)) { snipEditRedrawBase(); }
      else snipEditPushOp({ tool: "edit", kind: "geom", op, before, after, nudgeOf: op, nudgeTool: SE.tool }, op);
    }
    // The selection handles are a separate live-layer drawing keyed to the op and would keep
    // showing the pre-nudge position and size.
    if (SE.selOp === op) ctx.snipEditDrawShapeSelectionLive();
    if (op.tool === "text" && SE.tool === "text") ctx.snipEditShowTextSelection();
    // The crop tool's live overlay is drawn from SE.cropRect, not the committed op; without this
    // a nudged crop would export a region the on-screen handles never showed.
    if (op.tool === "crop" && op.rect) {
      SE.cropRect = { ...op.rect };
      ctx.snipEditDrawCropOverlayLive();
    }
  }

  Object.assign(ctx, {
    snipZoomMax, snipZoomStepFactor, snipCopyImage, snipEditApplyScale, snipEditApplySnap, snipEditCancelLiveCopy,
    snipEditClamp, snipEditClearLive, snipEditCommitGeomEdit, snipEditDirty, snipEditDist, snipEditDrawGuides,
    snipEditGeom, snipEditGetPixelColor, snipEditLiveCopy, snipEditNoteChange, snipEditNudge, snipEditPushOp,
    snipEditPushUniqueOp, snipEditRedo, snipEditRedrawBase, snipEditScale, snipEditSyncDirty, snipEditToImage,
    snipEditToImageRaw, snipEditToolState, snipEditUndo, snipEditUpdateNudgeHint, snipEditUpdateUndoRedoButtons,
  });
}
