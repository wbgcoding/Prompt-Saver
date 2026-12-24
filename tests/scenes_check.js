// The parts of ui/scenes.js and ui/dropFolder.js that need no browser: the start rise, the box a
// dialog grows out of, the theme fade with its fallbacks, and the folder's opening.
import path from "node:path";
import { pathToFileURL, fileURLToPath } from "node:url";

const root = path.join(path.dirname(fileURLToPath(import.meta.url)), "..", "ui");

let reduced = false;
const classList = () => {
  const set = new Set();
  return { add: (c) => set.add(c), remove: (c) => set.delete(c), contains: (c) => set.has(c) };
};
globalThis.document = {
  hidden: false, body: { classList: classList() },
  documentElement: { classList: classList(), style: { viewTransitionName: "" }, offsetWidth: 0 },
  addEventListener() {},
};
globalThis.matchMedia = (q) => ({ matches: q.includes("reduced-motion") && reduced });
globalThis.getComputedStyle = () => ({ getPropertyValue: (k) => ({ "--motion-panel": "220ms", "--ease-out": "ease-out" })[k] || "" });

const load = (name) => import(pathToFileURL(path.join(root, name)).href);
const { crossfade, fadePending, overlay, prepareRise, riseDelay, settleFade } = await load("scenes.js");
const { openness } = await load("dropFolder.js");

const problems = [];
const check = (label, actual, expected) => {
  const a = JSON.stringify(actual);
  const e = JSON.stringify(expected);
  if (a !== e) problems.push(`${label}: got ${a}, want ${e}`);
};
const settled = () => new Promise((r) => setTimeout(r, 0));

check("rise: a few tiles follow each other by one step", [0, 1, 2].map((i) => riseDelay(i, 3)), [0, 40, 80]);
check("rise: many tiles share the same spread", [riseDelay(0, 101), riseDelay(100, 101)], [0, 300]);
check("rise: one tile does not wait", riseDelay(0, 1), 0);

check("overlay: moves and scales onto the other box",
  overlay({ left: 10, top: 20, width: 50, height: 25 }, { left: 110, top: 70, width: 200, height: 100 }),
  "translate(-100px, -50px) scale(0.25, 0.25)");

check("folder: open near, shut far, half between", [0, 40, 150, 260, 900].map(openness), [1, 1, 0.5, 0, 0]);

// The rise holds the tiles until it is let go, and leaves a big grid or a motionless one alone.
{
  const grid = (n) => {
    const tiles = Array.from({ length: n }, () => ({
      did: [],
      animate(frames, options) {
        this.options = options;
        return { pause: () => this.did.push("pause"), play: () => this.did.push("play"), cancel: () => this.did.push("cancel") };
      },
    }));
    return { tiles, querySelectorAll: () => tiles };
  };
  const few = grid(3);
  const go = prepareRise(few);
  check("rise: held until the window shows", few.tiles.map((x) => x.did), [["pause"], ["pause"], ["pause"]]);
  go();
  check("rise: then every tile runs", few.tiles.map((x) => x.did.at(-1)), ["play", "play", "play"]);
  check("rise: hidden before its turn", few.tiles[2].options.fill, "backwards");
  const dropped = grid(2);
  prepareRise(dropped)(false);
  check("rise: called off shows the tiles", dropped.tiles.map((x) => x.did.at(-1)), ["cancel", "cancel"]);
  const still = (label, n = 3) => {
    const g = grid(n);
    prepareRise(g)();
    check(label, g.tiles.every((x) => !x.did.length), true);
  };
  still("rise: a very large grid is there at once", 151);
  reduced = true;
  still("rise: reduced motion");
  reduced = false;
  document.body.classList.add("noflag-animations");
  still("rise: animations switched off");
  document.body.classList.remove("noflag-animations");
}

// The theme fade: the change is always made, once, and in order.
{
  const html = document.documentElement;
  const log = [];
  crossfade(() => log.push("plain"));
  check("fade: without support the change is made at once", [log.splice(0), fadePending()], [["plain"], false]);

  const runs = [];
  document.startViewTransition = (update) => {
    const run = { update };
    run.ready = new Promise((ok, no) => { run.skip = no; });
    run.finished = new Promise((ok) => { run.finish = ok; });
    runs.push(run);
    return run;
  };
  crossfade(() => log.push(html.classList.contains("motion-off") ? "calm" : "restless"));
  check("fade: waits for the picture of the old look", [log.length, fadePending()], [0, true]);
  runs[0].update();
  check("fade: the page itself does not ease its colours", log.splice(0), ["calm"]);
  check("fade: the page is live again at once", [html.style.viewTransitionName, html.classList.contains("motion-off"), fadePending()], ["none", false, false]);
  runs[0].skip(new Error("skipped"));
  runs[0].finish();
  await settled();
  check("fade: leaves nothing behind", html.style.viewTransitionName, "");

  crossfade(() => log.push("a"));
  crossfade(() => log.push("b"));
  check("fade: a second switch makes the first one now", log.splice(0), ["a"]);
  runs[1].update();
  check("fade: a cut fade changes nothing twice", [log.splice(0), html.style.viewTransitionName], [[], ""]);
  runs[2].update();
  runs[1].finish();
  await settled();
  check("fade: the end of a cut fade leaves the running one alone", [log.splice(0), html.style.viewTransitionName], [["b"], "none"]);
  runs[2].finish();
  await settled();

  crossfade(() => log.push("late"));
  settleFade();
  runs[3].update();
  check("fade: a settled change is made once", log.splice(0), ["late"]);

  for (const [label, on, off] of [
    ["reduced motion", () => { reduced = true; }, () => { reduced = false; }],
    ["a hidden window", () => { document.hidden = true; }, () => { document.hidden = false; }],
  ]) {
    on();
    crossfade(() => log.push("now"));
    off();
    check(`fade: ${label} changes at once`, [log.splice(0), runs.length], [["now"], 4]);
  }
}

if (problems.length) {
  console.error(problems.join("\n"));
  process.exit(1);
}
console.log("scenes: clean");
