// Video editor: keyboard shortcuts.
import { numPopClosedByEscape, trapTabWithin } from "./floatShared.js";
import { letterCode } from "./shortcuts.js";
import { confirmDialog, dismissConfirm } from "./dialog.js";
import { requestExportCancel } from "./videoExport.js";
import { stopEditStateAutosave, saveEditStateNow } from "./videoLoad.js";
import { ovCtxPop, closeOvCtxPop, addVideoPop, closeAddVideoPop, renderOverlayList, renderOverlayEditor } from "./videoOverlays.js";
import { setPreviewZoom, resetPreviewZoom, nudgeSelectedOverlay, renderRects } from "./videoPreview.js";
import { $, TIMELINE_ZOOM_STEP, VE, appWin, closeColorPop, closeShortcutsModal, colorPop, frameMs, helpNavKey, invoke, openShortcutsModal, t, toast } from "./videoCore.js";
import { deleteOp, editDragActive, hasEdits, opOf, redo, undo, updateNudgeHint } from "./videoOps.js";
import { renderRegions, setZoom } from "./videoTimeline.js";
import { seek, togglePlay } from "./videoPlayback.js";
import { nudgeTrim, setTrim } from "./videoEditPanel.js";
import { cutSelection, keptEnd, keptStart, showPanel, stepFrame, veOriginalToggle } from "./videoPanels.js";

// ---------------------------------------------------------------- keyboard

// The window may be minimized or behind another one when a close the page did not start (the
// taskbar entry, the app quitting) needs its question answered.
async function bringForward() {
  await appWin.unminimize().catch(() => {});
  await appWin.show().catch(() => {});
  await appWin.setFocus().catch(() => {});
}

// Every close path ends here: the titlebar button, Escape, and (through the backend's
// "ve-close-requested") Alt+F4, the taskbar entry and the app quitting. `quit` is true when the
// app itself is on its way out: a running export then needs no extra question (the app's own quit
// dialog covers running jobs), and an unsaved-edits question still applies. Edits count as
// unsaved until an export covers them, whether or not the autosave stored them.
let closeAsking = false;
export async function closeWindow(opts) {
  const quit = !!(opts && opts.quit);
  if (closeAsking) return;
  closeAsking = true;
  try {
    await closeWindowAsked(quit);
  } finally {
    closeAsking = false;
  }
}

// The question for edits no export covered yet: "save" (keep the draft for the next open),
// "discard", "export" (draft not kept: go to the Export tab first) or "stay". Enter takes the
// safe button, Esc and a click outside cancel; the destructive choice is the extra button.
export async function askUnsavedEdits() {
  if (VE.editStateKeepOn) {
    const r = await confirmDialog({
      title: t("veCloseTitle"), message: t("veCloseUnsavedKeep"),
      confirmLabel: t("save"), altLabel: t("veDontSave"), cancelLabel: t("cancel"), danger: false,
    });
    return r === true ? "save" : r === "alt" ? "discard" : "stay";
  }
  const r = await confirmDialog({
    title: t("veCloseTitle"), message: t("veCloseUnsavedNoKeep"),
    confirmLabel: t("veGoExport"), altLabel: t("veDontSave"), cancelLabel: t("cancel"), danger: false,
  });
  return r === true ? "export" : r === "alt" ? "discard" : "stay";
}

