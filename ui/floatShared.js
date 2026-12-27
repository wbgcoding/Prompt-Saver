// Shared by the always-on-top floating windows (pill, folder, launcher, snip overlay) and,
// for the drag-out helper, by the main window: constants and helpers that would otherwise
// drift into near-duplicate copies.
import { placePopover } from "./popover.js";
import { errMessageLogged } from "./errors.js";
import { confirmDialog } from "./dialog.js";
import { COOLDOWN_MS, AUTO_PASTE_DELAY_MS_DEFAULT, dblClickMs, COPY_SOUND_VOLUME_DEFAULT } from "./copyDefaults.js";

export const COPIED_MS = 900; // "copied!" tile/pill flash duration
export const UNLOCK_POLL_MS = 2000; // how often a window with a locked entry asks for the vault
export const RING_MIN = 8;    // smallest resize-ring thickness (px)
export const RING_MAX = 60;   // largest resize-ring thickness (px)
const DRAG_OUT_MODS = { ctrl: "ctrlKey", alt: "altKey", shift: "shiftKey" };
// The key that arms a drag into another app when none is stored. Alt, not Ctrl: Ctrl at a drop
// on a view tab already means "copy there", and a stored choice always wins over this.
export const DRAG_OUT_DEFAULT = "alt";
export const dragOutModKey = (v) => DRAG_OUT_MODS[Object.hasOwn(DRAG_OUT_MODS, v) ? v : DRAG_OUT_DEFAULT];
// "Copied!" text size: the share of the size that fits the tile or button.
// A stored level outside the list reads as large.
export const COPY_SIZE_FACTORS = { small: 0.6, medium: 0.8, large: 1 };
export const normCopySizeLevel = (v) => (Object.hasOwn(COPY_SIZE_FACTORS, v) ? v : "large");
// Window-wide contextmenu handler: blocks the native menu everywhere except in text fields,
// where cut, copy and paste stay available.
export function blockNativeContextMenu(e) {
  const t = e.target;
  if (t instanceof Element && t.closest('input:not([type=button]):not([type=checkbox]):not([type=range]),textarea,[contenteditable="true"]')) return;
  e.preventDefault();
}
// Shrinks an already fitted font size to the chosen level, never below 10 px
// and never above the fitted size.
export function applyCopySizeLevel(el, level) {
  const factor = COPY_SIZE_FACTORS[normCopySizeLevel(level)];
  if (factor >= 1) return;
  const px = parseFloat(el.style.fontSize);
  if (px > 0) el.style.fontSize = `${Math.min(px, Math.max(10, Math.round(px * factor)))}px`;
}
// The formats a recording or an export can be written as; each key is also the
// file extension. A stored choice outside the list (an old install) reads as MP4.
export const VIDEO_FORMATS = ["mp4", "webm", "gif", "avi"];
export const normRecFormat = (v) => (VIDEO_FORMATS.includes(v) ? v : "mp4");
// i18n key of a format's option label.
export const videoFormatLabelKey = (f) => "optRecFormat" + f[0].toUpperCase() + f.slice(1);
// Fills a format <select> from the list, so the markup never keeps its own copy.
export function fillVideoFormatSelect(select) {
  const names = { mp4: "MP4", webm: "WebM", gif: "GIF", avi: "AVI" };
  select.replaceChildren(...VIDEO_FORMATS.map((f) => {
    const o = document.createElement("option");
    o.value = f;
    o.textContent = names[f];
    o.dataset.i18n = videoFormatLabelKey(f);
    return o;
  }));
}
// Formats whose encoder has no lossless mode: the export dialogs offer "Lossless" disabled
// for them and a selection of it falls back to High.
export const NO_LOSSLESS_FORMATS = new Set(["avi"]);
// Keeps the quality <select> in step with the format <select>. True when it had to move the
// selection off "Lossless".
export function syncQualityToFormat(formatSel, qualitySel) {
  const blocked = NO_LOSSLESS_FORMATS.has(formatSel.value);
  const option = [...qualitySel.options].find((o) => o.value === "lossless");
  if (option) option.disabled = blocked;
  if (!blocked || qualitySel.value !== "lossless") return false;
  qualitySel.value = "high";
  return true;
}
// The one folder glyph. Pill folders, grid folders and view groups are three separate
// mechanisms underneath but read as one idea, so this single drawing serves the pill-folder
// rename dialog and the grid-folder and view-group "ungroup" and "group into a folder"
// entries.
export const FOLDER_SVG = '<svg viewBox="0 0 24 24" aria-hidden="true"><path fill="none" stroke="currentColor" stroke-width="1.8" stroke-linejoin="round" d="M3 6.5A1.5 1.5 0 0 1 4.5 5h4.2l2 2.4h8.8A1.5 1.5 0 0 1 21 8.9v9.6a1.5 1.5 0 0 1-1.5 1.5h-15A1.5 1.5 0 0 1 3 18.5Z"/></svg>';

// The placeholder pattern, the one copy: promptVars.js imports it. A token is `{?` plus
// a body that starts with a letter, digit, `_` or `@` and holds no `}` or newline; the
// self-filling reserved names (written with an `@`) match it too. A bare `{?}`, `{? x}`
// or `{?>` is not a placeholder, and neither is a JSON or code brace.
export const VAR_RE = /\{\?([\p{L}\p{N}_@][^}\n]{0,199})\}/gu;

// True when copying this text has to go through the main window, which asks for the
// placeholders and fills the reserved names: the text (or any rotation entry in `variants`)
// carries a placeholder token. search() ignores the global flag's lastIndex, so the shared
// pattern can be tested repeatedly.
export const needsMainWindowCopy = (text, variants = []) =>
  [text, ...(variants || [])].some((s) => typeof s === "string" && s.search(VAR_RE) >= 0);

