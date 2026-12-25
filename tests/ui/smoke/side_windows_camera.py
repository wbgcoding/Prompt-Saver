"""Side-window probes for the camera window: the no-camera run, the folder lookup failure and the recording paths."""


# Stubs getUserMedia to reject deterministically -- this host's own headless
# Chrome actually resolves a stream (a virtual device the CI image ships),
# so the "no camera" acceptance check has to force the rejection itself
# rather than lean on real hardware absence, which a stub is the documented
# way to do. This inline script runs synchronously during parsing, BEFORE
# camera.js's own module script (deferred by the HTML spec like every
# type="module" tag), so the override is in place before camera.js ever
# calls getUserMedia.
CAMERA_STUB = """
<script>
if (!navigator.mediaDevices) { navigator.mediaDevices = {}; }
navigator.mediaDevices.getUserMedia = () => Promise.reject(new DOMException('no camera', 'NotFoundError'));
navigator.mediaDevices.enumerateDevices = () => Promise.resolve([]);
</script>
"""


# The window opening at all and the message replacing the preview instead of
# a crash is the whole test -- CAMERA_STUB above forces the one path a real
# device-less machine would also take.
CAMERA_PROBE = """
<script>
(async () => {
  const errs = [];
  const sleep = (ms) => new Promise(r => setTimeout(r, ms));
  const until = async (fn, tries) => {
    for (let i = 0; i < (tries || 60) && !fn(); i++) await sleep(50);
    return fn();
  };
  try {
    const noDeviceEl = document.getElementById('cam-no-device');
    const startBtn = document.getElementById('cam-start-btn');
    // The page opens the camera only once the backend says the permission is given.
    await until(() => startBtn.textContent.trim());
    window.__FIRE__('camera-permission-ready', null);
    const ok = await until(() => !noDeviceEl.classList.contains('hidden'));
    if (!ok) errs.push('no-camera message never appeared for a device-less getUserMedia rejection');
    else if (!noDeviceEl.textContent.trim()) errs.push('no-camera message element is empty');
    if (!startBtn.disabled) errs.push('start button stayed enabled with no camera available');
    // The window itself must still be a normal, usable window around the
    // message -- the titlebar, close button and the three control rows.
    if (!document.getElementById('cam-close')) errs.push('close button is missing');
    if (!document.getElementById('cam-audio-select')) errs.push('audio source control is missing');
    if (!document.getElementById('cam-res-select')) errs.push('resolution control is missing');
    if (!document.getElementById('cam-folder-path')) errs.push('target folder control is missing');
    // 508: cam-res-select carries real options regardless of device
    // availability; audit its themed look across every built-in theme.
    {
      const priorTheme = document.documentElement.getAttribute('data-theme');
      const BUILTIN_THEMES = ['light', 'dark', 'programmer', 'neon', 'cyberpunk', 'ocean'];
      const swatch = document.createElement('div');
      swatch.style.cssText = 'position:absolute;left:-9999px;top:-9999px;background-color:var(--surface)';
      document.body.appendChild(swatch);
      const resSel = document.getElementById('cam-res-select');
      for (const theme of BUILTIN_THEMES) {
        document.documentElement.setAttribute('data-theme', theme);
        if (resSel) {
          const cs = getComputedStyle(resSel);
          if (parseFloat(cs.borderTopWidth) <= 0) errs.push('508: cam-res-select has no border in theme ' + theme);
          if (cs.backgroundColor === 'rgba(0, 0, 0, 0)' || cs.backgroundColor === 'transparent') {
            errs.push('508: cam-res-select has a transparent background in theme ' + theme);
          }
          const surfaceRgb = getComputedStyle(swatch).backgroundColor;
          // A selected option shows the accent colour (option:checked); pick
          // an unselected one to check the plain surface colour instead.
          const unselected = [...resSel.options].find((o) => !o.selected);
          if (unselected) {
            const optBg = getComputedStyle(unselected).backgroundColor;
            if (optBg !== surfaceRgb) {
              errs.push('508: cam-res-select option background is ' + optBg + ', expected ' + surfaceRgb + ' in theme ' + theme);
            }
          }
        }
      }
      swatch.remove();
      if (priorTheme) document.documentElement.setAttribute('data-theme', priorTheme);
      else document.documentElement.removeAttribute('data-theme');
    }
    // 942-dg: the folder row shows the path (also as its title) and the folder
    // button is an icon with an accessible name.
    {
      const pathEl = document.getElementById('cam-folder-path');
      const folderBtn = document.getElementById('cam-folder-btn');
      await until(() => pathEl.textContent.trim() !== '' && folderBtn.getAttribute('aria-label'));
      if (pathEl.textContent !== 'C:/fake/Videos/Recordings') errs.push('942-dg: the folder path reads "' + pathEl.textContent + '"');
      if (pathEl.title !== pathEl.textContent) errs.push('942-dg: the folder path has no matching title');
      if (!(folderBtn.getAttribute('aria-label') || '').trim()) errs.push('942-dg: the folder button has no accessible name');
      if (!folderBtn.querySelector('svg')) errs.push('942-dg: the folder button has no icon');
    }
    errs.push(...(window.__SMOKE_ERRORS__ || []));
  } catch (e) { errs.push('probe: ' + e.message); }
  const pre = document.createElement('pre');
  pre.id = 'SMOKE';
  pre.textContent = JSON.stringify(errs);
  document.body.appendChild(pre);
})();
</script>
"""


