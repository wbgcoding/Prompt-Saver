// The parts of ui/motion.js that need no browser: duration tokens, the gliding marker's and the
// unrolling panels' interruption, late content, reduced motion, a hidden window, a missing
// element, the copy check and the gliding rows.
import path from "node:path";
import { pathToFileURL, fileURLToPath } from "node:url";

const root = path.join(path.dirname(fileURLToPath(import.meta.url)), "..", "ui");

let reduced = false;
const classList = () => {
  const set = new Set();
  return { add: (c) => set.add(c), remove: (c) => set.delete(c), contains: (c) => set.has(c) };
};
const style = () => {
  const props = {};
  return {
    setProperty: (k, v) => { props[k] = v; },
    removeProperty: (k) => { delete props[k]; },
    getPropertyValue: (k) => props[k] || "",
  };
};
let progress = 0;
const element = () => {
  const el = {
    classList: classList(), style: style(), children: [], isConnected: true, runs: [],
    setAttribute() {},
    appendChild(child) { child.parent = this; this.children.push(child); },
    remove() { this.parent.children = this.parent.children.filter((c) => c !== this); },
    querySelector(sel) {
      const want = sel.replace(":scope > .", "");
      return this.children.find((c) => c.classList.contains(want) || c.className === want) || null;
    },
    animate(frames, options) {
      const run = {
        frames, options, playState: "running",
        cancel() { this.playState = "idle"; },
        effect: { getComputedTiming: () => ({ progress }) },
      };
      this.runs.push(run);
      return run;
    },
  };
  return el;
};

const heard = {};
globalThis.document = {
  hidden: false, body: element(), createElement: element,
  addEventListener: (type, run) => { heard[type] = run; },
};
globalThis.matchMedia = (q) => ({ matches: q.includes("reduced-motion") && reduced });
globalThis.getComputedStyle = () => ({
  getPropertyValue: (k) => ({ "--motion-fast": "150ms", "--ease-move": "ease-in-out" })[k] || "",
});

const { motionOn, durationMs, between, glide, unroll, unrollBox } = await import(pathToFileURL(path.join(root, "motion.js")).href);

const problems = [];
const check = (label, actual, expected) => {
  const a = JSON.stringify(actual);
  const e = JSON.stringify(expected);
  if (a !== e) problems.push(`${label}: got ${a}, want ${e}`);
};

function strip() {
  const bar = element();
  const tabs = [0, 100, 200].map((x) => {
    const tab = element();
    Object.assign(tab, { offsetLeft: x, offsetTop: 0, offsetWidth: 80, offsetHeight: 30 });
    bar.appendChild(tab);
    return tab;
  });
  const pick = (i) => tabs.forEach((t, n) => (n === i ? t.classList.add("active") : t.classList.remove("active")));
  pick(0);
  return { bar, tabs, pick, marker: () => bar.querySelector(":scope > .glide-marker") };
}

check("milliseconds", durationMs(" 150ms"), 150);
check("seconds", durationMs(".2s"), 200);
check("no duration", durationMs("fast"), 0);
check("halfway", between({ x: 0, y: 0, w: 80, h: 30 }, { x: 100, y: 0, w: 40, h: 30 }, 0.5), { x: 50, y: 0, w: 60, h: 30 });

{
  const { bar, pick, marker } = strip();
  const update = glide(bar);
  check("first placement does not move", marker().runs.length, 0);
  check("marker sits on the active tab", marker().style.transform, "translate(0px, 0px)");
  pick(1);
  update();
  check("a tab change glides", marker().runs.map((r) => r.options.duration), [150]);
  progress = 0.5;
  pick(2);
  update();
  check("the glide turns around where it is", marker().runs[1].frames[0].transform, "translate(50px, 0px) scale(1, 1)");
  check("the old run is cancelled", marker().runs[0].playState, "idle");
  update();
  check("the same state starts nothing new", marker().runs.length, 2);
}

