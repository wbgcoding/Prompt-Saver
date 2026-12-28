// Video editor: the side panels and their wiring.
import { ffmpegDownloadActive, fillVideoFormatSelect, makeHoldOrTapToggle, numberField, requestFfmpegDownload } from "./floatShared.js";
import { errMessageLogged } from "./errors.js";
import { insertWinButtons, wireWinButtons } from "./winButtons.js";
import { attachSelectPicker } from "./selectpop.js";
import { stripFormatExt } from "./exportName.js";
import { enter, glide, shake } from "./motion.js";
import { exportFormat, exportQuality, effectiveSize } from "./videoGraph.js";
import { destPath, winPath, applyExportGate, syncExportQuality, updateExportNote, startExport, requestExportCancel, noteFfmpeg } from "./videoExport.js";
import { loadRecording, reprobeSource } from "./videoLoad.js";
import { markedRange, centeredRect, addOverlay, startAddVideo, renderOverlayEditor } from "./videoOverlays.js";
import { snapRect } from "./videoPreview.js";
import { $, MIN_CLIP_MS, SILENT_FORMATS, TIMELINE_ZOOM_STEP, VE, appWin, assignSyncWinButtons, clamp, closeShortcutsModal, even, formatExt, frameMs, invoke, openShortcutsModal, parseTime, setHelpSection, settings, t, toast, withExtension } from "./videoCore.js";
import { hasEdits, opOf, opsOf, pushOp, pushReplacing, redo, removeOps, replaceOps, undo } from "./videoOps.js";
import { fitZoom, keptSegments, renderRegions, setZoom, trimBounds } from "./videoTimeline.js";
import { applyPreviewSpeed, seek, togglePlay } from "./videoPlayback.js";
import { applyScalePresetKey, currentScalePresetKey, renderEditFields, scaleForPercent, setSpeed, setTrim, updateScaleCurrent } from "./videoEditPanel.js";
import { closeWindow } from "./videoKeyboard.js";

// ---------------------------------------------------------------- panels + wiring
// Loads the open source again with everything its first load was given, so the export folder
// of a copy opened from outside the app and the camera overlay survive the reload.
function reloadCurrentSource() {
  return loadRecording(VE.src, VE.originDir, VE.overlayPath);
}
$("ve-ffmpeg-get").addEventListener("click", async (e) => {
  const btn = e.currentTarget;
  if (ffmpegDownloadActive()) {
    invoke("cancel_ffmpeg_download").catch(() => {});
    return;
  }
  const ready = await requestFfmpegDownload(t, (err) => toast(errMessageLogged(err, t, "video")), btn);
  if (!ready) return;
  VE.ffmpeg = true;
  $("ve-ffmpeg-warn").classList.add("hidden");
  applyExportGate();
  $("ve-still").disabled = false;
  toast(t("ffmpegDownloadDone"));
  // Reloading would erase edits made while the download was running.
  if (VE.dirty && hasEdits()) await reprobeSource(); else await reloadCurrentSource();
});

export function showPanel(id) {
  for (const panel of document.querySelectorAll(".ve-panel")) {
    const arrives = panel.id === id && panel.classList.contains("hidden");
    panel.classList.toggle("hidden", panel.id !== id);
    if (arrives) enter(panel);
  }
  for (const tab of document.querySelectorAll(".ve-tab")) {
    const active = tab.dataset.panel === id;
    tab.classList.toggle("active", active);
    tab.setAttribute("aria-selected", active ? "true" : "false");
  }
}

for (const tab of document.querySelectorAll(".ve-tab")) {
  tab.addEventListener("click", () => showPanel(tab.dataset.panel));
}
glide(document.querySelector(".ve-tabs"));


