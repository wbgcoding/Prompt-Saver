// Snipping overlay (one window spanning the whole virtual desktop). The frozen
// capture stays fully sharp; four dim rectangles frame the selection. Drag a
// region across any monitors or click a window.
//
// Coordinates are mapped by RATIO against the displayed frozen image, never via
// the window scale factor: so the mapping is pixel-exact on any DPI mix.
import { hexToRgb, blockNativeContextMenu } from "./floatShared.js";

const { invoke, convertFileSrc } = window.__TAURI__.core;
const { listen } = window.__TAURI__.event;

const bg = document.getElementById("snip-bg");
const mask = {
  top: document.getElementById("snip-mask-top"),
  bottom: document.getElementById("snip-mask-bottom"),
  left: document.getElementById("snip-mask-left"),
  right: document.getElementById("snip-mask-right"),
};
const box = document.getElementById("snip-box");
const sizeLabel = document.getElementById("snip-size");
const hint = document.getElementById("snip-hint");
const loupe = document.getElementById("pick-loupe");
const grid = document.getElementById("pick-grid");
const dot = document.getElementById("pick-dot");
const swatch = document.getElementById("pick-swatch");
const readMain = document.getElementById("pick-main");
const readAlt = document.getElementById("pick-alt");
const readZoom = document.getElementById("pick-zoom");
const historyEl = document.getElementById("pick-history"); // last-5 picked colours

const MIN_REGION = 5; // CSS px; below this a drag counts as a click
const WIN_RADIUS = 8; // rounded corners when highlighting a window
const IDX = 0; // single overlay
let start = null;
let busy = false;
let windows = []; // stitched-image physical px, topmost first
let FULL_W = 1, FULL_H = 1; // full stitched dimensions (display image may be smaller)

// ---- Colour picker state ----
// Same overlay, second mode: no selection, a loupe on the cursor instead.
let cellsAcross = 15; // odd, so one cell is exactly the picked pixel
const ZOOM_MIN = 4, ZOOM_MAX = 16; // same range as the loupeZoom expert slider
// The frozen desktop is sampled through ONE cached patch around the cursor, not as a
// whole. Handing the overlay the entire desktop meant a ~58 MB transfer on a
// multi-monitor setup before the picker could show anything; a patch is ~110 KB and
// arrives in a millisecond. It has to come from the frozen capture and not from the
// displayed background: that background is a JPEG, whose chroma is subsampled, so
// reading it back would not match a reference tool.
const TILE = 192;       // patch edge in physical px (backend caps this at 512)
const TILE_MARGIN = 48; // refetch once the cursor comes this close to the patch edge
let pickMode = false;
// ---- Recording-target picker state ----
// Same window-hover/drag-region mechanics as a screenshot; only the release
// handler differs (resolves a recording target instead of capturing an image).
let recordMode = false;
let originX = 0, originY = 0; // stitched-canvas origin, true virtual-desktop physical px
let pickZoom = 4;      // magnification (expert: loupeZoom)
let pickFmt = "hex";   // output notation (expert: pickerFormat)
let pickBusy = false;
let tile = null;       // { x, y, w, h, px } in stitched-image physical pixels
let tileBusy = false;
let loupeLive = false; // a real pixel has been painted at least once this session
let cur = null; // picked point, in stitched-image physical pixels
let curPicked = false; // true once `cur` reflects a real aim, not just the seed
// Last 5 picked colours as #rrggbb, newest first. Owned by the BACKEND
// (pick_color records what it really copied) and handed over with every session in
// snip_background.pick_history: the page keeps no history state of its own, so a
// hidden or reloaded overlay webview cannot lose it.
let pickHistory = [];

// Seed hint/error text synchronously from the browser locale (en/de are the
// defaults) so a German user never sees an English flash; the async i18n load
// below refines it for the user's actually-selected language.
const SEED = {
  en: {
    hint: "Drag a region · click a window · ESC to cancel",
    failed: "This window can't be captured. Try a region or another window.",
    pick: "Click to copy the color · scroll or +/- to zoom · arrow keys move one pixel · ESC to cancel",
    pickFailed: "Couldn't copy the color. Try picking again.",
    ocrNoLang: "No text recognition language is installed. Open “Manage text recognition languages” in the expert menu, then try again.",
    recHint: "Drag a region · click a window to record · ESC to cancel",
  },
  de: {
    hint: "Bereich ziehen · Fenster anklicken · ESC zum Abbrechen",
    failed: "Dieses Fenster kann nicht aufgenommen werden. Versuche einen Bereich oder ein anderes Fenster.",
    pick: "Klicken kopiert die Farbe · Scrollen oder +/- zoomt · Pfeiltasten bewegen ein Pixel · ESC zum Abbrechen",
    pickFailed: "Farbe konnte nicht kopiert werden. Bitte erneut versuchen.",
    ocrNoLang: "Es ist keine Sprache für die Texterkennung installiert. Öffne „Sprachen der Texterkennung verwalten“ im Expertenmenü und versuche es erneut.",
    recHint: "Bereich ziehen · Fenster zum Aufnehmen anklicken · ESC zum Abbrechen",
  },
};
// This window's own text lookup once its language is loaded (null before that).
let snipTx = null;
let snipErrMessage = null;
const T = { ...((navigator.language || "en").toLowerCase().startsWith("de") ? SEED.de : SEED.en) };
hint.textContent = T.hint;

