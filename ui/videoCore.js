// Video editor core: constants, the editor state, texts, theme, helpers and the operation list.
import { copyTextChecked, orderedInvoke, resolveLang } from "./floatShared.js";
import { withShortcut as withShortcutRaw, rowsForScope as rowsForScopeRaw, buildShortcutRows, openShortcutsOverlay, closeShortcutsOverlay } from "./shortcuts.js";
import { applyFloatTheme } from "./floattheme.js";
import { APP_NAME } from "./brand.js";
import { errMessageLogged } from "./errors.js";
import { LANGS, fullTexts, loadLang } from "./i18n.js";
import { createColorPop } from "./colorpop.js";
import { initDialogs } from "./dialog.js";
import { HELP_SKETCHES } from "./helpSketches.js";


// Frameless window: the title is invisible in the app but shows in the Alt-Tab
// switcher, so it comes from the brand rather than a hardcoded English word.
document.title = APP_NAME;

export const { convertFileSrc } = window.__TAURI__.core;
export const invoke = orderedInvoke;
export const { listen } = window.__TAURI__.event;
const { getCurrentWebviewWindow } = window.__TAURI__.webviewWindow;

export const appWin = getCurrentWebviewWindow();
export const $ = (id) => document.getElementById(id);
// The shared confirm dialog; this window never offers a copy-to-clipboard prompt,
// so its toast hook stays empty.
initDialogs({ t, toast: () => {} });
// The shared custom-colour popup (see colorRow()).
export const { el: colorPop, open: openColorPop, close: closeColorPop } = createColorPop();

// ---------------------------------------------------------------- constants

// Export progress arrives on the same event the recording converter uses.
export const EXPORT_PROGRESS_EVENT = "recording-convert-progress";

export const SPEED_STEPS = [0.25, 0.5, 1, 1.5, 2, 4];
export const ZOOM_MIN_PX_PER_S = 0.01;   // lets a fit show the whole clip, up to many hours, in any window width
export const ZOOM_MAX_PX_PER_S = 600;    // ~1.7ms per pixel: far past frame accuracy
export const MAX_TRACK_PX = 12000;       // canvas/DOM ceiling for the timeline strip
export const THUMB_PX = 96;              // target width of one filmstrip thumbnail
export const WAVE_BUCKET_MAX = 2000;
// Remaining time stays hidden below this percent and for this many seconds.
export const ETA_MIN_PCT = 10;
export const ETA_MIN_SECS = 20;
// Arrow-key overlay nudge step while Shift is held.
export const NUM_FIELD_BIG_STEP = 10;
const UNDO_MAX_DEFAULT = 40;      // undo steps kept
export const MIN_CLIP_MS = 100;          // shortest trim/cut range that still means something
export const RECT_MIN_PX = 16;           // smallest draggable rectangle, in source pixels
// Colour choices offered for text and frame overlays; a custom colour goes through the shared
// popup (colorRow()'s "custom" swatch), never a second picker.
export const OVERLAY_COLORS = ["#ffffff", "#000000", "#ef4444", "#f59e0b", "#22c55e", "#3b82f6", "#a855f7", "#ec4899"];
export const FONT_FILES = [
  ["segoeui", "segoeui.ttf"],
  ["arial", "arial.ttf"],
  ["arialbd", "arialbd.ttf"],
  ["consola", "consola.ttf"],
  ["georgia", "georgia.ttf"],
];
// Font names are proper names and stay untranslated.
export const FONT_LABELS = {
  segoeui: "Segoe UI", arial: "Arial", arialbd: "Arial Bold", consola: "Consolas", georgia: "Georgia",
};
// The live preview draws text with the browser's own font shaping (drawtext's fontfile is only
// reachable by ffmpeg at export time), so each id gets the closest real CSS family.
export const FONT_CSS = {
  segoeui: '"Segoe UI", sans-serif', arial: "Arial, sans-serif", arialbd: "Arial, sans-serif",
  consola: "Consolas, monospace", georgia: "Georgia, serif",
};
export const EXPORT_KBPS = { high: 12000, small: 4000, lossless: null };

