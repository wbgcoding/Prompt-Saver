// Video editor panels, picture drags and export: the real functions and handlers are cut out
// of the ui files and run against a fake editor state, since the window cannot be imported.
// Run:  node tests/video_panels_check.js      Exit: 0 = clean, 1 = problems.
const fs = require("fs");
const path = require("path");
const vm = require("vm");

const read = (file) => fs.readFileSync(path.join(__dirname, "..", "ui", file), "utf8").replace(/\r\n/g, "\n");

// The text from `marker` to the brace that closes the first block opened at or after it.
function block(file, marker) {
  const src = read(file);
  const start = src.indexOf(marker);
  if (start === -1) throw new Error(`${file}: not found: ${marker}`);
  let depth = 0;
  for (let i = src.indexOf("{", start + marker.length - 1); i < src.length; i++) {
    if (src[i] === "{") depth++;
    else if (src[i] === "}" && --depth === 0) return src.slice(start, i + 1).replace(/^export /, "");
  }
  throw new Error(`${file}: unbalanced: ${marker}`);
}
const line = (file, start) => {
  const found = read(file).split("\n").find((l) => l.startsWith(start));
  if (!found) throw new Error(`${file}: line not found: ${start}`);
  return found.replace(/^export /, "");
};
// The `$("id").addEventListener(...)` statement for one element and event.
const listener = (file, id, type) => block(file, `$("${id}").addEventListener("${type}",`) + ");";

const problems = [];
const expect = (label, ok, detail) => { if (!ok) problems.push(`${label}${detail === undefined ? "" : `: ${detail}`}`); };

function load(sandbox, parts) {
  vm.createContext(sandbox);
  vm.runInContext(parts.join("\n"), sandbox);
  return sandbox;
}
// `$` hands out one plain object per id and keeps the listeners it was given.
function dom() {
  const els = {};
  const $ = (id) => els[id] || (els[id] = {
    on: {}, style: {}, dataset: {}, value: "", textContent: "", disabled: false, hidden: false,
    classList: { add() {}, remove() {}, toggle() {} },
    addEventListener(type, fn) { this.on[type] = fn; },
  });
  return $;
}
const helpers = () => [line("videoCore.js", "export const clamp"), line("videoCore.js", "export const even")];

// ---------------------------------------------------------------- picture drags
function dragSandbox(extra) {
  const $ = dom();
  const pushed = [];
  const sb = load({
    $, VE: { w: 1000, h: 600, ops: [], snapOn: false, snapTolPx: 8 }, pushed, RECT_MIN_PX: 8,
    videoBox: () => ({ clientLeft: 0, clientTop: 0, scale: 1 }),
    renderRects() {}, renderSnapGuides() {}, veSnapTargets: () => [], pushCrop() {},
    pushReplacing: (match, op) => pushed.push(op), ...extra,
  }, [
    ...helpers(),
    line("videoOverlays.js", "export const liveOverlay"),
    // Absent before the fix: the checks below then fail on their own expectations.
    read("videoPreview.js").split("\n").find((l) => l.startsWith("const draggedOp")) || "",
    block("videoPreview.js", "function resizeRect("),
    block("videoPreview.js", "export function snapRect("),
    line("videoPreview.js", "const rectsEqual"),
    block("videoPreview.js", "function endRectDrag("),
    listener("videoPreview.js", "ve-rects", "pointermove"),
  ]);
  return sb;
}
function startDrag(sb, op, handle) {
  sb.VE.ops = [op];
  sb.VE.drag = {
    kind: "rect", op, handle, start: { x: 0, y: 0 },
    orig: op.rect ? { ...op.rect } : { x: op.x, y: op.y, w: 0, h: 0 },
    live: op.rect ? { ...op.rect } : null, livePoint: op.rect ? null : { x: op.x, y: op.y },
  };
}
const move = (sb, x, y) => sb.$("ve-rects").on.pointermove({ clientX: x, clientY: y, altKey: false, shiftKey: false });

