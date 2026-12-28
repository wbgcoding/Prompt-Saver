// Camera recording window. getUserMedia feeds the live preview; once recording starts, the
// same stream goes to the browser's MediaRecorder, which does the encoding.
// Chunks are appended to disk as they arrive (camera_append_chunk), so a long take never
// sits in memory.
//
// getUserMedia only resolves once WebView2's permission prompt is answered, which happens
// in Rust (camera.rs, install_permission_handler). This file waits for
// camera-permission-ready before calling it, so the page cannot ask before the handler
// exists.
import { createVideoEditorOpener, fmtTimeMMSS, takeElapsedMs } from "./floatShared.js";
import { LANGS, fullTexts } from "./i18n.js";
import { attachSelectPicker } from "./selectpop.js";
import { findDevice } from "./deviceMatch.js";

const { invoke } = window.__TAURI__.core;

const openVideoEditor = createVideoEditorOpener(invoke, () => {
  statusText.textContent = t("veOpening");
  statusText.title = t("veOpening");
});
const { listen } = window.__TAURI__.event;
const { getCurrentWebviewWindow } = window.__TAURI__.webviewWindow;
const appWin = getCurrentWebviewWindow();

const preview = document.getElementById("cam-preview");
const noDeviceEl = document.getElementById("cam-no-device");
const micNoteEl = document.getElementById("cam-mic-note");
let noDeviceKey = "cameraNoDevice";
// Which reason the microphone note gives, so a language switch redraws the same one.
let micNoteKey = "cameraMicFailed";
const recBadge = document.getElementById("cam-rec-badge");
const recTimeEl = document.getElementById("cam-rec-time");
const statusDot = document.getElementById("cam-status-dot");
const statusText = document.getElementById("cam-status-text");
const audioSelect = document.getElementById("cam-audio-select");
const audioLabel = document.getElementById("cam-audio-label");
const resSelect = document.getElementById("cam-res-select");
const resLabel = document.getElementById("cam-res-label");
// Themed list popup instead of the native dropdown; a locked select (a take in flight)
// never opens it.
attachSelectPicker(audioSelect);
attachSelectPicker(resSelect);
const folderLabel = document.getElementById("cam-folder-label");
const folderPathEl = document.getElementById("cam-folder-path");
const folderBtn = document.getElementById("cam-folder-btn");
const startBtn = document.getElementById("cam-start-btn");
const pauseBtn = document.getElementById("cam-pause-btn");
const pauseIcon = document.getElementById("cam-pause-icon");
const resumeIcon = document.getElementById("cam-resume-icon");
const stopBtn = document.getElementById("cam-stop-btn");
const closeBtn = document.getElementById("cam-close");

let tx = null; // the text lookup, set once the language has loaded
let stream = null;
let recorder = null;
let recPath = null;
let recExt = "webm";
let paused = false;
let recStartWall = 0;
// When the running pause began (0 when not paused) and the length of the pauses already
// over, so the clock shows recording time only.
let pausedAt = 0;
let pausedTotal = 0;
// The screen recording's pause-aware position when this take's recorder reported it
// started, read live (camera_screen_elapsed_ms): wall-clock stamps would let a
// screen-recording pause between the two starts inflate the overlay placement.
// Holds the pending read (a promise), which onstop awaits.
let recScreenElapsedAtStart = null;
// The same read once it has resolved (null until then), so onstop can mark
// the session finishing without waiting on the read.
let recScreenElapsedValue = null;
let recTimer = 0;
// True from the stop of a take until its finish has run (the last chunks written, the session
// closed, the editor asked). Start, the selects and the preview stay untouched meanwhile, and a
// close asked for in that window waits for it, so the window cannot go away under the finish.
let finishing = false;
// A Start click is being answered and the recorder does not run yet.
let starting = false;
let closeAfterFinish = false;
// Expert-menu settings this window has no control for (device, framerate), read once at
// boot and applied to every getUserMedia call. Resolution has its own select; only its
// starting value comes from settings.
let videoDeviceId = "";
let videoDeviceName = "";
let frameRate = 30;
// The microphone picked last, kept across openings by id and name. An empty id is the
// "no microphone" entry.
let micId = "";
let micName = "";
// Bumped on every refreshPreview(); a getUserMedia that resolves after a newer generation
// started stops its own tracks instead of replacing `stream`, so the ready-event and the
// readiness-query refreshes cannot leak a stream (camera light stays on).
let previewGen = 0;

