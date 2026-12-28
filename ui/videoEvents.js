// Video editor: loading a recording and the backend events.
import { normRecFormat } from "./floatShared.js";
import { dismissConfirm } from "./dialog.js";
import { updateExportNote, exportRun, setProgress } from "./videoExport.js";
import { stopEditStateAutosave, armEditStateAutosave, saveEditStateNow, loadRecording, fillFromPlayer } from "./videoLoad.js";
import { addAlignedCameraOverlay, syncOverlayAddButtons } from "./videoOverlays.js";
import { clampPan, applyPreviewTransform, renderRects, clearLiveOverlays, renderSnapGuides } from "./videoPreview.js";
import { stopDragAutoscroll } from "./videoPlayback.js";
import { $, EXPORT_PROGRESS_EVENT, HEX_RE, VE, applyTheme, assignSettings, defaultAudio, invoke, listen, loadTexts, settings, showExportErrorDetails, t, toast, videoEl } from "./videoCore.js";
import { hasEdits, opOf, updateNudgeHint } from "./videoOps.js";
import { drawWave, layoutTrack, waveColors } from "./videoTimeline.js";
import { applyDefaultScale } from "./videoEditPanel.js";
import { showPanel, syncAudioButtons, veOriginalToggle } from "./videoPanels.js";
import { askUnsavedEdits, closeWindow } from "./videoKeyboard.js";

// ---------------------------------------------------------------- loading

export function resetForNewSource() {
  // A confirm still open from the previous source (the restore question) must not stay up over
  // the new one, and its waiting caller is released (it sees the load generation moved on and
  // does nothing).
  dismissConfirm();
  // A box or timeline drag still held belongs to the old source: its release must not commit.
  VE.drag = null;
  VE.guide = null;
  stopDragAutoscroll();
  renderSnapGuides();
  VE.ops = [];
  VE.baseOps = [];
  VE.redo = [];
  VE.floor = 0;
  VE.sel = null;
  VE.selOv = null;
  veOriginalToggle.reset();
  updateNudgeHint();
  // The live-preview nodes belong to the old source's overlays; leftovers would show a stale
  // image/text/pixelate sampled from a video that is no longer loaded.
  clearLiveOverlays($("ve-overlay-live"));
  VE.strip = [];
  VE.stripCount = 0;
  VE.peaks = { 0: null, 1: null };
  VE.playhead = 0;
  VE.dirty = false;
  // The saved default scale applies to every source, not only the first one the window loads.
  VE.pendingScaleKey = VE.scaleDefaultKey || null;
  VE.lastExport = "";
  // A full manual "Save as…" path (or typed file name) names this source's file, so a newly
  // loaded video starts fresh with both; the remembered destination folder (VE.destDir) is a
  // standing preference and survives across videos.
  VE.destOverride = null;
  VE.exportNameOverride = null;
  VE.audio = defaultAudio();
  VE.keepPitch = true;
  syncAudioButtons();
  showPanel(`ve-panel-${VE.defaultPanel || "edit"}`);
  // Probe and geometry are only set by applyProbe() on success; if probing the new source fails
  // (no ffmpeg, a corrupt file), applyProbe(null) skips its assignment, so they are cleared here
  // or they would keep the previous video's values (wrong crop bounds, duration/frame math,
  // audio-track availability).
  VE.probe = null;
  VE.keySidecar = null;
  VE.dur = 0;
  VE.fps = 30;
  VE.w = 0;
  VE.h = 0;
  VE.hasSys = true;
  VE.hasMic = false;
  syncOverlayAddButtons();
  // With no data this only wipes the canvas, at the width of an empty track; a silent source
  // would otherwise keep the old curve.
  drawWave(0);
  drawWave(1);
  // A leftover zoom/pan from the previous video would apply to a new source of a different
  // resolution or aspect ratio and show the wrong region.
  VE.previewZoom = 1;
  VE.panPx = { x: 0, y: 0 };
  applyPreviewTransform();
  $("ve-export-status").textContent = "";
  showExportErrorDetails("");
  $("ve-export-progress-row").classList.add("hidden");
  $("ve-export-saveas").classList.add("hidden");
  $("ve-export-done-row").classList.add("hidden");
}

videoEl.addEventListener("loadedmetadata", () => {
  fillFromPlayer();
  renderRects();
});

window.addEventListener("resize", () => {
  // A pan saved against the old stage size can land outside the new one once the window shrinks
  // (fitBoxSize/clampPan read the live stage size); re-clamp before the next render.
  if (VE.previewZoom !== 1) { VE.panPx = clampPan(VE.panPx, VE.previewZoom); applyPreviewTransform(); }
  renderRects();
  layoutTrack();
});

