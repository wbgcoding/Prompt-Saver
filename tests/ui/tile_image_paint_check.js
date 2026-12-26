// Image-arrival repaint of the grid (ui/tiles.js scheduleImagePaint), real extracted source:
// a burst of arrivals is coalesced into few paints, a paint looks prompts up by id (no scan per
// waiting element) and the grid is refitted (and the keyboard ring redrawn) only when a tile
// itself was replaced, not for library or copy-history rows.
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
// A virtual clock instead of real timers: the arrivals are spaced on it, so a loaded machine that
// stalls this process cannot stretch a burst across several coalescing windows. Timers fire in
// due order while the clock advances.
function makeClock() {
  const clock = {
    now: 0,
    queue: [],
    setTimeout(fn, ms) { clock.queue.push({ at: clock.now + (ms || 0), fn }); return clock.queue.length; },
    advance(ms) {
      const target = clock.now + ms;
      for (;;) {
        const due = clock.queue.filter((t) => t.at <= target).sort((x, y) => x.at - y.at)[0];
        if (!due) break;
        clock.queue.splice(clock.queue.indexOf(due), 1);
        clock.now = due.at;
        due.fn();
      }
      clock.now = target;
    },
  };
  return clock;
}

// The sandbox runs on a virtual clock: `clock.advance(ms)` moves time and fires due timers.
function makeSandbox(waiting, promptCount) {
  const clock = makeClock();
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
  const state = { fits: 0, paints: 0, redraws: 0, rows };
  const sb = {
    prompts, drag: null, IMG_WAIT: "imgWait",
    imageOf: () => "x", thumbEl: () => ({}), buildTile: () => ({}),
    libThumbCache: new Map(), journalThumbCache: new Map(),
    fitAllTiles() { state.fits++; },
    redrawKbFocus() { state.redraws++; },
    document: { querySelectorAll() { state.paints++; return rows; } },
    setTimeout: clock.setTimeout,
  };
  const ctx = vm.createContext(sb);
  // Module-level state of tiles.js that sits outside the extracted function.
  const m = /const IMAGE_PAINT_MS = \d+;/.exec(src);
  const prefix = "let imagePaintQueued = false;\n" + (m ? m[0] : "const IMAGE_PAINT_MS = 40;") + "\n";
  vm.runInContext(prefix + extract("scheduleImagePaint") + "\nthis.scheduleImagePaint = scheduleImagePaint;", ctx);
  return { ctx, state, clock };
}

const finished = require("../finish_guard.js")();
(async () => {
  try {
    // Rows only: 20 arrivals 2 ms apart (inside one window), then settle.
    {
      const { ctx, state, clock } = makeSandbox(300, 1500);
      for (let i = 0; i < 20; i++) { ctx.scheduleImagePaint(); clock.advance(2); }
      clock.advance(100);
      check("rows only: fitAllTiles never runs", state.fits === 0, "ran " + state.fits + " times");
      check("a burst inside one window paints at most twice", state.paints >= 1 && state.paints <= 2, "painted " + state.paints + " times");
      check("every waiting row got its replacement", state.rows.every((r) => r.replaced), "some rows were not replaced");
    }
    // A tile is replaced: the refit happens once.
    {
      const { ctx, state, clock } = makeSandbox(3, 10);
      state.rows[0].classList = { contains: (c) => c === "tile" };
      ctx.scheduleImagePaint();
      clock.advance(100);
      check("a replaced tile triggers one refit", state.fits === 1, "ran " + state.fits + " times");
      check("a replaced tile gets the keyboard ring back", state.redraws === 1, "ran " + state.redraws + " times");
    }
    // A folder on the grid and the open folder get their pictures too, and nothing is refitted.
    {
      const { ctx, state, clock } = makeSandbox(2, 5);
      state.rows[0].classList = { contains: (c) => c === "folder-card" };
      state.rows[1].classList = { contains: (c) => c === "folder-member-tile" };
      const shown = [];
      ctx.folderMiniCard = (p) => ({ card: p.id });
      ctx.showMemberImage = (el, p, src) => { shown.push([el === state.rows[1], p.id, src].join()); };
      ctx.scheduleImagePaint();
      clock.advance(100);
      check("a folder card is rebuilt with its picture", state.rows[0].replaced?.card === "p0");
      check("a member of the open folder gets its picture in place", shown.join(";") === "true,p1,x" && !state.rows[1].replaced, shown.join(";"));
      check("folder pictures do not refit the grid", state.fits === 0);
    }
    // The preview card of a member whose picture is still loading waits for it; the others do not.
    {
      const folders = fs.readFileSync(path.join(__dirname, "..", "..", "ui", "gridFolders.js"), "utf8").replace(/\r\n/g, "\n");
      const at = folders.indexOf("function folderMiniCard(p) {");
      const make = () => ({ dataset: {}, style: { setProperty() {} }, classList: { add() {} }, appendChild() {} });
      const ctx = vm.createContext({
        document: { createElement: make }, imageOf: (p) => p.data || "", hasImage: (p) => !!p.has_image,
        readableInk: () => "", inkShadow: () => "", IMG_WAIT: "imgWait",
      });
      vm.runInContext(folders.slice(at, folders.indexOf("\n}\n", at) + 2), ctx);
      const waits = [{ id: "a", has_image: true }, { id: "b", has_image: true, data: "x" }, { id: "c" },
        { id: "d", has_image: true, locked: true }, { id: "e", has_image: true, color: "#123456" }]
        .map((p) => ctx.folderMiniCard(p).dataset.imgWait || "-").join();
      check("only a card without its loading picture waits", waits === "a,-,-,-,-", waits);
    }
    // Lookup by id: one paint reads each prompt id a few times, a scan per waiting element reads
    // tens of thousands. Counted, not timed, so a loaded machine cannot change the verdict.
    {
      const { ctx, state, clock } = makeSandbox(300, 1500);
      let reads = 0;
      for (const p of ctx.prompts) {
        const id = p.id;
        Object.defineProperty(p, "id", { get() { reads++; return id; } });
      }
      ctx.scheduleImagePaint();
      clock.advance(100);
      const limit = 5 * (ctx.prompts.length + state.rows.length);
      check("the paint replaced every waiting row", state.rows.every((r) => r.replaced), "some rows were not replaced");
      check("a paint looks prompts up by id", reads <= limit, reads + " id reads, at most " + limit);
    }
  } catch (e) {
    problems.push(String(e && e.stack || e));
  }
  finished();
  if (problems.length) {
    console.error(problems.join("\n"));
    process.exit(1);
  }
  console.log("tile_image_paint_check: ok");
})();
