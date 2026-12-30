// Satellite-window fixes (video editor, recording tools, variables, ...): each section runs the
// real extracted source of the function in a vm, or reads the one source line that carries the fix.
// UI_CHECK_DIR points the test at another copy of ui/ (to prove it fails on older code).
// Run:  node tests/ui/satellite_fixes_check.js      Exit: 0 = clean, 1 = problems.
const fs = require("fs");
const path = require("path");
const vm = require("vm");

const uiDir = process.env.UI_CHECK_DIR || path.join(__dirname, "..", "..", "ui");
const read = (name) => fs.readFileSync(path.join(uiDir, name), "utf8").replace(/\r\n/g, "\n");
const sources = require("../ui_sources.json");
// The video editor and the screenshot editor are split into several modules; their checks read the parts as one text.
const readParts = (names) => names.filter((n) => fs.existsSync(path.join(uiDir, n))).map(read).join("\n");
const readVideo = () => readParts(sources.video_window_modules.filter((n) => n === "video.js" || /^video(Core|Texts|Ops|Timeline|Playback|EditPanel|Panels|Keyboard|Events)\.js$/.test(n)));
const readSnipEditor = () => readParts(sources.main_window_modules.filter((n) => /^snipEditor.*\.js$/.test(n)));
function extractBlock(src, marker) {
  const start = src.indexOf(marker);
  if (start === -1) throw new Error(`could not find (text changed?): ${marker}`);
  const braceStart = src.indexOf("{", src.indexOf(")", start));
  let depth = 0;
  for (let i = braceStart; i < src.length; i++) {
    if (src[i] === "{") depth++;
    else if (src[i] === "}" && --depth === 0) return src.slice(start, i + 1);
  }
  throw new Error(`unbalanced braces after: ${marker}`);
}
const problems = [];
const check = (ok, what) => { if (!ok) problems.push(what); };
const pending = [];
const later = (fn) => { pending.push(fn().catch((e) => problems.push(String(e.message || e)))); };
const section = (fn) => { try { fn(); } catch (e) { problems.push(String(e.message || e)); } };
const run = (code, sandbox) => { vm.createContext(sandbox); vm.runInContext(code, sandbox); return sandbox; };

// A list rebuilt under a resting pointer raises mouse events; only a real move may select.
function loadPointerHelper(sandbox) {
  const shared = read("floatShared.js");
  const from = shared.indexOf("let pointerAt");
  if (from >= 0) vm.runInContext(shared.slice(from, shared.indexOf("\n}\n", from) + 2).replace("export ", ""), sandbox);
}
function checkPointer(rows, select, what) {
  const at = (row, x) => { for (const t of ["mouseenter", "mousemove"]) row.on[t]?.({ screenX: x, screenY: 5 }); };
  const selected = () => rows.map((r) => r.attrs["aria-selected"]).join();
  select(0);
  const first = selected();
  at(rows[1], 5);
  at(rows[1], 5);
  check(selected() === first, what + ": a resting pointer leaves the keyboard selection alone");
  at(rows[1], 6);
  check(rows[1].attrs["aria-selected"] === "true", what + ": a moving pointer selects the row under it");
}

// Batch export: two sources that map to the same output name get distinct names.
section(() => {
  const src = read("recordingTools.js");
  const sb = run(extractBlock(src, "export function batchDestNames(").replace("export ", ""), {});
  const names = sb.batchDestNames(["rec.mp4", "rec.mkv", "REC.webm", "other.mp4"], "mp4");
  check(names[0] === "rec.mp4", "the first file keeps its plain name");
  check(new Set(names.map((n) => n.toLowerCase())).size === names.length, "every batch output name is unique");
  check(names[1] === "rec (2).mp4" && names[2] === "REC (3).mp4", "later clashes get a numbered suffix");
  check(names[3] === "other.mp4", "a file without a clash keeps its name");
  check(/batchDestNames\(names, format, batchReservedNames\(dir, destDir, names\)\)/.test(src), "the batch export builds its destinations with batchDestNames and the reserved source names");
  // Back into the source folder with an unchanged format: no output may take its own source's name.
  const sb2 = run(extractBlock(src, "export function batchDestNames(").replace("export ", "") + extractBlock(src, "export function batchReservedNames(").replace("export ", ""), {});
  const reserved = sb2.batchReservedNames("D:\\Rec\\", "d:/rec", ["a.mp4", "b.mkv"]);
  check(reserved.length === 2, "the same folder in another spelling reserves the source names");
  check(sb2.batchReservedNames("D:\\Rec", "D:\\Other", ["a.mp4"]).length === 0, "another folder reserves nothing");
  const back = sb2.batchDestNames(["a.mp4", "b.mkv"], "mp4", reserved);
  check(back[0] === "a (2).mp4" && back[1] === "b.mp4", "an export into the source folder never overwrites a source: " + JSON.stringify(back));
});

// Video editor: a second "load" request queued behind the first confirm must not discard the
// edit state of the source the first request just loaded.
later(async () => {
  const src = readVideo();
  let handler = null;
  const discards = [];
  const gates = [];
  const sb = {
    listen: (name, fn) => { if (name === "video-editor-load") handler = fn; },
    VE: { src: "A.mp4", ops: [1], dirty: true },
    hasEdits: () => true,
    t: (k) => k,
    stopEditStateAutosave: () => {},
    invoke: async (cmd, args) => { if (cmd === "discard_edit_state") discards.push(args.target); },
    confirmDialog: () => new Promise((resolve) => gates.push(resolve)),
    askUnsavedEdits: async () => ((await sb.confirmDialog()) ? "discard" : "stay"),
    loadRecording: (p) => { sb.VE.src = p; sb.VE.ops = []; sb.VE.dirty = false; },
  };
  run(extractBlock(src, 'listen("video-editor-load", async (e)') + ");", sb);
  const first = handler({ payload: "B.mp4" });
  const second = handler({ payload: "C.mp4" });
  gates[0](true);
  await first;
  gates[1](true);
  await second;
  check(discards.length === 1 && discards[0] === "A.mp4", `only the replaced source loses its edit state (got ${JSON.stringify(discards)})`);
  check(sb.VE.src === "C.mp4", "the last confirmed request is the one that ends up loaded");
});

// Video editor source switch: what the opener is answered, and what happens to the old draft.
later(async () => {
  const src = readVideo();
  const drive = async (payload, state, choice) => {
    let handler = null;
    const seen = { acks: [], loads: [], panels: [], cameras: [], saves: 0 };
    const sb = {
      listen: (name, fn) => { if (name === "video-editor-load") handler = fn; },
      VE: Object.assign({ src: "A.mp4", ops: [], dirty: false, dur: 1000, w: 640, loadGen: 1 }, state),
      stopEditStateAutosave: () => {},
      saveEditStateNow: async () => { seen.saves += 1; return true; },
      hasEdits: () => sb.VE.ops.length > 0,
      askUnsavedEdits: async () => choice,
      showPanel: (id) => seen.panels.push(id),
      addAlignedCameraOverlay: (p) => seen.cameras.push(p),
      invoke: async (cmd, args) => { if (cmd === "video_editor_load_ack") seen.acks.push(args.state); },
      loadRecording: (p) => seen.loads.push(p),
    };
    run(extractBlock(src, 'listen("video-editor-load", async (e)') + ");", sb);
    await handler({ payload: Object.assign({ request_id: 7 }, payload) });
    return seen;
  };
  const edited = { ops: [1], dirty: true };
  const stay = await drive({ path: "B.mp4" }, edited, "stay");
  check(stay.acks.join() === "asking,refused" && !stay.loads.length, `switch, stay: ${JSON.stringify(stay)}`);
  const exp = await drive({ path: "B.mp4" }, edited, "export");
  check(exp.acks.join() === "asking,refused" && !exp.loads.length && exp.panels.join() === "ve-panel-export", `switch, export: ${JSON.stringify(exp)}`);
  const none = await drive({ path: "" }, {}, "stay");
  check(none.acks.join() === "refused" && !none.loads.length, `switch, empty path: ${JSON.stringify(none)}`);
  const same = await drive({ path: "A.mp4", overlay_path: "cam.mp4" }, {}, "stay");
  check(same.acks.join() === "accepted" && !same.loads.length && same.cameras.join() === "cam.mp4", `switch, same recording: ${JSON.stringify(same)}`);
  const undone = await drive({ path: "B.mp4" }, { ops: [], dirty: true }, "stay");
  check(undone.saves === 1 && undone.acks.join() === "accepted" && undone.loads.join() === "B.mp4", `switch with every edit undone drops the old draft: ${JSON.stringify(undone)}`);
  const clean = await drive({ path: "B.mp4" }, {}, "stay");
  check(clean.saves === 0 && clean.loads.join() === "B.mp4", `switch from an untouched recording: ${JSON.stringify(clean)}`);
});