for (const [label, set, reset] of [
  ["reduced motion", () => { reduced = true; }, () => { reduced = false; }],
  ["hidden window", () => { document.hidden = true; }, () => { document.hidden = false; }],
  ["animations off", () => document.body.classList.add("noflag-animations"), () => document.body.classList.remove("noflag-animations")],
]) {
  const { bar, pick, marker } = strip();
  const update = glide(bar);
  set();
  check(`${label}: motion`, motionOn(), false);
  pick(2);
  update();
  check(`${label}: no animation`, marker().runs.length, 0);
  check(`${label}: marker still follows`, marker().style.transform, "translate(200px, 0px)");
  reset();
}

{
  const listeners = [];
  let forced = false;
  const old = globalThis.matchMedia;
  globalThis.matchMedia = (q) => (q.includes("forced-colors")
    ? { get matches() { return forced; }, addEventListener: (_, f) => listeners.push(f), removeEventListener: (_, f) => listeners.splice(listeners.indexOf(f), 1) }
    : old(q));
  const { bar, marker } = strip();
  const memory = {};
  glide(bar, memory);
  forced = true;
  for (const f of listeners) f();
  check("contrast mode switched on drops the marker", [bar.classList.contains("glide-on"), marker()], [false, null]);
  memory.release();
  check("release drops the contrast listener", listeners.length, 0);
  globalThis.matchMedia = old;
}

{
  check("missing strip", typeof glide(null), "function");
  const { bar, tabs, pick, marker } = strip();
  const update = glide(bar);
  pick(-1);
  update();
  check("no active tab: no marker", marker(), null);
  check("no active tab: own look", bar.classList.contains("glide-on"), false);
  tabs[1].offsetWidth = 0;
  pick(1);
  update();
  check("unmeasurable tab: own look", bar.classList.contains("glide-on"), false);
}

{
  const memory = {};
  const first = strip();
  glide(first.bar, memory);
  const rebuilt = strip();
  rebuilt.pick(2);
  glide(rebuilt.bar, memory);
  check("a rebuilt strip glides from the old place", rebuilt.marker().runs[0].frames[0].transform, "translate(0px, 0px) scale(1, 1)");
}

// ---- unroll ----

globalThis.MutationObserver = class {
  static live = new Set();
  constructor(run) { this.run = run; }
  observe(target) { this.target = target; MutationObserver.live.add(this); }
  disconnect() { MutationObserver.live.delete(this); }
  takeRecords() {}
};
const mutate = (el) => [...MutationObserver.live].filter((o) => o.target === el).forEach((o) => o.run());

const all = [];
const running = () => all.filter((r) => r.playState === "running");
const finish = () => running().find((r) => r.onfinish)?.onfinish();
const tick = async () => { await null; };

// Where a node's running translations have taken it.
const shifted = (node) => node.runs
  .filter((r) => r.playState === "running" && r.frames[0].translate)
  .reduce((y, r) => {
    const [a, b] = r.frames.map((f) => parseFloat(f.translate.split(" ")[1] || 0));
    return y + a + (b - a) * progress;
  }, 0);

function node() {
  const el = element();
  const inline = {};
  el.style = {
    setProperty: (k, v) => { inline[k] = v; },
    removeProperty: (k) => { delete inline[k]; },
    getPropertyValue: (k) => inline[k] || "",
    getPropertyPriority: () => "",
  };
  el.inline = inline;
  el.classList.toggle = (c, on = !el.classList.contains(c)) => (on ? el.classList.add(c) : el.classList.remove(c));
  const animate = el.animate;
  el.animate = function (frames, options) {
    const run = animate.call(this, frames, options);
    all.push(run);
    return run;
  };
  return el;
}

