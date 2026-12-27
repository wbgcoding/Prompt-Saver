// Video editor: timeline maths, timeline rendering, filmstrip and waveform.
import { noteFfmpeg } from "./videoExport.js";
import { markedRange } from "./videoOverlays.js";
import { $, MAX_TRACK_PX, THUMB_PX, VE, WAVE_BUCKET_MAX, ZOOM_MAX_PX_PER_S, ZOOM_MIN_PX_PER_S, clamp, convertFileSrc, fmtTime, frameOf, invoke, t, withShortcut } from "./videoCore.js";
import { opOf, opsOf, overlayName } from "./videoOps.js";
// Nothing is taken from it here; it keeps the order in which these modules, which import each
// other in a circle, are run.
import "./videoPlayback.js";

// ---------------------------------------------------------------- timeline maths

// keptSegments()'s scratch storage, reused across calls instead of building a fresh array
// chain each time: tick() (the playback render loop) calls it at least once per frame, so the
// garbage would otherwise grow with playback time. Every caller reads the numbers back
// synchronously and never stores the array or a segment past its own call, so reuse never
// leaks a stale value.
const KEPT_CUTS_BUF = [];
const KEPT_SEGMENTS_BUF = [];

// The trim range held inside the recording: what the export uses and the timeline shows.
export function trimBounds() {
  const trim = opOf("trim");
  const a = trim ? clamp(trim.startMs, 0, VE.dur) : 0;
  const b = trim ? clamp(trim.endMs, a, VE.dur) : VE.dur;
  return { a, b };
}

// The kept parts of the source, in order: the trim range minus every cut.
export function keptSegments() {
  const { a, b } = trimBounds();
  KEPT_CUTS_BUF.length = 0;
  for (const c of opsOf("cut")) {
    const ca = clamp(Math.min(c.startMs, c.endMs), a, b);
    const cb = clamp(Math.max(c.startMs, c.endMs), a, b);
    if (cb - ca > 0) KEPT_CUTS_BUF.push({ a: ca, b: cb });
  }
  KEPT_CUTS_BUF.sort((x, y) => x.a - y.a);
  KEPT_SEGMENTS_BUF.length = 0;
  let cursor = a;
  for (const cut of KEPT_CUTS_BUF) {
    if (cut.a > cursor) KEPT_SEGMENTS_BUF.push({ a: cursor, b: cut.a });
    cursor = Math.max(cursor, cut.b);
  }
  if (b > cursor) KEPT_SEGMENTS_BUF.push({ a: cursor, b });
  if (!KEPT_SEGMENTS_BUF.length) KEPT_SEGMENTS_BUF.push({ a, b: a });
  return KEPT_SEGMENTS_BUF;
}

export const speedRate = () => {
  const op = opOf("speed");
  return op ? clamp(op.rate, 0.1, 10) : 1;
};

// Where a section inserted at the current position sits on the output clock: its anchor on the
// source, projected past the current cuts and speed (a removed spot moves to the next kept one).
// Drafts without the anchor carry the output position itself.
export function clipAtOutMs(op) {
  if (op.atSrcMs == null) return op.atMs;
  const rate = speedRate();
  let cum = 0;
  for (const s of keptSegments()) {
    if (op.atSrcMs <= s.b) return cum + (clamp(op.atSrcMs, s.a, s.b) - s.a) / rate;
    cum += (s.b - s.a) / rate;
  }
  return cum;
}

