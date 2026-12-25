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
  .replace(/^import \{ findDevice \} from "\.\/deviceMatch\.js";$/m, "const { findDevice } = __match;")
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

const finished = require("../finish_guard.js")();
async function main() {
  globalThis.document = globalThis.document || { addEventListener() {}, removeEventListener() {} };
  const shared = await import(pathToFileURL(path.join(uiDir, "floatShared.js")).href);
  const i18n = await import(pathToFileURL(path.join(uiDir, "i18n.js")).href);
  const match = await import(pathToFileURL(path.join(uiDir, "deviceMatch.js")).href);
  const settings = { language: "en", ui_texts: { cameraDevice: "cam-2" }, ui_values: {} };
  const els = {};
  const asked = [];
  let answerSettings;
  const settingsAnswer = new Promise((r) => { answerSettings = r; });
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
    __shared: shared, __i18n: i18n, __match: match,
    __imp: (f) => f === "floattheme.js" ? Promise.resolve({ applyFloatTheme() {} }) : import(pathToFileURL(path.join(uiDir, f)).href),
  };
  sandbox.window = sandbox;
  sandbox.addEventListener = () => {};
  sandbox.requestAnimationFrame = () => 0;
  sandbox.cancelAnimationFrame = () => {};
  sandbox.__TAURI__ = {
    core: {
      // Permission is already granted (its event fired before the listener); the settings
      // read answers only when the check lets it.
      invoke: async (cmd) => {
        if (cmd === "camera_permission_ready") return true;
        if (cmd === "get_settings") { await settingsAnswer; return JSON.parse(JSON.stringify(settings)); }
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
  await tick(300);
  // A control change while the settings are pending must not open the camera either.
  if (els["cam-res-select"]?.handlers?.change) els["cam-res-select"].handlers.change();
  await tick(300); // permission answered, settings still pending
  if (asked.length !== 0) problems.push(`the camera opened before the settings arrived (${asked.length} request)`);
  answerSettings();
  for (let i = 0; i < 200 && !asked.length; i++) await tick(50);
  if (asked.length === 0) problems.push("no preview was started once the settings arrived");
  else if (!asked[0].video.deviceId || asked[0].video.deviceId.exact !== "cam-2") {
    problems.push(`first preview ignored the saved camera: ${JSON.stringify(asked[0].video)}`);
  }

  await microphoneBeforeGrant(code, shared, i18n, match, problems);
  await rememberedDevices(code, shared, i18n, match, problems);
  await settingsCameraList(match, problems);
  await devicesThatWillNotOpen(code, shared, i18n, match, problems);

  finished();
  if (problems.length) {
    console.error("camera_ready_check: FAILED\n  " + problems.join("\n  "));
    process.exit(1);
  }
  console.log("camera_ready_check: ok");
  process.exit(0);
}
// A microphone another program holds leaves the preview running without sound; a camera that will
// not open names the real reason.
async function devicesThatWillNotOpen(code, shared, i18n, match, problems) {
  const boot = async (refuse) => {
    const els = {};
    const asked = [];
    const sandbox = {
      console, setTimeout, clearTimeout, setInterval, clearInterval,
      navigator: {
        language: "en-US",
        mediaDevices: {
          enumerateDevices: async () => [
            { kind: "audioinput", deviceId: "mic-1", label: "Mic One" },
            { kind: "videoinput", deviceId: "cam-1", label: "Cam One" },
          ],
          getUserMedia: async (c) => {
            asked.push(c);
            const name = refuse(c);
            if (name) throw Object.assign(new Error(name), { name });
            return { active: true, getTracks: () => [], getAudioTracks: () => [], getVideoTracks: () => [] };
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
          if (cmd === "camera_permission_ready") return true;
          if (cmd === "get_settings") return { language: "en", ui_texts: {}, ui_values: {} };
          return null;
        },
      },
      event: { listen: () => Promise.resolve(() => {}), emit: async () => {} },
      webviewWindow: { getCurrentWebviewWindow: () => ({ startDragging() {}, close() {} }) },
    };
    vm.createContext(sandbox);
    vm.runInContext(code, sandbox, { filename: "camera.js" });
    const tick = () => new Promise((r) => setTimeout(r, 300));
    await tick();
    const pick = async (value) => {
      els["cam-audio-select"].value = value;
      await els["cam-audio-select"].handlers.change();
      await tick();
    };
    return { els, asked, pick };
  };
  const shown = (el) => !el.classList.contains("hidden");
  const { en } = await i18n.fullTexts("en");

  for (const name of ["NotReadableError", "NotAllowedError"]) {
    const run = await boot((c) => (c.audio ? name : null));
    await run.pick("mic-1");
    if (run.els["cam-start-btn"].disabled || shown(run.els["cam-no-device"])) {
      problems.push(`${name} on the microphone switched the camera off`);
    }
    if (run.asked.at(-1).audio !== false) problems.push(`${name}: no preview without sound was asked for`);
    const note = run.els["cam-mic-note"];
    if (!note || !shown(note) || note.textContent !== en.cameraMicFailed) {
      problems.push(`${name}: the silent preview does not say that the microphone failed`);
    }
    await run.pick("");
    if (note && shown(note)) problems.push("the microphone notice stayed after \"no microphone\" was picked");
  }

  for (const [name, key] of [["NotReadableError", "cameraBusy"], ["NotAllowedError", "cameraBlocked"], ["NotFoundError", "cameraNoDevice"]]) {
    const run = await boot(() => name);
    const text = run.els["cam-no-device"].textContent;
    if (text !== en[key]) problems.push(`${name} on the camera says ${JSON.stringify(text)}, wanted ${key}`);
    if (!run.els["cam-start-btn"].disabled) problems.push(`${name} on the camera left start enabled`);
  }
}

// Ids and names appear only for the kind of device that has been granted, as in the browser.
async function microphoneBeforeGrant(code, shared, i18n, match, problems) {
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

// The microphone and the camera picked last are found again: by id, under a new id by name, and a
// missing microphone gives way to the default without losing the choice.
async function rememberedDevices(code, shared, i18n, match, problems) {
  const boot = async (ui_texts, devices) => {
    const els = {};
    const asked = [];
    const written = {};
    const handlers = {};
    let videoGrant = false;
    let audioGrant = false;
    const sandbox = {
      console, setTimeout, clearTimeout, setInterval, clearInterval,
      navigator: {
        language: "en-US",
        mediaDevices: {
          addEventListener: (name, f) => { handlers[name] = f; },
          enumerateDevices: async () => {
            const mics = devices.mics.map(([deviceId, label]) => ({ kind: "audioinput", deviceId, label }));
            const cams = devices.cams.map(([deviceId, label]) => ({ kind: "videoinput", deviceId, label }));
            return [
              ...(audioGrant ? mics : mics.length ? [{ kind: "audioinput", deviceId: "", label: "" }] : []),
              ...(videoGrant ? cams : cams.length ? [{ kind: "videoinput", deviceId: "", label: "" }] : []),
            ];
          },
          getUserMedia: async (c) => {
            asked.push(c);
            const wantCam = c.video.deviceId?.exact;
            const wantMic = c.audio?.deviceId?.exact;
            const missing = (want, list) => want && !list.some(([id]) => id === want);
            if (missing(wantCam, devices.cams) || missing(wantMic, devices.mics)) throw Object.assign(new Error("gone"), { name: "OverconstrainedError" });
            videoGrant = true;
            audioGrant ||= !!c.audio;
            const audio = c.audio ? [{ stop() {}, getSettings: () => ({ deviceId: wantMic || devices.mics[0][0] }) }] : [];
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
      __shared: shared, __i18n: i18n, __match: match,
      __imp: (f) => f === "floattheme.js" ? Promise.resolve({ applyFloatTheme() {} }) : import(pathToFileURL(path.join(uiDir, f)).href),
    };
    sandbox.window = sandbox;
    sandbox.addEventListener = () => {};
    sandbox.requestAnimationFrame = () => 0;
    sandbox.cancelAnimationFrame = () => {};
    sandbox.__TAURI__ = {
      core: {
        invoke: async (cmd, args) => {
          if (cmd === "camera_permission_ready") return true;
          if (cmd === "get_settings") return { language: "en", ui_texts: { ...ui_texts }, ui_values: {} };
          if (cmd === "set_ui_text") written[args.key] = args.value;
          return null;
        },
      },
      event: { listen: () => Promise.resolve(() => {}), emit: async () => {} },
      webviewWindow: { getCurrentWebviewWindow: () => ({ startDragging() {}, close() {} }) },
    };
    vm.createContext(sandbox);
    vm.runInContext(code, sandbox, { filename: "camera.js" });
    const tick = () => new Promise((r) => setTimeout(r, 300));
    await tick();
    return { select: els["cam-audio-select"], asked, written, handlers, tick };
  };
  const cams = [["cam-1", "Cam One"], ["cam-2", "Cam Two"]];
  const mics = [["default", "Default"], ["mic-1", "Mic One"]];
  const micOf = (run) => run.asked.at(-1)?.audio?.deviceId?.exact;

  const same = await boot({ cameraMic: "mic-1", cameraMicName: "Mic One" }, { cams, mics });
  if (same.select.value !== "mic-1" || micOf(same) !== "mic-1") problems.push(`the remembered microphone is not used: ${same.select.value} / ${micOf(same)}`);

  const moved = await boot({ cameraMic: "old", cameraMicName: "Mic One" }, { cams, mics });
  if (moved.select.value !== "mic-1" || micOf(moved) !== "mic-1") problems.push(`the microphone is not found by its name: ${moved.select.value} / ${micOf(moved)}`);
  if (moved.written.cameraMic !== "mic-1") problems.push(`the new id was not stored: ${moved.written.cameraMic}`);

  const devices = { cams, mics: [...mics] };
  const gone = await boot({ cameraMic: "usb", cameraMicName: "USB Mic" }, devices);
  if (gone.select.value !== "default") problems.push(`no stand-in for a missing microphone: ${gone.select.value}`);
  if ("cameraMic" in gone.written) problems.push("a missing microphone overwrote the choice");
  devices.mics.push(["usb-new", "USB Mic"]);
  await gone.handlers.devicechange();
  await gone.tick();
  if (gone.select.value !== "usb-new" || micOf(gone) !== "usb-new") problems.push(`the returned microphone is not taken: ${gone.select.value} / ${micOf(gone)}`);

  const silent = await boot({}, { cams, mics });
  if (silent.select.value !== "" || silent.asked.at(-1).audio !== false) problems.push("the window records sound although no microphone was picked");
  silent.select.value = "any-mic";
  await silent.select.handlers.change();
  await silent.tick();
  if (silent.written.cameraMic !== "default") problems.push(`the picked microphone is not remembered: ${silent.written.cameraMic}`);
  silent.select.value = "";
  await silent.select.handlers.change();
  await silent.tick();
  if (silent.written.cameraMic !== "") problems.push("\"no microphone\" is not remembered");

  const camMoved = await boot({ cameraDevice: "old-cam", cameraDeviceName: "Cam Two" }, { cams, mics });
  if (camMoved.asked.at(-1).video.deviceId?.exact !== "cam-2") problems.push(`the camera is not found by its name: ${JSON.stringify(camMoved.asked.at(-1).video.deviceId)}`);
}

// ui/expertMenuLive.js: the main window has no grant, so its own enumeration has no ids.
async function settingsCameraList(match, problems) {
  const live = fs.readFileSync(path.join(uiDir, "expertMenuLive.js"), "utf8").replace(/\r\n/g, "\n")
    .replace(/^import .*$/gm, "")
    .replace(/^export /gm, "");
  const boot = async (ui_texts) => {
    const listeners = {};
    const saved = [];
    const settings = { ui_texts };
    const sandbox = {
      settings, console, findDevice: match.findDevice,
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
