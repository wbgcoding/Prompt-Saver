// Screenshot editor: live previews, pan and zoom, pointer wiring and keyboard.
import { numPopClosedByEscape, trapTabWithin } from "./floatShared.js";
import { $, closeColorPop, colorPop, drag, NUM_FIELD_BIG_STEP, t } from "./core.js";
import { closeShortcutsModal } from "./windowChrome.js";
import { snipEditNormRect } from "./snipDraw.js";

export function initSnipPointer(ctx) {
  const { SE, SNIP_SHAPE_TOOLS, snipColorPop, snipCtxPop, snipEdit, snipEditDrawArrowOp, snipEditDrawEllipseOp, snipEditDrawLineOp, snipEditDrawMarkerOp, snipEditDrawPenOp, snipEditDrawPixelate, snipEditDrawRectOp, snipEditDrawSpotlight, snipEditDrawTextOp, snipEditLiveCtx, snipEditLiveCv, snipEditMeasureEl, snipEditStage, snipEditTextInput, snipEditToolList, snipEditWrap, snipOriginalToggle, snipZoomMax, snipZoomStepFactor } = ctx;
  // ---- live previews for the currently-dragging tool (top canvas only) ----
  function snipEditDrawLivePenStroke() {
    ctx.snipEditClearLive();
    const ts = ctx.snipEditToolState(SE.tool);
    const op = { color: ts.color, width: ts.width, points: SE.drag.points };
    if (SE.tool === "marker") snipEditDrawMarkerOp(snipEditLiveCtx, op); else snipEditDrawPenOp(snipEditLiveCtx, op);
    ctx.snipEditDrawGuides();
  }
  // Pointer moves arrive faster than frames on a high-rate mouse or pen; the stroke is redrawn
  // once per frame.
  let snipEditLivePenFrame = 0;
  function snipEditScheduleLivePenStroke() {
    if (snipEditLivePenFrame) return;
    snipEditLivePenFrame = requestAnimationFrame(() => {
      snipEditLivePenFrame = 0;
      if (SE.drag && (SE.drag.kind === "pen" || SE.drag.kind === "marker")) snipEditDrawLivePenStroke();
    });
  }
  function snipEditDrawLiveLineArrow() {
    ctx.snipEditClearLive();
    const ts = ctx.snipEditToolState(SE.tool);
    const op = { color: ts.color, width: ts.width, points: [SE.drag.a, SE.drag.b] };
    if (SE.tool === "arrow") snipEditDrawArrowOp(snipEditLiveCtx, op); else snipEditDrawLineOp(snipEditLiveCtx, op);
    ctx.snipEditDrawGuides();
  }
  function snipEditDrawLiveRectEllipse() {
    ctx.snipEditClearLive();
    const ts = ctx.snipEditToolState(SE.tool);
    const op = { color: ts.color, width: ts.width, rect: snipEditNormRect(SE.drag), filled: !!ts.filled };
    if (SE.tool === "ellipse") snipEditDrawEllipseOp(snipEditLiveCtx, op); else snipEditDrawRectOp(snipEditLiveCtx, op);
    ctx.snipEditDrawGuides();
  }
  function snipEditDrawLivePixelatePreview() {
    ctx.snipEditClearLive();
    const ts = ctx.snipEditToolState("pixelate");
    snipEditDrawPixelate(snipEditLiveCtx, snipEditNormRect(SE.drag), ts.blockPx);
    ctx.snipEditDrawGuides();
  }
  function snipEditDrawLiveSpotlightPreview() {
    ctx.snipEditClearLive();
    const ts = ctx.snipEditToolState("spotlight");
    snipEditDrawSpotlight(snipEditLiveCtx, snipEditNormRect(SE.drag), ts.dim);
    ctx.snipEditDrawGuides();
  }

  function snipEditShowMeasure(e, rect) {
    const r = snipEditNormRect(rect);
    snipEditMeasureEl.textContent = `${Math.round(r.w)} × ${Math.round(r.h)}`;
    const wr = snipEditWrap.getBoundingClientRect();
    snipEditMeasureEl.style.left = `${e.clientX - wr.left + snipEditWrap.scrollLeft + 14}px`;
    snipEditMeasureEl.style.top = `${e.clientY - wr.top + snipEditWrap.scrollTop + 14}px`;
    snipEditMeasureEl.classList.remove("hidden");
  }
  function snipEditHideMeasure() { snipEditMeasureEl.classList.add("hidden"); }

  function snipEditApplyShiftConstraint(drag, pt) {
    if (drag.kind === "line" || drag.kind === "arrow") {
      const dx = pt.x - drag.a.x, dy = pt.y - drag.a.y;
      const dist = Math.hypot(dx, dy);
      const angle = Math.round(Math.atan2(dy, dx) / (Math.PI / 12)) * (Math.PI / 12); // 15deg steps
      return { x: drag.a.x + Math.cos(angle) * dist, y: drag.a.y + Math.sin(angle) * dist };
    }
    if (drag.kind === "rect" || drag.kind === "ellipse") {
      const dx = pt.x - drag.a.x, dy = pt.y - drag.a.y;
      const s = Math.max(Math.abs(dx), Math.abs(dy));
      return { x: drag.a.x + Math.sign(dx || 1) * s, y: drag.a.y + Math.sign(dy || 1) * s };
    }
    return pt;
  }

  // ---- pan (space+drag or middle mouse) ----
  function snipEditStartPan(e) {
    SE.panState = { x: e.clientX, y: e.clientY, sl: snipEditWrap.scrollLeft, st: snipEditWrap.scrollTop };
    // Without capture, dragging past the canvas edge (zoomed in beyond the viewport) stops
    // delivering pointermove once the cursor leaves it.
    snipEditLiveCv.setPointerCapture(e.pointerId);
    // A leftover crop-tool inline cursor would outrank the grab/grabbing cursor for the whole
    // drag.
    snipEditWrap.style.cursor = "";
    snipEditWrap.classList.add("panning");
    e.preventDefault();
  }
  function snipEditDoPan(e) {
    if (!SE.panState) return;
    snipEditWrap.scrollLeft = SE.panState.sl - (e.clientX - SE.panState.x);
    snipEditWrap.scrollTop = SE.panState.st - (e.clientY - SE.panState.y);
  }
  function snipEditEndPan() {
    SE.panState = null;
    if (!SE.spaceDown && SE.tool !== "hand") snipEditWrap.classList.remove("panning");
  }

  // ---- zoom: pure CSS scaling of the native-resolution canvas, no redraw needed ----
  function snipEditSetZoom(z) {
    SE.zoom = ctx.snipEditClamp(z, 0.05, snipZoomMax);
    const sw = SE.w * ctx.snipEditScale(), sh = SE.h * ctx.snipEditScale();
    // Magnified pixels stay square and sharp instead of being smoothed.
    snipEditStage.classList.toggle("pixelated", SE.zoom > 1);
    snipEditStage.style.width = `${sw}px`;
    snipEditStage.style.height = `${sh}px`;
    // Once the picture is larger than the view, leave half a view of room on every side so any
    // corner or edge can be panned into the middle. While it fits, the auto margin centres it.
    const vw = snipEditWrap.clientWidth, vh = snipEditWrap.clientHeight;
    snipEditStage.style.margin = (sw > vw || sh > vh) ? `${Math.round(vh / 2)}px ${Math.round(vw / 2)}px` : "";
    $("snip-edit-zoom-val").textContent = `${Math.round(SE.zoom * 100)}%`;
    ctx.snipEditMoveTextInput();
    // The handles are sized in screen pixels, so the live layer is redrawn after every zoom.
    if (SE.active && !SE.drag) {
      if (SE.tool === "crop" && SE.cropRect) ctx.snipEditDrawCropOverlayLive();
      else if (SE.selOp) ctx.snipEditDrawShapeSelectionLive();
      else if (SE.tool === "text") ctx.snipEditShowTextSelection();
    }
  }
  // Zooms while the picture point under (clientX, clientY) stays where it is.
  function snipEditZoomAt(z, clientX, clientY) {
    const r0 = snipEditStage.getBoundingClientRect();
    const k0 = ctx.snipEditScale();
    const ix = (clientX - r0.left) / k0, iy = (clientY - r0.top) / k0;
    snipEditSetZoom(z);
    const r1 = snipEditStage.getBoundingClientRect();
    const k1 = ctx.snipEditScale();
    snipEditWrap.scrollLeft += r1.left + ix * k1 - clientX;
    snipEditWrap.scrollTop += r1.top + iy * k1 - clientY;
  }
  function snipEditZoomBy(factor) {
    const wr = snipEditWrap.getBoundingClientRect();
    snipEditZoomAt(SE.zoom * factor, wr.left + snipEditWrap.clientWidth / 2, wr.top + snipEditWrap.clientHeight / 2);
  }
  function snipEditFit() {
    const dpr = window.devicePixelRatio || 1;
    // 24 CSS px stay free on every side so the handles outside the picture show at fit zoom.
    const availW = (snipEditWrap.clientWidth - 48) * dpr;
    const availH = (snipEditWrap.clientHeight - 48) * dpr;
    snipEditSetZoom(Math.min(1, availW / SE.w, availH / SE.h));
  }

  // Takes the focus off a text field that would own the keys, unless it is the editor's own
  // text box.
  function snipEditHandKeysBack() {
    const a = document.activeElement;
    if (a && a !== snipEditTextInput && (snipEditFieldOwnsKeys(a) || !snipEdit.contains(a))) a.blur?.();
  }

  // ---- pointer wiring ----
  function snipEditOnPointerDown(e) {
    if (!SE.active) return;
    if (e.button === 1 || SE.spaceDown || (e.button === 0 && SE.tool === "hand")) { snipEditStartPan(e); return; }
    if (e.button !== 0) return;
    // The canvas is never a focus target, so the browser's default mousedown action blurs the
    // focused element, including the text input this handler is about to focus (the default runs
    // after the handler returns). Prevent it.
    e.preventDefault();
    ctx.snipEditFinishTextIfOpen();
    // The prevented mousedown leaves a field that kept the focus (the main window's prompt box,
    // a size field) focused, and that field would swallow the arrow keys meant for the shape.
    snipEditHandKeysBack();
    const pt0 = ctx.snipEditToImage(e);
    if (SE.eyedropArm) {
      ctx.snipEditToolState(SE.eyedropArm).color = ctx.snipEditGetPixelColor(pt0);
      if (SE.eyedropArm === "text") ctx.snipEditTextToolChanged();
      SE.eyedropArm = null;
      ctx.snipEditRenderContext();
      return;
    }
    snipEditLiveCv.setPointerCapture(e.pointerId);
    SE.lastNudged = null;
    ctx.snipEditUpdateNudgeHint();
    // Freehand points stay under the pointer; snapping is for shapes and boxes.
    const pt = SE.tool === "pen" || SE.tool === "marker" ? pt0 : ctx.snipEditApplySnap(pt0, e.altKey);
    switch (SE.tool) {
      case "crop": ctx.snipEditCropPointerDown(pt); break;
      case "pen": case "marker": SE.drag = { kind: SE.tool, points: [pt] }; break;
      case "line": case "arrow": case "rect": case "ellipse": {
        if (SE.selOp && SE.selOp.tool === SE.tool) {
          const handle = ctx.snipEditHitShapeHandle(pt, SE.selOp);
          if (handle) {
            ctx.snipEditStartHandleDrag(SE.selOp.points ? "shape-endpoint" : "shape-resize", handle, pt);
            break;
          }
        }
        const hit = ctx.snipEditHitTestShape(pt);
        if (hit) {
          ctx.snipEditSelectShape(hit);
          SE.drag = { kind: "shape-move", op: hit, start: pt, orig: hit.points ? hit.points.map((p) => ({ ...p })) : { ...hit.rect } };
          break;
        }
        ctx.snipEditDeselectShape();
        SE.drag = { kind: SE.tool, a: pt, b: pt };
        break;
      }
      case "pixelate": case "spotlight": SE.drag = { kind: SE.tool, a: pt, b: pt }; break;
      case "text": ctx.snipEditTextPointerDown(pt); break;
      case "step": ctx.snipEditPushOp({ tool: "step", point: pt, color: ctx.snipEditToolState("step").color, width: ctx.snipEditToolState("step").width }); break;
    }
  }
  function snipEditOnPointerMove(e) {
    if (!SE.active) return;
    if (SE.panState) { snipEditDoPan(e); return; }
    if (!SE.drag) {
      if (SE.tool === "crop") {
        // Space held means a pan is about to start (or the panning class shows its grab cursor); an
        // inline crop cursor would outrank that class.
        if (!SE.spaceDown) snipEditWrap.style.cursor = ctx.snipEditCropCursorFor(ctx.snipEditToImage(e));
      } else if (SNIP_SHAPE_TOOLS.includes(SE.tool)) {
        if (!SE.spaceDown) snipEditWrap.style.cursor = ctx.snipEditShapeCursorFor(ctx.snipEditToImage(e));
      }
      return;
    }
    // A handle drag follows the pointer outside the image too; the resized rect (or end point) is
    // clamped to the image afterwards.
    const handleDrag = SE.drag.kind === "crop-resize" || SE.drag.kind === "shape-resize" || SE.drag.kind === "shape-endpoint";
    const pt0 = handleDrag ? ctx.snipEditToImageRaw(e) : ctx.snipEditToImage(e);
    const freehand = SE.drag.kind === "pen" || SE.drag.kind === "marker";
    let pt = freehand ? pt0 : ctx.snipEditApplySnap(pt0, e.altKey);
    if (e.shiftKey) pt = snipEditApplyShiftConstraint(SE.drag, pt);
    if (SE.drag.kind === "shape-endpoint") pt = { x: ctx.snipEditClamp(pt.x, 0, SE.w), y: ctx.snipEditClamp(pt.y, 0, SE.h) };
    switch (SE.drag.kind) {
      case "pen": case "marker": SE.drag.points.push(pt); snipEditScheduleLivePenStroke(); break;
      case "line": case "arrow": SE.drag.b = pt; snipEditDrawLiveLineArrow(); break;
      case "rect": case "ellipse": SE.drag.b = pt; snipEditDrawLiveRectEllipse(); snipEditShowMeasure(e, SE.drag); break;
      case "pixelate": SE.drag.b = pt; snipEditDrawLivePixelatePreview(); break;
      case "spotlight": SE.drag.b = pt; snipEditDrawLiveSpotlightPreview(); break;
      case "crop-move": case "crop-resize":
        ctx.snipEditCropPointerMove(pt, e.shiftKey);
        snipEditShowMeasure(e, SE.cropRect);
        break;
      case "text-move": {
        const d = SE.drag;
        const newPoint = { x: pt.x - d.dx, y: pt.y - d.dy };
        ctx.snipEditClearLive();
        snipEditDrawTextOp(snipEditLiveCtx, { ...d.op, point: newPoint });
        d.newPoint = newPoint;
        break;
      }
      case "shape-move": {
        const d = SE.drag;
        const dx = pt.x - d.start.x, dy = pt.y - d.start.y;
        if (d.op.points) {
          d.newPoints = d.orig.map((p) => ({ x: p.x + dx, y: p.y + dy }));
          ctx.snipEditDrawShapeDragLive({ ...d.op, points: d.newPoints });
        } else {
          d.newRect = { ...d.orig, x: d.orig.x + dx, y: d.orig.y + dy };
          ctx.snipEditDrawShapeDragLive({ ...d.op, rect: d.newRect });
        }
        break;
      }
      case "shape-resize": {
        const d = SE.drag;
        d.newRect = ctx.snipEditResizeCropRect(d.orig, d.handle, pt, e.shiftKey);
        ctx.snipEditDrawShapeDragLive({ ...d.op, rect: d.newRect });
        break;
      }
      case "shape-endpoint": {
        const d = SE.drag;
        d.newPoints = d.orig.map((p) => ({ ...p }));
        d.newPoints[d.handle === "a" ? 0 : 1] = pt;
        ctx.snipEditDrawShapeDragLive({ ...d.op, points: d.newPoints });
        break;
      }
    }
  }
  function snipEditOnPointerUp() {
    if (!SE.active) return;
    if (SE.panState) { snipEditEndPan(); return; }
    if (!SE.drag) return;
    const d = SE.drag;
    SE.drag = null;
    snipEditHideMeasure();
    ctx.snipEditClearLive();
    const ts = ctx.snipEditToolState(SE.tool);
    switch (d.kind) {
      case "pen": if (d.points.length >= 2) ctx.snipEditPushOp({ tool: "pen", points: d.points, color: ts.color, width: ts.width }); break;
      case "marker": if (d.points.length >= 2) ctx.snipEditPushOp({ tool: "marker", points: d.points, color: ts.color, width: ts.width }); break;
      case "line": case "arrow":
        if (ctx.snipEditDist(d.a, d.b) >= 2) ctx.snipEditPushOp({ tool: d.kind, points: [d.a, d.b], color: ts.color, width: ts.width });
        break;
      case "rect": case "ellipse": {
        const r = snipEditNormRect(d);
        if (r.w >= 4 && r.h >= 4) ctx.snipEditPushOp({ tool: d.kind, rect: r, color: ts.color, width: ts.width, filled: !!ts.filled });
        break;
      }
      case "pixelate": {
        const r = snipEditNormRect(d);
        if (r.w >= 4 && r.h >= 4) ctx.snipEditPushOp({ tool: "pixelate", rect: r, blockPx: ts.blockPx });
        break;
      }
      case "spotlight": {
        const r = snipEditNormRect(d);
        if (r.w >= 4 && r.h >= 4) ctx.snipEditPushUniqueOp("spotlight", { tool: "spotlight", rect: r, dim: ts.dim });
        break;
      }
      case "crop-move": case "crop-resize": ctx.snipEditCropPointerUp(d); break;
      case "text-move": case "shape-move": case "shape-resize": case "shape-endpoint": {
        const before = ctx.snipEditGeom(d.op);
        if (d.newPoint) d.op.point = d.newPoint;
        else if (d.newPoints) d.op.points = d.newPoints;
        else if (d.newRect) d.op.rect = d.newRect;
        ctx.snipEditRedrawBase();
        ctx.snipEditCommitGeomEdit(d.op, before);
        break;
      }
    }
    // snipEditClearLive() wiped the selection handles that a plain click (a "shape-move" with no
    // movement) painted on mousedown; redraw them so the selection stays visible.
    if (SE.selOp && SE.selOp.tool === SE.tool) ctx.snipEditDrawShapeSelectionLive();
    if (SE.tool === "text") ctx.snipEditShowTextSelection();
  }
  // The browser took the gesture over (a touch pan or zoom, a pen leaving range): what was
  // half drawn is dropped, not committed. A pan still has to end, and a crop box keeps its
  // usual end handling because the box is the edit while it is dragged.
  function snipEditOnPointerCancel() {
    if (!SE.active) return;
    if (SE.panState) { snipEditEndPan(); return; }
    if (!SE.drag) return;
    const d = SE.drag;
    SE.drag = null;
    snipEditHideMeasure();
    ctx.snipEditClearLive();
    // A shape or text drag only ever moved a preview copy (the committed op is untouched until
    // pointerup), and a new shape exists only as the drag state, so dropping the state is the
    // whole undo.
    if (d.kind === "crop-move" || d.kind === "crop-resize") ctx.snipEditCropPointerUp(d);
    if (SE.selOp && SE.selOp.tool === SE.tool) ctx.snipEditDrawShapeSelectionLive();
    if (SE.tool === "text") ctx.snipEditShowTextSelection();
  }
  snipEditLiveCv.addEventListener("pointerdown", snipEditOnPointerDown);
  snipEditLiveCv.addEventListener("pointermove", snipEditOnPointerMove);
  snipEditLiveCv.addEventListener("contextmenu", (e) => {
    if (!SE.active) return;
    e.preventDefault();
    ctx.snipEditFinishTextIfOpen(); // a menu action works on the finished text
    const hit = ctx.snipEditHitTestForCtx(ctx.snipEditToImage(e));
    if (!hit) { ctx.closeSnipCtxPop(); return; }
    ctx.openSnipCtxPop(hit, e.clientX, e.clientY);
  });
  window.addEventListener("pointerup", snipEditOnPointerUp);
  // A cancelled pointer stream (e.g. the browser claiming a touch drag) would otherwise leave
  // SE.drag/SE.panState set forever and make every tool button and shortcut a no-op.
  window.addEventListener("pointercancel", snipEditOnPointerCancel);
  // Alt-Tabbing away while Space/V is held never delivers the matching keyup: without this,
  // every later click would start a pan or the raw image would stay shown.
  window.addEventListener("blur", () => {
    if (SE.spaceDown) { SE.spaceDown = false; if (SE.tool !== "hand") snipEditWrap.classList.remove("panning"); }
    snipOriginalToggle.reset();
    // Leaving the window is the moment someone pastes elsewhere: a copy still waiting for its quiet
    // period is made now, so the paste matches what the editor shows.
    if (ctx.snipLiveCopyTimer) setTimeout(() => { if (ctx.snipLiveCopyTimer) { ctx.snipEditCancelLiveCopy(); ctx.snipEditLiveCopy(); } }, 0);
  });
  snipEditWrap.addEventListener("wheel", (e) => {
    if (!SE.active) return;
    e.preventDefault();
    const delta = e.deltaY || e.deltaX; // Shift+wheel and sideways swipes report only deltaX
    if (!delta) return;
    const step = snipZoomStepFactor;
    snipEditZoomAt(SE.zoom * (delta < 0 ? step : 1 / step), e.clientX, e.clientY);
  }, { passive: false });
  // The pan room depends on the view size, so a resized window recomputes it.
  window.addEventListener("resize", () => { if (SE.active) snipEditSetZoom(SE.zoom); });

  snipEditTextInput.addEventListener("keydown", (e) => {
    if (e.key === "Enter" && !e.isComposing) { e.preventDefault(); e.stopPropagation(); ctx.snipEditCommitTextInput(); }
    else if (e.key === "Escape") { e.preventDefault(); e.stopPropagation(); ctx.snipEditCancelTextInput(); }
  });
  snipEditTextInput.addEventListener("input", ctx.snipEditFitTextInput);
  // Reaching for the size or colour field of an open edit keeps the edit open; it ends with the
  // next press on the canvas, Enter or a tool change.
  snipEditTextInput.addEventListener("blur", ctx.snipEditOnTextBlur);
  snipEditLiveCv.addEventListener("dblclick", (e) => {
    if (!SE.active || SE.spaceDown || SE.tool === "hand" || SE.panState) return;
    const hit = ctx.snipEditHitTestText(ctx.snipEditToImage(e));
    if (hit) { e.preventDefault(); ctx.snipEditEditText(hit); }
  });

  // Only a text-entry target owns its keys. The editor's own toggles and sliders keep
  // the focus after a click, and must not swallow undo, Enter or the tool letters.
  function snipEditFieldOwnsKeys(tgt) {
    if (!tgt) return false;
    if (tgt.isContentEditable || tgt.tagName === "TEXTAREA" || tgt.tagName === "SELECT") return true;
    return tgt.tagName === "INPUT" && !["checkbox", "radio", "range", "button", "color"].includes(tgt.type);
  }
  // ---- keyboard: tool shortcuts, undo/redo, Enter/Esc, nudge, pan, before/after ----
  const SNIP_EDIT_OVER_DIALOGS = ["ocr-modal", "ocr-langs-modal", "modal", "rec-modal", "whisper-models-modal", "compare-modal"];
  // A dialog already up when a picture opens stays behind the editor; only one raised from the
  // editor afterwards lies over it.
  function snipEditNoteDialogsBehind() {
    for (const id of SNIP_EDIT_OVER_DIALOGS) $(id).classList.toggle("under-editor", !$(id).classList.contains("hidden"));
  }
  function snipEditKeydown(e) {
    if (snipEdit.classList.contains("hidden") || document.body.classList.contains("noflag-captureTools")) return;
    // A question raised over the editor (replace) owns every key.
    if (!$("confirm-modal").classList.contains("hidden")) return;
    // The text recognition dialogs (and the new-button dialog they lead to) open over the editor
    // and own the keys while they are up.
    if (SNIP_EDIT_OVER_DIALOGS.some((id) => !$(id).classList.contains("hidden") && !$(id).classList.contains("under-editor"))) return;
    // The shortcuts overview is a sibling overlay outside snipEdit's DOM subtree, so it needs
    // its own check before the editor's Tab trap and tool shortcuts.
    if (!$("shortcuts-modal").classList.contains("hidden")) {
      if (e.key === "Tab") { trapTabWithin($("shortcuts-modal"), e); return; }
      if (e.key === "Escape") { e.preventDefault(); closeShortcutsModal(); return; }
      return;
    }
    // The Save as format menu is on document.body as well and owns every key while it is open;
    // Escape puts the focus back on its button.
    const snipSavePop = ctx.snipSavePop; // built by the session module, which loads after this one
    if (!snipSavePop.classList.contains("hidden")) {
      if (e.key === "Tab") { trapTabWithin(snipSavePop, e); return; }
      if (e.key === "Escape") { e.preventDefault(); ctx.closeSnipSavePop(); $("snip-edit-saveas").focus(); return; }
      return;
    }
    // Appended to document.body, outside snipEdit's DOM subtree: the plain trap below would let
    // Tab walk back into the editor while this menu is open.
    if (!snipCtxPop.classList.contains("hidden")) {
      if (e.key === "Tab") { trapTabWithin(snipCtxPop, e); return; }
      if (e.key === "Escape") { e.preventDefault(); ctx.closeSnipCtxPop(); return; }
      // The menu owns every other key too: undo behind it would leave its Duplicate pointing at
      // a shape that is gone.
      return;
    }
    // The size and colour popovers sit on document.body too, so the Tab trap stays inside the
    // one that is open instead of pulling focus out of its fields.
    if (e.key === "Tab") {
      trapTabWithin(ctx.snipColorPopIsOpen() ? snipColorPop : ctx.snipScalePopIsOpen() ? ctx.snipScalePop : snipEdit, e);
      return;
    }
    if (e.key === "Escape") {
      e.preventDefault();
      if (numPopClosedByEscape(e)) return; // that Escape only dismissed a preset list
      if (!colorPop.classList.contains("hidden")) { closeColorPop(); return; }
      if (ctx.snipColorPopIsOpen()) { ctx.closeSnipColorPop(); return; }
      if (ctx.snipScalePopIsOpen()) { ctx.closeSnipScalePop(); return; }
      if (ctx.snipEditContextIsOpen()) { ctx.closeSnipEditContext(); return; }
      if (SE.textEdit) { ctx.snipEditCancelTextInput(); return; }
      if (SE.eyedropArm) { SE.eyedropArm = null; ctx.snipEditRenderContext(); return; }
      if (SE.tool === "crop" && (SE.drag || (SE.cropRect && !ctx.snipEditCropIsFull(SE.cropRect)) || SE.ops.some((o) => o.tool === "crop"))) { ctx.snipEditCropDiscard(); return; }
      if (SE.drag) { snipEditOnPointerCancel(); return; }
      // A selected or just-drawn shape gives up only the arrow keys, never the whole editor;
      // closing on Escape here would throw away every edit just because something is selected.
      if (SE.lastNudged) { ctx.snipEditDeselectShape(); return; }
      ctx.snipEditRequestClose();
      return;
    }
    if (document.activeElement === snipEditTextInput) return; // input owns its own keys
    // Any other field (size, colour hex, select) owns its keys too: a letter
    // typed there must not switch tools, and arrows must move its caret.
    if (snipEditFieldOwnsKeys(e.target)) return;
    // A button reached by keyboard owns Enter and Space: pressing it must not apply the
    // editor or start a pan. After a mouse click the focus stays on it.
    const onKeyboardButton = ["BUTTON", "A", "SUMMARY"].includes(e.target?.tagName) && e.target.matches(":focus-visible");
    if (onKeyboardButton && (e.key === "Enter" || e.key === " ")) return;
    if (e.key === "F2" && SE.lastNudged && SE.lastNudged.tool === "text") { e.preventDefault(); ctx.snipEditEditText(SE.lastNudged); return; }
    if (e.key === "Enter") {
      e.preventDefault();
      // Enter commits a changed crop box and never closes the editor. A box the pointer release
      // already committed has nothing left to commit.
      if (SE.tool === "crop" && SE.cropRect && !ctx.snipEditCropIsFull(SE.cropRect)) {
        const committed = SE.ops.find((o) => o.tool === "crop");
        if (!committed || JSON.stringify(committed.rect) !== JSON.stringify(SE.cropRect)) { ctx.snipEditCropCommit(); return; }
      }
      return;
    }
    if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "z") { e.preventDefault(); if (e.shiftKey) ctx.snipEditRedo(); else ctx.snipEditUndo(); return; }
    if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "y") { e.preventDefault(); ctx.snipEditRedo(); return; }
    // Canvas zoom: Ctrl+Plus/Minus/0, like the video editor's preview zoom; plain 0 and - stay
    // the pixelate/spotlight shortcuts above.
    if ((e.ctrlKey || e.metaKey) && (e.key === "+" || e.key === "=")) { e.preventDefault(); snipEditZoomBy(snipZoomStepFactor); return; }
    if ((e.ctrlKey || e.metaKey) && e.key === "-") { e.preventDefault(); snipEditZoomBy(1 / snipZoomStepFactor); return; }
    if ((e.ctrlKey || e.metaKey) && e.key === "0") { e.preventDefault(); snipEditFit(); return; }
    // A keyboard-focused checkbox or radio keeps Space: it toggles instead of panning.
    if (e.key === " " && e.target?.matches?.("input[type=checkbox],input[type=radio]")) return;
    if (e.key === " ") { SE.spaceDown = true; snipEditWrap.style.cursor = ""; snipEditWrap.classList.add("panning"); e.preventDefault(); return; }
    // Ctrl+V and friends are not tool or toggle keys.
    const plainKey = !(e.ctrlKey || e.metaKey || e.altKey);
    if (plainKey && e.key.toLowerCase() === "v" && !e.repeat && SE.mode !== "ocr") { snipOriginalToggle.press(); return; }
    // A slider keeps its own arrow keys.
    if (["ArrowUp", "ArrowDown", "ArrowLeft", "ArrowRight"].includes(e.key) && SE.lastNudged && e.target?.type !== "range") {
      e.preventDefault();
      const amount = e.shiftKey ? NUM_FIELD_BIG_STEP : 1;
      ctx.snipEditNudge(SE.lastNudged, e.key, amount, e.ctrlKey || e.metaKey);
      return;
    }
    const tdef = plainKey && snipEditToolList().find((t) => t.key === e.key.toLowerCase() || (t.key === "-" && e.key === "ß"));
    if (tdef) { e.preventDefault(); ctx.snipEditSetTool(tdef.id); }
  }
  function snipEditKeyup(e) {
    if (snipEdit.classList.contains("hidden")) return;
    if (e.key === " ") { SE.spaceDown = false; if (SE.tool !== "hand") snipEditWrap.classList.remove("panning"); }
    if (e.key.toLowerCase() === "v") snipOriginalToggle.release();
  }
  document.addEventListener("keydown", snipEditKeydown);
  document.addEventListener("keyup", snipEditKeyup);

  Object.assign(ctx, {
    snipEditFit, snipEditHandKeysBack, snipEditNoteDialogsBehind, snipEditHideMeasure, snipEditOnPointerDown, snipEditOnPointerMove, snipEditSetZoom, snipEditZoomBy,
  });
}