// The overlay WINDOW is reused across snips so its WebView2 stays warm (creating
// a fresh one was the slow part). beginSession() runs once on first load and
// again on every "snip-begin" the backend fires for a reused window.
let i18nLoaded = false;
// beginSession()'s reveal fallback: module-scoped so resetSession() can cancel a
// still-pending timer from a session that got replaced before it fired (the window
// is reused across snips), instead of it firing snip_present into the next one.
let revealTimer = 0;
// The overlay window is reused across snips, so a reply from a superseded
// session (snip_background / snip_windows / pick_tile) must never land after a
// newer session has already reset state: same shape as folder.js's `seq` token.
let sessionSeq = 0;

function resetSession() {
  sessionSeq++;
  start = null;
  busy = false;
  windows = [];
  sizeLabel.textContent = "";
  hint.classList.remove("hidden", "error");
  hint.textContent = T.hint;
  pickMode = false;
  recordMode = false;
  pickBusy = false;
  tile = null;
  tileBusy = false;
  loupeLive = false;
  cur = null;
  curPicked = false;
  pendingMove = null;
  document.body.classList.remove("pick");
  loupe.classList.add("hidden");
  dot.classList.add("hidden");
  historyEl.classList.add("hidden"); // a region snip must not inherit the picker strip
  bg.removeAttribute("src"); // the previous session's frozen image must not show before the new one loads
  fullDim();
  clearTimeout(revealTimer);
  revealTimer = 0;
}

async function beginSession() {
  resetSession();
  const tok = sessionSeq;
  let b = null;
  try {
    b = await invoke("snip_background");
  } catch { /* treated like an empty answer: the session is cancelled below */ }
  if (tok !== sessionSeq) return; // a newer session already started while this was in flight
  if (!b) { invoke("snip_cancel").catch(() => {}); return; }
  FULL_W = b.width || 1;
  FULL_H = b.height || 1;
  originX = b.origin_x || 0;
  originY = b.origin_y || 0;
  // Recording-target picker: same hover/drag chrome as a screenshot,
  // only the release handler differs.
  recordMode = !!b.record;
  if (recordMode) hint.textContent = T.recHint;
  // Colour-pick mode: no selection chrome at all, and the frozen desktop is sampled
  // through a cached patch around the cursor (see `tile`).
  pickMode = !!b.pick;
  if (pickMode) {
    pickZoom = clampZoom(Number(b.pick_zoom) || 4);
    readZoom.textContent = `${pickZoom}×`;
    pickFmt = b.pick_format || "hex";
    // Must stay odd: one cell has to be exactly the picked pixel.
    cellsAcross = 2 * Math.floor((Number(b.pick_cells) || 15) / 2) + 1;
    pickHistory = Array.isArray(b.pick_history) ? b.pick_history : [];
    renderHistory(); // the picks made earlier in this app run
    document.body.classList.add("pick");
    hint.textContent = T.pick;
    noDim();
    // Start on the middle of the desktop so the first patch is already on its way
    // before the overlay is even shown; the very next pointer move corrects it.
    // `curPicked` stays false until the user really aims somewhere: a click without
    // any pointer movement must take the colour under the CURSOR, not this seed.
    setCur(Math.floor(FULL_W / 2), Math.floor(FULL_H / 2));
    curPicked = false;
  }
  // Reveal the overlay only once the frozen image has decoded, so it never
  // appears blank first. onerror presents too, so a rare decode failure can't
  // leave it stuck hidden; a timer is the final safety net in case a hidden
  // webview ever throttles the load event. present() is idempotent.
  let presented = false;
  const present = () => {
    if (presented) return;
    presented = true;
    clearTimeout(revealTimer);
    revealTimer = 0;
    invoke("snip_present").catch(() => {}); // also focuses the window (reveal_snip)
  };
  bg.onload = present;
  bg.onerror = present;
  bg.src = b.is_file ? convertFileSrc(b.src) : b.src;
  revealTimer = setTimeout(present, 500);
  // Hover highlight loads in the background: it must not gate the overlay. The
  // picker has no window selection, so it never pays for the enumeration.
  if (!pickMode) {
    invoke("snip_windows", { index: IDX })
      .then((w) => { if (tok === sessionSeq) windows = w || []; })
      .catch(() => { if (tok === sessionSeq) windows = []; });
  }
  // Localized hint/error text: load once, then reuse for every later session;
  // a language switch in the settings reloads it (see the language-changed listener).
  if (i18nLoaded) return;
  i18nLoaded = true;
  loadTexts();
}