function t(key) {
  return tx ? tx(key) : key;
}

// Icon, tooltip and accessible name of the pause button follow the state, with
// the same texts the recording bar uses.
function applyPauseState() {
  pauseIcon.classList.toggle("hidden", paused);
  resumeIcon.classList.toggle("hidden", !paused);
  const label = t(paused ? "recBarResume" : "recBarPause");
  pauseBtn.title = label;
  pauseBtn.setAttribute("aria-label", label);
}

let statusState = "idle";
function setStatus(state) {
  // state: "idle" | "recording" | "paused"
  statusDot.classList.toggle("on", state !== "idle");
  statusDot.classList.toggle("paused", state === "paused");
  statusState = state;
  statusText.textContent = state === "idle" ? "" : t("cameraRecording");
  statusText.title = "";
}

function bestMimeType() {
  const candidates = ["video/webm;codecs=vp8,opus", "video/webm;codecs=vp8", "video/webm"];
  for (const c of candidates) {
    if (window.MediaRecorder && MediaRecorder.isTypeSupported && MediaRecorder.isTypeSupported(c)) return c;
  }
  return "video/webm";
}

// Before the first grant the browser lists a microphone without an id, which must not read as
// the "no microphone" entry: it gets a value of its own and asks for any microphone.
const ANY_MIC = "any-mic";

let audioListGen = 0;
async function populateAudioDevices() {
  const gen = ++audioListGen;
  const none = document.createElement("option");
  none.value = "";
  none.textContent = t("cameraAudioNone");
  const opts = [none];
  try {
    const devices = await navigator.mediaDevices.enumerateDevices();
    for (const d of devices) {
      if (d.kind !== "audioinput") continue;
      if (!d.deviceId && opts.some((o) => o.value === ANY_MIC)) continue;
      const opt = document.createElement("option");
      opt.value = d.deviceId || ANY_MIC;
      opt.textContent = d.label || t("cameraAudioSource");
      opts.push(opt);
    }
  } catch {
    // No device enumeration permission yet: the "no microphone" option
    // alone still lets the camera be used silently.
  }
  if (gen !== audioListGen) return; // a newer call rebuilds the list
  audioSelect.innerHTML = "";
  for (const o of opts) audioSelect.appendChild(o);
  const named = opts.slice(1).filter((o) => o.value !== ANY_MIC);
  if (!micId) audioSelect.value = "";
  // Not granted yet: the remembered microphone is found by name once the names are readable.
  else if (!named.length) audioSelect.value = opts[1]?.value ?? "";
  else if (micId === ANY_MIC) {
    // The ids are readable now: show the microphone the preview is already using.
    const used = usedMicId();
    keepMic(named.find((o) => o.value === used) || named[0]);
    audioSelect.value = micId;
  } else {
    const found = findDevice(named.map((o) => ({ id: o.value, name: o.textContent })), micId, micName);
    // Unplugged: the default stands in, the choice itself stays for when it is back.
    audioSelect.value = found ? found.id : named[0].value;
    // A match only without the Windows number may be a twin: it stands in, the choice stays.
    if (found && (found.id === micId) !== (found.name === micName)) keepMic(named.find((o) => o.value === found.id));
  }
}

const usedMicId = () => stream?.getAudioTracks?.()[0]?.getSettings?.().deviceId;

// Remembers a microphone entry for the next opening.
function keepMic(opt) {
  micId = opt?.value || "";
  micName = micId && micId !== ANY_MIC ? opt.textContent : "";
  if (micId === ANY_MIC) return; // its real id follows with the grant
  invoke("set_ui_text", { key: "cameraMicName", value: micName })
    .then(() => invoke("set_ui_text", { key: "cameraMic", value: micId }))
    .catch(() => {});
}

// The main window cannot read device ids without a grant of its own, so the settings get the
// camera list from here.
async function shareCameraDevices() {
  try {
    const cameras = (await navigator.mediaDevices.enumerateDevices())
      .filter((d) => d.kind === "videoinput" && d.deviceId)
      .map((d) => ({ id: d.deviceId, name: d.label }));
    if (cameras.length) await window.__TAURI__.event.emit?.("camera-devices", cameras);
  } catch {
    // The settings keep their last list.
  }
}

