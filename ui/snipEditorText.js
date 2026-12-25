// Screenshot editor: the text tool.
import { contrastTextColor } from "./floatShared.js";

export function initSnipText(ctx) {
  const { SE, snipEditBaseCtx, snipEditLiveCtx, snipEditMeasureTextWidth, snipEditTextInput } = ctx;
  // ---- text: a real <input> positioned over the canvas in stage-local (already zoomed)
  // pixels, since the input shares the stage's containing block. ----
  function snipEditPointInText(op, pt) {
    const w = snipEditMeasureTextWidth(op);
    const h = op.fontPx * 1.25;
    return pt.x >= op.point.x && pt.x <= op.point.x + w && pt.y >= op.point.y - 2 && pt.y <= op.point.y + h;
  }
  function snipEditHitTestText(pt) {
    for (let i = SE.ops.length - 1; i >= 0; i--) {
      const op = SE.ops[i];
      if (op.tool === "text" && snipEditPointInText(op, pt)) return op;
    }
    return null;
  }
  // The box sits 1 px border + 4 px padding left and 1 px border above the text, so the
  // committed text lands exactly where it was typed. A zoom or a resized window moves an open box
  // along; its value and the focus stay as they are.
  function snipEditMoveTextInput() {
    if (!SE.textEdit) return;
    const { point } = SE.textEdit;
    snipEditTextInput.style.left = `${point.x * ctx.snipEditScale() - 5}px`;
    snipEditTextInput.style.top = `${point.y * ctx.snipEditScale() - 1}px`;
    snipEditStyleTextInput();
    snipEditFitTextInput();
  }
  function snipEditPlaceTextInput() {
    snipEditTextInput.classList.remove("hidden");
    snipEditMoveTextInput();
    snipEditTextInput.focus();
  }
  function snipEditOpenTextInput(pt) {
    SE.textEdit = { point: pt };
    SE.lastNudged = null;
    ctx.snipEditUpdateNudgeHint();
    snipEditTextInput.value = "";
    ctx.snipEditClearLive();
    snipEditPlaceTextInput();
  }
  // Opens a placed text box again: the box is not drawn while its input is up, and the size and
  // colour fields of the text tool write through to it.
  function snipEditEditText(op) {
    if (!op || op.tool !== "text" || !SE.ops.includes(op)) return;
    snipEditFinishTextIfOpen();
    SE.textEdit = {
      point: op.point, op,
      before: { text: op.text, color: op.color, fontPx: op.fontPx, back: op.back, outlinePx: op.outlinePx },
    };
    op.editing = true;
    SE.lastNudged = op;
    ctx.snipEditRedrawBase();
    snipEditTextInput.value = op.text;
    // The text tool's panel shows (and changes) this box, so entering the tool follows the box.
    if (SE.tool !== "text") ctx.snipEditSetTool("text");
    else { snipEditSyncTextToolFrom(op); ctx.snipEditRenderContext(); }
    ctx.snipEditUpdateNudgeHint();
    snipEditPlaceTextInput();
    snipEditTextInput.select();
  }
  // The text the tool panel acts on: the box being edited, or the one just placed or grabbed.
  // While NEW text is typed there is no box yet, so the panel only styles the input.
  function snipEditTextTarget() {
    if (SE.textEdit) return SE.textEdit.op || null;
    const op = SE.lastNudged;
    return op && op.tool === "text" && SE.ops.includes(op) ? op : null;
  }
  // The panel shows the values of the box it acts on.
  function snipEditSyncTextToolFrom(op) {
    if (!op) return;
    const ts = ctx.snipEditToolState("text");
    ts.fontPx = op.fontPx;
    ts.color = op.color;
    ts.back = op.back || "none";
    ts.outlinePx = op.outlinePx ?? ts.outlinePx;
  }
  // The input looks like the drawn text will: same size, colour, background and outline
  // (snipEditDrawTextOp), so a change in the panel is visible while typing.
  function snipEditTextInputStyle(look, scale) {
    const outline = look.back === "outline";
    return {
      fontSize: `${look.fontPx * scale}px`,
      color: look.color,
      background: look.back === "white" ? "#fff" : look.back === "plate" ? "rgba(0,0,0,0.45)" : "transparent",
      webkitTextStroke: outline ? `${(look.outlinePx || 3) * scale}px ${contrastTextColor(look.color)}` : "0",
      textShadow: look.back === "white" ? "none" : "1px 1px 3px rgba(0,0,0,0.6)",
    };
  }
  function snipEditStyleTextInput() {
    const op = SE.textEdit && SE.textEdit.op;
    const look = op || ctx.snipEditToolState("text");
    Object.assign(snipEditTextInput.style, snipEditTextInputStyle(look, ctx.snipEditScale()));
  }
  // The text tool's fields act on the box being typed (live, no record: the commit makes one),
  // or on the selected box (one undo record per change, a run of the same field coalesced).
  function snipEditTextToolChanged() {
    if (SE.tool !== "text") return;
    const ts = ctx.snipEditToolState("text");
    const edit = SE.textEdit;
    if (edit) {
      const op = edit.op;
      if (op) {
        op.fontPx = ts.fontPx;
        op.color = ts.color;
        op.back = ts.back;
        op.outlinePx = ts.outlinePx;
      }
      snipEditStyleTextInput();
      snipEditFitTextInput();
      return;
    }
    const op = snipEditTextTarget();
    if (!op) return;
    const fields = ["fontPx", "color", "back", "outlinePx"];
    const changed = fields.filter((f) => (f === "back" ? op.back || "none" : f === "outlinePx" ? op.outlinePx ?? ts.outlinePx : op[f]) !== ts[f]);
    if (!changed.length) return;
    const before = { text: op.text, color: op.color, fontPx: op.fontPx, back: op.back, outlinePx: op.outlinePx };
    for (const f of changed) op[f] = ts[f];
    const after = { text: op.text, color: op.color, fontPx: op.fontPx, back: op.back, outlinePx: op.outlinePx };
    const now = Date.now();
    const run = SE.textStyleRec;
    if (run && run.op === op && SE.ops[SE.ops.length - 1] === run.rec && changed.length === 1 && run.field === changed[0] && now - run.at < 800) {
      // Dragging a stepper or typing digits: one undo step for the whole run.
      run.rec.after = after;
      run.at = now;
      ctx.snipEditRedrawBase();
      ctx.snipEditNoteChange();
    } else {
      const rec = { tool: "edit", kind: "text", op, before, after };
      ctx.snipEditPushOp(rec, op);
      SE.textStyleRec = changed.length === 1 ? { rec, op, field: changed[0], at: now } : null;
    }
    snipEditShowTextSelection();
  }
  // A dashed frame around the selected (not edited) text on the live layer; the text itself is
  // already on the base canvas.
  function snipEditShowTextSelection() {
    ctx.snipEditClearLive();
    const op = SE.tool === "text" && !SE.textEdit ? snipEditTextTarget() : null;
    if (!op) return;
    const w = snipEditMeasureTextWidth(op);
    const k = 1 / ctx.snipEditScale();
    const c2d = snipEditLiveCtx;
    c2d.save();
    c2d.strokeStyle = getComputedStyle(document.documentElement).getPropertyValue("--accent").trim() || "#2563eb";
    c2d.lineWidth = k;
    c2d.setLineDash([4 * k, 3 * k]);
    c2d.strokeRect(op.point.x - 5 * k, op.point.y - 3 * k, w + 10 * k, op.fontPx * 1.25 + 6 * k);
    c2d.restore();
  }
  // The box is as wide as the typed text (+12 px, at least 40 px).
  function snipEditFitTextInput() {
    const fontPx = SE.textEdit && SE.textEdit.op ? SE.textEdit.op.fontPx : ctx.snipEditToolState("text").fontPx;
    const c2d = snipEditBaseCtx;
    c2d.save();
    c2d.font = `${fontPx * ctx.snipEditScale()}px sans-serif`;
    const w = c2d.measureText(snipEditTextInput.value).width;
    c2d.restore();
    snipEditTextInput.style.width = `${Math.max(40, Math.ceil(w) + 12)}px`;
  }
  function snipEditCommitTextInput() {
    if (!SE.textEdit) return;
    const { point, op, before } = SE.textEdit;
    SE.textEdit = null;
    const typed = snipEditTextInput.value;
    snipEditTextInput.classList.add("hidden");
    snipEditTextInput.blur(); // a hidden input must not keep the keys of the editor
    if (op) {
      op.editing = false;
      if (!typed.trim()) {
        Object.assign(op, before); // the removal undoes back to the box as it was
        ctx.snipEditRemoveOp(op);
      } else if (typed !== before.text || op.color !== before.color || op.fontPx !== before.fontPx
        || op.back !== before.back || op.outlinePx !== before.outlinePx) {
        op.text = typed;
        ctx.snipEditPushOp({ tool: "edit", kind: "text", op, before, after: { text: typed, color: op.color, fontPx: op.fontPx, back: op.back, outlinePx: op.outlinePx } }, op);
      } else {
        ctx.snipEditRedrawBase();
      }
      snipEditShowTextSelection();
      return;
    }
    if (!typed.trim()) return; // empty input -> discard the operation
    const ts = ctx.snipEditToolState("text");
    ctx.snipEditPushOp({ tool: "text", point, text: typed, color: ts.color, fontPx: ts.fontPx, back: ts.back, outlinePx: ts.outlinePx });
    snipEditShowTextSelection();
  }
  function snipEditCancelTextInput() {
    const { op, before } = SE.textEdit || {};
    SE.textEdit = null;
    snipEditTextInput.classList.add("hidden");
    snipEditTextInput.blur();
    if (op) {
      Object.assign(op, before);
      op.editing = false;
      ctx.snipEditRedrawBase();
      // The discarded values must not ride along with the next change in the panel.
      snipEditSyncTextToolFrom(op);
      ctx.snipEditRenderContext();
      if (SE.active) snipEditShowTextSelection();
    }
  }
  function snipEditFinishTextIfOpen() { if (SE.textEdit) snipEditCommitTextInput(); }
  function snipEditTextPointerDown(pt) {
    snipEditFinishTextIfOpen();
    const hit = snipEditHitTestText(pt);
    if (hit) {
      // The pointer press cleared the nudge target; a grabbed text box is the target again.
      SE.lastNudged = hit;
      ctx.snipEditUpdateNudgeHint();
      snipEditSyncTextToolFrom(hit);
      ctx.snipEditRenderContext();
      snipEditShowTextSelection();
      SE.drag = { kind: "text-move", op: hit, dx: pt.x - hit.point.x, dy: pt.y - hit.point.y };
      return;
    }
    snipEditOpenTextInput(pt);
  }

  Object.assign(ctx, {
    snipEditCancelTextInput, snipEditCommitTextInput, snipEditEditText, snipEditFinishTextIfOpen,
    snipEditFitTextInput, snipEditHitTestText, snipEditMoveTextInput, snipEditPointInText, snipEditShowTextSelection,
    snipEditSyncTextToolFrom, snipEditTextPointerDown, snipEditTextTarget, snipEditTextToolChanged,
  });
}
