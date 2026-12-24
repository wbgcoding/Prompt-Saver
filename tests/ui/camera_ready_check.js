// Camera window (ui/camera.js): the first preview waits for the saved settings
// (camera, frame rate, resolution), also when the permission event fired before the page
// listened and the backend's answer to camera_permission_ready stands in for it. A settings
// read slower than that answer must not open the default camera first and then stay on it.
// Also the device lists before a grant: a microphone without an id still records, and the
// settings in the main window offer only cameras with an id.
//
// Runs the real file in a node vm with stand-in elements and a scripted backend.
// Run:  node tests/ui/camera_ready_check.js      Exit: 0 = clean, 1 = problems.
const fs = require("fs");
const path = require("path");
const vm = require("vm");
const { pathToFileURL } = require("url");

const uiDir = path.join(__dirname, "..", "..", "ui");
const src = fs.readFileSync(path.join(uiDir, "camera.js"), "utf8").replace(/\r\n/g, "\n");
const code = src
  .replace(/^import \{[^}]*\} from "\.\/floatShared\.js";$/m, "const { createVideoEditorOpener, fmtTimeMMSS } = __shared;")
  .replace(/^import \{ LANGS, fullTexts \} from "\.\/i18n\.js";$/m, "const { LANGS, fullTexts } = __i18n;")
  .replace(/^import \{[^}]*\} from "\.\/selectpop\.js";$/m, "const attachSelectPicker = () => {};")
  .replace(/import\("\.\/([\w.]+)"\)/g, "__imp(\"$1\")");

function fakeEl() {
  const cls = new Set();
  const own = {};
  const el = {
    textContent: "", title: "", disabled: false, value: "", style: {}, options: [], children: [],
    classList: {
      add: (...c) => c.forEach((x) => cls.add(x)),
      remove: (...c) => c.forEach((x) => cls.delete(x)),
      toggle: (c, on) => { if (on === undefined ? !cls.has(c) : on) cls.add(c); else cls.delete(c); },
      contains: (c) => cls.has(c),
    },
    addEventListener(t, f) { (el.handlers ||= {})[t] = f; }, removeEventListener() {}, click() {}, focus() {},
    setAttribute(k, v) { own[k] = String(v); },
    getAttribute(k) { return own[k] ?? null; },
    querySelector: () => null, closest: () => null,
    appendChild(c) { this.options.push(c); this.children.push(c); return c; },
    getBoundingClientRect: () => ({ width: 300, height: 40 }),
  };
  Object.defineProperty(el, "innerHTML", { get: () => "", set: () => { el.options = []; el.children = []; } });
  return el;
}