// The saved camera under a new id (another port, a reinstalled driver): found by its name.
async function findMovedCamera() {
  const cameras = (await navigator.mediaDevices.enumerateDevices().catch(() => []))
    .filter((d) => d.kind === "videoinput" && d.deviceId)
    .map((d) => ({ id: d.deviceId, name: d.label }));
  const found = findDevice(cameras, videoDeviceId, videoDeviceName);
  if (!found || found.id === videoDeviceId) return false;
  videoDeviceId = found.id;
  return true;
}

function stopStream() {
  if (stream) {
    for (const track of stream.getTracks()) track.stop();
    stream = null;
  }
}

// Re-requests getUserMedia with the current resolution/audio picks, on load and on control
// changes; never during a take, because swapping the stream under an active MediaRecorder
// corrupts the file.
async function refreshPreview() {
  // No camera request before the permission handler and the saved settings are known.
  if (!permissionReady || !settingsReady) return;
  if (recorder && recorder.state !== "inactive") return;
  // The finish of a take owns the controls (its last step calls this again), and a window that
  // is about to close needs no stream.
  if (starting || finishing || closeAfterFinish) return;
  const gen = ++previewGen;
  stopStream();
  const height = Number(resSelect.value) || 720;
  const width = Math.round((height * 16) / 9);
  const audioDeviceId = audioSelect.value;
  const constraintsFor = (withDevice) => ({
    video: {
      width: { ideal: width },
      height: { ideal: height },
      frameRate: { ideal: frameRate },
      ...(withDevice && videoDeviceId ? { deviceId: { exact: videoDeviceId } } : {}),
    },
    audio: audioDeviceId === ANY_MIC || (audioDeviceId && { deviceId: { exact: audioDeviceId } }) || false,
  });
  const isMissing = (err) => !!err && (err.name === "NotFoundError" || err.name === "OverconstrainedError");
  let micFailed = false;
  // A microphone that will not open (held by another program, blocked in Windows) must not take
  // the camera down with it: the take then runs without sound.
  const open = async (withDevice) => {
    const constraints = constraintsFor(withDevice);
    try {
      return await navigator.mediaDevices.getUserMedia(constraints);
    } catch (err) {
      if (!constraints.audio || isMissing(err) || gen !== previewGen) throw err;
      const silent = await navigator.mediaDevices.getUserMedia({ ...constraints, audio: false });
      micFailed = true;
      return silent;
    }
  };
  try {
    let newStream;
    try {
      newStream = await open(true);
    } catch (err) {
      // A saved camera that was unplugged must not switch the window off: retry once with
      // the default camera, only for the two errors a missing device produces.
      if (!isMissing(err) || gen !== previewGen) throw err;
      if (audioDeviceId && audioDeviceId !== ANY_MIC) {
        // The microphone may be what is missing: read the list again before anything is dropped.
        await populateAudioDevices();
        if (gen !== previewGen) return;
        if (audioSelect.value !== audioDeviceId) return refreshPreview();
      }
      if (!videoDeviceId) throw err;
      newStream = await open(false);
      if (gen === previewGen && (await findMovedCamera())) {
        for (const track of newStream.getTracks()) track.stop();
        return gen === previewGen ? refreshPreview() : undefined;
      }
    }
    if (gen !== previewGen) {
      // A newer refreshPreview() or a stop already won; a late stale stream must not take
      // over the camera light.
      for (const track of newStream.getTracks()) track.stop();
      return;
    }
    stream = newStream;
    preview.srcObject = stream;
    noDeviceEl.classList.add("hidden");
    micNoteKey = "cameraMicFailed";
    micNoteEl.textContent = t(micNoteKey);
    micNoteEl.classList.toggle("hidden", !micFailed);
    startBtn.disabled = false;
    shareCameraDevices();
    // Access was just granted, so ids and names are readable now. A remembered microphone
    // opened as "any" may be another one than the default the preview got.
    await populateAudioDevices();
    if (gen !== previewGen || audioDeviceId !== ANY_MIC || !audioSelect.value) return;
    if (audioSelect.value !== ANY_MIC && (usedMicId() || micFailed) && audioSelect.value !== usedMicId()) refreshPreview();
  } catch (err) {
    if (gen !== previewGen) return;
    preview.srcObject = null;
    micNoteEl.classList.add("hidden");
    showNoCamera(cameraErrorKey(err));
  }
}