// A panel 100px tall in a flex column with an 8px gap, a row below it.
function panel({ hidden = false, keeps = 0 } = {}) {
  const box = node();
  const el = node();
  const below = node();
  Object.assign(box, { display: "flex", parentElement: null, children: [el, below] });
  el.natural = 100;
  el.parentElement = below.parentElement = box;
  el.previousElementSibling = null;
  below.previousElementSibling = el;
  if (hidden) el.classList.add("hidden");
  const painted = () => !el.classList.contains("hidden") || !!el.inline.display;
  const height = () => {
    if (!painted()) return 0;
    if (keeps && el.classList.contains("unrolling")) return keeps;
    return Math.max(el.natural, parseFloat(el.inline["min-height"]) || 0);
  };
  const rect = (y, h) => ({ x: 0, y: h ? y : 0, width: h ? 200 : 0, height: h });
  el.getBoundingClientRect = () => rect(0, height());
  below.getBoundingClientRect = () => rect((height() ? height() + 8 : 0) + shifted(below), 20);
  box.getBoundingClientRect = () => rect(0, (height() ? height() + 8 : 0) + 20);
  Object.defineProperties(el, { scrollHeight: { get: () => el.natural }, painted: { get: painted } });
  el.below = below;
  return el;
}
// The cut a browser would report half way through a run.
const shownCut = (el) => {
  const run = el.runs.findLast((r) => r.playState === "running" && r.frames[0].clipPath);
  if (!run) return "none";
  const [a, b] = run.frames.map((f) => parseFloat(f.clipPath.split(" ")[2]));
  return `inset(-48px -48px ${a + (b - a) * progress}px)`;
};
globalThis.getComputedStyle = (el) => ({
  display: el.display || (el.painted === false ? "none" : "block"),
  backgroundImage: "none", backgroundColor: "transparent", boxShadow: "none",
  borderBottomWidth: el.line || "0px", position: "static", overflowX: "visible", overflowY: "visible",
  translate: el.translate || "none",
  clipPath: shownCut(el),
  getPropertyValue: (k) => ({ "--motion-panel": "220ms", "--ease-out": "ease-out", "--ease-in": "ease-in" })[k] || "",
});
const realStyle = globalThis.getComputedStyle;
const last = (el) => el.runs.at(-1);
// The two ends of the visible way; the third frame only rests at the goal.
const way = (el) => last(el).frames.slice(0, 2);
const cut = (el) => way(el).map((f) => f.clipPath.split(" ")[2]);
const move = (el) => way(el).map((f) => f.translate);
const curve = (el) => [Math.round(last(el).options.duration * last(el).frames[1].offset), last(el).frames[0].easing];

{
  const el = panel({ hidden: true });
  let arrived = 0;
  unroll(el, true).then(() => { arrived++; });
  check("open: the class goes at once", el.classList.contains("hidden"), false);
  await tick();
  check("open: unrolls from nothing", cut(el), ["100px", "0px"]);
  check("open: what follows glides down", move(el.below), ["0px -108px", "0px 0px"]);
  check("open: a plain move, which needs no main thread", last(el.below).options.composite, undefined);
  check("open: panel duration and curve", curve(el), [220, "ease-out"]);
  check("open: rests at the goal before it ends", [last(el).options.duration > 220 + 40, last(el).frames[2].clipPath], [true, last(el).frames[1].clipPath]);
  check("open: no size is animated", all.flatMap((r) => r.frames.flatMap(Object.keys)).filter((k) => !["clipPath", "translate", "easing", "offset"].includes(k)), []);
  finish();
  await tick();
  check("open: nothing is left", [el.inline, running().length, arrived], [{}, 0, 1]);

  unroll(el, false);
  check("close: the class is set at once", el.classList.contains("hidden"), true);
  await tick();
  check("close: stays painted and out of reach", [el.inline.display, el.inert, el.classList.contains("unrolling")], ["block", true, true]);
  check("close: rolls up", cut(el), ["0px", "100px"]);
  check("close: what follows glides up", move(el.below), ["0px 0px", "0px -108px"]);
  check("close: leaving curve", curve(el), [220, "ease-in"]);
  finish();

  let first = 0;
  let second = 0;
  unroll(el, true);
  await tick();
  finish();
  unroll(el, false).then(() => { first++; });
  await tick();
  progress = 0.4;
  const closing = last(el);
  unroll(el, true).then(() => { second++; });
  await tick();
  check("interrupted: the old run is cancelled", closing.playState, "idle");
  check("interrupted: carries on from the shown height", cut(el), ["40px", "0px"]);
  check("interrupted: the follower too", move(el.below), ["0px -43.2px", "0px 0px"]);
  check("interrupted: in reach again", [el.inline.display, !!el.inert], [undefined, false]);
  progress = 0;
  finish();
  await tick();
  check("interrupted: only the last call arrives", [first, second], [0, 1]);
  unroll(el, false);
  await tick();
  finish();
  check("closed: gone", [el.painted, el.inline], [false, {}]);
}

