// Camera window (ui/camera.js): the window stays open while the user can switch the
// UI language in the main window, so its labels, button names and the silent-take
// option must follow a `language-changed` event without a restart.
//
// Runs the real file in a node vm with stand-in elements and a scripted backend.
// Run:  node tests/ui/camera_lang_check.js      Exit: 0 = clean, 1 = problems.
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

function fakeEl(attrs) {
  const cls = new Set();
  const own = { ...(attrs || {}) };
  const el = {
    textContent: "", title: "", disabled: false, value: "", style: {}, options: [], children: [],
    classList: {
      add: (...c) => c.forEach((x) => cls.add(x)),
      remove: (...c) => c.forEach((x) => cls.delete(x)),
      toggle: (c, on) => { if (on === undefined ? !cls.has(c) : on) cls.add(c); else cls.delete(c); },
      contains: (c) => cls.has(c),
    },
    addEventListener() {}, removeEventListener() {}, click() {}, focus() {},
    setAttribute(k, v) { own[k] = String(v); },
    getAttribute(k) { return own[k] ?? null; },
    querySelector: () => null, closest: () => null,
    appendChild(c) { this.options.push(c); this.children.push(c); return c; },
    getBoundingClientRect: () => ({ width: 300, height: 40 }),
  };
  Object.defineProperty(el, "innerHTML", { get: () => "", set: () => { el.options = []; el.children = []; } });
  return el;
}

// A second window whose first run is still waiting for the default folder when the
// language changes: the newer language stays and the saved camera values still arrive.
async function bootRace(code, base, i18n, I18N, expect) {
  const listeners = {};
  const els = {};
  let release = null;
  const settings = { language: "en", ui_texts: { recordingDir: "E:/saved" }, ui_values: {} };
  const sandbox = {
    ...base,
    document: { ...base.document, documentElement: {}, getElementById: (id) => (els[id] ||= fakeEl()) },
  };
  sandbox.window = sandbox;
  sandbox.__TAURI__ = {
    ...base.__TAURI__,
    core: {
      invoke: (cmd) => {
        if (cmd === "get_settings") return Promise.resolve(JSON.parse(JSON.stringify(settings)));
        if (cmd === "default_recording_dir") return new Promise((r) => { release = () => r("D:/default"); });
        return Promise.resolve(null);
      },
    },
    event: { listen: (name, fn) => { listeners[name] = fn; return Promise.resolve(() => {}); } },
  };
  vm.createContext(sandbox);
  vm.runInContext(code, sandbox, { filename: "camera.js" });
  const tick = () => new Promise((r) => setTimeout(r, 300));
  await tick();
  settings.language = "de";
  listeners["language-changed"]("de");
  await tick();
  release();
  await tick();
  expect("switch during start: start button", els["cam-start-btn"].textContent, I18N.de.cameraStart);
  expect("switch during start: document language", sandbox.document.documentElement.lang, "de");
  expect("switch during start: saved folder applied", els["cam-folder-path"].textContent, "E:/saved");
}