function cameraErrorKey(err) {
  if (err?.name === "NotReadableError" || err?.name === "AbortError") return "cameraBusy";
  if (err?.name === "NotAllowedError" || err?.name === "SecurityError") return "cameraBlocked";
  return "cameraNoDevice";
}

// The key is kept so that a language switch redraws the same reason.
function showNoCamera(key) {
  noDeviceKey = key;
  noDeviceEl.textContent = t(key);
  noDeviceEl.classList.remove("hidden");
  startBtn.disabled = true;
}

// Chunks go up as a base64 string (about a third bigger than raw) instead of a JSON number
// array (three to four times bigger), over an IPC channel that pays per call and per
// serialization.
function bufToBase64(buf) {
  const bytes = new Uint8Array(buf);
  let binary = "";
  const chunkSize = 0x8000; // String.fromCharCode's own argument-count limit
  for (let i = 0; i < bytes.length; i += chunkSize) {
    binary += String.fromCharCode.apply(null, bytes.subarray(i, i + chunkSize));
  }
  return btoa(binary);
}

// Every in-flight camera_append_chunk of the CURRENT take: onstop awaits all of them before
// camera_finish_recording, or the last chunk (mid-flight when the final dataavailable
// fires) loses the race against finish's session.take() and the recording misses its last
// second.
let pendingAppends = [];
// Each chunk's append starts only after the previous one finished: the backend
// command is async, so two calls in flight at once could write out of order.
let appendChain = Promise.resolve();
// True once any append of the current take was rejected (disk full, denied
// write, IPC failure). The drain in onstop still waits for every in-flight
// append, then refuses to present a take with a hole in it as a good one.
let appendFailed = false;
// The in-flight release of the session started by the FIRST failed append
// (see ondataavailable): onstop awaits it, never issues a second one.
let abandonCall = null;

// Why the current take ended without the user asking (camera gone, recorder failed); said
// once the take is saved.
let lostNote = "";

// A device that goes away ends its track and the recorder says nothing: a lost camera would
// leave a frozen take, a lost microphone a silent one.
function onTrackLost(kind) {
  // A recorder that stopped by itself is no longer recording when this arrives.
  if (!recPath && !finishing) return;
  if (kind === "video") {
    lostNote = t("camCameraLost");
    stopRecording();
  } else {
    // The take goes on without sound, so this is said again once it is saved.
    lostNote = lostNote || t("recBarMicLost");
    micNoteKey = "recBarMicLost";
    micNoteEl.textContent = t(micNoteKey);
    micNoteEl.classList.remove("hidden");
  }
}

// The way back from a start that reserved the take in the backend (file + session) and then
// failed in the recorder: releases the reservation through the discard command and returns
// the window to idle.
async function rollbackFailedStart() {
  const path = recPath;
  if (recorder) {
    recorder.ondataavailable = null;
    recorder.onstart = null;
    recorder.onstop = null;
  }
  recorder = null;
  starting = false;
  recPath = null;
  pendingAppends = [];
  appendChain = Promise.resolve();
  recScreenElapsedAtStart = null;
  recScreenElapsedValue = null;
  paused = false;
  clearInterval(recTimer);
  recBadge.classList.add("hidden");
  setStatus("idle");
  startBtn.classList.remove("hidden");
  pauseBtn.classList.add("hidden");
  stopBtn.classList.add("hidden");
  audioSelect.disabled = false;
  resSelect.disabled = false;
  if (path) await invoke("camera_discard_recording", { path }).catch(() => {});
  startBtn.disabled = !stream;
}