// Resolve the UI language from the settings and swap the overlay's texts to it.
// The overlay window is only ever hidden, never closed, so this has to run again
// when the language changes or the old texts would stay until the next restart.
// Only the newest run paints: a slower language file must not land after a later switch.
let textsSeq = 0;
function loadTexts() {
  const seq = ++textsSeq;
  Promise.all([invoke("get_settings"), import("./i18n.js"), import("./floatShared.js"), import("./errors.js")])
    .then(async ([s, { LANGS, fullTexts }, { resolveLang }, { errMessageLogged }]) => {
      applyMotionFlag(s);
      const lang = resolveLang(s.language, LANGS);
      const { tx } = await fullTexts(lang);
      if (seq !== textsSeq) return;
      document.documentElement.lang = lang;
      T.hint = tx("snipHint");
      T.failed = tx("snipFailed");
      T.pick = tx("pickHint");
      T.pickFailed = tx("pickFailed");
      T.ocrNoLang = tx("snipOcrNoLang");
      T.recHint = tx("recPickHint");
      snipTx = tx;
      snipErrMessage = errMessageLogged;
      if (!hint.classList.contains("error")) hint.textContent = pickMode ? T.pick : recordMode ? T.recHint : T.hint;
    })
    .catch(() => { if (seq === textsSeq) i18nLoaded = false; }); // a failed load is retried by the next session
}
listen("language-changed", () => { if (i18nLoaded) loadTexts(); });
function applyMotionFlag(s) {
  document.body.classList.toggle("noflag-animations", s?.ui_flags?.animations === false);
}
listen("settings-changed", () => invoke("get_settings").then(applyMotionFlag).catch(() => {}));

// Begin now only if a snip is already in flight (cold-build path); otherwise stay
// idle: the window may be a startup pre-warm. Reused snips arrive via "snip-begin".
invoke("snip_should_begin").then((go) => { if (go) beginSession().catch(() => {}); }).catch(() => {});
listen("snip-begin", () => beginSession().catch(() => {}));

// ---- Ratio mapping between CSS (cursor) and stitched-image pixels ----
// The frozen image fills the overlay, which physically covers the desktop, so a
// fraction of the displayed image equals the same fraction of its pixels.
function imgScale() {
  const r = bg.getBoundingClientRect();
  // Map against the FULL stitched dimensions (the displayed JPEG may be
  // downscaled for speed), so crops are always full-resolution.
  return { r, sx: r.width / FULL_W, sy: r.height / FULL_H };
}
// CSS point -> stitched-image pixel.
function toImg(cssX, cssY) {
  const { r, sx, sy } = imgScale();
  return { x: (cssX - r.left) / sx, y: (cssY - r.top) / sy };
}
// Stitched-image rect -> CSS rect (for the highlight box).
function toCss(ix, iy, iw, ih) {
  const { r, sx, sy } = imgScale();
  return { x: r.left + ix * sx, y: r.top + iy * sy, w: iw * sx, h: ih * sy };
}

// msg lets a caller show its OWN failure reason (the color picker) instead of
// always the window-capture wording, which made no sense for anything else.
function showError(msg) {
  hint.textContent = msg ?? T.failed;
  hint.classList.add("error");
  hint.classList.remove("hidden");
  // Dimming while picking would stop the screen matching the colour being read.
  if (pickMode) noDim();
  else fullDim();
}

