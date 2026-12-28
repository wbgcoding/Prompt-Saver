// Video editor behaviour: checks that pull the real source of the
// functions involved out of the file and run them against a fake editor state.
// video.js boots a real window on load, so there is nothing to import.
// Run:  node tests/video_ops_check.js      Exit: 0 = clean, 1 = problems.
const fs = require("fs");
const path = require("path");
const vm = require("vm");

const { videoWindowSource } = require("./ui_sources.js");
const src = videoWindowSource().replace(/\r\n/g, "\n");

function extractLine(label, exact) {
  if (!src.includes(exact)) throw new Error(`could not find ${label} in video.js: ${exact}`);
  return exact;
}
// One line of videoLoad.js that saving a draft and starting an export both use.
const DRAFT_TEXT = fs.readFileSync(path.join(__dirname, "..", "ui", "videoLoad.js"), "utf8").match(/const editStateText = .*/)[0] + "\n";
function extractBlock(label, marker) {
  const start = src.indexOf(marker);
  if (start === -1) throw new Error(`could not find ${label} in video.js: ${marker}`);
  const braceStart = src.indexOf("{", start);
  let depth = 0;
  for (let i = braceStart; i < src.length; i++) {
    if (src[i] === "{") depth++;
    else if (src[i] === "}") {
      depth--;
      if (depth === 0) return src.slice(start, i + 1);
    }
  }
  throw new Error(`unbalanced braces extracting ${label}`);
}

const problems = [];
const expect = (label, ok, detail) => {
  if (!ok) problems.push(`${label}${detail === undefined ? "" : `: ${detail}`}`);
};

// Fresh sandbox per scenario so one state never leaks into the next.
function makeSandbox(extra) {
  const sandbox = Object.assign({ VE: null, KEPT_CUTS_BUF: [], KEPT_SEGMENTS_BUF: [] }, extra || {});
  vm.createContext(sandbox);
  vm.runInContext(
    [
      extractLine("clamp", "const clamp = (v, lo, hi) => Math.min(hi, Math.max(lo, v));"),
      extractLine("opOf", "const opOf = (tool) => VE.ops.filter((o) => o.tool === tool).pop() || null;"),
      extractLine("opsOf", "const opsOf = (tool) => VE.ops.filter((o) => o.tool === tool);"),
      extractBlock("trimBounds", "function trimBounds() {"),
      extractBlock("keptSegments", "function keptSegments() {"),
      extractBlock("speedRate", "const speedRate = () => {") + ";",
      extractBlock("clipAtOutMs", "function clipAtOutMs(op) {"),
      extractBlock("timelinePlan", "function timelinePlan() {"),
      extractBlock("planEntryOutMs", "function planEntryOutMs(entry) {"),
      extractBlock("outMs", "function outMs(srcMs, atEnd) {"),
      extractLine("totalOutMs", "const totalOutMs = () => timelinePlan().reduce((sum, e) => sum + planEntryOutMs(e), 0);"),
      extractBlock("videoOverlayWindowOutMs", "function videoOverlayWindowOutMs(op) {"),
      extractBlock("exportOperations", "function exportOperations() {"),
      extractLine("EXPORT_KBPS", "const EXPORT_KBPS = { high: 12000, small: 4000, lossless: null };"),
      extractBlock("copyAudioMode", "function copyAudioMode() {"),
      extractBlock("isLosslessCopy", "function isLosslessCopy() {"),
      extractBlock("pushOp", "function pushOp(op, opts) {"),
      extractBlock("pushReplacing", "function pushReplacing(match, op, opts) {"),
      extractLine("editsKey", "const editsKey = (ops) => JSON.stringify(ops.filter((o) => o.tool !== \"removal\"), (k, v) => (k.startsWith(\"_\") || k === \"preset\" ? undefined : v));"),
      extractLine("defaultAudio", "const defaultAudio = () => ({ sys: { mute: false, vol: 100 }, mic: { mute: true, vol: 100 } });"),
      extractLine("audioChanged", "const audioChanged = () => JSON.stringify(VE.audio) !== JSON.stringify(defaultAudio());"),
      extractLine("untouched", "const untouched = () => !VE.ops.length && (!VE.dirty || audioChanged());"),
      extractLine("hasEdits", "const hasEdits = () => editsKey(VE.ops) !== editsKey(VE.baseOps) || audioChanged();"),
      extractLine("liveOverlay", "const liveOverlay = (op) => VE.ops.find((o) => o.id === op.id) || op;"),
      extractLine("draggedOp", "const draggedOp = (op) => (op.tool === \"overlay\" ? liveOverlay(op) : op);"),
      extractBlock("commitOverlay", "function commitOverlay(op, changes) {"),
      extractBlock("capPrevChain", "function capPrevChain(op, max) {"),
      extractLine("overlayStack", "const overlayStack = () => opsOf(\"overlay\").sort((a, b) => (a.z || 0) - (b.z || 0));"),
      extractBlock("scaleTarget", "function scaleTarget() {"),
      extractBlock("shapeRadius", "function shapeRadius(rect) {"),
      extractLine("editDragActive", "const editDragActive = () => !!VE.drag && [\"rect\", \"resize\", \"trim\"].includes(VE.drag.kind);"),
      extractBlock("undo", "function undo() {"),
      extractBlock("redo", "function redo() {"),
      extractBlock("removeOps", "function removeOps(match) {"),
      extractLine("even", "const even = (v) => Math.max(0, Math.round(v / 2) * 2);"),
      extractLine("scaleHeights", "const SCALE_HEIGHT_PRESETS = [2160, 1440, 1080, 720, 480, 360];"),
      extractLine("scalePercents", "const SCALE_PERCENT_PRESETS = [50, 25];"),
      extractBlock("effectiveSize", "function effectiveSize() {"),
      extractBlock("currentScalePresetKey", "function currentScalePresetKey() {"),
      extractBlock("changeCrop", "function changeCrop(change) {"),
      extractLine("pushCrop", "const pushCrop = (rect) => changeCrop(() => pushReplacing((o) => o.tool === \"crop\", { tool: \"crop\", rect }));"),
      extractBlock("videoKbps", "function videoKbps() {"),
      extractBlock("scaleForHeightPreset", "function scaleForHeightPreset(h) {"),
      extractBlock("scaleForPercent", "function scaleForPercent(pct) {"),
      extractBlock("applyScalePresetKey", "function applyScalePresetKey(key) {"),
      extractBlock("setScaleOp", "function setScaleOp(w, h, preset) {"),
      extractBlock("restoreRemoved", "function restoreRemoved(marker) {"),
      extractLine("rectsEqual", "const rectsEqual = (a, b) => !!a && !!b && a.x === b.x && a.y === b.y && a.w === b.w && a.h === b.h;"),
      extractBlock("endRectDrag", "function endRectDrag() {"),
      extractBlock("bringForward", "async function bringForward() {"),
      extractLine("closeAsking", "let closeAsking = false;"),
      extractBlock("closeWindow", "async function closeWindow(opts) {"),
      extractBlock("askUnsavedEdits", "async function askUnsavedEdits() {"),
      extractBlock("closeWindowAsked", "async function closeWindowAsked(quit) {"),
      extractBlock("addAlignedCameraOverlay", "async function addAlignedCameraOverlay(path, gen) {"),
    ].join("\n"),
    sandbox,
    { filename: "video.js (extracted)" }
  );
  return sandbox;
}

function baseState(ops) {
  return {
    dur: 20000,
    ops,
    baseOps: [],
    probe: { stream_copy_safe: true },
    audio: { sys: { mute: false, vol: 100 }, mic: { mute: false, vol: 100 } },
  };
}

// Overlay panel handlers keep the overlay copy they were built with. Editing the
// volume and then the start time through that same stale copy must change only the
// field being edited (the start time used to bring the volume back to 0).
{
  const sb = makeSandbox({ afterOpsChanged() {}, rememberOverlayValues() {} });
  sb.VE = Object.assign(baseState([]), { floor: 0, redo: [], undoMax: 50 });
  const stale = { tool: "overlay", kind: "video", id: "V", startMs: 0, endMs: 9000, volume: 0, opacity: 100, loop: false };
  sb.VE.ops.push(stale);
  vm.runInContext("commitOverlay", sb)(stale, { volume: 100 });
  vm.runInContext("commitOverlay", sb)(stale, { startMs: 3000 });
  vm.runInContext("commitOverlay", sb)(stale, { endMs: 8000 });
  const cur = sb.VE.ops.find((o) => o.id === "V");
  expect("overlay volume survives a later start edit", cur.volume === 100, cur.volume);
  expect("overlay start survives a later end edit", cur.startMs === 3000, cur.startMs);
  expect("overlay end is the edited value", cur.endMs === 8000, cur.endMs);
  expect("overlay range handlers clamp against the live overlay", src.includes("Math.max(0, liveOverlay(op).endMs - OV_MIN_MS)") && src.includes("liveOverlay(op).startMs + OV_MIN_MS"));
}

// An inserted section is only present as a movie= source inside the filter
// graph, so a plain stream copy of the main file must never be chosen for it.
{
  const sb = makeSandbox({ exportFormat: () => "mp4", exportQuality: () => "high" });
  sb.VE = baseState([{ tool: "clip", position: "end", missing: false, path: "C:/x/clip.mp4", durationMs: 3000 }]);
  expect("isLosslessCopy is false with an inserted clip", vm.runInContext("isLosslessCopy()", sb) === false);
  sb.VE = baseState([{ tool: "clip", position: "end", missing: true, path: "C:/x/clip.mp4", durationMs: 3000 }]);
  expect("isLosslessCopy stays true when the only clip is missing", vm.runInContext("isLosslessCopy()", sb) === true);
  sb.VE = baseState([]);
  expect("isLosslessCopy stays true for an untouched recording", vm.runInContext("isLosslessCopy()", sb) === true);
  // A track the recording lacks keeps its default (muted) state and must not rule the copy out.
  sb.VE = { ...baseState([]), hasSys: true, hasMic: false, audio: { sys: { mute: false, vol: 100 }, mic: { mute: true, vol: 100 } } };
  expect("isLosslessCopy ignores the mic state without a mic track", vm.runInContext("isLosslessCopy()", sb) === true);
  sb.VE = { ...baseState([]), hasSys: true, hasMic: true, audio: { sys: { mute: false, vol: 100 }, mic: { mute: true, vol: 100 } } };
  expect("a muted mic no longer rules the stream copy out", vm.runInContext("isLosslessCopy()", sb) === true);
  expect("a muted mic keeps only the first audio stream", vm.runInContext("copyAudioMode()", sb) === "first", String(vm.runInContext("copyAudioMode()", sb)));
  // A recording with both tracks audible: the picture is copied, the sound is mixed into one stream.
  const mode = (hasSys, hasMic, sys, mic) => {
    sb.VE = { ...baseState([]), hasSys, hasMic, audio: { sys, mic } };
    return vm.runInContext("copyAudioMode()", sb);
  };
  const on = { mute: false, vol: 100 };
  expect("sys and mic both plain give a mixed copy", mode(true, true, on, on) === "mix", String(mode(true, true, on, on)));
  expect("a single sys track is copied as it is", mode(true, false, on, { mute: true, vol: 100 }) === "all");
  expect("a muted sys track needs a real re-encode", mode(true, true, { mute: true, vol: 100 }, on) === null);
  expect("a changed mic volume needs a real re-encode", mode(true, true, on, { mute: false, vol: 80 }) === null);
  expect("a changed sys volume without a mic needs a real re-encode", mode(true, false, { mute: false, vol: 80 }, on) === null);
  sb.VE = { ...baseState([]), hasSys: false, hasMic: false, audio: { sys: { mute: true, vol: 50 }, mic: { mute: true, vol: 100 } } };
  expect("isLosslessCopy ignores the state of absent tracks", vm.runInContext("isLosslessCopy()", sb) === true);
}

// The preview's second box of a double frame sits inside the border, at inset
// 2t..3t like the export's second drawbox.
expect("double frame preview puts its outline inside the border", src.includes("el.style.outlineOffset = `${-3 * px}px`;"));

// Overlays stack by a number given at creation, not by position in the op list:
// editing the lower one re-pushes it at the end of the list, and the export must
// still draw it below the one added later.
{
  const sb = makeSandbox({
    exportFormat: () => "mp4", exportQuality: () => "high", afterOpsChanged: () => {},
  });
  sb.VE = baseState([]);
  Object.assign(sb.VE, { floor: 0, undoMax: 50, redo: [], w: 1920, h: 1080, fps: 30 });
  const frame = (id, color) => ({ tool: "overlay", id, kind: "frame", startMs: 0, endMs: 10000, rect: { x: 10, y: 10, w: 100, h: 100 }, color, opacity: 100, thickness: 4, style: "solid" });
  vm.runInContext("pushOp", sb)(frame("A", "#ff0000"));
  vm.runInContext("pushOp", sb)(frame("B", "#00ff00"));
  const a = sb.VE.ops.find((o) => o.id === "A");
  vm.runInContext("pushReplacing", sb)((o) => o.id === "A", Object.assign({}, a, { opacity: 50 }));
  expect("the edited overlay moved to the end of the op list", sb.VE.ops[sb.VE.ops.length - 1].id === "A");
  const ops = vm.runInContext("exportOperations()", sb);
  expect("the export retains both overlays and their stacking order", ops.length === 2 && ops[0].z === 2 && ops[1].z === 1);
  expect("the export carries the edited frame without undo history", ops[1].color === "#ff0000" && ops[1].opacity === 50 && !("_prev" in ops[1]));
}

// Dragging an overlay must leave a real undo step that restores where it was.
// The live drag moves the op in place, so the step has to be built from the
// original position; a text op has no rect and used to get an empty one.
{
  const sb = makeSandbox({
    changed: 0,
    afterOpsChanged: () => { sb.changed++; }, renderSnapGuides: () => {}, renderRects: () => {}, RECT_MIN_PX: 16,
    snapRect: (r) => r,
  });
  sb.VE = baseState([]);
  Object.assign(sb.VE, { floor: 0, undoMax: 50, redo: [], drag: null, guide: null });
  const text = { tool: "overlay", id: "T", kind: "text", startMs: 0, endMs: 5000, x: 100, y: 100, text: "hi" };
  vm.runInContext("pushOp", sb)(text);
  const before = sb.VE.ops.length;
  sb.changed = 0;
  // What pointerdown and pointermove leave behind after a 50 px drag to the right.
  text.x = 150;
  sb.VE.drag = { kind: "rect", op: text, handle: null, start: { x: 0, y: 0 }, orig: { x: 100, y: 100, w: 0, h: 0 }, live: null, livePoint: { x: 150, y: 100 } };
  vm.runInContext("endRectDrag()", sb);
  const now = sb.VE.ops.find((o) => o.id === "T");
  expect("a text drag creates one replacing op", sb.VE.ops.length === before && !!now._prev);
  expect("a text drag keeps the new position", now.x === 150 && now.y === 100);
  expect("a text drag never gives the text a rect", now.rect === undefined && now._prev.rect === undefined);
  expect("a text drag runs the op-changed path (dirty flag, autosave)", sb.changed === 1, String(sb.changed));
  vm.runInContext("undo()", sb);
  const undone = sb.VE.ops.find((o) => o.id === "T");
  expect("undoing a text drag restores the old position", undone.x === 100 && undone.y === 100, JSON.stringify(undone));

  // A click without movement is no edit at all and must not add a rect.
  const still = sb.VE.ops.find((o) => o.id === "T");
  sb.VE.drag = { kind: "rect", op: still, handle: null, start: { x: 0, y: 0 }, orig: { x: 100, y: 100, w: 0, h: 0 }, live: null, livePoint: { x: 100, y: 100 } };
  const len = sb.VE.ops.length, redoLen = sb.VE.redo.length;
  vm.runInContext("endRectDrag()", sb);
  expect("a text click without movement changes nothing", sb.VE.ops.length === len && sb.VE.redo.length === redoLen && still.rect === undefined);

  // A frame overlay: the drag changes op.rect in place, undo must bring back the original.
  const frame = { tool: "overlay", id: "F", kind: "frame", startMs: 0, endMs: 5000, rect: { x: 10, y: 10, w: 100, h: 100 } };
  vm.runInContext("pushOp", sb)(frame);
  frame.rect = { x: 60, y: 10, w: 100, h: 100 };
  sb.VE.drag = { kind: "rect", op: frame, handle: null, start: { x: 0, y: 0 }, orig: { x: 10, y: 10, w: 100, h: 100 }, live: frame.rect, livePoint: null };
  vm.runInContext("endRectDrag()", sb);
  expect("a frame drag keeps the new rect", sb.VE.ops.find((o) => o.id === "F").rect.x === 60);
  vm.runInContext("undo()", sb);
  const back = sb.VE.ops.find((o) => o.id === "F");
  expect("undoing a frame drag restores the original rect", back.rect.x === 10 && back.rect.w === 100, JSON.stringify(back.rect));
}

// A cut-position clip whose stored position now lies past the end (trimmed away
// after the insert) is placed at the end, not dropped from the plan.
{
  const sb = makeSandbox({ exportFormat: () => "mp4", exportQuality: () => "high" });
  const clip = { tool: "clip", position: "cut", atMs: 30000, missing: false, hasAudio: false, path: "C:/x/clip.mp4", durationMs: 5000 };
  sb.VE = baseState([clip, { tool: "trim", startMs: 0, endMs: 10000 }]);
  const plan = vm.runInContext("timelinePlan()", sb);
  expect("a clip past the total goes to the end", plan.length === 2 && plan[1].type === "clip" && plan[1].op.atMs === 30000, JSON.stringify(plan.map((e) => e.type)));
  expect("the total counts that clip", vm.runInContext("totalOutMs()", sb) === 15000);
}

// Closing while an export runs: with the edit state not kept, the confirm must
// also warn about unexported edits.
async function closeChecks() {
  for (const [keep, dirty, warns] of [[false, true, true], [true, true, false], [false, false, false]]) {
    const texts = [];
    const sb = makeSandbox({
      t: (k) => k, confirmDialog: async ({ message }) => { texts.push(message); return false; },
      invoke: () => Promise.resolve(), saveEditStateNow: async () => true, appWin: winStub().win,
    });
    sb.VE = baseState([{ tool: "cut", startMs: 0, endMs: 1000 }]);
    Object.assign(sb.VE, { exporting: true, dirty, editStateKeepOn: keep });
    await vm.runInContext("closeWindow()", sb);
    expect(`export close confirm (keep=${keep}, dirty=${dirty}) ${warns ? "warns" : "does not warn"} about unexported edits`, texts.length === 1 && texts[0].includes("veCloseUnsaved") === warns, texts.join("|"));
  }
}

function winStub() {
  const log = [];
  const ok = (name) => () => { log.push(name); return Promise.resolve(); };
  return { log, win: { close: ok("close"), unminimize: ok("unminimize"), show: ok("show"), setFocus: ok("focus") } };
}