// Overlay "Change file": the commit after the picker/probe is skipped when the overlay was removed
// or another recording was loaded meanwhile.
section(() => {
  const src = read("videoOverlays.js");
  const sb = { VE: { loadGen: 3, ops: [{ id: "o1" }] } };
  const line = src.slice(src.indexOf("export const overlayStillInEditor")).split("\n")[0].replace("export ", "");
  vm.createContext(sb);
  sb.overlayStillInEditor = vm.runInContext(line + "\noverlayStillInEditor", sb);
  check(sb.overlayStillInEditor({ id: "o1" }, 3) === true, "an overlay still in the same recording may be committed");
  check(sb.overlayStillInEditor({ id: "o1" }, 2) === false, "another recording was loaded: no commit");
  check(sb.overlayStillInEditor({ id: "o2" }, 3) === false, "the overlay was removed: no commit");
  const guards = src.match(/const gen = VE\.loadGen;\n\s+const path = await pickPath\(\w+_PICK\(\)\);\n\s+if \(!path \|\| !overlayStillInEditor\(op, gen\)\) return;/g) || [];
  check(guards.length === 2, "both Change file handlers re-check the overlay after the picker");
  check(/probe_extra_video_source[^\n]*\n\s+if \(!overlayStillInEditor\(op, gen\)\) return;/.test(src), "the video handler re-checks after the probe");
});