$("ve-close").addEventListener("click", () => closeWindow());
// The window has no OS title bar, so the bar carries minimize and maximize/restore too.
assignSyncWinButtons(wireWinButtons({ win: appWin, ...insertWinButtons($("ve-close"), "ve"), translate: t }));
$("ve-shortcuts").addEventListener("click", () => openShortcutsModal());
$("ve-help-nav").addEventListener("click", (e) => { const b = e.target.closest(".ve-help-tab"); if (b) setHelpSection(b.dataset.help, false); });
$("shortcuts-modal-close").addEventListener("click", closeShortcutsModal);
$("shortcuts-modal").addEventListener("pointerdown", (e) => { if (e.target === $("shortcuts-modal")) closeShortcutsModal(); });
$("ve-undo").addEventListener("click", undo);
$("ve-redo").addEventListener("click", redo);
$("ve-play").addEventListener("click", togglePlay);
export const keptStart = () => keptSegments()[0].a;
export const keptEnd = () => keptSegments().slice(-1)[0].b;
$("ve-to-start").addEventListener("click", () => seek(keptStart()));
$("ve-to-end").addEventListener("click", () => seek(keptEnd()));
// Stepping by a fixed frameMs() from a scrubbed playhead drifts off the frame grid, so snap to
// the real previous/next frame boundary. The small epsilon absorbs float error from a
// non-integer frame duration (e.g. 29.97fps), so a playhead already on a boundary still
// advances a whole frame.
export function stepFrame(dir) {
  const fm = frameMs();
  const eps = fm / 100;
  const idx = dir > 0 ? Math.floor((VE.playhead + eps) / fm) + 1 : Math.ceil((VE.playhead - eps) / fm) - 1;
  seek(Math.max(0, idx * fm));
}
$("ve-prev-frame").addEventListener("click", () => stepFrame(-1));
$("ve-next-frame").addEventListener("click", () => stepFrame(1));

// Marking only makes sense on the kept part: the toast says why a press did nothing.
function playheadInKept() {
  const { a, b } = trimBounds();
  if (VE.playhead >= a && VE.playhead <= b) return true;
  toast(t("veMarkOutside"));
  return false;
}
$("ve-mark-in").addEventListener("click", () => {
  if (!playheadInKept()) return;
  const b = VE.sel && VE.sel.b > VE.playhead ? VE.sel.b : trimBounds().b;
  VE.sel = { a: VE.playhead, b };
  renderRegions();
});
$("ve-mark-out").addEventListener("click", () => {
  if (!playheadInKept()) return;
  const a = VE.sel && VE.sel.a < VE.playhead ? VE.sel.a : trimBounds().a;
  VE.sel = { a, b: VE.playhead };
  renderRegions();
});
$("ve-sel-clear").addEventListener("click", () => { VE.sel = null; renderRegions(); renderOverlayEditor(); });
$("ve-trim-set").addEventListener("click", () => {
  const range = markedRange();
  if (!range) { toast(t("veNeedSelection")); return; }
  // Cleared before the push, like a cut: the band must not outlive the edit it produced.
  VE.sel = null;
  setTrim(range.startMs, range.endMs);
});
// Cuts the marked range out of the kept part. A range sticking out of the trim is clamped to it,
// one entirely outside says so, and a cut touching earlier cuts becomes one cut with them.
export function cutSelection() {
  const range = markedRange();
  if (!range) { toast(t("veNeedSelection")); return; }
  const bounds = trimBounds();
  let startMs = Math.max(range.startMs, bounds.a);
  let endMs = Math.min(range.endMs, bounds.b);
  if (endMs - startMs < MIN_CLIP_MS) { toast(t("veCutOutside")); return; }
  const touching = opsOf("cut").filter((c) => Math.min(c.startMs, c.endMs) <= endMs && Math.max(c.startMs, c.endMs) >= startMs);
  for (const c of touching) {
    startMs = Math.min(startMs, c.startMs, c.endMs);
    endMs = Math.max(endMs, c.startMs, c.endMs);
  }
  // Cleared before the push: pushOp redraws the timeline, and the band must not outlive the cut.
  VE.sel = null;
  if (touching.length) replaceOps((o) => touching.includes(o), { tool: "cut", startMs, endMs });
  else pushOp({ tool: "cut", startMs, endMs });
}
$("ve-cut-add").addEventListener("click", cutSelection);
$("ve-cut-clear").addEventListener("click", () => removeOps((o) => o.tool === "cut" || o.tool === "trim"));

$("ve-still").addEventListener("click", async () => {
  if ($("ve-still").disabled) return;
  $("ve-still").disabled = true;
  try {
    const saved = await invoke("extract_still_frame", { path: VE.src, atMs: Math.round(VE.playhead) });
    toast(saved ? t("veStillSaved").replace("{path}", () => String(saved)) : t("veStillNotSaved"));
  } catch (err) {
    noteFfmpeg(err);
    toast(errMessageLogged(err, t, "video"));
  } finally {
    // An export in progress keeps the button off (startExport turns it off, its finally back on),
    // so only a free editor re-enables it. A missing ffmpeg (just noted above) keeps it off as well.
    $("ve-still").disabled = !!VE.exporting || !VE.ffmpeg;
  }
});