// Every close path (button, Escape, and the backend's held-back Alt+F4 / taskbar / quit close) asks
// only when edits exist that no export covered, and lets the backend's close through only after
// the answer: "allow" before the window closes, "cancel" when the person keeps it open.
async function closeAskChecks() {
  const ops = [{ tool: "cut", startMs: 0, endMs: 1000 }];
  // `answer` is what the dialog returns: true = the confirm button (Save, or Export without a kept
  // draft), "alt" = Don't save, false = Cancel / Esc / click outside.
  const cases = [
    { name: "no edits closes at once", ops: [], dirty: false, answer: true, asks: false, closes: true },
    { name: "edits already exported (not dirty) close at once", ops, dirty: false, answer: true, asks: false, closes: true },
    { name: "unexported edits ask, Save keeps the draft and closes", ops, dirty: true, answer: true, asks: true, closes: true, saves: 1, discards: 0 },
    { name: "unexported edits ask, Don't save discards the draft and closes", ops, dirty: true, answer: "alt", asks: true, closes: true, saves: 0, discards: 1 },
    { name: "unexported edits ask, Cancel keeps the window", ops, dirty: true, answer: false, asks: true, closes: false, saves: 0, discards: 0 },
    { name: "app quit with unexported edits asks", ops, dirty: true, answer: true, asks: true, closes: true, opts: { quit: true }, saves: 1, discards: 0 },
    { name: "app quit without edits closes silently", ops: [], dirty: false, answer: true, asks: false, closes: true, opts: { quit: true } },
    { name: "app quit during a clean export closes without the export question", ops: [], dirty: false, answer: true, asks: false, closes: true, opts: { quit: true }, exporting: true },
    { name: "no kept draft: Export opens the Export tab and stays", ops, dirty: true, keep: false, answer: true, asks: true, closes: false, saves: 0, discards: 0, panel: "ve-panel-export" },
    { name: "no kept draft: Don't save closes", ops, dirty: true, keep: false, answer: "alt", asks: true, closes: true, saves: 0, discards: 1 },
    { name: "no kept draft: Cancel stays", ops, dirty: true, keep: false, answer: false, asks: true, closes: false, saves: 0, discards: 0 },
  ];
  for (const c of cases) {
    const stub = winStub();
    const acks = [];
    const dialogs = [];
    const panels = [];
    let asked = 0;
    let saves = 0;
    let discards = 0;
    const sb = makeSandbox({
      t: (k) => k, confirmDialog: async (o) => { asked += 1; dialogs.push(o); return c.answer; },
      invoke: (cmd, args) => {
        if (cmd === "video_editor_close_ack") acks.push(args.state);
        if (cmd === "discard_edit_state") discards += 1;
        return Promise.resolve();
      },
      saveEditStateNow: async () => { saves += 1; return true; }, stopEditStateAutosave: () => {}, appWin: stub.win, showPanel: (id) => panels.push(id),
    });
    sb.VE = baseState(c.ops);
    Object.assign(sb.VE, { exporting: !!c.exporting, dirty: c.dirty, editStateKeepOn: c.keep !== false, src: "C:/a.mp4" });
    await vm.runInContext("(o) => closeWindow(o)", sb)(c.opts);
    const closed = stub.log.includes("close");
    const detail = `asked=${asked} acks=${acks} win=${stub.log} saves=${saves} discards=${discards} panels=${panels}`;
    expect(`close: ${c.name}`, (asked === 1) === c.asks && closed === c.closes && (c.closes ? acks.join() === "allow" : acks.join() === "cancel"), detail);
    if (c.closes) expect(`close: ${c.name} allows before closing`, acks[0] === "allow" && stub.log.lastIndexOf("close") === stub.log.length - 1, detail);
    if (c.discards !== undefined) expect(`close: ${c.name} (discard count)`, discards === c.discards, detail);
    if (c.saves !== undefined) expect(`close: ${c.name} (draft saves)`, saves === c.saves, detail);
    if (c.panel) expect(`close: ${c.name} shows ${c.panel}`, panels.join() === c.panel, detail);
    if (c.asks) {
      const d = dialogs[0];
      expect(`close: ${c.name} confirm is Save/Export, never danger-styled`, d.confirmLabel === (c.keep === false ? "veGoExport" : "save") && d.altLabel === "veDontSave" && d.cancelLabel === "cancel" && d.danger !== true, JSON.stringify(d));
      expect(`close: ${c.name} words the draft state`, d.message === (c.keep === false ? "veCloseUnsavedNoKeep" : "veCloseUnsavedKeep"), d.message);
    }
  }
  // The source switch asks the same question, and the ffmpeg download never reloads over unexported edits.
  const loadHandler = src.slice(src.indexOf('listen("video-editor-load"'), src.indexOf('listen("ve-close-requested"'));
  expect("source switch: asks through askUnsavedEdits", loadHandler.includes("await askUnsavedEdits()") && !loadHandler.includes("confirmDialog"), "");
  expect("source switch: Save stores the draft first", /choice === "save"[\s\S]{0,160}saveEditStateNow\(\)/.test(loadHandler), "");
  const onDone = src.slice(src.indexOf('$("ve-ffmpeg-get").addEventListener'), src.indexOf("export function showPanel"));
  expect("ffmpeg download: keeps unexported edits", /if \(VE\.dirty && hasEdits\(\)\) await reprobeSource\(\); else await reloadCurrentSource\(\);/.test(onDone), onDone);
  // A second request while the question is open is ignored (Alt+F4 pressed twice).
  const stub = winStub();
  let asked = 0;
  let answer;
  const sb = makeSandbox({
    t: (k) => k, confirmDialog: () => { asked += 1; return new Promise((r) => { answer = r; }); },
    invoke: () => Promise.resolve(), saveEditStateNow: async () => true, stopEditStateAutosave: () => {}, appWin: stub.win,
  });
  sb.VE = baseState([{ tool: "cut", startMs: 0, endMs: 1000 }]);
  Object.assign(sb.VE, { dirty: true, src: "C:/a.mp4" });
  const closeFn = vm.runInContext("(o) => closeWindow(o)", sb);
  const first = closeFn();
  await new Promise((r) => setTimeout(r, 5));
  await closeFn();
  expect("close: a second close request while the question is open asks nothing more", asked === 1, String(asked));
  answer(false);
  await first;
}

// A recording opened while the camera overlay of the previous one is still being
// probed must not end up with that overlay.
async function cameraOverlayRaceCheck() {
  let release;
  const held = new Promise((r) => { release = r; });
  const sb = makeSandbox({
    invoke: (cmd) => (cmd === "probe_extra_video_source" ? held : Promise.resolve(null)),
    even: (n) => Math.round(n / 2) * 2, snapRect: (r) => r, newId: () => "cam1",
    afterOpsChanged: () => {},
  });
  sb.VE = baseState([]);
  Object.assign(sb.VE, { floor: 0, undoMax: 50, redo: [], loadGen: 1, w: 1920, h: 1080, selOv: null });
  const pending = vm.runInContext("addAlignedCameraOverlay", sb)("C:/cam.mp4", 1);
  sb.VE.loadGen = 2; // a second load started and reset the editor
  release({ duration_ms: 5000, has_audio: false });
  await pending;
  expect("a camera overlay from a superseded load is dropped", !sb.VE.ops.some((o) => o.path === "C:/cam.mp4"), JSON.stringify(sb.VE.ops));
  // Same load still current: the overlay arrives.
  const sb2 = makeSandbox({
    invoke: (cmd) => Promise.resolve(cmd === "probe_extra_video_source" ? { duration_ms: 5000, has_audio: false } : null),
    even: (n) => Math.round(n / 2) * 2, snapRect: (r) => r, newId: () => "cam1",
    afterOpsChanged: () => {}, OV_MIN_MS: 100,
  });
  sb2.VE = baseState([]);
  Object.assign(sb2.VE, { floor: 0, undoMax: 50, redo: [], loadGen: 1, w: 1920, h: 1080, selOv: null });
  await vm.runInContext("addAlignedCameraOverlay", sb2)("C:/cam.mp4", 1);
  expect("a camera overlay of the current load is added", sb2.VE.ops.some((o) => o.path === "C:/cam.mp4"));
  // A sidecar start at or past the screen recording's end gives no usable overlay.
  const sb3 = makeSandbox({
    invoke: (cmd) => Promise.resolve(cmd === "probe_extra_video_source" ? { duration_ms: 5000, has_audio: false } : { overlay_start_ms: 19950 }),
    even: (n) => Math.round(n / 2) * 2, snapRect: (r) => r, newId: () => "cam1",
    afterOpsChanged: () => {}, OV_MIN_MS: 100,
  });
  sb3.VE = baseState([]);
  Object.assign(sb3.VE, { floor: 0, undoMax: 50, redo: [], loadGen: 1, w: 1920, h: 1080, selOv: null });
  await vm.runInContext("addAlignedCameraOverlay", sb3)("C:/cam.mp4", 1);
  expect("a camera overlay starting at the very end is skipped", sb3.VE.ops.length === 0 && sb3.VE.selOv === null, JSON.stringify(sb3.VE.ops));
  // The export escapes apostrophes itself, so such a path is added like any other.
  const toasts = [];
  const sb4 = makeSandbox({
    invoke: (cmd) => Promise.resolve(cmd === "probe_extra_video_source" ? { duration_ms: 5000, has_audio: false } : null),
    even: (n) => Math.round(n / 2) * 2, snapRect: (r) => r, newId: () => "cam1",
    afterOpsChanged: () => {}, OV_MIN_MS: 100, toast: (m) => toasts.push(m), t: (k) => k,
  });
  sb4.VE = baseState([]);
  Object.assign(sb4.VE, { floor: 0, undoMax: 50, redo: [], loadGen: 1, w: 1920, h: 1080, selOv: null });
  await vm.runInContext("addAlignedCameraOverlay", sb4)("C:/Users/O'Brien/cam.mp4", 1);
  expect("a camera overlay with an apostrophe in its path is added", sb4.VE.ops.length === 1 && toasts.length === 0, JSON.stringify([sb4.VE.ops.length, toasts]));
}

// An export that finishes after another recording was opened in the editor must
// not touch that recording's unsaved flag, saved edit state or "Move to" target.
async function exportLoadRaceCheck() {
  const els = {};
  const el = (id) => els[id] || (els[id] = {
    textContent: "", value: "", disabled: false,
    classList: { add() {}, remove() {}, toggle() {} }, setAttribute() {},
  });
  let release;
  const held = new Promise((r) => { release = r; });
  const calls = [];
  const rect = { x: 0, y: 0, w: 960, h: 540 };
  const sb = {
    VE: { exporting: false, ffmpeg: true, src: "C:/a.mp4", dirty: false, editStateKeepOn: true, loadGen: 1, lastExport: "",
      w: 1280, h: 720, dur: 5000, fps: 30, ops: [{ tool: "crop", rect }, { tool: "speed", rate: 1.3, pitch: false }] },
    $: el, t: (k) => k, toast: () => {},
    invoke: (cmd, args) => { calls.push([cmd, args]); return cmd === "export_video" ? held : Promise.resolve(null); },
    totalOutMs: () => 5000, copyAudioMode: () => null, exportFormat: () => "mp4", exportQuality: () => "high",
    formatExt: () => "mp4", destPath: () => "C:/out/a.mp4", showExportErrorDetails: () => {},
    exportEta: { reset() {} }, setProgress: () => {},
    videoKbps: () => 1000, fmtBytes: String, LANG: "en", confirmDialog: async () => false, noteFfmpeg: () => {},
    exportAfterMessages: () => [],
    parseFfmpegError: () => ({ message: "x", details: "" }), applyExportGate: () => {}, syncExportButton: () => {},
  };
  vm.createContext(sb);
  vm.runInContext(
    [
      extractBlock("clearExportStatus", "function clearExportStatus() {"),
      DRAFT_TEXT + extractBlock("startExport", "async function startExport(toClipboard) {"),
      extractBlock("exportOperations", "function exportOperations() {"),
      extractBlock("exportGraphSource", "function exportGraphSource(ops) {"),
    ].join(String.fromCharCode(10)),
    sb,
    { filename: "video.js (extracted)" }
  );
  const running = vm.runInContext("startExport(false)", sb);
  await new Promise((r) => setTimeout(r, 0));
  const request = calls.find(([cmd]) => cmd === "export_video")?.[1].req;
  expect("the export sends the crop and speed as operations",
    JSON.stringify(request?.ops) === JSON.stringify([{ type: "crop", rect }, { type: "speed", rate: 1.3, pitch: false }]));
  expect("the export sends the source shape", request?.source?.width === 1280 && request.source.height === 720);
  // Recording B is opened while A still exports, and gets edited.
  sb.VE.loadGen = 2;
  sb.VE.src = "C:/b.mp4";
  sb.VE.dirty = true;
  release();
  await running;
  expect("a finished export of the previous recording keeps the new one dirty", sb.VE.dirty === true);
  expect("a finished export of the previous recording leaves the new one's saved edit state", !calls.some(([c, a]) => c === "discard_edit_state" && a.target === "C:/b.mp4"), JSON.stringify(calls));
  expect("a finished export of the previous recording does not set the Move to target", sb.VE.lastExport === "");
  expect("the export flag is released", sb.VE.exporting === false);
}

// An export that stops before writing anything (no folder picked, disk warning
// declined) must not leave "Exporting" and a 0% bar behind.
async function exportIdleCheck() {
  const els = {};
  const el = (id) => els[id] || (els[id] = {
    textContent: "", value: "", disabled: false, _hidden: false,
    classList: { add(c) { if (c === "hidden") els[id]._hidden = true; }, remove(c) { if (c === "hidden") els[id]._hidden = false; }, toggle() {} },
    setAttribute() {},
  });
  const scenarios = [
    ["no folder picked", (cmd) => (cmd === "export_video" ? Promise.reject("export destination not recognized") : Promise.resolve(null)), true],
    ["disk warning declined", (cmd) => (cmd === "check_export_disk_space" ? Promise.resolve({ drive: "C:", free_mb: 1, needed_mb: 99 }) : Promise.resolve(null)), false],
  ];
  for (const [name, invokeStub, lossless] of scenarios) {
    for (const k of Object.keys(els)) delete els[k];
    const sb = {
      VE: { exporting: false, ffmpeg: true, src: "C:/a.mp4", ops: [] },
      $: el, t: (k) => k, toast: () => {}, invoke: invokeStub,
      totalOutMs: () => 5000, copyAudioMode: () => (lossless ? "all" : null), exportFormat: () => "mp4", exportQuality: () => "high",
      formatExt: () => "mp4", destPath: () => "C:/out/a.mp4", showExportErrorDetails: () => {},
      exportEta: { reset() {} }, setProgress: () => el("ve-export-progress-row").classList.remove("hidden"),
      exportOperations: () => [], exportGraphSource: () => ({}), keptSegments: () => [{ a: 0, b: 5000 }],
      videoKbps: () => 1000, fmtBytes: String, LANG: "en", confirmDialog: async () => false, noteFfmpeg: () => {},
    exportAfterMessages: () => [],
      parseFfmpegError: () => ({ message: "x", details: "" }), applyExportGate: () => {}, syncExportButton: () => {},
    };
    vm.createContext(sb);
    vm.runInContext(
      [
        extractBlock("clearExportStatus", "function clearExportStatus() {"),
        DRAFT_TEXT + extractBlock("startExport", "async function startExport(toClipboard) {"),
      ].join(String.fromCharCode(10)),
      sb,
      { filename: "video.js (extracted)" }
    );
    await vm.runInContext("startExport(false)", sb);
    const wantStatus = name === "no folder picked" ? "veExportDestRefused" : "";
    expect(`export that stops early (${name}) shows the right status line`, els["ve-export-status"].textContent === wantStatus, els["ve-export-status"].textContent);
    expect(`export that stops early (${name}) hides the progress row`, els["ve-export-progress-row"]._hidden === true);
  }
}

// Escape peels off one layer: a field being typed in (value restored, focus released), then the
// selected overlay, then the marked range, and only then the window.
{
  const log = [];
  const sb = {
    VE: { selOv: "o1", sel: { a: 1, b: 2 } },
    document: { activeElement: null },
    renderOverlayList: () => log.push("list"), renderOverlayEditor: () => log.push("editor"), renderRects: () => log.push("rects"),
    renderRegions: () => log.push("regions"), updateNudgeHint: () => log.push("hint"), closeWindow: () => log.push("close"),
    Event: class { constructor(type) { this.type = type; } },
    showPanel: (id) => log.push("panel:" + id),
    $: () => ({ classList: { contains: () => sb.__exportHidden } }),
    __exportHidden: true,
  };
  vm.createContext(sb);
  vm.runInContext(
    [
      extractLine("NON_TEXT_INPUT", 'const NON_TEXT_INPUT = new Set(["checkbox", "radio", "range", "button", "submit", "color", "file"]);'),
      extractLine("isTextField", 'const isTextField = (el) => !!el && (el.tagName === "TEXTAREA" || (el.tagName === "INPUT" && !NON_TEXT_INPUT.has(el.type)));'),
      "let fieldFocus = null;",
      extractBlock("handleEscape", "function handleEscape() {"),
    ].join("\n"),
    sb,
    { filename: "video.js (extracted)" }
  );
  const run = (code) => vm.runInContext(code, sb);
  const field = (value, type) => {
    const f = { tagName: "INPUT", type: type || "text", value, events: [], blurred: false };
    f.dispatchEvent = (ev) => f.events.push(ev.type);
    f.blur = () => { f.blurred = true; sb.document.activeElement = null; };
    return f;
  };
  const focusOn = (f, valueOnFocus) => {
    sb.__f = f;
    sb.document.activeElement = f;
    run(`fieldFocus = { el: __f, value: ${JSON.stringify(valueOnFocus)} }`);
  };
  // A typed-over field gets its old value back; overlay, range and window stay.
  const f = field("typed");
  focusOn(f, "name");
  expect("Escape in a field reports the field layer", run("handleEscape()") === "field");
  expect("Escape in a field restores the value it had on focus", f.value === "name", f.value);
  expect("Escape in a field announces only the live restore, never a commit", f.events.join() === "input", f.events.join());
  expect("Escape in a field releases the focus", f.blurred === true);
  expect("Escape in a field keeps overlay, range and window", sb.VE.selOv === "o1" && sb.VE.sel !== null && !log.includes("close"));
  // An untouched field is only blurred.
  const g = field("same");
  focusOn(g, "same");
  run("handleEscape()");
  expect("Escape in an untouched field fires no events", g.events.length === 0 && g.blurred);
  // A checkbox is no text field: it falls through to the layers below.
  sb.document.activeElement = { tagName: "INPUT", type: "checkbox" };
  expect("Escape on a checkbox takes the overlay layer", run("handleEscape()") === "overlay" && sb.VE.selOv === null);
  sb.document.activeElement = null;
  expect("Escape then clears the marked range", run("handleEscape()") === "selection" && sb.VE.sel === null);
  expect("the window is still open", !log.includes("close"));
  sb.__exportHidden = false;
  sb.VE.exporting = true;
  expect("Escape on the Export tab during an export still closes", run("handleEscape()") === "close" && log.includes("close"));
  log.length = 0;
  sb.VE.exporting = false;
  expect("Escape on the Export tab returns to the Edit tab", run("handleEscape()") === "panel" && log.includes("panel:ve-panel-edit") && !log.includes("close"), log.join());
  sb.__exportHidden = true;
  expect("Escape with nothing left closes the window", run("handleEscape()") === "close" && log.includes("close"));
}

