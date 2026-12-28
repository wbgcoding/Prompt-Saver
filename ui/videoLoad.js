// Video editor: loads a recording and keeps its unfinished edit state on disk, so an
// interrupted edit reopens where it was left.
import { confirmDialog } from "./dialog.js";
import { errMessageLogged } from "./errors.js";
import { noteFfmpeg } from "./videoExport.js";
import { $, convertFileSrc, defaultAudio, fmtTime, invoke, t, textsReady, toast, TXT_READY, VE, videoEl } from "./videoCore.js";
import { afterOpsChanged, editsKey, hasEdits, untouched } from "./videoOps.js";
import { fitZoom, layoutTrack, loadStrip, scheduleWaves, setZoom } from "./videoTimeline.js";
import { applyDefaultScale } from "./videoEditPanel.js";
import { syncAudioButtons, updateAudioLabels } from "./videoPanels.js";
import { resetForNewSource } from "./videoEvents.js";
import { addAlignedCameraOverlay, pictureInfo, renderClipList, renderOverlayList, syncOverlayAddButtons } from "./videoOverlays.js";
import { renderRects } from "./videoPreview.js";

// ---------------------------------------------------------------- edit state
//
// Remembers unfinished edits (cuts, overlays) across closing and reopening the same recording.
// Keyed by the source file's (size, mtime) as of the load that produced these ops, so a changed
// file never matches and ops drawn against content that is gone are never restored. Only the
// video editor uses this; the screenshot editor (snipEditor.js) works on an in-memory image and
// has no file-keyed state, though the backend already accepts kind="snip".
let editStateTimer = null;
// Seconds between two autosaves of the unfinished edit state.
const EDIT_STATE_SAVE_SECS = 30;

export function stopEditStateAutosave() {
  if (editStateTimer) { clearInterval(editStateTimer); editStateTimer = null; }
}

export function armEditStateAutosave() {
  stopEditStateAutosave();
  if (!VE.editStateKeepOn) return;
  editStateTimer = setInterval(saveEditStateNow, EDIT_STATE_SAVE_SECS * 1000);
}

// Size and time of a file, or null where there is no usable answer.
async function statSource(path) {
  try {
    const stat = await invoke("stat_file", { path });
    return Array.isArray(stat) && stat.length === 2 ? stat : null;
  } catch (_) {
    return null;
  }
}

// What a draft of the current edits holds.
export const editStateText = () => JSON.stringify({ v: 1, ops: VE.ops.filter((o) => o.tool !== "removal"), audio: VE.audio });

// Answers false when there are edits that could not be stored. The autosave timer tries again on
// its next tick; a close or a source switch has no next tick and must not go on.
export async function saveEditStateNow() {
  // Nothing changed since the last export or load: the remembered row was either
  // just discarded on purpose or is already current, and re-saving would offer
  // exported work back on the next open.
  if (!VE.editStateKeepOn || !VE.src || !VE.dirty) return true;
  // Without the file's size and time a draft has no key to be stored under.
  if (!VE.editStateSize) return !hasEdits();
  if (!hasEdits()) {
    // Back at the loaded state: an earlier tick's row would offer edits again on the next open.
    // A draft the restore question left in place stays until new edits replace it.
    if (!VE.draftKept) await invoke("discard_edit_state", { kind: "video", target: VE.src }).catch(() => {});
    return true;
  }
  try {
    await invoke("save_edit_state", {
      kind: "video",
      target: VE.src,
      size: VE.editStateSize,
      mtime: VE.editStateMtime,
      ops: editStateText(),
    });
    VE.draftKept = false;
    return true;
  } catch (_) {
    return false;
  }
}

// The mux rewrites the recording, and a stored draft is keyed by its size and time: a draft found
// before is stored again under the new ones, whatever the window shows by then.
async function muxMicTrack(path, sidecarPath) {
  const before = await statSource(path);
  const draft = before && await invoke("load_edit_state", { kind: "video", target: path, size: before[0], mtime: before[1] }).catch(() => null);
  await invoke("mux_mic_track", { videoPath: path, sidecarPath });
  const after = draft && await statSource(path);
  if (after) await invoke("save_edit_state", { kind: "video", target: path, size: after[0], mtime: after[1], ops: draft }).catch(() => {});
}

// Without its microphone track the recording would play and export silently incomplete.
function noteMicMux(err) {
  noteFfmpeg(err);
  if (!String(err).includes("ffmpeg-missing")) toast(errMessageLogged(err, t, "video"));
}