{
  const el = panel({ hidden: true });
  unroll(el, true);
  await tick();
  el.natural = 180;
  progress = 0.5;
  const before = el.runs.length;
  mutate(el);
  await tick();
  check("late content: a new run from the shown picture", [el.runs.length - before, cut(el)], [1, ["50px", "0px"]]);
  progress = 0;
  mutate(el);
  await tick();
  check("late content: an unchanged size starts nothing", el.runs.length - before, 1);
  finish();
  check("late content: nothing keeps watching", [el.inline, MutationObserver.live.size], [{}, 0]);
}

{
  const el = panel({ hidden: true });
  el.below.translate = "0px 4px";
  unroll(el, true);
  await tick();
  check("a part with a translate of its own: on top of it", last(el.below).options.composite, "add");
  finish();
}

// A text field above the fold that gives up 80px for it and takes them back when it closes.
{
  const el = panel({ hidden: true });
  const box = el.parentElement;
  const field = node();
  const frame = node();
  Object.assign(field, { children: [frame], parentElement: box, previousElementSibling: null, lastElementChild: frame });
  Object.assign(frame, { parentElement: field, line: "1px" });
  field.insertBefore = field.appendChild;
  box.children.unshift(field);
  el.previousElementSibling = field;
  const own = () => (el.classList.contains("hidden") ? 120 : 40);
  field.getBoundingClientRect = () => ({ x: 0, y: 0, width: 200, height: parseFloat(field.inline.height) || own() });
  frame.getBoundingClientRect = field.getBoundingClientRect;
  const room = () => field.getBoundingClientRect().height + (parseFloat(field.inline["margin-bottom"]) || 0);

  unroll(el, true, [field]);
  await tick();
  check("giving field, open: held at its old height in its new place", [field.inline.height, frame.inline.height, room()], ["120px", "120px", 40]);
  check("giving field, open: its lower edge moves up", cut(field), ["0px", "80px"]);
  check("giving field, open: on the curve of the fold", curve(field), curve(el));
  progress = 0.5;
  unroll(el, false, [field]);
  await tick();
  check("giving field, turned back: from the edge shown", cut(field), ["40px", "0px"]);
  progress = 0;
  finish();
  check("giving field: nothing is left", [field.inline, frame.inline], [{}, {}]);
}

// The arrow of the heading, set turning by the same press.
{
  const el = panel({ hidden: true });
  const arrow = (currentTime, duration = 220) => ({
    transitionProperty: "transform", currentTime, playState: "running",
    effect: {
      getKeyframes: () => [{ transform: "none" }, { transform: "rotate(180deg)" }],
      getTiming: () => ({ duration, easing: "ease-out" }),
      setKeyframes(frames) { this.frames = frames; },
      updateTiming(timing) { this.timing = timing; },
    },
    pause() { this.playState = "paused"; },
    play() { this.playState = "running"; this.plays = (this.plays || 0) + 1; },
  });
  const [fresh, turning, slow] = [arrow(0), arrow(90), arrow(0, 900)];
  el.parentElement.getAnimations = () => [fresh, turning, slow];
  unroll(el, true);
  await tick();
  check("arrow: rests with the run", [fresh.effect.timing.duration, fresh.effect.frames.length], [last(el).options.duration, 3]);
  check("arrow: one on its way or slower than the run is left alone", [turning.effect.timing, slow.effect.timing], [undefined, undefined]);
  finish();
  finish();
  check("arrow: never held back past the run, never turned twice", [fresh.playState, fresh.plays], ["running", 1]);
}

for (const [label, keeps, held] of [["kept by the stylesheet", 200, undefined], ["taken away", 0, "200px"]]) {
  const el = panel({ keeps });
  el.natural = 200;
  let calls = 0;
  unrollBox(el, () => { calls++; el.natural = 40; });
  check(`shrinking box, content ${label}: changed once`, calls, 1);
  await tick();
  check(`shrinking box, content ${label}: marked and held`, [el.classList.contains("unrolling"), el.inline["min-height"]], [true, held]);
  check(`shrinking box, content ${label}: rolls up`, cut(el), ["0px", "160px"]);
  check(`shrinking box, content ${label}: what follows glides up`, move(el.below), ["0px 0px", "0px -160px"]);
  finish();
  check(`shrinking box, content ${label}: released`, [el.classList.contains("unrolling"), el.inline, calls], [false, {}, 1]);
}

