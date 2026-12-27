// Library thumbnails and media metadata: type labels, thumbnail sources, duration badges, the measure-in-background queue.
import { IMG_WAIT, LANG, PDF_EXT, convertFileSrc, errToast, flag, invoke, libraryEl, prompts, t, toast } from "./core.js";
import { fmtBytes, requestFfmpegDownload } from "./floatShared.js";
import { hasImage, imageOf } from "./tiles.js";
import { mediaKind } from "./media.js";
import { openLightbox } from "./windowChrome.js";
import { _activeVidObs } from "./libraryKernel.js";

// ---- Prompt library (all prompts, click to edit) ----
// Classify a prompt for the library type filter and thumbnails.
export function promptType(p) {
  if (PDF_EXT.test(p.file_path)) return "pdf";
  const kind = p.file_path ? mediaKind(p.file_path) : p.icon_path ? mediaKind(p.icon_path) : "";
  if (kind === "video") return "video";
  if (kind === "image" || kind === "gif") return "image";
  if (p.copy_image && hasImage(p)) return "image";
  if (p.file_path) return "file";
  return "text";
}

// Library display name: falls back to a type label so saved images, screenshots and files
// are never shown blank.
export const LIB_TYPE_LABEL = { image: "filterImage", video: "filterVideo", pdf: "filterPdf", file: "filterFile" };
export function libLabel(p) {
  if (p.name) return p.name;
  const key = LIB_TYPE_LABEL[promptType(p)];
  return key ? t(key) : p.text;
}

// Best preview source for a prompt's library thumbnail; "" = no image.
export function thumbSrc(p) {
  const stored = imageOf(p);
  if (stored) return stored;
  // A stored image outranks any path preview: while it loads, show nothing rather than briefly
  // swapping in the attachment's own thumbnail.
  if (hasImage(p)) return "";
  const path = mediaKind(p.file_path) === "image" || mediaKind(p.file_path) === "gif"
    ? p.file_path
    : mediaKind(p.icon_path) === "image" || mediaKind(p.icon_path) === "gif"
      ? p.icon_path
      : "";
  return path ? convertFileSrc(path) : "";
}

export function videoSrc(p) {
  if (mediaKind(p.file_path) === "video") return p.file_path;
  if (mediaKind(p.icon_path) === "video") return p.icon_path;
  return "";
}

// Only videos scrolled into view play, which keeps a long list cheap. Library and journal
// each get their own observer so one panel never pauses the other's mounted video thumbnails.
export function makeVideoObserver() {
  return new IntersectionObserver((entries) => {
    for (const e of entries) {
      if (e.isIntersecting) e.target.play().catch(() => {});
      else e.target.pause();
    }
  }, { threshold: 0.1 });
}

export function thumbDot(p) {
  const dot = document.createElement("span");
  dot.className = "dot";
  if (p.color) dot.style.setProperty("--dot-color", p.color);
  return dot;
}

// Shared row preview for library and journal: a looping muted inline video for video
// prompts, an image for image/gif/stored-image prompts, else a color dot. `cache` reuses the
// element across re-renders of the same panel so the same base64 blob is not re-decoded on
// every keystroke. A prompt listed on several rows gets one element per row (`nth`), since
// appending an element moves it.
export function thumbEl(p, cache, nth = 0) {
  if (p.locked || !flag("imagePreview")) return thumbDot(p);
  const vsrc = flag("libraryVideoPreview") ? videoSrc(p) : "";
  const src = vsrc ? "" : thumbSrc(p);
  const key = vsrc ? `v:${vsrc}` : src ? `i:${src}` : "";
  if (!key) {
    const dot = thumbDot(p);
    // A stored image still on its way: the dot stands in and swaps itself out.
    if (!vsrc && hasImage(p)) dot.dataset[IMG_WAIT] = p.id;
    return dot;
  }
  let cached = cache.get(p.id);
  if (!cached || cached.key !== key) {
    cached = { key, els: [] };
    cache.set(p.id, cached);
  }
  const hit = cached.els[nth];
  if (hit) {
    // Each render builds a fresh IntersectionObserver (disconnecting the old one), so a cache hit
    // must re-observe with the current one or a surviving video stops following scroll.
    if (vsrc && _activeVidObs) _activeVidObs.observe(hit);
    return hit;
  }
  let el;
  if (vsrc) {
    el = document.createElement("video");
    el.className = "lib-thumb";
    el.muted = true;
    el.loop = true;
    el.playsInline = true;
    el.preload = "metadata";
    el.draggable = false;
    el.src = convertFileSrc(vsrc);
    if (_activeVidObs) _activeVidObs.observe(el);
    el.addEventListener("click", (e) => { e.stopPropagation(); openLightbox(el.src, true); });
  } else {
    el = document.createElement("img");
    el.className = "lib-thumb";
    el.src = src;
    el.draggable = false;
    el.addEventListener("click", (e) => { e.stopPropagation(); openLightbox(el.src, false); });
  }
  cached.els[nth] = el;
  return el;
}