// Re-checks every extra video source (a section clip or a video overlay)
// still restored into VE.ops, so a moved or deleted file shows up as missing
// instead of the editor just going on as if it were still there.
async function refreshExtraSourceAvailability(myGen) {
  // Undo brings an earlier version of an operation back, so each version is read too.
  const withEarlier = () => VE.ops.flatMap((op) => {
    const versions = [];
    for (let o = op; o; o = o._prev) versions.push(o);
    return versions;
  });
  const extras = withEarlier().filter((o) => o.tool === "clip" || (o.tool === "overlay" && o.kind === "video"));
  for (const op of extras) {
    try {
      await invoke("stat_file", { path: op.path });
      op.missing = false;
    } catch (_) {
      op.missing = true;
    }
    // A clip or overlay saved before the probe reported its rotation: read it now so a
    // portrait phone clip does not export sideways. A failed probe leaves it unset (no turn)
    // and is tried again on the next open.
    if (!op.missing && op.rotQuarters === undefined) {
      try {
        const probe = await invoke("probe_extra_video_source", { path: op.path });
        if (VE.loadGen === myGen) op.rotQuarters = Number(probe.rotation_quarters) || 0;
      } catch (_) {
        // Stays unset: no turn is applied and the next open probes again.
      }
    }
    if (VE.loadGen !== myGen) return;
  }
  // A picture kept from an earlier session may lack its orientation and movement.
  const unread = withEarlier().filter((o) => o.tool === "overlay" && o.kind === "image"
    && (o.rotQuarters === undefined || o.animated === undefined));
  for (const op of unread) {
    const info = await pictureInfo(op.path);
    if (VE.loadGen !== myGen) return;
    Object.assign(op, info);
  }
  if (!extras.length && !unread.length) return;
  // Length, export note and picture leave out what is missing: all of it is drawn again.
  const dirtyBefore = VE.dirty;
  afterOpsChanged();
  VE.dirty = dirtyBefore;
}

// A stored draft is only trusted as far as the controls could have produced it.
function storedAudio(saved) {
  const audio = defaultAudio();
  for (const kind of ["sys", "mic"]) {
    const { mute, vol } = saved?.[kind] || {};
    const slider = $(`ve-vol-${kind}`);
    if (typeof mute === "boolean") audio[kind].mute = mute;
    if (Number.isFinite(vol) && vol >= Number(slider.min) && vol <= Number(slider.max)) audio[kind].vol = vol;
  }
  return audio;
}

// Called once per loadRecording(), after resetForNewSource() has already put
// VE.ops back to empty: so any ops this finds and applies are entirely the
// restored ones, never mixed with anything from the source file's own probe.
async function checkEditState(path, myGen) {
  VE.editStateSize = 0;
  VE.editStateMtime = 0;
  VE.draftKept = false;
  let stat;
  try {
    stat = await invoke("stat_file", { path });
  } catch (_) {
    return; // no stat, no key to save or restore against this session
  }
  if (VE.loadGen !== myGen) return;
  if (!Array.isArray(stat) || stat.length !== 2) return; // an unreadable stat leaves no key to save or restore against
  const [size, mtime] = stat;
  VE.editStateSize = size;
  VE.editStateMtime = mtime;
  // Recorded above even with the switch off: it can be turned on while the editor is open.
  if (!VE.editStateKeepOn) return;
  let saved;
  try {
    saved = await invoke("load_edit_state", { kind: "video", target: path, size, mtime });
  } catch (_) {
    return;
  }
  if (VE.loadGen !== myGen || !saved) return;
  let parsed;
  try {
    parsed = JSON.parse(saved);
  } catch (_) {
    parsed = null;
  }
  // Rust already filters an unreadable "v" before this ever arrives; this local
  // check costs nothing and keeps this function correct even if that changes.
  if (!parsed || parsed.v !== 1 || !Array.isArray(parsed.ops)) return;
  const audio = storedAudio(parsed.audio);
  const audioDiffers = JSON.stringify(audio) !== JSON.stringify(defaultAudio());
  // An empty list is still an edit where the editor opens with a default operation that was removed.
  if (editsKey(parsed.ops) === editsKey(VE.baseOps) && !audioDiffers) return; // nothing to restore: no prompt
  // The dialog's title, message and buttons are t() calls made once at open time; opening before
  // loadTexts() has landed would freeze raw i18n keys into a modal that never re-renders.
  if (!TXT_READY) await textsReady;
  if (VE.loadGen !== myGen) return;
  const ok = await askRestoreEditState(Math.max(1, parsed.ops.length + (audioDiffers ? 1 : 0)));
  if (VE.loadGen !== myGen) return;
  if (ok === true) {
    // The files its overlays and clips name were allowed by a pick in an earlier session; the
    // backend re-allows exactly those from the stored state before the previews ask for them.
    await invoke("allow_edit_state_files", { kind: "video", target: path, size, mtime }).catch(() => {});
    if (VE.loadGen !== myGen) return;
    VE.ops = parsed.ops;
    VE.floor = 0;
    VE.redo = [];
    VE.audio = audio;
    syncAudioButtons();
    afterOpsChanged();
    // A restored extra source that is no longer where it was gets marked missing rather than
    // silently skipped. Best-effort and never awaited, so the editor opens with a stale badge for
    // a moment instead of waiting on a stat per source.
    refreshExtraSourceAvailability(myGen);
  } else if (ok === "alt") {
    // Only the explicit "start fresh" button drops the saved state. Cancel, Escape and a click on
    // the dimmed background (the dialog opens by itself after the load) leave it for the next
    // open, and a dialog superseded by another source never gets here (the load generation check
    // above returns first).
    invoke("discard_edit_state", { kind: "video", target: path }).catch(() => {});
  } else {
    VE.draftKept = true;
  }
}

