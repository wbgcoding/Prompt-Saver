// Video editor: the operation list, undo and redo.
import { updateExportNote } from "./videoExport.js";
import { renderOverlayList, renderClipList, renderOverlayEditor, OV_X_SVG } from "./videoOverlays.js";
import { videoBox, renderRects, renderOverlayLive } from "./videoPreview.js";
import { $, VE, defaultAudio, fmtTime, t } from "./videoCore.js";
import { renderRegions } from "./videoTimeline.js";
import { applyPreviewSpeed, seek } from "./videoPlayback.js";
import { renderEditFields, updateCutCount, updateScaleCurrent } from "./videoEditPanel.js";
import { changeCrop, showPanel } from "./videoPanels.js";

// ---------------------------------------------------------------- operation list

// VE.ops IS the render list, in order. Once the undo window is exceeded the
// floor advances: entries below it can no longer be undone, but they stay in the
// list, because the preview, the export and the saved edit state read it (a trim
// made long ago must not vanish after enough later edits).
export function pushOp(op, opts) {
  // Every overlay gets a stacking number once, at creation. Edits re-push the
  // overlay at the end of VE.ops (see pushReplacing) but keep this number, so
  // export and preview stack overlays by it instead of by array position.
  if (op.tool === "overlay" && op.z === undefined) op.z = 1 + Math.max(0, ...VE.ops.map((o) => o.z || 0));
  VE.ops.push(op);
  if (VE.ops.length - VE.floor > VE.undoMax) VE.floor = VE.ops.length - VE.undoMax;
  VE.redo.length = 0;
  afterOpsChanged(opts);
}

// Ops that may exist only once (trim, crop, speed, fade, scale) and an overlay being re-edited
// replace their predecessor rather than stacking. The replaced value is kept on the new op as
// `_prev` and its slot as `_prevAt`, so a second crop/spotlight drag stays in history and one
// undo steps back to it instead of removing the operation. undo()/redo() walk this chain one
// link at a time.
export function pushReplacing(match, op, opts) {
  const prevAt = VE.ops.findIndex(match);
  const prev = prevAt < 0 ? null : VE.ops[prevAt];
  const floorBefore = VE.floor;
  // The floor is a count-based boundary into VE.ops; removing entries below it
  // shifts every later index down, so it shrinks by that many (and only those) or
  // it would re-lock operations that were still undoable.
  const lockedGone = VE.ops.filter((o, i) => i < VE.floor && match(o)).length;
  VE.ops = VE.ops.filter((o) => !match(o));
  VE.floor = Math.max(0, VE.floor - lockedGone);
  if (prev && op.tool === "overlay" && op.z === undefined && prev.z !== undefined) op = { ...op, z: prev.z };
  // Callers pass a spread of the live op, so every field of an earlier replacement is set afresh.
  const next = prev ? { ...op, _prev: prev, _prevAt: prevAt, _floorBefore: floorBefore, _floorAfter: undefined } : op;
  pushOp(next._prev ? capPrevChain(next, VE.undoMax) : next, opts);
  if (prev) next._floorAfter = VE.floor;
}

// A replacing op's `_prev` chain grows one link per re-edit of the same operation and never
// touches VE.ops, so VE.undoMax does not bound it; cut it at the same depth.
function capPrevChain(op, max) {
  let node = op, depth = 1;
  while (node._prev && depth < max) { node = node._prev; depth++; }
  delete node._prev;
  return op;
}

// Mute and volume count as an edit too: they change what is exported.
export const audioChanged = () => JSON.stringify(VE.audio) !== JSON.stringify(defaultAudio());

// No operation and nothing else changed by hand. Audio alone can be set while the source is still
// being probed and must not keep the default scale from becoming its starting state.
export const untouched = () => !VE.ops.length && (!VE.dirty || audioChanged());

