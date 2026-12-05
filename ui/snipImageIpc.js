// The screenshot editor's image crosses IPC as raw bytes: the PNG goes in the request body, the
// small text parameters in request headers. No base64 string is built, copied or parsed on
// either side, which is what froze the window for the length of a large export.
import { invoke } from "./core.js";
import { imageHeaders } from "./snipImage.js";

// Sends `blob` as the raw body of `cmd`; `fields` become `x-<kebab-name>` headers.
export async function invokeImage(cmd, blob, fields = {}) {
  const bytes = new Uint8Array(await blob.arrayBuffer());
  return invoke(cmd, bytes, { headers: imageHeaders(fields) });
}
