// Video editor (ui/video*.js): the frame counter names the frame on screen, a waveform answer
// that arrives after a newer request is dropped, and a refused play() leaves the button on "Play".
// Runs the functions cut out of the real files.
// Run:  node tests/video_late_answers_check.js      Exit: 0 = clean, 1 = problems.
const vm = require("vm");
const { videoWindowSource } = require("./ui_sources.js");

const finished = require("./finish_guard.js")();
const src = videoWindowSource().replace(/\r\n/g, "\n");

function block(marker) {
  const start = src.indexOf(marker);
  if (start === -1) throw new Error(`could not find in the video editor: ${marker}`);
  let depth = 0;
  for (let i = src.indexOf("{", start); i < src.length; i++) {
    if (src[i] === "{") depth++;
    else if (src[i] === "}" && --depth === 0) return src.slice(start, i + 1);
  }
  throw new Error(`unbalanced braces: ${marker}`);
}

const problems = [];
const expect = (label, got, want) => {
  if (got !== want) problems.push(`${label}: got ${JSON.stringify(got)}, want ${JSON.stringify(want)}`);
};
const settle = () => new Promise((r) => setImmediate(r));

function frameCounter() {
  const box = { VE: { fps: 30, dur: 1000 }, Math };
  vm.createContext(box);
  vm.runInContext(block("function frameOf(ms) {"), box);
  expect("late in the first frame", box.frameOf(20), 0);
  expect("on the second frame's edge", box.frameOf(1000 / 30), 1);
  expect("at the end it stays on the last frame", box.frameOf(1000), 29);
  box.VE.fps = 30000 / 1001;
  box.VE.dur = 10010;
  expect("an edge of a broken frame rate", box.frameOf(100 * (1001 / 30)), 100);
  box.VE.dur = 0;
  expect("nothing loaded", box.frameOf(0), 0);
}

async function waveform() {
  const asked = [];
  let width = 100;
  const box = {
    VE: { ffmpeg: true, src: "a.mp4", loadGen: 1, peaks: [null, null] }, WAVE_BUCKET_MAX: 4000, Math,
    clamp: (v, lo, hi) => Math.min(hi, Math.max(lo, v)), trackWidth: () => width,
    drawWave() {}, noteFfmpeg() {},
    invoke: (cmd, args) => new Promise((resolve) => asked.push(() => resolve([args.buckets]))),
  };
  vm.createContext(box);
  vm.runInContext((src.match(/^const waveAsked = .*;$/m)?.[0] || "") + "\n" + block("async function loadWave(track) {"), box);
  box.loadWave(0);
  width = 200;
  box.loadWave(0);
  asked[1]();
  await settle();
  asked[0]();
  await settle();
  expect("the older answer arrives last", box.VE.peaks[0]?.buckets, 200);
  width = 400;
  box.loadWave(0);
  width = 200;
  box.loadWave(0);
  asked[2]();
  await settle();
  expect("zoomed back before the answer", box.VE.peaks[0]?.buckets, 200);
}

async function refusedPlay() {
  let label = "";
  let name = "NotSupportedError";
  const videoEl = {
    paused: true,
    play() { this.paused = false; return Promise.reject(Object.assign(new Error("refused"), { name })); },
    pause() { this.paused = true; },
  };
  const box = {
    videoEl, VE: { playhead: 0 }, keptSegments: () => [{ a: 0, b: 1000 }], seek() {},
    updatePlayButton: () => { label = videoEl.paused ? "Play" : "Pause"; },
  };
  vm.createContext(box);
  vm.runInContext(block("function togglePlay() {"), box);
  box.togglePlay();
  await settle();
  expect("label after a refused play", label, "Play");
  // An interrupted play() is followed by a newer one, which must keep running.
  name = "AbortError";
  box.togglePlay();
  await settle();
  expect("an interrupted play is not stopped", videoEl.paused, false);
}

(async () => {
  for (const part of [frameCounter, waveform, refusedPlay]) {
    try { await part(); } catch (err) { problems.push(`${part.name}: ${err.message}`); }
  }
  finished();
  if (problems.length) {
    console.error("video_late_answers_check: FAILED\n  " + problems.join("\n  "));
    process.exit(1);
  }
  console.log("video_late_answers_check: ok");
})();
