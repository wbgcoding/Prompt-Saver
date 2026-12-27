// Capture windows (screenshot overlay and editor, camera, recording bar and dialog): races and
// input edge cases. Runs the real extracted source in a node vm.
// Run:  node tests/capture_ui_fixes_check.js
const fs = require("fs");
const path = require("path");
const vm = require("vm");

const read = (name) => fs.readFileSync(path.join(__dirname, "..", "ui", name), "utf8").replace(/\r\n/g, "\n");

// The text from `marker` to the brace closing the block the marker opens or leads to.
function extractBlock(src, marker) {
  const start = src.indexOf(marker);
  if (start === -1) throw new Error(`could not find ${marker} (source text changed?)`);
  const braceStart = marker.endsWith("{") ? start + marker.length - 1 : src.indexOf("{", start);
  let depth = 0;
  for (let i = braceStart; i < src.length; i++) {
    if (src[i] === "{") depth++;
    else if (src[i] === "}" && --depth === 0) return src.slice(start, i + 1);
  }
  throw new Error(`unbalanced braces extracting ${marker}`);
}

const problems = [];
const check = (label, actual, expected) => {
  const a = JSON.stringify(actual), e = JSON.stringify(expected);
  if (a !== e) problems.push(`${label}: got ${a}, expected ${e}`);
};

const cases = [];

// Screenshot overlay: only the release of the left button ends a drag.
cases.push(async () => {
  const marker = 'window.addEventListener("mouseup", async (e) => {';
  const body = extractBlock(read("snip.js"), marker).slice('window.addEventListener("mouseup", '.length);
  for (const [button, captured] of [[2, 0], [1, 0], [0, 1]]) {
    const calls = [];
    const sb = {
      recordMode: false, pickMode: false, busy: false, start: { x: 10, y: 10 }, MIN_REGION: 5,
      sessionSeq: 1, IDX: 0, toImg: (x, y) => ({ x, y }), invoke: async (cmd) => { calls.push(cmd); },
    };
    vm.createContext(sb);
    const handler = vm.runInContext(`(${body})`, sb);
    await handler({ button, clientX: 200, clientY: 120 });
    check(`screenshot drag, release of button ${button}: captures`, calls.length, captured);
    check(`screenshot drag, release of button ${button}: drag kept`, sb.start !== null, !captured);
  }
});

// Screenshot editor: an open text box follows a zoom, keeping its text and the focus.
cases.push(async () => {
  const text = read("snipEditorText.js");
  const input = { style: {}, value: "typed", focused: 0, focus() { this.focused++; }, classList: { remove() {} } };
  let scale = 1;
  const sb = {
    SE: { textEdit: { point: { x: 100, y: 50 } } }, snipEditTextInput: input,
    ctx: { snipEditScale: () => scale, snipEditToolState: () => ({ fontPx: 20 }) },
  };
  sb.snipEditStyleTextInput = () => { input.style.fontSize = `${20 * scale}px`; };
  sb.snipEditFitTextInput = () => {};
  vm.createContext(sb);
  vm.runInContext(extractBlock(text, "function snipEditMoveTextInput() {"), sb);
  scale = 2;
  vm.runInContext("snipEditMoveTextInput()", sb);
  check("zoomed text box", [input.style.left, input.style.top, input.style.fontSize], ["195px", "99px", "40px"]);
  check("zoomed text box keeps value and focus", [input.value, input.focused], ["typed", 0]);
  const zoom = extractBlock(read("snipEditorPointer.js"), "function snipEditSetZoom(z) {");
  check("a zoom moves the open text box", zoom.includes("ctx.snipEditMoveTextInput();"), true);
});

// Screenshot editor: Apply with the unchanged size records nothing.
cases.push(async () => {
  const sb = { SE: { w: 800, h: 600, ops: [] } };
  vm.createContext(sb);
  vm.runInContext(extractBlock(read("snipEditorHistory.js"), "function snipEditApplyScale(targetW, targetH) {"), sb);
  check("resize to the same size closes the popover", vm.runInContext("snipEditApplyScale(800.2, 600)", sb), true);
  check("resize to the same size records no operation", sb.SE.ops.length, 0);
});

// Screenshot editor: a Save as that a new capture overtook leaves the new session unsaved.
cases.push(async () => {
  for (const [replaced, saved] of [[false, 3], [true, 0]]) {
    const sb = {
      SE: { rev: 3, savedRev: 0, active: true, tool: "rect" }, snipEditOpenSeq: 1,
      ctx: { snipEditFinishTextIfOpen() {}, snipEditSyncDirty() {} },
    };
    sb.snipEditAction = async () => {
      if (replaced) { sb.snipEditOpenSeq++; sb.SE.savedRev = 0; }
      return "C:/shot.png";
    };
    vm.createContext(sb);
    vm.runInContext("async " + extractBlock(read("snipEditorSession.js"), "function snipEditSaveAs(format) {"), sb);
    await vm.runInContext('snipEditSaveAs("png")', sb);
    check(`save as, editor replaced ${replaced}: saved revision`, sb.SE.savedRev, saved);
  }
});