function askRestoreEditState(opCount) {
  return confirmDialog({
    title: t("editStateRestoreTitle"),
    message: t("editStateRestoreMsg").replace("{count}", String(opCount)),
    confirmLabel: t("editStateRestoreContinue"),
    altLabel: t("editStateRestoreDiscard"),
    danger: false,
  });
}

export async function loadRecording(path, originDir, overlayPath) {
  if (!path) return;
  // Two "Edit video" clicks in quick succession (another recording before the first finished
  // probing/muxing) must not let the older chain's late result win, so every await below
  // re-checks this generation before touching shared state.
  const myGen = ++VE.loadGen;
  VE.src = path;
  resetForNewSource();
  // The old source's autosave must not write under the new path with the old stamp.
  stopEditStateAutosave();
  VE.editStateSize = 0;
  VE.editStateMtime = 0;
  VE.srcBytes = 0;
  VE.draftKept = false;
  // When this is set, VE.src is a throwaway copy, never the file the user
  // actually opened: destPath() already prefers this folder for the "Save" default,
  // and this note says why the working file's own name looks unfamiliar.
  VE.originDir = originDir || "";
  VE.overlayPath = overlayPath || "";
  // A fresh editor window can get here before loadTexts() has landed, and t() would then answer
  // the raw key, so the note waits for the texts (and drops out if another source replaced this one).
  if (VE.originDir) Promise.resolve(TXT_READY ? null : textsReady).then(() => { if (VE.loadGen === myGen) toast(t("openedCopyNote")); });
  $("ve-file").textContent = path.split(/[\\/]/).pop() || "";
  $("ve-file").title = path;
  $("ve-stage-msg").dataset.i18n = "veLoading";
  $("ve-stage-msg").textContent = t("veLoading");
  $("ve-stage-msg").classList.remove("hidden");
  // The element gets the file only after the probe and, for a recording with a mic
  // sidecar, the mux: the mux replaces the file, which Windows refuses while the element
  // holds it open without delete sharing.
  videoEl.removeAttribute("src");
  videoEl.load();

  let probe = null;
  try {
    probe = await invoke("probe_recording", { path });
  } catch (err) {
    noteFfmpeg(err);
  }
  if (VE.loadGen !== myGen) return;

  // A mic recording arrives as a sidecar WAV next to the mp4; the editor
  // consolidates the two the first time it opens that recording, so from then on
  // there is one file with two audio tracks. Failing here is not fatal; only the
  // mic controls stay off.
  if (probe && probe.mic_sidecar) {
    try {
      await muxMicTrack(path, probe.mic_sidecar);
      if (VE.loadGen !== myGen) return;
      probe = await invoke("probe_recording", { path });
    } catch (err) {
      noteMicMux(err);
    }
  }
  if (VE.loadGen !== myGen) return;
  const stat = await statSource(path);
  if (VE.loadGen !== myGen) return;
  VE.srcBytes = stat ? stat[0] : 0;
  videoEl.src = convertFileSrc(path);
  videoEl.load();

  applyProbe(probe);
  // The key-overlay sidecar, when this recording captured one, fetched once per load like the
  // probe. Failing to read it just leaves the "keys" overlay with nothing to show.
  VE.keySidecar = null;
  if (probe && probe.has_keys_sidecar) {
    let keys = null;
    let chars = null;
    try {
      keys = await invoke("read_key_sidecar", { path });
      chars = await invoke("key_labels");
    } catch {
      keys = null;
    }
    if (VE.loadGen !== myGen) return;
    VE.keySidecar = keys;
    if (chars) VE.keyChars = chars;
  }
  $("ve-stage-msg").classList.add("hidden");
  setZoom(fitZoom());
  // Only a refresh of the panels: a default scale applied by applyProbe leaves the editor clean.
  const dirtyBefore = VE.dirty;
  afterOpsChanged();
  VE.dirty = dirtyBefore;
  loadStrip();
  scheduleWaves();
  await checkEditState(path, myGen);
  if (VE.loadGen !== myGen) return;
  await addAlignedCameraOverlay(VE.overlayPath, myGen);
  if (VE.loadGen === myGen) armEditStateAutosave();
}