async function closeWindowAsked(quit) {
  let discarded = false;
  let cancelExport = false; // only once nothing holds the window open any more
  const keepOpen = () => { invoke("video_editor_close_ack", { state: "cancel" }).catch(() => {}); };
  if (VE.exporting && !quit) {
    await bringForward();
    // Three-way choice: keep it running in the background (the export is backend-driven and
    // survives this window closing), cancel it and close, or stay put. "Keep running" is the
    // default (Enter). With the edit state not kept, edits made after the export started would be
    // lost on close, so that is said too.
    const unsaved = VE.dirty && hasEdits() && !VE.editStateKeepOn ? ` ${t("veCloseUnsaved")}` : "";
    const choice = await confirmDialog({
      title: t("veCloseTitle"),
      message: t("veCloseExporting") + unsaved,
      confirmLabel: t("bgKeepRunning"),
      cancelLabel: t("bgStayOpen"),
      altLabel: t("bgCancelClose"),
      danger: false,
    });
    if (choice === false) { keepOpen(); return; }
    cancelExport = choice === "alt";
  } else if (VE.dirty && hasEdits()) {
    await bringForward();
    const choice = await askUnsavedEdits();
    if (choice === "stay") { keepOpen(); return; }
    if (choice === "export") { keepOpen(); showPanel("ve-panel-export"); return; }
    // "save" falls through: the draft is stored below.
    if (choice === "discard") discarded = true;
  }
  if (discarded) {
    // The user threw these edits away: stop the autosave and forget what an earlier tick
    // may already have stored, or the next open would offer the discarded work back.
    stopEditStateAutosave();
    if (VE.src) await invoke("discard_edit_state", { kind: "video", target: VE.src }).catch(() => {});
  } else if (!(await saveEditStateNow())) {
    // This stores the last seconds the periodic autosave (armEditStateAutosave) has not; when it
    // fails, closing would lose them.
    keepOpen();
    await bringForward();
    toast(t("persistFailed"));
    return;
  }
  if (cancelExport) requestExportCancel();
  // The backend holds back every close until the page allows this one.
  await invoke("video_editor_close_ack", { state: "allow" }).catch(() => {});
  appWin.close().catch(() => {});
}


// Escape in a field gives back what the field held when it got focus (or when it last committed),
// so a half-typed file name or time is abandoned instead of taking the whole editor with it.
const NON_TEXT_INPUT = new Set(["checkbox", "radio", "range", "button", "submit", "color", "file"]);
const isTextField = (el) => !!el && (el.tagName === "TEXTAREA" || (el.tagName === "INPUT" && !NON_TEXT_INPUT.has(el.type)));
// Controls that use the plain letter, arrow and Space keys themselves. A checkbox or button does
// not, so the editor's shortcuts must keep working after one was clicked.
const KEY_INPUT_TYPES = new Set(["range", "radio"]);
const keepsOwnKeys = (el) => isTextField(el) || el?.tagName === "SELECT" || (el?.tagName === "INPUT" && KEY_INPUT_TYPES.has(el.type));
let fieldFocus = null;
// The control the pointer focused last. Chromium makes :focus-visible match on a mouse-focused button
// as soon as any key is pressed, so the Space check below needs this to tell a mouse-focused button
// (Space still plays) from one reached with Tab (Space activates it).
let pointerFocus = null;
document.addEventListener("pointerdown", (e) => { pointerFocus = e.target instanceof Element ? e.target.closest("button, a[href], [role='button'], summary") : null; }, true);
document.addEventListener("focusin", (e) => { if (pointerFocus && e.target !== pointerFocus) pointerFocus = null; }, true);
document.addEventListener("focusin", (e) => { fieldFocus = isTextField(e.target) ? { el: e.target, value: e.target.value } : null; });
document.addEventListener("change", (e) => { if (fieldFocus && fieldFocus.el === e.target) fieldFocus.value = e.target.value; }, true);

// Escape peels off one layer at a time: the field being typed in, the selected overlay, the marked
// range, the Export tab, and only when nothing is left the window. Returns the layer it took.
function handleEscape() {
  const el = document.activeElement;
  if (isTextField(el)) {
    if (fieldFocus && fieldFocus.el === el && el.value !== fieldFocus.value) {
      el.value = fieldFocus.value;
      // Only "input": the abandoned text never committed, so a "change" would re-commit the old
      // value as an undo step that changes nothing, clear the redo stack and mark the editor edited.
      el.dispatchEvent(new Event("input", { bubbles: true }));
    }
    el.blur();
    return "field";
  }
  // A selected overlay only gives up the arrow keys, never the window: closing here would throw
  // away every edit just because something is selected.
  if (VE.selOv) { VE.selOv = null; renderOverlayList(); renderOverlayEditor(); renderRects(); renderRegions(); updateNudgeHint(); return "overlay"; }
  if (VE.sel) { VE.sel = null; renderRegions(); renderOverlayEditor(); return "selection"; }
  // The Export tab is a step on top of the edit view: Escape goes back to it first. While an
  // export runs, Escape keeps its cancel-or-close meaning.
  if (!VE.exporting && !$("ve-panel-export").classList.contains("hidden")) { showPanel("ve-panel-edit"); return "panel"; }
  closeWindow();
  return "close";
}