for (const [handle, to, wantX, wantW] of [["e", 1200, 100, 900], ["w", -200, 0, 300]]) {
  const sb = dragSandbox();
  startDrag(sb, { tool: "overlay", id: "a", kind: "frame", rect: { x: 100, y: 100, w: 200, h: 100 } }, handle);
  move(sb, to, 150);
  const got = sb.VE.drag.live;
  expect(`handle ${handle} past the edge keeps the opposite one`, got.x === wantX && got.w === wantW, JSON.stringify(got));
}
{
  const sb = dragSandbox();
  const op = { tool: "overlay", id: "t", kind: "text", text: "old", x: 10, y: 10 };
  startDrag(sb, op, null);
  sb.VE.ops = [{ ...op, text: "typed" }];
  move(sb, 50, 60);
  expect("a drag moves the committed text overlay", sb.VE.ops[0].x === 60 && sb.VE.ops[0].y === 70, JSON.stringify(sb.VE.ops[0]));
  sb.endRectDrag();
  const out = sb.pushed[0];
  expect("a release keeps the text typed during the drag", out && out.text === "typed" && out.x === 60, JSON.stringify(out));
}

// ---------------------------------------------------------------- a new source during a drag
{
  const sb = dragSandbox();
  startDrag(sb, { tool: "overlay", id: "a", kind: "frame", rect: { x: 100, y: 100, w: 200, h: 100 } }, null);
  move(sb, 40, 40);
  let stopped = 0;
  Object.assign(sb, {
    dismissConfirm() {}, veOriginalToggle: { reset() {} }, updateNudgeHint() {}, clearLiveOverlays() {},
    stopDragAutoscroll: () => { stopped++; }, stopEditStateAutosave() {}, renderClipList() {}, renderOverlayList() {},
    showPanel() {}, syncAudioButtons() {}, syncOverlayAddButtons() {}, updateExportNote() {}, defaultAudio: () => ({}),
    exportRun: null, setProgress() {}, afterOpsChanged() {}, videoEl: {}, drawWave() {}, layoutTrack() {},
    applyPreviewTransform() {}, clampPan() {}, renderRects() {}, document: { querySelector: () => sb.$("q"), querySelectorAll: () => [] },
  });
  vm.runInContext(block("videoEvents.js", "export function resetForNewSource("), sb);
  sb.resetForNewSource();
  sb.endRectDrag();
  expect("a release after a new source commits nothing", sb.pushed.length === 0 && sb.VE.ops.length === 0, JSON.stringify(sb.pushed));
  expect("a new source stops the drag autoscroll", stopped === 1, stopped);
}

// ---------------------------------------------------------------- live preview
{
  class Video { constructor() { this.hidden = false; this.paused = false; } pause() { this.paused = true; } }
  const op = { tool: "overlay", id: "v", kind: "video", missing: true, startMs: 0, endMs: 1000 };
  const el = new Video();
  const sb = load({
    HTMLVideoElement: Video, VE: { dur: 1000, playhead: 10, liveEls: new Map([["v", el]]) }, $: () => ({ children: [] }),
    videoBox: () => ({}), overlayStack: () => [op], overlaySpent: () => false, buildLiveOverlayEl: () => null,
    opsOf: () => [op], releaseLiveEl() {},
  }, [block("videoPreview.js", "export function renderOverlayLive(")]);
  sb.renderOverlayLive({});
  expect("a video overlay that went missing is hidden and paused", el.hidden && el.paused, `${el.hidden}/${el.paused}`);
}