// The key overlay preview uses the selected layout and fits labels to their cells.
{
  const keysSrc = fs.readFileSync(path.join(__dirname, "..", "ui", "videoKeys.js"), "utf8")
    .replace(/\r\n/g, "\n")
    .replace(/^import .*$/gm, "")
    .replace(/^export /gm, "");
  const sb = vm.createContext({ VE: { keyChars: {} } });
  vm.runInContext(keysSrc, sb, { filename: "videoKeys.js (extracted)" });
  const run = (code) => vm.runInContext(code, sb);
  // The preview and the export name a key alike: the Rust table is read and compared cap by cap.
  const rust = fs.readFileSync(path.join(__dirname, "..", "src-tauri", "src", "video_graph_keys.rs"), "utf8")
    .split("match vk {")[1].split("_ => return")[0];
  const caps = [...rust.matchAll(/^\s*((?:0x[0-9a-f]{2})(?: \| 0x[0-9a-f]{2})*) => ("(?:\\.|[^"\\])*"),/gm)]
    .flatMap(([, codes, cap]) => codes.split(" | ").map((code) => [Number(code), JSON.parse(cap.replace(/\\u\{([0-9a-f]+)\}/g, (_, hex) => String.fromCharCode(parseInt(hex, 16))))]));
  const differing = caps.filter(([vk, cap]) => run(`keyLabel(${vk})`) !== cap);
  expect("every named key reads the same in preview and export", caps.length > 50 && differing.length === 0, `${caps.length} ${JSON.stringify(differing)}`);
  expect("no recorded key of a common keyboard shows as a number", [0x5b, 0x61, 0x21, 0x24, 0x23, 0x2d, 0xe2, 0x87].every((vk) => !run(`keyLabel(${vk})`).startsWith("#")));
  sb.VE.keyChars = { Backquote: "ö", BracketLeft: "ß" };
  expect("character keys show what the keyboard layout prints", run("keyLabel(0xc0)") === "Ö" && run("keyLabel(0xdb)") === "ß" && run("keyLabel(0xba)") === ";");
  sb.VE.keyChars = {};
  sb.__op = { kind: "keys", preset: "game", rect: { x: 0, y: 0, w: 400, h: 250 }, color: "#ffffff", activeColor: "#0000ff", opacity: 100, startMs: 0, endMs: 5000, keys: [] };
  // A key box narrower than its grid never rounds to zero: ffmpeg's drawbox reads a width of 0 as
  // the whole frame width.
  const tiny = run("keysGridRects([new Array(14).fill(0x41), new Array(14).fill(0x42)], { x: 0, y: 0, w: 30, h: 3 })");
  expect("no key cell has a zero or negative size", tiny.length === 28 && tiny.every((c) => c.w >= 1 && c.h >= 1), JSON.stringify(tiny[0]));
  // An empty custom pick draws nothing, and the preview says so.
  sb.__empty = { ...sb.__op, preset: "custom", keys: [] };
  expect("an empty custom pick is flagged in the preview model", run("keysPreviewModel(__empty)").empty === true);
  // The preview model: same grid, the W key pressed; the pressed preset gets one sample bar.
  const grid = run("keysPreviewModel(__op)");
  expect("the preview draws the whole grid", grid.cells.length === 20 && !grid.empty && grid.bar === null, String(grid.cells.length));
  expect("the preview shows exactly one pressed sample key", grid.cells.filter((c) => c.active).length === 1 && grid.cells.find((c) => c.active).label === "W");
  sb.__pressed = { ...sb.__op, preset: "pressed" };
  const bar = run("keysPreviewModel(__pressed)");
  expect("the pressed preset previews a sample bar", bar.cells.length === 0 && bar.bar && bar.bar.w === 400 && bar.bar.label === "A");
}

// Remembered key colours and opacity, and an overlay range that must span something.
{
  const calls = [];
  const sb = { VE: {}, invoke: (cmd, args) => { calls.push([cmd, args.key, args.value]); return Promise.resolve(); } };
  vm.createContext(sb);
  vm.runInContext(extractBlock("rememberOverlayValues", "function rememberOverlayValues(kind, changes) {"), sb);
  vm.runInContext('rememberOverlayValues("keys", { color: "#112233", activeColor: "#445566", opacity: 40 })', sb);
  expect("the key colour is remembered for the next key overlay", sb.VE.ovKeysColorDefault === "#112233");
  expect("the pressed colour is remembered for the next key overlay", sb.VE.ovKeysActiveColorDefault === "#445566");
  expect("the key opacity is remembered for the next key overlay", sb.VE.ovKeysOpacityDefault === 40);
  expect("the key defaults are saved in the settings store", ["veOvLastKeysColor", "veOvLastKeysActiveColor", "veOvLastKeysOpacity"].every((k) => calls.some((c) => c[1] === k)), JSON.stringify(calls));

  const pushed = [];
  const rsb = {
    VE: { sel: null, dur: 10000, w: 1920, h: 1080, ovColorDefault: "#ffffff", ovKeysColorDefault: "#112233", ovKeysOpacityDefault: 40, ovKeysActiveColorDefault: "#445566", ops: [] },
    opOf: (tool) => (tool === "trim" ? rsb.trim : null), trim: null,
    TXT_READY: true, textsReady: Promise.resolve(), even: (n) => Math.round(n / 2) * 2, snapRect: (r) => r,
    pushOp: (op) => pushed.push(op), showPanel: () => {}, t: (k) => k, FONT_FILES: [["segoeui", "segoeui.ttf"]], Date,
  };
  vm.createContext(rsb);
  vm.runInContext([
    extractLine("OV_MIN_MS", "const OV_MIN_MS = 100;"),
    "let overlaySeq = 0; const newId = () => `ov${++overlaySeq}`;",
    extractBlock("markedRange", "function markedRange() {"),
    extractBlock("defaultRange", "function defaultRange() {"),
    extractBlock("centeredRect", "function centeredRect(fraction) {"),
    extractBlock("addOverlay", "async function addOverlay(kind) {"),
  ].join("\n"), rsb);
  // addOverlay only awaits when the texts are not ready yet, so with them ready it runs straight through.
  {
    vm.runInContext('addOverlay("keys")', rsb);
    const k = pushed[0];
    expect("a new key overlay starts with the remembered colour", k && k.color === "#112233", k && k.color);
    expect("a new key overlay starts with the remembered opacity", k && k.opacity === 40, k && String(k.opacity));
    expect("a new key overlay starts with the remembered pressed colour", k && k.activeColor === "#445566");
    expect("a new overlay without a mark covers the whole recording", k && k.startMs === 0 && k.endMs === 10000);
    rsb.VE.sel = { a: 3000, b: 3000 };
    vm.runInContext('addOverlay("keys")', rsb);
    expect("a collapsed mark does not make a zero-length overlay", pushed[1].endMs > pushed[1].startMs, JSON.stringify([pushed[1].startMs, pushed[1].endMs]));
    rsb.VE.sel = { a: 4000, b: 2000 };
    vm.runInContext('addOverlay("keys")', rsb);
    expect("a real mark (either direction) sets the overlay range", pushed[2].startMs === 2000 && pushed[2].endMs === 4000);
    rsb.VE.sel = null;
    rsb.trim = { startMs: 500, endMs: 500 };
    vm.runInContext('addOverlay("keys")', rsb);
    expect("a degenerate trim falls back to the whole recording", pushed[3].startMs === 0 && pushed[3].endMs === 10000);

  }
}

// The export tab and the button beside Export: three tabs switch the panels, "Stop export" shows
// only while an export runs and cancels it.
{
  const mk = (id, extra) => {
    const el = { id, hidden: false, cls: new Set(), attrs: {}, dataset: {}, textContent: "", focused: false, ...extra };
    el.classList = { toggle: (name, on) => { if (on) el.cls.add(name); else el.cls.delete(name); }, contains: (name) => el.cls.has(name) };
    el.setAttribute = (k, v) => { el.attrs[k] = v; };
    el.focus = () => { el.focused = true; };
    return el;
  };
  const panels = ["ve-panel-edit", "ve-panel-overlays", "ve-panel-export"].map((id) => mk(id));
  const tabs = [["ve-tab-edit", "ve-panel-edit"], ["ve-tab-overlays", "ve-panel-overlays"], ["ve-tab-export", "ve-panel-export"]].map(([id, panel]) => mk(id, { dataset: { panel } }));
  const byId = Object.fromEntries([...panels, ...tabs].map((x) => [x.id, x]));
  byId["ve-export-cancel"] = mk("ve-export-cancel");
  const calls = [];
  const entered = [];
  const sb = {
    VE: { exporting: false },
    enter: (el) => entered.push(el.id),
    document: { querySelectorAll: (sel) => (sel === ".ve-panel" ? panels : sel === ".ve-tab" ? tabs : []) },
    $: (id) => byId[id], t: (k) => `<${k}>`,
    invoke: (cmd) => { calls.push(cmd); return Promise.resolve(); },
    closeWindow: () => calls.push("closeWindow"),
    // The real one lives in videoExport.js (covered by video_export_cancel_check.js).
    requestExportCancel: () => { if (sb.VE.exporting) calls.push("cancel_export"); },
  };
  vm.createContext(sb);
  vm.runInContext([
    extractBlock("showPanel", "function showPanel(id) {"),
    extractBlock("syncExportButton", "function syncExportButton() {"),
    extractBlock("stopExport", "function stopExport() {"),
  ].join("\n"), sb);
  const run = (code) => vm.runInContext(code, sb);
  const shown = () => panels.filter((p) => !p.cls.has("hidden")).map((p) => p.id).join();
  run('showPanel("ve-panel-export")');
  expect("the Export tab shows the export panel only", shown() === "ve-panel-export", shown());
  run('showPanel("ve-panel-export"); showPanel("ve-panel-edit"); showPanel("ve-panel-export")');
  expect("only a panel that was not shown moves in", entered.join() === "ve-panel-edit,ve-panel-export", entered.join());
  expect("the Export tab is the selected one", byId["ve-tab-export"].attrs["aria-selected"] === "true" && byId["ve-tab-edit"].attrs["aria-selected"] === "false");
  expect("the html has the third tab wired to the export panel", /id="ve-tab-export"[^>]*data-panel="ve-panel-export"[^>]*data-i18n="veTabExport"/.test(fs.readFileSync(path.join(__dirname, "..", "ui", "video.html"), "utf8")));
  // Idle: the Stop button is hidden and a stray click cancels nothing.
  run("syncExportButton()");
  expect("idle, the Stop export button is hidden", byId["ve-export-cancel"].cls.has("hidden"));
  run("stopExport()");
  expect("idle, a click on Stop export cancels nothing and leaves the panel", calls.length === 0 && shown() === "ve-panel-export", calls.join());
  // Running: the button shows and cancels.
  sb.VE.exporting = true;
  run("syncExportButton()");
  expect("while exporting, the Stop export button is shown", !byId["ve-export-cancel"].cls.has("hidden"));
  run("stopExport()");
  expect("Stop export cancels the running export and stays on the panel", calls.join() === "cancel_export" && shown() === "ve-panel-export", calls.join());
  sb.VE.exporting = false;
  run("syncExportButton()");
  expect("the Stop export button is hidden again once the export ended", byId["ve-export-cancel"].cls.has("hidden"));
  const videoHtml = fs.readFileSync(path.join(__dirname, "..", "ui", "video.html"), "utf8");
  expect("the html starts the Stop export button hidden and labelled Stop export", /<button id="ve-export-cancel"[^>]*class="[^"]*\bhidden\b[^"]*"[^>]*data-i18n="veStopExport"/.test(videoHtml));
  expect("the title bar has no Export button", !videoHtml.includes('id="ve-export-' + 'open"'));
}

// Keyboard and screen reader: trim handles are millisecond sliders, mute buttons say what a click
// does and report their state, op rows are buttons that select and seek, Delete removes the op.
{
  const html = fs.readFileSync(path.join(__dirname, "..", "ui", "video.html"), "utf8");
  const tag = (id) => (html.match(new RegExp(`<[^>]*id="${id}"[^>]*>`)) || [""])[0];
  for (const id of ["ve-trim-a", "ve-trim-b"]) expect(`${id} is a slider`, /role="slider"/.test(tag(id)), tag(id));
  expect("the timeline group carries no value attributes", !/aria-value/.test(tag("ve-timeline")) && !/aria-valuenow/.test(src.split("function renderPlayhead")[1].split("\n}\n")[0]));
  expect("the mute buttons start with aria-pressed", /aria-pressed=/.test(tag("ve-mute-sys")) && /aria-pressed=/.test(tag("ve-mute-mic")));
  expect("the export name label points at its field", /<label for="ve-export-name"/.test(html));
  expect("the shortcuts close button is a plain button", /<button[^>]*id="shortcuts-modal-close"[^>]*type="button"|<button[^>]*type="button"[^>]*id="shortcuts-modal-close"/.test(html));

  const attrs = {};
  const sb = { t: (k) => `<${k}>`, fmtTime: (ms) => `${ms}ms`, VE: { audio: { sys: { mute: false }, mic: { mute: true } } } };
  vm.createContext(sb);
  vm.runInContext([
    extractBlock("setTimeValue", "function setTimeValue(el, ms, durMs) {"),
    extractBlock("muteKey", "function muteKey(id, key, kind) {"),
  ].join("\n"), sb);
  sb.__el = { setAttribute: (k, v) => { attrs[k] = v; } };
  vm.runInContext("setTimeValue(__el, 1500, 4000)", sb);
  expect("a trim handle reports milliseconds", attrs["aria-valuenow"] === "1500" && attrs["aria-valuemax"] === "4000" && attrs["aria-valuemin"] === "0", JSON.stringify(attrs));
  expect("a trim handle reads out the time", /veA11y|a11yTimeOfTotal/.test(attrs["aria-valuetext"]), attrs["aria-valuetext"]);
  const mk = (id, key, kind) => vm.runInContext(`muteKey(${JSON.stringify(id)}, ${JSON.stringify(key)}, ${JSON.stringify(kind)})`, sb);
  expect("an unmuted system track offers Mute", mk("ve-mute-sys", "veMuteSystem", "sys") === "veMuteSystem");
  expect("a muted mic track offers Unmute", mk("ve-mute-mic", "veMuteMic", "mic") === "veUnmuteMic");
  sb.VE.audio.sys.mute = true;
  expect("a muted system track offers Unmute", mk("ve-mute-sys", "veMuteSystem", "sys") === "veUnmuteSystem");
  expect("a volume slider keeps its name when muted", mk("ve-vol-mic", "veVolumeMic", "mic") === "veVolumeMic");
  // The labels of the real function: a fixed accessible name, the tooltip swaps.
  {
    const els = {};
    const mkEl = () => ({ disabled: false, title: "", attrs: {}, setAttribute(k, v) { this.attrs[k] = v; } });
    for (const id of ["ve-mute-mic", "ve-vol-mic", "ve-mute-sys", "ve-vol-sys"]) els[id] = mkEl();
    const sb2 = { t: (k) => `<${k}>`, $: (id) => els[id], SILENT_FORMATS: new Set(), exportFormat: () => "mp4", VE: { hasMic: true, hasSys: true, audio: { sys: { mute: false }, mic: { mute: true } } } };
    vm.createContext(sb2);
    vm.runInContext([
      extractBlock("muteKey", "function muteKey(id, key, kind) {"),
      extractBlock("updateAudioLabels", "export function updateAudioLabels() {").replace("export function", "function"),
    ].join("\n"), sb2);
    vm.runInContext("updateAudioLabels()", sb2);
    expect("a muted mic button keeps its accessible name", els["ve-mute-mic"].attrs["aria-label"] === "<veMuteMic>", els["ve-mute-mic"].attrs["aria-label"]);
    expect("a muted mic button's tooltip offers Unmute", els["ve-mute-mic"].title === "<veUnmuteMic>", els["ve-mute-mic"].title);
    expect("an unmuted system button names and tips Mute", els["ve-mute-sys"].attrs["aria-label"] === "<veMuteSystem>" && els["ve-mute-sys"].title === "<veMuteSystem>");
    sb2.VE.hasMic = false;
    vm.runInContext("updateAudioLabels()", sb2);
    expect("a missing track says why in name and tooltip", els["ve-mute-mic"].attrs["aria-label"] === "<veNoMicTrack>" && els["ve-mute-mic"].title === "<veNoMicTrack>");
  }

  // Op rows: the label is a button; click selects (overlay) and seeks; Delete removes.
  const log = [];
  const osb = {
    VE: { selOv: null }, seek: (ms) => log.push(`seek${ms}`), showPanel: (id) => log.push(id), renderOverlayList: () => {}, renderOverlayEditor: () => {},
    renderRects: () => {}, updateNudgeHint: () => {}, renderRegions: () => {}, changeCrop: (fn) => { log.push("crop"); fn(); }, removeOps: () => log.push("remove"),
  };
  vm.createContext(osb);
  vm.runInContext([extractBlock("deleteOp", "function deleteOp(op) {"), extractBlock("selectOp", "function selectOp(op) {"), extractBlock("selectOverlay", "function selectOverlay(id) {")].join("\n"), osb);
  osb.__ov = { tool: "overlay", id: "o9", startMs: 700 };
  vm.runInContext("selectOp(__ov)", osb);
  expect("selecting an overlay row opens it and seeks to its start", osb.VE.selOv === "o9" && log.join() === "ve-panel-overlays,seek700", log.join());
  log.length = 0;
  osb.__tr = { tool: "trim", startMs: 0 };
  vm.runInContext("selectOp(__tr)", osb);
  expect("a plain row only seeks", log.join() === "seek0" && osb.VE.selOv === "o9", log.join());
  log.length = 0;
  osb.__sp = { tool: "speed" };
  vm.runInContext("selectOp(__sp)", osb);
  expect("a row without a start time does not seek", log.length === 0, log.join());
  osb.__cr = { tool: "crop" };
  vm.runInContext("deleteOp(__cr)", osb);
  vm.runInContext("deleteOp(__tr)", osb);
  expect("deleting a crop goes through the crop change", log.join() === "crop,remove,remove", log.join());
  expect("the op row label is a button handling Delete", /label = document\.createElement\("button"\)[\s\S]{0,400}"Delete"/.test(src));
  expect("the fade label takes its unit from the translation", /\$\{t\("veUnitMs"\)\}/.test(src) && !/op\.outMs\} ms`/.test(src));
}

// Small function fixes: one check per finding.
const pending = [];
{
  // Still frame: a second click while the first extraction runs does nothing.
  {
    let handler = null, calls = 0, release = null;
    const still = { disabled: false, addEventListener: (_, fn) => { handler = fn; } };
    const sb = {
      $: () => still, VE: { src: "a.mp4", playhead: 120, exporting: false, ffmpeg: true }, t: (k) => k, toast: () => {}, noteFfmpeg: () => {}, errMessageLogged: () => "",
      invoke: () => { calls++; return new Promise((res) => { release = res; }); },
    };
    vm.createContext(sb);
    vm.runInContext(extractBlock("still", '$("ve-still").addEventListener("click", async () => {') + ");", sb);
    const first = handler();
    handler();
    expect("a second click on the still button starts no second extraction", calls === 1 && still.disabled === true, String(calls));
    release("x");
    pending.push(first.then(() => expect("the still button is usable again afterwards", still.disabled === false)));
  }
  // A failure that reports ffmpeg missing leaves the button off (noteFfmpeg sets VE.ffmpeg = false).
  {
    let handler = null;
    const still = { disabled: false, addEventListener: (_, fn) => { handler = fn; } };
    const sb = {
      $: () => still, VE: { src: "a.mp4", playhead: 120, exporting: false, ffmpeg: true }, t: (k) => k, toast: () => {}, errMessageLogged: () => "",
      noteFfmpeg: () => { sb.VE.ffmpeg = false; still.disabled = true; },
      invoke: () => Promise.reject("ffmpeg-missing"),
    };
    vm.createContext(sb);
    vm.runInContext(extractBlock("still", '$("ve-still").addEventListener("click", async () => {') + ");", sb);
    pending.push(handler().then(() => expect("the still button stays off when ffmpeg turned out missing", still.disabled === true)));
  }
  // Marking in/out outside the kept part says why instead of doing nothing.
  {
    const handlers = {};
    const toasts = [];
    const sb = makeSandbox({
      $: (id) => ({ addEventListener: (_, fn) => { handlers[id] = fn; } }), toast: (m) => toasts.push(m), t: (k) => k, renderRegions: () => {},
    });
    sb.VE = Object.assign(baseState([{ tool: "trim", startMs: 1000, endMs: 5000 }]), { sel: null, playhead: 500 });
    vm.runInContext([
      extractBlock("playheadInKept", "function playheadInKept() {"),
      extractBlock("markIn", '$("ve-mark-in").addEventListener("click", () => {') + ");",
      extractBlock("markOut", '$("ve-mark-out").addEventListener("click", () => {') + ");",
    ].join("\n"), sb);
    handlers["ve-mark-in"]();
    expect("marking before the kept part toasts and marks nothing", toasts.join() === "veMarkOutside" && sb.VE.sel === null, toasts.join());
    sb.VE.playhead = 6000;
    handlers["ve-mark-out"]();
    expect("marking after the kept part toasts and marks nothing", toasts.length === 2 && sb.VE.sel === null);
    sb.VE.playhead = 2000;
    handlers["ve-mark-in"]();
    expect("marking inside the kept part sets the range", toasts.length === 2 && sb.VE.sel && sb.VE.sel.a === 2000);
  }
  // Home/End land where the jump buttons do; Shift reaches the raw ends.
  {
    const sb = makeSandbox({});
    sb.VE = baseState([{ tool: "trim", startMs: 1000, endMs: 8000 }, { tool: "cut", startMs: 1000, endMs: 2000 }, { tool: "cut", startMs: 7000, endMs: 8000 }]);
    sb.VE.dur = 10000;
    vm.runInContext(["const keptStart = () => keptSegments()[0].a;", "const keptEnd = () => keptSegments().slice(-1)[0].b;"].join("\n"), sb);
    expect("the shared start/end helpers mirror the jump buttons", src.includes("const keptStart = () => keptSegments()[0].a;") && src.includes("const keptEnd = () => keptSegments().slice(-1)[0].b;") && src.includes("seek(keptStart())") && src.includes("seek(keptEnd())"));
    expect("Home goes to the kept start and End to the kept end", vm.runInContext("keptStart()", sb) === 2000 && vm.runInContext("keptEnd()", sb) === 7000);
    expect("Shift+Home and Shift+End still reach the raw ends", src.includes("seek(e.shiftKey ? 0 : keptStart())") && src.includes("seek(e.shiftKey ? VE.dur : keptEnd())"));
  }
  // The arrow keys on a trim handle stop a minimum clip from the other edge.
  {
    const sb = { VE: { dur: 10000 }, MIN_CLIP_MS: 100, clamp: (v, lo, hi) => Math.min(hi, Math.max(lo, v)) };
    vm.createContext(sb);
    vm.runInContext(extractBlock("nudgeTrim", "function nudgeTrim(trim, edge, step) {"), sb);
    sb.__t = { startMs: 4000, endMs: 4200 };
    const r = vm.runInContext('nudgeTrim(__t, "a", 1000)', sb);
    expect("the start handle stops short of the end handle", r[0] === 4100 && r[1] === 4200, JSON.stringify(r));
    const r2 = vm.runInContext('nudgeTrim(__t, "b", -1000)', sb);
    expect("the end handle stops short of the start handle", r2[0] === 4000 && r2[1] === 4100, JSON.stringify(r2));
    const r3 = vm.runInContext('nudgeTrim(__t, "b", 99999)', sb);
    expect("the end handle stops at the recording end", r3[1] === 10000);
  }
  // The shaded regions use the trim exactly as the export does.
  {
    const sb = makeSandbox({});
    sb.VE = baseState([{ tool: "trim", startMs: -500, endMs: 99999 }]);
    sb.VE.dur = 10000;
    const b = vm.runInContext("trimBounds()", sb);
    expect("an out-of-range trim is held inside the recording", b.a === 0 && b.b === 10000, JSON.stringify(b));
    expect("the timeline regions read the held trim", extractBlock("renderRegions", "function renderRegions() {").includes("trimBounds()"));
  }
  // A failed filmstrip call leaves the count unset so the next request tries again.
  {
    let fail = true;
    const sb = {
      VE: { ffmpeg: true, src: "a", dur: 5000, stripCount: 0, loadGen: 1, strip: [] }, trackWidth: () => 800, THUMB_PX: 80, clamp: (v, lo, hi) => Math.min(hi, Math.max(lo, v)),
      invoke: () => (fail ? Promise.reject(new Error("x")) : Promise.resolve(["p1"])), renderStrip: () => {}, noteFfmpeg: () => {},
    };
    vm.createContext(sb);
    vm.runInContext(extractBlock("loadStrip", "async function loadStrip() {"), sb);
    pending.push(vm.runInContext("loadStrip()", sb).then(() => {
      expect("a failed filmstrip call keeps the count at zero", sb.VE.stripCount === 0, String(sb.VE.stripCount));
      fail = false;
      return vm.runInContext("loadStrip()", sb);
    }).then(() => expect("a later call fills the strip and records the count", sb.VE.stripCount === 10 && sb.VE.strip.length === 1, String(sb.VE.stripCount))));
  }
  // Opening a recording asks for the strip twice in a row; the running request covers both.
  {
    let calls = 0;
    const done = [];
    const sb = {
      VE: { ffmpeg: true, src: "a", dur: 5000, stripCount: 0, loadGen: 1, strip: [] }, trackWidth: () => 800, THUMB_PX: 80, clamp: (v, lo, hi) => Math.min(hi, Math.max(lo, v)),
      invoke: () => { calls++; return new Promise((resolve) => { done.push(resolve); }); }, renderStrip: () => {}, noteFfmpeg: () => {},
    };
    vm.createContext(sb);
    vm.runInContext(extractBlock("loadStrip", "async function loadStrip() {"), sb);
    const first = vm.runInContext("loadStrip()", sb);
    vm.runInContext("loadStrip()", sb);
    expect("a strip request already running is not repeated", calls === 1, String(calls));
    sb.VE.loadGen = 2;
    vm.runInContext("loadStrip()", sb);
    expect("another recording asks for its own strip", calls === 2, String(calls));
    done.forEach((resolve) => resolve(["p1"]));
    pending.push(first);
  }
  // Undoing a removal raises the floor again; redoing it lowers it again.
  {
    const sb = makeSandbox({ afterOpsChanged() {} });
    sb.VE = Object.assign(baseState([{ tool: "cut", startMs: 0, endMs: 10 }, { tool: "cut", startMs: 20, endMs: 30 }]), { floor: 2, redo: [], undoMax: 50 });
    const run = (code) => vm.runInContext(code, sb);
    run("removeOps((o) => o.tool === 'cut')");
    expect("removing locked ops lowers the floor", sb.VE.floor === 0, String(sb.VE.floor));
    run("undo()");
    expect("undoing the removal restores the floor", sb.VE.floor === 2 && sb.VE.ops.length === 2, String(sb.VE.floor));
    run("undo()");
    expect("undo cannot step below the original floor", sb.VE.ops.length === 2);
    run("redo()");
    expect("redoing the removal lowers the floor again", sb.VE.floor === 0 && sb.VE.ops.filter((o) => o.tool !== "removal").length === 0, String(sb.VE.floor));
  }
  // A typed destination takes the extension of the chosen format.
  {
    let handler = null;
    const field = { value: " D:/out/clip.gif ", title: "", addEventListener: (_, fn) => { handler = fn; } };
    const sb = {
      $: () => field, VE: { destOverride: null }, winPath: (p) => String(p).replace(/\//g, "\\"), exportFormat: () => "mp4", formatExt: (f) => f, updateExportNote: () => {},
      withExtension: (p, ext) => `${String(p).replace(/\.[^\\/.]+$/, "")}.${ext}`, destPath: () => sb.VE.destOverride || "auto.mp4",
    };
    vm.createContext(sb);
    vm.runInContext(extractBlock("dest", '$("ve-export-dest").addEventListener("change", () => {') + ");", sb);
    handler();
    expect("a typed clip.gif becomes clip.mp4 for the mp4 format", sb.VE.destOverride === "D:\\out\\clip.mp4" && field.value === "D:\\out\\clip.mp4", sb.VE.destOverride);
    field.value = "  ";
    handler();
    expect("an emptied field goes back to the automatic name", sb.VE.destOverride === null);
  }
  // Shift-drag on a corner keeps the opposite corner where it was.
  {
    const sb = {};
    vm.createContext(sb);
    vm.runInContext(extractBlock("resizeRect", "function resizeRect(orig, handle, point, keepRatio) {"), sb);
    sb.__o = { x: 100, y: 100, w: 200, h: 100 };
    const nw = vm.runInContext('resizeRect(__o, "nw", { x: 0, y: 40 }, true)', sb);
    expect("a north-west corner keeps the south-east corner fixed", nw.x + nw.w === 300 && nw.y + nw.h === 200 && Math.abs(nw.w / nw.h - 2) < 1e-9, JSON.stringify(nw));
    const se = vm.runInContext('resizeRect(__o, "se", { x: 400, y: 150 }, true)', sb);
    expect("a south-east corner keeps the north-west corner fixed", se.x === 100 && se.y === 100 && se.w === 300 && se.h === 150, JSON.stringify(se));
    const ne = vm.runInContext('resizeRect(__o, "ne", { x: 400, y: 0 }, true)', sb);
    expect("a north-east corner keeps the south-west corner fixed", ne.x === 100 && ne.y + ne.h === 200 && ne.w === 300, JSON.stringify(ne));
    const free = vm.runInContext('resizeRect(__o, "nw", { x: 50, y: 50 }, false)', sb);
    expect("without Shift the corner follows the pointer", free.x === 50 && free.y === 50 && free.w === 250 && free.h === 150);
  }
}

{
  const overlays = fs.readFileSync(path.join(__dirname, "..", "ui", "videoOverlays.js"), "utf8").replace(/\r\n/g, "\n");
  expect("the text background select refreshes in place", /ovTrack\("back", selectInput\(/.test(overlays));
  expect("the keys preset select refreshes in place", /ovTrack\("preset", selectInput\(/.test(overlays));
  expect("no unused preview zoom limit is left", !/PREVIEW_ZOOM_MAX/.test(src));
  const css = fs.readFileSync(path.join(__dirname, "..", "ui", "styles", "video.css"), "utf8").replace(/\r\n/g, "\n");
  expect("the sticky preview is capped on short windows", /--ve-stage-h: min\(40vh, 260px\)/.test(css) && !/\b40vh;|40vh\)/.test(css.split("@media (max-width: 900px)")[1].split("}")[0] + css.split("@media (max-width: 900px)")[1].split("}")[1]));
  expect("the tabs and the toast use the design radius", !/border-radius: 8px/.test(css.slice(css.indexOf(".ve-tab {"), css.indexOf(".ve-tab:hover"))) && !/border-radius: 8px/.test(css.slice(css.indexOf(".ve-toast {"), css.indexOf(".ve-toast {") + 300)));
  const en = fs.readFileSync(path.join(__dirname, "..", "ui", "i18n", "en.js"), "utf8");
  expect("the copy note names the keyframe start", /veCopyNote: "[^"]*nearest keyframe before your start point\."/.test(en));
  const exportSrc = fs.readFileSync(path.join(__dirname, "..", "ui", "videoExport.js"), "utf8");
  expect("the mixed-sound copy has its own note", /copyMode === "mix" \? "veCopyMixNote" : "veCopyNote"/.test(exportSrc) && /veCopyMixNote: "[^"]*mixed into one\./.test(en));
}

{
  const prev = fs.readFileSync(path.join(__dirname, "..", "ui", "videoPreview.js"), "utf8");
  expect("the pixelate canvas takes and resets its radius", /canvas\.style\.borderRadius = /.test(prev));
  expect("the preview reads the shape for the mosaic and the focus area", /shapeRadius/.test(prev) && /borderRadius/.test(prev) && /clipPath = `path\(evenodd/.test(prev));
}

// Clicking the preview picks the overlay under the pointer: the top-most one showing at the
// playhead, a hollow frame only on its border, a text overlay on its estimated box.
{
  const mkOps = () => [
    { tool: "overlay", id: "A", kind: "pixelate", startMs: 0, endMs: 10000, rect: { x: 100, y: 100, w: 400, h: 300 } },
    { tool: "overlay", id: "B", kind: "spotlight", startMs: 0, endMs: 10000, rect: { x: 200, y: 150, w: 400, h: 300 } },
    { tool: "overlay", id: "F", kind: "frame", startMs: 2000, endMs: 4000, rect: { x: 700, y: 100, w: 400, h: 300 }, thickness: 6 },
    { tool: "overlay", id: "T", kind: "text", startMs: 0, endMs: 10000, x: 800, y: 600, fontPx: 40, text: "Hello", back: "none" },
    { tool: "crop", rect: { x: 0, y: 0, w: 1920, h: 1080 } },
  ];
  const sb = {
    VE: { playhead: 1000, ops: mkOps(), selOv: null, dur: 20000 },
    opsOf: (tool) => sb.VE.ops.filter((o) => o.tool === tool),
    outMs: (ms) => ms,
    clamp: (v, lo, hi) => Math.min(hi, Math.max(lo, v)),
  };
  vm.createContext(sb);
  vm.runInContext(["const overlayStack = () => opsOf('overlay').sort((a, b) => (a.z || 0) - (b.z || 0));", extractBlock("videoOverlayWindowOutMs", "function videoOverlayWindowOutMs(op) {"), extractBlock("overlaySpent", "function overlaySpent(op, now) {"), extractBlock("overlayAt", "function overlayAt(point, tol) {")].join("\n"), sb);
  const at = (x, y, tol = 6) => { sb.__p = { x, y }; const r = vm.runInContext("overlayAt(__p, " + tol + ")", sb); return r ? r.id : null; };
  expect("where two overlays overlap, the one on top is picked", at(300, 200) === "B", String(at(300, 200)));
  expect("outside the upper one the lower one is picked", at(150, 120) === "A", String(at(150, 120)));
  expect("an empty spot picks nothing, the crop box is no overlay", at(1500, 900) === null);
  expect("a text overlay is picked on its estimated box", at(850, 620) === "T" && at(900, 700) === null);
  expect("a frame that is not showing yet is not picked", at(702, 250) === null);
  sb.VE.playhead = 3000;
  expect("a showing frame is picked on its border", at(702, 250) === "F", String(at(702, 250)));
  expect("the hollow middle of a frame picks nothing", at(900, 250) === null, String(at(900, 250)));
  sb.VE.playhead = 4001;
  expect("after the end time the frame is gone again", at(702, 250) === null);
  sb.VE.playhead = 1000;
  expect("the slack makes a point just outside a rectangle hit", at(96, 250) === "A" && at(90, 250, 6) === null);
  // The stacking order follows z, like the export.
  sb.VE.ops = mkOps();
  sb.VE.ops.find((o) => o.id === "A").z = 5;
  expect("a higher z wins over a later list position", at(300, 200) === "A", String(at(300, 200)));
  // A video that plays once is gone after its footage ended, even inside its time range.
  sb.VE.ops = [{ tool: "overlay", id: "V", kind: "video", startMs: 0, endMs: 10000, videoDurationMs: 2000, loop: false, rect: { x: 0, y: 0, w: 400, h: 300 } }];
  sb.VE.playhead = 1000;
  expect("a playing once video is picked while its footage runs", at(100, 100) === "V");
  sb.VE.playhead = 5000;
  expect("a playing once video is not picked after its footage ended", at(100, 100) === null);
  sb.VE.ops[0].loop = true;
  expect("a looping video stays pickable for its whole range", at(100, 100) === "V");
}

// Selecting by click and by list row share one function; the click does not move the playhead,
// and a click on empty picture deselects only when the pointer did not travel.
{
  const calls = [];
  const sb = {
    VE: { selOv: null }, showPanel: (id) => calls.push("panel:" + id), renderOverlayList: () => calls.push("list"),
    renderOverlayEditor: () => calls.push("editor"), renderRects: () => calls.push("rects"), updateNudgeHint: () => calls.push("hint"),
    renderRegions: () => calls.push("regions"),
  };
  vm.createContext(sb);
  vm.runInContext(extractBlock("selectOverlay", "export function selectOverlay(id) {".replace("export ", "")), sb);
  vm.runInContext('selectOverlay("X")', sb);
  expect("selecting opens the overlays panel and refreshes list, editor, rects, hint and bars", sb.VE.selOv === "X" && calls.join() === "panel:ve-panel-overlays,list,editor,rects,hint,regions", calls.join());
  calls.length = 0;
  vm.runInContext("selectOverlay(null)", sb);
  expect("deselecting keeps the panel and clears the selection", sb.VE.selOv === null && !calls.some((c) => c.startsWith("panel:")) && calls.includes("rects"), calls.join());
  const sel = extractBlock("selectOp", "function selectOp(op) {");
  expect("the list row uses the shared selection and still seeks", /selectOverlay\(op\.id\)/.test(sel) && /seek\(op\.startMs\)/.test(sel));
  const stage = src.slice(src.indexOf('$("ve-stage").addEventListener("pointerdown"'), src.indexOf('$("ve-stage").addEventListener("pointermove"'));
  // A missing marker gives -1, which sorts before everything, so the first one has to be there.
  const inOrder = (first, then) => stage.indexOf(first) >= 0 && stage.indexOf(first) < stage.indexOf(then);
  expect("a press on a crop or overlay box or on the zoom pill is not taken by the stage", inOrder('closest(".ve-rect")', "grabOverlayAt") && inOrder('closest("#ve-preview-zoom")', "grabOverlayAt"));
  expect("an active drag or pan still blocks the stage handler first", inOrder("if (VE.drag) return;", "grabOverlayAt"));
  expect("only the primary button picks an overlay", /e\.button === 0\) \{\s*if \(grabOverlayAt\(e\)\) return;/.test(stage));
  expect("panning at zoom above 1 stays reachable after an empty press", inOrder("grabOverlayAt", "VE.previewZoom <= 1") && stage.includes('kind: "pan"'));
  const rel = src.slice(src.indexOf('$("ve-stage").addEventListener("pointerup"'), src.indexOf('$("ve-stage").addEventListener("pointercancel"'));
  expect("an empty click deselects only without travel", /Math\.hypot\([^)]*\) < 4\) selectOverlay\(null\)/.test(rel) && /press && VE\.selOv/.test(rel));
  const rects = src.slice(src.indexOf('$("ve-rects").addEventListener("pointerdown"'), src.indexOf('$("ve-rects").addEventListener("pointermove"'));
  expect("an overlay inside the crop box wins over moving the box, handles stay with the box", /op\.tool === "crop" && !handle && grabOverlayAt\(e\)/.test(rects));
}