$("ve-zoom-in").addEventListener("click", () => setZoom(VE.zoom * TIMELINE_ZOOM_STEP));
$("ve-zoom-out").addEventListener("click", () => setZoom(VE.zoom / TIMELINE_ZOOM_STEP));
$("ve-zoom-fit").addEventListener("click", () => setZoom(fitZoom()));

// Hold the button (or V) to peek at the source without overlays, fades or the scale target, or
// tap it to lock that view until pressed again. The current cut still applies; this only
// touches the live preview.
export const veOriginalToggle = makeHoldOrTapToggle((shown) => {
  $("ve-overlay-live").classList.toggle("hidden", shown);
  $("ve-rects").classList.toggle("hidden", shown);
  $("ve-original").classList.toggle("active", shown);
  $("ve-original-badge").classList.toggle("ve-badge-off", !shown);
});
$("ve-original").addEventListener("pointerdown", () => veOriginalToggle.press());
// Enter or Space on the focused button arrives as a click without a pointer (detail 0): treat it
// as a tap, which locks the original view on or off.
$("ve-original").addEventListener("click", (e) => {
  if (e.detail !== 0) return;
  veOriginalToggle.press();
  veOriginalToggle.release();
});
document.addEventListener("pointerup", () => veOriginalToggle.release());
document.addEventListener("pointercancel", () => veOriginalToggle.release());
window.addEventListener("blur", () => veOriginalToggle.reset());

$("ve-trim-start-val").addEventListener("change", () => {
  const ms = parseTime($("ve-trim-start-val").value);
  const trim = opOf("trim");
  if (ms == null) { renderEditFields(); return; }
  const end = trim ? trim.endMs : VE.dur;
  setTrim(clamp(ms, 0, end - MIN_CLIP_MS), end);
  // A value bounded back to the full range changes no edit, so nothing else repaints the field.
  renderEditFields();
});
$("ve-trim-end-val").addEventListener("change", () => {
  const ms = parseTime($("ve-trim-end-val").value);
  const trim = opOf("trim");
  if (ms == null) { renderEditFields(); return; }
  const start = trim ? trim.startMs : 0;
  setTrim(start, clamp(ms, start + MIN_CLIP_MS, VE.dur));
  renderEditFields();
});

// Decorate the static crop/speed/fade fields with the shared mouse-only stepper before wiring
// their own change listeners, so its clamp runs first and the domain listener reads an
// already-clamped value. Each keeps its id, so existing $(id) lookups and listeners still work.
const numFieldDec = t("numFieldDecrease");
const numFieldInc = t("numFieldIncrease");
const numFieldList = t("numFieldPresets");
// Read on each wheel turn: `settings` is still null when these fields are built.
const numFieldWheelOn = () => settings?.ui_flags?.numFieldWheel !== false;
for (const id of ["ve-crop-x", "ve-crop-y", "ve-crop-w", "ve-crop-h"]) {
  numberField({
    input: $(id), bigStep: 20, decreaseLabel: numFieldDec, increaseLabel: numFieldInc,
    decreaseAriaKey: "numFieldDecrease", increaseAriaKey: "numFieldIncrease", wheelEnabled: numFieldWheelOn,
  });
}
numberField({
  input: $("ve-speed-custom"), bigStep: 0.5, presets: [0.25, 0.5, 1, 1.5, 2, 4],
  decreaseLabel: numFieldDec, increaseLabel: numFieldInc, presetsLabel: numFieldList,
  decreaseAriaKey: "numFieldDecrease", increaseAriaKey: "numFieldIncrease", presetsAriaKey: "numFieldPresets",
  wheelEnabled: numFieldWheelOn,
});
for (const id of ["ve-fade-in", "ve-fade-out"]) {
  numberField({
    input: $(id), bigStep: 500, presets: [250, 500, 1000, 2000],
    decreaseLabel: numFieldDec, increaseLabel: numFieldInc, presetsLabel: numFieldList,
    decreaseAriaKey: "numFieldDecrease", increaseAriaKey: "numFieldIncrease", presetsAriaKey: "numFieldPresets",
    wheelEnabled: numFieldWheelOn,
  });
}
for (const id of ["ve-scale-w", "ve-scale-h"]) {
  numberField({
    input: $(id), bigStep: 20, decreaseLabel: numFieldDec, increaseLabel: numFieldInc,
    decreaseAriaKey: "numFieldDecrease", increaseAriaKey: "numFieldIncrease", wheelEnabled: numFieldWheelOn,
  });
}
numberField({
  input: $("ve-scale-pct"), bigStep: 25, decreaseLabel: numFieldDec, increaseLabel: numFieldInc,
  decreaseAriaKey: "numFieldDecrease", increaseAriaKey: "numFieldIncrease", wheelEnabled: numFieldWheelOn,
});