# Second boot of the camera window: the default recording folder lookup fails
# (the stub reads window.__CAM_DIR_FAIL__) while a resolution is saved. The
# other saved settings must still load.
CAMERA_DIRFAIL_STUB = """
<script>
window.__CAM_DIR_FAIL__ = true;
const dirFailInvoke = window.__TAURI__.core.invoke;
window.__TAURI__.core.invoke = async (cmd, args) => {
  const r = await dirFailInvoke(cmd, args);
  if (cmd === "get_settings") r.ui_texts = Object.assign({}, r.ui_texts, { cameraResolution: "1080" });
  return r;
};
</script>
"""


CAMERA_DIRFAIL_PROBE = """
<script>
(async () => {
  const errs = [];
  const sleep = (ms) => new Promise(r => setTimeout(r, ms));
  try {
    const res = document.getElementById('cam-res-select');
    for (let i = 0; i < 60 && res.value !== '1080'; i++) await sleep(50);
    // 942-dg-b: a failing default folder lookup no longer drops the other settings.
    if (res.value !== '1080') errs.push('942-dg: the saved resolution was lost when the default folder lookup failed (' + res.value + ')');
  } catch (e) { errs.push('probe: ' + e.message); }
  errs.push(...(window.__SMOKE_ERRORS__ || []));
  const pre = document.createElement('pre');
  pre.id = 'SMOKE';
  pre.textContent = JSON.stringify(errs);
  document.body.appendChild(pre);
})();
</script>
"""