// Whether the operations or the audio differ from what the source was loaded with. Undo
// bookkeeping (removal markers, the `_prev` chain) is not part of that comparison.
export const editsKey = (ops) => JSON.stringify(ops.filter((o) => o.tool !== "removal"), (k, v) => (k.startsWith("_") || k === "preset" ? undefined : v));
export const hasEdits = () => editsKey(VE.ops) !== editsKey(VE.baseOps) || audioChanged();

// Overlays bottom to top. Legacy ops without a number sort first, in list order
// (the sort is stable).
export const overlayStack = () => opsOf("overlay").sort((a, b) => (a.z || 0) - (b.z || 0));

// Removing an operation is one undo step too. A "removal" marker is pushed after the entries
// are taken out and remembers each removed op and its slot, so undo restores them in place and
// redo removes them again. It is bookkeeping only: never listed, saved or exported.
export function removeOps(match) {
  const removed = [];
  VE.ops.forEach((o, at) => { if (o.tool !== "removal" && match(o)) removed.push({ op: o, at }); });
  if (!removed.length) return;
  VE.ops = VE.ops.filter((o) => !removed.some((r) => r.op === o));
  const floor = VE.floor;
  VE.floor = Math.max(0, VE.floor - removed.filter((r) => r.at < VE.floor).length);
  pushOp({ tool: "removal", removed, floor });
}

// Swaps the matching ops for one new op as a single undo step: the marker records what went and
// what came, so one undo brings every old op back and takes the new one out again.
export function replaceOps(match, op) {
  const removed = [];
  VE.ops.forEach((o, at) => { if (o.tool !== "removal" && match(o)) removed.push({ op: o, at }); });
  const floor = VE.floor;
  VE.ops = VE.ops.filter((o) => !removed.some((r) => r.op === o));
  VE.floor = Math.max(0, VE.floor - removed.filter((r) => r.at < VE.floor).length);
  VE.ops.push(op);
  pushOp({ tool: "removal", removed, floor, added: op });
}

function restoreRemoved(marker) {
  for (const { op, at } of marker.removed) VE.ops.splice(Math.min(at, VE.ops.length), 0, op);
}

// A drag that will commit an op on release (rect, resize, trim) must not have that op undone or
// deleted from under it, or the release pushes it back as a new entry and drops the redo stack.
export const editDragActive = () => !!VE.drag && ["rect", "resize", "trim"].includes(VE.drag.kind);

export function undo() {
  if (editDragActive() || VE.ops.length <= VE.floor) return;
  const idx = VE.ops.length - 1;
  const cur = VE.ops[idx];
  if (cur.tool === "removal") {
    VE.ops.pop();
    if (cur.added) VE.ops = VE.ops.filter((o) => o !== cur.added);
    restoreRemoved(cur);
    // The removal lowered the floor for every locked op it took out; they are back, so is it.
    if (Number.isFinite(cur.floor)) VE.floor = Math.max(VE.floor, Math.min(cur.floor, VE.ops.length));
    VE.redo.push(cur);
  } else if (cur._prev) {
    // A replacement (pushReplacing) steps back to the value it replaced, in that value's old
    // slot; the full entry (chain intact) goes on the redo stack.
    const at = Math.min(cur._prevAt ?? idx, idx);
    VE.ops.pop();
    VE.ops.splice(at, 0, cur._prev);
    cur._floorRedo = VE.floor; // redo gives exactly this back
    // Nothing moved the floor since the replacement: the old one. Otherwise later edits moved it,
    // and a value going back below it takes one more locked slot.
    if (VE.floor === cur._floorAfter) VE.floor = cur._floorBefore;
    else if (at < VE.floor) VE.floor++;
    VE.redo.push(cur);
  } else {
    VE.redo.push(VE.ops.pop());
  }
  afterOpsChanged();
}