// Keep the selection [x,y,w,h] (CSS px) sharp by framing it with four dim
// rectangles; draw the border box (rounded by radius for window hover).
function place(el, left, top, width, height) {
  el.style.left = `${left}px`;
  el.style.top = `${top}px`;
  el.style.width = `${Math.max(0, width)}px`;
  el.style.height = `${Math.max(0, height)}px`;
}
function setRegion(x, y, w, h, radius) {
  const sw = window.innerWidth, sh = window.innerHeight;
  place(mask.top, 0, 0, sw, y);
  place(mask.bottom, 0, y + h, sw, sh - (y + h));
  place(mask.left, 0, y, x, h);
  place(mask.right, x + w, y, sw - (x + w), h);
  box.style.left = `${x}px`;
  box.style.top = `${y}px`;
  box.style.width = `${w}px`;
  box.style.height = `${h}px`;
  box.style.borderRadius = `${radius}px`;
  box.classList.remove("hidden");
}

// No selection: dim everything (top mask covers the whole screen).
function fullDim() {
  const sw = window.innerWidth, sh = window.innerHeight;
  place(mask.top, 0, 0, sw, sh);
  place(mask.bottom, 0, 0, 0, 0);
  place(mask.left, 0, 0, 0, 0);
  place(mask.right, 0, 0, 0, 0);
  box.classList.add("hidden");
}
// Picking: no dim at all, so the desktop on screen matches the colour being read.
function noDim() {
  for (const m of Object.values(mask)) place(m, 0, 0, 0, 0);
  box.classList.add("hidden");
}
fullDim();

// ---- Colour picker ----

// Raw command results arrive as an ArrayBuffer; accept the other shapes too rather
// than leaving the picker mysteriously dead if the transport ever changes.
function toBytes(buf) {
  if (!buf) return null;
  if (buf instanceof ArrayBuffer) return new Uint8Array(buf);
  if (ArrayBuffer.isView(buf)) return new Uint8Array(buf.buffer, buf.byteOffset, buf.byteLength);
  if (Array.isArray(buf)) return Uint8Array.from(buf);
  return null;
}

// The patch that should be cached for a cursor at (cx, cy): TILE square, centred,
// pushed fully inside the frozen desktop.
function tileRectFor(cx, cy) {
  const w = Math.min(TILE, FULL_W);
  const h = Math.min(TILE, FULL_H);
  return {
    x: Math.min(FULL_W - w, Math.max(0, cx - (w >> 1))),
    y: Math.min(FULL_H - h, Math.max(0, cy - (h >> 1))),
    w,
    h,
  };
}

// True once the cursor is close enough to an edge of the cached patch that the loupe
// could run past it. An edge that IS the desktop edge never counts: there is nothing
// further to fetch there, so a cursor parked in a corner must not refetch forever.
function tileStale() {
  if (!tile) return true;
  const near = (v, lo, span, full) =>
    (v - lo < TILE_MARGIN && lo > 0) || (lo + span - v <= TILE_MARGIN && lo + span < full);
  return near(cur.x, tile.x, tile.w, FULL_W) || near(cur.y, tile.y, tile.h, FULL_H);
}

// Keep the cached patch under the cursor. Fire-and-forget: the loupe repaints when
// the patch lands, so a fetch in flight never blocks a pointer move.
async function ensureTile() {
  if (tileBusy || !pickMode || !cur || !tileStale()) return;
  const r = tileRectFor(cur.x, cur.y);
  if (tile && tile.x === r.x && tile.y === r.y && tile.w === r.w && tile.h === r.h) return;
  tileBusy = true;
  const tok = sessionSeq;
  let buf;
  try {
    buf = await invoke("pick_tile", { x: r.x, y: r.y, width: r.w, height: r.h });
  } catch {
    buf = null;
  }
  tileBusy = false;
  if (tok !== sessionSeq) return; // a newer session started while this fetch was in flight
  const bytes = toBytes(buf);
  if (!bytes || bytes.length < r.w * r.h * 3) return;
  tile = { ...r, px: bytes };
  drawLoupe();
}

// One pixel of the frozen desktop, in stitched physical px. Null when it is outside
// the desktop OR simply not in the cached patch yet: the picker must never report a
// neighbour, a clamped edge or a stale value as if it were the real pixel.
function pixelAt(x, y) {
  if (!tile || x < tile.x || y < tile.y || x >= tile.x + tile.w || y >= tile.y + tile.h) return null;
  const i = ((y - tile.y) * tile.w + (x - tile.x)) * 3;
  return [tile.px[i], tile.px[i + 1], tile.px[i + 2]];
}

const hex2 = (n) => n.toString(16).toUpperCase().padStart(2, "0");
const rgbToHex = (r, g, b) => `#${hex2(r)}${hex2(g)}${hex2(b)}`;