const finished = require("../finish_guard.js")();
async function main() {
  globalThis.document = globalThis.document || { addEventListener() {}, removeEventListener() {} };
  const shared = await import(pathToFileURL(path.join(uiDir, "floatShared.js")).href);
  const i18n = await import(pathToFileURL(path.join(uiDir, "i18n.js")).href);
  const match = await import(pathToFileURL(path.join(uiDir, "deviceMatch.js")).href);
  const listeners = {};
  const settings = { language: "en", ui_texts: {}, ui_values: {} };
  const els = {};
  const closeBtn = (els["cam-close"] = fakeEl({ "data-i18n-aria": "close" }));
  const pauseBtn = (els["cam-pause-btn"] = fakeEl({ "data-i18n-title": "recBarPause" }));
  const sandbox = {
    console, navigator: { language: "en-US", mediaDevices: { enumerateDevices: async () => [], getUserMedia: async () => { throw new Error("none"); } } },
    setTimeout, clearTimeout, setInterval, clearInterval,
    document: {
      documentElement: {},
      documentElement: {},
      getElementById: (id) => (els[id] ||= fakeEl()),
      querySelector: () => fakeEl(),
      createElement: () => fakeEl(),
      querySelectorAll: (sel) => (sel === "[data-i18n-title]" ? [pauseBtn] : sel === "[data-i18n-aria]" ? [closeBtn] : []),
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
        if (cmd === "get_settings") return JSON.parse(JSON.stringify(settings));
        if (cmd === "default_recording_dir") return "D:/default";
        return null;
      },
    },
    event: { listen: (name, fn) => { listeners[name] = fn; return Promise.resolve(() => {}); } },
    webviewWindow: { getCurrentWebviewWindow: () => ({ startDragging() {}, close() {} }) },
  };
  vm.createContext(sandbox);
  vm.runInContext(code, sandbox, { filename: "camera.js" });

  const tick = (ms = 200) => new Promise((r) => setTimeout(r, ms));
  const { I18N } = require("../i18n_load.js");
  const problems = [];
  const expect = (label, got, want) => {
    if (got !== want) problems.push(`${label}: got ${JSON.stringify(got)}, want ${JSON.stringify(want)}`);
  };

  await tick();
  expect("start (en): start button", els["cam-start-btn"].textContent, I18N.en.cameraStart);
  expect("start (en): close name", closeBtn.getAttribute("aria-label"), I18N.en.close);
  expect("start (en): silent option", els["cam-audio-select"].options[0] && els["cam-audio-select"].options[0].textContent, I18N.en.cameraAudioNone);

  // The permission answer arrives, no device exists, so the "no camera" notice shows.
  if (listeners["camera-permission-ready"]) listeners["camera-permission-ready"]();
  await tick();
  // A notice shown on the idle status strip (take kept, write failed) survives a language switch.
  els["cam-status-text"].textContent = "take kept at C:/rec/x.webm";
  settings.language = "de";
  expect("language-changed listener registered", typeof listeners["language-changed"], "function");
  if (listeners["language-changed"]) listeners["language-changed"]("de");
  await tick(500);
  expect("after the switch (de): start button", els["cam-start-btn"].textContent, I18N.de.cameraStart);
  expect("after the switch (de): audio label", els["cam-audio-label"].textContent, I18N.de.cameraAudioSource);
  expect("after the switch (de): close aria-label", closeBtn.getAttribute("aria-label"), I18N.de.close);
  expect("after the switch (de): pause title", pauseBtn.title, I18N.de.recBarPause);
  expect("after the switch (de): silent option", els["cam-audio-select"].options[0] && els["cam-audio-select"].options[0].textContent, I18N.de.cameraAudioNone);
  expect("after the switch (de): idle status notice kept", els["cam-status-text"].textContent, "take kept at C:/rec/x.webm");
  expect("after the switch (de): no-device text", els["cam-no-device"].textContent, I18N.de.cameraNoDevice);

  // A recording folder chosen elsewhere reaches the open window; the microphone pick stays.
  expect("start: default folder", els["cam-folder-path"].textContent, "D:/default");
  els["cam-audio-select"].value = "mic-2";
  settings.ui_texts.recordingDir = "E:/takes";
  expect("settings-changed listener registered", typeof listeners["settings-changed"], "function");
  if (listeners["settings-changed"]) listeners["settings-changed"]();
  await tick();
  expect("after settings-changed: folder", els["cam-folder-path"].textContent, "E:/takes");
  expect("after settings-changed: tooltip", els["cam-folder-path"].title, "E:/takes");
  expect("after settings-changed: microphone kept", els["cam-audio-select"].value, "mic-2");

  await bootRace(code, sandbox, i18n, I18N, expect);

  finished();
  if (problems.length) {
    console.error("camera_lang_check: FAILED\n  " + problems.join("\n  "));
    process.exit(1);
  }
  console.log("camera_lang_check: ok");
  process.exit(0);
}
main().catch((e) => { console.error(e); process.exit(1); });