async function startRecording() {
  if (!stream) return;
  // Guards against a second click while the first still awaits camera_begin_recording or
  // the elapsed-time read: a second call would replace the session mid-flight.
  if (startBtn.disabled) return;
  startBtn.disabled = true;
  // The take is bound to the running preview: nothing may replace that from here on.
  starting = true;
  audioSelect.disabled = true;
  resSelect.disabled = true;
  const mimeType = bestMimeType();
  recExt = mimeType.includes("mp4") ? "mp4" : "webm";
  let begin;
  try {
    begin = await invoke("camera_begin_recording", { ext: recExt });
  } catch (err) {
    starting = false;
    audioSelect.disabled = false;
    resSelect.disabled = false;
    startBtn.disabled = false;
    await showCameraError(err);
    return;
  }
  recPath = begin.path;
  // Provisional until the recorder's start event stamps the real value.
  recStartWall = Date.now();
  pausedAt = 0;
  pausedTotal = 0;
  recScreenElapsedAtStart = null;
  pendingAppends = [];
  appendChain = Promise.resolve();
  appendFailed = false;
  abandonCall = null;
  recScreenElapsedValue = null;
  lostNote = "";
  try {
    recorder = new MediaRecorder(stream, { mimeType });
  } catch (err) {
    await rollbackFailedStart();
    await showCameraError(err);
    return;
  }
  for (const track of stream.getTracks()) track.onended = () => onTrackLost(track.kind);
  recorder.onerror = () => {
    lostNote = lostNote || t("camRecStopped");
    stopRecording();
  };
  recorder.ondataavailable = (e) => {
    if (!e.data || e.data.size === 0 || !recPath) return;
    const path = recPath;
    const append = appendChain
      .then(() => e.data.arrayBuffer())
      .then((buf) => invoke("camera_append_chunk", { path, bytesB64: bufToBase64(buf) }))
      .catch((err) => {
        console.error("camera chunk lost", err);
        if (appendFailed) return;
        appendFailed = true;
        // The take now has a hole in it. Release the session at once, before
        // anything can finish it or a closing window can write its sidecar;
        // the partial file itself is kept (see camera_abandon_recording).
        abandonCall = invoke("camera_abandon_recording", { path }).catch(() => {});
        // Nothing further can be saved: stop now, so the window says so instead of
        // showing a running recording until the next press of Stop.
        stopRecording();
      });
    pendingAppends.push(append);
    appendChain = append;
  };
  // Stamped when the recorder reports it is running, not at the Start click, the backend
  // reservation or finish time: this is the only moment that matters for alignment (begin
  // can sit open with the preview idle; the screen recording may have paused or stopped by
  // finish).
  recorder.onstart = () => {
    recStartWall = Date.now();
    pausedAt = 0;
    pausedTotal = 0;
    // Offered only from here: a pause before this moment would be wiped by the reset above.
    pauseBtn.classList.remove("hidden");
    recScreenElapsedAtStart = invoke("camera_screen_elapsed_ms")
      .catch(() => null)
      .then((v) => {
        recScreenElapsedValue = v;
        return v;
      });
  };
  recorder.onstop = async () => {
    finishing = true;
    clearInterval(recTimer);
    recBadge.classList.add("hidden");
    setStatus("idle");
    // Start and the two selects stay disabled until the whole finish has run: a new take
    // while the old one uploads its last chunks would fight it over the one session.
    startBtn.classList.remove("hidden");
    pauseBtn.classList.add("hidden");
    stopBtn.classList.add("hidden");
    const path = recPath;
    const startedAtMs = recStartWall;
    recPath = null;
    const idleControls = (keepOpen = false) => {
      audioSelect.disabled = false;
      resSelect.disabled = false;
      finishing = false;
      // A close asked for during the finish happens now that the take is saved, unless a message
      // about the take is waiting: then the window stays until the next close press.
      if (closeAfterFinish && keepOpen) closeAfterFinish = false;
      else if (closeAfterFinish) {
        stopStream();
        appWin.close();
      }
    };
    if (!path) {
      idleControls();
      startBtn.disabled = !stream;
      return;
    }
    // Marks the session finishing before any slow wait: Alt+F4, taskbar close or app quit
    // in that window must finish this take, not delete it as an abandoned recording (see
    // camera::CamSession::finishing). A take whose chunk write already failed is not
    // marked: it was released and must never get a sidecar.
    let screenElapsedMs = recScreenElapsedValue;
    const elapsedRead = recScreenElapsedAtStart;
    recScreenElapsedAtStart = null;
    if (!appendFailed) {
      await invoke("camera_mark_finishing", { path, camStartMs: startedAtMs, screenElapsedMs }).catch(() => {});
    }
    // The elapsed read normally resolved long ago; a stop right after the
    // start event can beat it, and the mark is then refreshed with the value.
    // A recorder that never reached its start event has nothing to align.
    const lateElapsed = await (elapsedRead || Promise.resolve(null));
    if (lateElapsed !== screenElapsedMs) {
      screenElapsedMs = lateElapsed;
      if (!appendFailed) {
        await invoke("camera_mark_finishing", { path, camStartMs: startedAtMs, screenElapsedMs }).catch(() => {});
      }
    }
    await Promise.allSettled(pendingAppends);
    pendingAppends = [];
    if (appendFailed) {
      // A chunk never reached the disk, so the file is truncated or has
      // holes in it. The session was already released (without deleting
      // anything, the partial file may be the only copy); skip the editor
      // and say where the file is.
      appendFailed = false;
      await abandonCall;
      abandonCall = null;
      const text = t("camChunkWriteFailed").replace("{path}", () => path);
      statusText.textContent = text;
      statusText.title = text;
      idleControls(true);
      refreshPreview();
      return;
    }
    let finishError = null;
    let keptNotice = "";
    try {
      const finished = await invoke("camera_finish_recording", { path, camStartMs: startedAtMs, screenElapsedMs });
      // A companion screen recording that already stopped opens as the primary source with
      // this camera take as an aligned overlay when one is ready; otherwise the camera file
      // opens on its own. The overlay alignment lives in its sidecar (written above), not
      // in open_video_editor's arguments.
      const opened = finished && finished.companion_path
        ? await openVideoEditor({ srcPath: finished.companion_path, overlayPath: path })
        : await openVideoEditor({ srcPath: path });
      // An editor that is open with unsaved work refuses the new source: the take is saved but
      // nothing shows it, so the status strip says where it is.
      if (opened === false) keptNotice = t("camTakeKept").replace("{path}", () => path);
    } catch (err) {
      // A failed finish leaves the raw file in place, still playable.
      finishError = err;
    }
    const notice = [lostNote, keptNotice].filter(Boolean).join(" ");
    idleControls(!!(finishError || notice));
    refreshPreview();
    if (finishError) await showCameraError(finishError);
    else if (notice) {
      statusText.textContent = notice;
      statusText.title = notice;
    }
    // A slow hand-off left "opening the editor" in the strip; the editor has answered now.
    else setStatus("idle");
  };
  try {
    recorder.start(1000);
  } catch (err) {
    await rollbackFailedStart();
    await showCameraError(err);
    return;
  }
  starting = false;
  paused = false;
  applyPauseState();
  setStatus("recording");
  recTimeEl.textContent = fmtTimeMMSS(0);
  recBadge.classList.remove("hidden");
  startBtn.classList.add("hidden");
  stopBtn.classList.remove("hidden");
  audioSelect.disabled = true;
  resSelect.disabled = true;
  recTimer = setInterval(() => {
    if (paused) return;
    recTimeEl.textContent = fmtTimeMMSS(takeElapsedMs(Date.now(), recStartWall, pausedAt, pausedTotal));
  }, 250);
}