// The kept parts of the main source in viewing order, interleaved with every inserted video
// section (tool "clip"): one entry per piece of the export, `{ type: "main", a, b }` (source ms,
// a keptSegments() entry) or `{ type: "clip", op }` (a whole other file). Position "cut" (the
// current position) splits the kept segment containing it, at the place clipAtOutMs() gives.
export function timelinePlan() {
  const segs = keptSegments();
  const rate = speedRate();
  let cum = 0;
  const withCum = segs.map((s) => {
    const startCum = cum;
    cum += (s.b - s.a) / rate;
    return { a: s.a, b: s.b, startCum, endCum: cum };
  });
  const clips = opsOf("clip").filter((c) => !c.missing);
  const startClips = clips.filter((c) => c.position === "start");
  const endClips = clips.filter((c) => c.position === "end");
  const cutClips = clips.filter((c) => c.position === "cut").map((op) => ({ op, atMs: clipAtOutMs(op) })).sort((x, y) => x.atMs - y.atMs);

  const plan = [];
  for (const c of startClips) plan.push({ type: "clip", op: c });
  let cutIdx = 0;
  for (const seg of withCum) {
    let a = seg.a;
    let startCum = seg.startCum;
    while (cutIdx < cutClips.length && cutClips[cutIdx].atMs >= startCum && cutClips[cutIdx].atMs <= seg.endCum) {
      const cut = cutClips[cutIdx];
      const splitSrc = clamp(a + (cut.atMs - startCum) * rate, a, seg.b);
      if (splitSrc > a) plan.push({ type: "main", a, b: splitSrc });
      plan.push({ type: "clip", op: cut.op });
      a = splitSrc;
      startCum = cut.atMs;
      cutIdx++;
    }
    if (seg.b > a) plan.push({ type: "main", a, b: seg.b });
  }
  // A position past the current total (the end was trimmed or cut away after the insert)
  // lands at the end instead of vanishing from the preview and the export; the op stays as stored.
  for (; cutIdx < cutClips.length; cutIdx++) plan.push({ type: "clip", op: cutClips[cutIdx].op });
  for (const c of endClips) plan.push({ type: "clip", op: c });
  return plan;
}

function planEntryOutMs(entry) {
  return entry.type === "main" ? (entry.b - entry.a) / speedRate() : entry.op.durationMs / speedRate();
}

// Source ms -> ms in the exported clip. Overlay ranges are picked on the source timeline but
// ffmpeg's `enable` expressions run on the output timeline, so every range goes through this
// on its way into the filter graph. The walk follows timelinePlan(), so the length of every
// section clip before the point counts (overlays are applied after the clips are concatenated).
// A point exactly on the start of a kept stretch lands after the clips in front of it when it
// opens a range and before them when it closes one (atEnd). A range that opens in front of a kept
// stretch (trimmed or cut away) opens with that stretch, so behind those clips as well.
export function outMs(srcMs, atEnd) {
  const rate = speedRate();
  let acc = 0;
  let pending = 0;
  for (const entry of timelinePlan()) {
    if (entry.type === "clip") { pending += planEntryOutMs(entry); continue; }
    if (srcMs < entry.a || (atEnd && srcMs === entry.a)) {
      if (!atEnd) acc += pending;
      break;
    }
    acc += pending;
    pending = 0;
    acc += (Math.min(srcMs, entry.b) - entry.a) / rate;
    if (srcMs < entry.b) break;
  }
  return acc;
}

// Includes every inserted section clip's length, so the duration readout, fade end time and
// export progress total stay correct after a clip is inserted.
export const totalOutMs = () => timelinePlan().reduce((sum, e) => sum + planEntryOutMs(e), 0);

// Playback preview: a position inside a cut region (or outside the trim range)
// jumps to the next kept moment, so the preview plays exactly what export produces.
export function nextKept(srcMs) {
  const segments = keptSegments();
  for (const seg of segments) {
    if (srcMs < seg.a) return seg.a;
    if (srcMs < seg.b) return srcMs;
  }
  return segments.length ? segments[segments.length - 1].b : 0;
}

// ---------------------------------------------------------------- timeline rendering

export const trackWidth = () => clamp((VE.dur / 1000) * VE.zoom, 40, MAX_TRACK_PX);
export const msToPx = (ms) => (VE.dur ? (ms / VE.dur) * trackWidth() : 0);
export const pxToMs = (px) => (trackWidth() ? (px / trackWidth()) * VE.dur : 0);

export function fitZoom() {
  const view = $("ve-timeline").clientWidth || 600;
  const seconds = Math.max(0.5, VE.dur / 1000);
  return clamp(view / seconds, ZOOM_MIN_PX_PER_S, ZOOM_MAX_PX_PER_S);
}