// GIF never carries sound. Every format key is also the file extension it writes.
export const SILENT_FORMATS = new Set(["gif"]);
export const formatExt = (fmt) => fmt;
// A chosen destination path with only its extension swapped: the folder and file name stay.
export const withExtension = (path, ext) => `${String(path).replace(/\.(mp4|m4v|mov|mkv|webm|avi|wmv|gif)$/i, "")}.${ext}`;
// A length above which a GIF tends to balloon in size: shown as a warning, never enforced.
export const SILENT_FORMAT_LENGTH_WARN_MS = 10000;
// ---------------------------------------------------------------- state

// Populated once the boot IIFE fetches it; read by numberInput() and the wheel-toggle setup
// so both agree with applySettings() on the numFieldWheel flag.
export let settings = null;

// The largest number of extra video sources (overlays and sections combined)
// one project may add.
export const EXTRA_CLIPS_MAX = 10;

// The mic track starts muted (the recording itself is untouched); one click on ve-mute-mic
// mixes it in.
export const defaultAudio = () => ({ sys: { mute: false, vol: 100 }, mic: { mute: true, vol: 100 } });

export const VE = {
  src: "",
  originDir: "", // set only for a copy of a file opened for editing from outside the app
  overlayPath: "", // the camera take recorded beside this source, kept so a reload can add it again
  themePushed: false,   // a pushed theme is newer than the answer the boot read waits for
  probe: null,          // RecordingProbe, or a locally guessed one without ffmpeg
  ffmpeg: true,         // false once a call reported "ffmpeg-missing"
  dur: 0,               // source duration in ms
  fps: 30,
  w: 0,
  h: 0,
  pendingScaleKey: null, // a scale preset waiting on VE.w/VE.h from applyProbe()
  scaleDefaultKey: "", // the saved default export scale, re-armed for every loaded source
  ops: [],
  redo: [],
  floor: 0,             // undo may not walk back past this index
  undoMax: UNDO_MAX_DEFAULT,
  numFieldStep: 1,      // arrow-key overlay nudge step
  sel: null,            // { a, b } selection on the source timeline, in ms
  selOv: null,          // id of the overlay currently being edited
  ovFields: {},         // key -> { input, getValue } for the open overlay editor,
                         // filled by renderOverlayEditor(); lets a value commit
                         // refresh the panel's OTHER fields without rebuilding it
  liveEls: new Map(),   // overlay id -> its live-preview DOM node, reused across
                         // frames instead of rebuilt (see renderOverlayLive)
  zoom: 20,             // timeline pixels per second
  playhead: 0,          // ms on the source timeline
  drag: null,           // active pointer gesture on the preview or the timeline
  keepPitch: true,      // the "Keep pitch" switch while no speed edit carries it
  audio: defaultAudio(),
  hasSys: true,
  hasMic: false,
  // The recording's key-overlay sidecar (events/gaps/hold_ms), or null when none was captured;
  // loaded in loadRecording().
  keySidecar: null,
  // What the keyboard layout prints on its character keys, read with the sidecar.
  keyChars: {},
  // The source file's size/mtime as of the last successful load or save, stamped once per
  // loadRecording(). edit_state matches on this exact triple and it is never re-stat'd
  // mid-session, so a transient touch elsewhere cannot invalidate it.
  editStateSize: 0,
  // A stored draft the restore question neither continued nor dropped.
  draftKept: false,
  // Size of the file on disk, what the "Small" quality measures its bit rate by. 0 = unknown.
  srcBytes: 0,
  editStateMtime: 0,
  loadGen: 0,           // bumped on every loadRecording() call; a stale call's
                         // own late-arriving results check this before applying
  strip: [],            // filmstrip thumbnail paths
  stripCount: 0,
  stripAsked: null,     // the filmstrip run still going
  peaks: { 0: null, 1: null },
  baseOps: [],          // the ops a freshly loaded source starts with
  exporting: false,
  dirty: false,         // ops changed since the last successful export
  rev: 0,               // counts every ops change; an export compares it with its start value
  lastExport: "",       // path of the file the last export produced
  destOverride: null,   // a full path picked via "Save as…" or typed by hand
  destDir: "",          // remembered folder from "Export to…", persisted across videos
  exportNameOverride: null, // a plain file name typed into ve-export-name
  // Spatial zoom/pan of the preview picture itself, distinct from `zoom` (the timeline's pixels
  // per second). 1 = fit-to-stage; panPx is a CSS-pixel offset applied on top of the fit scaling.
  previewZoom: 1,
  panPx: { x: 0, y: 0 },
  // Fixed editor defaults. applySettings() only overrides the overlay values
  // the editor remembers from the last use.
  zoomStepFactor: 1.2,
  zoomMax: 8,
  ovColorDefault: "#ffffff",
  ovTextColorDefault: "#ffffff",
  ovFrameColorDefault: "#ffffff",
  ovDupOffsetPx: 16,
  ovTextOutlineDefault: 3,
  ovKeysActiveColorDefault: "#3fa7ff",
  ovKeysOpacityDefault: 100,
  ovVideoVolumeDefault: 0,
  fadeMsDefault: 500,
  ovFontDefault: "segoeui",
  defaultPanel: "edit",
  ovPixelateBlockDefault: 16,
  ovPixelateShapeDefault: "rect",
  ovSpotlightDimDefault: 0.6,
  ovSpotlightShapeDefault: "rect",
  ovImageOpacityDefault: 100,
  snapOn: true,
  snapTolPx: 6,
  guide: null,
};