// A failed start, finish or editor hand-off says so in the status strip, in the same
// mapped wording every other window shows for a backend error.
async function showCameraError(err) {
  const { errMessageLogged } = await import("./errors.js");
  const text = errMessageLogged(err, t, "camera");
  statusText.textContent = text;
  statusText.title = text;
}

function stopRecording() {
  if (recorder && recorder.state !== "inactive") {
    // Set before the recorder's stop event arrives (it fires after the last chunk), so a close
    // pressed in between already waits for the finish.
    finishing = true;
    recorder.stop();
  }
}

startBtn.addEventListener("click", startRecording);
pauseBtn.addEventListener("click", () => {
  if (pauseBtn.classList.contains("hidden")) return; // the Space key before the recorder has started
  // Stopped, the stop event still to come.
  if (!recorder || recorder.state === "inactive") return;
  if (paused) {
    recorder.resume();
    paused = false;
    pausedTotal += Date.now() - pausedAt;
    pausedAt = 0;
  } else {
    recorder.pause();
    paused = true;
    pausedAt = Date.now();
  }
  applyPauseState();
  setStatus(paused ? "paused" : "recording");
});
stopBtn.addEventListener("click", stopRecording);
audioSelect.addEventListener("change", () => {
  keepMic(audioSelect.selectedOptions?.[0] || [...audioSelect.options].find((o) => o.value === audioSelect.value));
  return refreshPreview();
});
resSelect.addEventListener("change", refreshPreview);
// The path is also the tooltip, so a long path the row cuts short can be read in full.
function showFolder(dir) {
  folderPathEl.textContent = dir;
  folderPathEl.title = dir;
}
folderBtn.addEventListener("click", async () => {
  const dir = await invoke("pick_folder", { purpose: "recording" }).catch(() => null);
  if (dir) {
    // The path is shown only once it is saved: a refused folder must not look like the next
    // take's target.
    try {
      await invoke("set_dir", { kind: "recording", path: dir });
    } catch (err) {
      await showCameraError(err);
      return;
    }
    showFolder(dir);
  }
});
// The folder can be changed in the settings while this window is open. Only the label follows:
// a running take keeps its devices and format.
listen("settings-changed", () => {
  Promise.all([invoke("get_settings"), invoke("default_recording_dir").catch(() => "")])
    .then(([s, defaultDir]) => showFolder(s.ui_texts?.recordingDir || defaultDir || ""))
    .catch(() => {});
});
closeBtn.addEventListener("click", async () => {
  // A running take is stopped and kept, like Escape; a second press closes the window.
  if (isRecording()) { stopBtn.click(); return; }
  // The stop is on its way (the recorder reports it after the last chunk): the window closes
  // once the finish has saved the take. Camera and microphone go off now: the finish may wait
  // for a question in the video editor.
  if (finishing) { closeAfterFinish = true; stopStream(); return; }
  stopStream();
  appWin.close();
});