// Mirror of the backend's rgb_to_hsl (rounded ints; grey has no hue, red is 0°).
// The readout has to be identical to what the click will copy, and it cannot ask
// the backend per pointer move: so the same rounding lives on both sides.
function rgbToHsl(r, g, b) {
  const rf = r / 255, gf = g / 255, bf = b / 255;
  const max = Math.max(rf, gf, bf), min = Math.min(rf, gf, bf);
  const l = (max + min) / 2, d = max - min;
  if (d === 0) return [0, 0, Math.round(l * 100)];
  const s = d / (1 - Math.abs(2 * l - 1));
  let h;
  // Shifted into 0..6 before rounding, like the copied value (snip_picker.rs).
  if (max === rf) h = (((gf - bf) / d) % 6 + 6) % 6;
  else if (max === gf) h = (bf - rf) / d + 2;
  else h = (rf - gf) / d + 4;
  return [((Math.round(h * 60) % 360) + 360) % 360, Math.round(s * 100), Math.round(l * 100)];
}

function formatColor(fmt, r, g, b) {
  if (fmt === "rgb") return `rgb(${r},${g},${b})`;
  if (fmt === "hsl") { const [h, s, l] = rgbToHsl(r, g, b); return `hsl(${h},${s}%,${l}%)`; }
  return rgbToHex(r, g, b);
}

// Move the picked point, clamped to the desktop (arrow keys must stop at the edge).
function clampCur(x, y) {
  cur = {
    x: Math.min(FULL_W - 1, Math.max(0, x)),
    y: Math.min(FULL_H - 1, Math.max(0, y)),
  };
}
function setCur(x, y) {
  clampCur(x, y);
  curPicked = true;
  queueLoupe();
}

// At most one redraw per frame: pointer moves and held arrow keys both fire far
// faster than the screen refreshes. The timer is a backstop: this overlay is shown
// from a parked webview whose frame production can still be paused for a moment,
// and a loupe that never paints would leave the picker looking dead. Whichever
// fires first cancels the other, so rAF stays the normal path.
let loupeRaf = 0;
let loupeTimer = 0;
let pendingMove = null; // newest pointer position, applied when the redraw runs
function runLoupe() {
  if (loupeRaf) { cancelAnimationFrame(loupeRaf); loupeRaf = 0; }
  if (loupeTimer) { clearTimeout(loupeTimer); loupeTimer = 0; }
  if (pendingMove) {
    const p = toImg(pendingMove.x, pendingMove.y);
    pendingMove = null;
    clampCur(Math.floor(p.x), Math.floor(p.y));
    curPicked = true;
  }
  drawLoupe();
}
function queueLoupe() {
  if (loupeRaf || loupeTimer) return;
  loupeRaf = requestAnimationFrame(runLoupe);
  loupeTimer = setTimeout(runLoupe, 100);
}

function drawLoupe() {
  if (!pickMode || !cur) return;
  ensureTile();
  // Nothing to read yet (first patch still in flight, or the cursor outran it): keep
  // the last painting rather than inventing a value, and repaint when the patch lands.
  const centre = pixelAt(cur.x, cur.y);
  if (!centre) {
    if (loupeLive) placeLoupe();
    return;
  }
  const z = pickZoom;
  const half = (cellsAcross - 1) / 2;
  const size = cellsAcross * z;
  if (grid.width !== size) { grid.width = size; grid.height = size; }
  const ctx = grid.getContext("2d");
  ctx.fillStyle = "#000"; // off-desktop cells stay black
  ctx.fillRect(0, 0, size, size);
  for (let gy = 0; gy < cellsAcross; gy++) {
    for (let gx = 0; gx < cellsAcross; gx++) {
      const c = pixelAt(cur.x + gx - half, cur.y + gy - half);
      if (!c) continue;
      ctx.fillStyle = `rgb(${c[0]},${c[1]},${c[2]})`;
      ctx.fillRect(gx * z, gy * z, z, z);
    }
  }
  // Cell separators, only once a cell is big enough for them to read as a grid.
  if (z >= 6) {
    ctx.lineWidth = 1;
    ctx.strokeStyle = "rgba(0, 0, 0, 0.16)";
    ctx.beginPath();
    for (let i = 1; i < cellsAcross; i++) {
      ctx.moveTo(i * z + 0.5, 0);
      ctx.lineTo(i * z + 0.5, size);
      ctx.moveTo(0, i * z + 0.5);
      ctx.lineTo(size, i * z + 0.5);
    }
    ctx.stroke();
  }
  // The picked pixel: a black ring around a white one, so the outline is visible
  // whatever colour sits under it.
  const o = half * z;
  ctx.lineWidth = 1;
  ctx.strokeStyle = "#000";
  ctx.strokeRect(o - 0.5, o - 0.5, z + 1, z + 1);
  ctx.strokeStyle = "#fff";
  ctx.strokeRect(o + 0.5, o + 0.5, z - 1, z - 1);

  const c = centre;
  const hex = rgbToHex(c[0], c[1], c[2]);
  swatch.style.background = hex;
  readMain.textContent = formatColor(pickFmt, c[0], c[1], c[2]);
  // Second line: hex is the one notation everyone recognises, so show it whenever
  // the chosen format is something else, and rgb() when hex is the format.
  readAlt.textContent = pickFmt === "hex" ? `rgb(${c[0]},${c[1]},${c[2]})` : hex;
  loupeLive = true;
  placeLoupe();
}