// Every crop edit goes through here: the scale op was worked out from the crop it was set
// against, so it is worked out again for the new crop. A scale that matches a preset keeps
// that preset; a free size with the ratio lock keeps its height and takes the new aspect; a
// free size without the lock is a deliberate distortion and stays. Each is its own undo step.
export function changeCrop(change) {
  const scale = opOf("scale");
  const key = scale ? currentScalePresetKey() : "";
  const before = effectiveSize();
  change();
  if (!scale || !opOf("scale")) return;
  const now = effectiveSize();
  if (before.w === now.w && before.h === now.h) return;
  if (key) applyScalePresetKey(key);
  else if (key === null && $("ve-scale-lock").checked && now.h) setScaleOp((scale.h * now.w) / now.h, scale.h);
}
export const pushCrop = (rect) => changeCrop(() => pushReplacing((o) => o.tool === "crop", { tool: "crop", rect }));

$("ve-crop-on").addEventListener("change", () => {
  if ($("ve-crop-on").checked) pushCrop(centeredRect(0.8));
  else changeCrop(() => removeOps((o) => o.tool === "crop"));
});
$("ve-crop-reset").addEventListener("click", () => {
  pushCrop(snapRect({ x: 0, y: 0, w: VE.w, h: VE.h }));
});
for (const id of ["ve-crop-x", "ve-crop-y", "ve-crop-w", "ve-crop-h"]) {
  $(id).addEventListener("change", () => {
    const rect = snapRect({
      x: Number($("ve-crop-x").value) || 0,
      y: Number($("ve-crop-y").value) || 0,
      w: Number($("ve-crop-w").value) || VE.w,
      h: Number($("ve-crop-h").value) || VE.h,
    });
    pushCrop(rect);
  });
}

$("ve-speed-custom").addEventListener("change", () => {
  setSpeed(Number($("ve-speed-custom").value));
  renderEditFields();
});
$("ve-speed-pitch").addEventListener("change", () => {
  VE.keepPitch = $("ve-speed-pitch").checked;
  const speed = opOf("speed");
  if (speed) pushReplacing((o) => o.tool === "speed", { ...speed, pitch: $("ve-speed-pitch").checked });
});

$("ve-fade-on").addEventListener("change", () => {
  if ($("ve-fade-on").checked) {
    const fadeDef = VE.fadeMsDefault || 500;
    // An empty or unreadable field means the default; a typed 0 is a deliberate "no fade on this side".
    const fadeField = (id) => {
      const raw = $(id).value.trim();
      return raw !== "" && Number.isFinite(Number(raw)) ? Number(raw) : fadeDef;
    };
    pushReplacing((o) => o.tool === "fade", {
      tool: "fade",
      inMs: clamp(fadeField("ve-fade-in"), 0, 10000),
      outMs: clamp(fadeField("ve-fade-out"), 0, 10000),
    });
  } else {
    removeOps((o) => o.tool === "fade");
  }
});
for (const id of ["ve-fade-in", "ve-fade-out"]) {
  $(id).addEventListener("change", () => {
    if (!opOf("fade")) return;
    pushReplacing((o) => o.tool === "fade", {
      tool: "fade",
      inMs: clamp(Number($("ve-fade-in").value) || 0, 0, 10000),
      outMs: clamp(Number($("ve-fade-out").value) || 0, 0, 10000),
    });
  });
}