// Removing an operation is an undo step: undo brings it back with every
// field in its old slot, redo removes it again, earlier edits stay as they were.
{
  const sb = makeSandbox({ afterOpsChanged() {} });
  sb.VE = Object.assign(baseState([]), { floor: 0, redo: [], undoMax: 50 });
  const run = (code) => vm.runInContext(code, sb);
  const crop = { tool: "crop", rect: { x: 1, y: 2, w: 300, h: 200 } };
  const text = { tool: "overlay", id: "T", kind: "text", startMs: 100, endMs: 900, text: "hi", z: 1 };
  const speed = { tool: "speed", rate: 2, pitch: true };
  run("pushOp")(crop);
  run("pushOp")(text);
  run("pushOp")(speed);
  const live = () => sb.VE.ops.filter((o) => o.tool !== "removal");
  run("removeOps((o) => o.id === 'T')");
  expect("removing an overlay takes it out of the list", !live().some((o) => o.id === "T") && live().length === 2);
  run("undo()");
  expect("undo restores the removed overlay in its slot", sb.VE.ops.length === 3 && sb.VE.ops[1] === text && sb.VE.ops[1].text === "hi" && sb.VE.ops[1].endMs === 900, JSON.stringify(sb.VE.ops.map((o) => o.tool)));
  expect("undo of a removal leaves earlier edits alone", sb.VE.ops[0] === crop && sb.VE.ops[2] === speed);
  run("redo()");
  expect("redo removes the overlay again", !live().some((o) => o.id === "T") && live().length === 2);
  run("undo()");
  run("undo()");
  expect("a second undo steps back one edit, not the removal twice", sb.VE.ops.length === 2 && !sb.VE.ops.some((o) => o.tool === "speed"));
  sb.VE.ops = []; sb.VE.redo = [];
  run("pushOp")({ tool: "cut", startMs: 0, endMs: 10 });
  run("pushOp")({ tool: "cut", startMs: 20, endMs: 30 });
  run("removeOps((o) => o.tool === 'cut')");
  run("undo()");
  expect("removing several ops at once is one undo step", sb.VE.ops.length === 2 && sb.VE.ops[0].startMs === 0 && sb.VE.ops[1].startMs === 20);
  expect("removeOps with no match pushes nothing", (() => { const n = sb.VE.ops.length; run("removeOps((o) => o.tool === 'fade')"); return sb.VE.ops.length === n; })());
  expect("the removal marker never reaches the ops list or the saved state", src.includes('op.tool !== "clip" && op.tool !== "removal"') && src.includes('VE.ops.filter((o) => o.tool !== "removal")'));
}