for (const [label, set, reset] of [
  ["reduced motion", () => { reduced = true; }, () => { reduced = false; }],
  ["hidden window", () => { document.hidden = true; }, () => { document.hidden = false; }],
  ["animations off", () => document.body.classList.add("noflag-animations"), () => document.body.classList.remove("noflag-animations")],
]) {
  const el = panel({ hidden: true });
  set();
  unroll(el, true);
  unroll(el, false);
  unrollBox(el, () => {});
  await tick();
  check(`unroll, ${label}: instant`, [el.runs.length, el.classList.contains("hidden"), el.inline], [0, true, {}]);
  reset();
}

// ---- swapIcon ----

{
  const { swapIcon } = await import(pathToFileURL(path.join(root, "motion.js")).href);
  const node = () => {
    const el = element();
    el.insertBefore = function (child) { child.parent = this; this.children.unshift(child); };
    return el;
  };
  globalThis.document.createElement = node;
  const bubble = node();
  swapIcon(bubble, "check");
  check("bubble: the check leads", [bubble.children[0].className, bubble.classList.contains("swapped")], ["swap-check", false]);

  const timers = new Map();
  let next = 0;
  const realSet = globalThis.setTimeout;
  const realClear = globalThis.clearTimeout;
  globalThis.setTimeout = (run, ms) => { timers.set(++next, { run, ms }); return next; };
  globalThis.clearTimeout = (id) => timers.delete(id);
  const row = node();
  const icon = node();
  Object.assign(icon, { offsetLeft: 10, offsetTop: 6, offsetWidth: 30, offsetHeight: 30, parentElement: row });
  swapIcon(icon, "check", 900);
  check("icon: covered in place", [row.children[0].style.left, row.children[0].style.top], ["25px", "21px"]);
  check("icon: hidden, box kept", [icon.classList.contains("swapped"), row.classList.contains("swap-host")], [true, true]);
  swapIcon(icon, "check", 500);
  check("icon: a second copy restarts", [row.children.length, [...timers.values()].map((t) => t.ms)], [1, [500]]);
  [...timers.values()][0].run();
  check("icon: comes back", [row.children.length, icon.classList.contains("swapped"), row.classList.contains("swap-host")], [0, false, false]);
  icon.offsetWidth = 0;
  swapIcon(icon, "check", 900);
  swapIcon(null, "check", 900);
  check("unshown or missing icon: nothing", [row.children.length, icon.classList.contains("swapped")], [0, false]);
  globalThis.setTimeout = realSet;
  globalThis.clearTimeout = realClear;
}

// ---- flipRows ----