async function main() {
  globalThis.document = globalThis.document || { addEventListener() {}, removeEventListener() {} };
  const shared = await import(pathToFileURL(path.join(uiDir, "floatShared.js")).href);
  const i18n = await import(pathToFileURL(path.join(uiDir, "i18n.js")).href);
  const settings = { language: "en", ui_texts: { cameraDevice: "cam-2" }, ui_values: {} };
  const els = {};
  const asked = [];
  const sandbox = {
    console, setTimeout, clearTimeout, setInterval, clearInterval,
    navigator: {
      language: "en-US",
      mediaDevices: {
        enumerateDevices: async () => [],
        getUserMedia: async (c) => { asked.push(c); throw new Error("none"); },
      },
    },
    document: {
      documentElement: {},
      documentElement: {},
      getElementById: (id) => (els[id] ||= fakeEl()),
      querySelector: () => fakeEl(),
      createElement: () => fakeEl(),
      querySelectorAll: () => [],
      addEventListener() {},
    },
    __shared: shared, __i18n: i18n,
    __imp: (f) => f === "floattheme.js" ? Promise.resolve({ applyFloatTheme() {} }) : import(pathToFileURL(path.join(uiDir, f)).href),
  };
  sandbox.window = sandbox;
  sandbox.addEventListener = () => {};
  sandbox.requestAnimationFrame = () => 0;
  sandbox.cancelAnimationFrame = () => {};
  sandbox.__TAURI__ = {
    core: {
      // Permission is already granted (its event fired before the listener); the settings
      // read answers much later.
      invoke: async (cmd) => {
        if (cmd === "camera_permission_ready") return true;
        if (cmd === "get_settings") { await new Promise((r) => setTimeout(r, 2200)); return JSON.parse(JSON.stringify(settings)); }
        if (cmd === "default_recording_dir") return "C:/rec";
        return null;
      },
    },
    event: { listen: () => Promise.resolve(() => {}) },
    webviewWindow: { getCurrentWebviewWindow: () => ({ startDragging() {}, close() {} }) },
  };
  vm.createContext(sandbox);
  vm.runInContext(code, sandbox, { filename: "camera.js" });

  const tick = (ms) => new Promise((r) => setTimeout(r, ms));
  const problems = [];
  await tick(1000);
  // A control change while the settings are pending must not open the camera either.
  if (els["cam-res-select"]?.handlers?.change) els["cam-res-select"].handlers.change();
  await tick(900); // permission answered, settings still pending
  if (asked.length !== 0) problems.push(`the camera opened before the settings arrived (${asked.length} request)`);
  await tick(1200); // settings in
  if (asked.length === 0) problems.push("no preview was started once the settings arrived");
  else if (!asked[0].video.deviceId || asked[0].video.deviceId.exact !== "cam-2") {
    problems.push(`first preview ignored the saved camera: ${JSON.stringify(asked[0].video)}`);
  }

  await microphoneBeforeGrant(code, shared, i18n, problems);
  await settingsCameraList(problems);

  if (problems.length) {
    console.error("camera_ready_check: FAILED\n  " + problems.join("\n  "));
    process.exit(1);
  }
  console.log("camera_ready_check: ok");
  process.exit(0);
}
// Ids and names appear only for the kind of device that has been granted, as in the browser.
async function microphoneBeforeGrant(code, shared, i18n, problems) {
  const els = {};
  const asked = [];
  const emitted = [];
  let videoGrant = false;
  let audioGrant = false;
  const sandbox = {
    console, setTimeout, clearTimeout, setInterval, clearInterval,
    navigator: {
      language: "en-US",
      mediaDevices: {
        enumerateDevices: async () => [
          { kind: "audioinput", deviceId: audioGrant ? "mic-0" : "", label: audioGrant ? "Mic Zero" : "" },
          ...(audioGrant ? [{ kind: "audioinput", deviceId: "mic-1", label: "Mic One" }] : []),
          { kind: "videoinput", deviceId: videoGrant ? "cam-1" : "", label: videoGrant ? "Cam One" : "" },
        ],
        getUserMedia: async (c) => {
          asked.push(c);
          videoGrant = true;
          audioGrant ||= !!c.audio;
          const audio = c.audio ? [{ stop() {}, getSettings: () => ({ deviceId: "mic-1" }) }] : [];
          return { active: true, getTracks: () => audio, getAudioTracks: () => audio };
        },
      },
    },
    document: {
      documentElement: {},
      getElementById: (id) => (els[id] ||= fakeEl()),
      querySelector: () => fakeEl(),
      createElement: () => fakeEl(),
      querySelectorAll: () => [],
      addEventListener() {},
    },
    __shared: shared, __i18n: i18n,
    __imp: (f) => f === "floattheme.js" ? Promise.resolve({ applyFloatTheme() {} }) : import(pathToFileURL(path.join(uiDir, f)).href),
  };
  sandbox.window = sandbox;
  sandbox.addEventListener = () => {};
  sandbox.requestAnimationFrame = () => 0;
  sandbox.cancelAnimationFrame = () => {};
  sandbox.__TAURI__ = {
    core: {
      invoke: async (cmd) => {
        if (cmd === "camera_permission_ready") return true;
        if (cmd === "get_settings") return { language: "en", ui_texts: {}, ui_values: {} };
        return null;
      },
    },
    event: { listen: () => Promise.resolve(() => {}), emit: async (name, payload) => { emitted.push({ name, payload }); } },
    webviewWindow: { getCurrentWebviewWindow: () => ({ startDragging() {}, close() {} }) },
  };
  vm.createContext(sandbox);
  vm.runInContext(code, sandbox, { filename: "camera.js" });
  const tick = () => new Promise((r) => setTimeout(r, 300));
  await tick();
  const select = els["cam-audio-select"];
  const mic = select.options[1];
  if (!mic || mic.value === "") {
    problems.push("before a grant the microphone entry cannot be told from \"no microphone\"");
    return;
  }
  select.value = mic.value;
  await select.handlers.change();
  await tick();
  if (asked.at(-1).audio !== true) problems.push(`picking the unnamed microphone asked for audio ${JSON.stringify(asked.at(-1).audio)}`);
  if (select.value !== "mic-1") problems.push(`the microphone in use is not selected after the grant: ${select.value}`);
  if (!select.options.some((o) => o.textContent === "Mic One")) problems.push("the microphone list was not rebuilt with names");
  if (asked.length !== 2) problems.push(`rebuilding the list restarted the preview (${asked.length} requests)`);
  const cameras = JSON.stringify(emitted.filter((e) => e.name === "camera-devices").at(-1)?.payload);
  if (cameras !== JSON.stringify([{ id: "cam-1", name: "Cam One" }])) problems.push(`the camera list was not handed to the settings: ${cameras}`);
}