// Screenshot editor: a picture that cannot be encoded says so, for bar actions and for Close.
cases.push(async () => {
  const text = read("snipEditorSession.js");
  const told = [];
  let ran = 0;
  const sb = {
    SE: { actions: { ocr() { ran++; } } }, ctx: { snipEditFinishTextIfOpen() {} },
    errToast: (e) => told.push(e), snipCloseRun: null, snipCloseReplacing: false,
    snipEditExportBlob: () => Promise.reject("too large"),
    snipEditRequestCloseRun: () => Promise.reject("too large"),
  };
  vm.createContext(sb);
  vm.runInContext(extractBlock(text, "function snipEditAction(name, ...extra) {"), sb);
  vm.runInContext(extractBlock(text, "function snipEditRequestClose(opts) {"), sb);
  await vm.runInContext('snipEditAction("ocr")', sb);
  check("failed encode of a bar action", [told.length, ran], [1, 0]);
  check("failed close keeps the editor open", await vm.runInContext("snipEditRequestClose()", sb), false);
  check("failed close is told", told.length, 2);
  check("failed close can be tried again", sb.snipCloseRun, null);
});

// Screenshot editor: an emptied size field of the resize popover falls back to the original size.
cases.push(async () => {
  const handlers = [];
  const sb = { document: { createElement: () => ({ value: "", addEventListener: (type, fn) => handlers.push(fn) }) } };
  vm.createContext(sb);
  const text = read("snipEditorSession.js");
  vm.runInContext(extractBlock(text, "const fieldInput = (fallback) => {").replace("const ", "var "), sb);
  const el = vm.runInContext("fieldInput(800)", sb);
  handlers[0]();
  check("emptied size field", el.value, "800");
  el.value = "20";
  handlers[0]();
  check("typed size field", el.value, "20");
  check("every resize field has the fallback", text.match(/input: fieldInput\(/g)?.length, 3);
});

// Recording dialog: while Save as or Copy moves the file, the other actions are off; a newer take
// that opened meanwhile keeps its own button state.
cases.push(async () => {
  const text = read("capture.js");
  for (const marker of ["function saveRecAs() {", "function copyRecToClipboard() {"]) {
    for (const [newTake, states] of [[false, [true, false]], [true, [true]]]) {
      const busy = [];
      const sb = {
        pendingRecPath: "C:/rec/a.mp4", recGen: 1, recTakeKey: "a", recSaveBusy: false, recSaveAsBusy: false, recCopyBusy: false, recEditBusy: false,
        recSavedOrAttached: false, recCopiedNotSaved: false,
        setRecActionsBusy: (b) => busy.push(b), adoptRecPath() {}, keepRecParts: async () => {},
        toast() {}, errToast() {}, t: (k) => k,
        invoke: async (cmd) => {
          check(`${marker} actions off while the file moves`, busy, [true]);
          if (newTake) sb.recGen++;
          return cmd === "copy_recording_to_clipboard" ? ["C:/rec/b.mp4", true] : "C:/rec/b.mp4";
        },
      };
      vm.createContext(sb);
      vm.runInContext(extractBlock(text, "function recActionBusy() {") + ";async " + extractBlock(text, marker), sb);
      await vm.runInContext(`${marker.split(" ")[1].slice(0, -2)}()`, sb);
      check(`${marker} button state, newer take ${newTake}`, busy, states);
    }
  }
});

// Camera: the preview restarts when its video track died, also while the audio track keeps the
// stream active.
cases.push(async () => {
  for (const [video, restarts] of [["live", 0], ["ended", 1]]) {
    let refreshed = 0;
    const sb = {
      permissionReady: true, settingsReady: true, recorder: null, audioSelect: { value: "mic" },
      stream: { active: true, getVideoTracks: () => [{ readyState: video }] },
      populateAudioDevices: async () => {}, refreshPreview: () => { refreshed++; },
    };
    vm.createContext(sb);
    vm.runInContext("async " + extractBlock(read("camera.js"), "function onMediaDevicesChanged() {"), sb);
    await vm.runInContext("onMediaDevicesChanged()", sb);
    check(`device change with a ${video} video track: restarts`, refreshed, restarts);
  }
});

// Camera: the default microphone will not open while another one is remembered: the preview is
// asked again with the remembered one, once.
cases.push(async () => {
  for (const [value, used, want] of [["m2", "", 2], ["any", "", 1], ["m2", "m2", 1]]) {
    let asked = 0;
    const el = () => ({ classList: { add() {}, remove() {}, toggle() {} } });
    const sb = {
      permissionReady: true, settingsReady: true, recorder: null, starting: false, finishing: false, closeAfterFinish: false,
      previewGen: 0, stream: null, stopStream() {}, resSelect: { value: "720" }, frameRate: 30, videoDeviceId: "",
      ANY_MIC: "any", audioSelect: { value: "any" }, preview: {}, noDeviceEl: el(), micNoteEl: el(), startBtn: {},
      t: (k) => k, shareCameraDevices() {}, usedMicId: () => used, showNoCamera() { check("camera stays on", false, true); },
      cameraErrorKey: () => "", populateAudioDevices: async () => { sb.audioSelect.value = value; },
      navigator: { mediaDevices: { getUserMedia: async (c) => {
        if (c.audio && !used) throw Object.assign(new Error("busy"), { name: "NotReadableError" });
        asked++;
        return { getTracks: () => [] };
      } } },
    };
    vm.createContext(sb);
    vm.runInContext("async " + extractBlock(read("camera.js"), "function refreshPreview() {"), sb);
    await vm.runInContext("refreshPreview()", sb);
    await new Promise((r) => setTimeout(r, 5));
    check(`remembered microphone ${value}, open one "${used}": previews`, asked, want);
  }
});

// Camera: a new take starts its badge at zero, not at the length of the take before.
cases.push(async () => {
  const start = read("camera.js");
  const reset = start.indexOf("recTimeEl.textContent = fmtTimeMMSS(0);");
  check("badge time is reset before the badge shows", reset !== -1 && reset < start.indexOf('recBadge.classList.remove("hidden")'), true);
});

// Recording bar: a status answer arriving during a segment switch leaves Continue off.
cases.push(async () => {
  for (const [continuing, applied] of [[false, 1], [true, 0]]) {
    let enabled = 0;
    const noop = () => {};
    const sb = {
      pollGen: 0, continueSeq: 0, continuing, timeEl: {}, fmtTimeMMSS: String,
      applyContinueEnabled: () => { enabled++; }, applyPaused: noop, applySize: noop,
      applyTargetSwitch: noop, applyAudio: noop, applyHotkeyWarn: noop, applyDiskLow: noop, fitBar: noop,
      invoke: async () => ({ elapsed_ms: 60000 }),
    };
    vm.createContext(sb);
    vm.runInContext("async " + extractBlock(read("recbar.js"), "function poll() {"), sb);
    await vm.runInContext("poll()", sb);
    check(`status poll, switch running ${continuing}: Continue applied`, enabled, applied);
  }
});

// Screenshot editor: a letter shortcut works with Caps Lock on.
cases.push(async () => {
  const line = read("snipEditorPointer.js").split("\n").find((l) => l.includes("const tdef = plainKey"));
  for (const [key, tool] of [["h", "hand"], ["H", "hand"], ["6", "rect"], ["ß", "spotlight"]]) {
    const sb = {
      plainKey: true, e: { key },
      snipEditToolList: () => [{ id: "hand", key: "h" }, { id: "rect", key: "6" }, { id: "spotlight", key: "-" }],
    };
    vm.createContext(sb);
    check(`tool of key ${key}`, vm.runInContext(`${line.replace("const ", "var ")} tdef && tdef.id`, sb), tool);
  }
});

// Screenshot editor: Escape during a first crop drag changes nothing, so a saved picture stays saved.
cases.push(async () => {
  for (const [ops, changes] of [[[], 0], [[{ tool: "crop" }], 1]]) {
    let noted = 0;
    const noop = () => {};
    const sb = {
      SE: { ops: [...ops], lastNudged: null }, snipEditFullCropRect: () => ({}), snipEditDrawCropOverlayLive: noop,
      snipEditRemoveOp: (op) => { sb.SE.ops.splice(sb.SE.ops.indexOf(op), 1); },
      ctx: {
        snipEditHideMeasure: noop, snipEditUpdateNudgeHint: noop, snipEditUpdateUndoRedoButtons: noop, snipEditClearLive: noop,
        snipEditRedrawBase: noop, snipEditFit: noop, snipEditNoteChange: () => { noted++; },
      },
    };
    vm.createContext(sb);
    vm.runInContext(extractBlock(read("snipEditorCrop.js"), "function snipEditCropDiscard() {"), sb);
    vm.runInContext("snipEditCropDiscard()", sb);
    check(`discard with ${ops.length} crop operations: change noted`, noted, changes);
  }
});

const finished = require("./finish_guard.js")();
(async () => {
  for (const run of cases) await run();
  finished();
  if (problems.length) {
    console.error(problems.join("\n"));
    process.exit(1);
  }
  console.log("capture_ui_fixes_check: ok");
})();