// The Edit tab's width/height/percent fields and the Export tab's read-only summary are two
// faces of the one "scale" op; this is the only place that writes it, with no size guard.
export function setScaleOp(w, h, preset) {
  if (w == null || h == null) { removeOps((o) => o.tool === "scale"); return; }
  // Past the limit both sides shrink together: capping one alone would distort the picture.
  const fit = Math.min(1, 7680 / Math.max(w, 1), 7680 / Math.max(h, 1));
  const cw = even(clamp(Math.round(w * fit), 16, 7680));
  const ch = even(clamp(Math.round(h * fit), 16, 7680));
  // Back at the size the crop leaves (the source size without a crop) is no scaling at all,
  // so the entry goes away.
  const eff = effectiveSize();
  if (eff.w && eff.h && cw === even(eff.w) && ch === even(eff.h)) { removeOps((o) => o.tool === "scale"); return; }
  // The pressed preset is kept with the size: 50 % of 1440p is also 720p.
  pushReplacing((o) => o.tool === "scale", { tool: "scale", w: cw, h: ch, preset });
}

$("ve-scale-w").addEventListener("change", () => {
  const eff = effectiveSize();
  const w = Number($("ve-scale-w").value) || eff.w;
  const h = $("ve-scale-lock").checked && eff.w && eff.h ? Math.round((w * eff.h) / eff.w) : (opOf("scale") || { h: eff.h }).h;
  setScaleOp(w, h);
  updateScaleCurrent();
  persistExportSettings();
  updateExportNote();
});
$("ve-scale-h").addEventListener("change", () => {
  const eff = effectiveSize();
  const h = Number($("ve-scale-h").value) || eff.h;
  const w = $("ve-scale-lock").checked && eff.w && eff.h ? Math.round((h * eff.w) / eff.h) : (opOf("scale") || { w: eff.w }).w;
  setScaleOp(w, h);
  updateScaleCurrent();
  persistExportSettings();
  updateExportNote();
});
$("ve-scale-pct").addEventListener("change", () => {
  const pct = clamp(Number($("ve-scale-pct").value) || 100, 10, 400);
  const target = scaleForPercent(pct);
  if (target) { setScaleOp(target.w, target.h); updateScaleCurrent(); persistExportSettings(); updateExportNote(); }
});
$("ve-scale-lock").addEventListener("change", () => {
  const eff = effectiveSize();
  if (!$("ve-scale-lock").checked || !eff.w || !eff.h) return;
  const scale = opOf("scale");
  if (!scale) return;
  // Re-locking snaps the current values back onto the aspect ratio of the cropped picture
  // immediately, keyed off the width so both fields agree afterward.
  setScaleOp(scale.w, Math.round((scale.w * eff.h) / eff.w));
  persistExportSettings();
});

$("ve-ov-add-image").addEventListener("click", () => addOverlay("image"));
$("ve-ov-add-frame").addEventListener("click", () => addOverlay("frame"));
$("ve-ov-add-text").addEventListener("click", () => addOverlay("text"));
$("ve-ov-add-pixelate").addEventListener("click", () => addOverlay("pixelate"));
$("ve-ov-add-spotlight").addEventListener("click", () => addOverlay("spotlight"));
$("ve-ov-add-keys").addEventListener("click", () => addOverlay("keys"));
$("ve-add-video").addEventListener("click", (e) => {
  const r = e.currentTarget.getBoundingClientRect();
  startAddVideo(r.left, r.bottom);
});

// A mute button's tooltip names what a click will do: Mute while the track plays, Unmute once it is
// muted. Its accessible name stays "Mute ..." and aria-pressed says whether it is on.
function muteKey(id, key, kind) {
  if (!id.startsWith("ve-mute-") || !VE.audio[kind].mute) return key;
  return key === "veMuteMic" ? "veUnmuteMic" : "veUnmuteSystem";
}

// A recording without a microphone track leaves those controls off and says why, instead of
// offering a slider that could change nothing. An export format that drops audio (gif) does
// the same to both tracks' controls, on top of any per-track reason.
export function updateAudioLabels() {
  const silent = SILENT_FORMATS.has(exportFormat());
  for (const [id, key] of [["ve-mute-mic", "veMuteMic"], ["ve-vol-mic", "veVolumeMic"]]) {
    const el = $(id);
    el.disabled = !VE.hasMic || silent;
    const reason = silent ? t("veNoAudioNote") : VE.hasMic ? "" : t("veNoMicTrack");
    // The accessible name stays fixed and aria-pressed carries the muted state; only the
    // tooltip says what the next click does.
    el.title = reason || t(muteKey(id, key, "mic"));
    el.setAttribute("aria-label", reason || t(key));
  }
  for (const [id, key] of [["ve-mute-sys", "veMuteSystem"], ["ve-vol-sys", "veVolumeSystem"]]) {
    const el = $(id);
    el.disabled = !VE.hasSys || silent;
    const reason = silent ? t("veNoAudioNote") : VE.hasSys ? "" : t("veNoAudioTrack");
    // The accessible name stays fixed and aria-pressed carries the muted state; only the
    // tooltip says what the next click does.
    el.title = reason || t(muteKey(id, key, "sys"));
    el.setAttribute("aria-label", reason || t(key));
  }
}

