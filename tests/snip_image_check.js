// The screenshot editor's image helpers (ui/snipImage.js): the header form of the text parameters
// and the png encode, which goes through a worker when the browser has one and through the plain
// canvas.toBlob otherwise. Fake browser objects stand in for the canvas, the bitmap and the worker.
const path = require("path");
const { pathToFileURL } = require("url");

let failed = 0;
function check(name, got, want) {
  const a = JSON.stringify(got), b = JSON.stringify(want);
  if (a !== b) { failed++; console.error(`FAIL: ${name}\n  got  ${a}\n  want ${b}`); }
}

const log = [];
function fakeDocument() {
  return {
    createElement: () => {
      const c = {
        width: 0, height: 0,
        getContext: () => ({ drawImage: (...a) => log.push(["draw", a[0].tag, ...a.slice(1)]) }),
        toBlob: (cb) => { log.push(["toBlob", c.width, c.height]); setTimeout(() => cb({ size: 3, via: "toBlob" }), 1); },
      };
      return c;
    },
  };
}

// One worker at a time; `mode` decides what it answers.
let mode = "ok";
const workers = [];
class FakeWorker {
  constructor(url) {
    this.url = String(url);
    this.terminated = false;
    workers.push(this);
  }
  postMessage(msg) {
    log.push(["worker", msg.id, msg.bitmap.tag]);
    if (mode === "ok") setTimeout(() => this.onmessage({ data: { id: msg.id, blob: { size: 9, via: "worker" } } }), 1);
    else if (mode === "error-reply") setTimeout(() => this.onmessage({ data: { id: msg.id, error: "no encoder" } }), 1);
    else if (mode === "crash") setTimeout(() => this.onerror({ message: "script blocked" }), 1);
  }
  terminate() { this.terminated = true; }
}

const finished = require("./finish_guard.js")();
(async () => {
  // The module has no package type: the warning about reading it as an ES module is noise here.
  process.emitWarning = () => {};
  const mod = await import(pathToFileURL(path.join(__dirname, "..", "ui", "snipImage.js")).href);

  // Headers: kebab-case names, percent-encoded values, empty ones left out.
  check("headers", mod.imageHeaders({ format: "jpg", stem: "Caf\u00e9 1", replaceTarget: "C:\\a b\\c.png", empty: "", none: null, nothing: undefined }),
    { "x-format": "jpg", "x-stem": "Caf%C3%A9%201", "x-replace-target": "C%3A%5Ca%20b%5Cc.png" });
  check("headers: no fields", mod.imageHeaders(), {});
  check("headers: a number", mod.imageHeaders({ quality: 80 }), { "x-quality": "80" });

  globalThis.document = fakeDocument();
  const canvas = { tag: "canvas" };

  // No bitmap support: the canvas goes through toBlob.
  {
    log.length = 0;
    const toBlobCanvas = { tag: "canvas", toBlob: (cb) => { log.push(["toBlob"]); setTimeout(() => cb({ size: 3, via: "toBlob" }), 1); } };
    check("fallback: result", (await mod.canvasToPngBlob(toBlobCanvas)).via, "toBlob");
    check("fallback: no worker was started", workers.length, 0);
  }

  // With bitmap + worker support: the snapshot is taken at the call, the worker answers.
  globalThis.Worker = FakeWorker;
  globalThis.OffscreenCanvas = class {};
  let bitmapCalls = 0, closed = 0;
  globalThis.createImageBitmap = (c) => { bitmapCalls++; return Promise.resolve({ tag: "bitmap", width: 30, height: 20, source: c, close() { closed++; } }); };
  {
    log.length = 0;
    const p = mod.canvasToPngBlob(canvas);
    check("worker: the snapshot is requested synchronously", bitmapCalls, 1);
    const blob = await p;
    check("worker: result", blob.via, "worker");
    check("worker: the bitmap went to the worker", log.find((e) => e[0] === "worker")[2], "bitmap");
    check("worker: the bitmap is closed afterwards", closed, 1);
    check("worker: file next to the module", /snipEncodeWorker\.js$/.test(workers[0].url), true);
    check("worker: ended when idle", workers[0].terminated, true);
  }
  // Two exports at once share one worker and each get their own answer.
  {
    const before = workers.length;
    const [a, b] = await Promise.all([mod.canvasToPngBlob(canvas), mod.canvasToPngBlob(canvas)]);
    check("two at once: one worker", workers.length - before, 1);
    check("two at once: both answered", [a.via, b.via], ["worker", "worker"]);
  }
  // A worker that answers with an error or crashes: the bitmap still reaches the file through toBlob.
  for (const m of ["error-reply", "crash"]) {
    mode = m;
    log.length = 0;
    const blob = await mod.canvasToPngBlob(canvas);
    check(`${m}: falls back to toBlob`, blob.via, "toBlob");
    check(`${m}: the fallback copy is as large as the bitmap`, log.find((e) => e[0] === "toBlob").slice(1), [30, 20]);
    check(`${m}: the fallback draws the bitmap`, log.find((e) => e[0] === "draw")[1], "bitmap");
    check(`${m}: the worker was ended`, workers[workers.length - 1].terminated, true);
    mode = "ok";
    check(`${m}: the next export uses a new worker`, (await mod.canvasToPngBlob(canvas)).via, "worker");
  }
  // A canvas the browser cannot snapshot is an error, not a silent empty file.
  {
    globalThis.createImageBitmap = () => Promise.reject(new Error("snapshot failed"));
    let err = null;
    try { await mod.canvasToPngBlob(canvas); } catch (e) { err = e.message; }
    check("a refused snapshot rejects", err, "snapshot failed");
  }
  // toBlob giving nothing rejects too.
  {
    delete globalThis.createImageBitmap;
    let err = null;
    try { await mod.canvasToPngBlob({ toBlob: (cb) => cb(null) }); } catch (e) { err = e.message; }
    check("an empty encode rejects", err, "encode failed");
  }

  finished();
  if (failed) { console.error(`${failed} check(s) failed`); process.exit(1); }
  console.log("snip_image_check: ok");
})();