// ---- Zoom ----
// The magnification is an expert setting, but nobody looks there mid-pick: so the
// overlay owns it too: wheel, or + / - for anyone without one. The last value is
// written back to loupeZoom (debounced), so the next pick starts where this one ended
// and the expert slider stays the single source of truth.
const clampZoom = (z) => Math.min(ZOOM_MAX, Math.max(ZOOM_MIN, Math.round(z)));
let zoomSave = 0;
function saveZoom() {
  if (!zoomSave) return;
  clearTimeout(zoomSave);
  zoomSave = 0;
  invoke("set_ui_value", { key: "loupeZoom", value: pickZoom }).catch(() => {});
}
function setZoom(z) {
  const n = clampZoom(z);
  if (!pickMode || n === pickZoom) return;
  pickZoom = n;
  readZoom.textContent = `${n}×`;
  queueLoupe();
  if (zoomSave) clearTimeout(zoomSave);
  zoomSave = setTimeout(saveZoom, 400);
}
let wheelAcc = 0;
window.addEventListener(
  "wheel",
  (e) => {
    if (!pickMode || pickBusy) return;
    e.preventDefault();
    wheelAcc += Math.sign(-e.deltaY) * Math.min(1, Math.abs(e.deltaY) / 50);
    const step = Math.trunc(wheelAcc);
    if (!step) return;
    wheelAcc -= step;
    setZoom(pickZoom + step);
  },
  { passive: false }
);

// Park the loupe next to the picked point, flipping to the other side rather than
// running off the desktop.
function placeLoupe() {
  const p = toCss(cur.x, cur.y, 1, 1);
  loupe.classList.remove("hidden");
  dot.classList.remove("hidden");
  dot.style.left = `${p.x}px`;
  dot.style.top = `${p.y}px`;
  const GAP = 20;
  const w = loupe.offsetWidth, h = loupe.offsetHeight;
  let lx = p.x + GAP;
  let ly = p.y + GAP;
  if (lx + w > window.innerWidth - 6) lx = p.x - GAP - w;
  if (ly + h > window.innerHeight - 6) ly = p.y - GAP - h;
  loupe.style.left = `${Math.max(6, lx)}px`;
  loupe.style.top = `${Math.max(6, ly)}px`;
}

// Render the last-5 strip. Rebuilt from scratch on every change: 5 buttons is
// cheap, no need for incremental diffing.
function renderHistory() {
  historyEl.innerHTML = "";
  historyEl.classList.toggle("hidden", !pickMode || pickHistory.length === 0);
  for (const hex of pickHistory) {
    // The history arrives as #rrggbb; the swatch still needs the channels to render the
    // value in whatever notation the expert menu is set to. Anything else reads as black.
    const [r, g, b] = hexToRgb(hex) || [0, 0, 0];
    const btn = document.createElement("button");
    btn.type = "button";
    btn.className = "pick-history-item";
    btn.style.background = hex;
    btn.title = formatColor(pickFmt, r, g, b);
    btn.setAttribute("aria-label", btn.title);
    // Both mouse events must stop here: mousedown would otherwise arm a selection
    // drag, mouseup would otherwise fire pickHere() for whatever the crosshair is
    // currently over (the window-level pick handlers, above).
    btn.addEventListener("mousedown", (e) => e.stopPropagation());
    const copySwatch = async () => {
      try {
        // Check the return value too: a resolved false (write rejected) must
        // not flash "copied" any more than a thrown error would.
        const ok = await invoke("copy_text", { text: formatColor(pickFmt, r, g, b) });
        if (ok) {
          btn.classList.add("copied");
          setTimeout(() => btn.classList.remove("copied"), 250);
        }
      } catch { /* clipboard write failed: nothing to show inside this overlay */ }
    };
    btn.addEventListener("mouseup", (e) => { e.stopPropagation(); copySwatch(); });
    // Tab-focus plus Enter or Space arrives as a click without a pointer (detail 0); a mouse
    // click already copied on mouseup.
    btn.addEventListener("click", (e) => { e.stopPropagation(); if (e.detail === 0) copySwatch(); });
    historyEl.appendChild(btn);
  }
}

