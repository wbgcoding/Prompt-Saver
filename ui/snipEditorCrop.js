// Screenshot editor: crop box and handles, shape selection, duplicate and delete.
import { t } from "./core.js";

export function initSnipCrop(ctx) {
  const { SE, SNIP_DUP_OFFSET_PX, snipEditDrawCropDim, snipEditDrawOp, snipEditHandlesEl, snipEditLiveCtx, snipEditStage, snipEditWrap } = ctx;
  // ---- crop: a rect operation, only applied to pixels at export time ----
  function snipEditCropHandlePoints(r) {
    return {
      nw: { x: r.x, y: r.y }, n: { x: r.x + r.w / 2, y: r.y }, ne: { x: r.x + r.w, y: r.y },
      w: { x: r.x, y: r.y + r.h / 2 }, e: { x: r.x + r.w, y: r.y + r.h / 2 },
      sw: { x: r.x, y: r.y + r.h }, s: { x: r.x + r.w / 2, y: r.y + r.h }, se: { x: r.x + r.w, y: r.y + r.h },
    };
  }
  // Handles keep one on-screen size (10 CSS px) at every zoom. They are DOM elements over the stage,
  // not canvas pixels, so a handle on an image edge sits just outside the picture and is never cut
  // off. Boxes are in image pixels: rect, crop and ellipse handles lie fully outside the frame
  // and touch it, line and arrow end points stay centred on the point.
  const SNIP_HANDLE_PX = 10;
  function snipEditHandleBoxes(points, rect, scale, outward) {
    const hs = SNIP_HANDLE_PX / scale;
    const boxes = {};
    for (const [name, p] of Object.entries(points)) {
      let x = p.x - hs / 2, y = p.y - hs / 2;
      if (outward && rect) {
        if (name.includes("w")) x = rect.x - hs;
        else if (name.includes("e")) x = rect.x + rect.w;
        if (name.includes("n")) y = rect.y - hs;
        else if (name.includes("s")) y = rect.y + rect.h;
      }
      boxes[name] = { x, y, w: hs, h: hs };
    }
    return boxes;
  }
  const snipEditHandleEls = {};
  function snipEditHideHandles() {
    for (const el of Object.values(snipEditHandleEls)) el.style.visibility = "hidden";
  }
  // The elements are created once and moved afterwards: a drag keeps its pointer capture on the
  // element that was pressed, so it must survive every redraw of the live layer.
  function snipEditShowHandles(points, rect, outward) {
    const k = ctx.snipEditScale();
    const boxes = snipEditHandleBoxes(points, rect, k, outward);
    const names = Object.keys(boxes);
    for (const [name, el] of Object.entries(snipEditHandleEls)) {
      if (!names.includes(name)) el.style.visibility = "hidden";
    }
    for (const name of names) {
      let el = snipEditHandleEls[name];
      if (!el) {
        el = document.createElement("span");
        el.className = "snip-h";
        el.dataset.h = name;
        snipEditHandleEls[name] = el;
        snipEditHandlesEl.appendChild(el);
      }
      const b = boxes[name];
      el.style.left = `${b.x * k}px`;
      el.style.top = `${b.y * k}px`;
      el.style.visibility = "visible";
    }
  }
  // The one place a handle drag starts, whether the press landed on a handle element or on the
  // image next to one. Returns false when there is nothing to drag.
  function snipEditStartHandleDrag(kind, handle, pt) {
    if (kind === "crop-resize") {
      if (!SE.cropRect) return false;
      SE.drag = { kind, handle, orig: { ...SE.cropRect } };
      SE.cropHintDismissed = true;
      ctx.snipEditUpdateNudgeHint();
      return true;
    }
    const op = SE.selOp;
    if (!op) return false;
    // The shape still shows its handles, so it stays what the arrows and Escape act on.
    SE.lastNudged = op;
    ctx.snipEditUpdateNudgeHint();
    SE.drag = kind === "shape-endpoint"
      ? { kind, op, handle, orig: op.points.map((p) => ({ ...p })) }
      : { kind, op, handle, orig: { ...op.rect } };
    return true;
  }
  function snipEditHandleKindNow() {
    if (SE.tool === "crop") return "crop-resize";
    if (SE.selOp && SE.selOp.tool === SE.tool) return SE.selOp.points ? "shape-endpoint" : "shape-resize";
    return null;
  }
  snipEditHandlesEl.addEventListener("pointerdown", (e) => {
    const el = e.target.closest ? e.target.closest(".snip-h") : null;
    if (!el || !SE.active) return;
    // A pan, the hand tool or an armed eyedropper act on the picture, not on the handle.
    if (e.button !== 0 || SE.spaceDown || SE.tool === "hand" || SE.eyedropArm) { ctx.snipEditOnPointerDown(e); return; }
    const kind = snipEditHandleKindNow();
    if (!kind) return;
    e.preventDefault();
    ctx.snipEditFinishTextIfOpen();
    ctx.snipEditHandKeysBack();
    SE.lastNudged = null;
    ctx.snipEditUpdateNudgeHint();
    if (!snipEditStartHandleDrag(kind, el.dataset.h, ctx.snipEditToImage(e))) return;
    el.setPointerCapture(e.pointerId);
  });
  // The pressed handle keeps the pointer, so the drag also moves outside the image.
  snipEditHandlesEl.addEventListener("pointermove", (e) => ctx.snipEditOnPointerMove(e));
  function snipEditHitCropHandle(pt, r) {
    const tol = 10 / ctx.snipEditScale();
    for (const [name, p] of Object.entries(snipEditCropHandlePoints(r))) {
      if (Math.abs(pt.x - p.x) <= tol && Math.abs(pt.y - p.y) <= tol) return name;
    }
    // Past the handles, every edge is grabbable along its whole length.
    const edge = 8 / ctx.snipEditScale();
    const inX = pt.x >= r.x - edge && pt.x <= r.x + r.w + edge;
    const inY = pt.y >= r.y - edge && pt.y <= r.y + r.h + edge;
    if (inX && Math.abs(pt.y - r.y) <= edge) return "n";
    if (inX && Math.abs(pt.y - (r.y + r.h)) <= edge) return "s";
    if (inY && Math.abs(pt.x - r.x) <= edge) return "w";
    if (inY && Math.abs(pt.x - (r.x + r.w)) <= edge) return "e";
    return null;
  }
  // The crop box always spans the image until the user pulls an edge in; a box equal
  // to the whole image is no crop at all.
  function snipEditFullCropRect() { return { x: 0, y: 0, w: SE.w, h: SE.h }; }
  function snipEditCropIsFull(r) { return !!r && r.x === 0 && r.y === 0 && r.w === SE.w && r.h === SE.h; }
  // Handle-to-cursor mapping, same as the video editor's crop handles (video.css .ve-h-*): a
  // directional resize cursor at each corner and edge, a move cursor inside a smaller box.
  const SNIP_CROP_HANDLE_CURSORS = {
    nw: "nwse-resize", n: "ns-resize", ne: "nesw-resize",
    w: "ew-resize", e: "ew-resize",
    sw: "nesw-resize", s: "ns-resize", se: "nwse-resize",
  };
  function snipEditCropCursorFor(pt) {
    const r = SE.cropRect;
    if (!r) return "crosshair";
    const handle = snipEditHitCropHandle(pt, r);
    if (handle) return SNIP_CROP_HANDLE_CURSORS[handle];
    if (!snipEditCropIsFull(r) && pt.x >= r.x && pt.x <= r.x + r.w && pt.y >= r.y && pt.y <= r.y + r.h) return "move";
    return "default";
  }
  function snipEditDrawCropOverlayLive() {
    ctx.snipEditClearLive();
    const r = SE.cropRect;
    if (!r) return;
    // Heavier dim once the box is at rest so the picture reads as cropped; lighter while an edge
    // is dragged so what would come back stays visible.
    snipEditDrawCropDim(snipEditLiveCtx, r, SE.drag ? 0.55 : 0.85);
    snipEditShowHandles(snipEditCropHandlePoints(r), r, true);
    if (SE.drag) ctx.snipEditDrawGuides(); // the last snap stays stored after release
  }
  // While the crop tool is active SE.cropRect is the editable copy of the crop op; whatever
  // changes SE.ops behind its back (undo, redo, a resize) must pull it back in line, or the
  // next export commits the stale rectangle.
  function snipEditSyncCropFromOps() {
    if (SE.tool !== "crop") return;
    const existing = SE.ops.find((o) => o.tool === "crop");
    SE.cropRect = existing ? { ...existing.rect } : snipEditFullCropRect();
    snipEditDrawCropOverlayLive();
  }
  function snipEditCropPointerDown(pt) {
    const r = SE.cropRect;
    if (r) {
      const handle = snipEditHitCropHandle(pt, r);
      if (handle) { snipEditStartHandleDrag("crop-resize", handle, pt); return; }
      // A box smaller than the image can be moved; a press anywhere else does nothing.
      if (!snipEditCropIsFull(r) && pt.x >= r.x && pt.x <= r.x + r.w && pt.y >= r.y && pt.y <= r.y + r.h) {
        SE.drag = { kind: "crop-move", start: pt, orig: { ...r } };
        SE.cropHintDismissed = true;
        ctx.snipEditUpdateNudgeHint();
      }
    }
  }
  function snipEditResizeCropRect(orig, handle, pt, shift) {
    // The dragged edge stops at the image border first; a locked ratio follows from there.
    pt = { x: Math.min(Math.max(pt.x, 0), SE.w), y: Math.min(Math.max(pt.y, 0), SE.h) };
    let x = orig.x, y = orig.y, x2 = orig.x + orig.w, y2 = orig.y + orig.h;
    if (handle.includes("n")) y = pt.y;
    if (handle.includes("s")) y2 = pt.y;
    if (handle.includes("w")) x = pt.x;
    if (handle.includes("e")) x2 = pt.x;
    const nr = { x: Math.min(x, x2), y: Math.min(y, y2), w: Math.abs(x2 - x), h: Math.abs(y2 - y) };
    if (shift && orig.w && orig.h) {
      const ratio = orig.w / orig.h;
      const vertical = handle === "n" || handle === "s";
      if (vertical) nr.w = nr.h * ratio; else nr.h = nr.w / ratio;
      // The edge opposite a top handle is the anchor: re-derive the top from it so the new height
      // does not push the fixed edge around.
      const north = handle.includes("n");
      if (north) nr.y = y <= y2 ? y2 - nr.h : y2;
      const west = !vertical && handle.includes("w");
      if (west) nr.x = x2 - nr.w;
      // The derived side can run out of room: shrink both together toward the anchored edges so the
      // ratio survives the image border.
      const right = nr.x + nr.w, bottom = nr.y + nr.h;
      const maxW = west ? right : SE.w - nr.x;
      const maxH = north ? bottom : SE.h - nr.y;
      const f = Math.min(1, nr.w > 0 ? maxW / nr.w : 1, nr.h > 0 ? maxH / nr.h : 1);
      if (f < 1) {
        nr.w *= f;
        nr.h *= f;
        if (west) nr.x = right - nr.w;
        if (north) nr.y = bottom - nr.h;
      }
    }
    // The locked ratio can push an edge past the image; the box stays inside it.
    const x0 = Math.max(nr.x, 0), y0 = Math.max(nr.y, 0);
    const x1 = Math.min(nr.x + nr.w, SE.w), y1 = Math.min(nr.y + nr.h, SE.h);
    return { x: x0, y: y0, w: Math.max(0, x1 - x0), h: Math.max(0, y1 - y0) };
  }
  function snipEditCropPointerMove(pt, shift) {
    const d = SE.drag;
    if (d.kind === "crop-move") {
      const dx = pt.x - d.start.x, dy = pt.y - d.start.y;
      SE.cropRect = {
        x: ctx.snipEditClamp(d.orig.x + dx, 0, SE.w - d.orig.w),
        y: ctx.snipEditClamp(d.orig.y + dy, 0, SE.h - d.orig.h),
        w: d.orig.w, h: d.orig.h,
      };
    } else if (d.kind === "crop-resize") {
      SE.cropRect = snipEditResizeCropRect(d.orig, d.handle, pt, shift);
    }
    snipEditDrawCropOverlayLive();
  }
  function snipEditCropPointerUp(d) {
    // A press without movement is no edit: zoom and pan stay where they are.
    const r = SE.cropRect, o = d.orig;
    if (r && r.x === o.x && r.y === o.y && r.w === o.w && r.h === o.h) { snipEditDrawCropOverlayLive(); return; }
    if (SE.cropRect && (SE.cropRect.w < 8 || SE.cropRect.h < 8)) {
      const committed = SE.ops.find((o) => o.tool === "crop");
      SE.cropRect = committed ? { ...committed.rect } : snipEditFullCropRect(); // "smaller than 8x8 -> ignore"
    }
    // The drag is the edit: it becomes the (undoable) crop op right away and the view follows.
    snipEditCropCommit();
    snipEditFitToCrop();
    snipEditDrawCropOverlayLive();
  }
  function snipEditCropCommit() {
    const r = SE.cropRect;
    if (!r || r.w < 8 || r.h < 8) return;
    const existing = SE.ops.find((o) => o.tool === "crop");
    if (snipEditCropIsFull(r)) {
      // A box equal to the image is no crop: no op is added, and an earlier crop the box was
      // dragged back out of is removed (undoable).
      if (existing) snipEditRemoveOp(existing);
      return;
    }
    if (existing && JSON.stringify(existing.rect) === JSON.stringify(r)) return;
    ctx.snipEditPushUniqueOp("crop", { tool: "crop", rect: { ...r } });
  }
  // Zooms so the crop box fills the view and centres it; a box spanning the whole image is the
  // plain fit.
  function snipEditFitToCrop() {
    const r = SE.cropRect;
    if (!r || snipEditCropIsFull(r)) { ctx.snipEditFit(); return; }
    const vw = snipEditWrap.clientWidth, vh = snipEditWrap.clientHeight;
    ctx.snipEditSetZoom(Math.min((vw - 48) / r.w, (vh - 48) / r.h) * (window.devicePixelRatio || 1));
    const wr = snipEditWrap.getBoundingClientRect(), sr = snipEditStage.getBoundingClientRect();
    const k = ctx.snipEditScale();
    snipEditWrap.scrollLeft += sr.left + (r.x + r.w / 2) * k - (wr.left + snipEditWrap.clientLeft + vw / 2);
    snipEditWrap.scrollTop += sr.top + (r.y + r.h / 2) * k - (wr.top + snipEditWrap.clientTop + vh / 2);
  }
  // Esc while the crop tool is active discards only the crop, not the whole editor.
  function snipEditCropDiscard() {
    SE.drag = null;
    ctx.snipEditHideMeasure(); // the release of a cancelled drag no longer does it
    SE.cropRect = snipEditFullCropRect();
    // Removed like a dragged-out crop: undoable, and the floor shifts by its own delta.
    const existing = SE.ops.find((o) => o.tool === "crop");
    const nudged = SE.lastNudged;
    if (existing) {
      snipEditRemoveOp(existing);
      if (nudged && nudged !== existing) SE.lastNudged = nudged;
      ctx.snipEditNoteChange();
    }
    // A nudge target that was the discarded crop op is detached, so arrow keys cannot bring the
    // discarded box back.
    if (SE.lastNudged && !SE.ops.includes(SE.lastNudged)) {
      SE.lastNudged = null;
      ctx.snipEditUpdateNudgeHint();
    }
    ctx.snipEditUpdateUndoRedoButtons();
    ctx.snipEditClearLive();
    ctx.snipEditRedrawBase();
    ctx.snipEditFit();
    snipEditDrawCropOverlayLive();
  }

  // ---- shape selection: a click on an existing rect/ellipse/line/arrow while that tool is
  // active selects it instead of starting a new one, with the same 8-handle box as the crop
  // tool (2 endpoint handles for a line or arrow). Other tools keep their behaviour; text has
  // its own move-only selection above. ----
  const SNIP_SHAPE_TOOLS = ["rect", "ellipse", "line", "arrow"];
  function snipEditShapeBounds(op) {
    if (op.rect) return op.rect;
    const [a, b] = op.points;
    return { x: Math.min(a.x, b.x), y: Math.min(a.y, b.y), w: Math.abs(b.x - a.x), h: Math.abs(b.y - a.y) };
  }
  function snipEditDistToSegment(pt, a, b) {
    const dx = b.x - a.x, dy = b.y - a.y;
    const lenSq = dx * dx + dy * dy;
    const t = lenSq ? ctx.snipEditClamp(((pt.x - a.x) * dx + (pt.y - a.y) * dy) / lenSq, 0, 1) : 0;
    return ctx.snipEditDist(pt, { x: a.x + t * dx, y: a.y + t * dy });
  }
  function snipEditHitTestShape(pt) {
    if (!SNIP_SHAPE_TOOLS.includes(SE.tool)) return null;
    const tol = 8 / ctx.snipEditScale();
    for (let i = SE.ops.length - 1; i >= 0; i--) {
      const op = SE.ops[i];
      if (op.tool !== SE.tool) continue;
      if (op.points) {
        if (snipEditDistToSegment(pt, op.points[0], op.points[1]) <= tol) return op;
        continue;
      }
      const r = op.rect;
      const inBox = pt.x >= r.x - tol && pt.x <= r.x + r.w + tol && pt.y >= r.y - tol && pt.y <= r.y + r.h + tol;
      if (!inBox) continue;
      const onBorder = Math.abs(pt.x - r.x) <= tol || Math.abs(pt.x - r.x - r.w) <= tol
        || Math.abs(pt.y - r.y) <= tol || Math.abs(pt.y - r.y - r.h) <= tol;
      const inside = op.filled && pt.x >= r.x && pt.x <= r.x + r.w && pt.y >= r.y && pt.y <= r.y + r.h;
      if (onBorder || inside) return op;
    }
    return null;
  }
  function snipEditShapeHandlePoints(op) {
    if (op.points) return { a: op.points[0], b: op.points[1] };
    return snipEditCropHandlePoints(op.rect);
  }
  function snipEditHitShapeHandle(pt, op) {
    const tol = 10 / ctx.snipEditScale();
    for (const [name, p] of Object.entries(snipEditShapeHandlePoints(op))) {
      if (Math.abs(pt.x - p.x) <= tol && Math.abs(pt.y - p.y) <= tol) return name;
    }
    return null;
  }
  function snipEditShapeCursorFor(pt) {
    const op = SE.selOp;
    if (!op || op.tool !== SE.tool) return "";
    const handle = snipEditHitShapeHandle(pt, op);
    if (handle) return op.points ? "move" : SNIP_CROP_HANDLE_CURSORS[handle];
    const r = snipEditShapeBounds(op);
    if (pt.x >= r.x && pt.x <= r.x + r.w && pt.y >= r.y && pt.y <= r.y + r.h) return "move";
    return "";
  }
  function snipEditPaintShapeHandles(op) {
    snipEditShowHandles(snipEditShapeHandlePoints(op), op.rect || null, !op.points);
  }
  function snipEditDrawShapeSelectionLive() {
    ctx.snipEditClearLive();
    if (SE.selOp) snipEditPaintShapeHandles(SE.selOp);
  }
  // Drag-preview ghost on the live layer at the new position; the committed op stays visible
  // at its old position on the base canvas until pointerup (same as a text move).
  function snipEditDrawShapeDragLive(op) {
    ctx.snipEditClearLive();
    snipEditDrawOp(snipEditLiveCtx, op);
    snipEditPaintShapeHandles(op);
  }
  function snipEditSelectShape(op) {
    SE.selOp = op;
    SE.lastNudged = op;
    ctx.snipEditUpdateNudgeHint();
    snipEditDrawShapeSelectionLive();
  }
  function snipEditDeselectShape() {
    SE.lastNudged = null;
    ctx.snipEditUpdateNudgeHint();
    if (!SE.selOp) return;
    SE.selOp = null;
    ctx.snipEditClearLive();
  }

  // ---- duplicate / delete via right-click. Independent of the active tool: a right-click
  // tests every duplicable kind, so the menu works for whatever shape sits under the pointer. ----
  const SNIP_CTX_RECT_KINDS = ["rect", "ellipse", "spotlight", "pixelate"];
  function snipEditHitTestForCtx(pt) {
    const tol = 8 / ctx.snipEditScale();
    for (let i = SE.ops.length - 1; i >= 0; i--) {
      const op = SE.ops[i];
      if (op.tool === "text") {
        if (ctx.snipEditPointInText(op, pt)) return op;
        continue;
      }
      if (op.tool === "line" || op.tool === "arrow") {
        if (snipEditDistToSegment(pt, op.points[0], op.points[1]) <= tol) return op;
        continue;
      }
      if (!SNIP_CTX_RECT_KINDS.includes(op.tool)) continue;
      const r = op.rect;
      if (!r) continue;
      const inBox = pt.x >= r.x - tol && pt.x <= r.x + r.w + tol && pt.y >= r.y - tol && pt.y <= r.y + r.h + tol;
      if (!inBox) continue;
      // Spotlight and pixelate have no outline-only edge; the whole rect is the target.
      if (op.tool === "spotlight" || op.tool === "pixelate") return op;
      const onBorder = Math.abs(pt.x - r.x) <= tol || Math.abs(pt.x - r.x - r.w) <= tol
        || Math.abs(pt.y - r.y) <= tol || Math.abs(pt.y - r.y - r.h) <= tol;
      const inside = op.filled && pt.x >= r.x && pt.x <= r.x + r.w && pt.y >= r.y && pt.y <= r.y + r.h;
      if (onBorder || inside) return op;
    }
    return null;
  }
  // A fresh push at the end, never spliced next to the source: snipEditUndo() pops the last
  // entry, so a mid-array insert would make undo remove the wrong operation.
  function snipEditDuplicateOp(op) {
    if (op.tool === "spotlight") return; // only one spotlight may exist, there is nothing to copy
    const offset = SNIP_DUP_OFFSET_PX;
    const dup = JSON.parse(JSON.stringify(op));
    if (dup.rect) {
      dup.rect = { ...dup.rect, x: ctx.snipEditClamp(dup.rect.x + offset, 0, SE.w - dup.rect.w), y: ctx.snipEditClamp(dup.rect.y + offset, 0, SE.h - dup.rect.h) };
    } else if (dup.points) {
      // One shift for both ends: clamping each on its own bends or shortens a line at the border.
      const b = snipEditShapeBounds(dup);
      const dx = ctx.snipEditClamp(b.x + offset, 0, SE.w - b.w) - b.x;
      const dy = ctx.snipEditClamp(b.y + offset, 0, SE.h - b.h) - b.y;
      dup.points = dup.points.map((p) => ({ x: p.x + dx, y: p.y + dy }));
    } else if (dup.point) {
      dup.point = { x: ctx.snipEditClamp(dup.point.x + offset, 0, SE.w), y: ctx.snipEditClamp(dup.point.y + offset, 0, SE.h) };
    }
    ctx.snipEditPushOp(dup);
  }
  // Removes one specific op wherever it sits in SE.ops. The removal is an undo entry too.
  function snipEditRemoveOp(op) {
    const index = SE.ops.indexOf(op);
    if (index < 0) return;
    SE.ops.splice(index, 1);
    // The floor is a count: an op below it leaving shifts it down by one. Only that delta is
    // stored, so a crop commit or discard in between cannot be undone by restoring an absolute
    // value.
    const floorShift = index < SE.floor ? 1 : 0;
    SE.floor -= floorShift;
    if (SE.selOp === op) snipEditDeselectShape();
    ctx.snipEditPushOp({ tool: "edit", kind: "remove", op, prev: SE.ops[index - 1] || null, next: SE.ops[index] || null, floorShift }, null);
  }

  Object.assign(ctx, {
    SNIP_SHAPE_TOOLS, snipEditCropCommit, snipEditCropCursorFor, snipEditCropDiscard, snipEditCropIsFull,
    snipEditCropPointerDown, snipEditCropPointerMove, snipEditCropPointerUp, snipEditDeselectShape,
    snipEditDrawCropOverlayLive, snipEditDrawShapeDragLive, snipEditDrawShapeSelectionLive, snipEditDuplicateOp,
    snipEditFitToCrop, snipEditHideHandles, snipEditHitShapeHandle, snipEditHitTestForCtx, snipEditHitTestShape,
    snipEditRemoveOp, snipEditResizeCropRect, snipEditSelectShape, snipEditShapeCursorFor, snipEditStartHandleDrag,
    snipEditSyncCropFromOps,
  });
}