export function redo() {
  if (editDragActive() || !VE.redo.length) return;
  const next = VE.redo.pop();
  if (next.tool === "removal") {
    VE.floor = Math.max(0, VE.floor - next.removed.filter((r) => r.at < VE.floor).length);
    VE.ops = VE.ops.filter((o) => !next.removed.some((r) => r.op === o));
    if (next.added) VE.ops.push(next.added);
    VE.ops.push(next);
  } else if (next._prev) {
    VE.ops = VE.ops.filter((o) => o !== next._prev);
    VE.ops.push(next);
    VE.floor = next._floorRedo ?? VE.floor;
  } else {
    VE.ops.push(next);
  }
  afterOpsChanged();
}

// A value commit inside the overlay editor or a rect drag on the open overlay passes
// keepEditor: true: everything updates except the two panels (renderOverlayEditor,
// renderEditFields) that would rebuild the field being typed in. syncOverlayFields keeps that
// panel's other inputs current (see VE.ovFields).
export function afterOpsChanged(opts) {
  const keep = opts && opts.keepEditor;
  VE.dirty = true;
  VE.rev += 1;
  $("ve-undo").disabled = VE.ops.length <= VE.floor;
  $("ve-redo").disabled = !VE.redo.length;
  if (VE.selOv && !VE.ops.some((o) => o.id === VE.selOv)) VE.selOv = null;
  renderOps();
  renderOverlayList();
  renderClipList();
  if (keep) syncOverlayFields();
  else { renderOverlayEditor(); renderEditFields(); }
  renderRegions();
  renderRects();
  // The tick() loop only redraws the live overlay layer once the playhead
  // itself moves, so an edit made while paused (a colour, a position, an
  // opacity) would otherwise sit invisible until the next scrub or play.
  renderOverlayLive(videoBox());
  updateCutCount();
  updateScaleCurrent();
  updateExportNote();
  applyPreviewSpeed();
  updateNudgeHint();
}

// Shown only while an overlay is selected, because the arrow keys then nudge the overlay
// instead of stepping frames.
export function updateNudgeHint() {
  $("ve-nudge-hint").classList.toggle("hidden", !VE.selOv);
}

// Writes the current op's values into the overlay editor's inputs without touching the node
// the user may be focused on (registered in VE.ovFields by renderOverlayEditor()).
// Number fields whose text is typed but not committed keep their text across a refresh; any
// programmatic change (reset, handle drag, undo, redo, preset) rewrites every other field.
const uncommittedFields = new Set();
document.addEventListener("input", (e) => {
  if (e.target instanceof HTMLInputElement) uncommittedFields.add(e.target);
}, true);
document.addEventListener("change", (e) => uncommittedFields.delete(e.target), true);
document.addEventListener("focusout", (e) => uncommittedFields.delete(e.target), true);
export function isUncommitted(el) {
  for (const n of uncommittedFields) if (n === el || (el.contains && el.contains(n))) return true;
  return false;
}

// A press on the timeline or the picture rebuilds the editor panel before the browser takes the
// focus off a field, so typed text is confirmed first: losing the focus reports the change.
export function commitPendingField() {
  const el = document.activeElement;
  if (el && uncommittedFields.has(el)) el.blur();
}

export function syncOverlayFields() {
  const fields = VE.ovFields;
  if (!fields) return;
  const op = VE.ops.find((o) => o.id === VE.selOv);
  if (!op) return;
  for (const key in fields) {
    const { input, getValue } = fields[key];
    // A plain <input> contains itself, which also covers `input` being the field itself rather
    // than a numberField() wrapper.
    if (isUncommitted(input)) continue;
    const value = getValue(op);
    if (value == null) continue;
    if (typeof input.setValue === "function") input.setValue(value);
    else input.value = value;
  }
}

export const opOf = (tool) => VE.ops.filter((o) => o.tool === tool).pop() || null;
export const opsOf = (tool) => VE.ops.filter((o) => o.tool === tool);