export let TXT_READY = false;
let TX = null; // the text lookup, set once the language has loaded
export let LANG = "en";
// Resolves once loadTexts() has landed, so a modal built entirely at open time can wait for
// real strings instead of showing raw i18n keys.
export let textsReady = null;

// English is fetched at once as the fallback; the active language follows once
// settings arrive.
loadLang("en");

// ---------------------------------------------------------------- i18n

// Same contract as everywhere else: {app} stands for the product name, and a
// missing key falls back to English, then to the key itself.
export function t(key) {
  return TX ? TX(key) : key;
}

// Same binding trick core.js uses: shortcuts.js has no i18n state of its own,
// so every call here is closed over this window's own t()/LANG.
export const withShortcut = (el, action) => withShortcutRaw(el, action, t, LANG);
const shortcutRows = (scope) => rowsForScopeRaw(scope, t, LANG);

// Re-reads the labels of the minimize and maximize buttons; set once the bar is wired.
export let syncWinButtons = null;

// Counts loadTexts calls so a slower language import cannot overwrite a newer one.
let textsSeq = 0;
export async function loadTexts(settings) {
  const lang = resolveLang(settings?.language, LANGS);
  const seq = ++textsSeq;
  const { tx } = await fullTexts(lang);
  if (seq !== textsSeq) return;
  LANG = lang;
  TX = tx;
  TXT_READY = true;
  textsApplied();
}

// ---------------------------------------------------------------- theme

// The window uses main.css's token set, so a custom theme has to reach THOSE
// variables. applyFloatTheme sets the data-theme attribute every window needs;
// the token mapping below is the main-window half of the same job.
const THEME_VARS = ["bg", "surface", "surface-2", "fg", "muted", "border", "accent", "accent-fg", "danger"];
export const HEX_RE = /^#[0-9a-fA-F]{6}$/;

