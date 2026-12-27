// The editor sends data for each live operation and leaves undo history in the editor.
const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const vm = require("node:vm");

const src = fs.readFileSync(path.join(__dirname, "../ui/videoGraph.js"), "utf8")
  .replace(/^import .*$/gm, "").replace(/^export /gm, "");
const rect = { x: 10, y: 12, w: 100, h: 80 };
const range = { startMs: 200, endMs: 3000 };
const timing = { ...range, z: 2 };
const events = [{ vk: 87, t_ms: 300, down: true }];
const sys = { mute: false, vol: 120 };
const mic = { mute: true, vol: 25 };
const sb = vm.createContext({ clipAtOutMs: (op) => op.atMs, VE: {
  ops: [],
  dur: 5000, w: 1280, h: 720, fps: 29.97,
  hasSys: true, hasMic: true, audio: { sys, mic },
  keySidecar: { hold_ms: 300, events, gaps: [{ start_ms: 0, end_ms: 100 }] },
  ovFontDefault: "consola",
} });
vm.runInContext(src, sb, { filename: "videoGraph.js" });

const data = [
  { type: "trim", ...range },
  { type: "cut", ...range },
  { type: "clip", path: "C:/media/clip.mp4", position: "cut", durationMs: 1000, atMs: 350, missing: false, hasAudio: true, rotQuarters: 1 },
  { type: "speed", rate: 0.75, pitch: false },
  { type: "crop", rect },
  { type: "scale", w: 2560, h: 1440 },
  { type: "fade", inMs: 120, outMs: 500 },
  { type: "image", ...timing, rect, path: "C:/media/image.png", opacity: 45, rotQuarters: 3, animated: true },
  { type: "video", ...timing, rect, path: "C:/media/video.mp4", opacity: 62, volume: 155, loop: true,
    videoDurationMs: 1000, missing: false, hasAudio: true, rotQuarters: 3 },
  { type: "frame", ...timing, rect, color: "#120034", thickness: 5, opacity: 80, style: "double" },
  { type: "text", ...timing, x: 10, y: 12, fontPx: 18, font: "arial", color: "#ffffff",
    text: "It's 100%: literal", back: "outline", outlinePx: 4 },
  { type: "pixelate", ...timing, rect, blockPx: 12, shape: "round" },
  { type: "spotlight", ...timing, rect, dim: 0.6, shape: "ellipse" },
  { type: "keys", ...timing, rect, preset: "custom", color: "#ffffff", activeColor: "#000000", opacity: 90, keys: [87] },
];
sb.VE.ops = data.map(({ type, ...fields }, index) => ({
  ...fields,
  ...(index < 7 ? { tool: type } : { tool: "overlay", kind: type, id: "overlay" }),
  _prev: { tool: "trim", startMs: 0, endMs: 500 },
  _prevLocked: true,
  _floorBefore: 1,
}));
sb.VE.ops.splice(3, 0, { tool: "removal", removed: [{ op: sb.VE.ops[0], at: 0 }] });
const read = (expression) => JSON.parse(vm.runInContext("JSON.stringify(" + expression + ")", sb));
assert.deepEqual(read("exportOperations()"), data);
const source = { durationMs: 5000, width: 1280, height: 720, fps: 29.97, sys, mic };
assert.deepEqual(read("exportGraphSource(exportOperations())"), {
  ...source, keysFont: "consola", keyChars: {}, keySidecar: { hold_ms: 300, events },
});
sb.VE.ops.pop();
sb.VE.hasMic = false;
assert.deepEqual(read("exportGraphSource(exportOperations())"), { durationMs: 5000, width: 1280, height: 720, fps: 29.97, sys });
sb.VE.probe = { sar: [4, 3] };
assert.deepEqual(read("exportGraphSource(exportOperations())").sar, [4, 3]);
console.log("video_graph_check: operation and source payloads match");