// ---- Media metadata: duration badge + resolution/size tooltip ----
// Library and copy history only; buildTile (the main grid) never wraps its thumbnail with
// this and never reads the media_* fields.

export const mediaDurationLabel = (ms) => {
  const s = Math.round(ms / 1000);
  const m = Math.floor(s / 60);
  return `${m}:${String(s % 60).padStart(2, "0")}`;
};

// Wraps a thumbnail with its duration badge when the entry carries a measured video length,
// otherwise returns it unchanged, so a caller can always write
// `row.append(mediaThumb(p, thumbEl(p, cache)), body)`.
export function mediaThumb(p, thumb) {
  if (!flag("mediaMeta") || !p.media_duration_ms) return thumb;
  const wrap = document.createElement("span");
  wrap.className = "lib-thumb-wrap";
  const badge = document.createElement("span");
  badge.className = "lib-thumb-duration";
  badge.textContent = mediaDurationLabel(p.media_duration_ms);
  wrap.append(thumb, badge);
  return wrap;
}

// Resolution and file size line for the tooltip. "" = nothing to add: a value that could not
// be measured shows nothing, never a placeholder.
export function mediaTipLine(p) {
  if (!flag("mediaMeta")) return "";
  const parts = [];
  if (p.media_width && p.media_height) parts.push(`${p.media_width}×${p.media_height}`);
  if (p.media_size_bytes) parts.push(fmtBytes(p.media_size_bytes, LANG));
  return parts.join(" · ");
}

// The one-time catch-up for a row never measured, or whose first measurement failed: at most
// once per id per session, fire-and-forget, and the panel re-renders only once it comes back
// with something to show.
export const mediaMetaBackfilled = new Set();
// One pending repaint per render function: a library full of unmeasured rows answers N
// times, and each answer would otherwise rebuild the whole list.
const backfillRepaint = new Map();
function scheduleBackfillRepaint(rerender) {
  clearTimeout(backfillRepaint.get(rerender));
  backfillRepaint.set(rerender, setTimeout(() => {
    backfillRepaint.delete(rerender);
    // A closed panel repaints on its next open anyway.
    if (!libraryEl.classList.contains("hidden")) rerender();
  }, 120));
}
// Measured a few at a time, so a library of unmeasured media does not fire one backend call per
// row at once; each batch repaints once when it is done.
const BACKFILL_BATCH = 3;
const BACKFILL_VIDEO_EXT = /\.(mp4|m4v|mov|webm|ogv|ogg|ogm|avi|mkv|gif|webp|apng)$/i;
const backfillQueue = [];
let backfillBusy = false;
let backfillOfferedFfmpeg = false;
async function measureOne({ p, rerender }) {
  try {
    const updated = await invoke("backfill_media_meta", { id: p.id });
    if (!updated) return null;
    const idx = prompts.findIndex((x) => x.id === p.id);
    if (idx === -1) return null;
    // Into the same object: the open list holds it too, and a star set meanwhile must stay.
    Object.assign(prompts[idx], updated);
    return rerender;
  } catch (err) {
    if (String(err) === "ffmpeg-missing" && !backfillOfferedFfmpeg) {
      backfillOfferedFfmpeg = true;
      toast(t("recFfmpegMissingHint"), {
        label: t("ffmpegDownloadAction"),
        onClick: async () => {
          if (!await requestFfmpegDownload(t, errToast)) return;
          toast(t("ffmpegDownloadDone"));
          mediaMetaBackfilled.clear();
          scheduleBackfillRepaint(rerender);
        },
      });
    }
    return null;
  }
}
async function drainBackfill() {
  if (backfillBusy) return;
  backfillBusy = true;
  try {
    while (backfillQueue.length) {
      const done = await Promise.all(backfillQueue.splice(0, BACKFILL_BATCH).map(measureOne));
      for (const rerender of new Set(done.filter(Boolean))) scheduleBackfillRepaint(rerender);
    }
  } finally {
    backfillBusy = false;
  }
}
export function maybeBackfillMediaMeta(p, rerender) {
  // Checked before the id is noted, so switching the details on measures at once.
  if (!flag("mediaMeta") || mediaMetaBackfilled.has(p.id)) return;
  if (p.media_duration_ms || p.media_width) return;
  const path = p.file_path || p.icon_path;
  if (!path || (p.media_size_bytes && !BACKFILL_VIDEO_EXT.test(path))) return;
  mediaMetaBackfilled.add(p.id);
  backfillQueue.push({ p, rerender });
  drainBackfill();
}