// Copy the picked colour. The backend re-samples the frozen image at this exact
// pixel and owns the clipboard write: nothing is stored as a prompt or in the
// copy history.
async function pickHere() {
  if (pickBusy || !cur) return;
  pickBusy = true;
  const tok = sessionSeq;
  saveZoom(); // the overlay is about to close; a pending debounce would be lost
  try {
    // The backend records the picked colour in its own history (it is the side that
    // knows what really reached the clipboard); the next session reads it back.
    await invoke("pick_color", { x: cur.x, y: cur.y });
  } catch (err) {
    if (tok !== sessionSeq) return; // cancelled: a newer session owns the state now
    pickBusy = false;
    if (snipErrorText(err, T) === null) return;
    showError(T.pickFailed); // a color-pick failure, not a window-capture one
  }
}

// Text for a failed recorder-target pick: translated, never the raw backend string.
function targetPickErrorText(err) {
  return snipTx ? snipErrMessage(err, snipTx, "snip") : T.pickFailed;
}

// Text for a failed capture: a specific message for the one cause worth naming (no
// OCR language installed), undefined for the generic failure text, null when the
// session was cancelled underneath the capture (nothing to report).
function snipErrorText(err, T) {
  const msg = String((err && err.message) || err);
  if (msg === "cancelled") return null;
  return msg === "ocr-no-language" ? T.ocrNoLang : undefined;
}

// Topmost window of the z-ordered list that contains an image-space point, or null.
// The list carries each window's visible frame (title bar and borders included).
function pickWindow(list, p) {
  for (const w of list) {
    if (p.x >= w.x && p.x < w.x + w.width && p.y >= w.y && p.y < w.y + w.height) return w;
  }
  return null;
}

// Topmost window under a CSS point; returns its id, CSS rect and image rect.
function windowAt(cssX, cssY) {
  const w = pickWindow(windows, toImg(cssX, cssY));
  return w ? { id: w.id, css: toCss(w.x, w.y, w.width, w.height), img: w } : null;
}

// Process at most once per frame: mousemove fires far faster than the screen
// refreshes, so coalescing keeps the overlay smooth on large desktops.
let lastMove = null, moveRaf = 0;
function onMove() {
  moveRaf = 0;
  const e = lastMove;
  if (!e || busy) return;
  if (start) {
    const x = Math.min(start.x, e.clientX);
    const y = Math.min(start.y, e.clientY);
    const w = Math.abs(e.clientX - start.x);
    const h = Math.abs(e.clientY - start.y);
    setRegion(x, y, w, h, 0);
    const a = toImg(x, y), b = toImg(x + w, y + h);
    sizeLabel.textContent = `${Math.round(b.x - a.x)} × ${Math.round(b.y - a.y)}`;
    // The label normally sits above the box; with no room above it moves inside.
    sizeLabel.classList.toggle("inside", y < 27);
    return;
  }
  const win = windowAt(e.clientX, e.clientY);
  if (win) { sizeLabel.textContent = ""; setRegion(win.css.x, win.css.y, win.css.w, win.css.h, WIN_RADIUS); }
  else fullDim();
}
window.addEventListener("mousemove", (e) => {
  // Picking runs on the loupe's own scheduler, which redraws the readout too.
  if (pickMode) { pendingMove = { x: e.clientX, y: e.clientY }; queueLoupe(); return; }
  lastMove = e;
  if (!moveRaf) moveRaf = requestAnimationFrame(onMove);
});

window.addEventListener("mousedown", (e) => {
  if (e.button !== 0 || busy) return;
  if (pickMode) return; // picking has no drag; the release does the work
  hint.textContent = T.hint;
  hint.classList.remove("error");
  start = { x: e.clientX, y: e.clientY };
  hint.classList.add("hidden");
  sizeLabel.textContent = "";
  setRegion(e.clientX, e.clientY, 0, 0, 0);
});

