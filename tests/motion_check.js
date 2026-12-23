// The parts of ui/motion.js that need no browser: duration tokens, the gliding marker's
// interruption, reduced motion, a hidden window and a missing element.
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

const { motionOn, durationMs, between, glide } = await import(pathToFileURL(path.join(root, "motion.js")).href);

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

if (problems.length) {
  console.error(problems.join("\n"));
  process.exit(1);
}
console.log("motion: clean");