{
  const { flipRows } = await import(pathToFileURL(path.join(root, "motion.js")).href);
  Object.assign(globalThis, { innerWidth: 800, innerHeight: 600 });
  globalThis.getComputedStyle = () => ({
    getPropertyValue: (k) => ({ "--motion-panel": "220ms", "--ease-move": "ease-in-out" })[k] || "",
  });
  // A column of 40px rows in a box 200px tall: five of them are on screen.
  function list(keys) {
    const box = { rows: [] };
    const row = (key) => ({
      dataset: { flip: key }, runs: [],
      getBoundingClientRect() {
        const run = this.runs.at(-1);
        const off = run?.playState === "running" ? parseFloat(run.frames[0].translate.split(" ")[1]) * (1 - progress) : 0;
        const top = box.rows.indexOf(this) * 40 + off;
        return { left: 0, top, right: 100, bottom: top + 40, width: 100, height: 40 };
      },
      animate(frames, options) {
        const run = { frames, options, playState: "running", cancel() { this.playState = "idle"; } };
        this.runs.push(run);
        return run;
      },
    });
    const all = new Map(keys.map((k) => [k, row(k)]));
    box.getBoundingClientRect = () => ({ left: 0, top: 0, right: 100, bottom: 200 });
    box.querySelectorAll = () => box.rows;
    box.show = (order) => { box.rows = order.map((k) => all.get(k)); };
    box.row = (k) => all.get(k);
    box.show(keys);
    return box;
  }
  const from = (row) => row.runs.map((r) => r.frames[0].translate);

  const box = list(["a", "b", "c"]);
  check("move: the result comes back", flipRows(box, () => { box.show(["b", "a", "c"]); return 7; }), 7);
  check("move: rows start at their old place", [from(box.row("a")), from(box.row("b")), from(box.row("c"))], [["0px -40px"], ["0px 40px"], []]);
  const run = box.row("a").runs[0];
  check("move: token, curve, added to the own offset", [run.options.duration, run.options.easing, run.options.composite], [220, "ease-in-out", "add"]);

  progress = 0.5;
  flipRows(box, () => box.show(["a", "b", "c"]));
  check("interrupted: the old run is cancelled", run.playState, "idle");
  check("interrupted: carries on from where the row is", from(box.row("a"))[1], "0px 20px");

  const short = list(["a", "b", "c"]);
  flipRows(short, () => short.show(["b", "c"]));
  check("removal: the rows below move up", [from(short.row("b")), from(short.row("c"))], [["0px 40px"], ["0px 40px"]]);

  const long = list(["a", "b", "c", "d", "e", "f", "g"]);
  flipRows(long, () => long.show(["g", "a", "b", "c", "d", "e", "f"]));
  check("off screen before: appears in place", from(long.row("g")), []);
  check("off screen after: not animated", from(long.row("e")), []);

  globalThis.innerHeight = 4000;
  for (const [count, runs] of [[60, 60], [61, 0]]) {
    const keys = Array.from({ length: count + 1 }, (_, i) => `r${i}`);
    const many = list(keys);
    many.getBoundingClientRect = () => ({ left: 0, top: 0, right: 100, bottom: 4000 });
    flipRows(many, () => many.show(keys.slice(1)));
    check(`${count} moved rows`, many.rows.reduce((n, r) => n + r.runs.length, 0), runs);
  }
  globalThis.innerHeight = 600;

  const dropped = list(["a", "b"]);
  flipRows(dropped, () => dropped.show(["b", "a"]), "a");
  check("the dropped row lands at once", [from(dropped.row("a")), from(dropped.row("b"))], [[], ["0px 40px"]]);

  const carried = list(["a", "b"]);
  flipRows(carried, () => carried.show(["b", "a"]), "a", { x: 30, y: 60 });
  const [lifted, flight] = carried.row("a").runs;
  check("the carried row sets off where it was held", [flight.frames[0].translate, flight.options.duration], ["30px 20px", 220]);
  check("the carried row passes above the others", [lifted.frames.map((f) => f.zIndex), carried.row("b").runs.length], [[5, 5], 1]);

  const later = list(["a", "b"]);
  const pending = flipRows(later, () => Promise.resolve().then(() => { later.show(["b", "a"]); return "done"; }));
  check("async change: nothing before it happened", from(later.row("a")), []);
  check("async change: result and glide", [await pending, from(later.row("a"))], ["done", ["0px -40px"]]);

  const field = { matches: (sel) => sel.includes("-q") };
  for (const type of ["input", "keydown"]) {
    const typed = list(["a", "b"]);
    heard[type]({ target: field });
    flipRows(typed, () => typed.show(["b", "a"]));
    check(`typing (${type}): instant`, from(typed.row("a")), []);
  }
  heard.pointerdown({ target: field });
  const pressed = list(["a", "b"]);
  flipRows(pressed, () => pressed.show(["b", "a"]));
  check("a press after typing glides again", from(pressed.row("a")), ["0px -40px"]);

  for (const [label, set, reset] of [
    ["reduced motion", () => { reduced = true; }, () => { reduced = false; }],
    ["hidden window", () => { document.hidden = true; }, () => { document.hidden = false; }],
    ["animations off", () => document.body.classList.add("noflag-animations"), () => document.body.classList.remove("noflag-animations")],
  ]) {
    const still = list(["a", "b"]);
    set();
    flipRows(still, () => still.show(["b", "a"]));
    check(`flip, ${label}: instant`, [still.rows[0].dataset.flip, from(still.row("a"))], ["b", []]);
    reset();
  }
  check("flip without a list still runs the change", flipRows(null, () => 1), 1);
}