// Keys act once the window has focus. Escape stops a running take (the file
// is kept) and only closes the window when nothing is recording; Space
// pauses or resumes a running take and otherwise keeps its native job on
// the focused control. Both go through the buttons, like a click.
const isRecording = () => !!recorder && recorder.state !== "inactive";
document.addEventListener("keydown", (e) => {
  if (e.repeat) return;
  const tag = e.target && e.target.tagName;
  if (tag === "SELECT" || tag === "INPUT") return;
  if (e.key === "Escape") {
    e.preventDefault();
    if (isRecording()) stopBtn.click(); else closeBtn.click();
  } else if (e.code === "Space" && isRecording()) {
    e.preventDefault();
    pauseBtn.click();
  }
});
// A focused button would also fire its own click when Space is released,
// which would undo the pause the key press just did.
document.addEventListener("keyup", (e) => {
  const tag = e.target && e.target.tagName;
  if (e.code === "Space" && isRecording() && tag !== "SELECT" && tag !== "INPUT") e.preventDefault();
});

// The window has no OS titlebar; the status strip carries data-tauri-drag-region="deep"
// in camera.html, which is the only drag mechanism here.

// The permission event and the saved settings (camera, frame rate, resolution)
// arrive in either order; the first preview waits for both, so it never opens the
// default camera at the default size and then stays there.
let permissionReady = false;
let settingsReady = false;
function startPreviewWhenReady() {
  if (!permissionReady || !settingsReady) return;
  refreshPreview();
  populateAudioDevices();
}
function markPermissionReady() {
  permissionReady = true; // a repeated grant re-runs the start
  startPreviewWhenReady();
}
// The event is a one-shot and can have fired before this listener existed, so the answer is
// also asked for once the listener is in place. No timer stands in for a missing handler:
// without the answer the page does not touch the camera.
listen("camera-permission-ready", markPermissionReady)
  .then(() => invoke("camera_permission_ready"))
  .then((ready) => { if (ready && !permissionReady) markPermissionReady(); })
  .catch(() => {});

// The backend could not attach its permission answer: getUserMedia would hang unanswered, so
// the page says there is no usable camera instead of leaving an empty preview. The event is a
// one-shot, so the flag is asked for too (same as the ready answer above).
function markPermissionFailed() {
  preview.srcObject = null;
  showNoCamera("cameraNoDevice");
  audioSelect.disabled = true;
  resSelect.disabled = true;
}
listen("camera-permission-failed", markPermissionFailed)
  .then(() => invoke("camera_permission_failed"))
  .then((failed) => { if (failed) markPermissionFailed(); })
  .catch(() => {});

// A headset plugged in or out while the window is open: the microphone list follows, and the
// preview restarts when the picked microphone vanished or the stream died with its device.
// refreshPreview() itself does nothing during a take.
async function onMediaDevicesChanged() {
  if (!permissionReady || !settingsReady) return;
  // A take keeps its devices; its finish reads the list again.
  if (recorder && recorder.state !== "inactive") return;
  const before = audioSelect.value;
  await populateAudioDevices();
  // With a microphone picked, an unplugged camera ends the video track while the stream stays active.
  if (audioSelect.value !== before || !stream || !stream.active || stream.getVideoTracks()[0]?.readyState !== "live") refreshPreview();
}
navigator.mediaDevices?.addEventListener?.("devicechange", onMediaDevicesChanged);