// ---------------------------------------------------------------- backend events
listen("theme-changed", (e) => { VE.themePushed = true; applyTheme(e.payload?.theme, e.payload?.vars); waveColors[0] = waveColors[1] = null; drawWave(0); if (VE.hasMic) drawWave(1); });
listen("language-changed", () => { invoke("get_settings").then((s) => loadTexts(s)).catch(() => {}); });
// Only the keep-edit-state switch is followed live; the export defaults are read when the window opens.
listen("settings-changed", () => { invoke("get_settings").then((s) => { assignSettings(s); applyEditStateKeep(s); }).catch(() => {}); });
// Opening a second recording reuses this window instead of stacking another one.
listen("video-editor-load", async (e) => {
  const path = typeof e.payload === "string" ? e.payload : e.payload?.path;
  const originDir = typeof e.payload === "object" ? e.payload?.origin_dir : "";
  const overlayPath = typeof e.payload === "object" ? e.payload?.overlay_path : "";
  // The opener waits for this answer: it only treats the switch as done once taken.
  const reqId = typeof e.payload === "object" ? e.payload?.request_id : null;
  const ack = (state) => { if (reqId != null) invoke("video_editor_load_ack", { requestId: reqId, state }).catch(() => {}); };
  if (!path || path === VE.src) {
    // The recording is already open; a camera recording opened for it afterwards only adds its
    // overlay.
    if (path && overlayPath) {
      // A load still running knows no length yet; it reads this and adds the overlay at its end.
      VE.overlayPath = overlayPath;
      if (VE.dur > 0 && VE.w > 0) addAlignedCameraOverlay(overlayPath, VE.loadGen);
    }
    ack(path ? "accepted" : "refused");
    return;
  }
  // Switching source ("Edit video" on another tile while this window is open) must not silently
  // discard unsaved edits: it guards the same case closeWindow() does, with its exact confirm.
  if (VE.dirty && hasEdits()) {
    ack("asking");
    const askedSrc = VE.src;
    const choice = await askUnsavedEdits();
    if (choice === "stay" || choice === "export") {
      if (choice === "export") showPanel("ve-panel-export");
      ack("refused");
      return;
    }
    // A second request queued behind the first confirm: once the first was accepted the old
    // edits are gone and another source is loaded, so there is nothing left to discard or save.
    if (choice === "save") {
      if (VE.src === askedSrc && VE.dirty && hasEdits() && !(await saveEditStateNow())) {
        toast(t("persistFailed"));
        ack("refused");
        return;
      }
    } else if (VE.src === askedSrc && VE.dirty && hasEdits()) {
      // Thrown away on purpose: stop the autosave for the old source and forget what an
      // earlier tick stored, or reopening that recording would offer the work back.
      stopEditStateAutosave();
      if (VE.src) await invoke("discard_edit_state", { kind: "video", target: VE.src }).catch(() => {});
    }
  } else if (VE.dirty) {
    // Every edit was undone: drops the draft an earlier autosave tick stored.
    await saveEditStateNow();
  }
  loadRecording(path, originDir, overlayPath);
  ack("accepted");
});
// A close the page did not start (Alt+F4, the taskbar entry, the app quitting) arrives here and
// takes the same path as the close button. The backend only holds closes back once told that this
// listener exists.
listen("ve-close-requested", (e) => {
  // Tell the backend the page is alive before anything else: only a page that stays silent is
  // force-closed. A question dialog may then stay open as long as the person needs.
  invoke("video_editor_close_ack", { state: "seen" }).catch(() => {});
  closeWindow({ quit: e.payload === true });
})
  .then(() => invoke("video_editor_close_ack", { state: "ready" }))
  .catch(() => {});
listen(EXPORT_PROGRESS_EVENT, (e) => {
  // A recording conversion in the main window reports on the same event; only the editor's own
  // export tags its ticks. An export left running by a closed editor tags them too, with its own id.
  if (e.payload?.job !== "export") return;
  if (!VE.exporting || !exportRun || exportRun.gen !== VE.loadGen || e.payload.run !== exportRun.run) return;
  const ms = Number(e.payload.ms ?? 0);
  const total = exportRun.total;
  if (total > 0) setProgress((ms / total) * 100);
});

function applyEditStateKeep(settings) {
  const on = settings?.ui_flags?.editStateKeep !== false;
  if (on === VE.editStateKeepOn) return;
  VE.editStateKeepOn = on;
  armEditStateAutosave();
}