window.addEventListener("mouseup", async (e) => {
  if (recordMode) {
    if (e.button !== 0 || !start || busy) return;
    const s = start;
    start = null;
    const x = Math.min(s.x, e.clientX);
    const y = Math.min(s.y, e.clientY);
    const w = Math.abs(e.clientX - s.x);
    const h = Math.abs(e.clientY - s.y);
    busy = true;
    const tok = sessionSeq;
    try {
      // A click (no real drag): a window under it records that window, empty
      // desktop/taskbar records that whole monitor: same semantics as the
      // screenshot overlay's own click-vs-drag rule.
      if (w < MIN_REGION || h < MIN_REGION) {
        const win = windowAt(s.x, s.y);
        if (win) {
          await invoke("recorder_target_picked", { kind: "window", id: win.id, x: 0, y: 0, width: 0, height: 0 });
        } else {
          const p = toImg(s.x, s.y);
          await invoke("recorder_target_picked", {
            kind: "monitor", id: 0,
            x: Math.round(p.x + originX), y: Math.round(p.y + originY), width: 1, height: 1,
          });
        }
      } else {
        const a = toImg(x, y), b = toImg(x + w, y + h);
        await invoke("recorder_target_picked", {
          kind: "region", id: 0,
          x: Math.round(a.x + originX), y: Math.round(a.y + originY),
          width: Math.round(b.x - a.x), height: Math.round(b.y - a.y),
        });
      }
    } catch (err) {
      if (tok !== sessionSeq) return;
      busy = false;
      if (snipErrorText(err, T) !== null) showError(targetPickErrorText(err));
    }
    return;
  }
  if (pickMode) {
    if (e.button !== 0) return;
    // `cur` already tracks the pointer once it has moved (or an arrow key aimed it);
    // a click that follows neither still has to take the pixel under the pointer,
    // never the seed the session started on.
    if (!curPicked) { const p = toImg(e.clientX, e.clientY); setCur(Math.floor(p.x), Math.floor(p.y)); }
    pickHere();
    return;
  }
  if (e.button !== 0 || !start || busy) return;
  const s = start;
  start = null;
  const x = Math.min(s.x, e.clientX);
  const y = Math.min(s.y, e.clientY);
  const w = Math.abs(e.clientX - s.x);
  const h = Math.abs(e.clientY - s.y);
  // A click (no real drag) on a window captures that window's own content.
  if (w < MIN_REGION || h < MIN_REGION) {
    const win = windowAt(s.x, s.y);
    if (win) {
      busy = true;
      const tok = sessionSeq;
      try {
        await invoke("capture_window", { id: win.id });
      } catch (err) {
        if (tok !== sessionSeq) return; // cancelled: a newer session owns busy now
        busy = false;
        const msg = snipErrorText(err, T);
        if (msg !== null) showError(msg);
      }
    } else {
      hint.classList.remove("hidden");
      fullDim();
    }
    return;
  }
  const a = toImg(x, y), b = toImg(x + w, y + h);
  busy = true;
  const tok = sessionSeq;
  try {
    await invoke("capture_region", {
      index: IDX,
      x: Math.round(a.x),
      y: Math.round(a.y),
      width: Math.round(b.x - a.x),
      height: Math.round(b.y - a.y),
    });
  } catch (err) {
    if (tok !== sessionSeq) return;
    busy = false;
    // A bare "something failed" is exactly wrong for this one cause: no
    // OCR language installed at all. The overlay itself has no reach into the
    // main window's #ocr-langs-modal, so this stays a specific, honest message
    // rather than a generic retry hint; the overlay stays open either way.
    const msg = snipErrorText(err, T);
    if (msg !== null) showError(msg);
  }
});

// Arrow keys nudge the picked pixel by exactly one PHYSICAL pixel: the precision
// the mouse cannot give on a scaled monitor. The OS cursor is hidden while picking,
// so the crosshair we draw is the only pointer and it follows the keys.
const NUDGE = { ArrowLeft: [-1, 0], ArrowRight: [1, 0], ArrowUp: [0, -1], ArrowDown: [0, 1] };
const ZOOM_KEYS = { "+": 1, "=": 1, "-": -1, _: -1 };
window.addEventListener("keydown", (e) => {
  // Escape always cancels, also while a capture is in flight: the backend drops that
  // capture's result and removes anything it already wrote.
  if (e.key === "Escape") { saveZoom(); invoke("snip_cancel").catch(() => {}); return; }
  if (!pickMode || pickBusy) return;
  const d = NUDGE[e.key];
  const zk = ZOOM_KEYS[e.key];
  if (d && cur) {
    e.preventDefault();
    setCur(cur.x + d[0], cur.y + d[1]);
  } else if (zk) {
    e.preventDefault();
    setZoom(pickZoom + zk);
  } else if (e.key === "Enter" || e.key === " ") {
    // A focused history swatch takes the key itself (its click copies that swatch).
    if (e.target && e.target.closest && e.target.closest(".pick-history-item")) return;
    e.preventDefault();
    pickHere();
  }
});
window.addEventListener("contextmenu", blockNativeContextMenu);
