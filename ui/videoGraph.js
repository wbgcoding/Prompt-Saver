// Video editor: export options, operation payload and shared preview measurements.
import { $, clamp, EXPORT_KBPS, VE } from "./videoCore.js";
import { opOf, opsOf } from "./videoOps.js";
import { clipAtOutMs, outMs } from "./videoTimeline.js";

// Drawtext exports ASCII apostrophes as typographic ones.
export const typographicApostrophe = (text) => String(text).replace(/'/g, "’");

// A video overlay set to play once has nothing to show after its own footage ends; capping the
// configured end at its duration keeps `movie=` from being asked for frames past the end of its
// file (which broke the whole export). The footage plays at native speed on the output clock,
// so the cap is added to the start after both ends went through outMs(): a speed change or cut
// inside the range must not stretch or shrink the footage's length.
export function videoOverlayWindowOutMs(op) {
  const aOut = outMs(clamp(op.startMs, 0, VE.dur));
  const bOut = outMs(clamp(op.endMs, 0, VE.dur), true);
  const endOut = op.loop || !op.videoDurationMs ? bOut : Math.min(bOut, aOut + op.videoDurationMs);
  return { aOut, endOut };
}

// Radius of a rounded focus area or pixelation in source pixels: one sixth of the short side.
export function shapeRadius(rect) {
  return Math.max(2, Math.round(Math.min(rect.w, rect.h) / 6));
}

// A soft frame's halo reaches three thicknesses past the frame; where that leaves the exported
// picture, the export draws it inside the border instead.
export function haloInward(op) {
  const crop = opOf("crop");
  const area = crop ? crop.rect : { x: 0, y: 0, w: VE.w, h: VE.h };
  const { x, y, w, h } = op.rect;
  const reach = 3 * op.thickness;
  return x - reach < area.x || y - reach < area.y || x + w + reach > area.x + area.w || y + h + reach > area.y + area.h;
}

export const exportFormat = () => $("ve-export-format").value || "mp4";
export const exportQuality = () => $("ve-export-quality").value || "high";

// The size the picture has after the crop and before the scale: the crop rectangle when a
// crop exists, else the source. Scale presets, the percent field, the ratio lock, the size
// line and the bitrate estimate all read it, so they follow the crop.
export function effectiveSize() {
  const crop = opOf("crop");
  return crop ? { w: crop.rect.w, h: crop.rect.h } : { w: VE.w, h: VE.h };
}

// The scale op is the one resolution setting of the window: both the
// Edit-tab fields and the Export-tab summary read and write it directly.
export function scaleTarget() {
  const scaleOp = opOf("scale");
  return scaleOp ? { w: scaleOp.w, h: scaleOp.h } : null;
}

export function exportOperations() {
  const ops = [];
  for (const op of VE.ops) {
    const type = op.tool === "overlay" ? op.kind : op.tool;
    const range = { startMs: op.startMs, endMs: op.endMs };
    const timing = { ...range, z: op.z ?? undefined };
    switch (type) {
      case "trim":
      case "cut":
        ops.push({ type, ...range });
        break;
      case "clip":
        ops.push({ type, path: op.path || "", position: op.position, durationMs: op.durationMs, atMs: op.position === "cut" ? clipAtOutMs(op) : op.atMs,
          missing: op.missing, hasAudio: op.hasAudio, rotQuarters: op.rotQuarters == null ? undefined : Number(op.rotQuarters) || 0 });
        break;
      case "speed":
        ops.push({ type, rate: op.rate, pitch: op.pitch });
        break;
      case "crop":
        ops.push({ type, rect: op.rect });
        break;
      case "scale":
        ops.push({ type, w: op.w, h: op.h });
        break;
      case "fade":
        ops.push({ type, inMs: op.inMs, outMs: op.outMs });
        break;
      case "image":
        ops.push({ type, ...timing, rect: op.rect, path: op.path, opacity: op.opacity,
          rotQuarters: Number(op.rotQuarters) || 0, animated: op.animated === true });
        break;
      case "video":
        ops.push({ type, ...timing, rect: op.rect, path: op.path || "", opacity: op.opacity, volume: op.volume,
          loop: op.loop, videoDurationMs: op.videoDurationMs, missing: op.missing, hasAudio: op.hasAudio,
          rotQuarters: op.rotQuarters == null ? undefined : Number(op.rotQuarters) || 0 });
        break;
      case "frame":
        ops.push({ type, ...timing, rect: op.rect, color: op.color, thickness: op.thickness, opacity: op.opacity,
          style: op.style ?? undefined });
        break;
      case "text":
        ops.push({ type, ...timing, x: op.x, y: op.y, fontPx: op.fontPx, font: op.font, color: op.color,
          text: op.text, back: op.back ?? undefined, outlinePx: op.outlinePx });
        break;
      case "pixelate":
        ops.push({ type, ...timing, rect: op.rect, blockPx: op.blockPx, shape: op.shape ?? undefined });
        break;
      case "spotlight":
        ops.push({ type, ...timing, rect: op.rect, dim: op.dim, shape: op.shape ?? undefined });
        break;
      case "keys":
        ops.push({ type, ...timing, rect: op.rect, preset: op.preset, color: op.color, activeColor: op.activeColor,
          opacity: op.opacity, keys: op.keys ?? undefined });
        break;
    }
  }
  return ops;
}

export function exportGraphSource(ops) {
  const source = { durationMs: VE.dur, width: VE.w, height: VE.h, fps: VE.fps };
  if (VE.probe?.sar) source.sar = VE.probe.sar;
  if (VE.hasSys) source.sys = VE.audio.sys;
  if (VE.hasMic) source.mic = VE.audio.mic;
  // Key events are only needed when the export burns a keyboard overlay into the picture.
  if (ops.some((op) => op.type === "keys")) {
    source.keysFont = VE.ovFontDefault;
    source.keyChars = VE.keyChars || {};
    if (VE.keySidecar) {
      const { hold_ms, events } = VE.keySidecar;
      source.keySidecar = { hold_ms, events };
    }
  }
  return source;
}

// A pure trim with nothing else touched can be copied instead of re-encoded:
// instant, and the picture is bit-identical to the source. The result says what happens to the
// sound: "all" copies every audio stream, "first" keeps only the first one (the mic is muted),
// "mix" copies the picture and mixes both tracks into one AAC stream (a recording with a mic
// carries two streams, and most players only play the first). null = a real re-encode.
export function copyAudioMode() {
  // Only mp4 can carry an h264/aac stream untouched; the other three
  // formats always need a real re-encode to become themselves at all.
  if (exportFormat() !== "mp4") return null;
  if (exportQuality() === "lossless") return null; // an explicit re-encode was asked for
  // "Small" promises a lower bit rate, which a copy of a richer file cannot keep
  // (bytes over milliseconds is kB/s, times 8 is kbit/s).
  if (exportQuality() === "small" && (VE.srcBytes * 8) / VE.dur > EXPORT_KBPS.small) return null;
  // A source whose own streams are not already safe to copy (h264/hevc video,
  // aac-or-silent audio: e.g. a webm/VP9 file dragged in from elsewhere)
  // fails ffmpeg's "-c copy" outright instead of producing a trimmed export.
  if (VE.probe && VE.probe.stream_copy_safe === false) return null;
  if (opsOf("cut").length) return null;
  if (opOf("crop") || opOf("speed") || opOf("fade") || opOf("scale") || opsOf("overlay").length) return null;
  // An inserted section only exists as a movie= source in the filter graph,
  // which a plain copy of the main file would leave out.
  if (opsOf("clip").some((c) => !c.missing)) return null;
  const { sys, mic } = VE.audio;
  const plain = (track) => !track.mute && track.vol === 100;
  // A track the recording does not have has no state to compare: its mute button is
  // disabled and its default (muted) would otherwise rule the copy out for good.
  if (!VE.hasMic) return !VE.hasSys || plain(sys) ? "all" : null;
  if (!plain(sys)) return null;
  if (mic.mute) return "first";
  return plain(mic) ? "mix" : null;
}

export function isLosslessCopy() {
  return copyAudioMode() !== null;
}