// Video editor opened without a source: the "no recording" message waits for the texts and the
// label's translation hook follows it, so a language pass cannot turn it back into "Loading".
section(() => {
  const src = readVideo();
  const at = src.indexOf('await loadRecording(path, originDir, overlayPath);');
  const tail = src.slice(at, at + 700);
  check(/await textsReady;[\s\S]*dataset\.i18n = "veNoRecording"[\s\S]*t\("veNoRecording"\)/.test(tail), "the empty-window message waits for the texts and re-points its i18n hook");
  check(/ve-stage-msg"\)\.dataset\.i18n = "veLoading"/.test(read("videoLoad.js")), "loading a recording restores the loading label's hook");
});

// Video editor: a format change keeps the destination the user chose and swaps only the extension.
section(() => {
  const src = readVideo();
  const line = src.slice(src.indexOf("export const withExtension")).split("\n")[0].replace("export ", "");
  const sb = {};
  vm.createContext(sb);
  sb.withExtension = vm.runInContext(line + "\nwithExtension", sb);
  check(sb.withExtension("D:\\clips\\talk.mp4", "webm") === "D:\\clips\\talk.webm", "the extension is swapped, folder and name stay");
  check(sb.withExtension("D:\\my.clips\\talk", "gif") === "D:\\my.clips\\talk.gif", "a dot in a folder name is not an extension");
  check(sb.withExtension("D:\\clips\\a.b.mkv", "mp4") === "D:\\clips\\a.b.mp4", "only the last extension is replaced");
  check(!src.includes('if (id === "ve-export-format") VE.destOverride = null;') &&/VE\.destOverride = withExtension\(VE\.destOverride/.test(src), "the format dropdown no longer clears the chosen destination");
});

// Only the backend's exact "cancelled" answer is a user cancel; a failure whose text merely
// mentions "cancel" (a file name, an ffmpeg line) still shows the error with its details.
section(() => {
  check(!/raw\.includes\("cancel"\)/.test(read("videoExport.js")) && /raw\.trim\(\) === "cancelled"/.test(read("videoExport.js")), "the video export treats only the exact cancelled answer as a cancel");
  check(!/raw\.includes\("cancel"\)/.test(read("capture.js")) && /raw\.trim\(\) === "cancelled"/.test(read("capture.js")), "the recording conversion treats only the exact cancelled answer as a cancel");
});

// Video editor timeline: "Add cut" clears the selection before the redraw, and the ruler labels
// of a recording of 100 minutes or more keep their full minutes.
section(() => {
  const src = readVideo();
  const code = ["export const pad", "export function fmtTime(", "export function rulerLabel("]
    .map((m) => (m.includes("(") ? extractBlock(src, m) : src.slice(src.indexOf(m)).split("\n")[0].replace(/;$/, "") + ";").replace("export ", ""))
    .join("\n");
  const sb = {};
  vm.createContext(sb);
  sb.rulerLabel = vm.runInContext(code + "\nrulerLabel", sb);
  check(sb.rulerLabel(125000, false) === "02:05" && sb.rulerLabel(125250, true) === "02:05.250", "ruler labels keep their short and fine forms");
  check(sb.rulerLabel(100 * 60000 + 5000, false) === "100:05", "a ruler label past 100 minutes is not cut short");
  check(sb.rulerLabel(100 * 60000, true) === "100:00.000", "a fine ruler label past 100 minutes is whole");
  const add = extractBlock(src, "export function cutSelection(");
  check(add.indexOf("VE.sel = null") !== -1 && add.indexOf("VE.sel = null") < add.indexOf("pushOp("), "Add cut clears the selection before pushOp redraws the timeline");
});

// Loading another recording stops every inserted-video preview node before the layer is emptied.
section(() => {
  const src = read("videoPreview.js");
  class FakeVideo { constructor() { this.paused = false; this.src = "x"; this.loads = 0; } pause() { this.paused = true; } removeAttribute() { this.src = null; } load() { this.loads++; } }
  const vid = new FakeVideo();
  const layer = { innerHTML: "<video>" };
  const sb = { HTMLVideoElement: FakeVideo, VE: { liveEls: new Map([["a", vid], ["b", { tag: "img" }]]) } };
  const fn = extractBlock(src, "function releaseLiveEl(") + "\n" + extractBlock(src, "export function clearLiveOverlays(").replace("export ", "");
  vm.createContext(sb);
  sb.clearLiveOverlays = vm.runInContext(fn + "\nclearLiveOverlays", sb);
  sb.clearLiveOverlays(layer);
  check(vid.paused && vid.src === null && vid.loads === 1, "an inserted video node is paused and released");
  check(sb.VE.liveEls.size === 0 && layer.innerHTML === "", "the map and the layer are emptied");
  check(/clearLiveOverlays\(\$\("ve-overlay-live"\)\)/.test(readVideo()), "loading another source uses the helper");
});

// Closing the screenshot editor gives the full-size canvases back (base, live, marker layer).
section(() => {
  const draw = read("snipDraw.js");
  const sb = { document: { createElement: () => ({ width: 10, height: 10 }) }, SE: { w: 10, h: 10 } };
  vm.createContext(sb);
  const body = draw.slice(draw.indexOf("let snipEditMarkerTmp = null;"), draw.indexOf("function snipEditDrawMarkerOp(") + 40);
  const code = body.replace(/function snipEditDrawMarkerOp\([\s\S]*$/, "") + "\nfunction grab() { return snipEditMarkerTmp = document.createElement('canvas'); }";
  vm.runInContext(code + "\nthis.release = snipEditReleaseMarkerLayer; this.grab = grab;", sb);
  sb.release();
  const tmp = sb.grab();
  sb.release();
  check(tmp.width === 0 && tmp.height === 0, "the marker stroke layer shrinks to nothing");
  const ed = readSnipEditor();
  const close = extractBlock(ed, "function snipEditClose(");
  check(/snipEditBaseCv\.width = 0;[\s\S]*snipEditLiveCv\.height = 0;[\s\S]*snipEditReleaseMarkerLayer\(\)/.test(close), "closing the editor empties the base and live canvases and the marker layer");
});

// Camera window: a device change refreshes the microphone list, and restarts the preview only
// when the picked microphone vanished or the stream is dead.
later(async () => {
  const src = read("camera.js");
  check(/navigator\.mediaDevices\?\.addEventListener\?\.\("devicechange", onMediaDevicesChanged\)/.test(src), "the camera window listens for devicechange");
  const live = { active: true, getVideoTracks: () => [{ readyState: "live" }] };
  const make = (before, after, stream) => {
    const calls = { list: 0, preview: 0 };
    const sb = {
      permissionReady: true, settingsReady: true, stream, recorder: null,
      audioSelect: { value: before },
      populateAudioDevices: async () => { calls.list++; sb.audioSelect.value = after; },
      refreshPreview: () => { calls.preview++; },
    };
    vm.createContext(sb);
    vm.runInContext(extractBlock(src, "async function onMediaDevicesChanged(").replace("async function onMediaDevicesChanged", "sb_fn = async function"), Object.assign(sb, { sb_fn: null }));
    return { sb, calls };
  };
  let m = make("mic1", "mic1", live);
  await m.sb.sb_fn();
  check(m.calls.list === 1 && m.calls.preview === 0, "an unrelated device change only rebuilds the list");
  m = make("mic1", "", live);
  await m.sb.sb_fn();
  check(m.calls.preview === 1, "an unplugged picked microphone restarts the preview");
  m = make("", "", { active: false });
  await m.sb.sb_fn();
  check(m.calls.preview === 1, "a dead stream restarts the preview");
  m = make("", "", null);
  m.sb.permissionReady = false;
  await m.sb.sb_fn();
  check(m.calls.list === 0, "nothing happens before the first preview is allowed");
  m = make("mic1", "", live);
  m.sb.recorder = { state: "recording" };
  await m.sb.sb_fn();
  check(m.calls.list === 0 && m.calls.preview === 0, "a running take keeps its devices when one is unplugged");
});

// Floating pill: switching a playing video to an image or text is the app's pause, not the
// user's, and a new video source forgets an older user pause.
later(async () => {
  const src = read("floating.js");
  const start = src.indexOf("let appPause = false;");
  const code = src.slice(start, src.indexOf("function pauseByApp()", start)) + extractBlock(src, "function pauseByApp(");
  const listeners = {};
  const videoEl = {
    paused: false,
    addEventListener: (n, fn) => { listeners[n] = fn; },
    pause() { if (!this.paused) { this.paused = true; Promise.resolve().then(() => listeners.pause()); } },
  };
  const sb = {};
  vm.createContext(sb);
  sb.videoEl = videoEl;
  vm.runInContext(code + "\nthis.pauseByApp = pauseByApp; this.state = () => userPaused;", sb);
  sb.pauseByApp();
  await Promise.resolve(); await Promise.resolve();
  check(sb.state() === false, "an app pause does not count as a user pause");
  const plain = src.slice(src.indexOf("pill.classList.remove(\"has-image\");") - 400, src.indexOf("pill.classList.remove(\"has-image\");"));
  check(!/videoEl\.pause\(\);/.test(plain) && /pauseByApp\(\);/.test(plain), "the text pill branch pauses through the app pause");
  check(/videoEl\.classList\.add\("hidden"\);\n\s+pauseByApp\(\);/.test(src), "the image branch pauses through the app pause");
  check(/videoEverPlayed = false;[^\n]*\n\s+userPaused = false;/.test(src), "a new video source resets the user pause");
});

// Number field: a held "+" stops at the limit instead of repeating change events forever.
section(() => {
  const src = read("floatShared.js");
  const code = extractBlock(src, "function stepBy(") + "\n" + extractBlock(src, "function armHold(");
  const timers = [];
  const el = { value: "8", min: "0", max: "10", step: "1", changes: 0, dispatchEvent() { this.changes++; return true; } };
  const sb = {
    el, bigStep: 0, Event: function Event() {},
    liveStep: () => 1,
    clampVal: (v) => Math.min(10, Math.max(0, v)),
    setTimeout: (fn) => { timers.push({ fn, interval: false, live: true }); return timers.length; },
    setInterval: (fn) => { timers.push({ fn, interval: true, live: true }); return timers.length; },
    clearTimeout: (id) => { if (timers[id - 1]) timers[id - 1].live = false; },
    clearInterval: (id) => { if (timers[id - 1]) timers[id - 1].live = false; },
  };
  vm.createContext(sb);
  vm.runInContext(code + "\nthis.armHold = armHold;", sb);
  const handlers = {};
  let captured = 0;
  const btn = { disabled: false, setPointerCapture: () => { captured++; }, addEventListener: (n, fn) => { handlers[n] = fn; } };
  sb.armHold(btn, 1);
  handlers.pointerdown({ button: 0, shiftKey: false, pointerId: 1 });
  check(captured === 1, "pressing a step button captures the pointer");
  timers[0].fn(); // the hold delay elapsed: the repeat starts
  const rep = timers[1];
  for (let i = 0; i < 6 && rep.live; i++) rep.fn();
  check(el.value === "10", `the held value ends at the maximum (got ${el.value})`);
  check(rep.live === false, "the repeat stops once a step changes nothing");
  check(el.changes <= 4, `no change event is sent for an unchanged value more than once (got ${el.changes})`);
  check(typeof handlers.lostpointercapture === "function", "losing the capture also ends the hold");
});

// Number field preset list: a row also reacts to click (Enter or Space), the selected row takes
// the focus on open, and a keyboard close hands the focus back to the list button.
section(() => {
  const src = read("floatShared.js");
  const mkEl = () => {
    const e = { handlers: {}, children: [], cls: new Set(), focused: 0, removed: false, parentNode: null };
    e.addEventListener = (n, fn) => { e.handlers[n] = fn; };
    e.appendChild = (c) => { e.children.push(c); c.parentNode = e; return c; };
    e.classList = { add: (c) => e.cls.add(c), contains: (c) => e.cls.has(c) };
    e.querySelector = (sel) => e.children.find((c) => c.cls.has(sel.slice(1))) || null;
    Object.defineProperty(e, "firstElementChild", { get: () => e.children[0] || null });
    e.focus = () => { e.focused++; sb.document.activeElement = e; };
    e.contains = (n) => n === e || e.children.includes(n);
    e.remove = () => { e.removed = true; };
    e.getBoundingClientRect = () => ({});
    return e;
  };
  const el = { value: "50", changes: 0, dispatchEvent() { this.changes++; return true; } };
  const listBtn = mkEl();
  const body = mkEl();
  const sb = { document: { createElement: mkEl, body, activeElement: null }, el, listBtn, presets: [25, 50, 100], clampVal: (v) => v, placePopover: () => {}, Event: function Event() {}, activeNumPop: null, activeNumPopTrigger: null };
  vm.createContext(sb);
  const closeFn = extractBlock(src, "function closeActiveNumPop(");
  const openFn = extractBlock(src, 'listBtn.addEventListener("click", () =>');
  vm.runInContext(closeFn + "\nthis.closeActiveNumPop = closeActiveNumPop;\nthis.open = () => {" + openFn.replace(/^listBtn\.addEventListener\("click", \(\) => \{/, "").replace(/\}\)?;?$/, "") + "};", sb);
  sb.open();
  const pop = body.children[0];
  const rows = pop.children;
  check(rows.length === 3 && rows[1].focused === 1, "the selected preset row takes the focus on open");
  rows[2].handlers.click();
  check(el.value === "100" && el.changes === 1, "Enter or Space on a row (a click) picks the preset");
  check(pop.removed && listBtn.focused === 1, "the list closes and the focus returns to the list button");
  rows[2].handlers.click();
  check(el.changes === 1, "a pointerdown followed by its click picks only once");
});

section(() => {
  const src = read("folder.js");
  const replies = [];
  const sb = { folderId: "f", state: null, watchVault: async () => {}, invoke: () => new Promise((r) => replies.push(r)), renderIcon() {}, markSelectedSize() {}, menuEl: {}, open: "closed", reflow: async () => {} };
  vm.createContext(sb);
  vm.runInContext("var loadSeq = 0;\n" + extractBlock(src, "async function loadState(") + "\nthis.loadState = loadState;", sb);
  later(async () => {
    const first = sb.loadState();
    const second = sb.loadState();
    replies[1]({ scale: 1, members: ["new"] });
    await second;
    replies[0]({ scale: 1, members: ["old"] });
    await first;
    check(sb.state && sb.state.members[0] === "new", "an older state reply that lands last does not replace the newer one");
  });
});

section(() => {
  const src = read("snip.js");
  const calls = [];
  const mkBtn = () => { const b = { handlers: {}, classList: { add() {}, remove() {} }, style: {}, setAttribute() {}, addEventListener(n, f) { b.handlers[n] = f; } }; return b; };
  const buttons = [];
  const sb = {
    pickHistory: ["#ff0000"], pickMode: true, pickBusy: false, pickFmt: "hex", cur: { x: 1, y: 1 }, picks: 0, sessionSeq: 0,
    historyEl: { innerHTML: "", classList: { toggle() {} }, appendChild: (b) => buttons.push(b) },
    document: { createElement: () => mkBtn() },
    hexToRgb: () => [255, 0, 0], formatColor: () => "#ff0000",
    invoke: async (cmd) => { calls.push(cmd); return true; },
    pickHere() { sb.picks++; }, saveZoom() {}, setCur() {}, setZoom() {}, setTimeout: () => 0,
    NUDGE: {}, ZOOM_KEYS: {},
    window: { addEventListener: (n, f) => { sb.onKey = f; } },
  };
  vm.createContext(sb);
  vm.runInContext([extractBlock(src, "function renderHistory("), extractBlock(src, 'window.addEventListener("keydown"') + ");", "renderHistory();"].join(String.fromCharCode(10)), sb);
  const swatch = buttons[0];
  const evt = (extra) => Object.assign({ key: "Enter", preventDefault() { this.prevented = true; }, stopPropagation() {} }, extra);
  const onSwatch = evt({ target: { closest: (sel) => (sel === ".pick-history-item" ? swatch : null) } });
  sb.onKey(onSwatch);
  check(sb.picks === 0 && !onSwatch.prevented, "Enter on a focused history swatch does not pick the crosshair pixel");
  sb.onKey(evt({ target: { closest: () => null } }));
  check(sb.picks === 1, "Enter elsewhere still picks the crosshair pixel");
  later(async () => {
    swatch.handlers.click(evt({ detail: 0 }));
    await Promise.resolve();
    check(calls.includes("copy_text"), "a keyboard click on a swatch copies that swatch");
    calls.length = 0;
    swatch.handlers.click(evt({ detail: 1 }));
    await Promise.resolve();
    check(calls.length === 0, "a mouse click does not copy a second time after mouseup");
  });
});

section(() => {
  const src = read("snip.js");
  const toggles = [];
  const sb = {
    busy: false, start: { x: 10, y: 5 }, lastMove: { clientX: 80, clientY: 90 }, moveRaf: 1,
    sizeLabel: { textContent: "", classList: { toggle: (c, on) => toggles.push([c, on]) } },
    setRegion() {}, toImg: (x, y) => ({ x, y }), windowAt: () => null, fullDim() {}, WIN_RADIUS: 0,
  };
  vm.createContext(sb);
  vm.runInContext(extractBlock(src, "function onMove(") + "; this.onMove = onMove;", sb);
  sb.onMove();
  check(toggles.length === 1 && toggles[0][0] === "inside" && toggles[0][1] === true, "a drag whose box starts in the top 27 px puts the size label inside the box");
  sb.start = { x: 10, y: 60 }; sb.lastMove = { clientX: 80, clientY: 90 }; toggles.length = 0;
  sb.onMove();
  check(toggles.length === 1 && toggles[0][1] === false, "a drag below the top strip keeps the label above the box");
  check(/\.snip-size\.inside\s*\{[^}]*top:\s*4px/.test(fs.readFileSync(path.join(uiDir, "styles", "snip.css"), "utf8")), "the inside placement exists in the stylesheet");
});

section(() => {
  const html = read("video.html");
  const tag = (html.match(/<div id="confirm-modal"[^>]*>/) || [""])[0];
  check(/aria-labelledby="confirm-title"/.test(tag) && /aria-describedby="confirm-msg"/.test(tag), "the video window confirm dialog is named and described");
});

section(() => {
  // Each satellite window sets its page language where it loads its texts (the loaders run
  // inside promise chains at boot, so the source is the checkable surface).
  for (const f of ["camera.js", "floating.js", "folder.js", "launcher.js", "recbar.js", "snip.js", "vars.js", "tray.js"]) {
    check(/document\.documentElement\.lang\s*=/.test(read(f)), f + " sets the page language");
  }
});

section(() => {
  const src = read("launcher.js");
  const mkEl = () => {
    const e = { attrs: {}, children: [], dataset: {}, style: { setProperty() {} }, cls: new Set() };
    e.setAttribute = (k, v) => { e.attrs[k] = String(v); };
    e.removeAttribute = (k) => { delete e.attrs[k]; };
    e.getAttribute = (k) => e.attrs[k];
    e.appendChild = (c) => { e.children.push(c); return c; };
    e.on = {};
    e.addEventListener = (t, f) => { e.on[t] = f; };
    e.scrollIntoView = () => {};
    e.classList = { add: (c) => e.cls.add(c), remove: (c) => e.cls.delete(c), toggle: (c, on) => (on ? e.cls.add(c) : e.cls.delete(c)) };
    Object.defineProperty(e, "innerHTML", { get: () => "", set: () => { e.children = []; } });
    return e;
  };
  const searchEl = mkEl();
  const resultsEl = mkEl();
  const emptyEl = mkEl();
  const rowsData = [{ id: "a", name: "A", text: "x" }, { id: "b", name: "B", text: "y" }];
  const sb = {
    searchEl, resultsEl, emptyEl, active: -1, TXT: {}, PREVIEW_LEN: 80,
    document: { createElement: mkEl },
    defaultList: () => rowsData, matchList: () => rowsData, varPreview: (x) => x, mdPlain: (x) => x, select() {},
  };
  searchEl.value = "";
  vm.createContext(sb);
  vm.runInContext([extractBlock(src, "function renderRow("), extractBlock(src, "function render("), extractBlock(src, "function syncActiveDescendant("), extractBlock(src, "function setActive("), "this.render = render; this.setActive = setActive;"].join(String.fromCharCode(10)), sb);
  loadPointerHelper(sb);
  sb.render();
  const rows = resultsEl.children;
  check(rows.length === 2 && rows.every((r) => r.attrs.role === "option" && r.id), "result rows are options with an id");
  check(rows[0].attrs["aria-selected"] === "true" && searchEl.attrs["aria-activedescendant"] === rows[0].id, "the first row is selected and referenced by the search field");
  sb.setActive(1);
  check(rows[0].attrs["aria-selected"] === "false" && rows[1].attrs["aria-selected"] === "true" && searchEl.attrs["aria-activedescendant"] === rows[1].id, "moving the highlight updates aria-selected and aria-activedescendant");
  checkPointer(rows, sb.setActive, "launcher");
  const html = read("launcher.html");
  check(/id="results"[^>]*role="listbox"/.test(html) && /id="search"[^>]*aria-controls="results"/.test(html), "the launcher markup has the listbox and its controlling field");
  check(/searchEl\.setAttribute\("aria-label"/.test(src), "the search field gets an accessible name");
});

section(() => {
  const src = read("folder.js");
  const mkEl = () => {
    const e = { attrs: {}, children: [], dataset: {}, style: {}, className: "", textContent: "" };
    e.setAttribute = (k, v) => { e.attrs[k] = String(v); };
    e.appendChild = (c) => { e.children.push(c); return c; };
    e.querySelectorAll = () => [];
    return e;
  };
  const gridEl = mkEl();
  const sb = {
    gridEl, TILE: 72, GAP: 8, PAD: 10, state: { scale: 1, members: [{ id: "m1", name: "Greeting", variants: [1, 2] }] },
    TXT: { copied: "Copied" }, rotateBadgeOn: true, rotateInfo: new Map(), px: (n) => n + "px",
    rotateBadgeLabel: () => "2/5", primeMemberRotate() {}, paintFace() {}, fitText() {}, fitFaceName() {},
    gridSize: () => ({ cols: 1 }), document: { createElement: mkEl },
  };
  vm.createContext(sb);
  vm.runInContext(extractBlock(src, "function renderGrid(") + "; this.renderGrid = renderGrid;", sb);
  sb.renderGrid();
  const tile = gridEl.children[0];
  const badge = tile.children.find((c) => c.className === "rotate-badge");
  const ok = tile.children.find((c) => c.className === "member-ok");
  check(tile.attrs["aria-label"] === "Greeting", "the member tile is named by the prompt only");
  check(badge && badge.attrs["aria-hidden"] === "true" && ok && ok.attrs["aria-hidden"] === "true", "the rotate badge and the copied hint stay out of the accessible name");
});

// A cached rotation badge is peeked again once the entries or the mode differ, and only then.
for (const [file, marker, cache] of [["tiles.js", "export function primeRotateState(", "rotateState"], ["folder.js", "function primeMemberRotate(", "rotateInfo"]]) {
  later(async () => {
    const shared = read("floatShared.js");
    let peeks = 0;
    const sb = {
      [cache]: new Map(), rotateReqs: new Map(), rotateSigs: new Map(), gridEl: { querySelector: () => null },
      document: { querySelectorAll: () => [] }, CSS: { escape: (s) => s }, rotateBadgeLabel: () => "",
      invoke: async () => { peeks++; return { index: 0, pos: 1, total: peeks + 1, text: "a" }; },
    };
    vm.createContext(sb);
    vm.runInContext([extractBlock(shared, "export function rotationSignature("), extractBlock(read(file), marker)].join("\n").replace(/export /g, "") +
      `\nthis.prime = ${marker.split(" ").pop().replace("(", "")};`, sb);
    const prime = async (p) => { sb.prime(p); await new Promise((r) => setImmediate(r)); };
    await prime({ id: "r", text: "a", variants: ["b"] });
    await prime({ id: "r", text: "a", variants: ["b"] });
    check(peeks === 1, `${file}: an unchanged prompt keeps its cached rotation state (peeks ${peeks})`);
    await prime({ id: "r", text: "a", variants: ["b", "c"] });
    await prime({ id: "r", text: "a", variants: ["b", "c"], rotate_mode: "random" });
    await prime({ id: "r", text: "z", variants: ["b", "c"], rotate_mode: "random" });
    check(peeks === 4 && sb[cache].get("r").total === 5, `${file}: changed entries or mode are peeked again (peeks ${peeks})`);
  });
}

section(() => {
  const src = read("tray.js");
  const mkEl = () => {
    const e = { attrs: {}, children: [], dataset: {}, style: {}, className: "", textContent: "" };
    e.setAttribute = (k, v) => { e.attrs[k] = String(v); };
    e.removeAttribute = (k) => { delete e.attrs[k]; };
    e.appendChild = (c) => { e.children.push(c); return c; };
    e.on = {};
    e.addEventListener = (t, f) => { e.on[t] = f; };
    e.scrollIntoView = () => {};
    const set = new Set();
    e.classList = { add: (c) => set.add(c), remove: (c) => set.delete(c) };
    Object.defineProperty(e, "innerHTML", { get: () => "", set: () => { e.children = []; } });
    return e;
  };
  const rowsEl = mkEl();
  const searchEl = mkEl();
  const sb = { rowsEl, searchEl, rows: [], active: -1, document: { createElement: mkEl }, activate() {}, iconEl: () => null, actionIcon: () => null };
  vm.createContext(sb);
  vm.runInContext([extractBlock(src, "function setActive("), extractBlock(src, "function addRow("), extractBlock(src, "function addHeader("), extractBlock(src, "function addSeparator("), extractBlock(src, "function renderRows("), "this.renderRows = renderRows; this.setActive = setActive;"].join(String.fromCharCode(10)), sb);
  loadPointerHelper(sb);
  sb.renderRows([], [{ title: "Favs", entries: [{ id: "p1", label: "One" }, { id: "p2", label: "Two" }] }], "Show", "Quit");
  const opts = rowsEl.children.filter((c) => c.attrs.role === "option");
  check(opts.length === 4 && opts.every((o) => o.id), "tray rows are options with an id");
  check(rowsEl.children.filter((c) => c.className === "tray-menu-head" || c.className === "tray-menu-sep").every((c) => c.attrs.role === "presentation"), "headers and separators are presentational");
  check(opts[0].attrs["aria-selected"] === "true" && searchEl.attrs["aria-activedescendant"] === opts[0].id, "the first row is referenced by the search field");
  sb.setActive(2);
  check(opts[0].attrs["aria-selected"] === "false" && opts[2].attrs["aria-selected"] === "true" && searchEl.attrs["aria-activedescendant"] === opts[2].id, "moving the highlight updates aria-activedescendant");
  checkPointer(opts, sb.setActive, "tray");
  const html = read("tray.html");
  check(/id="rows"[^>]*role="listbox"/.test(html) && /id="tray-search"[^>]*aria-controls="rows"/.test(html), "the tray markup has the listbox and its controlling field");
  check(/searchEl\.setAttribute\("aria-label"/.test(src), "the tray search field gets an accessible name");
});

section(() => {
  const src = read("vars.js");
  const mkEl = (tag) => {
    const e = { tag, attrs: {}, children: [], style: {}, className: "", textContent: "", id: "", value: "", checked: false, classList: { add() {}, remove() {}, toggle() {} } };
    e.setAttribute = (k, v) => { e.attrs[k] = String(v); };
    e.appendChild = (c) => { e.children.push(c); return c; };
    e.append = (...c) => { e.children.push(...c); };
    e.addEventListener = () => {};
    e.focus = () => {}; e.select = () => {};
    return e;
  };
  const fieldsEl = mkEl("div");
  Object.defineProperty(fieldsEl, "innerHTML", { get: () => "", set: () => { fieldsEl.children = []; } });
  const sb = {
    fieldsEl, titleEl: mkEl("h1"), okEl: mkEl("button"), cancelEl: mkEl("button"), tooLongText: "", rows: [],
    applyFloatTheme() {}, compactTexts: () => ({ rememberValue: "Remember value" }),
    document: { createElement: mkEl, documentElement: {} }, fitWindow() {},
  };
  vm.createContext(sb);
  vm.runInContext([extractBlock(src, "function toggleList("), extractBlock(src, "function buildChoice("), extractBlock(src, "function buildText("), extractBlock(src, "function render("), "this.render = render;"].join(String.fromCharCode(10)), sb);
  sb.render({ lang: "en", askRemember: true, rows: [{ name: "Who", value: "" }, { name: "Pick", options: ["a", "b"], value: "a" }] });
  const [textRow, choiceRow] = fieldsEl.children;
  const walk = (n, out = []) => { out.push(n); (n.children || []).forEach((c) => walk(c, out)); return out; };
  const labelsIn = (n) => walk(n).filter((x) => x.tag === "label");
  check(textRow.tag === "div" && choiceRow.tag === "div", "a field row is a plain block, not a label");
  check(!labelsIn(textRow).some((l) => walk(l).some((x) => x !== l && x.tag === "label")), "no label is nested inside another label");
  const nameLabel = labelsIn(textRow).find((l) => l.className === "vars-name");
  const input = walk(textRow).find((x) => x.tag === "input" && x.className === "vars-input");
  check(nameLabel && input && nameLabel.htmlFor === input.id && input.id, "the name label points at its text field");
  const btn = walk(choiceRow).find((x) => x.className.includes("vars-choice-btn"));
  check(btn && /vars-name-1 /.test(btn.attrs["aria-labelledby"] + " ") && btn.attrs["aria-labelledby"].includes(btn.id), "the choice button is named by the variable and its pick");
});

section(() => {
  const src = read("vars.js");
  let focused = 0;
  const handlers = [];
  const mkEl = (tag) => {
    const e = { tag, attrs: {}, children: [], style: {}, className: "", textContent: "", classList: { add() {}, remove() {}, toggle() {} } };
    e.setAttribute = () => {};
    e.appendChild = (c) => { e.children.push(c); return c; };
    e.append = (...c) => { e.children.push(...c); };
    e.addEventListener = (t, fn) => { if (t === "click" && tag === "button") handlers.push({ el: e, fn }); };
    e.focus = () => { if (e.className.includes("vars-choice-btn")) focused++; };
    return e;
  };
  const sb = { document: { createElement: mkEl }, fitOpenList() {} };
  vm.createContext(sb);
  vm.runInContext(extractBlock(src, "function toggleList(") + extractBlock(src, "function buildChoice(") + "; this.buildChoice = buildChoice;", sb);
  sb.buildChoice(mkEl("div"), ["a", "b"], "a");
  const item = handlers.find((h) => h.el.className === "vars-choice-item" && h.el.textContent === "b");
  item.fn();
  check(focused === 1, "choosing an option returns the focus to the trigger button");
});

later(async () => {
  const src = read("vars.js");
  const note = { textContent: "", classList: { remove() {}, add() {} } };
  const sb = {
    answered: false, requestGen: 0, tooLongText: "too long", failedText: "failed", noteEl: note, fitWindow() {},
    invoke: () => Promise.reject(new Error("ipc down")),
  };
  vm.createContext(sb);
  vm.runInContext(extractBlock(src, "function answer(") + "; this.answer = answer;", sb);
  sb.answer("{}");
  await new Promise((r) => setTimeout(r, 20));
  check(sb.answered === false, "a failed answer lets the window answer again");
  check(note.textContent === "failed", "a failed answer other than too-long values says so in the note");
});

later(async () => {
  const src = read("recbar.js");
  let handler;
  const calls = [];
  const applied = [];
  let release;
  const sb = {
    paused: false,
    pauseBtn: { addEventListener: (t, fn) => { handler = fn; } },
    invoke: (cmd) => { calls.push(cmd); return new Promise((r) => { release = r; }); },
    applyPaused: (v) => { applied.push(v); sb.paused = v; },
  };
  vm.createContext(sb);
  vm.runInContext(extractBlock(src, 'pauseBtn.addEventListener("click", async () =>') + ");", sb);
  const done = handler();
  sb.paused = true; // the poll lands while the request is in flight
  release();
  await done;
  check(calls[0] === "pause_recording" && applied.length === 1 && applied[0] === true, "the pause click applies the state it asked for, not the flipped poll state");
});

later(async () => {
  const src = read("tray.js");
  let blurFn;
  const timers = new Map();
  let nextId = 1;
  let closes = 0;
  const el = () => ({ value: "", hidden: false, setAttribute() {}, focus() {} });
  const sb = {
    handover: null, closed: false, openedAt: Date.now(), BLUR_GRACE_MS: 400, tailTimer: 0, tailSent: false, searchEl: el(),
    window: { addEventListener: (t, fn) => { if (t === "blur") blurFn = fn; } },
    document: { hasFocus: () => false },
    setTimeout: (fn) => { const id = nextId++; timers.set(id, fn); return id; },
    clearTimeout: (id) => { timers.delete(id); },
    Date, close: () => { closes++; }, sendTail() {}, render() {}, syncDocLang() {},
    invoke: async (cmd) => (cmd === "tray_window_plan" ? { searchOn: false, searchPh: "x" } : undefined),
  };
  vm.createContext(sb);
  vm.runInContext(["var blurTimer = 0;", extractBlock(src, 'window.addEventListener("blur", () =>') + ");", extractBlock(src, "async function openMenu("), "this.openMenu = openMenu;"].join(String.fromCharCode(10)), sb);
  blurFn(); // a blur inside the grace period defers the close
  check(timers.size === 1, "a blur inside the grace period schedules one deferred close");
  await sb.openMenu();
  check(timers.size === 0, "reopening cancels the stale deferred close");
});

section(() => {
  const src = read("floatShared.js");
  const handlers = {};
  let steps = 0;
  const timers = [];
  const sb = {
    stepBy: () => { steps++; return true; },
    setTimeout: (fn) => { timers.push(fn); return timers.length; }, clearTimeout() {}, setInterval: () => 1, clearInterval() {},
  };
  const btn = { disabled: false, setPointerCapture() {}, addEventListener: (t, fn) => { handlers[t] = fn; } };
  vm.createContext(sb);
  vm.runInContext(extractBlock(src, "function armHold(") + "; this.armHold = armHold;", sb);
  sb.armHold(btn, 1);
  handlers.pointerdown({ button: 2, pointerId: 1, shiftKey: false });
  handlers.pointerdown({ button: 1, pointerId: 1, shiftKey: false });
  check(steps === 0 && timers.length === 0, "a right or middle click neither steps the value nor starts the repeat");
  handlers.pointerdown({ button: 0, pointerId: 1, shiftKey: false });
  check(steps === 1 && timers.length === 1, "the primary button still steps and arms the repeat");
});

section(() => {
  const src = readVideo();
  const block = extractBlock(src, '$("ve-still").addEventListener("click", async () =>');
  const run = async (saved) => {
    const toasts = [];
    let handler;
    const sb = {
      $: () => ({ addEventListener: (_n, fn) => { handler = fn; } }),
      invoke: async () => saved,
      VE: { src: "a.mp4", playhead: 1000 },
      toast: (m) => toasts.push(m),
      t: (k) => ({ veStillSaved: "Saved {path}", veStillNotSaved: "Not saved" }[k] || k),
      noteFfmpeg() {}, errMessageLogged: () => "err", Math,
    };
    vm.createContext(sb);
    vm.runInContext(block + ");", sb);
    await handler();
    return toasts[0];
  };
  later(async () => {
    check(await run("out/f.png") === "Saved out/f.png", "a saved frame reports its path");
    check(await run("") === "Not saved", "an empty result must not claim the frame was saved");
  });
});

section(() => {
  const src = readVideo();
  const consts = (src.match(/^(?:export )?const (waveColors|WAVE_HEIGHT|WAVE_MAX_PX).*$/gm) || []).map((l) => l.replace(/^export /, ""));
  const code = [...consts, extractBlock(src, "function waveColor("), extractBlock(src, "function drawWave(")].join(String.fromCharCode(10));
  let styleReads = 0;
  const canvas = { style: {}, getContext: () => ctx };
  const ctx = { setTransform() {}, clearRect() {}, fillRect() {}, fillStyle: "" };
  const sb = {
    $: () => canvas, VE: { peaks: [{ values: [0.5, 0.5] }] }, trackWidth: () => 200, Math, Number,
    window: { devicePixelRatio: 2 }, document: { documentElement: {} },
    getComputedStyle: () => { styleReads++; return { getPropertyValue: () => " #123456 " }; },
  };
  vm.createContext(sb);
  vm.runInContext(code + String.fromCharCode(10) + "this.drawWave = drawWave;", sb);
  sb.drawWave(0);
  sb.drawWave(0);
  check(canvas.width === 400 && canvas.height === 68, "the waveform backing store is scaled by the device pixel ratio");
  check(canvas.style.width === "200px" && canvas.style.height === "34px", "the waveform keeps its CSS layout size");
  check(styleReads === 1 && ctx.fillStyle === "#123456", "the waveform colour is read once and reused");
  check(/waveColors\[0\] = waveColors\[1\] = null/.test(src), "a theme change drops the cached waveform colours");
});

section(() => {
  const src = read("videoOverlays.js");
  const m = src.match(/endMs: (Math\.min\(VE\.dur, startMs .*\)),/);
  check(!!m, "the camera overlay end expression exists");
  if (!m) return;
  const end = (startMs, durationMs) => vm.runInNewContext(m[1], { Math, VE: { dur: 10000 }, startMs, durationMs });
  check(end(2000, 0) === 10000, "a probe without a duration runs to the end of the clip, not zero length");
  check(end(2000, 3000) === 5000, "a known duration still ends after start plus duration");
  check(end(2000, 30000) === 10000, "the overlay never runs past the clip end");
});

section(() => {
  const vsrc = readVideo();
  const ids = [...vsrc.slice(vsrc.indexOf("export const FONT_FILES"), vsrc.indexOf("];", vsrc.indexOf("export const FONT_FILES"))).matchAll(/\["(\w+)", "/g)].map((m) => m[1]);
  const labelBlock = vsrc.match(/export const FONT_LABELS = (\{[^}]*\});/);
  check(!!labelBlock, "font display names exist");
  if (!labelBlock) return;
  const labels = vm.runInNewContext("(" + labelBlock[1] + ")");
  check(ids.length >= 5 && ids.every((id) => labels[id] && labels[id] !== id), "every font id has a readable display name");
  const osrc = read("videoOverlays.js");
  check(/selectInput\(FONT_FILES\.map\(\(\[id\]\) => \[id, FONT_LABELS\[id\] \|\| id\]\)/.test(osrc), "the font select shows the display names");
});

// The manager window's discard flow: a failed move shows its error and does not announce an undo;
// restore and delete address a file by kind and name alone, and a permanent delete asks first.
section(() => {
  const src = read("manager.js");
  const discard = extractBlock(src, "async function usedFilesMayGo(asked, names) {") + extractBlock(src, "async function discardNames(names) {");
  const restore = extractBlock(src, "async function restoreNames(entries, announce) {");
  const del = extractBlock(src, "async function deleteNow(name) {");
  const calls = [];
  const errs = [];
  const toasts = [];
  let answer = true;
  let failMove = true;
  const sb = {
    kind: "recordings",
    selected: new Set(),
    discarding: new Set(),
    restoring: new Set(),
    deletingNow: new Set(),
    settings: {},
    byName: () => ({}),
    invoke: async (cmd, args) => {
      if (cmd === "media_discard" && failMove) throw new Error("move failed");
      calls.push([cmd, args]);
      return cmd === "media_discard" ? [args.names.map((n) => ({ name: n, held: n })), 24] : true;
    },
    errToast: (e) => errs.push(String(e.message || e)),
    toast: (m) => toasts.push(m),
    loadList: async () => {},
    loadDiscarded: () => {},
    confirmDialog: async () => answer,
    fill: (k) => k,
    t: (k) => k,
    UNDO_TOAST_MS: 8000,
    Number,
  };
  vm.createContext(sb);
  vm.runInContext(discard + restore + del + String.fromCharCode(10) + "this.d = discardNames; this.r = restoreNames; this.x = deleteNow;", sb);
  later(async () => {
    await sb.d(["a.mp4"]);
    check(errs.length === 1 && !toasts.length, "a failed move shows its error and no undo toast");
    check(calls.every(([c]) => c === "media_used_by"), "a failed move did not go on to restore or delete anything");
    failMove = false;
    await sb.d(["a.mp4"]);
    check(toasts.includes("mmDeletedUndo"), "a successful move announces itself with the undo toast");
    calls.length = 0;
    toasts.length = 0;
    await Promise.all([sb.d(["b.mp4"]), sb.d(["b.mp4"])]);
    check(calls.filter(([c]) => c === "media_discard").length === 1, "a second delete of the same file while the first runs is not sent");
    check(!toasts.includes("mmDeleteFailed"), "the undo notice is not replaced by a failure notice");
    await sb.d(["b.mp4"]);
    check(calls.filter(([c]) => c === "media_discard").length === 2, "once the first delete ended the name can be sent again");
    calls.length = 0;
    await sb.r(["rec-a.mp4"], false);
    answer = false;
    await sb.x("rec-a.mp4");
    check(!calls.some(([c]) => c === "media_delete_now"), "declining the question deletes nothing");
    answer = true;
    await sb.x("rec-a.mp4");
    const sent = calls.map(([c, a]) => c + ":" + Object.keys(a).sort().join(",")).join(" ");
    check(sent === "media_restore:kind,name media_delete_now:kind,name", "restore and delete send only kind and name: " + sent);
  });
});

section(() => {
  const ro = read("i18n/ro.js");
  const keys = ["tileFolderNew", "tileFolderNameMsg", "tileFolderPickSecond", "tileFolderNamePh", "tileFolderDefaultName", "tileFolderRename", "tileFolderColor", "tileFolderDissolve", "tileFolderCount", "errFolderNeedsTwo", "errMaxFolders", "errFolderNameTooLong", "errNotInFolder", "errNotFolderMember"];
  for (const k of keys) {
    const m = ro.match(new RegExp("^\\s*" + k + ': "([^"]*)"', "m"));
    check(!!m && !/dosar/i.test(m[1]) && /folder/i.test(m[1]), "Romanian " + k + " uses the folder term");
  }
  const fl = read("i18n/float.js").split(String.fromCharCode(10)).find((l) => /^\s*ro:/.test(l)) || "";
  check(/members: "[^"]*folder/.test(fl) && !/dosar/i.test(fl), "the Romanian pill strings use the folder term");
});

let guard;
const timedOut = new Promise((resolve) => { guard = setTimeout(() => { problems.push("an async check never finished"); resolve(); }, 3000); });
// Floating button of a confidential entry: a locked start shows the name with a lock sign, the
// click goes to the main window, and the button reloads once the vault is open.
later(async () => {
  const src = read("floating.js");
  const emitted = [], invoked = [];
  let unlocked = false, tick = null, left = null, relock = null, relockMs = 0;
  const settle = () => new Promise((r) => setImmediate(r));
  const label = {
    text: "", mark: "",
    set textContent(v) { this.text = v; this.mark = ""; },
    get textContent() { return this.text; },
    replaceChildren(line) { this.text = line.text; this.mark = line.innerHTML; },
  };
  const sb = {
    promptId: "s1", pSecret: false, pLocked: false, pText: "", pVariants: [], label, shown: null,
    menuOpen: false, copyPrefs: {}, pillTexts: {},
    setInterval: (fn) => { tick = fn; return 1; }, clearInterval: () => { tick = null; },
    setTimeout: (fn, ms) => { relock = fn; relockMs = ms; return 2; }, clearTimeout: () => {}, UNLOCK_POLL_MS: 2000,
    listen: (_n, fn) => { sb.onSettings = fn; }, applySettings: async () => {}, refreshParkedBadge: () => {}, parkedBadge: null,
    document: { createElement: () => ({ innerHTML: "", text: "", append(t) { this.text = t; } }) },
    invoke: async (cmd) => {
      invoked.push(cmd);
      if (cmd === "get_prompt") { if (!unlocked) throw "secret-locked"; return { id: "s1", name: "Bank", text: "plain", secret: true }; }
      if (cmd === "get_prompts_by_ids") return [{ id: "s1", name: "Bank", text: "", secret: true, locked: true }];
      if (cmd === "secret_vault_status") return { unlocked, remaining_secs: unlocked ? left : null };
      return true;
    },
    emit: async (name, id) => { emitted.push(name + ":" + id); },
    copyGate: async (_id, fn) => fn(),
    needsMainWindowCopy: () => false,
    showCopied: () => {}, closeMenu: () => {},
  };
  const poll = src.slice(src.indexOf("let unlockTimer"), src.indexOf("function watchUnlock("));
  const face = src.split("\n").filter((l) => /^const (lockedFace|LOCK_MARK) =/.test(l)).join("\n");
  // applyPrompt is reduced to its head: the fields and the lock sign, without the media part.
  const head = extractBlock(src, "function applyPrompt(p)");
  const apply = head.slice(head.indexOf("  label.textContent"), head.indexOf("  const iconKind"));
  run([face, poll, extractBlock(src, "function watchUnlock("),
    "const pill = {}; function applyPrompt(p) {" + apply + " pText = p.text; shown = p; }",
    extractBlock(src, "async function loadName("), extractBlock(src, "async function activatePill("),
    extractBlock(src, 'listen("settings-changed", () => {') + ");"].join("\n"), sb);
  await sb.loadName();
  check(label.textContent === "Bank" && label.mark.includes("lock-mark"), "a locked floating button shows its name with a lock sign");
  check(typeof tick === "function", "a locked button keeps asking for the unlock");
  await sb.activatePill();
  check(emitted.join() === "prompt-tray-copy:s1" && !invoked.includes("copy_prompt"), "a locked button hands its click to the main window");
  check(invoked.includes("focus_main_window"), "the main window comes up for the password");
  unlocked = true;
  await sb.loadName();
  check(sb.pText === "plain" && label.mark === "" && tick === null, "the button reloads after the unlock and stops asking");
  emitted.length = 0;
  await sb.activatePill();
  check(emitted.join() === "prompt-tray-copy:s1" && !invoked.includes("copy_prompt"), "an unlocked confidential entry still copies through the main window");
  // The key runs out while the button is open: it closes at that moment on its own.
  left = 1;
  await sb.loadName();
  await settle();
  check(relockMs === 2000 && typeof relock === "function", "an open confidential button waits for the key to run out");
  unlocked = false;
  if (relock) await relock();
  await settle();
  check(label.mark.includes("lock-mark") && sb.pText === "" && sb.shown.image === "" && sb.shown.caption === "" && typeof tick === "function", "an open confidential button locks itself when the vault relocks");
  // A failed status or list call must not end the watch: the next try closes the button.
  unlocked = true; left = 1;
  await sb.loadName();
  await settle();
  const answer = sb.invoke;
  sb.invoke = async () => { throw "busy"; };
  unlocked = false; relock = null;
  await sb.loadName();
  check(typeof relock === "function", "a failed reload is tried again");
  relock = null;
  await sb.armRelock();
  check(typeof relock === "function", "a failed status call is tried again");
  sb.invoke = answer;
  if (relock) await relock();
  await settle();
  check(label.mark.includes("lock-mark"), "the retry locks the button");
  // A shortened timeout may end the key at once: the settings change closes the button.
  unlocked = true; left = null;
  await sb.loadName();
  await settle();
  unlocked = false;
  sb.onSettings();
  await settle(); await settle();
  check(label.mark.includes("lock-mark") && sb.pText === "", "a shortened lock timeout closes an open button");
  // Two status calls at once: only the newer one may set the timer, or one would never be cleared.
  unlocked = true; left = 30;
  await sb.loadName();
  await settle();
  const answers = [];
  sb.invoke = () => new Promise((r) => { answers.push(r); });
  relockMs = 0;
  const calls = [sb.armRelock(), sb.armRelock()];
  answers[1]({ unlocked: true, remaining_secs: 5 });
  await settle();
  answers[0]({ unlocked: true, remaining_secs: 90 });
  await Promise.all(calls);
  check(relockMs === 6000, `an overtaken status answer sets no second timer (got ${relockMs})`);
});

// Folder window: a confidential member is copied by the main window and cannot be dragged out.
later(async () => {
  const src = read("folder.js");
  const emitted = [], invoked = [];
  const sealed = { id: "s1", text: "enc:abc", variants: [], secret: true };
  const sb = {
    member: () => sealed, copyPrefs: {}, TXT: {},
    copyGate: async (_id, fn) => fn(),
    needsMainWindowCopy: () => false,
    emit: async (name, id) => { emitted.push(name + ":" + id); },
    invoke: async (cmd) => { invoked.push(cmd); return cmd === "secret_vault_status" ? { unlocked: true } : true; },
    flash: () => {}, pasteFailText: () => "", fileUri: (p) => p,
    dragOutOn: true, memberDrag: null,
    gridEl: { addEventListener: (_t, fn) => { sb.onDrag = fn; } },
  };
  run(extractBlock(src, "async function copyMember(") + "\n" + extractBlock(src, 'gridEl.addEventListener("dragstart", (e)') + ");", sb);
  await sb.copyMember("s1");
  check(emitted.join() === "prompt-tray-copy:s1" && !invoked.includes("copy_prompt"), "a confidential folder member is handed to the main window");
  let refused = false, data = null;
  sb.onDrag({
    target: { closest: () => ({ dataset: { id: "s1" } }) },
    preventDefault: () => { refused = true; },
    dataTransfer: { setData: (_k, v) => { data = v; } },
  });
  check(refused && data === null, "dragging a confidential member is refused");
});

// Folder window: the picture of a confidential member shows only while the vault is open.
later(async () => {
  const src = read("folder.js");
  let unlocked = false, timer = null, waited = 0, painted = 0;
  const secret = { id: "s1", secret: true, show_image: true, image: "data:x" };
  const sb = {
    state: { members: [secret] }, open: "closed", UNLOCK_POLL_MS: 2000,
    mediaKind: () => "", convertFileSrc: (p) => p,
    invoke: async () => ({ unlocked, remaining_secs: unlocked ? 60 : null }),
    setTimeout: (fn, ms) => { timer = fn; waited = ms; return 1; }, clearTimeout: () => {},
    renderIcon: () => { painted++; }, renderGrid: () => {},
  };
  const from = src.indexOf("let vaultOpen");
  run((from < 0 ? "" : src.slice(from, src.indexOf("function faceSrc("))) + extractBlock(src, "function faceSrc("), sb);
  const watch = async () => { if (sb.watchVault) await sb.watchVault(); };
  await watch();
  check(sb.faceSrc(secret) === "", "a locked vault hides the picture of a confidential folder member");
  check(sb.faceSrc({ show_image: true, image: "data:y" }) === "data:y", "an ordinary member keeps its picture");
  check(waited === 2000, "a folder with a locked member keeps asking for the unlock");
  unlocked = true;
  await watch();
  check(sb.faceSrc(secret) === "data:x" && painted === 1 && waited === 61000, "the picture returns after the unlock and the folder waits for the relock");
  unlocked = false;
  if (timer) await timer();
  check(sb.faceSrc(secret) === "" && painted === 2, "the folder hides the picture again when the vault relocks");
  unlocked = true;
  await watch();
  sb.state.members = [];
  await watch();
  sb.state.members = [secret];
  check(sb.faceSrc(secret) === "", "a member that comes back is hidden until the vault state is known");
  const answers = [];
  sb.invoke = () => new Promise((r) => { answers.push(r); });
  const calls = [sb.watchVault(), sb.watchVault()];
  answers[1]({ unlocked: false, remaining_secs: null });
  await new Promise((r) => setImmediate(r));
  answers[0]({ unlocked: true, remaining_secs: 60 });
  await Promise.all(calls);
  check(sb.faceSrc(secret) === "", "an overtaken status answer does not show the picture of a locked member");
  check(/renderIcon\(\);\n\s*watchVault\(\);/.test(src), "a freshly loaded folder asks for the vault state");
});

// A copy that trying again cannot fix names its reason on the floating button and in the folder.
later(async () => {
  const shared = read("floatShared.js");
  const from = shared.indexOf("export function copyFailText(");
  const helper = from < 0 ? "" : extractBlock(shared, "export function copyFailText(").replace("export ", "");
  const TXT = { copyClipboardBusy: "busy", missing: "gone", imageUnreadable: "unreadable" };
  for (const [reason, want] of [["file-missing", "gone"], ["could not decode image", "unreadable"], [null, "busy"]]) {
    const shown = [];
    const sb = {
      promptId: "p1", menuOpen: false, pSecret: false, pText: "t", pVariants: [], copyPrefs: {}, pillTexts: TXT, TXT,
      member: () => ({ id: "p1", text: "t", variants: [] }),
      needsMainWindowCopy: () => false,
      copyGate: async (_id, fn) => ((await fn()) ? "copied" : "failed"),
      invoke: async () => { if (reason) throw reason; return false; },
      showCopied: (t) => shown.push("pill:" + t), flash: (_id, t) => shown.push("folder:" + t),
    };
    run(helper + extractBlock(read("floating.js"), "async function activatePill("), sb);
    await sb.activatePill();
    run(extractBlock(read("folder.js"), "async function copyMember("), sb);
    await sb.copyMember("p1");
    check(shown.join() === "pill:" + want + ",folder:" + want, "a failed copy (" + reason + ") says " + want + ": " + shown.join());
  }
  const errors = read("errors.js");
  check(/"file-missing": "openFileMissing"/.test(errors) && /"could not decode image": "errImageDecode"/.test(errors), "the main window has a message for both reasons");
  const lines = read("i18n/float.js").split("\n").filter((l) => l.includes("copyClipboardBusy:"));
  check(lines.length === 12 && lines.every((l) => l.includes("imageUnreadable:") && l.includes("missing:")), "every language names both reasons");
});

// Quick-copy button: a confidential entry cannot be dragged out, an ordinary one can.
later(async () => {
  const src = read("floating.js");
  const drag = (secret) => {
    let refused = false, data = null;
    const sb = { pSecret: secret, pFile: "", pText: "plain", dragOutOn: true, drag: {}, fileUri: (p) => p, pill: { addEventListener: (_t, fn) => { sb.onDrag = fn; } } };
    run(extractBlock(src, 'pill.addEventListener("dragstart", (e)') + ");", sb);
    sb.onDrag({ preventDefault: () => { refused = true; }, dataTransfer: { setData: (_k, v) => { data = v; } } });
    return { refused, data };
  };
  const secret = drag(true);
  check(secret.refused && secret.data === null, "dragging a confidential pill is refused");
  check(drag(false).data === "plain", "an ordinary pill still drags its text out");
});

// Floating button: the caption size follows the stored button size even when the prompt was
// answered before the settings.
section(() => {
  const src = read("floating.js");
  const captionEl = { style: { fontSize: "" } };
  const classes = { add() {}, remove() {}, toggle() {} };
  const sb = {
    promptId: "p1", scale: 1, fixedSize: null, fitScale: 1, resizing: null, pCaptionSize: 20,
    SCALE_MIN: 0.3, SCALE_MAX: 8, BOX_MIN_W: 48, BOX_MIN_H: 28, PILL_FONT_SIZE_DEFAULT: 26,
    videoEl: {}, mediaBar: { classList: classes }, menu: {}, pill: { style: {} },
    document: { getElementById: () => captionEl, body: { classList: classes } },
    applyVideoPrefs() {}, setMediaDefaults() {}, readCopyPrefs: () => ({}), dragOutModKey: () => "altKey",
    primeRotateBadge() {}, applyFont() {}, markSelectedSize() {}, applyPillSize() {},
  };
  run(extractBlock(src, "function updateCaptionScale()") + "\n" + extractBlock(src, "function applyPrefs(s)"), sb);
  sb.updateCaptionScale();
  sb.applyPrefs({ float_scale: { p1: 1.5 } });
  check(captionEl.style.fontSize === "30px", "a stored button size reaches the caption at start, got " + captionEl.style.fontSize);
});

Promise.race([Promise.all(pending), timedOut]).then(() => {
  clearTimeout(guard);
  if (problems.length) {
    console.error("FAIL");
    for (const p of problems) console.error("  - " + p);
    process.exit(1);
  }
  console.log("satellite window fixes: ok");
});