# The recording paths of the camera window: a resolving fake stream, a fake
# MediaRecorder and a scripted backend (every camera_* command is answered
# here and logged in __CAM.calls), so start failures, chunk-write failures and
# the device retry can be driven deterministically. Runs against its own copy
# of camera.html (camera_rec.html) so the plain no-camera run above stays
# untouched.
CAMERA_REC_STUB = """
<script type="module" src="i18n.js"></script>
<script type="module" src="i18n/en.js"></script>
<script type="module" src="floatShared.js"></script>
<script>
window.__CAM = { gum: [], calls: [], order: [], gumFail: null, ctorThrow: false, startThrow: false,
  n: 0, appendFail: function () { return false; }, elapsedDelay: 0, startDelay: 0, device: "dev-1" };
__CAM.gumFail = (c) => (c.video.deviceId ? new DOMException("gone", "NotFoundError") : null);
if (!navigator.mediaDevices) { navigator.mediaDevices = {}; }
navigator.mediaDevices.getUserMedia = (c) => {
  __CAM.gum.push(c);
  const err = __CAM.gumFail && __CAM.gumFail(c);
  if (err) return Promise.reject(err);
  return Promise.resolve(new MediaStream());
};
navigator.mediaDevices.enumerateDevices = () => Promise.resolve([]);
class FakeRec {
  static isTypeSupported() { return true; }
  constructor() {
    if (__CAM.ctorThrow) throw new Error("ctor");
    this.state = "inactive";
    window.__REC = this;
  }
  start() {
    if (__CAM.startThrow) throw new Error("start");
    this.state = "recording";
    setTimeout(() => { __CAM.startedAt = Date.now(); if (this.onstart) this.onstart(); }, __CAM.startDelay);
  }
  stop() { this.state = "inactive"; if (this.onstop) this.onstop(); }
  emit(text) { this.ondataavailable({ data: new Blob([text]) }); }
}
window.MediaRecorder = FakeRec;
const origInvoke = window.__TAURI__.core.invoke;
window.__TAURI__.core.invoke = async (cmd, args) => {
  __CAM.calls.push([cmd, args]);
  if (cmd === "camera_begin_recording") return { path: "C:/r/rec-cam-1.webm" };
  if (cmd === "camera_append_chunk") {
    const i = ++__CAM.n;
    await new Promise((r) => setTimeout(r, i * 20));
    __CAM.order.push("append-done-" + i);
    if (__CAM.appendFail(i)) throw new Error("disk full");
    return null;
  }
  if (cmd === "camera_screen_elapsed_ms") {
    await new Promise((r) => setTimeout(r, __CAM.elapsedDelay));
    return 4242;
  }
  if (cmd === "camera_finish_recording") { __CAM.order.push("finish"); return { path: args.path }; }
  if (cmd === "camera_mark_finishing" || cmd === "camera_discard_recording" || cmd === "camera_abandon_recording") return null;
  if (cmd === "open_video_editor") return null;
  if (cmd === "get_settings") {
    const s = await origInvoke(cmd, args);
    return Object.assign({}, s, { ui_texts: Object.assign({}, s.ui_texts || {}, { cameraDevice: __CAM.device }) });
  }
  return origInvoke(cmd, args);
};
</script>
"""