// ---- fadeSince ----

{
  const { fadeSince } = await import(pathToFileURL(path.join(root, "motion.js")).href);
  globalThis.getComputedStyle = () => ({
    getPropertyValue: (k) => ({ "--motion-panel": "220ms", "--ease-out": "ease-out" })[k] || "",
  });
  const fresh = element();
  fadeSince(fresh, performance.now() - 100, { opacity: 0 }, { opacity: 1 });
  check("fade: a redrawn element carries on", [fresh.runs.length, fresh.runs[0]?.currentTime >= 100], [1, true]);
  const late = element();
  fadeSince(late, performance.now() - 500, { opacity: 0 }, { opacity: 1 });
  reduced = true;
  fadeSince(late, performance.now(), { opacity: 0 }, { opacity: 1 });
  reduced = false;
  check("fade: nothing once it is over or motion is off", late.runs.length, 0);
}

// ---- enter, and a panel inside something hidden ----

{
  const { enter, unroll } = await import(pathToFileURL(path.join(root, "motion.js")).href);
  globalThis.getComputedStyle = () => ({
    display: "block",
    getPropertyValue: (k) => ({ "--motion-panel": "220ms", "--ease-out": "ease-out" })[k] || "",
  });
  const fresh = element();
  enter(fresh);
  check("enter: slides down and fades in", fresh.runs[0]?.frames, [{ opacity: 0, translate: "0 -8px" }, { opacity: 1, translate: "0 0" }]);
  const still = element();
  reduced = true;
  enter(still);
  reduced = false;
  check("enter: instant with reduced motion", still.runs.length, 0);
  const inside = element();
  inside.parentElement = { closest: (sel) => (sel === ".hidden" ? {} : null) };
  inside.classList.toggle = (name, on) => { if (on) inside.classList.add(name); else inside.classList.remove(name); };
  unroll(inside, false);
  check("unroll inside something hidden: set at once, no run", [inside.classList.contains("hidden"), inside.runs.length], [true, 0]);
}

// ---- shake, popIcon, setFill, drawChart ----

{
  const { drawChart, popIcon, setFill, shake } = await import(pathToFileURL(path.join(root, "motion.js")).href);
  globalThis.getComputedStyle = () => ({
    getPropertyValue: (k) => ({ "--motion-fast": "150ms", "--motion-panel": "220ms" })[k] || "",
  });
  const field = element();
  shake(field);
  shake(field);
  check("shake: a second refusal does not restart a running shake", field.runs.length, 1);
  check("shake: ends where the field stands", [field.runs[0].frames[0], field.runs[0].frames.at(-1)], [{ translate: "0" }, { translate: "0" }]);
  const cols = [element(), element()];
  const bars = [element()];
  drawChart(cols, bars);
  check("chart: columns follow each other, bars run at once",
    [cols[0].runs[0].options.delay, cols[1].runs[0].options.delay > 0, bars[0].runs[0].options.delay], [0, true, undefined]);
  const still = [element(), element(), element()];
  reduced = true;
  shake(still[0]);
  popIcon(still[1]);
  drawChart([still[2]], [still[2]]);
  reduced = false;
  check("shake, pop and chart: nothing with reduced motion", still.map((el) => el.runs.length), [0, 0, 0]);
  const fill = element();
  setFill(fill, 42);
  check("fill: shifted by what is missing", fill.style.transform, "translateX(-58%)");
}

// ---- revealPassword ----

