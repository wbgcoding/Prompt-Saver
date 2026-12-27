// Video editor: a press on a timeline bar or on the picture while an overlay field still holds
// typed, unconfirmed text must keep that text. Runs the press and release handlers cut out of
// the real files; the field reports "change" when it loses focus and is lost without a word when
// the panel is rebuilt around it, as in the browser.
// Run:  node tests/video_pending_field_check.js      Exit: 0 = clean, 1 = problems.
const vm = require("vm");
const { videoWindowSource } = require("./ui_sources.js");

const src = videoWindowSource().replace(/\r\n/g, "\n");

function block(marker) {
  const start = src.indexOf(marker);
  if (start === -1) throw new Error(`could not find in the video editor: ${marker}`);
  let depth = 0;
  for (let i = start + marker.length - 1; i < src.length; i++) {
    if (src[i] === "{") depth++;
    else if (src[i] === "}" && --depth === 0) return src.slice(start, i + 1);
  }
  throw new Error(`unbalanced braces: ${marker}`);
}
const listener = (target) => block(`${target}.addEventListener("pointerdown", (e) => {`)
  .replace(`${target}.addEventListener("pointerdown", (e) => {`, "function press(e) {");
const optional = (marker) => (src.includes(marker) ? block(marker) : "");

const problems = [];
const expect = (label, got, want) => {
  if (got !== want) problems.push(`${label}: got ${JSON.stringify(got)}, want ${JSON.stringify(want)}`);
};

function world(pressBlock) {
  const op = { id: "o1", tool: "overlay", kind: "text", text: "old", x: 10, y: 10, startMs: 1000, endMs: 3000 };
  const VE = { ops: [op], selOv: "o1", dur: 10000, w: 100, h: 100, drag: null, snapOn: false };
  const barOps = new Map();
  const barEl = {};
  barOps.set(barEl, op);
  const uncommitted = new Set();
  const field = {
    value: "new",
    blur() {
      uncommitted.delete(field);
      box.document.activeElement = null;
      replace("o1", { ...VE.ops.find((o) => o.id === "o1"), text: field.value });
    },
  };
  const replace = (id, next) => {
    VE.ops = VE.ops.filter((o) => o.id !== id).concat(next);
    barOps.set(barEl, next);
  };
  const el = { offsetHeight: 18, getBoundingClientRect: () => ({ left: 0, top: 0 }), setPointerCapture() {}, classList: { contains: () => false } };
  const box = {
    VE, barOps, Math, uncommittedFields: uncommitted, document: { activeElement: field },
    $: () => el, regionsEl: el, opOf: () => null,
    timelineMs: (x) => x * 10, msToPx: (ms) => ms / 10, pxToMs: (px) => px * 10,
    startDragAutoscroll() {}, stopDragAutoscroll() {}, seek() {}, setTrim() {}, renderRegions() {},
    selectOverlay: (id) => { VE.selOv = id; uncommitted.delete(field); box.document.activeElement = null; },
    selectOp: (o) => box.selectOverlay(o.id),
    pushReplacing: (match, next) => replace(VE.ops.find(match).id, next),
    overlayAt: () => VE.ops.find((o) => o.id === "o1"), HIT_SLACK_PX: 4,
    toSource: (x, y) => ({ x, y }), videoBox: () => ({ scale: 1 }),
  };
  uncommitted.add(field);
  vm.createContext(box);
  vm.runInContext([
    optional("function commitPendingField() {"), pressBlock,
    block("function endTimelineDrag() {"), block("function grabOverlayAt(e) {"),
    block("function beginRectDrag(op, handle, e) {"),
  ].join("\n"), box);
  const now = () => VE.ops.find((o) => o.id === "o1");
  return { box, VE, barEl, now };
}

const event = (target, extra) => ({ button: 0, pointerId: 1, clientX: 300, clientY: 50, target, preventDefault() {}, ...extra });
const hit = (map) => ({ dataset: {}, closest: (sel) => map[sel] || null });

function barEdge() {
  const w = world(listener("regionsEl"));
  const grip = { dataset: { edge: "b" } };
  w.box.press(event(hit({ ".ve-cut, .ve-ovbar": w.barEl, ".ve-bar-edge": grip })));
  w.VE.drag.live.endMs = 5000;
  w.box.endTimelineDrag();
  expect("bar edge: text", w.now().text, "new");
  expect("bar edge: end", w.now().endMs, 5000);
}

function barBody() {
  const w = world(listener("regionsEl"));
  w.box.press(event(hit({ ".ve-cut, .ve-ovbar": w.barEl })));
  expect("bar press: text", w.now().text, "new");
}

function replacedDuringDrag() {
  const w = world(listener("regionsEl"));
  const grip = { dataset: { edge: "b" } };
  w.box.press(event(hit({ ".ve-cut, .ve-ovbar": w.barEl, ".ve-bar-edge": grip })));
  w.VE.ops = [{ ...w.now(), text: "later" }];
  w.VE.drag.live.endMs = 5000;
  w.box.endTimelineDrag();
  expect("changed during the drag: text", w.now().text, "later");
}

function pictureChip() {
  const w = world(listener('$("ve-rects")'));
  const chip = { dataset: { op: "o1" } };
  w.box.press(event(hit({ ".ve-rect": chip })));
  expect("text chip: text", w.now().text, "new");
  expect("text chip: the drag holds the live overlay", w.VE.drag?.op, w.now());
}

function onThePicture() {
  const w = world(listener("regionsEl"));
  w.box.grabOverlayAt(event(hit({})));
  expect("press on the picture: text", w.now().text, "new");
  expect("press on the picture: the drag holds the live overlay", w.VE.drag?.op, w.now());
}

for (const part of [barEdge, barBody, replacedDuringDrag, pictureChip, onThePicture]) {
  try { part(); } catch (err) { problems.push(`${part.name}: ${err.message}`); }
}
if (problems.length) {
  console.error("video_pending_field_check: FAILED\n  " + problems.join("\n  "));
  process.exit(1);
}
console.log("video_pending_field_check: ok");
