// The parts of ui/motion.js that need no browser: duration tokens, the gliding marker's and the
// unrolling panels' interruption, late content, reduced motion, a hidden window a missing
// element and the copy check.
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

globalThis.document = { hidden: false, body: element(), createElement: element };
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

// A panel 100px tall inside a flex column with an 8px gap.
function panel({ hidden = false } = {}) {
  const el = element();
  const inline = {};
  el.style = {
    setProperty: (k, v) => { inline[k] = v; },
    removeProperty: (k) => { delete inline[k]; },
    getPropertyValue: (k) => inline[k] || "",
    getPropertyPriority: () => "",
  };
  el.inline = inline;
  el.natural = 100;
  el.parentElement = { display: "flex", flexDirection: "column", rowGap: "8px" };
  el.classList.toggle = (c, on = !el.classList.contains(c)) => (on ? el.classList.add(c) : el.classList.remove(c));
  if (hidden) el.classList.add("hidden");
  const painted = () => !el.classList.contains("hidden") || !!inline.display;
  Object.defineProperties(el, {
    offsetHeight: {
      get() {
        const run = el.runs.at(-1);
        if (run?.playState !== "running") return painted() ? el.natural : 0;
        const [a, b] = run.frames.map((f) => parseFloat(f.height));
        return a + (b - a) * progress;
      },
    },
    scrollHeight: { get: () => el.natural },
    painted: { get: painted },
  });
  return el;
}
const zero = { paddingTop: "0px", paddingBottom: "0px", marginTop: "0px", marginBottom: "0px", borderTopWidth: "0px", borderBottomWidth: "0px" };
globalThis.getComputedStyle = (el) => ({
  ...zero,
  display: el.display || (el.painted ? "block" : "none"),
  flexDirection: el.flexDirection,
  rowGap: el.rowGap,
  overflowY: "visible",
  getPropertyValue: (k) => ({ "--motion-panel": "220ms", "--ease-out": "ease-out", "--ease-in": "ease-in" })[k] || "",
});
const heights = (run) => run.frames.map((f) => f.height);
const last = (el) => el.runs.at(-1);

{
  const el = panel({ hidden: true });
  unroll(el, true);
  check("open: the class goes at once", el.classList.contains("hidden"), false);
  check("open: unrolls from nothing", heights(last(el)), ["0px", "100px"]);
  check("open: the gap grows in with it", last(el).frames.map((f) => f.marginTop), ["-8px", "0px"]);
  check("open: panel duration and curve", [last(el).options.duration, last(el).options.easing], [220, "ease-out"]);
  check("open: nothing keeps the height after the run", last(el).options.fill, undefined);
  check("open: clipped while it runs", el.inline.overflow, "clip");
  last(el).onfinish();
  check("open: no inline style is left", el.inline, {});

  unroll(el, false);
  check("close: the class is set at once", el.classList.contains("hidden"), true);
  check("close: stays painted and out of reach", [el.inline.display, el.inert], ["block", true]);
  check("close: rolls up", heights(last(el)), ["100px", "0px"]);
  check("close: leaving curve", last(el).options.easing, "ease-in");

  progress = 0.4;
  const closing = last(el);
  unroll(el, true);
  check("interrupted: the old run is cancelled", closing.playState, "idle");
  check("interrupted: carries on from the current height", heights(last(el)), ["60px", "100px"]);
  check("interrupted: in reach again", [el.inline.display, !!el.inert], [undefined, false]);
  unroll(el, false);
  check("interrupted: and back", heights(last(el)), ["76px", "0px"]);
  last(el).onfinish();
  check("closed: gone", [el.painted, el.inline], [false, {}]);
}

{
  const el = panel({ hidden: true });
  unroll(el, true);
  el.natural = 180;
  progress = 0.5;
  const before = el.runs.length;
  mutate(el);
  check("late content: the run is retargeted", [el.runs.length - before, heights(last(el))[1]], [1, "180px"]);
  mutate(el);
  check("late content: an unchanged size starts nothing", el.runs.length - before, 1);
  last(el).onfinish();
  check("late content: auto height afterwards", [el.inline, MutationObserver.live.size], [{}, 0]);
}

{
  const el = panel();
  el.natural = 200;
  unrollBox(el, () => { el.natural = 40; });
  check("shrinking box: keeps its content painted", el.classList.contains("unrolling"), true);
  progress = 0;
  last(el).onfinish();
  check("shrinking box: marker removed", el.classList.contains("unrolling"), false);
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

if (problems.length) {
  console.error(problems.join("\n"));
  process.exit(1);
}
console.log("motion: clean");