// ---------------------------------------------------------------- overlay panel
async function changeFileChecks() {
  const src = read("videoOverlays.js");
  const marker = 'change.addEventListener("click", async () => {';
  const handlers = [];
  for (let at = src.indexOf(marker); at !== -1; at = src.indexOf(marker, at + 1)) {
    const end = src.indexOf("\n    box.appendChild(change);", at);
    handlers.push(src.slice(at, end));
  }
  expect("both Change buttons found", handlers.length === 2, handlers.length);
  for (const [i, handler] of handlers.entries()) {
    const calls = [];
    let click = null;
    load({
      VE: { loadGen: 1 }, change: { addEventListener: (type, fn) => { click = fn; } }, op: { id: "a" },
      pickPath: async () => "C:/new", IMAGE_PICK: () => ({}), VIDEO_PICK: () => ({}), isPicture: async () => true,
      pictureInfo: async () => ({}), invoke: async () => ({}), overlayStillInEditor: () => true, toast() {}, t: (k) => k,
      commitOverlay: () => calls.push("commit"), renderOverlayEditor: () => calls.push("render"),
    }, [handler]);
    await click();
    expect(`Change button ${i + 1} redraws the panel after the new file`, calls.join() === "commit,render", calls.join());
  }
}

async function addButtonChecks() {
  for (const fn of ["addOverlay", "startAddVideo"]) {
    const done = [];
    const sb = load({
      VE: { dur: 0, w: 0, h: 0, loadGen: 1 }, TXT_READY: true, t: (k) => k, even: (v) => v, newId: () => "n",
      defaultRange: () => ({ startMs: 0, endMs: 0 }), snapRect: (r) => r, pickExtraVideo: async () => { done.push("pick"); return null; },
      pushOp: () => done.push("push"),
    }, [block("videoOverlays.js", `export async function ${fn}(`)]);
    try { await sb[fn]("frame"); } catch { done.push("went on"); }
    expect(`${fn} waits for length and size`, done.length === 0, done.join());
  }
  const $ = dom();
  const sb = load({ $, VE: { dur: 0, w: 0 } }, [
    read("videoOverlays.js").includes("function syncOverlayAddButtons(")
      ? line("videoOverlays.js", "const OV_ADD_BUTTONS") + "\n" + block("videoOverlays.js", "export function syncOverlayAddButtons(")
      : "function syncOverlayAddButtons() {}",
  ]);
  sb.syncOverlayAddButtons();
  expect("the add buttons are off while the recording loads", $("ve-ov-add-text").disabled && $("ve-add-video").disabled);
  Object.assign(sb.VE, { dur: 5000, w: 1920 });
  sb.syncOverlayAddButtons();
  expect("the add buttons are on once it is loaded", !$("ve-ov-add-text").disabled && !$("ve-add-video").disabled);
  for (const [file, fnMarker] of [["videoLoad.js", "export function applyProbe("], ["videoEvents.js", "export function resetForNewSource("]]) {
    expect(`${file} keeps the add buttons in step`, block(file, fnMarker).includes("syncOverlayAddButtons();"));
  }
}

// ---------------------------------------------------------------- "Save as" after an export
async function saveAsChecks() {
  const $ = dom();
  const answers = [];
  const sb = load({
    $, VE: { loadGen: 1, lastExport: "C:/a.mp4", exporting: false }, t: () => "{path}", toast() {}, errMessageLogged() {},
    invoke: () => new Promise((resolve) => answers.push(resolve)),
  }, [listener("videoPanels.js", "ve-export-saveas", "click") ]);
  const button = $("ve-export-saveas");
  const first = button.on.click();
  button.on.click();
  expect("a second Save as waits for the first", answers.length === 1, answers.length);
  Object.assign(sb.VE, { loadGen: 2, lastExport: "C:/b.mp4" });
  for (const answer of answers) answer("C:/moved-a.mp4");
  await first;
  expect("a late Save as leaves the new recording alone", sb.VE.lastExport === "C:/b.mp4" && $("ve-export-status").textContent === "", sb.VE.lastExport);
  expect("the button is usable again", !button.disabled);
}

async function asyncChecks() {
  await changeFileChecks();
  await addButtonChecks();
  await saveAsChecks();
}

const finished = require("./finish_guard.js")();
asyncChecks().then(() => {
  finished();
  if (problems.length) {
    for (const p of problems) console.log(`FAIL ${p}`);
    process.exit(1);
  }
  console.log("ok   video panels, drags and export");
});