// A prompt placeholder reads as [name] wherever raw prompt text is previewed (library and
// history rows, search hits, the quick launcher). The label is the part before an equals sign
// or a bar, and a reserved name loses its leading @. A token with no usable name stays as
// typed.
export function varPreview(text) {
  return String(text ?? "").replace(VAR_RE, (whole, body) => {
    const label = body.split(/[=|]/)[0].trim().replace(/^@(?=.)/, "").trim();
    return label ? `[${label}]` : whole;
  });
}

// Selection follows the pointer only when it really moves. A list rebuilt or scrolled under a
// resting pointer raises mouse events too and must not take the selection from the keyboard.
// The first event after the window had no focus only notes where the pointer is.
let pointerAt = null;
globalThis.window?.addEventListener?.("blur", () => { pointerAt = null; });
export function onPointerMoved(el, fn) {
  el.addEventListener("mousemove", (e) => {
    const at = `${e.screenX},${e.screenY}`;
    const moved = pointerAt !== null && pointerAt !== at;
    pointerAt = at;
    if (moved) fn();
  });
}

// Prompt text with its Markdown marks removed, for one-line previews. Works line by line:
// fences, rules and table separator rows disappear, heading, quote and list marks lose their
// prefix, then inline marks go. A lone underscore or a star between spaces is left alone, so
// code-like prompts and snake_case names stay readable.
export function mdPlain(text) {
  const out = [];
  for (const line of String(text ?? "").split(/\r?\n/)) {
    if (/^\s*(```|~~~)/.test(line)) continue;
    if (/^\s*([-*_])(\s*\1){2,}\s*$/.test(line)) continue;
    if (/^\s*\|?\s*:?-{3,}:?\s*(\|\s*:?-+:?\s*)*\|?\s*$/.test(line)) continue;
    out.push(
      line
        .replace(/^\s{0,3}#{1,6}\s+/, "")
        .replace(/^\s*>\s?/, "")
        .replace(/^\s*([-*+]|\d+[.)])\s+(\[[ xX]\]\s+)?/, "")
        .replace(/!\[([^\]]*)\]\([^)]*\)/g, "$1")
        .replace(/\[([^\]]+)\]\([^)]*\)/g, "$1")
        .replace(/\*\*(?=\S)(.+?)(?<=\S)\*\*/g, "$1")
        .replace(/(?<!\w)__(?=\S)(.+?)(?<=\S)__(?!\w)/g, "$1")
        .replace(/~~(?=\S)(.+?)(?<=\S)~~/g, "$1")
        .replace(/(?<![\w*])\*(?=\S)([^*]*?\S)\*(?![\w*])/g, "$1")
        .replace(/`([^`]*)`/g, "$1")
    );
  }
  return out.join("\n");
}

// The copy behaviour a pill or a folder reads from the stored settings; one parser for
// both windows, defaults from copyDefaults.js.
export function readCopyPrefs(s) {
  const num = (v, d) => (v !== null && v !== "" && Number.isFinite(Number(v)) ? Number(v) : d);
  const v = s?.ui_values || {};
  const f = s?.ui_flags || {};
  return {
    cooldownMs: COOLDOWN_MS,
    apOn: f.autoPaste === true, // default off; installs that predate this are pinned on
    apEnter: f.autoPasteEnter === true,
    apDelay: num(v.autoPasteDelayMs, AUTO_PASTE_DELAY_MS_DEFAULT),
    apDblMs: dblClickMs(),
    copySoundOn: f.copySound === true, // default off
    copySoundVolume: num(v.copySoundVolume, COPY_SOUND_VOLUME_DEFAULT),
  };
}

// The click gate of a pill and of a folder member: the double-click paste window, the copy
// cooldown, the stamps taken before the await (a fast second click while the first copy is in
// flight must already see them) and the rollback when the copy fails. `copyFn()` does the
// copy and answers true (copied), false (failed) or "handoff" (the main window will copy; the
// cooldown stands, a fast second click must not paste). Resolves to "paste", "throttled",
// "copied", "handoff" or "failed".
const gateCopied = {};
const gateClicked = {};
export async function copyGate(id, copyFn, prefs) {
  const now = Date.now();
  if (prefs.apOn && gateClicked[id] && now - gateClicked[id] <= prefs.apDblMs) {
    gateClicked[id] = 0;
    return "paste";
  }
  if (prefs.cooldownMs && gateCopied[id] && now - gateCopied[id] < prefs.cooldownMs) return "throttled";
  gateCopied[id] = Date.now();
  gateClicked[id] = Date.now(); // arm the double-click paste window
  let r;
  try {
    r = await copyFn();
  } catch {
    r = false;
  }
  if (r === "handoff") {
    gateClicked[id] = 0;
    return "handoff";
  }
  if (r) return "copied";
  gateCopied[id] = 0;
  gateClicked[id] = 0; // roll back: the copy never actually happened
  return "failed";
}

// The notice for a refused auto-paste, or "" for any other failure. The two codes are the
// ones the main grid also turns into toasts.
export function pasteFailText(err, txt) {
  const code = String(err);
  if (code === "no-target") return txt.pasteNoTarget || "";
  if (code === "focus-failed") return txt.pasteFocusFail || "";
  return "";
}

// Why copy_prompt did not copy. Trying again only helps with a busy clipboard.
export function copyFailText(err, txt) {
  const code = String(err);
  if (code === "file-missing") return txt.missing;
  if (code === "could not decode image") return txt.imageUnreadable;
  return txt.copyClipboardBusy;
}

// Resolve the active UI language: the explicit setting first, the browser locale as fallback,
// matched against a list of available language codes (pass the LANGS export from i18n.js).
// Takes the list as a parameter instead of importing i18n.js, so a window that loads the
// translations lazily (the screenshot overlay) keeps doing so.
export function resolveLang(settingsLanguage, langs) {
  const pref = (settingsLanguage && settingsLanguage !== "auto"
    ? settingsLanguage
    : navigator.language || "en"
  ).toLowerCase();
  return langs.find((c) => pref.startsWith(c)) || "en";
}

// Windows path to file URI, so a drop target that understands URIs gets a usable reference.
// `?` and `#` are legal in a file name but survive encodeURI, and a receiver would read them
// as the start of a query or fragment and truncate the path.
export function fileUri(path) {
  const p = encodeURI(path.replace(/\\/g, "/")).replace(/\?/g, "%3F").replace(/#/g, "%23");
  return p.startsWith("//") ? `file:${p}` : `file:///${p}`;
}

// Keyboard focus trap for a modal's Tab handler: wraps focus at the first and last focusable
// element instead of letting it escape behind the modal. Shared by the main window's dialogs
// and the video editor's.
export function trapTabWithin(container, e) {
  const list = [...container.querySelectorAll('button, input, [tabindex]:not([tabindex="-1"]), select, textarea, a[href]')]
    .filter((el) => !el.disabled && el.offsetParent !== null && el.getAttribute("tabindex") !== "-1");
  if (!list.length) return;
  const first = list[0], last = list[list.length - 1];
  if (!container.contains(document.activeElement)) { e.preventDefault(); first.focus(); return; }
  if (e.shiftKey && document.activeElement === first) { e.preventDefault(); last.focus(); }
  else if (!e.shiftKey && document.activeElement === last) { e.preventDefault(); first.focus(); }
}

// Which built-in themes render dark, so every window can set the standard `color-scheme` CSS
// property from the active theme name. Without it a WebView2 native control not styled by our
// CSS (e.g. the video element's three-dot menu) always renders light.
const DARK_THEMES = new Set(["dark", "programmer", "neon", "cyberpunk"]);
export function themeColorScheme(theme) {
  return DARK_THEMES.has(theme) ? "dark" : "light";
}

// The "ffmpeg-download-progress" payload is { downloaded, total } (bytes), plus stage:
// "extract" once the download is complete and the archive unpacks, not a ready percentage.
// Both listeners (main window expert menu, video editor) compute the same rounded 0-100 value
// here.
export function ffmpegDownloadPct(payload) {
  const { downloaded, total } = payload || {};
  return total ? Math.min(100, Math.round((downloaded / total) * 100)) : 0;
}

// The ffmpeg download button of the expert menu and of the video editor. While a download
// runs the button shows its progress and a click cancels; a cancel is not an error. `onDone`
// runs after a finished download, `onError` gets any other failure.
const ETA_MIN_PCT = 10; // remaining time stays hidden below this percent ...
const ETA_MIN_SECS = 20; // ... and for this many seconds
let ffmpegDownloadRunning = false;
export const ffmpegDownloadActive = () => ffmpegDownloadRunning;
let ffmpegRequest = null;
export function requestFfmpegDownload(t, onError, btn = null) {
  if (!ffmpegRequest) {
    ffmpegRequest = (async () => {
      const accepted = await confirmDialog({
        title: t("ffmpegOfferTitle"),
        message: t("ffmpegOfferMsg"),
        confirmLabel: t("ffmpegOfferConfirm"),
        cancelLabel: t("cancel"),
        danger: false,
      });
      if (!accepted) return false;
      await window.__TAURI__.core.invoke("grant_ffmpeg_download_consent");
      return runFfmpegDownload(btn, { t, onError });
    })()
      .catch((err) => { onError(err); return false; })
      .finally(() => { ffmpegRequest = null; });
  }
  return ffmpegRequest;
}

export async function runFfmpegDownload(btn, { onDone, onError, t }) {
  const { invoke } = window.__TAURI__.core;
  if (ffmpegDownloadRunning) {
    invoke("cancel_ffmpeg_download").catch(() => {});
    return false;
  }
  ffmpegDownloadRunning = true;
  const label = btn?.textContent;
  const origTitle = btn?.title;
  if (btn) {
    btn.title = t("ffmpegCancelHint");
    btn.setAttribute("role", "progressbar");
    btn.setAttribute("aria-valuemin", "0");
    btn.setAttribute("aria-valuemax", "100");
  }
  const dlEta = makeEtaEstimator();
  let unlisten = () => {};
  try {
    if (btn) unlisten = await window.__TAURI__.event.listen("ffmpeg-download-progress", (e) => {
      if (e.payload?.stage === "extract") {
        btn.textContent = t("ffmpegExtracting");
        btn.removeAttribute("aria-valuenow");
        btn.setAttribute("aria-valuetext", t("ffmpegExtracting"));
        return;
      }
      const pct = ffmpegDownloadPct(e.payload);
      dlEta.feed(pct);
      const estimate = dlEta.estimate(ETA_MIN_PCT, ETA_MIN_SECS);
      const eta = formatEta(estimate, t);
      btn.textContent = t("ffmpegDownloading").replace("{pct}", String(pct)) + (eta ? ` (${eta})` : "");
      btn.setAttribute("aria-valuenow", String(pct));
      btn.setAttribute("aria-valuetext", a11yProgressText(t, pct, estimate));
    });
    await invoke("download_ffmpeg");
    await onDone?.();
    return true;
  } catch (err) {
    if (String(err) !== "cancelled") onError?.(err);
    return false;
  } finally {
    unlisten();
    ffmpegDownloadRunning = false;
    if (btn) {
      btn.textContent = label;
      btn.title = origTitle || "";
      btn.removeAttribute("role");
      btn.removeAttribute("aria-valuemin");
      btn.removeAttribute("aria-valuemax");
      btn.removeAttribute("aria-valuenow");
      btn.removeAttribute("aria-valuetext");
    }
  }
}

// "#rrggbb" (the # is optional) as [r, g, b], or null for anything else.
export function hexToRgb(hex) {
  const m = /^#?([0-9a-f]{6})$/i.exec((hex || "").trim());
  if (!m) return null;
  const n = parseInt(m[1], 16);
  return [(n >> 16) & 255, (n >> 8) & 255, n & 255];
}

// A rough "how much longer" estimate for a progress bar, shared by export, recording
// conversion and the ffmpeg download. Feed it every progress update; it keeps a short rolling
// window of percent/time pairs and turns the average rate over that window into a
// remaining-time guess, so a single stall or burst does not swing it.
export function makeEtaEstimator() {
  let samples = [];
  return {
    reset() {
      samples = [];
    },
    feed(pct, now = Date.now()) {
      samples.push({ pct, t: now });
      if (samples.length > 11) samples.shift(); // last 11 points -> 10 rate measurements
    },
    // Returns null (show nothing) once too little has run, the shown percentage has not reached
    // minPct, or what remains is not worth naming; otherwise { key, value? } for formatEta.
    estimate(minPct, minSecs) {
      if (samples.length < 2) return null;
      const last = samples[samples.length - 1];
      if (last.pct < minPct) return null;
      const rates = [];
      for (let i = 1; i < samples.length; i++) {
        const dt = (samples[i].t - samples[i - 1].t) / 1000;
        const dPct = samples[i].pct - samples[i - 1].pct;
        if (dt > 0 && dPct > 0) rates.push(dPct / dt);
      }
      if (!rates.length) return null;
      const avgRate = rates.reduce((a, b) => a + b, 0) / rates.length;
      const remainingSecs = (100 - last.pct) / avgRate;
      if (!(remainingSecs > minSecs)) return null;
      if (remainingSecs >= 3600) return { key: "etaOverHour" };
      if (remainingSecs > 120) return { key: "etaMinutes", value: Math.round(remainingSecs / 60) };
      return { key: "etaSeconds", value: Math.max(5, Math.round(remainingSecs / 5) * 5) };
    },
  };
}

// Shared by the backups list and the video editor's export size note: same rounding and
// thresholds in both places.
// French writes the octet (o, Ko, Mo, Go); every other language here writes B, KB, MB, GB.
export const sizeUnit = (unit, lang = "en") => (lang === "fr" ? unit.replace("B", "o") : unit);
export function fmtBytes(n, lang = "en") {
  if (n < 1024) return `${n} ${sizeUnit("B", lang)}`;
  // From 999.95 on a unit would be written as 1,000.0.
  if (n < 999.95 * 1024) return `${fmtNum(n / 1024, 1, lang)} ${sizeUnit("KB", lang)}`;
  // The next unit starts at 1000 of the smaller one, so a size never needs a thousands separator.
  if (n < 999.95 * 1024 * 1024) return `${fmtNum(n / 1024 / 1024, 1, lang)} ${sizeUnit("MB", lang)}`;
  return `${fmtNum(n / 1024 / 1024 / 1024, 2, lang)} ${sizeUnit("GB", lang)}`;
}

// A number with a fixed count of decimals the way the UI language writes it (decimal comma in
// German, and so on). One formatter per language and digit count; an unknown language code
// falls back to English. Only for text a person reads: a CSS value, file name or ffmpeg
// argument keeps toFixed.
const numFormats = new Map();
// A duration in the UI language's own unit spelling ("30 days", "30 Tage", "30 日"); display "long" writes every unit word out. Days are always written out ("short" becomes "long"), only "narrow" asks for the bare letter ("30 T").
// `unit` is one of day, hour, minute, second.
// The short day form is an abbreviation in German: days use the long word unless a layout asks for narrow.
const dayDisplay = (unit, display) => (unit === "day" && display === "short" ? "long" : display);
const unitFormats = new Map();
export function fmtUnit(n, unit, lang = "en", digits = 0, display = "short") {
  display = dayDisplay(unit, display);
  const key = `${lang}|${unit}|${digits}|${display}`;
  let f = unitFormats.get(key);
  if (!f) {
    const opts = { style: "unit", unit, unitDisplay: display, minimumFractionDigits: 0, maximumFractionDigits: digits };
    try { f = new Intl.NumberFormat(lang, opts); } catch { f = new Intl.NumberFormat("en", opts); }
    unitFormats.set(key, f);
  }
  return f.format(n);
}

// Just the unit word of fmtUnit ("Tage", "days"), for a number field that sits beside it.
export function fmtUnitName(n, unit, lang = "en") {
  const opts = { style: "unit", unit, unitDisplay: dayDisplay(unit, "short") };
  let f;
  try { f = new Intl.NumberFormat(lang, opts); } catch { f = new Intl.NumberFormat("en", opts); }
  return f.formatToParts(n).filter((p) => p.type === "unit").map((p) => p.value).join("").trim();
}

export function fmtNum(n, digits = 0, lang = "en") {
  const key = `${lang}|${digits}`;
  let f = numFormats.get(key);
  if (!f) {
    const opts = { minimumFractionDigits: digits, maximumFractionDigits: digits };
    try { f = new Intl.NumberFormat(lang, opts); } catch { f = new Intl.NumberFormat("en", opts); }
    numFormats.set(key, f);
  }
  return f.format(n);
}

// How much the recording bar grows on a screen whose work area is workHeight logical px tall:
// 1.25 per 1080 px of height, kept between 1.15 (the buttons stay at least 36 px) and 1.8.
// A missing or zero height reads as a 1080 px screen.
export const REC_BAR_SCALE_MIN = 1.15;
const REC_BAR_SCALE_MAX = 1.8;
export function recBarScale(workHeight) {
  const h = Number(workHeight) > 0 ? Number(workHeight) : 1080;
  return Math.min(REC_BAR_SCALE_MAX, Math.max(REC_BAR_SCALE_MIN, Math.round((h / 1080) * 1.25 * 100) / 100));
}

// mm:ss for an elapsed-time readout, shared by the camera bar and the recording control bar.
// The video editor's own fmtTime needs millisecond precision and stays separate.
export function fmtTimeMMSS(ms) {
  const s = Math.max(0, Math.floor(ms / 1000));
  const m = Math.floor(s / 60);
  const ss = s % 60;
  return `${String(m).padStart(2, "0")}:${String(ss).padStart(2, "0")}`;
}

// Running time of a take that can be paused: wall clock since the start, minus the pauses
// already over (pausedTotal) and the one still going (pausedAt, 0 when none), so the readout
// freezes while paused and matches what MediaRecorder keeps in the file.
export function takeElapsedMs(now, startWall, pausedAt, pausedTotal) {
  return Math.max(0, (pausedAt || now) - startWall - pausedTotal);
}

// Compact whole-KB / one-decimal-MB size readout, empty string for zero bytes. Shared by the
// recording control bar and the video editor's scale preview; fmtBytes above is a more
// precise format for a size estimate range and not interchangeable.
export function fmtSizeCompact(bytes, lang = "en") {
  if (!bytes) return "";
  if (bytes < 1024 * 1024) return `${fmtNum(bytes / 1024, 0, lang)} ${sizeUnit("KB", lang)}`;
  return `${fmtNum(bytes / (1024 * 1024), 1, lang)} ${sizeUnit("MB", lang)}`;
}

// Turns an estimate() result into the localized display string, or "" when there is nothing
// worth showing. `t` is the caller's own one-argument translation lookup.
export function formatEta(result, t) {
  if (!result) return "";
  if (result.key === "etaOverHour") return t("etaOverHour");
  return t("etaAbout").replace("{time}", () => t(result.key).replace("{n}", String(result.value)));
}

// A screen reader's aria-valuetext for the same progress + estimate() result formatEta()
// renders visually. "etaOverHour" and "no estimate yet" both count as "no known rest" (see
// a11yPctOnly): neither is a real duration, and etaAbout's "left" wording would double up
// with a11yPctLeft's.
export function a11yProgressText(t, pct, estimate) {
  if (estimate && estimate.key !== "etaOverHour") {
    const rest = t(estimate.key).replace("{n}", String(estimate.value));
    return t("a11yPctLeft").replace("{pct}", String(Math.round(pct))).replace("{rest}", () => rest);
  }
  return t("a11yPctOnly").replace("{pct}", String(Math.round(pct)));
}

// Calls that share a key run one after the other, in the order made. The backend runs these
// commands on worker threads, so two quick calls could reach the store out of order (a
// rotation peek overtaking the commit before it, an older theme or setting landing last). The
// first call of an idle key starts at once; errors reach the caller but never break the
// chain.
const serialTails = new Map();
export function serialInvoke(key, cmd, args, opts) {
  const call = () => window.__TAURI__.core.invoke(cmd, args, opts);
  const tail = serialTails.get(key);
  const run = tail ? tail.then(call) : call();
  const settled = run.then(() => {}, () => {});
  serialTails.set(key, settled);
  settled.then(() => { if (serialTails.get(key) === settled) serialTails.delete(key); });
  return run;
}

// Commands whose order matters, with the key their calls are chained under. A rotation is
// chained per prompt, so tiles with a rotation badge still load in parallel.
const ORDERED_KEYS = {
  rotation_peek: (a) => "rotation:" + (a && a.id),
  rotation_commit: (a) => "rotation:" + (a && a.id),
  set_theme: () => "set_theme",
  set_language: () => "set_language",
  set_ui_value: () => "set_ui_value",
  set_ui_text: () => "set_ui_text",
  set_tile_style: () => "set_tile_style",
  set_bars: () => "set_bars",
  set_auto_update: () => "set_auto_update",
  set_always_on_top: () => "set_always_on_top",
  // Per switch: two quick clicks on the same one must be stored in order, others stay parallel.
  set_ui_flag: (a) => a?.key === "minimizeOnClose" ? "minimizeOnClose" : "flag:" + (a && a.key),
  set_autostart: () => "set_autostart",
  set_start_minimized: () => "set_start_minimized",
  set_favorite: () => "set_favorite",
  // A tick still in flight must land before the discard of a save or cancel. Capture on/off
  // pairs from quick focus changes must reach the backend in order, or a late "on" leaves every
  // global hotkey unregistered.
  set_hotkey_capture: () => "hotkey_capture",
  save_editor_draft: () => "draft",
  save_composer_draft: () => "composer_draft",
  discard_editor_draft: () => "draft",
  set_active_view: () => "views",
  reorder_views: () => "views",
  set_view_grid: () => "views",
  rename_view: () => "views",
  set_view_color: () => "views",
  set_layout: () => "views",
  set_pending_recording: () => "pending_recording",
  set_editor_recording: () => "editor_recording",
};

// The window's invoke: ordered commands go through serialInvoke, the rest straight on.
export function orderedInvoke(cmd, args, opts) {
  const key = ORDERED_KEYS[cmd]?.(args);
  return key === undefined ? window.__TAURI__.core.invoke(cmd, args, opts) : serialInvoke(key, cmd, args, opts);
}

// One video editor open at a time: a second call while the first is still starting joins it
// instead of asking the backend again. A slow start (first window, big file) calls `notify`
// once after 400 ms. Returns the opener for one window.
export function createVideoEditorOpener(invoke, notify) {
  let opening = null;
  return (args) => {
    if (opening) return opening;
    const slow = notify ? setTimeout(notify, 400) : 0;
    opening = invoke("open_video_editor", args).finally(() => {
      clearTimeout(slow);
      opening = null;
    });
    return opening;
  };
}

// The parked badge of a pill or folder window: shown while the button sits on a stand-in
// spot instead of its own. Asked at boot and again after the recall action moved it back.
export function refreshParkedBadge(invoke, id, badgeEl) {
  invoke("is_float_parked", { id }).then((parked) => {
    badgeEl.classList.toggle("hidden", !parked);
  }).catch(() => {});
}

// copy_text answers false when another program holds the clipboard. This turns that answer
// into the mapped clipboard error, so the caller's catch says so and no "copied" follows a
// copy that did not happen.
export async function copyTextChecked(invoke, text, extra = {}) {
  if ((await invoke("copy_text", { text, ...extra })) === false) throw "clipboard write failed";
}

// The error code for a copy that did not reach the clipboard because another program holds
// it; errors.js maps it to the "try again in a moment" text.
export const CLIPBOARD_BUSY = "clipboard busy";

// What to say about the clipboard and tile steps the backend ran after an export. "failed" turns
// the reason a tile was refused for into the text of the window that says it.
export function exportAfterMessages(report, t, failed) {
  const out = [];
  if (report?.clipboard === "ok") out.push(t("veClipExportDone"));
  else if (report?.clipboard === "failed") out.push(t("veExportDone").replace("{path}", () => report.dest));
  if (report?.tile === "ok") out.push(t("veExportTileDone"));
  else if (report?.tile === "failed") out.push(report.tileError === "view-full" ? t("gridFull") : failed(report.tileError));
  return out;
}

// Turns a rejected export_video/convert_recording call into what a person should see. The
// backend wraps a classified ffmpeg (or ffmpeg-adjacent Windows IO) failure as
// `{"key":..., "code":..., "raw":...}` JSON (ffmpeg_error_json in ffmpeg.rs); this is the one
// place that reads it back. Anything not in that shape (the plain "cancelled" and
// "ffmpeg-missing" sentinels, or an unrelated command's error string) is returned unparsed
// with no raw detail, so existing `.includes("cancel")` checks keep working.
export function parseFfmpegError(err, t, origin = "video") {
  const text = String(err);
  let payload = null;
  try {
    const parsed = JSON.parse(text);
    if (parsed && typeof parsed.key === "string") payload = parsed;
  } catch {
    payload = null;
  }
  if (!payload) return { message: errMessageLogged(text, t, origin), details: text };
  // Without a known code the parenthetical that carries it goes too (either bracket style).
  const noCode = (text) => text.replace(/\s*[(（][^()（）]*\{code\}[^()（）]*[)）]/, "");
  const message = payload.key === "ffErrOther"
    ? (payload.code != null ? t("ffErrOther").replace("{code}", () => String(payload.code)) : noCode(t("ffErrOther")))
    : t(payload.key);
  return { message, details: payload.raw || "" };
}

// A short synthesised "copy" beep (the copySound expert switch); no audio file is shipped.
// Every window that can copy (main, pill, folder) calls this from its own success path, each
// with its own lazily created AudioContext, so only the code is shared.
let copySoundCtx = null;
export function playCopySound(volumePct) {
  if (!(volumePct > 0)) return; // 0 (or off, passed as undefined/NaN) plays nothing
  try {
    if (!copySoundCtx) copySoundCtx = new (window.AudioContext || window.webkitAudioContext)();
    const ctx = copySoundCtx;
    const now = ctx.currentTime;
    const osc = ctx.createOscillator();
    const gain = ctx.createGain();
    osc.type = "sine";
    osc.frequency.value = 880;
    const peak = Math.min(1, volumePct / 100) * 0.2; // headroom -- never a harsh beep
    gain.gain.setValueAtTime(0, now);
    gain.gain.linearRampToValueAtTime(peak, now + 0.008); // fade in
    gain.gain.linearRampToValueAtTime(0, now + 0.06); // and back out, so it never clicks
    osc.connect(gain).connect(ctx.destination);
    osc.start(now);
    osc.stop(now + 0.07);
  } catch {
    // No output device, or a context the browser refuses to resume: a missing sound must never
    // block or fail a copy.
  }
}

// ---- Shared hold-or-tap "show original" toggle ----
// A press that releases quickly locks the shown state on until pressed once more; the same
// press held past HOLD_MS shows it only while held. One state machine drives the screenshot
// and video editor's "show original" control, whether a toolbar pointer or a held key reaches
// it. 400ms matches the hold delay of the number field's press-and-repeat buttons.
const HOLD_OR_TAP_MS = 400;
export function makeHoldOrTapToggle(onChange) {
  let shown = false;
  let locked = false;
  let pressed = false;
  let downAt = 0;
  function set(v) {
    if (shown === v) return;
    shown = v;
    onChange(v);
  }
  function press() {
    if (pressed) return; // key auto-repeat, or a second pointerdown mid-press
    pressed = true;
    if (locked) return; // this press is the one that unlocks on release
    downAt = Date.now();
    set(true);
  }
  function release() {
    if (!pressed) return;
    pressed = false;
    if (locked) { locked = false; set(false); return; }
    if (Date.now() - downAt < HOLD_OR_TAP_MS) { locked = true; return; } // stays shown until pressed again
    set(false);
  }
  // Alt-tabbing away, closing the editor or loading a new file mid-press must never leave the
  // original stuck on screen.
  function reset() {
    pressed = false;
    locked = false;
    set(false);
  }
  return { press, release, reset, isShown: () => shown };
}

// ---- Shared mouse-only number field ----
// A minus button, the number input, a plus button and, when `presets` is given, a small
// popover of common values: one implementation for the video editor's overlay/crop/speed/fade
// fields and the screenshot editor's tool-size fields. Pass an existing <input> via `input`
// to decorate it in place (it keeps its id and listeners); otherwise a fresh input is created
// from `value`/`min`/`max`/`step`. Min/max/step are read live off the input's attributes, so
// a caller that changes them later (the crop fields' `.max`, set once the clip's dimensions
// are known) need not tell this control; only `bigStep` and `presets` come from the options.
let activeNumPop = null;
let activeNumPopTrigger = null;
function closeActiveNumPop() {
  // A list closed from the keyboard hands the focus back to the button that opened it.
  const pop = activeNumPop;
  const back = pop && pop.contains(document.activeElement) ? activeNumPopTrigger : null;
  activeNumPop = null; // cleared first: removing a focused row fires focusout, which closes again
  activeNumPopTrigger = null;
  if (pop) pop.remove();
  if (back) back.focus();
}
document.addEventListener("pointerdown", (e) => {
  if (!activeNumPop) return;
  if (activeNumPop.contains(e.target) || e.target === activeNumPopTrigger) return;
  closeActiveNumPop();
});
// The Escape that dismissed a preset list is spent: this listener runs first, so a later
// Escape handler would otherwise see a closed list and act on the same key.
let numPopEscapeEvent = null;
document.addEventListener("keydown", (e) => {
  if (e.key === "Escape" && activeNumPop) {
    closeActiveNumPop();
    numPopEscapeEvent = e;
  }
});
export function numPopClosedByEscape(e) {
  return numPopEscapeEvent === e;
}

export function numberField({ input, value, min, max, step, bigStep, presets, decreaseLabel, increaseLabel, presetsLabel, decreaseAriaKey, increaseAriaKey, presetsAriaKey, onChange, wheelEnabled = true, steppers = true }) {
  const el = input || document.createElement("input");
  el.type = "number";
  if (min != null) el.min = String(min);
  if (max != null) el.max = String(max);
  if (step != null) el.step = String(step);
  if (value != null) el.value = String(value);

  const liveMin = () => (el.min === "" ? -Infinity : Number(el.min));
  const liveMax = () => (el.max === "" ? Infinity : Number(el.max));
  const liveStep = () => { const s = Number(el.step); return s > 0 ? s : 1; };
  const clampVal = (v) => Math.min(liveMax(), Math.max(liveMin(), v));

  const minusBtn = document.createElement("button");
  minusBtn.type = "button";
  minusBtn.className = "numfield-dec";
  minusBtn.textContent = "−";
  if (decreaseLabel || decreaseAriaKey) minusBtn.setAttribute("aria-label", decreaseLabel || decreaseAriaKey);
  // Lets the caller's own applyI18n() keep this in sync on every language switch (and once a
  // lazily loaded dictionary finishes), like every other [data-i18n-aria] element;
  // decreaseLabel/increaseLabel/presetsLabel above are only the construction-time value.
  if (decreaseAriaKey) minusBtn.dataset.i18nAria = decreaseAriaKey;
  // Native stepping (ArrowUp/Down, PageUp/Down) already works on the input, so these are
  // mouse/wheel shortcuts, not a second keyboard path. Skipped from Tab order to keep it
  // short, and so a <label> wrapping this control (see fieldRow() in ui/video.js) forwards a
  // label click to the input rather than the first button in the DOM.
  minusBtn.tabIndex = -1;

  const plusBtn = document.createElement("button");
  plusBtn.type = "button";
  plusBtn.className = "numfield-inc";
  plusBtn.textContent = "+";
  if (increaseLabel || increaseAriaKey) plusBtn.setAttribute("aria-label", increaseLabel || increaseAriaKey);
  if (increaseAriaKey) plusBtn.dataset.i18nAria = increaseAriaKey;
  plusBtn.tabIndex = -1;

  function refreshButtons() {
    const v = Number(el.value);
    minusBtn.disabled = !(v > liveMin());
    plusBtn.disabled = !(v < liveMax());
  }

  el.addEventListener("change", () => {
    const next = clampVal(Number(el.value) || 0);
    el.value = String(next);
    refreshButtons();
    if (onChange) onChange(next);
  });
  // Lets code that writes `.value` from outside (a rect drag, a settings sync) ask this control
  // to re-check its disabled state; see the call sites next to those writes in ui/video.js.
  el.numFieldRefresh = refreshButtons;

  // Returns whether the step moved the value, so a held button can stop at the limit.
  function stepBy(dir, big) {
    const delta = (big ? (bigStep || liveStep() * 10) : liveStep()) * dir;
    const cur = Number(el.value) || 0;
    const next = clampVal(cur + delta);
    el.value = String(next);
    el.dispatchEvent(new Event("change", { bubbles: true }));
    return next !== cur;
  }

  el.addEventListener(
    "wheel",
    (e) => {
      if (!(typeof wheelEnabled === "function" ? wheelEnabled() : wheelEnabled)) return; // a function reads the switch live
      e.preventDefault();
      // Shift+wheel (the big step) and touchpad side swipes arrive as deltaX with deltaY 0.
      const d = e.deltaY || e.deltaX;
      if (!d) return;
      stepBy(d < 0 ? 1 : -1, e.shiftKey);
    },
    { passive: false }
  );

  function armHold(btn, dir) {
    let holdTimeout = null;
    let holdInterval = null;
    const stop = () => {
      clearTimeout(holdTimeout);
      clearInterval(holdInterval);
      holdTimeout = null;
      holdInterval = null;
    };
    btn.addEventListener("pointerdown", (e) => {
      if (e.button !== 0) return; // only the primary button steps; right and middle clicks do nothing
      // Captured, so the release reaches this button even after it turned disabled at the limit.
      try { btn.setPointerCapture(e.pointerId); } catch { /* no active pointer: the leave events still stop it */ }
      // A second pointer on the same button must not orphan the first one's pending hold timer.
      stop();
      stepBy(dir, e.shiftKey);
      holdTimeout = setTimeout(() => {
        holdInterval = setInterval(() => {
          if (!stepBy(dir, e.shiftKey) || btn.disabled) stop();
        }, 60);
      }, 400);
    });
    ["pointerup", "pointerleave", "pointercancel", "lostpointercapture"].forEach((ev) => btn.addEventListener(ev, stop));
  }
  // steppers: false leaves the minus and plus buttons out of the control (wheel and
  // arrow keys still step the input); refreshButtons then only touches detached nodes.
  if (steppers) {
    armHold(minusBtn, -1);
    armHold(plusBtn, 1);
  }

  const wrap = document.createElement("div");
  wrap.className = "numfield";
  if (input && input.parentNode) input.replaceWith(wrap); // wrap takes input's spot, then reclaims it below
  // The input goes first in the DOM (CSS `order` below puts it back visually between the two
  // buttons) so a <label> wrapping this control forwards a click to the input, not the minus
  // button.
  if (steppers) wrap.append(el, minusBtn, plusBtn);
  else wrap.append(el);

  if (presets && presets.length) {
    const listBtn = document.createElement("button");
    listBtn.type = "button";
    listBtn.className = "numfield-list";
    listBtn.textContent = "▾";
    if (presetsLabel || presetsAriaKey) listBtn.setAttribute("aria-label", presetsLabel || presetsAriaKey);
    if (presetsAriaKey) listBtn.dataset.i18nAria = presetsAriaKey;
    listBtn.addEventListener("click", () => {
      if (activeNumPopTrigger === listBtn) { closeActiveNumPop(); return; } // toggle closed
      closeActiveNumPop();
      const pop = document.createElement("div");
      pop.className = "numfield-pop";
      for (const p of presets) {
        const row = document.createElement("button");
        row.type = "button";
        row.textContent = String(p);
        if (Number(el.value) === p) row.classList.add("sel");
        let picked = false;
        const pick = () => {
          if (picked) return;
          picked = true;
          el.value = String(clampVal(p));
          el.dispatchEvent(new Event("change", { bubbles: true }));
          closeActiveNumPop();
        };
        row.addEventListener("pointerdown", (e) => {
          e.preventDefault(); // keep the input focused
          pick();
        });
        row.addEventListener("click", pick); // Enter and Space on a focused row
        pop.appendChild(row);
      }
      // Tabbing out of the list closes it, like clicking elsewhere.
      pop.addEventListener("focusout", (e) => {
        if (!pop.contains(e.relatedTarget) && e.relatedTarget !== listBtn) closeActiveNumPop();
      });
      document.body.appendChild(pop);
      placePopover(pop, listBtn.getBoundingClientRect());
      activeNumPop = pop;
      activeNumPopTrigger = listBtn;
      (pop.querySelector(".sel") || pop.firstElementChild)?.focus();
    });
    wrap.appendChild(listBtn);
  }

  refreshButtons();
  wrap.setValue = (v) => { el.value = String(clampVal(v)); refreshButtons(); };
  return wrap;
}

// Relative luminance of a "#rrggbb" colour (null when it is not one).
export function hexLuminance(hex) {
  const m = /^#?([0-9a-f]{6})$/i.exec(String(hex || ""));
  if (!m) return null;
  const n = parseInt(m[1], 16);
  const lin = (c) => (c <= 0.03928 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4);
  return 0.2126 * lin(((n >> 16) & 255) / 255) + 0.7152 * lin(((n >> 8) & 255) / 255) + 0.0722 * lin((n & 255) / 255);
}

// Relative luminance where black and white text reach the same contrast on a colour
// (sqrt(1.05 * 0.05) - 0.05): above it black reads better, below it white does.
export const INK_CROSSOVER = 0.179;

// Black or white text for `hex`: black when the colour is lighter than `cut` (a relative
// luminance, the crossover by default so the higher contrast wins), else white. A non-hex
// value gives white.
export function inkFor(hex, cut = INK_CROSSOVER) {
  const l = hexLuminance(hex);
  return l !== null && l > cut ? "#000000" : "#ffffff";
}

// The text ink for `hex` under the user's ink rule: "#fff" with the rule off (`auto` false),
// otherwise black ("#000") only above `threshold` (a relative luminance, 0 to 1).
export function readableInkFor(hex, { auto, threshold }) {
  if (!auto) return "#fff";
  return inkFor(hex, threshold) === "#000000" ? "#000" : "#fff";
}

// Ratio of the second halo layer's alpha to the first, at any halo strength.
const INK_HALO_RATIO = 0.7 / 0.85;

// White ink stays white up to the threshold (a deliberate look), but on a colour past the
// contrast crossover it gets a dark halo so it reads. `halo` switches the halo off,
// `haloStrength` (percent) dials it. One rule for the main window and the small windows, so
// the same colour gets the same ink everywhere.
export function inkShadowFor(hex, { auto, threshold, halo, haloStrength }) {
  if (!halo) return "none";
  const l = hexLuminance(hex);
  if (!(l > INK_CROSSOVER) || readableInkFor(hex, { auto, threshold }) !== "#fff") return "none";
  const a1 = haloStrength / 100;
  const a2 = Number((a1 * INK_HALO_RATIO).toFixed(2));
  return `0 0 2px rgba(0, 0, 0, ${Number(a1.toFixed(2))}), 0 1px 3px rgba(0, 0, 0, ${a2})`;
}

// Black or white, whichever reads better on the given colour. Full 6-digit hex on purpose:
// the result also feeds ffmpeg's colour parser, which does not expand 3-digit hex.
export function contrastTextColor(hex) {
  return inkFor(hex) === "#000000" ? "#111111" : "#ffffff";
}

// Marks the size button of `menu` whose data-scale matches the current scale.
export function markSelectedSize(menu, scale) {
  for (const btn of menu.querySelectorAll("[data-scale]")) {
    btn.classList.toggle("sel", Math.abs(Number(btn.dataset.scale) - scale) < 0.01);
  }
}

// What a cached rotation state was read from: once any of it differs, "pos/total" and the next text
// are stale.
export function rotationSignature(p) {
  return JSON.stringify([p.text || "", p.variants || [], p.rotate_mode || ""]);
}

// "pos/total" for one rotation entry (empty when there is none). Pos, not index + 1: in
// random mode the index is the absolute entry drawn next (it jumps around), while pos is the
// 1-based draw number within the shuffle cycle.
export function rotateBadgeLabel(info) {
  return info ? `${info.pos}/${info.total}` : "";
}

// An Escape that only cancels an input method composition never reaches a handler that would
// close a window or a dialog. Capture on the window runs before every other listener.
export function holdComposingEscape(e) {
  if (e.key === "Escape" && e.isComposing) e.stopImmediatePropagation();
}
if (typeof window !== "undefined") window.addEventListener?.("keydown", holdComposingEscape, true);
