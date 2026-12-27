// Encodes a screenshot bitmap to png off the main thread. The page sends { id, bitmap } (an
// ImageBitmap is shared with the worker, not copied; the page keeps its handle) and gets { id, blob } or { id, error } back.
self.onmessage = async (e) => {
  const { id, bitmap } = e.data;
  try {
    const canvas = new OffscreenCanvas(bitmap.width, bitmap.height);
    canvas.getContext("bitmaprenderer").transferFromImageBitmap(bitmap);
    self.postMessage({ id, blob: await canvas.convertToBlob({ type: "image/png" }) });
  } catch (err) {
    self.postMessage({ id, error: String((err && err.message) || err) });
  }
};