// ui/expertMenuLive.js: the main window has no grant, so its own enumeration has no ids.
async function settingsCameraList(problems) {
  const live = fs.readFileSync(path.join(uiDir, "expertMenuLive.js"), "utf8").replace(/\r\n/g, "\n")
    .replace(/^import .*$/gm, "")
    .replace(/^export /gm, "");
  const boot = async (ui_texts) => {
    const listeners = {};
    const saved = [];
    const settings = { ui_texts };
    const sandbox = {
      settings, console,
      navigator: { mediaDevices: { enumerateDevices: async () => [{ kind: "videoinput", deviceId: "", label: "" }] } },
      invoke: async () => null,
      listen: (name, f) => { listeners[name] = f; },
      persistUiText: async (key, value) => { saved.push([key, value]); settings.ui_texts[key] = value; },
      t: () => "Camera {n}",
      flag: () => false,
      $: () => ({ classList: { contains: () => true } }),
    };
    vm.createContext(sandbox);
    vm.runInContext(`${live}\nglobalThis.cameras = () => JSON.stringify(cameraDevicesCache.map((d) => [d.id, d.name]));`, sandbox, { filename: "expertMenuLive.js" });
    sandbox.primeCaptureSettings();
    await new Promise((r) => setTimeout(r, 20));
    return { sandbox, listeners, saved };
  };
  const first = await boot({});
  if (first.sandbox.cameras() !== "[]") problems.push(`the settings offer a camera without id: ${first.sandbox.cameras()}`);
  first.listeners["camera-devices"]?.({ payload: [{ id: "cam-1", name: "Cam One" }, { id: "", name: "" }] });
  if (first.sandbox.cameras() !== '[["cam-1","Cam One"]]') problems.push(`the reported cameras are not offered: ${first.sandbox.cameras()}`);
  if (first.saved[0]?.[0] !== "cameraDeviceList") problems.push("the reported camera list is not kept");
  const later = await boot({ ...first.sandbox.settings.ui_texts });
  if (later.sandbox.cameras() !== '[["cam-1","Cam One"]]') problems.push(`the kept camera list is not offered on the next start: ${later.sandbox.cameras()}`);
}

main().catch((e) => { console.error(e); process.exit(1); });
