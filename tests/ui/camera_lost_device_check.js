// Camera window (ui/camera.js): a camera or microphone lost during a take is noticed. A lost
// camera or a recorder error stops the take, saves it and says so after the finish; a lost
// microphone shows its note and the take goes on. Runs the real file in a node vm with stand-in
// elements, fake tracks and a fake recorder; no device is opened.
// Run:  node tests/ui/camera_lost_device_check.js      Exit: 0 = clean, 1 = problems.
const fs = require("fs");
const path = require("path");
const vm = require("vm");
const { pathToFileURL } = require("url");

const uiDir = path.join(__dirname, "..", "..", "ui");
const src = fs.readFileSync(path.join(uiDir, "camera.js"), "utf8").replace(/\r\n/g, "\n");
const code = src
  .replace(/^import \{[^}]*\} from "\.\/floatShared\.js";$/m, "const { createVideoEditorOpener, fmtTimeMMSS, takeElapsedMs } = __shared;")
  .replace(/^import \{ LANGS, fullTexts \} from "\.\/i18n\.js";$/m, "const { LANGS, fullTexts } = __i18n;")
  .replace(/^import \{[^}]*\} from "\.\/selectpop\.js";$/m, "const attachSelectPicker = () => {};")
  .replace(/^import \{ findDevice \} from "\.\/deviceMatch\.js";$/m, "const { findDevice } = __match;")
  .replace(/import\("\.\/([\w.]+)"\)/g, "__imp(\"$1\")");

function fakeEl() {
  const cls = new Set();
  const own = {};
  const el = {
    textContent: "", title: "", disabled: false, value: "", style: {}, options: [], children: [], h: {},
    classList: {
      add: (...c) => c.forEach((x) => cls.add(x)),
      remove: (...c) => c.forEach((x) => cls.delete(x)),
      toggle: (c, on) => { if (on === undefined ? !cls.has(c) : on) cls.add(c); else cls.delete(c); },
      contains: (c) => cls.has(c),
    },
    addEventListener(type, fn) { el.h[type] = fn; }, removeEventListener() {}, focus() {},
    click() { return el.disabled ? undefined : el.h.click && el.h.click(); },
    setAttribute(k, v) { own[k] = String(v); },
    getAttribute(k) { return own[k] ?? null; },
    querySelector: () => null, closest: () => null,
    appendChild(c) { this.options.push(c); this.children.push(c); return c; },
    getBoundingClientRect: () => ({ width: 300, height: 40 }),
  };
  Object.defineProperty(el, "innerHTML", { get: () => "", set: () => { el.options = []; el.children = []; } });
  return el;
}

// The app's own stop() ends a track without an "ended" event, like the browser does.
function fakeTrack(kind) {
  return { kind, readyState: "live", onended: null, stop() { this.readyState = "ended"; }, getSettings: () => ({}) };
}
function lose(track) {
  track.readyState = "ended";
  if (track.onended) track.onended();
}

// `editorTakes` is the editor's answer: false = it keeps its unsaved work and refuses the take.
async function boot({ editorTakes = true } = {}) {
  globalThis.document = globalThis.document || { addEventListener() {}, removeEventListener() {} };
  const shared = await import(pathToFileURL(path.join(uiDir, "floatShared.js")).href);
  const i18n = await import(pathToFileURL(path.join(uiDir, "i18n.js")).href);
  const match = await import(pathToFileURL(path.join(uiDir, "deviceMatch.js")).href);
  const els = {};
  const listeners = {};
  const calls = [];
  const recorders = [];
  const tracks = [];
  const settings = { language: "en", ui_texts: {}, ui_values: {} };
  class FakeRecorder {
    static isTypeSupported() { return true; }
    constructor() { this.state = "inactive"; this.stops = 0; recorders.push(this); }
    start() { this.state = "recording"; if (this.onstart) this.onstart(); }
    pause() { this.state = "paused"; }
    resume() { this.state = "recording"; }
    stop() { this.stops++; this.state = "inactive"; setTimeout(() => this.onstop && this.onstop(), 0); }
  }
  const newStream = () => {
    const video = fakeTrack("video");
    const audio = fakeTrack("audio");
    tracks.push({ video, audio });
    return {
      active: true,
      getTracks: () => [video, audio],
      getVideoTracks: () => [video],
      getAudioTracks: () => [audio],
    };
  };
  const sandbox = {
    console: { log() {}, warn() {}, error() {} }, MediaRecorder: FakeRecorder,
    navigator: { language: "en-US", mediaDevices: { enumerateDevices: async () => [], getUserMedia: async () => newStream() } },
    setTimeout, clearTimeout,
    setInterval: () => 1,
    clearInterval: () => {},
    document: {
      documentElement: {},
      getElementById: (id) => (els[id] ||= fakeEl()),
      querySelector: () => fakeEl(), createElement: () => fakeEl(),
      querySelectorAll: () => [], addEventListener() {},
    },
    __shared: shared, __i18n: i18n, __match: match,
    __imp: (f) => f === "floattheme.js" ? Promise.resolve({ applyFloatTheme() {} }) : import(pathToFileURL(path.join(uiDir, f)).href),
  };
  sandbox.window = sandbox;
  sandbox.addEventListener = () => {};
  sandbox.requestAnimationFrame = () => 0;
  sandbox.cancelAnimationFrame = () => {};
  sandbox.__TAURI__ = {
    core: {
      invoke: async (cmd) => {
        calls.push(cmd);
        if (cmd === "get_settings") return JSON.parse(JSON.stringify(settings));
        if (cmd === "default_recording_dir") return "C:/rec";
        if (cmd === "camera_begin_recording") return { path: "C:/rec/take.webm" };
        if (cmd === "open_video_editor") return editorTakes;
        return null;
      },
    },
    event: { listen: (name, fn) => { listeners[name] = fn; return Promise.resolve(() => {}); } },
    webviewWindow: { getCurrentWebviewWindow: () => ({ startDragging() {}, close() {} }) },
  };
  vm.createContext(sandbox);
  vm.runInContext(code, sandbox, { filename: "camera.js" });

  const wait = (ms = 150) => new Promise((r) => setTimeout(r, ms));
  await wait();
  listeners["camera-permission-ready"]();
  await wait();
  els["cam-start-btn"].click();
  await wait();
  // The tracks of the stream the take records.
  const take = tracks[tracks.length - 1];
  return {
    els, wait, calls, listeners, settings, take, rec: recorders[0],
    status: () => els["cam-status-text"].textContent,
    micNote: () => (els["cam-mic-note"].classList.contains("hidden") ? "" : els["cam-mic-note"].textContent),
    finishes: () => calls.filter((c) => c === "camera_finish_recording").length,
  };
}