export function applyTheme(theme, vars) {
  applyFloatTheme(theme, vars);
  const style = document.documentElement.style;
  for (const key of THEME_VARS) style.removeProperty(`--${key}`);
  for (const [key, value] of Object.entries(vars || {})) {
    if (THEME_VARS.includes(key) && HEX_RE.test(value)) style.setProperty(`--${key}`, value);
  }
}

// ---------------------------------------------------------------- helpers

export const clamp = (v, lo, hi) => Math.min(hi, Math.max(lo, v));
export const even = (v) => Math.max(0, Math.round(v / 2) * 2);
export const pad = (n, w) => String(n).padStart(w, "0");

export function fmtTime(ms) {
  const v = Math.max(0, Math.round(ms));
  const m = Math.floor(v / 60000);
  const s = Math.floor((v % 60000) / 1000);
  return `${pad(m, 2)}:${pad(s, 2)}.${pad(v % 1000, 3)}`;
}

// Shows or hides the collapsible "technical details" row under the export status line; an
// empty `raw` (a non-ffmpeg error, or success) hides it.
export function showExportErrorDetails(raw) {
  const box = $("ve-export-error-details");
  box.classList.toggle("hidden", !raw);
  box.open = false;
  $("ve-export-error-raw").textContent = raw || "";
}
$("ve-export-error-copy").addEventListener("click", () => {
  copyTextChecked(invoke, $("ve-export-error-raw").textContent).then(() => toast(t("copied"))).catch((err) => toast(errMessageLogged(err, t, "video")));
});

// Accepts "mm:ss.mmm", "ss.mmm" and a bare number of seconds: whichever the
// user happens to type. Anything unreadable returns null so the caller can keep
// the previous value instead of jumping to zero.
export function parseTime(text) {
  const s = String(text || "").trim().replace(",", ".");
  if (!s) return null;
  const m = s.match(/^(?:(\d+):)?(\d+(?:\.\d+)?)$/);
  if (!m) return null;
  const mins = m[1] ? Number(m[1]) : 0;
  const sec = Number(m[2]);
  if (!Number.isFinite(mins) || !Number.isFinite(sec)) return null;
  return Math.round(mins * 60000 + sec * 1000);
}

// The frame on screen at this time, counted from zero; the very end still shows the last one.
// The small offset keeps a frame edge of a broken frame rate in its own frame.
export function frameOf(ms) {
  const last = Math.max(0, Math.ceil((VE.dur / 1000) * VE.fps - 0.01) - 1);
  return Math.min(Math.floor((ms / 1000) * VE.fps + 0.01), last);
}
export const frameMs = () => 1000 / (VE.fps || 30);

// This window's toast stays longer than the main window's (the editor reports export
// and file problems here, which take longer to read); one zoom key press scales the
// timeline by this factor.
const VE_TOAST_MS = 2600;
export const TIMELINE_ZOOM_STEP = 1.4;
let toastTimer = 0;
export function toast(message) {
  const el = $("ve-toast");
  el.textContent = message;
  el.classList.remove("hidden");
  clearTimeout(toastTimer);
  toastTimer = setTimeout(() => el.classList.add("hidden"), VE_TOAST_MS);
}

// The help dialog: a section list on the left, the text of the chosen section on the right.
// The last section is the shortcut overview, filled straight from SHORTCUTS.
const HELP_SECTIONS = ["nav", "cut", "edit", "ov", "export", "keys"];
const HELP_KEYS = {
  nav: ["veHelpNavTitle", "veHelpNavBody"], cut: ["veHelpCutTitle", "veHelpCutBody"],
  edit: ["veHelpEditTitle", "veHelpEditBody"], ov: ["veHelpOvTitle", "veHelpOvBody"],
  export: ["veHelpExportTitle", "veHelpExportBody"], keys: ["veHelpKeysTitle", "veHelpKeysBody"],
};
// A section with a sketch shows it after its first paragraph.
const HELP_SECTION_SKETCH = { nav: "videoEditorLayout", cut: "videoTrimCut" };
let helpSection = "nav";