// The video tool arrived while unexported edits are open: a full load would drop them, so only
// what the missing tool kept from the editor is fetched now.
export async function reprobeSource() {
  const myGen = VE.loadGen;
  const path = VE.src;
  if (!path) return;
  let probe = null;
  try {
    probe = await invoke("probe_recording", { path });
  } catch (err) {
    noteFfmpeg(err);
  }
  if (VE.loadGen !== myGen) return;
  if (probe && probe.mic_sidecar) {
    const at = VE.playhead;
    videoEl.removeAttribute("src");
    videoEl.load();
    try {
      await muxMicTrack(path, probe.mic_sidecar);
      if (VE.loadGen !== myGen) return;
      probe = await invoke("probe_recording", { path });
    } catch (err) {
      noteMicMux(err);
    }
    if (VE.loadGen !== myGen) return;
    videoEl.src = convertFileSrc(path);
    videoEl.load();
    videoEl.currentTime = at / 1000;
    // The mux rewrote the file, and the draft is keyed by its size and time.
    try {
      const [size, mtime] = await invoke("stat_file", { path });
      if (VE.loadGen !== myGen) return;
      VE.editStateSize = VE.srcBytes = size;
      VE.editStateMtime = mtime;
      await saveEditStateNow();
    } catch (_) { /* the old stamp stays; the next load finds no draft for it */ }
    if (VE.loadGen !== myGen) return;
  }
  if (probe) {
    applyProbe(probe);
    if (probe.has_keys_sidecar) {
      let keys = null;
      try {
        keys = await invoke("read_key_sidecar", { path });
        VE.keyChars = await invoke("key_labels");
      } catch (_) { /* the keys overlay then has nothing to show */ }
      if (VE.loadGen !== myGen) return;
      VE.keySidecar = keys;
    }
    afterOpsChanged();
  }
  loadStrip();
  scheduleWaves();
  if (!probe) return;
  await addAlignedCameraOverlay(VE.overlayPath, myGen);
  if (VE.loadGen === myGen) await refreshExtraSourceAvailability(myGen);
}

// Without a probe the player is the only source of length and size, and it knows them only after
// the panels were drawn: fill in what is missing and draw them again.
export function fillFromPlayer() {
  if (VE.dur && VE.w) return;
  const hadLength = !!VE.dur;
  applyProbe(VE.probe);
  if (!hadLength && VE.dur) setZoom(fitZoom());
  const dirtyBefore = VE.dirty;
  afterOpsChanged();
  VE.dirty = dirtyBefore;
}

export function applyProbe(probe) {
  VE.probe = probe;
  if (probe) {
    VE.dur = Number(probe.duration_ms) || 0;
    VE.fps = Number(probe.fps) > 0 ? Number(probe.fps) : 30;
    VE.w = Number(probe.width) || 0;
    VE.h = Number(probe.height) || 0;
    VE.hasMic = !!probe.has_mic_track;
    VE.hasSys = probe.has_audio !== false;
  }
  // Without ffmpeg the clip still plays, so the element itself supplies what it
  // knows; the frame counter then follows a nominal rate rather than the real one.
  if (!VE.dur && Number.isFinite(videoEl.duration)) VE.dur = Math.round(videoEl.duration * 1000);
  // Without a probe the size stays unknown until the player has read the metadata.
  if (!VE.w) VE.w = videoEl.videoWidth || (probe ? 1920 : 0);
  if (!VE.h) VE.h = videoEl.videoHeight || (probe ? 1080 : 0);

  // Deferred from applySettings(), which ran before VE.w/VE.h were known --
  // consumed once here so the loadedmetadata fallback re-entry never re-applies it.
  if (VE.pendingScaleKey != null && VE.w && VE.h) {
    if (untouched()) applyDefaultScale(VE.pendingScaleKey);
    VE.pendingScaleKey = null;
  }

  $("ve-duration").textContent = fmtTime(VE.dur);
  $("ve-wave-mic").classList.toggle("hidden", !VE.hasMic);
  updateAudioLabels();
  $("ve-crop-w").max = String(VE.w);
  $("ve-crop-h").max = String(VE.h);
  $("ve-crop-w").numFieldRefresh?.();
  $("ve-crop-h").numFieldRefresh?.();
  syncOverlayAddButtons();
  layoutTrack();
  renderRects();
}