CAMERA_REC_PROBE = """
<script>
(async () => {
  const errs = [];
  let step = "boot";
  const finish = () => {
    if (document.getElementById("SMOKE")) return;
    errs.push(...(window.__SMOKE_ERRORS__ || []));
    const pre = document.createElement("pre");
    pre.id = "SMOKE";
    pre.textContent = JSON.stringify(errs);
    document.body.appendChild(pre);
  };
  setTimeout(() => { errs.push("probe stalled at step " + step); finish(); }, 25000);
  const sleep = (ms) => new Promise(r => setTimeout(r, ms));
  const until = async (fn, tries) => {
    for (let i = 0; i < (tries || 100) && !fn(); i++) await sleep(50);
    return fn();
  };
  const count = (cmd) => __CAM.calls.filter(c => c[0] === cmd).length;
  const startBtn = document.getElementById("cam-start-btn");
  const statusText = document.getElementById("cam-status-text");
  const recBadge = document.getElementById("cam-rec-badge");
  const pauseBtn = document.getElementById("cam-pause-btn");
  const stopBtn = document.getElementById("cam-stop-btn");
  const idleUi = (label) => {
    if (startBtn.disabled) errs.push(label + ": Start stayed disabled");
    if (startBtn.classList.contains("hidden")) errs.push(label + ": Start is hidden");
    if (!recBadge.classList.contains("hidden")) errs.push(label + ": rec badge still visible");
    if (!pauseBtn.classList.contains("hidden")) errs.push(label + ": pause still visible");
    if (!stopBtn.classList.contains("hidden")) errs.push(label + ": stop still visible");
  };
  try {
    step = "ready";
    // Settings (and with them the saved camera id) load before the first
    // preview request, the way the permission-ready event orders it for real.
    await until(() => startBtn.textContent.trim());
    window.__FIRE__("camera-permission-ready", null);
    if (!(await until(() => !startBtn.disabled))) errs.push("Start never became enabled with a resolving stream");
    // The saved camera is gone: exactly one retry with the default camera.
    step = "deviceRetry";
    await until(() => __CAM.gum.length >= 2);
    await sleep(100);
    if (__CAM.gum.length !== 2) errs.push("device retry: getUserMedia calls " + __CAM.gum.length);
    else {
      if (!__CAM.gum[0].video.deviceId) errs.push("device retry: first call had no exact device");
      if (__CAM.gum[1].video.deviceId) errs.push("device retry: second call still had a device");
    }
    // A permission denial is not a stale device: no retry, Start stays off.
    step = "denied";
    __CAM.gum.length = 0;
    __CAM.gumFail = () => new DOMException("no", "NotAllowedError");
    document.getElementById("cam-res-select").dispatchEvent(new Event("change"));
    await until(() => startBtn.disabled);
    await sleep(100);
    if (__CAM.gum.length !== 1) errs.push("denied: getUserMedia calls " + __CAM.gum.length);
    if (!startBtn.disabled) errs.push("denied: Start stayed enabled");
    __CAM.gumFail = (c) => (c.video.deviceId ? new DOMException("gone", "NotFoundError") : null);
    document.getElementById("cam-res-select").dispatchEvent(new Event("change"));
    if (!(await until(() => !startBtn.disabled))) errs.push("Start never came back after the denial cleared");
    // Constructor throws after the backend already reserved the take.
    for (const mode of ["ctorThrow", "startThrow"]) {
      step = mode;
      __CAM[mode] = true;
      __CAM.calls.length = 0;
      startBtn.click();
      await until(() => count("camera_discard_recording") > 0 && !startBtn.disabled);
      await sleep(100);
      if (count("camera_begin_recording") !== 1) errs.push(mode + ": begin count " + count("camera_begin_recording"));
      if (count("camera_discard_recording") !== 1) errs.push(mode + ": discard count " + count("camera_discard_recording"));
      const d = __CAM.calls.find(c => c[0] === "camera_discard_recording");
      if (d && d[1].path !== "C:/r/rec-cam-1.webm") errs.push(mode + ": discarded the wrong path");
      if (!statusText.textContent.trim()) errs.push(mode + ": the failed start shows no reason");
      statusText.textContent = "";
      statusText.title = "";
      idleUi(mode);
      __CAM[mode] = false;
    }
    // A rejected middle append: every append is still drained, the take is
    // not finished or opened, the session is released once and never deleted.
    step = "appendFail";
    __CAM.calls.length = 0;
    __CAM.order.length = 0;
    __CAM.n = 0;
    __CAM.appendFail = (i) => i === 2;
    startBtn.click();
    if (!(await until(() => window.__REC && window.__REC.state === "recording"))) errs.push("recorder never started");
    window.__REC.emit("a");
    window.__REC.emit("b");
    window.__REC.emit("c");
    window.__REC.stop();
    await until(() => statusText.textContent.trim() && !startBtn.disabled, 200);
    await sleep(100);
    if (statusText.textContent !== "Part of the recording could not be saved. The raw file was kept: C:/r/rec-cam-1.webm") errs.push("failure message missing, status: " + statusText.textContent);
    if (__CAM.order.filter(o => o.indexOf("append-done") === 0).length !== 3) errs.push("not every append was drained: " + __CAM.order.join());
    if (count("camera_finish_recording") !== 0) errs.push("a take with a failed chunk was finished");
    if (count("open_video_editor") !== 0) errs.push("the editor opened for a damaged take");
    if (count("camera_abandon_recording") !== 1) errs.push("abandon count " + count("camera_abandon_recording"));
    if (count("camera_discard_recording") !== 0) errs.push("the raw file was discarded");
    idleUi("appendFail");
    if (document.getElementById("cam-res-select").disabled) errs.push("appendFail: resolution select stayed disabled");
    // The failure lands while the take is still recording: the session is
    // released at once and the recorder stops by itself, so nothing goes on
    // looking like a recording and the released take is never marked finishing.
    step = "failBeforeStop";
    __CAM.calls.length = 0;
    __CAM.order.length = 0;
    __CAM.n = 0;
    __CAM.appendFail = (i) => i === 1;
    startBtn.click();
    await until(() => window.__REC && window.__REC.state === "recording");
    window.__REC.emit("a");
    window.__REC.emit("b");
    await until(() => count("camera_abandon_recording") > 0);
    if (count("camera_abandon_recording") !== 1) errs.push("failBeforeStop: abandon not called when the append failed");
    if (count("camera_mark_finishing") !== 0) errs.push("failBeforeStop: marked finishing too early");
    if (!(await until(() => window.__REC.state === "inactive"))) errs.push("failBeforeStop: the recorder kept running after a lost chunk");
    await until(() => !startBtn.disabled, 200);
    await sleep(100);
    if (count("camera_mark_finishing") !== 0) errs.push("failBeforeStop: a released take was marked finishing");
    if (count("camera_abandon_recording") !== 1) errs.push("failBeforeStop: abandon count " + count("camera_abandon_recording"));
    if (count("camera_finish_recording") !== 0 || count("camera_discard_recording") !== 0) errs.push("failBeforeStop: finished or discarded");
    if (!statusText.textContent.includes("C:/r/rec-cam-1.webm")) errs.push("failBeforeStop: message lacks the file path");
    // A clean take waits for its last append before finishing, and the
    // camera start plus screen offset are stamped at the recorder start event.
    step = "success";
    __CAM.calls.length = 0;
    __CAM.order.length = 0;
    __CAM.n = 0;
    __CAM.appendFail = () => false;
    __CAM.startDelay = 300;
    __CAM.elapsedDelay = 100;
    const t0 = Date.now();
    startBtn.click();
    await until(() => window.__REC && window.__REC.state === "recording" && __CAM.startedAt > t0 - 1);
    await sleep(400);
    window.__REC.emit("a");
    window.__REC.emit("b");
    window.__REC.stop();
    // While the finish is in flight neither Start nor the selects may be live.
    if (!startBtn.disabled) errs.push("Start enabled while the finish is in flight");
    if (!document.getElementById("cam-res-select").disabled || !document.getElementById("cam-audio-select").disabled) errs.push("selects enabled while the finish is in flight");
    await until(() => count("open_video_editor") > 0, 200);
    await sleep(300);
    if (startBtn.disabled) errs.push("Start not re-enabled after the finish");
    if (document.getElementById("cam-res-select").disabled) errs.push("selects not re-enabled after the finish");
    {
      const marks = __CAM.calls.filter(c => c[0] === "camera_mark_finishing");
      if (!marks.length || marks[marks.length - 1][1].screenElapsedMs !== 4242) errs.push("mark finishing lacks the screen offset");
    }
    if (count("camera_finish_recording") !== 1) errs.push("finish count " + count("camera_finish_recording"));
    if (count("camera_abandon_recording") !== 0) errs.push("a good take was abandoned");
    if (__CAM.order.join() !== "append-done-1,append-done-2,finish") errs.push("finish did not wait for the last append: " + __CAM.order.join());
    if (count("open_video_editor") !== 1) errs.push("editor open count " + count("open_video_editor"));
    if (statusText.textContent.trim()) errs.push("status text after a good take: " + statusText.textContent);
    // The start stamp follows the recorder start event (300 ms after the
    // click here), and the screen offset comes from a read taken there.
    const fin = __CAM.calls.find(c => c[0] === "camera_finish_recording");
    if (fin) {
      if (fin[1].camStartMs < t0 + 250) errs.push("camera start stamped before the recorder started: " + (fin[1].camStartMs - t0));
      if (fin[1].screenElapsedMs !== 4242) errs.push("screen offset not carried: " + fin[1].screenElapsedMs);
    }
  } catch (e) {
    errs.push("probe crashed: " + e);
  }
  finish();
})();
</script>
"""