function opLabel(op) {
  switch (op.tool) {
    case "trim": return `${t("veOpTrim")} ${fmtTime(op.startMs)}-${fmtTime(op.endMs)}`;
    case "cut": return `${t("veOpCut")} ${fmtTime(op.startMs)}-${fmtTime(op.endMs)}`;
    case "crop": return `${t("veOpCrop")} ${op.rect.w}×${op.rect.h}`;
    case "speed": return `${t("veOpSpeed")} ${op.rate}×`;
    case "fade": return `${t("veOpFade")} ${op.inMs}/${op.outMs} ${t("veUnitMs")}`;
    case "scale": return `${t("veOpScale")} ${op.w}×${op.h}`;
    case "overlay": return `${t("veOpOverlay")}: ${overlayName(op)}`;
    default: return op.tool;
  }
}

// What an overlay is called in a list row or a bar tooltip: its kind, and for a text overlay the
// first 20 characters of the text, so several text overlays can be told apart.
export function overlayName(op) {
  const base = t(overlayLabelKey(op.kind));
  if (op.kind !== "text" || !op.text) return base;
  const chars = Array.from(String(op.text).replace(/\s+/g, " ").trim());
  if (!chars.length) return base;
  return `${base} "${chars.slice(0, 20).join("")}${chars.length > 20 ? "\u2026" : ""}"`;
}

export const overlayLabelKey = (kind) => ({
  image: "veOvImage", frame: "veOvFrame", text: "veOvText",
  pixelate: "veOvPixelate", spotlight: "veOvSpotlight", video: "veOvVideo",
  keys: "veOvKeys",
}[kind] || "veOpOverlay");

export function extraClipCount() {
  return VE.ops.filter((o) => o.tool === "clip" || (o.tool === "overlay" && o.kind === "video")).length;
}

export function deleteOp(op) {
  if (op.tool === "crop") changeCrop(() => removeOps((o) => o === op));
  else removeOps((o) => o === op);
}

// Selecting an op row: an overlay is selected and its editor opened, every op with a start
// time also moves the playhead there.
export function selectOp(op) {
  if (op.tool === "overlay") selectOverlay(op.id);
  if (Number.isFinite(op.startMs)) seek(op.startMs);
}

// Makes an overlay the edited one and opens its editor; null leaves the selection. Used by the
// list rows and by clicks on the picture.
export function selectOverlay(id) {
  VE.selOv = id;
  if (id) showPanel("ve-panel-overlays");
  renderOverlayList(); renderOverlayEditor(); renderRects(); updateNudgeHint(); renderRegions();
}

export function renderOps() {
  const list = $("ve-ops-list");
  list.innerHTML = "";
  // Section clips are a whole inserted file rather than a filter, and get their own list
  // (renderClipList) instead of a line here.
  const shown = VE.ops.filter((op) => op.tool !== "clip" && op.tool !== "removal");
  if (!shown.length) {
    const empty = document.createElement("p");
    empty.className = "modal-hint";
    empty.textContent = t("veOpsEmpty");
    list.appendChild(empty);
    return;
  }
  shown.forEach((op) => {
    const row = document.createElement("div");
    row.className = "ve-op-row";
    // A button, so Tab reaches every row: Enter or a click selects the op (an overlay opens its
    // editor) and moves the playhead to where it starts, Delete removes it.
    const label = document.createElement("button");
    label.type = "button";
    label.className = "ve-op-label";
    label.textContent = opLabel(op);
    label.addEventListener("click", () => selectOp(op));
    label.addEventListener("keydown", (e) => {
      if (e.key !== "Delete" && e.key !== "Backspace") return;
      e.preventDefault();
      deleteOp(op);
    });
    row.appendChild(label);
    const del = document.createElement("button");
    del.type = "button";
    del.className = "icon-btn ve-op-del row-acts";
    del.innerHTML = OV_X_SVG;
    del.setAttribute("aria-label", `${t("veOpRemove")}: ${opLabel(op)}`);
    del.addEventListener("click", () => deleteOp(op));
    row.appendChild(del);
    list.appendChild(row);
  });
}