const finished = require("../finish_guard.js")();
async function main() {
  const { I18N } = require("../i18n_load.js");
  const problems = [];
  const expect = (label, got, want) => {
    if (got !== want) problems.push(`${label}: got ${JSON.stringify(got)}, want ${JSON.stringify(want)}`);
  };

  const cam = await boot();
  lose(cam.take.video);
  await cam.wait(400);
  expect("camera lost: recorder stopped", cam.rec.stops, 1);
  expect("camera lost: take finished", cam.finishes(), 1);
  expect("camera lost: notice after the finish", cam.status(), I18N.en.camCameraLost);

  // The recorder stopped by itself before the track reports its end.
  const gone = await boot();
  gone.rec.state = "inactive";
  lose(gone.take.video);
  gone.rec.onstop();
  await gone.wait(400);
  expect("recorder already inactive: no second stop", gone.rec.stops, 0);
  expect("recorder already inactive: take finished", gone.finishes(), 1);
  expect("recorder already inactive: notice after the finish", gone.status(), I18N.en.camCameraLost);

  const mic = await boot();
  lose(mic.take.audio);
  await mic.wait(100);
  expect("microphone lost: recorder keeps running", mic.rec.state, "recording");
  expect("microphone lost: note", mic.micNote(), I18N.en.recBarMicLost);
  mic.settings.language = "de";
  mic.listeners["language-changed"]();
  await mic.wait(400);
  expect("microphone lost: note after a language switch", mic.micNote(), I18N.de.recBarMicLost);
  mic.els["cam-stop-btn"].click();
  await mic.wait(400);
  expect("microphone lost: note gone with the new preview", mic.micNote(), "");
  const quiet = await boot();
  lose(quiet.take.audio);
  await quiet.wait(100);
  quiet.els["cam-stop-btn"].click();
  await quiet.wait(400);
  expect("microphone lost: notice after the finish", quiet.status(), I18N.en.recBarMicLost);

  // A webcam with its own microphone takes both along: the camera is what gets said.
  const both = await boot();
  lose(both.take.audio);
  lose(both.take.video);
  await both.wait(400);
  expect("microphone and camera lost: one notice", both.status(), I18N.en.camCameraLost);

  const failed = await boot();
  expect("recorder error: handler set", typeof failed.rec.onerror, "function");
  if (failed.rec.onerror) failed.rec.onerror({});
  await failed.wait(400);
  expect("recorder error: recorder stopped", failed.rec.stops, 1);
  expect("recorder error: notice after the finish", failed.status(), I18N.en.camRecStopped);

  // The editor refuses the take: both reasons are said.
  const kept = await boot({ editorTakes: false });
  lose(kept.take.video);
  await kept.wait(400);
  const keptText = String(I18N.en.camTakeKept).replace("{path}", () => "C:/rec/take.webm");
  expect("camera lost and editor busy: both notices", kept.status(), `${I18N.en.camCameraLost} ${keptText}`);

  // A track that ends after the take belongs to nobody, and a new take starts without the old note.
  const later = await boot();
  later.els["cam-stop-btn"].click();
  await later.wait(400);
  lose(later.take.video);
  await later.wait(100);
  expect("ended after the finish: silent", later.status(), "");
  const lost = await boot();
  lose(lost.take.video);
  await lost.wait(400);
  lost.els["cam-start-btn"].click();
  await lost.wait(150);
  lost.els["cam-stop-btn"].click();
  await lost.wait(400);
  expect("next take: old notice gone", lost.status(), "");

  finished();
  if (problems.length) {
    console.error("camera_lost_device_check: FAILED\n  " + problems.join("\n  "));
    process.exit(1);
  }
  console.log("camera_lost_device_check: ok");
  process.exit(0);
}
main().catch((e) => { console.error(e); process.exit(1); });
