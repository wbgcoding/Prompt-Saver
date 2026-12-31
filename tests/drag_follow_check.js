// The picture of a dragged tile (ui/dragFollow.js), real module import with a small stand-in page:
// it stays nearer to a fast pointer than the last known point, never runs past it, and rests
// exactly on it.
// Run:  node tests/drag_follow_check.js      Exit: 0 = clean, 1 = problems.
const path = require("path");
const { pathToFileURL } = require("url");
const finished = require("./finish_guard.js")();

const problems = [];
const check = (ok, what) => { if (!ok) problems.push(what); };

// The pointer's way sampled every "step" ms from "from" to "to".
const way = (at, from, to, step = 8) => {
  const out = [];
  for (let t = from; t <= to; t += step) out.push({ x: at(t), y: 0, t });
  return out;
};

(async () => {
  const { leadOf, followPointer } = await import(pathToFileURL(path.join(__dirname, "..", "ui", "dragFollow.js")).href);

  // 1. Steady and fast (1 px per ms): 16 px ahead, so 34 ms of delay read like 18.
  const steady = leadOf(way((t) => t, 0, 48));
  check(Math.abs(steady.x - 16) < 0.01 && steady.y === 0, `steady way: lead ${JSON.stringify(steady)}, expected 16/0`);
  check(Math.abs(leadOf(way((t) => -t, 0, 48)).x + 16) < 0.01, "to the left the lead points left");
  // Reported only once a frame, or late after a stall, the speed is known all the same.
  check(Math.abs(leadOf(way((t) => t, 0, 50, 16.7)).x - 16) < 0.01, "one report a frame gets the full lead");
  check(Math.abs(leadOf([{ x: 0, y: 0, t: 0 }, { x: 40, y: 0, t: 40 }]).x - 16) < 0.01, "a late report gets the full lead");
  // 2. A careful aim has none, a throw is capped.
  check(leadOf(way((t) => t * 0.1, 0, 48)).x === 0, "a slow pointer gets no lead");
  check(Math.abs(leadOf(way((t) => t * 10, 0, 48)).x - 40) < 0.01, "the lead ends at 40 px");
  // 3. Braking counts with the lower speed, turning round and standing still with none.
  const brake = leadOf(way((t) => (t <= 32 ? t : 32 + (t - 32) * 0.4), 0, 48)).x;
  check(brake > 0 && brake < 6.5, `a braking pointer: lead ${brake}, expected below 6.5`);
  check(leadOf(way((t) => (t <= 32 ? t : 64 - t), 0, 48)).x === 0, "a pointer turning round gets no lead");
  check(leadOf(way((t) => Math.min(t, 24), 0, 48)).x === 0, "a pointer at rest gets no lead");
  check(leadOf([]).x === 0 && leadOf([{ x: 5, y: 5, t: 1 }]).x === 0, "one point has no speed");
  check(leadOf([{ x: 0, y: 0, t: 1 }, { x: 9, y: 9, t: 1 }]).x === 0, "two points of one moment have no speed");

  // 4. The picture itself.
  let now = 0;
  let queued = null;
  Object.defineProperty(globalThis, "performance", { value: { now: () => now }, configurable: true });
  globalThis.requestAnimationFrame = (fn) => { queued = fn; return 1; };
  globalThis.cancelAnimationFrame = () => { queued = null; };
  const video = { attrs: ["autoplay", "src"], removeAttribute(n) { this.attrs = this.attrs.filter((a) => a !== n); } };
  const names = new Set(["tile", "dragging"]);
  const copy = {
    style: {}, removed: false,
    classList: { add: (c) => names.add(c), remove: (c) => names.delete(c) },
    querySelectorAll: () => [video], remove() { this.removed = true; },
  };
  globalThis.document = { body: { appendChild() {} } };
  const tile = { getBoundingClientRect: () => ({ left: 100, top: 50, width: 80, height: 40 }), cloneNode: () => copy };
  const ghost = followPointer(tile, 130, 60);
  check(names.has("drag-ghost") && !names.has("dragging") && copy.style.width === "80px" && copy.style.height === "40px", "the copy has the look and size of the tile");
  check(video.attrs.length === 0, "a copied video does not play");
  const move = (x, t, coalesced) => { now = t; ghost.move({ clientX: x, clientY: 60, timeStamp: t, getCoalescedEvents: () => coalesced || [] }); };
  move(130, 1000);
  check(ghost.at.x === 100 && ghost.at.y === 50 && !queued, "the first move holds the tile at the pressed point");
  for (let t = 1008; t <= 1048; t += 8) move(130 + (t - 1000), t);
  check(Math.abs(ghost.at.x - 164) < 0.01, `in flight the picture is 16 px ahead, got ${ghost.at.x - 148}`);
  check(copy.style.transform === `translate(${ghost.at.x}px, 50px)`, "the shown place is the reported one");
  // No further move: it falls back onto the pointer and the frames end.
  let frames = 0;
  while (queued && frames < 50) { const fn = queued; queued = null; now += 16; frames++; fn(); }
  check(ghost.at.x === 148 && !queued && frames < 12, `at rest: ${ghost.at.x} after ${frames} frames, expected 148 within 12`);
  // Slowing down in flight ends the frames as well: without a lead there is nothing to settle.
  for (let t = 1500; t <= 1548; t += 8) move(148 + (t - 1500), t);
  check(!!queued, "a lead asks for a frame to settle in");
  for (let t = 1556; t <= 1620; t += 8) move(196, t);
  const last = queued; queued = null; last();
  check(!queued, "without a lead no further frame is asked for");
  // The steps inside one move count too: a single event with its steps knows its speed.
  move(248, 2048, [0, 16, 32, 48].map((d) => ({ clientX: 200 + d, clientY: 60, timeStamp: 2000 + d })));
  check(Math.abs(ghost.at.x - (248 - 30 + 16)) < 0.01, `steps inside one move give the speed, got ${ghost.at.x}`);
  // A press beside the tile (it was still gliding) keeps the pointer on the picture.
  const beside = followPointer(tile, 400, 60);
  now = 3000;
  beside.move({ clientX: 400, clientY: 60, timeStamp: 3000 });
  check(beside.at.x === 320, "the pointer stays on the picture");
  ghost.remove();
  check(copy.removed && !queued, "an ended drag leaves neither picture nor frame");

  for (const p of problems) console.log("PROBLEM: " + p);
  console.log(problems.length ? `${problems.length} problem(s)` : "drag follow: ok");
  finished();
  process.exit(problems.length ? 1 : 0);
})();
