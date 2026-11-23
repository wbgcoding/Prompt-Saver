// Image-arrival repaint of the grid (ui/tiles.js scheduleImagePaint), real extracted source:
// a burst of arrivals is coalesced into few paints, a paint looks prompts up by id (no scan per
// waiting element) and the grid is refitted only when a tile itself was replaced, not for
// library or copy-history rows.
// Run:  node tests/ui/tile_image_paint_check.js      Exit: 0 = clean, 1 = problems.
const fs = require("fs");
const path = require("path");
const vm = require("vm");

const src = fs.readFileSync(path.join(__dirname, "..", "..", "ui", "tiles.js"), "utf8").replace(/\r\n/g, "\n");

function extract(name) {
  const at = src.indexOf("export function " + name + "(");
  if (at < 0) throw new Error("function " + name + " not found in ui/tiles.js");
  const end = src.indexOf("\n}\n", at);
  return src.slice(at, end + 3).replace("export function", "function");
}

const problems = [];
function check(label, ok, detail) {
  if (!ok) problems.push(label + (detail === undefined ? "" : ": " + detail));
}
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
// A gap of about `ms` that keeps the event loop turning (a plain setTimeout of 2 ms lasts ~15 ms
// on Windows, which would stretch 20 calls over several coalescing windows).
async function gap(ms) {
  const end = performance.now() + ms;
  while (performance.now() < end) await new Promise((r) => setImmediate(r));
}

// `timers` = null: real timers. An array: setTimeout only records the callback (for timing one paint).
function makeSandbox(waiting, promptCount, timers) {
  const prompts = [];
  for (let i = 0; i < promptCount; i++) prompts.push({ id: "p" + i });
  const rows = [];
  for (let i = 0; i < waiting; i++) {
    const el = {
      dataset: { imgWait: "p" + i },
      classList: { contains: () => false },
      closest: () => null,
      replaceWith(n) { el.replaced = n; },
    };
    rows.push(el);
  }
  const state = { fits: 0, paints: 0, rows };
  const sb = {
    prompts, drag: null, IMG_WAIT: "imgWait",
    imageOf: () => "x", thumbEl: () => ({}), buildTile: () => ({}),
    libThumbCache: new Map(), journalThumbCache: new Map(),
    fitAllTiles() { state.fits++; },
    document: { querySelectorAll() { state.paints++; return rows; } },
    setTimeout: timers ? (fn) => { timers.push(fn); return 0; } : setTimeout,
  };
  const ctx = vm.createContext(sb);
  // Module-level state of tiles.js that sits outside the extracted function.
  const m = /const IMAGE_PAINT_MS = \d+;/.exec(src);
  const prefix = "let imagePaintQueued = false;\n" + (m ? m[0] : "const IMAGE_PAINT_MS = 40;") + "\n";
  vm.runInContext(prefix + extract("scheduleImagePaint") + "\nthis.scheduleImagePaint = scheduleImagePaint;", ctx);
  return { ctx, state };
}

(async () => {
  try {
    // Rows only: 20 arrivals 2 ms apart (inside one window), then settle.
    {
      const { ctx, state } = makeSandbox(300, 1500, null);
      for (let i = 0; i < 20; i++) { ctx.scheduleImagePaint(); await gap(2); }
      await sleep(100);
      check("rows only: fitAllTiles never runs", state.fits === 0, "ran " + state.fits + " times");
      check("a burst inside one window paints at most twice", state.paints >= 1 && state.paints <= 2, "painted " + state.paints + " times");
      check("every waiting row got its replacement", state.rows.every((r) => r.replaced), "some rows were not replaced");
    }
    // A tile is replaced: the refit happens once.
    {
      const { ctx, state } = makeSandbox(3, 10, null);
      state.rows[0].classList = { contains: (c) => c === "tile" };
      ctx.scheduleImagePaint();
      await sleep(100);
      check("a replaced tile triggers one refit", state.fits === 1, "ran " + state.fits + " times");
    }
    // Perf note: one paint with 300 waiting elements and 1,500 prompts.
    {
      const timers = [];
      const { ctx } = makeSandbox(300, 1500, timers);
      ctx.scheduleImagePaint();
      const t0 = performance.now();
      timers[0]();
      console.log("info: one paint, 300 waiting x 1500 prompts: " + (performance.now() - t0).toFixed(2) + " ms");
    }
  } catch (e) {
    problems.push(String(e && e.stack || e));
  }
  if (problems.length) {
    console.error(problems.join("\n"));
    process.exit(1);
  }
  console.log("tile_image_paint_check: ok");
})();