// A finished export clears "unsaved changes" only when nothing was edited while it ran
// and the same recording is still open.
{
  const sb = makeSandbox({});
  sb.VE = { loadGen: 4, rev: 10 };
  vm.runInContext(extractBlock("exportCoveredEdits", "function exportCoveredEdits(gen, rev) {"), sb);
  const covered = vm.runInContext("exportCoveredEdits", sb);
  expect("an untouched editor is covered by its export", covered(4, 10) === true);
  expect("an edit made while the export ran is not covered", (() => { sb.VE.rev = 11; return covered(4, 10) === false; })());
  expect("another recording is never covered", (() => { sb.VE.rev = 10; sb.VE.loadGen = 5; return covered(4, 10) === false; })());
  expect("every ops change bumps the revision", /function afterOpsChanged\(opts\) \{[^}]*VE\.rev \+= 1;/.test(src));
}

// The undo cap limits how far back undo reaches, never what the preview and the
// export render: a trim made before the cap was hit stays in the list.
{
  const sb = makeSandbox({ afterOpsChanged() {} });
  sb.VE = Object.assign(baseState([]), { floor: 0, redo: [], undoMax: 3 });
  const run = (code) => vm.runInContext(code, sb);
  run("pushOp")({ tool: "trim", startMs: 500, endMs: 9000 });
  for (let i = 0; i < 6; i++) run("pushOp")({ tool: "cut", startMs: i * 100, endMs: i * 100 + 50 });
  expect("a trim older than the undo window is still rendered", sb.VE.ops.some((o) => o.tool === "trim"), JSON.stringify(sb.VE.ops.map((o) => o.tool)));
  expect("every cut is still in the list", sb.VE.ops.filter((o) => o.tool === "cut").length === 6);
  for (let i = 0; i < 10; i++) run("undo()");
  expect("undo reaches back only the cap", sb.VE.ops.length === 4 && sb.VE.ops.some((o) => o.tool === "trim"), JSON.stringify(sb.VE.ops.map((o) => o.tool)));
}

// A replaced value goes back to its own slot. Set a trim, cut a piece, change the trim: the first
// Undo restores the old trim, the second takes the cut, the third the trim. With a locked default
// size in front, changing the size and undoing keeps the trim and the cut undoable.
{
  const trim = (e) => `pushReplacing((o) => o.tool === 'trim', { tool: 'trim', startMs: 0, endMs: ${e} })`;
  const cut = "pushOp({ tool: 'cut', startMs: 100, endMs: 200 })";
  const size = (w) => `pushReplacing((o) => o.tool === 'scale', { tool: 'scale', w: ${w}, h: 100 })`;
  const cases = [
    { name: "trim, cut, trim again", start: [], floor: 0, edits: [trim(900), cut, trim(800)], undoMax: 50 },
    { name: "a locked default size changed last", start: [{ tool: "scale", w: 640, h: 100 }], floor: 1, edits: [trim(900), cut, size(320)], undoMax: 50 },
    { name: "a locked size changed twice", start: [{ tool: "scale", w: 640, h: 100 }], floor: 1, edits: [trim(900), size(320), cut, size(200), trim(700)], undoMax: 50 },
  ];
  for (const c of cases) {
    const sb = makeSandbox({ afterOpsChanged() {} });
    sb.VE = Object.assign(baseState(c.start.map((o) => ({ ...o }))), { floor: c.floor, redo: [], undoMax: c.undoMax });
    const run = (code) => vm.runInContext(code, sb);
    const shot = () => JSON.stringify(sb.VE.ops, (k, v) => (k.startsWith("_") || k === "preset" ? undefined : v));
    const states = [shot()];
    for (const e of c.edits) { run(e); states.push(shot()); }
    const down = [shot()];
    while (sb.VE.ops.length > sb.VE.floor && down.length < 20) { run("undo()"); down.push(shot()); }
    expect(`${c.name}: undo walks back through every earlier list`, JSON.stringify(down) === JSON.stringify(states.slice().reverse()), down.join(" | "));
    expect(`${c.name}: undo ends at the floor it started with`, sb.VE.floor === c.floor, String(sb.VE.floor));
    const up = [shot()];
    while (sb.VE.redo.length) { run("redo()"); up.push(shot()); }
    expect(`${c.name}: redo walks forward through the same lists`, JSON.stringify(up) === JSON.stringify(states), up.join(" | "));
  }
}

// A locked value that steps back after later edits moved the floor keeps the locked ones locked.
{
  const sb = makeSandbox({ afterOpsChanged() {} });
  sb.VE = Object.assign(baseState([{ tool: "scale", w: 640, h: 100 }]), { floor: 1, redo: [], undoMax: 3 });
  const run = (code) => vm.runInContext(code, sb);
  run("pushReplacing((o) => o.tool === 'scale', { tool: 'scale', w: 320, h: 100 })");
  for (let i = 0; i < 3; i++) run(`pushOp({ tool: 'cut', startMs: ${i}, endMs: ${i + 1} })`);
  for (let i = 0; i < 3; i++) run("undo()");
  const floor = sb.VE.floor, ops = sb.VE.ops.length;
  expect("the window after later edits is used up", ops <= floor, `${ops}/${floor}`);
  run("redo()");
  expect("redo after it still adds the cut", sb.VE.ops.length === ops + 1 && sb.VE.floor === floor, `${sb.VE.ops.length}/${sb.VE.floor}`);
}

// The reload after an ffmpeg download hands the load everything the first load had: the export
// folder of an outside copy and the camera overlay.
{
  const calls = [];
  const sb = makeSandbox({ loadRecording: (...a) => calls.push(a) });
  sb.VE = { src: "C:/tmp/copy.mp4", originDir: "D:/orig", overlayPath: "C:/tmp/cam.mp4" };
  vm.runInContext(extractBlock("reloadCurrentSource", "function reloadCurrentSource() {"), sb);
  vm.runInContext("reloadCurrentSource()", sb);
  expect("reload keeps the origin folder and the overlay", JSON.stringify(calls) === JSON.stringify([["C:/tmp/copy.mp4", "D:/orig", "C:/tmp/cam.mp4"]]), JSON.stringify(calls));
}

// A live overlay video that is removed from the timeline is released like one cleared with the
// layer: source dropped, so the decoder and the file handle do not linger until collection.
{
  class FakeVideo { constructor() { this.log = []; } pause() { this.log.push("pause"); } removeAttribute(n) { this.log.push("rm:" + n); } load() { this.log.push("load"); } remove() { this.log.push("remove"); } }
  const sb = makeSandbox({ HTMLVideoElement: FakeVideo });
  vm.runInContext(extractBlock("releaseLiveEl", "function releaseLiveEl(el) {"), sb);
  const el = new FakeVideo();
  vm.runInContext("releaseLiveEl", sb)(el);
  expect("a released overlay video drops its source", el.log.join() === "pause,rm:src,load", el.log.join());
  const sweep = extractBlock("renderOverlayLive", "export function renderOverlayLive(").split("Overlays that were removed entirely")[1] || "";
  expect("a removed overlay is released before it is detached", /releaseLiveEl\(el\);\s*el\.remove\(\);/.test(sweep), sweep.slice(0, 200));
}

// An explicit height preset may enlarge (with its hint); the "small for chat"
// and GIF presets only ever shrink; the source size is "no scaling" and removes
// the entry.
{
  const sb = makeSandbox({ afterOpsChanged() {} });
  sb.VE = Object.assign(baseState([]), { floor: 0, redo: [], undoMax: 50, w: 640, h: 360 });
  const run = (code) => vm.runInContext(code, sb);
  const scaleOp = () => sb.VE.ops.find((o) => o.tool === "scale") || null;
  run("applyScalePresetKey('720')");
  expect("an explicit 720p preset on a 360p source enlarges", !!scaleOp() && scaleOp().h === 720 && scaleOp().w === 1280, JSON.stringify(scaleOp()));
  const fields = {};
  sb.$ = (id) => (fields[id] = fields[id] || { value: "" });
  sb.persistExportSettings = () => {};
  sb.updateExportNote = () => {};
  sb.updateScaleCurrent = () => {};
  sb.syncExportQuality = () => {};
  run(extractBlock("applyPreset", "function applyPreset(format, quality, downscale) {"));
  run("applyPreset('mp4', 'small', '720')");
  expect("the chat preset on a smaller source keeps the source size", scaleOp() === null, JSON.stringify(scaleOp()));
  run("applyPreset('gif', 'small', '480')");
  expect("the GIF preset on a smaller source keeps the source size", scaleOp() === null, JSON.stringify(scaleOp()));
  sb.VE.w = 1280; sb.VE.h = 720;
  run("applyPreset('gif', 'small', '480')");
  expect("the GIF preset on a larger source shrinks", !!scaleOp() && scaleOp().h === 480, JSON.stringify(scaleOp()));
  run("applyScalePresetKey('720')");
  expect("a preset equal to the source adds no entry", scaleOp() === null);
  const p200 = run("scaleForPercent(200)");
  run("setScaleOp")(p200.w, p200.h);
  expect("the percent field may still enlarge", !!scaleOp() && scaleOp().w === 2560 && scaleOp().h === 1440, JSON.stringify(scaleOp()));
  const p100 = run("scaleForPercent(100)");
  run("setScaleOp")(p100.w, p100.h);
  expect("100 percent removes the scale entry", scaleOp() === null);
  run("setScaleOp")(640, 360);
  run("setScaleOp")(1280, 720);
  expect("typing the source size removes the scale entry", scaleOp() === null);
}

// Scale presets, the percent field and the size estimate work on the picture the crop leaves,
// not on the source: a 1920x1080 source cropped to 1280x800 and set to 720p is 1152x720 (the
// source aspect would have given a stretched 1280x720). A new crop works the scale out again.
{
  const sb = makeSandbox({
    afterOpsChanged() {}, exportQuality: () => "high", EXPORT_KBPS: { high: 12000, small: 4000, lossless: null },
    $: (id) => ({ checked: id === "ve-scale-lock" ? sb.lock : false }), lock: true,
  });
  sb.VE = Object.assign(baseState([]), { floor: 0, redo: [], undoMax: 50, w: 1920, h: 1080 });
  const run = (code) => vm.runInContext(code, sb);
  const scaleOp = () => sb.VE.ops.find((o) => o.tool === "scale") || null;
  const size = (o) => (o ? `${o.w}x${o.h}` : "none");
  run("pushCrop")({ x: 320, y: 140, w: 1280, h: 800 });
  run("applyScalePresetKey('720')");
  expect("720p on a 1280x800 crop is 1152x720", size(scaleOp()) === "1152x720", size(scaleOp()));
  expect("the effective size is the crop rectangle", JSON.stringify(run("effectiveSize()")) === JSON.stringify({ w: 1280, h: 800 }));
  expect("the size estimate is worked out from crop then scale", run("videoKbps()") === Math.round(12000 * Math.sqrt((1152 * 720) / (1920 * 1080))), String(run("videoKbps()")));
  // The crop changes: a preset follows it, so the same 720p is worked out for the new rectangle.
  run("pushCrop")({ x: 0, y: 0, w: 1600, h: 900 });
  expect("a 720p preset is re-applied to the new crop", size(scaleOp()) === "1280x720", size(scaleOp()));
  run("pushCrop")({ x: 0, y: 0, w: 1001, h: 801 });
  expect("scale dimensions stay even", scaleOp() && scaleOp().w % 2 === 0 && scaleOp().h % 2 === 0, size(scaleOp()));
  // A crop that already is 720 high needs no scale, so the entry goes away.
  run("pushCrop")({ x: 0, y: 0, w: 1440, h: 720 });
  expect("a preset equal to the new crop height drops the entry", scaleOp() === null, size(scaleOp()));
  run("pushCrop")({ x: 0, y: 0, w: 1600, h: 900 });
  run("applyScalePresetKey('720')");
  // A free size with the ratio lock keeps its height and takes the aspect of the new crop.
  run("setScaleOp")(1000, 562);
  run("pushCrop")({ x: 0, y: 0, w: 1000, h: 1000 });
  expect("a locked free size takes the new aspect", size(scaleOp()) === "562x562", size(scaleOp()));
  // A crop without any scale adds none, and the estimate follows the crop alone.
  run("removeOps((o) => o.tool === 'scale')");
  run("pushCrop")({ x: 0, y: 0, w: 960, h: 540 });
  expect("a crop without a scale op adds none", scaleOp() === null);
  expect("the estimate follows a crop alone", run("videoKbps()") === 6000, String(run("videoKbps()")));
  // The preset equal to the cropped height needs no op, like the source height before.
  run("applyScalePresetKey('540')");
  expect("a preset equal to the crop height adds no entry", scaleOp() === null);
}