document.addEventListener("keydown", (e) => {
  if (!$("confirm-modal").classList.contains("hidden")) {
    if (e.key === "Escape") { e.preventDefault(); dismissConfirm(); }
    else if (e.key === "Tab") trapTabWithin($("confirm-modal"), e);
    return;
  }
  if (!$("shortcuts-modal").classList.contains("hidden")) {
    if (e.key === "Escape" || e.code === "F1") { e.preventDefault(); closeShortcutsModal(); }
    else if (e.key === "Tab") trapTabWithin($("shortcuts-modal"), e);
    else helpNavKey(e);
    return;
  }
  if (!colorPop.classList.contains("hidden")) {
    if (e.key === "Escape") { e.preventDefault(); closeColorPop(); return; }
    if (e.key === "Tab") { trapTabWithin(colorPop, e); return; }
    // The picker is about one colour; arrows and Delete must not edit the overlay behind it.
    if (!keepsOwnKeys(document.activeElement) && ["ArrowUp", "ArrowDown", "ArrowLeft", "ArrowRight", "Delete", "Backspace"].includes(e.key)) { e.preventDefault(); return; }
  }
  if (!ovCtxPop.classList.contains("hidden")) {
    if (e.key === "Escape") { e.preventDefault(); closeOvCtxPop(); return; }
    if (e.key === "Tab") { trapTabWithin(ovCtxPop, e); return; }
    // The menu is about one overlay; arrows and Delete must not edit it behind the menu.
    if (["ArrowUp", "ArrowDown", "ArrowLeft", "ArrowRight", "Delete", "Backspace"].includes(e.key)) { e.preventDefault(); return; }
  }
  if (!addVideoPop.classList.contains("hidden")) {
    if (e.key === "Escape") { e.preventDefault(); closeAddVideoPop(); return; }
    if (e.key === "Tab") { trapTabWithin(addVideoPop, e); return; }
    // The menu is about the insert; arrows and Delete must not edit the overlay or playhead behind it.
    if (!keepsOwnKeys(document.activeElement) && ["ArrowUp", "ArrowDown", "ArrowLeft", "ArrowRight", "Delete", "Backspace"].includes(e.key)) { e.preventDefault(); return; }
  }
  // The palette of a colour dot belongs to one overlay as well.
  if (document.querySelector(".color-dot-pop:not(.hidden)") && !keepsOwnKeys(document.activeElement) && ["ArrowUp", "ArrowDown", "ArrowLeft", "ArrowRight", "Delete", "Backspace"].includes(e.key)) { e.preventDefault(); return; }
  if (e.code === "F1") { e.preventDefault(); openShortcutsModal(); return; }
  const typing = keepsOwnKeys(document.activeElement);
  if (e.key === "Escape") {
    e.preventDefault();
    if (numPopClosedByEscape(e)) return; // that Escape only dismissed a preset list
    handleEscape();
    return;
  }
  if (typing) return;

  // Letter shortcuts follow the letter printed on the key (e.key), so Ctrl+Z undoes on a
  // German keyboard too; letterCode() falls back to the physical key on a non-Latin layout.
  const letter = letterCode(e);
  if ((e.ctrlKey || e.metaKey) && letter === "KeyZ") {
    e.preventDefault();
    if (e.shiftKey) redo(); else undo();
    return;
  }
  if ((e.ctrlKey || e.metaKey) && letter === "KeyY") { e.preventDefault(); redo(); return; }
  // Preview zoom: Ctrl+Plus/Minus/0, like the screenshot editor's canvas zoom; plain +/- stay the
  // timeline zoom below.
  if ((e.ctrlKey || e.metaKey) && (e.key === "+" || e.key === "=")) { e.preventDefault(); setPreviewZoom(VE.previewZoom * VE.zoomStepFactor); return; }
  if ((e.ctrlKey || e.metaKey) && e.key === "-") { e.preventDefault(); setPreviewZoom(VE.previewZoom / VE.zoomStepFactor); return; }
  if ((e.ctrlKey || e.metaKey) && e.key === "0") { e.preventDefault(); resetPreviewZoom(); return; }

  // A focused trim handle takes its own arrow keys instead of stepping the playhead, or the
  // handles would be reachable by Tab but not movable without a mouse.
  const focusedId = document.activeElement && document.activeElement.id;
  if (focusedId === "ve-trim-a" || focusedId === "ve-trim-b") {
    if (e.key === "ArrowLeft" || e.key === "ArrowRight") {
      e.preventDefault();
      const dir = e.key === "ArrowLeft" ? -1 : 1;
      const step = (e.shiftKey ? 1000 : frameMs()) * dir;
      const trim = opOf("trim") || { startMs: 0, endMs: VE.dur };
      const [startMs, endMs] = nudgeTrim(trim, focusedId === "ve-trim-a" ? "a" : "b", step);
      setTrim(startMs, endMs);
      return;
    }
  }

  // While an overlay is selected the arrow keys move/resize it instead of stepping frames;
  // frame-stepping moves to comma/period.
  const selectedOverlay = VE.selOv && VE.ops.find((o) => o.id === VE.selOv);
  if (selectedOverlay) {
    if (["ArrowUp", "ArrowDown", "ArrowLeft", "ArrowRight"].includes(e.key)) {
      e.preventDefault();
      nudgeSelectedOverlay(selectedOverlay, e);
      return;
    }
    if (e.key === "," || e.key === ".") {
      e.preventDefault();
      stepFrame(e.key === "," ? -1 : 1);
      return;
    }
  }
  // Delete or Backspace removes the overlay selected on the picture (undoable). A key that a
  // focused row already took for itself (defaultPrevented) is not used twice.
  if (selectedOverlay && !editDragActive() && !e.defaultPrevented && !e.ctrlKey && !e.metaKey && !e.altKey && (e.key === "Delete" || e.key === "Backspace")) {
    e.preventDefault();
    VE.selOv = null;
    deleteOp(selectedOverlay);
    return;
  }
  if (e.ctrlKey || e.metaKey || e.altKey) return;

  switch (e.key) {
    case " ": {
      // A control focused from the keyboard keeps Space for its own activation; after a
      // mouse click the button has no focus ring, and Space still plays.
      const ae = document.activeElement;
      if (ae && ae.matches("button, a[href], [role='button'], summary") && ae.matches(":focus-visible") && ae !== pointerFocus) break;
      if (ae && ae.matches("input[type=checkbox]")) break; // Space toggles the box
      e.preventDefault();
      togglePlay();
      break;
    }
    case "ArrowLeft": e.preventDefault(); if (e.shiftKey) seek(VE.playhead - 1000); else stepFrame(-1); break;
    case "ArrowRight": e.preventDefault(); if (e.shiftKey) seek(VE.playhead + 1000); else stepFrame(1); break;
    case "Home": e.preventDefault(); seek(e.shiftKey ? 0 : keptStart()); break;
    case "End": e.preventDefault(); seek(e.shiftKey ? VE.dur : keptEnd()); break;
    case "+": case "=": e.preventDefault(); setZoom(VE.zoom * TIMELINE_ZOOM_STEP); break;
    case "-": e.preventDefault(); setZoom(VE.zoom / TIMELINE_ZOOM_STEP); break;
    default: break;
  }
  switch (letterCode(e)) {
    case "KeyI": e.preventDefault(); $("ve-mark-in").click(); break;
    case "KeyO": e.preventDefault(); $("ve-mark-out").click(); break;
    case "KeyC": e.preventDefault(); cutSelection(); break;
    case "KeyV": if (!e.repeat) veOriginalToggle.press(); e.preventDefault(); break;
    default: break;
  }
});
document.addEventListener("keyup", (e) => {
  if (letterCode(e) === "KeyV") veOriginalToggle.release();
});