export function setZoom(next, anchorMs) {
  const view = $("ve-timeline");
  const anchor = anchorMs == null ? VE.playhead : anchorMs;
  const before = msToPx(anchor) - view.scrollLeft;
  // Only as far as trackWidth() follows: past its limits a step would change the number alone.
  const secs = VE.dur / 1000;
  const low = secs ? clamp(40 / secs, ZOOM_MIN_PX_PER_S, ZOOM_MAX_PX_PER_S) : ZOOM_MIN_PX_PER_S;
  const high = secs ? clamp(MAX_TRACK_PX / secs, ZOOM_MIN_PX_PER_S, ZOOM_MAX_PX_PER_S) : ZOOM_MAX_PX_PER_S;
  VE.zoom = clamp(next, low, high);
  layoutTrack();
  // Zoom is anchored: whatever was under the playhead stays under it, instead of
  // the view sliding away from the frame the user is working on.
  view.scrollLeft = clamp(msToPx(anchor) - before, 0, Math.max(0, trackWidth() - view.clientWidth));
  $("ve-zoom-val").textContent = `${Math.round((VE.zoom / fitZoom()) * 100)}%`;
  scheduleStrip();
  scheduleWaves();
}

export function layoutTrack() {
  const width = trackWidth();
  $("ve-track").style.width = `${width}px`;
  renderRuler();
  renderStrip();
  renderRegions();
  renderPlayhead();
}

// Tick spacing is picked so labels never collide: the smallest step from the
// list that is at least ~70px wide at the current zoom.
const TICK_STEPS_MS = [100, 250, 500, 1000, 2000, 5000, 10000, 15000, 30000, 60000, 120000, 300000, 600000, 1200000, 1800000, 3600000, 7200000];
// A ruler tick label: minutes and seconds, with the milliseconds only on a fine scale. Cut at the
// dot rather than at a fixed width, so a recording of 100 minutes or more keeps its full minutes.
export function rulerLabel(ms, withMs) {
  const label = fmtTime(ms);
  return withMs ? label : label.slice(0, label.indexOf("."));
}

function renderRuler() {
  const ruler = $("ve-ruler");
  ruler.innerHTML = "";
  if (!VE.dur) return;
  const step = TICK_STEPS_MS.find((s) => msToPx(s) >= 70) || TICK_STEPS_MS[TICK_STEPS_MS.length - 1];
  for (let ms = 0; ms <= VE.dur; ms += step) {
    const tick = document.createElement("span");
    tick.className = "ve-tick";
    tick.style.left = `${msToPx(ms)}px`;
    tick.textContent = rulerLabel(ms, step < 1000);
    ruler.appendChild(tick);
  }
}

function renderStrip() {
  const strip = $("ve-filmstrip");
  strip.innerHTML = "";
  if (!VE.strip.length) {
    strip.classList.add("ve-filmstrip-empty");
    return;
  }
  strip.classList.remove("ve-filmstrip-empty");
  const width = trackWidth() / VE.strip.length;
  VE.strip.forEach((path, index) => {
    const img = document.createElement("img");
    img.className = "ve-thumb";
    img.alt = "";
    img.draggable = false;
    img.src = convertFileSrc(path);
    img.style.left = `${index * width}px`;
    img.style.width = `${width}px`;
    strip.appendChild(img);
  });
}

// The bar elements of the last render and the op each stands for: a press on a cut band or an
// overlay bar selects that op, a press on its edge resizes it.
export const barOps = new WeakMap();
export const barEls = new Map();
const BAR_EDGE_MIN_PX = 14;

// Every bar gets both grips. On a bar narrower than BAR_EDGE_MIN_PX they stand just outside its
// ends (the `ve-bar-narrow` class), so a bar shrunk to the minimum length keeps both edges
// draggable; dragging the body still only selects.
function addBarEdges(el, widthPx) {
  if (widthPx < BAR_EDGE_MIN_PX) el.classList.add("ve-bar-narrow");
  for (const edge of ["a", "b"]) {
    const grip = document.createElement("span");
    grip.className = `ve-bar-edge ve-bar-edge-${edge}`;
    grip.dataset.edge = edge;
    el.appendChild(grip);
  }
}