export function applySettings(settings) {
  const values = settings?.ui_values || {};
  applyEditStateKeep(settings);
  const texts = settings?.ui_texts || {};
  // The export dialog opens on the user's own last choice.
  $("ve-export-format").value = normRecFormat(texts.videoExportFormat);
  $("ve-export-quality").value = texts.videoExportQuality || "high";
  $("ve-export-tile").checked = values.veExportTile === 1;
  // VE.w/VE.h are still 0 the first time this runs (applyProbe() hasn't landed), and a scale
  // preset needs the source size to become pixels, so it is deferred to VE.pendingScaleKey and
  // consumed once they are known. A scale op the user (or an earlier default) already set is
  // left alone, like the fade-default guard below.
  const scaleDef = texts.videoExportScale ?? "";
  VE.scaleDefaultKey = scaleDef;
  if (!opOf("scale")) {
    if (VE.w && VE.h) applyDefaultScale(scaleDef);
    else VE.pendingScaleKey = scaleDef;
  }
  VE.destDir = texts.videoExportDir || "";
  // Only while fade isn't already applied: once it is, these fields hold the user's per-export
  // values, and a settings-changed event must never overwrite what they just typed.
  if (!opOf("fade")) {
    $("ve-fade-in").value = VE.fadeMsDefault;
    $("ve-fade-out").value = VE.fadeMsDefault;
    $("ve-fade-in").numFieldRefresh?.();
    $("ve-fade-out").numFieldRefresh?.();
  }
  // Shared with the screenshot editor's own snapping (see snap.js); the switch
  // to turn it off is per editor.
  VE.snapOn = settings?.ui_flags?.videoEditSnap !== false;
  // Each overlay kind starts from its own last-used colour/thickness/opacity/font
  // size instead of the fixed default above, kept in the ordinary settings store
  // (not the per-file edit state) because it belongs to the user, not the file.
  VE.ovTextColorDefault = HEX_RE.test(texts.veOvLastTextColor || "") ? texts.veOvLastTextColor : VE.ovColorDefault;
  VE.ovFrameColorDefault = HEX_RE.test(texts.veOvLastFrameColor || "") ? texts.veOvLastFrameColor : VE.ovColorDefault;
  // Kept as the raw remembered number (or null) and resolved against VE.h only when an overlay
  // is created, since VE.h is still 0 the first time this runs.
  const lastTextFontPx = Number(values.veOvLastTextFontPx);
  VE.ovLastTextFontPx = Number.isFinite(lastTextFontPx) && lastTextFontPx > 0 ? Math.round(lastTextFontPx) : null;
  const lastThickness = Number(values.veOvLastFrameThickness);
  VE.ovLastFrameThickness = Number.isFinite(lastThickness) && lastThickness > 0 ? Math.round(lastThickness) : null;
  const lastPixelateBlock = Number(values.veOvLastPixelateBlock);
  if (Number.isFinite(lastPixelateBlock) && lastPixelateBlock > 0) VE.ovPixelateBlockDefault = Math.round(lastPixelateBlock);
  if (["rect", "round", "ellipse"].includes(texts.veOvLastPixelateShape)) VE.ovPixelateShapeDefault = texts.veOvLastPixelateShape;
  const lastSpotlightDim = Number(values.veOvLastSpotlightDim);
  if (Number.isFinite(lastSpotlightDim) && lastSpotlightDim > 0) VE.ovSpotlightDimDefault = lastSpotlightDim / 100;
  if (["rect", "round", "ellipse"].includes(texts.veOvLastSpotlightShape)) VE.ovSpotlightShapeDefault = texts.veOvLastSpotlightShape;
  const lastImageOpacity = Number(values.veOvLastImageOpacity);
  if (Number.isFinite(lastImageOpacity) && lastImageOpacity > 0) VE.ovImageOpacityDefault = Math.round(lastImageOpacity);
  VE.ovKeysColorDefault = HEX_RE.test(texts.veOvLastKeysColor || "") ? texts.veOvLastKeysColor : VE.ovColorDefault;
  if (HEX_RE.test(texts.veOvLastKeysActiveColor || "")) VE.ovKeysActiveColorDefault = texts.veOvLastKeysActiveColor;
  const lastKeysOpacity = Number(values.veOvLastKeysOpacity);
  if (Number.isFinite(lastKeysOpacity) && lastKeysOpacity > 0) VE.ovKeysOpacityDefault = Math.round(lastKeysOpacity);
  VE.ovFrameOpacityDefault = 100;
  const lastFrameOpacity = Number(values.veOvLastFrameOpacity);
  if (Number.isFinite(lastFrameOpacity) && lastFrameOpacity > 0) VE.ovFrameOpacityDefault = Math.round(lastFrameOpacity);
  updateExportNote();
}