// A refresh rewrites every field except one the user is typing in right now.
{
  const els = {};
  const fake = (id, value) => (els[id] = { id, value, checked: false, disabled: false, classList: { toggle() {} }, querySelectorAll: () => [], contains(n) { return n === this || (this.kids || []).includes(n); }, numFieldRefresh() {}, dataset: {} });
  const ids = ["ve-trim-start-val", "ve-trim-end-val", "ve-crop-on", "ve-crop-fields", "ve-crop-x", "ve-crop-y", "ve-crop-w", "ve-crop-h", "ve-speed-steps", "ve-speed-custom", "ve-speed-pitch", "ve-fade-on", "ve-fade-fields", "ve-fade-in", "ve-fade-out"];
  for (const id of ids) fake(id, "");
  els["ve-crop-fields"].kids = [els["ve-crop-x"], els["ve-crop-y"], els["ve-crop-w"], els["ve-crop-h"]];
  const sb = makeSandbox({ $: (id) => els[id], fmtTime: (ms) => String(ms), HTMLInputElement: function () {} });
  vm.runInContext([
    extractLine("uncommitted", "const uncommittedFields = new Set();"),
    extractBlock("isUncommitted", "function isUncommitted(el) {"),
    extractBlock("renderEditFields", "function renderEditFields() {"),
  ].join(String.fromCharCode(10)), sb);
  sb.VE = Object.assign(baseState([{ tool: "crop", rect: { x: 0, y: 0, w: 1920, h: 1080 } }]), { w: 1920, h: 1080 });
  els["ve-crop-w"].value = "640";
  vm.runInContext("renderEditFields()", sb);
  expect("a reset refreshes a focused, committed crop field", els["ve-crop-w"].value === 1920 && els["ve-crop-h"].value === 1080 && els["ve-crop-x"].value === 0, els["ve-crop-w"].value);
  els["ve-crop-w"].value = "6";
  vm.runInContext("uncommittedFields", sb).add(els["ve-crop-w"]);
  vm.runInContext("renderEditFields()", sb);
  expect("a field mid-typing keeps its text", els["ve-crop-w"].value === "6", els["ve-crop-w"].value);
  expect("only the uncommitted crop field is spared", els["ve-crop-h"].value === 1080);
  expect("no refresh guard is tied to focus any more", !/document\.activeElement\s*!==\s*\$\("ve-(trim|speed|fade|scale)/.test(src));
}

// "Keep pitch" switched off before a speed is chosen stays off through other edits.
{
  const handlerAt = src.indexOf('$("ve-speed-pitch").addEventListener');
  const handler = src.slice(handlerAt, src.indexOf("\n});", handlerAt) + 4);
  const els = {};
  const fake = (id) => (els[id] = { id, value: "", checked: true, disabled: false, classList: { toggle() {} }, querySelectorAll: () => [], contains: () => false, numFieldRefresh() {}, dataset: {}, addEventListener(_t, fn) { this.change = fn; } });
  const sb = makeSandbox({ $: (id) => els[id] || fake(id), fmtTime: (ms) => String(ms), HTMLInputElement: function () {}, pushReplacing() {} });
  vm.runInContext([
    extractLine("uncommitted", "const uncommittedFields = new Set();"),
    extractBlock("isUncommitted", "function isUncommitted(el) {"),
    extractBlock("renderEditFields", "function renderEditFields() {"),
    handler,
  ].join(String.fromCharCode(10)), sb);
  sb.VE = Object.assign(baseState([]), { w: 1920, h: 1080, keepPitch: true });
  vm.runInContext("renderEditFields()", sb);
  els["ve-speed-pitch"].checked = false;
  els["ve-speed-pitch"].change();
  vm.runInContext("renderEditFields()", sb);
  expect("keep pitch switched off at 1x survives another edit", els["ve-speed-pitch"].checked === false);
}

// Loading another recording stops the old one's autosave and forgets its stamp right away, so
// nothing is written under the new path while the probe is still running.
{
  let stopped = 0;
  const el = () => ({ classList: { add() {}, remove() {}, toggle() {} }, dataset: {} });
  const sb = makeSandbox({
    $: el, t: (k) => k, TXT_READY: true, textsReady: Promise.resolve(), toast() {}, resetForNewSource() {}, noteFfmpeg() {},
    videoEl: { removeAttribute() {}, load() {} }, invoke: () => new Promise(() => {}),
    stopEditStateAutosave: () => { stopped += 1; },
  });
  vm.runInContext("async " + extractBlock("loadRecording", "function loadRecording(path, originDir, overlayPath) {"), sb);
  sb.VE = Object.assign(baseState([]), { loadGen: 0, src: "A.mp4", editStateSize: 5, editStateMtime: 6 });
  vm.runInContext("loadRecording('B.mp4')", sb);
  expect("a new load stops the old autosave", stopped === 1 && sb.VE.editStateSize === 0 && sb.VE.editStateMtime === 0, `${stopped}/${sb.VE.editStateSize}/${sb.VE.editStateMtime}`);
}

// A second recording can arrive through the load event while the window still waits for its
// theme and settings. It is the newer wish, so the startup answer must not load over it.
async function bootRaceCheck() {
  const boot = fs.readFileSync(path.join(__dirname, "..", "ui", "video.js"), "utf8").replace(/\r\n/g, "\n");
  const body = boot.slice(boot.indexOf("(async () => {"));
  const run = async (startPath, eventAt) => {
    const loads = [];
    const msg = { dataset: {}, textContent: "" };
    const VE = { src: "" };
    let textsDone;
    const sb = vm.createContext({
      VE, $: () => msg, t: (k) => k, settings: {}, textsReady: new Promise((done) => { textsDone = done; }),
      invoke: async (cmd) => {
        if (cmd !== "video_editor_source") return null;
        if (eventAt === "startup") VE.src = "B.mp4";
        return startPath ? { path: startPath } : null;
      },
      applyTheme() {}, assignSettings() {}, applySettings() {}, assignTextsReady() {}, loadTexts: async () => {},
      renderSpeedSteps() {}, renderScalePresets() {}, requestAnimationFrame() {}, tick() {},
      loadRecording: async (p) => { loads.push(p); VE.src = p; },
    });
    const running = vm.runInContext(body, sb);
    await new Promise((done) => setImmediate(done));
    if (eventAt === "texts") VE.src = "B.mp4";
    textsDone();
    await running;
    return { loads, msg: msg.textContent, src: VE.src };
  };
  const raced = await run("A.mp4", "startup");
  expect("a recording opened during startup is not replaced by the startup one", raced.loads.length === 0 && raced.src === "B.mp4", JSON.stringify(raced));
  const plain = await run("A.mp4", "");
  expect("a normal start loads the startup recording", plain.loads.join() === "A.mp4", JSON.stringify(plain));
  const none = await run("", "");
  expect("a start without a recording says so", none.msg === "veNoRecording", JSON.stringify(none));
  const late = await run("", "texts");
  expect("a recording opened while the texts load is not labelled missing", late.msg === "", JSON.stringify(late));
}

// The file stamp a draft is filed under is read on every load, also with "keep the editing state"
// off: switched on while the editor is open, the next save has to reach the store.
async function lateKeepCheck() {
  const calls = [];
  const sb = vm.createContext({
    VE: { editStateKeepOn: false, src: "a.mp4", loadGen: 1, ops: [], baseOps: [], dirty: false, editStateSize: 0, editStateMtime: 0 },
    invoke: async (cmd, args) => { calls.push([cmd, args]); return cmd === "stat_file" ? [5, 6] : null; },
  });
  vm.runInContext([
    extractLine("editsKey", "const editsKey = (ops) => JSON.stringify(ops.filter((o) => o.tool !== \"removal\"), (k, v) => (k.startsWith(\"_\") || k === \"preset\" ? undefined : v));"),
    extractLine("defaultAudio", "const defaultAudio = () => ({ sys: { mute: false, vol: 100 }, mic: { mute: true, vol: 100 } });"),
      extractLine("audioChanged", "const audioChanged = () => JSON.stringify(VE.audio) !== JSON.stringify(defaultAudio());"),
      extractLine("untouched", "const untouched = () => !VE.ops.length && (!VE.dirty || audioChanged());"),
      extractLine("hasEdits", "const hasEdits = () => editsKey(VE.ops) !== editsKey(VE.baseOps) || audioChanged();"),
    "async " + extractBlock("checkEditState", "function checkEditState(path, myGen) {"),
    DRAFT_TEXT + extractBlock("saveEditStateNow", "async function saveEditStateNow() {"),
  ].join("\n"), sb);
  await vm.runInContext("checkEditState('a.mp4', 1)", sb);
  expect("with keep off no stored draft is read", !calls.some(([cmd]) => cmd === "load_edit_state"), calls.map(([cmd]) => cmd).join());
  Object.assign(sb.VE, { editStateKeepOn: true, dirty: true, ops: [{ tool: "trim", startMs: 0, endMs: 900 }] });
  await vm.runInContext("saveEditStateNow()", sb);
  const save = calls.find(([cmd]) => cmd === "save_edit_state");
  expect("keep switched on after the load still saves the draft", !!save && save[1].size === 5 && save[1].mtime === 6, calls.map(([cmd]) => cmd).join());
}

// "Unsaved changes" means a difference from the loaded state: a remembered default scale, or an
// overlay added and deleted again, leaves nothing to ask about and nothing worth a draft.
async function noRealEditCheck() {
  const overlay = { tool: "overlay", kind: "rect", id: "R", startMs: 0, endMs: 900 };
  const cases = [
    { name: "one change undone over a default scale", key: "50", edit: ["pushReplacing((o) => o.tool === 'trim', { tool: 'trim', startMs: 0, endMs: 900 })", "undo()"] },
    { name: "an overlay added and deleted", key: "", edit: [`pushOp(${JSON.stringify(overlay)})`, "removeOps((o) => o.id === 'R')"] },
    { name: "the default scale chosen again", key: "50", edit: ["setScaleOp(640, 360)", "setScaleOp(960, 540)"] },
    { name: "a change over a default scale", key: "50", edit: ["setScaleOp(640, 360)"], asks: true },
  ];
  for (const c of cases) {
    const calls = [];
    let asked = 0;
    const sb = makeSandbox({
      t: (k) => k, $: () => ({ disabled: false }), confirmDialog: async () => { asked += 1; return false; },
      invoke: async (cmd) => { calls.push(cmd); }, stopEditStateAutosave: () => {}, appWin: winStub().win, showPanel: () => {},
    });
    sb.VE = Object.assign(baseState([]), { audio: vm.runInContext("defaultAudio()", sb), w: 1920, h: 1080, floor: 0, redo: [], undoMax: 50, dirty: false, editStateKeepOn: true, editStateSize: 5, editStateMtime: 6, src: "a.mp4" });
    sb.afterOpsChanged = () => { sb.VE.dirty = true; };
    vm.runInContext(extractBlock("applyDefaultScale", "function applyDefaultScale(key) {"), sb);
    vm.runInContext(DRAFT_TEXT + extractBlock("saveEditStateNow", "async function saveEditStateNow() {"), sb);
    vm.runInContext(`applyDefaultScale("${c.key}")`, sb);
    for (const step of c.edit) vm.runInContext(step, sb);
    await vm.runInContext("saveEditStateNow()", sb);
    const wrote = calls.join();
    await vm.runInContext("closeWindow()", sb);
    const detail = `asked=${asked} autosave=${wrote}`;
    expect(`close: ${c.name} ${c.asks ? "asks" : "asks nothing"}`, asked === (c.asks ? 1 : 0), detail);
    expect(`autosave: ${c.name} ${c.asks ? "keeps a draft" : "drops the draft"}`, wrote === (c.asks ? "save_edit_state" : "discard_edit_state"), detail);
  }
}

// Mute and volume are part of a kept edit: a change to them alone is stored, asked about and
// restored, and a stored value the controls could not have produced falls back to the default.
async function audioDraftCheck() {
  const calls = [];
  const listeners = {};
  const counts = [];
  let synced = 0;
  let row = null;
  let asked = 0;
  const sb = makeSandbox({
    t: (k) => k, TXT_READY: true, textsReady: Promise.resolve(), appWin: winStub().win, showPanel() {}, stopEditStateAutosave() {},
    confirmDialog: async () => { asked += 1; return false; },
    $: (id) => ({ min: "0", max: "200", value: "", disabled: false, addEventListener: (type, fn) => { listeners[`${id}:${type}`] = fn; if (type === "input") listeners[`${id}:set`] = (v) => { listeners.value = v; fn(); }; } }),
    syncMuteButton() {}, updateAudioLabels() {}, applyPreviewSpeed() {}, updateExportNote() {}, updateVolumeValueText() {},
    syncAudioButtons() { synced += 1; }, afterOpsChanged() {}, refreshExtraSourceAvailability() {},
    askRestoreEditState: async (n) => { counts.push(n); return true; },
    invoke: async (cmd, args) => { calls.push([cmd, args]); if (cmd === "stat_file") return [5, 6]; return cmd === "load_edit_state" ? row : null; },
  });
  vm.runInContext([
    extractBlock("storedAudio", "function storedAudio(saved) {"),
    "async " + extractBlock("checkEditState", "function checkEditState(path, myGen) {"),
    DRAFT_TEXT + extractBlock("saveEditStateNow", "async function saveEditStateNow() {"),
    extractBlock("audioControl", "function audioControl(kind, muteId, volId) {"),
  ].join("\n"), sb);
  const fresh = () => {
    sb.VE = Object.assign(baseState([]), { audio: { sys: { mute: false, vol: 100 }, mic: { mute: true, vol: 100 } }, floor: 0, redo: [], rev: 0, loadGen: 1, dirty: false, editStateKeepOn: true, editStateSize: 5, editStateMtime: 6, src: "a.mp4" });
    calls.length = 0;
  };
  const stored = () => {
    const save = calls.find(([cmd]) => cmd === "save_edit_state");
    return save ? JSON.parse(save[1].ops) : null;
  };
  const off = JSON.stringify({ sys: { mute: false, vol: 100 }, mic: { mute: true, vol: 100 } });

  fresh();
  sb.$ = ((make) => (id) => Object.assign(make(id), id === "ve-vol-sys" ? { value: "40" } : {}))(sb.$);
  vm.runInContext("audioControl('mic', 've-mute-mic', 've-vol-mic'); audioControl('sys', 've-mute-sys', 've-vol-sys')", sb);
  listeners["ve-mute-mic:click"]();
  expect("audio: unmuting marks the editor changed", sb.VE.dirty === true && sb.VE.rev === 1, `${sb.VE.dirty}/${sb.VE.rev}`);
  await vm.runInContext("saveEditStateNow()", sb);
  expect("audio: a change to it alone is stored", stored()?.audio?.mic?.mute === false, JSON.stringify(calls));
  await vm.runInContext("closeWindow()", sb);
  expect("audio: a change to it alone is asked about on close", asked === 1, String(asked));
  fresh();
  listeners["ve-vol-sys:input"]();
  expect("audio: a volume change marks the editor changed", sb.VE.dirty === true && sb.VE.rev === 1 && sb.VE.audio.sys.vol === 40, `${sb.VE.dirty}/${sb.VE.rev}/${sb.VE.audio.sys.vol}`);

  const trim = { tool: "trim", startMs: 0, endMs: 900 };
  const restore = async (saved) => {
    fresh();
    counts.length = 0;
    synced = 0;
    row = JSON.stringify(saved);
    await vm.runInContext("checkEditState('a.mp4', 1)", sb);
    return `ops=${JSON.stringify(sb.VE.ops)} audio=${JSON.stringify(sb.VE.audio)} counts=${counts}`;
  };
  let got = await restore({ v: 1, ops: [trim], audio: { sys: { mute: true, vol: 40 }, mic: { mute: false, vol: 150 } } });
  expect("audio: restore sets ops and audio", sb.VE.ops.length === 1 && JSON.stringify(sb.VE.audio) === JSON.stringify({ sys: { mute: true, vol: 40 }, mic: { mute: false, vol: 150 } }) && synced === 1 && counts.join() === "2", got);
  got = await restore({ v: 1, ops: [], audio: { sys: { mute: false, vol: 100 }, mic: { mute: false, vol: 100 } } });
  expect("audio: a draft with audio alone is offered", counts.join() === "1" && sb.VE.audio.mic.mute === false, got);
  got = await restore({ v: 1, ops: [trim] });
  expect("audio: a row without audio gives the defaults", sb.VE.ops.length === 1 && JSON.stringify(sb.VE.audio) === off && counts.join() === "1", got);
  got = await restore({ v: 1, ops: [trim], audio: { sys: { mute: "yes", vol: "x" }, mic: { mute: 0, vol: 201 } } });
  expect("audio: unusable values give the defaults", JSON.stringify(sb.VE.audio) === off && counts.join() === "1", got);
  got = await restore({ v: 1, ops: [], audio: null });
  expect("audio: nothing stored asks nothing", counts.length === 0, got);

  // Unmuting while the probe still runs must not cost the source its default scale.
  fresh();
  Object.assign(sb.VE, { w: 1920, h: 1080, undoMax: 50, dirty: true });
  sb.VE.audio.mic.mute = false;
  vm.runInContext(extractBlock("applyDefaultScale", "function applyDefaultScale(key) {"), sb);
  sb.afterOpsChanged = () => { sb.VE.dirty = true; };
  expect("audio: a changed source still counts as untouched", vm.runInContext("untouched()", sb) === true);
  vm.runInContext("applyDefaultScale('50')", sb);
  expect("audio: the default scale stays part of the loaded state and the change stays unsaved", sb.VE.floor === 1 && sb.VE.baseOps.length === 1 && sb.VE.dirty === true, `${sb.VE.floor}/${sb.VE.baseOps.length}/${sb.VE.dirty}`);
}

// A draft that could not be stored keeps the editor on its recording: closing or switching would
// drop the edits. A later attempt that succeeds goes through.
async function failedDraftSaveCheck() {
  const state = () => ({ dirty: true, editStateKeepOn: true, editStateSize: 5, editStateMtime: 6, src: "a.mp4", loadGen: 1 });
  const rig = (over, choice) => {
    const r = { failing: true, saves: 0, acks: [], toasts: [], loads: [], win: winStub(), listeners: {} };
    r.sb = makeSandbox({
      t: (k) => k, toast: (m) => r.toasts.push(m), confirmDialog: async () => choice, appWin: r.win.win, showPanel() {},
      stopEditStateAutosave() {}, requestExportCancel() {}, addAlignedCameraOverlay() {},
      listen: (name, fn) => { r.listeners[name] = fn; }, loadRecording: (path) => r.loads.push(path),
      invoke: async (cmd, args) => {
        if (cmd === "video_editor_close_ack" || cmd === "video_editor_load_ack") r.acks.push(args.state);
        if (cmd === "save_edit_state") { r.saves += 1; if (r.failing) throw new Error("db unavailable"); }
      },
    });
    r.sb.VE = Object.assign(baseState([{ tool: "trim", startMs: 0, endMs: 900 }]), state(), over);
    vm.runInContext(DRAFT_TEXT + extractBlock("saveEditStateNow", "async function saveEditStateNow() {"), r.sb);
    vm.runInContext(extractBlock("video-editor-load", 'listen("video-editor-load"') + ");", r.sb);
    return r;
  };
  const detail = (r) => `saves=${r.saves} acks=${r.acks} win=${r.win.log} toasts=${r.toasts} loads=${r.loads}`;

  const close = rig({}, true);
  await vm.runInContext("closeWindow()", close.sb);
  expect("failed save: the window stays and says why", !close.win.log.includes("close") && close.acks.join() === "cancel" && close.toasts.join() === "persistFailed", detail(close));
  close.failing = false;
  await vm.runInContext("closeWindow()", close.sb);
  expect("failed save: the retry closes", close.saves === 2 && close.win.log.includes("close") && close.acks.join() === "cancel,allow", detail(close));

  const gaveUp = rig({}, "alt");
  await vm.runInContext("closeWindow()", gaveUp.sb);
  expect("failed save: Don't save still closes", gaveUp.saves === 0 && gaveUp.win.log.includes("close"), detail(gaveUp));

  const noStamp = rig({ editStateSize: 0 }, true);
  noStamp.failing = false;
  await vm.runInContext("closeWindow()", noStamp.sb);
  expect("no file stamp: edits cannot be stored, the window stays", !noStamp.win.log.includes("close") && noStamp.toasts.join() === "persistFailed", detail(noStamp));

  const running = rig({ exporting: true }, true);
  await vm.runInContext("closeWindow()", running.sb);
  expect("failed save during an export: the window stays", !running.win.log.includes("close") && running.toasts.join() === "persistFailed", detail(running));
  let cancelled = 0;
  running.sb.requestExportCancel = () => { cancelled++; };
  running.sb.confirmDialog = async () => "alt";
  await vm.runInContext("closeWindow()", running.sb);
  expect("failed save: the export goes on when the window stays", cancelled === 0 && !running.win.log.includes("close"), `${cancelled} ${detail(running)}`);
  running.failing = false;
  await vm.runInContext("closeWindow()", running.sb);
  expect("cancel and close: the export ends with the window", cancelled === 1 && running.win.log.includes("close"), `${cancelled} ${detail(running)}`);

  const other = rig({}, true);
  await other.listeners["video-editor-load"]({ payload: { path: "b.mp4", request_id: 1 } });
  expect("failed save: the other recording is not loaded", other.loads.length === 0 && other.acks.join() === "asking,refused" && other.toasts.join() === "persistFailed", detail(other));
  other.failing = false;
  await other.listeners["video-editor-load"]({ payload: { path: "b.mp4", request_id: 2 } });
  expect("failed save: the retry switches recordings", other.loads.join() === "b.mp4" && other.acks.join() === "asking,refused,asking,accepted", detail(other));
}

// Without ffmpeg the size comes from the player, which does not know it before the metadata is in.
async function probeSizeCheck() {
  const applied = [];
  const node = { classList: { toggle() {} } };
  const sb = vm.createContext({
    VE: { probe: null, dur: 0, fps: 30, w: 0, h: 0, ops: [], dirty: false, pendingScaleKey: "480" },
    videoEl: { duration: NaN, videoWidth: 0, videoHeight: 0 },
    $: () => node, fmtTime: String, updateAudioLabels() {}, layoutTrack() {}, renderRects() {}, syncOverlayAddButtons() {},
    applyDefaultScale: (key) => applied.push(`${key}@${sb.VE.w}x${sb.VE.h}`), untouched: () => !sb.VE.ops.length,
  });
  vm.runInContext(extractBlock("applyProbe", "function applyProbe(probe) {"), sb);
  sb.applyProbe(null);
  expect("unknown player size is not guessed", sb.VE.w === 0 && sb.VE.h === 0 && applied.length === 0, `${sb.VE.w}x${sb.VE.h} ${applied}`);
  Object.assign(sb.videoEl, { duration: 5, videoWidth: 1280, videoHeight: 720 });
  sb.applyProbe(null);
  expect("the player size is taken once it is known", sb.VE.w === 1280 && sb.VE.h === 720, `${sb.VE.w}x${sb.VE.h}`);
  expect("the saved scale waits for the real size", applied.join() === "480@1280x720", applied.join());
  // The metadata arrives after the panels were drawn without a size.
  const seen = [];
  Object.assign(sb, {
    fitZoom: () => 7, setZoom: (z) => seen.push(`zoom ${z}`),
    afterOpsChanged() { sb.VE.dirty = true; seen.push(`panels ${sb.VE.w}x${sb.VE.h}`); },
  });
  vm.runInContext(extractBlock("fillFromPlayer", "function fillFromPlayer() {"), sb);
  Object.assign(sb.VE, { dur: 0, w: 0, h: 0, ops: [], dirty: false, pendingScaleKey: null });
  sb.fillFromPlayer();
  expect("late metadata refreshes the panels and leaves the editor clean", seen.join() === "zoom 7,panels 1280x720" && sb.VE.dirty === false, seen.join());
  sb.fillFromPlayer();
  expect("known metadata refreshes nothing again", seen.length === 2, seen.join());
  // A default size never lands on edits that are already there.
  applied.length = 0;
  Object.assign(sb.VE, { w: 0, h: 0, ops: [{ tool: "cut" }], pendingScaleKey: "480" });
  sb.applyProbe(null);
  expect("a pending default scale leaves existing edits alone", applied.length === 0 && sb.VE.pendingScaleKey === null, applied.join());
}

// The size estimate next to the scale follows format and quality, and silent formats show none.
async function scaleEstimateCheck() {
  const nodes = {};
  const node = (id) => (nodes[id] ||= { value: "", textContent: "", classList: { toggle() {} }, querySelectorAll: () => [], listeners: {}, addEventListener(type, fn) { this.listeners[type] = fn; } });
  let format = "mp4";
  const sb = vm.createContext({
    VE: {}, $: node, LANG: "en", AUDIO_KBPS_ESTIMATE: 128, SCALE_HEIGHT_PRESETS: [], SILENT_FORMATS: new Set(["gif"]),
    opOf: () => ({ w: 640, h: 360 }), effectiveSize: () => ({ w: 1280, h: 720 }), isUncommitted: () => false,
    videoKbps: () => 1000, totalOutMs: () => 10000, currentScalePresetKey: () => null, exportFormat: () => format,
    fmtSizeCompact: (bytes) => String(bytes), t: (key) => (key === "veScaleCurrent" ? "size {size}" : key),
  });
  vm.runInContext(extractBlock("updateScaleCurrent", "function updateScaleCurrent() {"), sb);
  sb.updateScaleCurrent();
  expect("a format with sound estimates a size", node("ve-scale-current").textContent === "size 1410000", node("ve-scale-current").textContent);
  format = "gif";
  sb.updateScaleCurrent();
  expect("a silent format shows no size", node("ve-scale-current").textContent === "veScaleCurrentNoSize", node("ve-scale-current").textContent);

  const calls = [];
  Object.assign(sb, {
    attachSelectPicker() {}, withExtension: (p) => p, formatExt: String, syncExportQuality() {}, persistExportSettings() {},
    updateExportNote() {}, updateScaleCurrent: () => calls.push("scale"), applyScalePresetKey() {},
  });
  vm.runInContext(extractBlock("format and quality handlers", "for (const id of [\"ve-export-format\", \"ve-export-quality\"]) {"), sb);
  node("ve-export-quality").listeners.change();
  node("ve-export-format").listeners.change();
  expect("a quality or format change refreshes the estimate", calls.length === 2, calls.length);
  calls.length = 0;
  vm.runInContext(extractBlock("applyPreset", "function applyPreset(format, quality, downscale) {"), sb);
  sb.applyPreset("gif", "small", "");
  expect("a preset refreshes the estimate", calls.length === 1, calls.length);
}

// Arrows and Delete stay away from the overlay while its colour palette is open.
async function colorDotKeysCheck() {
  const start = src.indexOf('document.addEventListener("keydown", (e) => {\n  if (!$("confirm-modal")');
  const listener = src.slice(start, src.indexOf("\n});", start) + 4);
  let handler;
  let palette = true;
  const hidden = { classList: { contains: () => true } };
  const sb = vm.createContext({
    document: { addEventListener: (type, fn) => { handler = fn; }, querySelector: (sel) => (palette && sel === ".color-dot-pop:not(.hidden)" ? {} : null), activeElement: {} },
    $: () => hidden, colorPop: hidden, ovCtxPop: hidden, addVideoPop: hidden, keepsOwnKeys: () => false,
  });
  vm.runInContext(listener, sb);
  for (const key of ["Delete", "Backspace", "ArrowLeft", "ArrowRight", "ArrowUp", "ArrowDown"]) {
    let prevented = false;
    let passed = false;
    try { handler({ key, code: key, preventDefault: () => { prevented = true; } }); } catch { passed = true; }
    expect(`open palette swallows ${key}`, prevented && !passed, `prevented=${prevented} passed=${passed}`);
  }
}

// Duplicating an inserted video counts against the same limit as picking one.
async function duplicateLimitCheck() {
  const toasts = [];
  const pushed = [];
  let count = 10;
  const sb = vm.createContext({
    VE: { ovDupOffsetPx: 10 }, EXTRA_CLIPS_MAX: 10, extraClipCount: () => count, newId: () => "n", snapRect: (r) => r,
    t: (k) => `${k} {n}`, toast: (m) => toasts.push(m), pushOp: (op) => pushed.push(op), showPanel() {},
  });
  vm.runInContext(extractBlock("duplicateOverlay", "function duplicateOverlay(op) {"), sb);
  sb.duplicateOverlay({ tool: "overlay", kind: "video", id: "a" });
  expect("a full project takes no duplicated video", pushed.length === 0 && toasts.join() === "veClipLimit 10", `${pushed.length} ${toasts}`);
  sb.duplicateOverlay({ tool: "overlay", kind: "image", id: "b" });
  expect("other overlays can still be duplicated", pushed.length === 1, pushed.length);
  count = 9;
  sb.duplicateOverlay({ tool: "overlay", kind: "video", id: "c" });
  expect("below the limit a video is duplicated", pushed.length === 2, pushed.length);
}

// A section inserted at the current position stays at that spot of the source through later edits.
async function clipAnchorCheck() {
  const sb = makeSandbox({ afterOpsChanged() {}, newId: () => "c", exportFormat: () => "mp4" });
  const from = src.indexOf("function createClip(");
  vm.runInContext(src.slice(from, src.indexOf("\n}\n", from) + 2), sb);
  sb.VE = baseState([]);
  Object.assign(sb.VE, { dur: 60000, playhead: 30000, floor: 0, redo: [], undoMax: 50 });
  sb.createClip({ path: "C:/x/clip.mp4", probe: { duration_ms: 5000 } }, "cut");
  const splitAt = () => sb.timelinePlan()[0].b;
  const sentAt = () => sb.exportOperations().find((o) => o.type === "clip").atMs;
  expect("inserted at the playhead", splitAt() === 30000 && sentAt() === 30000, `${splitAt()} ${sentAt()}`);
  sb.VE.ops.push({ tool: "speed", rate: 2 });
  expect("a speed change keeps the source spot", splitAt() === 30000 && sentAt() === 15000, `${splitAt()} ${sentAt()}`);
  sb.VE.ops.push({ tool: "cut", startMs: 0, endMs: 10000 });
  const plan = sb.timelinePlan();
  expect("a cut in front keeps the source spot", plan[0].a === 10000 && plan[0].b === 30000 && sentAt() === 10000, `${JSON.stringify(plan[0])} ${sentAt()}`);
  sb.VE.ops = [{ tool: "speed", rate: 2 }, { tool: "clip", position: "cut", atMs: 10000, path: "C:/x/old.mp4", durationMs: 5000 }];
  expect("a stored draft without an anchor keeps its position", splitAt() === 20000 && sentAt() === 10000, `${splitAt()} ${sentAt()}`);
}

// A typed value the editor bounds back to "no edit" leaves the field showing what is in force.
async function fieldRefreshCheck() {
  const nodes = {};
  const node = (id) => (nodes[id] ||= { value: "", listeners: {}, classList: { toggle() {} }, querySelectorAll: () => [], addEventListener(type, fn) { this.listeners[type] = fn; } });
  const sb = vm.createContext({
    VE: { dur: 20000, w: 1920, h: 1080, keepPitch: true }, $: node, MIN_CLIP_MS: 100, LANG: "en", SCALE_HEIGHT_PRESETS: [], SILENT_FORMATS: new Set(),
    clamp: (v, lo, hi) => Math.min(hi, Math.max(lo, v)), even: (v) => Math.round(v / 2) * 2,
    opOf: () => undefined, removeOps() {}, pushReplacing() {}, isUncommitted: () => false, parseTime: Number, fmtTime: (ms) => `t${ms}`,
    effectiveSize: () => ({ w: 1920, h: 1080 }), currentScalePresetKey: () => "", t: String, exportFormat: () => "mp4",
    persistExportSettings() {}, updateExportNote() {}, scaleForPercent: () => null,
  });
  for (const [label, marker] of [["setTrim", "function setTrim(startMs, endMs) {"], ["renderEditFields", "function renderEditFields() {"],
    ["setSpeed", "function setSpeed(rate) {"], ["updateScaleCurrent", "function updateScaleCurrent() {"], ["setScaleOp", "function setScaleOp(w, h, preset) {"]]) {
    vm.runInContext(extractBlock(label, marker), sb);
  }
  const wire = (from, to) => vm.runInContext(src.slice(src.indexOf(from), src.indexOf(to, src.indexOf(from))), sb);
  wire('$("ve-trim-start-val").addEventListener("change"', "// Decorate the static");
  wire('$("ve-speed-custom").addEventListener("change"', '$("ve-speed-pitch").addEventListener');
  wire('$("ve-scale-w").addEventListener("change"', '$("ve-scale-lock").addEventListener');
  const type = (id, value) => { node(id).value = value; node(id).listeners.change(); return node(id).value; };
  const end = type("ve-trim-end-val", "99000000");
  expect("an end past the recording shows the recording length", end === "t20000", end);
  const start = type("ve-trim-start-val", "-5");
  expect("a start before the recording shows zero", start === "t0", start);
  const speed = type("ve-speed-custom", "0");
  expect("an unusable speed shows the real one", speed === 1, speed);
  const w = type("ve-scale-w", "1919");
  expect("a width rounded to the source size shows it", w === 1920, w);
  const h = type("ve-scale-h", "1079");
  expect("a height rounded to the source size shows it", h === 1080, h);
}

// A size past the encoder limit shrinks both sides together, so the picture keeps its shape.
async function scaleCapCheck() {
  const run = (eff, w, h) => {
    const pushed = [];
    const sb = vm.createContext({
      clamp: (v, lo, hi) => Math.min(hi, Math.max(lo, v)), even: (v) => Math.round(v / 2) * 2,
      effectiveSize: () => eff, removeOps() {}, pushReplacing: (m, op) => pushed.push(op),
    });
    vm.runInContext(extractBlock("setScaleOp", "function setScaleOp(w, h, preset) {"), sb);
    sb.setScaleOp(w, h);
    return pushed.length ? `${pushed[0].w}x${pushed[0].h}` : "none";
  };
  const wide = run({ w: 2560, h: 1440 }, 10240, 5760);
  expect("400 percent of a wide source keeps its shape", wide === "7680x4320", wide);
  const tall = run({ w: 1080, h: 1920 }, 7680, 13653);
  expect("a locked width on a tall source keeps its shape", tall === "4320x7680", tall);
  const free = run({ w: 1920, h: 1080 }, 7680, 100);
  expect("a size within the limit stays as typed", free === "7680x100", free);
}

// Only a video extension is swapped: a dot inside the typed name belongs to the name.
async function extensionSwapCheck() {
  const sb = vm.createContext({});
  const line = src.split("\n").find((l) => l.includes("const withExtension = "));
  vm.runInContext(line.replace(/^export /, "") + "\nglobalThis.swap = withExtension;", sb);
  const cases = [["D:\\Out\\Version 1.5 demo", "D:\\Out\\Version 1.5 demo.mp4"], ["D:\\Out\\a.webm", "D:\\Out\\a.mp4"],
    ["D:\\Out\\a.MKV", "D:\\Out\\a.mp4"], ["D:\\Out\\a.mp4", "D:\\Out\\a.mp4"], ["D:\\v1.2\\clip", "D:\\v1.2\\clip.mp4"]];
  for (const [from, to] of cases) expect(`destination ${from}`, sb.swap(from, "mp4") === to, sb.swap(from, "mp4"));
}

// The video tool arriving after edits were made: the source is probed again, the edits stay.
async function reprobeCheck() {
  const log = [];
  const ops = [{ tool: "cut", startMs: 0, endMs: 1000 }];
  let muxed = false;
  const el = { src: "asset:C:/a.mp4", currentTime: 4, load() {}, removeAttribute(n) { this[n] = ""; this.currentTime = 0; } };
  const probe = () => ({ has_mic_track: muxed, mic_sidecar: muxed ? null : "C:/a.wav", has_keys_sidecar: true });
  const sb = makeSandbox({
    videoEl: el, convertFileSrc: (p) => `asset:${p}`, noteFfmpeg() {},
    invoke: async (cmd) => {
      log.push(cmd);
      if (cmd === "probe_recording") return probe();
      if (cmd === "mux_mic_track") { expect("reprobe: the player lets go of the file before the mux", el.src === "", el.src); muxed = true; return null; }
      if (cmd === "stat_file") return muxed ? [20, 2] : [10, 1];
      if (cmd === "read_key_sidecar") return ["k"];
      return null;
    },
    applyProbe: (p) => { sb.VE.probe = p; sb.VE.hasMic = !!p.has_mic_track; },
    afterOpsChanged() {}, loadStrip: () => log.push("strip"), scheduleWaves: () => log.push("waves"),
    saveEditStateNow: async () => { log.push(`save ${sb.VE.editStateSize}/${sb.VE.editStateMtime}`); return true; },
  });
  sb.VE = { src: "C:/a.mp4", overlayPath: "C:/cam.webm", loadGen: 3, playhead: 4000, ops, dirty: true, probe: null, hasMic: false, editStateSize: 10, editStateMtime: 1 };
  sb.addAlignedCameraOverlay = async (path, gen) => { log.push(`camera ${path} ${gen}`); };
  sb.refreshExtraSourceAvailability = async (gen) => { log.push(`extras ${gen}`); };
  vm.runInContext([
    "async " + extractBlock("statSource", "function statSource(path) {"),
    "async " + extractBlock("muxMicTrack", "function muxMicTrack(path, sidecarPath) {"),
    extractBlock("reprobeSource", "async function reprobeSource() {"),
  ].join("\n"), sb);
  await vm.runInContext("reprobeSource()", sb);
  expect("reprobe: the mic track is found", sb.VE.hasMic === true, JSON.stringify(log));
  expect("reprobe: camera take and extra clips are read again", log.includes("camera C:/cam.webm 3") && log.includes("extras 3"), JSON.stringify(log));
  expect("reprobe: the edits stay", sb.VE.ops === ops && sb.VE.ops.length === 1 && sb.VE.dirty === true, JSON.stringify(sb.VE.ops));
  expect("reprobe: the player is back at its spot", el.src === "asset:C:/a.mp4" && el.currentTime === 4, `${el.src} ${el.currentTime}`);
  expect("reprobe: the draft is stored for the rewritten file", log.includes("save 20/2"), JSON.stringify(log));
  expect("reprobe: key data, strip and waves follow", sb.VE.keySidecar && log.includes("strip") && log.includes("waves"), JSON.stringify(log));
}

// The frame of a seek arrives late: the pixelate preview samples it again once it is there.
async function seekedRedrawCheck() {
  const handlers = {};
  const drawn = [];
  const sb = vm.createContext({
    videoEl: { addEventListener: (name, fn) => { handlers[name] = fn; } },
    videoBox: () => "box", renderOverlayLive: (vb) => drawn.push(vb),
  });
  const line = src.split("\n").find((l) => l.startsWith('videoEl.addEventListener("seeked"'));
  if (line) vm.runInContext(line, sb);
  if (handlers.seeked) handlers.seeked();
  expect("seeked: the overlays are drawn again from the new frame", drawn.join() === "box", drawn.join());
}

// An arrow key that cannot move the overlay any further records no step.
async function nudgeEdgeCheck() {
  const pushed = [];
  const classes = new Set();
  const sb = vm.createContext({
    VE: { w: 1920, h: 1080, numFieldStep: 2 }, NUM_FIELD_BIG_STEP: 10, RECT_MIN_PX: 16,
    even: (v) => Math.round(v / 2) * 2, clamp: (v, lo, hi) => Math.min(hi, Math.max(lo, v)),
    $: () => ({ classList: { contains: (c) => classes.has(c) } }),
    rectFor: (op) => op.rect, pushReplacing: (m, op) => pushed.push(op),
    snapRect: (r) => ({ ...r, x: Math.max(0, r.x), y: Math.max(0, r.y) }),
  });
  vm.runInContext("const rectsEqual = " + src.split("const rectsEqual = ")[1].split("\n")[0], sb);
  vm.runInContext(extractBlock("nudgeSelectedOverlay", "function nudgeSelectedOverlay(op, e) {"), sb);
  const box = { id: "a", tool: "frame", rect: { x: 0, y: 0, w: 16, h: 100 } };
  const text = { id: "t", tool: "text", x: 0, y: 0 };
  sb.nudgeSelectedOverlay(box, { key: "ArrowLeft" });
  sb.nudgeSelectedOverlay(box, { key: "ArrowLeft", ctrlKey: true });
  sb.nudgeSelectedOverlay(text, { key: "ArrowUp" });
  expect("nudge at the edge: no step", pushed.length === 0, JSON.stringify(pushed));
  sb.nudgeSelectedOverlay(box, { key: "ArrowRight" });
  sb.nudgeSelectedOverlay(text, { key: "ArrowDown" });
  expect("nudge inside the picture: still a step each", pushed.length === 2, JSON.stringify(pushed));
}

// The original view hides every overlay, so none of them can be grabbed or moved.
async function originalViewCheck() {
  const calls = [];
  const classes = new Set(["hidden"]);
  const sb = vm.createContext({
    VE: { w: 1920, h: 1080, numFieldStep: 2, selOv: "a", ops: [{ id: "a" }] }, HIT_SLACK_PX: 8, NUM_FIELD_BIG_STEP: 10, RECT_MIN_PX: 16,
    even: (v) => v, clamp: (v) => v, snapRect: (r) => r, rectFor: (op) => op.rect,
    $: () => ({ classList: { contains: (c) => classes.has(c) } }),
    overlayAt: () => ({ id: "a" }), toSource: () => ({}), videoBox: () => ({ scale: 1 }), selectOverlay() {},
    beginRectDrag: () => calls.push("drag"), pushReplacing: () => calls.push("nudge"), commitPendingField() {},
  });
  vm.runInContext("const rectsEqual = " + src.split("const rectsEqual = ")[1].split("\n")[0], sb);
  vm.runInContext(extractBlock("grabOverlayAt", "function grabOverlayAt(e) {"), sb);
  vm.runInContext(extractBlock("nudgeSelectedOverlay", "function nudgeSelectedOverlay(op, e) {"), sb);
  const op = { id: "a", tool: "frame", rect: { x: 10, y: 10, w: 100, h: 100 } };
  const grabbed = sb.grabOverlayAt({ preventDefault() {} });
  sb.nudgeSelectedOverlay(op, { key: "ArrowRight" });
  expect("original view: a hidden overlay is neither grabbed nor nudged", grabbed === false && calls.length === 0, `${grabbed} ${calls}`);
  classes.clear();
  sb.grabOverlayAt({ preventDefault() {} });
  sb.nudgeSelectedOverlay(op, { key: "ArrowRight" });
  expect("edited view: the overlay is grabbed and nudged", calls.join() === "drag,nudge", calls.join());
}

// Only the left button moves a frame; the middle button pans even over one.
async function rectButtonCheck() {
  const handlers = {};
  const calls = [];
  const el = (id) => ({ addEventListener: (n, fn) => { handlers[id] = fn; }, setPointerCapture() {}, classList: { add() {} } });
  const sb = vm.createContext({
    VE: { w: 1920, previewZoom: 2, panPx: { x: 0, y: 0 }, drag: null, ops: [{ id: "a", tool: "frame" }] },
    emptyPress: null, $: el, opOf: () => null, grabOverlayAt: () => false, beginRectDrag: () => calls.push("rect"), commitPendingField() {},
  });
  vm.runInContext(extractBlock("stage press", '$("ve-stage").addEventListener("pointerdown", (e) => {') + ")", sb);
  vm.runInContext(extractBlock("rect press", '$("ve-rects").addEventListener("pointerdown", (e) => {') + ")", sb);
  const rectEl = { dataset: { op: "a" } };
  const press = (button) => {
    const e = { button, clientX: 0, clientY: 0, pointerId: 1, preventDefault() {},
      target: { dataset: {}, closest: (s) => (s === ".ve-rect" ? rectEl : null) } };
    sb.VE.drag = null;
    calls.length = 0;
    handlers["ve-rects"](e);
    handlers["ve-stage"](e);
    return `${calls.join()}|${sb.VE.drag ? sb.VE.drag.kind : ""}`;
  };
  expect("right button on a frame: nothing moves", press(2) === "|", press(2));
  expect("middle button on a frame: the picture pans", press(1) === "|pan", press(1));
  expect("left button on a frame: the frame moves", press(0) === "rect|", press(0));
}

// A language switch rewrites every text built in script, the clip rows and cut hints included.
async function languageRefreshCheck() {
  const called = new Set();
  const names = ["renderOps", "renderOverlayList", "renderOverlayEditor", "renderClipList", "renderRegions", "renderSpeedSteps",
    "renderScalePresets", "updateCutCount", "updateExportNote", "updatePlayButton", "updateAudioLabels", "updateVolumeValueText",
    "renderPlayhead", "syncWinButtons", "syncSelectionButtons", "renderHelp"];
  const sb = vm.createContext({ TXT_READY: true, LANG: "de", t: (k) => k, document: { documentElement: {}, querySelectorAll: () => [] } });
  for (const name of names) sb[name] = () => called.add(name);
  vm.runInContext(extractBlock("applyI18n", "function applyI18n() {"), sb);
  sb.applyI18n();
  expect("language switch: clip rows and cut hints are rebuilt", called.has("renderClipList") && called.has("renderRegions"), [...called].join());
}

// The zoom stops where the track stops following it, so the next step back is visible at once.
async function zoomRangeCheck() {
  const el = () => ({ clientWidth: 600, scrollLeft: 0, textContent: "" });
  const sb = vm.createContext({
    VE: { dur: 0, zoom: 1, playhead: 0 }, $: el, clamp: (v, lo, hi) => Math.min(hi, Math.max(lo, v)),
    ZOOM_MIN_PX_PER_S: 0.01, ZOOM_MAX_PX_PER_S: 600, MAX_TRACK_PX: 12000,
    layoutTrack() {}, msToPx: () => 0, fitZoom: () => 1, scheduleStrip() {}, scheduleWaves() {},
  });
  vm.runInContext(src.split("\n").find((l) => l.startsWith("export const trackWidth")).replace("export const trackWidth", "globalThis.trackWidth"), sb);
  vm.runInContext(extractBlock("setZoom", "function setZoom(next, anchorMs) {"), sb);
  for (const dur of [20000, 3600000]) {
    sb.VE.dur = dur;
    for (const [push, back, end] of [[1.4, 1 / 1.4, "in"], [1 / 1.4, 1.4, "out"]]) {
      sb.VE.zoom = 1;
      for (let i = 0; i < 40; i++) sb.setZoom(sb.VE.zoom * push);
      const before = sb.trackWidth();
      sb.setZoom(sb.VE.zoom * back);
      expect(`zoom ${end} at its end (${dur} ms): one step back changes the track`, sb.trackWidth() !== before, `${before}`);
    }
  }
  sb.VE.dur = 0;
  sb.setZoom(5000);
  expect("zoom without a duration keeps its plain limits", sb.VE.zoom === 600, String(sb.VE.zoom));
}

// The waveform of the previous recording is wiped on a switch: a silent source never draws over it.
async function waveResetCheck() {
  const drawn = [];
  const details = [];
  const el = () => ({ classList: { add() {} }, textContent: "" });
  const sb = vm.createContext({
    VE: { dur: 60000, peaks: { 0: { values: [1] }, 1: { values: [1] } }, audio: {} }, $: el, dismissConfirm() {},
    veOriginalToggle: { reset() {} }, updateNudgeHint() {}, clearLiveOverlays() {}, syncAudioButtons() {}, showPanel() {},
    syncOverlayAddButtons() {}, stopDragAutoscroll() {}, renderSnapGuides() {},
    showExportErrorDetails: (raw) => details.push(raw), applyPreviewTransform() {}, drawWave: (track) => drawn.push(`${track}:${sb.VE.peaks[track] || sb.VE.dur ? "old" : "empty"}`), defaultAudio: () => ({}),
  });
  vm.runInContext(extractBlock("resetForNewSource", "function resetForNewSource() {"), sb);
  sb.resetForNewSource();
  expect("new source: both waveforms are cleared", drawn.join() === "0:empty,1:empty", drawn.join());
  expect("new source: the error details of the last export are gone", details.join("|") === "" && details.length === 1, JSON.stringify(details));
}

// An export left running by a closed editor keeps reporting; its ticks must not move the bar of
// the next one.
{
  const marker = "listen(EXPORT_PROGRESS_EVENT, (e) => {";
  let tick = null;
  const bar = [];
  const sb = { VE: { exporting: true, loadGen: 1 }, exportRun: { gen: 1, total: 1000, run: "mine" },
    setProgress: (pct) => bar.push(pct), EXPORT_PROGRESS_EVENT: "p", listen: (_, fn) => { tick = fn; } };
  vm.createContext(sb);
  vm.runInContext(extractBlock("progress listener", marker) + ");", sb);
  tick({ payload: { job: "export", ms: 900, run: "other" } });
  expect("a tick with a foreign run id leaves the bar alone", bar.length === 0, JSON.stringify(bar));
  tick({ payload: { job: "export", ms: 250, run: "mine" } });
  expect("a tick of the running export moves the bar", bar.join() === "25", JSON.stringify(bar));
}

// An overlay that opens in front of a kept part opens with that part, behind the clips inserted
// there, as it is only shown on the recording itself.
{
  const sb = makeSandbox();
  const clip = { tool: "clip", position: "start", missing: false, path: "C:/x/clip.mp4", durationMs: 3000 };
  sb.VE = baseState([clip, { tool: "trim", startMs: 5000, endMs: 20000 }]);
  const at = (ms, atEnd) => vm.runInContext(`outMs(${ms}, ${!!atEnd})`, sb);
  expect("a range start in front of the trim lands behind the start clip", at(0) === 3000 && at(5000) === 3000, `${at(0)} ${at(5000)}`);
  expect("a range end in front of the trim stays in front of the clip", at(5000, true) === 0, at(5000, true));
  sb.VE = baseState([{ tool: "cut", startMs: 5000, endMs: 8000 }, { ...clip, position: "cut", atMs: 5000 }]);
  expect("a range start inside a cut lands behind the clip inserted there", at(6000) === 8000 && at(8000) === 8000, `${at(6000)} ${at(8000)}`);
}

// "Small" never copies a file that is richer than the small bit rate.
{
  let quality = "small";
  const sb = makeSandbox({ exportFormat: () => "mp4", exportQuality: () => quality });
  const mode = (bytes) => {
    sb.VE = { ...baseState([]), srcBytes: bytes };
    return vm.runInContext("copyAudioMode()", sb);
  };
  expect("small re-encodes a 12 Mbit source", mode(30_000_000) === null, String(mode(30_000_000)));
  expect("small copies a source already under its rate", mode(5_000_000) !== null, String(mode(5_000_000)));
  quality = "high";
  expect("high still copies a rich source", mode(30_000_000) !== null, String(mode(30_000_000)));
}

// A store with one draft row, keyed by the file's size and time, around the real load path.
function draftStore(row, state, answer) {
  const store = { row, muxed: false, asked: 0, calls: [] };
  const sb = makeSandbox({
    TXT_READY: true, t: (k) => k, toast() {}, noteFfmpeg() {}, convertFileSrc: (p) => p,
    videoEl: { load() {}, removeAttribute() {} }, resetForNewSource() {}, stopEditStateAutosave() {},
    armEditStateAutosave() {}, setZoom() {}, fitZoom: () => 1, loadStrip() {}, scheduleWaves() {},
    syncAudioButtons() {}, afterOpsChanged() { sb.VE.dirty = true; store.refreshed = (store.refreshed || 0) + 1; },
    askRestoreEditState: async () => { store.asked++; return answer; },
    even: (n) => Math.round(n / 2) * 2, snapRect: (r) => r, newId: () => "cam1", OV_MIN_MS: 100,
    refreshExtraSourceAvailability: async () => {},
    $: () => ({ classList: { add() {}, remove() {} }, dataset: {}, min: "0", max: "200" }),
    applyProbe() {},
    invoke: async (cmd, args) => {
      store.calls.push(cmd);
      const key = store.muxed ? [20, 2] : [10, 1];
      if (cmd === "stat_file") { if (store.gone === args.path) throw new Error("gone"); return key; }
      if (cmd === "probe_extra_video_source") return { duration_ms: 5000, has_audio: false };
      if (cmd === "probe_recording") return { mic_sidecar: state.mic && !store.muxed ? "C:/a.wav" : null };
      if (cmd === "mux_mic_track") { store.muxed = true; return null; }
      if (cmd === "load_edit_state") return store.row && args.size === store.row.size && args.mtime === store.row.mtime ? store.row.ops : null;
      if (cmd === "save_edit_state") store.row = { size: args.size, mtime: args.mtime, ops: args.ops };
      if (cmd === "discard_edit_state") store.row = null;
      return null;
    },
  });
  vm.runInContext([
    DRAFT_TEXT + extractBlock("saveEditStateNow", "async function saveEditStateNow() {"),
    "async " + extractBlock("statSource", "function statSource(path) {"),
    "async " + extractBlock("muxMicTrack", "function muxMicTrack(path, sidecarPath) {"),
    extractBlock("storedAudio", "function storedAudio(saved) {"),
    "async " + extractBlock("checkEditState", "function checkEditState(path, myGen) {"),
    extractBlock("loadRecording", "async function loadRecording(path, originDir, overlayPath) {"),
  ].join("\n"), sb);
  sb.VE = Object.assign(baseState([]), { audio: { sys: { mute: false, vol: 100 }, mic: { mute: true, vol: 100 } }, floor: 0, redo: [], rev: 0, loadGen: 0, dirty: false, editStateKeepOn: true }, state.ve);
  store.sb = sb;
  return store;
}
const draftRow = (ops) => ({ size: 10, mtime: 1, ops: JSON.stringify({ v: 1, ops }) });
const draftTrim = { tool: "trim", startMs: 0, endMs: 900 };

// A microphone track that could not be joined is said, a missing ffmpeg keeps its own banner.
function micMuxNoticeCheck() {
  const said = [];
  const sb = vm.createContext({ noteFfmpeg: (e) => said.push(`banner ${e}`), toast: (m) => said.push(m), errMessageLogged: (e) => `toast ${e}`, t: (k) => k });
  vm.runInContext(extractBlock("noteMicMux", "function noteMicMux(err) {"), sb);
  sb.noteMicMux("ffmpeg-missing");
  sb.noteMicMux("source-not-picked");
  expect("mic mux: a failure is said once", said.join() === "banner ffmpeg-missing,banner source-not-picked,toast source-not-picked", said.join());
}

async function muxDraftCheck() {
  const store = draftStore(draftRow([draftTrim]), { mic: true }, false);
  await store.sb.loadRecording("C:/a.mp4");
  expect("mux: a draft stored before the mux is still asked about", store.asked === 1, `${store.asked} ${JSON.stringify(store.calls)}`);
  expect("mux: the draft is keyed by the rewritten file", !!store.row && store.row.size === 20 && store.row.mtime === 2, JSON.stringify(store.row));
}

// The key data of a slower, older load never replaces that of the recording loaded after it.
async function lateKeysCheck() {
  const store = draftStore(null, {}, false);
  const answers = {};
  const invoke = store.sb.invoke;
  store.sb.invoke = (cmd, args) => {
    if (cmd === "probe_recording") return Promise.resolve({ has_keys_sidecar: true });
    if (cmd === "read_key_sidecar") return new Promise((done) => { answers[args.path] = done; });
    if (cmd === "key_labels") return Promise.resolve({ a: "A" });
    return invoke(cmd, args);
  };
  const settle = () => new Promise((r) => setTimeout(r, 5));
  const first = store.sb.loadRecording("C:/a.mp4");
  await settle();
  const second = store.sb.loadRecording("C:/b.mp4");
  await settle();
  answers["C:/b.mp4"]("keys of b");
  await second;
  answers["C:/a.mp4"]("keys of a");
  await first;
  expect("key data: the newer recording keeps its own", store.sb.VE.keySidecar === "keys of b" && store.sb.VE.keyChars.a === "A", String(store.sb.VE.keySidecar));
}

async function emptyDraftCheck() {
  const scale = { tool: "scale", w: 640, h: 360 };
  const store = draftStore(draftRow([]), { ve: { baseOps: [scale] } }, false);
  await store.sb.loadRecording("C:/a.mp4");
  expect("a draft that removed the default scale is asked about", store.asked === 1, String(store.asked));
  const same = draftStore(draftRow([scale]), { ve: { baseOps: [scale] } }, false);
  await same.sb.loadRecording("C:/a.mp4");
  expect("a draft equal to the opening state is not asked about", same.asked === 0, String(same.asked));
}

async function cancelledDraftCheck() {
  const row = draftRow([draftTrim]);
  const store = draftStore(row, {}, false);
  await store.sb.loadRecording("C:/a.mp4");
  store.sb.VE.dirty = true;
  await store.sb.saveEditStateNow();
  expect("cancelled restore: an undone edit leaves the draft", store.row === row, JSON.stringify(store.row));
  store.sb.VE.ops = [{ tool: "cut", startMs: 0, endMs: 100 }];
  await store.sb.saveEditStateNow();
  expect("cancelled restore: new edits replace the draft", !!store.row && store.row.ops.includes("cut"), JSON.stringify(store.row));
  store.sb.VE.ops = [];
  await store.sb.saveEditStateNow();
  expect("cancelled restore: replaced edits that are undone are dropped", store.row === null, JSON.stringify(store.row));
}

async function missingSourceCheck() {
  const store = draftStore(null, { ve: { ops: [{ tool: "clip", path: "C:/gone.mp4", rotQuarters: 0 }], src: "C:/a.mp4" } });
  const sb = store.sb;
  store.gone = "C:/gone.mp4";
  vm.runInContext("async " + extractBlock("refreshExtraSourceAvailability", "function refreshExtraSourceAvailability(myGen) {"), sb);
  await vm.runInContext("refreshExtraSourceAvailability(0)", sb);
  expect("a missing source redraws every panel", sb.VE.ops[0].missing === true && store.refreshed === 1, `${store.refreshed}`);
  expect("that redraw leaves the editor clean", sb.VE.dirty === false, String(sb.VE.dirty));
}

// A camera take sent for the recording that is still loading is added when the load ends.
async function earlyCameraCheck() {
  const store = draftStore(null, {});
  const sb = store.sb;
  // Length and size are unknown until the probe lands.
  Object.assign(sb.VE, { undoMax: 50, dur: 0, w: 0, h: 0 });
  sb.applyProbe = () => Object.assign(sb.VE, { dur: 20000, w: 1920, h: 1080 });
  const invoke = sb.invoke;
  let release;
  sb.invoke = (cmd, args) => (cmd === "probe_recording" ? new Promise((r) => { release = () => r(null); }) : invoke(cmd, args));
  let send;
  sb.listen = (name, fn) => { send = fn; };
  vm.runInContext(extractBlock("video-editor-load", 'listen("video-editor-load", async (e) => {') + ");", sb);
  const loading = sb.loadRecording("C:/a.mp4");
  await send({ payload: { path: "C:/a.mp4", overlay_path: "C:/cam.webm" } });
  release();
  await loading;
  const added = sb.VE.ops.filter((o) => o.kind === "video" && o.path === "C:/cam.webm");
  expect("a camera take sent during the load is added after it", added.length === 1, JSON.stringify(sb.VE.ops));
  // Sent again once the load is over, the same take is not added twice.
  await send({ payload: { path: "C:/a.mp4", overlay_path: "C:/cam.webm" } });
  await new Promise((r) => setImmediate(r));
  const again = sb.VE.ops.filter((o) => o.kind === "video" && o.path === "C:/cam.webm");
  expect("the same take sent after the load stays single", again.length === 1, JSON.stringify(sb.VE.ops));
}

const finished = require("./finish_guard.js")();
cameraOverlayRaceCheck().then(() => Promise.all(pending)).then(exportIdleCheck).then(exportLoadRaceCheck).then(closeChecks).then(closeAskChecks).then(bootRaceCheck).then(lateKeepCheck).then(noRealEditCheck).then(audioDraftCheck).then(failedDraftSaveCheck).then(probeSizeCheck).then(scaleEstimateCheck).then(colorDotKeysCheck).then(duplicateLimitCheck).then(clipAnchorCheck).then(fieldRefreshCheck).then(scaleCapCheck).then(extensionSwapCheck).then(reprobeCheck).then(seekedRedrawCheck).then(nudgeEdgeCheck).then(originalViewCheck).then(rectButtonCheck).then(languageRefreshCheck).then(zoomRangeCheck).then(waveResetCheck).then(micMuxNoticeCheck).then(muxDraftCheck).then(emptyDraftCheck).then(lateKeysCheck).then(cancelledDraftCheck).then(missingSourceCheck).then(earlyCameraCheck).then(() => {
finished();
if (problems.length) {
  console.log(`${problems.length} problem(s):`);
  for (const p of problems) console.log(" - " + p);
  process.exit(1);
} else {
  console.log("PASS");
}
});
