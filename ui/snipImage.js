// Pure image helpers of the screenshot editor (no backend access): the header form of the text
// parameters, the off-thread png encode and the data URL a few consumers still want.

// A header value must be plain ASCII; the backend decodes the percent escapes back to text.
// An empty or missing value is left out.
export function imageHeaders(fields = {}) {
  const headers = {};
  for (const [key, value] of Object.entries(fields)) {
    if (value === undefined || value === null || value === "") continue;
    headers["x-" + key.replace(/[A-Z]/g, (c) => "-" + c.toLowerCase())] = encodeURIComponent(String(value));
  }
  return headers;
}

// The browser's own canvas.toBlob keeps the main thread busy for the first part of a large image
// (about 120 ms for a 4K screenshot), which is a visible stall. Here a bitmap snapshot of the
// canvas is taken at once (so the image is fixed as of this call) and encoded in a worker;
// where that is not available the plain toBlob is the fallback.
let encoderPool = null; // { worker, pending: Map<id, { res, rej }>, next }

function encoderFailed(pool, err) {
  if (encoderPool === pool) encoderPool = null;
  pool.worker.terminate();
  for (const { rej } of pool.pending.values()) rej(err);
  pool.pending.clear();
}

function encoder() {
  if (encoderPool) return encoderPool;
  const pool = { worker: new Worker(new URL("./snipEncodeWorker.js", import.meta.url)), pending: new Map(), next: 1 };
  pool.worker.onmessage = (e) => {
    const job = pool.pending.get(e.data.id);
    if (!job) return;
    pool.pending.delete(e.data.id);
    if (e.data.blob) job.res(e.data.blob); else job.rej(new Error(e.data.error || "encode failed"));
    if (!pool.pending.size) { if (encoderPool === pool) encoderPool = null; pool.worker.terminate(); }
  };
  pool.worker.onerror = (e) => encoderFailed(pool, new Error(e.message || "encoder failed"));
  encoderPool = pool;
  return pool;
}

function encodeInWorker(bitmap) {
  const pool = encoder();
  return new Promise((res, rej) => {
    const id = pool.next++;
    pool.pending.set(id, { res, rej });
    pool.worker.postMessage({ id, bitmap }); // an ImageBitmap is shared, not copied
  });
}

// The browser's own toBlob on a canvas, or on a copy of a bitmap.
function encodeWithToBlob(canvas) {
  return new Promise((res, rej) => canvas.toBlob((b) => (b ? res(b) : rej(new Error("encode failed"))), "image/png"));
}

function bitmapToCanvas(bitmap) {
  const out = document.createElement("canvas");
  out.width = bitmap.width;
  out.height = bitmap.height;
  out.getContext("2d").drawImage(bitmap, 0, 0);
  return out;
}

export function canvasToPngBlob(canvas) {
  if (typeof createImageBitmap !== "function" || typeof Worker !== "function" || typeof OffscreenCanvas !== "function") {
    return encodeWithToBlob(canvas);
  }
  return createImageBitmap(canvas).then((bitmap) =>
    encodeInWorker(bitmap)
      .catch(() => encodeWithToBlob(bitmapToCanvas(bitmap)))
      .finally(() => bitmap.close()));
}

// For the few consumers that still want a data URL (the image of a prompt, text recognition).
export function blobToDataUrl(blob) {
  return new Promise((res, rej) => {
    const r = new FileReader();
    r.onload = () => res(r.result);
    r.onerror = () => rej(r.error);
    r.readAsDataURL(blob);
  });
}