// Reflects VE.audio in the mute buttons/sliders; needed on every load because
// resetForNewSource() changes the state without a click triggering audioControl()'s listener.
export function updateVolumeValueText(volId) {
  $(volId).setAttribute("aria-valuetext", t("a11yPctOnly").replace("{pct}", () => $(volId).value));
}

function syncMuteButton(kind, id) {
  $(id).classList.toggle("ve-muted-btn", VE.audio[kind].mute);
  $(id).setAttribute("aria-pressed", VE.audio[kind].mute ? "true" : "false");
}

export function syncAudioButtons() {
  syncMuteButton("sys", "ve-mute-sys");
  syncMuteButton("mic", "ve-mute-mic");
  updateAudioLabels();
  $("ve-vol-sys").value = VE.audio.sys.vol;
  $("ve-vol-mic").value = VE.audio.mic.vol;
  updateVolumeValueText("ve-vol-sys");
  updateVolumeValueText("ve-vol-mic");
}

function audioControl(kind, muteId, volId) {
  $(muteId).addEventListener("click", () => {
    VE.audio[kind].mute = !VE.audio[kind].mute;
    syncMuteButton(kind, muteId);
    VE.dirty = true;
    VE.rev += 1;
    updateAudioLabels();
    applyPreviewSpeed();
    updateExportNote();
  });
  $(volId).addEventListener("input", () => {
    VE.audio[kind].vol = Number($(volId).value);
    VE.dirty = true;
    VE.rev += 1;
    updateVolumeValueText(volId);
    applyPreviewSpeed();
    updateExportNote();
  });
}
audioControl("sys", "ve-mute-sys", "ve-vol-sys");
audioControl("mic", "ve-mute-mic", "ve-vol-mic");

fillVideoFormatSelect($("ve-export-format"));
for (const id of ["ve-export-format", "ve-export-quality"]) {
  attachSelectPicker($(id));
  $(id).addEventListener("change", () => {
    // A full manual destination names its own extension, so a different container format makes
    // it wrong: only that extension follows the format, the folder and name the user chose stay.
    if (id === "ve-export-format" && VE.destOverride) VE.destOverride = withExtension(VE.destOverride, formatExt(exportFormat()));
    syncExportQuality();
    persistExportSettings();
    updateExportNote();
    updateScaleCurrent();
  });
}

// A plain file name, checked live as typed. It wins over the auto "<source stem>-edit" guess
// but stays under the full-path field below, like picking a folder (destPath() reads it through
// exportNameStem()). Typing a full path into that field still takes over completely.
$("ve-export-name").addEventListener("input", () => {
  VE.exportNameOverride = $("ve-export-name").value;
  VE.destOverride = null;
  $("ve-export-dest").value = destPath();
  $("ve-export-dest").title = destPath();
  applyExportGate();
});
// Leaving the field drops a typed ".<ext>" of the chosen format, so the shown name is the stem.
$("ve-export-name").addEventListener("change", () => {
  const stem = stripFormatExt($("ve-export-name").value, formatExt(exportFormat()));
  $("ve-export-name").value = stem;
  VE.exportNameOverride = stem;
  $("ve-export-dest").value = destPath();
  $("ve-export-dest").title = destPath();
  if (!applyExportGate()) shake($("ve-export-name"));
});
// The target field is an input: typing a full path is a manual override, like picking one via
// the dialog below.
$("ve-export-dest").addEventListener("change", () => {
  const value = $("ve-export-dest").value.trim();
  // A typed name with another extension would write one container under another's name.
  VE.destOverride = value ? winPath(withExtension(value, formatExt(exportFormat()))) : null;
  $("ve-export-dest").value = destPath();
  updateExportNote();
});
$("ve-export-tile").addEventListener("change", persistExportSettings);