import("./floattheme.js").then(({ applyFloatTheme }) => {
  // A theme pushed while the read is under way is newer than its answer.
  let themePushed = false;
  listen("theme-changed", (e) => { themePushed = true; applyFloatTheme(e.payload?.theme, e.payload?.vars); });
  Promise.all([invoke("current_theme"), invoke("theme_vars")])
    .then(([theme, vars]) => { if (!themePushed) applyFloatTheme(theme, vars); })
    .catch(() => {});
});
// Only the newest run sets the language: a slower one must not land after a later switch.
let textsSeq = 0;
const bootSeq = ++textsSeq;
Promise.all([invoke("get_settings"), import("./floatShared.js"), invoke("default_recording_dir").catch(() => "")])
  .then(async ([s, { resolveLang }, defaultDir]) => {
    const lang = resolveLang(s.language, LANGS);
    const texts = await fullTexts(lang);
    if (bootSeq === textsSeq) {
      document.documentElement.lang = lang;
      tx = texts.tx;
      applyTexts();
    }
    showFolder(s.ui_texts?.recordingDir || defaultDir || "");
    videoDeviceId = s.ui_texts?.cameraDevice || "";
    videoDeviceName = s.ui_texts?.cameraDeviceName || "";
    micId = s.ui_texts?.cameraMic || "";
    micName = s.ui_texts?.cameraMicName || "";
    frameRate = Number(s.ui_values?.cameraFramerate) || 30;
    const savedRes = s.ui_texts?.cameraResolution;
    if (savedRes && resSelect.querySelector(`option[value="${savedRes}"]`)) resSelect.value = savedRes;
    await populateAudioDevices();
  })
  .catch(() => {})
  .finally(() => { settingsReady = true; startPreviewWhenReady(); });

// The window is exactly as tall as its content: the preview keeps a 16:9 shape, so the height
// follows the width and nothing is left blank under the buttons. Runs at load, after every
// text change and when the window is resized (a drag on the edge snaps back to the fit).
let fitFrame = 0;
function fitWindowHeight() {
  cancelAnimationFrame(fitFrame);
  fitFrame = requestAnimationFrame(() => {
    const last = document.querySelector(".cam-transport");
    const LogicalSize = window.__TAURI__.dpi && window.__TAURI__.dpi.LogicalSize;
    if (!last || !LogicalSize || typeof appWin.setSize !== "function") return;
    const h = Math.ceil(last.getBoundingClientRect().bottom);
    if (!(h > 0) || Math.abs(h - window.innerHeight) < 2) return;
    Promise.resolve(appWin.setSize(new LogicalSize(window.innerWidth, h))).catch(() => {});
  });
}
window.addEventListener("resize", fitWindowHeight);

// Every text this window shows, drawn again from the current language. The window
// stays open while the language can be switched in the main window, so this runs
// at load and on every language-changed.
function applyTexts() {
  audioLabel.textContent = t("cameraAudioSource");
  resLabel.textContent = t("cameraResolution");
  folderLabel.textContent = t("valRecordingDir");
  startBtn.textContent = t("cameraStart");
  for (const el of document.querySelectorAll("[data-i18n-title]")) {
    const text = t(el.getAttribute("data-i18n-title"));
    el.title = text;
    el.setAttribute("aria-label", text);
  }
  for (const el of document.querySelectorAll("[data-i18n-aria]")) {
    el.setAttribute("aria-label", t(el.getAttribute("data-i18n-aria")));
  }
  applyPauseState();
  // An idle strip may hold a notice (take kept, write failed, error); redrawing it would erase it.
  if (statusState !== "idle") setStatus(statusState);
  const silent = audioSelect.options[0];
  if (silent && silent.value === "") silent.textContent = t("cameraAudioNone");
  if (!noDeviceEl.classList.contains("hidden")) noDeviceEl.textContent = t(noDeviceKey);
  micNoteEl.textContent = t(micNoteKey);
  fitWindowHeight();
}
listen("language-changed", () => {
  const seq = ++textsSeq;
  Promise.all([invoke("get_settings"), import("./floatShared.js")])
    .then(async ([s, { resolveLang }]) => {
      const lang = resolveLang(s.language, LANGS);
      const texts = await fullTexts(lang);
      if (seq !== textsSeq) return;
      document.documentElement.lang = lang;
      tx = texts.tx;
      applyTexts();
    })
    .catch(() => {});
});