export function renderRegions() {
  const { a, b } = trimBounds();
  $("ve-dim-a").style.width = `${msToPx(a)}px`;
  $("ve-dim-b").style.left = `${msToPx(b)}px`;
  $("ve-dim-b").style.width = `${Math.max(0, trackWidth() - msToPx(b))}px`;
  $("ve-trim-a").style.left = `${msToPx(a)}px`;
  $("ve-trim-b").style.left = `${msToPx(b)}px`;
  setTimeValue($("ve-trim-a"), a, VE.dur);
  setTimeValue($("ve-trim-b"), b, VE.dur);

  const cuts = $("ve-cuts");
  cuts.innerHTML = "";
  barEls.clear();
  for (const cut of opsOf("cut")) {
    const el = document.createElement("div");
    el.className = "ve-cut";
    const width = Math.max(2, msToPx(Math.abs(cut.endMs - cut.startMs)));
    el.style.left = `${msToPx(Math.min(cut.startMs, cut.endMs))}px`;
    el.style.width = `${width}px`;
    el.title = `${t("veOpCut")} ${fmtTime(cut.startMs)}-${fmtTime(cut.endMs)}`;
    addBarEdges(el, width);
    barOps.set(el, cut);
    barEls.set(cut, el);
    cuts.appendChild(el);
  }

  const bars = $("ve-ovbars");
  bars.innerHTML = "";
  for (const op of opsOf("overlay")) {
    const el = document.createElement("div");
    el.className = "ve-ovbar" + (op.id === VE.selOv ? " sel" : "");
    const width = Math.max(3, msToPx(Math.max(0, op.endMs - op.startMs)));
    el.style.left = `${msToPx(op.startMs)}px`;
    el.style.width = `${width}px`;
    el.title = `${overlayName(op)} ${fmtTime(op.startMs)}-${fmtTime(op.endMs)}`;
    addBarEdges(el, width);
    barOps.set(el, op);
    barEls.set(op, el);
    bars.appendChild(el);
  }

  const sel = $("ve-sel");
  if (VE.sel) {
    sel.classList.remove("hidden");
    sel.style.left = `${msToPx(Math.min(VE.sel.a, VE.sel.b))}px`;
    sel.style.width = `${Math.max(2, msToPx(Math.abs(VE.sel.b - VE.sel.a)))}px`;
  } else {
    sel.classList.add("hidden");
  }
  // renderRegions() is called on every VE.sel mutation (mark in/out, timeline drag, clear), so
  // syncing the overlay editor's "Use selection" button here enables it immediately while that
  // panel is open, without rebuilding the panel on every pointermove.
  syncSelectionButtons();
}

// Trim, cut and "use selection" need a range that spans something. While there is none they
// are disabled and their tooltip says how to get one.
export function syncSelectionButtons() {
  const ready = !!markedRange();
  for (const btn of [$("ve-trim-set"), $("ve-cut-add"), ...document.querySelectorAll(".ve-use-sel")]) {
    btn.disabled = !ready;
    const own = btn.dataset.i18nTitle;
    if (!ready) btn.title = t("veNeedSelectionTip");
    else if (btn.dataset.shortcut) withShortcut(btn, btn.dataset.shortcut);
    else if (own) btn.title = t(own);
    else btn.removeAttribute("title");
  }
}

// The two trim handles are sliders: a screen reader gets the plain time it would otherwise have
// to infer from a bare pixel position. The values are milliseconds, so a short clip still moves.
export function setTimeValue(el, ms, durMs) {
  el.setAttribute("aria-valuemin", "0");
  el.setAttribute("aria-valuemax", String(Math.round(durMs)));
  el.setAttribute("aria-valuenow", String(Math.round(ms)));
  el.setAttribute("aria-valuetext", t("a11yTimeOfTotal").replace("{time}", fmtTime(ms)).replace("{total}", fmtTime(durMs)));
}

export function renderPlayhead() {
  $("ve-playhead").style.left = `${msToPx(VE.playhead)}px`;
  $("ve-time").textContent = fmtTime(VE.playhead);
  $("ve-frame").textContent = t("veFrameNo").replace("{n}", String(frameOf(VE.playhead) + 1));
}

// ---------------------------------------------------------------- filmstrip + waveform

let stripTimer = 0;
function scheduleStrip() {
  clearTimeout(stripTimer);
  stripTimer = setTimeout(loadStrip, 350);
}