$("ve-export-choose-folder").addEventListener("click", async () => {
  const folder = await invoke("pick_export_folder").catch(() => null);
  if (!folder) return;
  // The backend only accepts this folder from the setter call that follows its own picker in the
  // same flow, so it is sent here once rather than via persistExportSettings, which resends the
  // unchanged VE.destDir on every unrelated change and would be refused after the first.
  const failed = await invoke("set_dir", { kind: "videoExport", path: folder }).then(() => null, (e) => e);
  if (String(failed).includes("recording-dir-is-capture-folder")) {
    toast(errMessageLogged(failed, t, "video"));
    return;
  }
  VE.destDir = folder;
  VE.destOverride = null; // the auto filename moves into the new folder
  // A folder picked here beats the suggested folder of an externally opened file.
  VE.originDir = "";
  persistExportSettings();
  updateExportNote();
});

function applyPreset(format, quality, downscale) {
  $("ve-export-format").value = format;
  // Setting the value fires no change event, so the extension fix-up of the format select runs here.
  if (VE.destOverride) VE.destOverride = withExtension(VE.destOverride, formatExt(exportFormat()));
  $("ve-export-quality").value = quality;
  syncExportQuality();
  // These presets are about a smaller file: they only ever shrink, so a
  // source already at or below their height keeps its own size.
  const shrink = downscale && effectiveSize().h && Number(downscale) < effectiveSize().h ? downscale : "";
  applyScalePresetKey(shrink);
  persistExportSettings();
  updateExportNote();
  updateScaleCurrent();
}
// Presets only fill the manual controls; there is no second export path.
$("ve-preset-same").addEventListener("click", () => applyPreset("mp4", "high", ""));
$("ve-preset-small").addEventListener("click", () => applyPreset("mp4", "small", "720"));
$("ve-preset-gif").addEventListener("click", () => applyPreset("gif", "small", "480"));

$("ve-export-start").addEventListener("click", () => startExport(false));
$("ve-export-clip").addEventListener("click", () => startExport(true));
// The Stop button only shows while an export runs (syncExportButton), so a click always means stop.
function stopExport() {
  requestExportCancel();
}
$("ve-export-cancel").addEventListener("click", stopExport);
$("ve-export-saveas").addEventListener("click", async () => {
  const button = $("ve-export-saveas");
  const src = VE.lastExport;
  if (!src || button.disabled) return;
  const gen = VE.loadGen;
  button.disabled = true;
  const moved = await invoke("save_recording_as", { srcPath: src }).catch((err) => {
    const refused = /source-not-(allowed|picked)/.test(String(err));
    toast(refused ? t("veMoveNotAllowed") : errMessageLogged(err, t, "video"));
    return null;
  });
  button.disabled = false;
  // Another recording or a newer export meanwhile: the status line and "Open file" are theirs now.
  if (moved && VE.loadGen === gen && VE.lastExport === src) {
    VE.lastExport = moved;
    $("ve-export-status").textContent = t("veExportDone").replace("{path}", () => moved);
  }
});

// The two actions on the finished export act on the file written last (or moved there by "Save as").
// The backend refuses any path this session's exports did not write; a file gone since is told plainly.
function exportedFileAction(call) {
  if (!VE.lastExport) return;
  call(VE.lastExport).catch((err) => toast(String(err).includes("export-not-found") ? t("veOpenExportGone") : errMessageLogged(err, t, "video")));
}
$("ve-export-open-folder").addEventListener("click", () => exportedFileAction((path) => invoke("reveal_export_output", { path })));
$("ve-export-open-file").addEventListener("click", () => exportedFileAction((path) => invoke("open_export_output", { path })));

export function persistExportSettings() {
  invoke("set_ui_text", { key: "videoExportFormat", value: exportFormat() }).catch(() => {});
  invoke("set_ui_text", { key: "videoExportQuality", value: exportQuality() }).catch(() => {});
  invoke("set_ui_value", { key: "veExportTile", value: $("ve-export-tile").checked ? 1 : 0 }).catch(() => {});
  // A custom free-typed size has no preset to remember; it falls back to "keep original" next session.
  invoke("set_ui_text", { key: "videoExportScale", value: currentScalePresetKey() || "" }).catch(() => {});
  // videoExportDir is not resent here; the choose-folder handler above is the only place VE.destDir changes.
}