{
  const { revealPassword } = await import(pathToFileURL(path.join(root, "motion.js")).href);
  globalThis.getComputedStyle = () => ({
    borderColor: "red",
    getPropertyValue: (k) => ({ "--motion-panel": "20ms" })[k] || "",
  });
  const input = (value) => {
    const covers = [];
    const el = {
      ...element(), value, type: "password", offsetWidth: 100, offsetHeight: 30, offsetLeft: 0, offsetTop: 0, covers,
      cloneNode: () => Object.assign(element(), { type: el.type, removeAttribute() {}, remove() { covers.splice(covers.indexOf(this), 1); } }),
      after: (c) => covers.push(c),
    };
    return el;
  };
  const field = input("abc");
  const empty = input("");
  revealPassword([field, empty], true);
  check("password: shown at once under a cover in the old look", [field.type, field.covers.map((c) => c.type), empty.type, empty.covers.length], ["text", ["password"], "text", 0]);
  check("password: the cover is cut away to the right", field.covers[0].runs[0].frames, [{ clipPath: "inset(0 0 0 0%)" }, { clipPath: "inset(0 0 0 100%)" }]);
  progress = 0.25;
  revealPassword([field, empty], false);
  check("password: a second press turns around where the edge stands",
    [field.type, field.covers.length, field.covers[0].type, field.covers[0].runs[0].frames],
    ["password", 1, "text", [{ clipPath: "inset(0 75% 0 0)" }, { clipPath: "inset(0 100% 0 0)" }]]);
  await new Promise((done) => setTimeout(done, 60));
  check("password: the cover is gone afterwards", field.covers.length, 0);
  reduced = true;
  revealPassword([field], true);
  reduced = false;
  check("password: instant with reduced motion", [field.type, field.covers.length], ["text", 0]);
}

// ---- holdPlace and keepHeight ----

{
  const { dropPlace, holdPlace, keepHeight } = await import(pathToFileURL(path.join(root, "motion.js")).href);
  globalThis.getComputedStyle = (el) => ({ overflowY: el.scrolls ? "auto" : "visible" });
  const doc = globalThis.document;
  const create = doc.createElement;
  doc.createElement = () => element();
  const box = Object.assign(element(), { scrolls: true, scrollTop: 300, clientHeight: 400, heard: new Set() });
  box.addEventListener = (_, fn) => box.heard.add(fn);
  box.removeEventListener = (_, fn) => box.heard.delete(fn);
  const list = Object.assign(element(), { parentElement: box });
  const heading = Object.assign(element(), { parentElement: list });
  holdPlace(heading);
  const mark = box.children[0];
  check("hold: the mark sits at the lower edge of the view", mark?.style.top, "699px");
  box.scrollTop = 100;
  box.heard.forEach((fn) => fn());
  check("hold: it follows the reader", mark?.style.top, "499px");
  holdPlace(heading);
  check("hold: one mark per box", [box.children.length, box.heard.size], [1, 1]);
  mark.isConnected = false;
  box.heard.forEach((fn) => fn());
  check("hold: a redrawn box stops listening", box.heard.size, 0);
  holdPlace(element());
  let dropped = 0;
  dropPlace({ querySelector: (sel) => (sel === ":scope > .scroll-hold" ? { remove: () => { dropped += 1; } } : null) });
  dropPlace(null);
  check("hold: a page change drops the mark", dropped, 1);
  doc.createElement = create;

  let resized;
  const before = globalThis.ResizeObserver;
  globalThis.ResizeObserver = class { constructor(fn) { resized = fn; } observe() {} };
  const dialog = element();
  keepHeight(dialog, "90vh");
  check("height: never lower while open, forgotten once closed", [500, 320, 560, 0, 300].map((height) => {
    dialog.offsetHeight = height;
    resized();
    return dialog.style.minHeight;
  }), ["min(500px, 90vh)", "min(500px, 90vh)", "min(560px, 90vh)", "", "min(300px, 90vh)"]);
  dialog.offsetWidth = 900;
  dialog.offsetHeight = 200;
  resized();
  check("height: a new width starts over", dialog.style.minHeight, "min(200px, 90vh)");
  globalThis.ResizeObserver = before;
}

// A page or tab change measures and moves the same box, so a fold on the way is done first.
{
  globalThis.getComputedStyle = realStyle;
  progress = 0;
  finish();
  const { pushContent, pushPages } = await import(pathToFileURL(path.join(root, "scenes.js")).href);
  const frame = node();
  for (const [label, change] of [
    ["tab change", () => pushContent({ parentElement: frame }, 0, () => {})],
    ["page change", () => pushPages(frame, node(), node(), 0, () => {})],
  ]) {
    const el = panel();
    unroll(el, false);
    await tick();
    const run = last(el);
    change();
    check(`${label}: a fold on the way is finished`, [run.playState, el.inline.display], ["idle", undefined]);
  }
}

if (problems.length) {
  console.error(problems.join("\n"));
  process.exit(1);
}
console.log("motion: clean");