export async function loadStrip() {
  if (!VE.ffmpeg || !VE.src || !VE.dur) return;
  const want = clamp(Math.round(trackWidth() / THUMB_PX), 8, 160);
  // Only ever ask for more, and only when it is a real step up: regenerating a
  // filmstrip is the most expensive call this window makes.
  // A run still going counts as well: two would write the same thumbnail files.
  const asked = VE.stripAsked && VE.stripAsked.gen === VE.loadGen ? VE.stripAsked.count : 0;
  const have = Math.max(VE.stripCount, asked);
  if (have && want <= have * 1.6) return;
  // This call can still be in flight when the user switches source; the generation check on
  // return stops a slow filmstrip for the old video from painting over the new one's.
  const myGen = VE.loadGen;
  const mine = { gen: myGen, count: want };
  VE.stripAsked = mine;
  try {
    const paths = await invoke("generate_filmstrip", { path: VE.src, count: want, durationMs: Math.round(VE.dur) });
    if (VE.loadGen !== myGen) return;
    if (Array.isArray(paths) && paths.length) {
      VE.strip = paths;
      VE.stripCount = want;
      renderStrip();
    }
  } catch (err) {
    // Left at zero, so the next resize or reload asks again instead of keeping an empty strip.
    if (VE.loadGen === myGen) { VE.stripCount = 0; noteFfmpeg(err); }
  } finally {
    if (VE.stripAsked === mine) VE.stripAsked = null;
  }
}

let waveTimer = 0;
// The bucket count last wanted per track: an answer for any other count is out of date.
const waveAsked = [0, 0];
export function scheduleWaves() {
  clearTimeout(waveTimer);
  waveTimer = setTimeout(() => { loadWave(0); if (VE.hasMic) loadWave(1); }, 300);
}

async function loadWave(track) {
  if (!VE.ffmpeg || !VE.src) return;
  const buckets = clamp(Math.round(trackWidth()), 100, WAVE_BUCKET_MAX);
  waveAsked[track] = buckets;
  const cached = VE.peaks[track];
  if (cached && cached.buckets === buckets) { drawWave(track); return; }
  // Same stale-response race as loadStrip() above, for the waveform.
  const myGen = VE.loadGen;
  try {
    const peaks = await invoke("generate_waveform_peaks", { path: VE.src, track, buckets });
    if (VE.loadGen !== myGen || waveAsked[track] !== buckets || !Array.isArray(peaks)) return;
    VE.peaks[track] = { buckets, values: peaks };
    drawWave(track);
  } catch (err) {
    if (VE.loadGen === myGen) noteFfmpeg(err);
  }
}

// Waveform colours are read once per theme, not on every redraw of a zoom or resize.
export const waveColors = [null, null];
const WAVE_HEIGHT = 34;
const WAVE_MAX_PX = 16384;

function waveColor(track) {
  if (!waveColors[track]) {
    const style = getComputedStyle(document.documentElement);
    waveColors[track] = (style.getPropertyValue(track === 0 ? "--accent" : "--muted") || "#3b82f6").trim();
  }
  return waveColors[track];
}

export function drawWave(track) {
  const canvas = track === 0 ? $("ve-wave-sys") : $("ve-wave-mic");
  const data = VE.peaks[track];
  const width = Math.max(1, Math.round(trackWidth()));
  // Backing store in device pixels so the waveform stays sharp on scaled displays; the CSS size
  // stays the layout size. A very long track scales below one so the canvas never passes the cap.
  const scale = Math.min(window.devicePixelRatio || 1, WAVE_MAX_PX / width);
  canvas.width = Math.round(width * scale);
  canvas.height = Math.round(WAVE_HEIGHT * scale);
  canvas.style.width = `${width}px`;
  canvas.style.height = `${WAVE_HEIGHT}px`;
  const ctx = canvas.getContext("2d");
  ctx.setTransform(scale, 0, 0, scale, 0, 0);
  ctx.clearRect(0, 0, width, WAVE_HEIGHT);
  if (!data || !data.values.length) return;
  ctx.fillStyle = waveColor(track);
  const mid = WAVE_HEIGHT / 2;
  for (let x = 0; x < width; x++) {
    const value = data.values[Math.min(data.values.length - 1, Math.floor((x / width) * data.values.length))];
    const h = Math.max(1, Math.abs(Number(value) || 0) * mid);
    ctx.fillRect(x, mid - h, 1, h * 2);
  }
}