// Fills a help paragraph from its translated text. A control's name sits in the text as [[Name]]
// and becomes a chip (.ve-help-ui) so it reads as a button; everything else is plain text. The
// pieces are DOM nodes built from the text, never parsed as HTML.
export function appendHelpText(parent, text) {
  const mark = /\[\[(.+?)\]\]/g;
  let from = 0;
  let hit;
  while ((hit = mark.exec(text))) {
    if (hit.index > from) parent.appendChild(document.createTextNode(text.slice(from, hit.index)));
    const chip = document.createElement("span");
    chip.className = "ve-help-ui";
    chip.textContent = hit[1];
    parent.appendChild(chip);
    from = hit.index + hit[0].length;
  }
  if (from < text.length) parent.appendChild(document.createTextNode(text.slice(from)));
}

export function renderHelp() {
  const list = $("shortcuts-modal-list");
  if (!list) return;
  list.innerHTML = "";
  document.querySelectorAll("#ve-help-nav .ve-help-tab").forEach((b) => {
    const on = b.dataset.help === helpSection;
    b.classList.toggle("active", on);
    b.setAttribute("aria-selected", on ? "true" : "false");
    b.tabIndex = on ? 0 : -1;
  });
  const [titleKey, bodyKey] = HELP_KEYS[helpSection];
  const h = document.createElement("h3");
  h.className = "ve-help-h";
  h.textContent = t(titleKey);
  list.appendChild(h);
  t(bodyKey).split("\n\n").forEach((para, i) => {
    const p = document.createElement("p");
    p.className = "ve-help-p";
    appendHelpText(p, para);
    list.appendChild(p);
    const sketch = i === 0 && HELP_SKETCHES[HELP_SECTION_SKETCH[helpSection]];
    if (sketch) {
      const fig = document.createElement("div");
      fig.className = "help-sketch";
      fig.innerHTML = sketch(t);
      list.appendChild(fig);
    }
  });
  if (helpSection === "keys") {
    const rows = document.createElement("div");
    rows.className = "shortcuts-list ve-help-keys";
    buildShortcutRows(rows, shortcutRows("videoEditor"));
    list.appendChild(rows);
  }
  list.scrollTop = 0;
}
export function setHelpSection(id, focusTab) {
  if (!HELP_KEYS[id]) return;
  helpSection = id;
  renderHelp();
  if (focusTab) document.querySelector(`#ve-help-nav .ve-help-tab[data-help="${id}"]`)?.focus();
}
export function openShortcutsModal() {
  helpSection = "nav";
  renderHelp();
  openShortcutsOverlay($("shortcuts-modal"));
  document.querySelector("#ve-help-nav .ve-help-tab.active")?.focus();
}
export function closeShortcutsModal() {
  closeShortcutsOverlay($("shortcuts-modal"));
}
// Arrow keys, Home and End move between the sections while a section button has the focus.
export function helpNavKey(e) {
  if (!e.target.closest?.(".ve-help-tab")) return;
  const step = { ArrowDown: 1, ArrowRight: 1, ArrowUp: -1, ArrowLeft: -1 }[e.key];
  let i = HELP_SECTIONS.indexOf(helpSection);
  if (step) i = (i + step + HELP_SECTIONS.length) % HELP_SECTIONS.length;
  else if (e.key === "Home") i = 0;
  else if (e.key === "End") i = HELP_SECTIONS.length - 1;
  else return;
  e.preventDefault();
  setHelpSection(HELP_SECTIONS[i], true);
}

export const videoEl = $("ve-video");
export function assignSettings(v) {
  settings = v;
  globalThis.document?.body?.classList.toggle("noflag-animations", v?.ui_flags?.animations === false);
}
export function assignTextsReady(v) { textsReady = v; }
export function assignSyncWinButtons(v) { syncWinButtons = v; }
let textsApplied = () => {};
export function onTextsApplied(fn) { textsApplied = fn; }
