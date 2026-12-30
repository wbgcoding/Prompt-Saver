// Media manager window: the app's own recordings or screenshots as a grid of tiles with
// posters, sort and filters, a multi-selection and a "recently discarded" section.
//
// The folder is never named here. Every command takes the kind and bare file names, and the
// backend resolves the folder from the settings and checks each name.
import { copyTextChecked, ffmpegDownloadActive, fmtBytes, orderedInvoke, requestFfmpegDownload, resolveLang, trapTabWithin } from "./floatShared.js";
import { UNDO_TOAST_MS } from "./copyDefaults.js";
import { applyFloatTheme } from "./floattheme.js";
import { APP_NAME } from "./brand.js";
import { readableTokens } from "./themeDerive.js";
import { errMessageLogged } from "./errors.js";
import { LANGS, fullTexts, loadLang } from "./i18n.js";
import { insertWinButtons, wireWinButtons } from "./winButtons.js";
import { attachSelectPicker } from "./selectpop.js";
import { placePopoverAt } from "./popover.js";
import { confirmDialog, dismissConfirm, initDialogs } from "./dialog.js";
import { createPreview, IMG_TAG_EXTS, VIDEO_TAG_EXTS } from "./managerPreview.js";

// Frameless window: the title shows in the Alt-Tab switcher, so it comes from the brand.
document.title = APP_NAME;

const { convertFileSrc } = window.__TAURI__.core;
const invoke = orderedInvoke;
const { listen } = window.__TAURI__.event;
const { getCurrentWebviewWindow } = window.__TAURI__.webviewWindow;
const appWin = getCurrentWebviewWindow();
const $ = (id) => document.getElementById(id);

loadLang("en");

// ---------------------------------------------------------------- constants

const KINDS = ["recordings", "screenshots"];
const MB = 1024 * 1024;
const DAY_MS = 24 * 60 * 60 * 1000;
const PROBE_CHUNK = 24;
const REFOCUS_RELIST_MS = 2000;
const TOAST_PLAIN_MS = 3500;

const SORTS_COMMON = ["newest", "oldest", "largest", "smallest", "name"];
const SORTS_VIDEO = ["newest", "oldest", "largest", "smallest", "longest", "shortest", "name"];
const SORT_KEYS = {
  newest: "mmSortNewest", oldest: "mmSortOldest", largest: "mmSortLargest", smallest: "mmSortSmallest",
  longest: "mmSortLongest", shortest: "mmSortShortest", name: "mmSortName",
};
const AGE_KEYS = { today: "mmAgeToday", week: "mmAgeWeek", month: "mmAgeMonth", older30: "mmAgeOlder30", older90: "mmAgeOlder90" };
const SIZE_KEYS = { small: "mmSizeSmall", mid: "mmSizeMid", large: "mmSizeLarge" };
const DUR_KEYS = { short: "mmDurShort", mid: "mmDurMid", long: "mmDurLong" };

const THEME_VARS = ["bg", "surface", "surface-2", "fg", "muted", "border", "accent", "accent-fg", "danger"];
const HEX_RE = /^#[0-9a-fA-F]{6}$/;

// The three constants below are fixed drawings written here; they are the only markup this page
// ever sets as HTML. File names, app names and every other text go in through textContent.
const FILM_SVG = '<svg viewBox="0 0 24 24" width="34" height="34" aria-hidden="true"><rect x="3" y="5" width="18" height="14" rx="2" fill="none" stroke="currentColor" stroke-width="1.6"/><path fill="none" stroke="currentColor" stroke-width="1.6" stroke-linejoin="round" d="M10 9.5v5l4.2-2.5Z"/></svg>';
const IMAGE_SVG = '<svg viewBox="0 0 24 24" width="34" height="34" aria-hidden="true"><rect x="3" y="5" width="18" height="14" rx="2" fill="none" stroke="currentColor" stroke-width="1.6"/><circle cx="9" cy="10" r="1.6" fill="none" stroke="currentColor" stroke-width="1.6"/><path fill="none" stroke="currentColor" stroke-width="1.6" stroke-linejoin="round" d="m4 17 5-4.5 3.5 3L15 13l5 4.5"/></svg>';
const TOAST_ICON = '<svg viewBox="0 0 24 24" width="16" height="16" aria-hidden="true"><path fill="none" stroke="currentColor" stroke-width="2.6" stroke-linecap="round" stroke-linejoin="round" d="M5 13l4 4L19 7"/></svg>';
const TOAST_FAIL_ICON = '<svg viewBox="0 0 24 24" width="22" height="22" aria-hidden="true"><path fill="currentColor" d="M12 3 1 21h22L12 3Zm0 5.5 6.6 11H5.4L12 8.5ZM11 11h2v5h-2v-5Zm0 6.5h2v2h-2v-2Z"/></svg>';

// ---------------------------------------------------------------- i18n

let TX = null;
let LANG = "en";
let textsSeq = 0;

function t(key) {
  return TX ? TX(key) : key;
}
const fill = (key, vars) => Object.entries(vars).reduce((s, [k, v]) => s.replace(`{${k}}`, () => String(v)), t(key));

async function loadTexts(settings) {
  const lang = resolveLang(settings?.language, LANGS);
  const seq = ++textsSeq;
  const { tx } = await fullTexts(lang);
  if (seq !== textsSeq) return;
  LANG = lang;
  TX = tx;
  applyI18n();
}

function applyI18n() {
  if (!TX) return;
  document.documentElement.lang = LANG;
  document.querySelectorAll("[data-i18n]").forEach((el) => { el.textContent = t(el.dataset.i18n); });
  document.querySelectorAll("[data-i18n-ph]").forEach((el) => { el.placeholder = t(el.dataset.i18nPh); });
  document.querySelectorAll("[data-i18n-title]").forEach((el) => { el.title = t(el.dataset.i18nTitle); });
  document.querySelectorAll("[data-i18n-aria]").forEach((el) => { el.setAttribute("aria-label", t(el.dataset.i18nAria)); });
  if (syncWinButtons) syncWinButtons();
  buildFilterOptions();
  renderAll();
  if (preview) preview.sync();
}

// ---------------------------------------------------------------- theme

// The shades derived from the accent, with the colours each one is measured on.
const ACCENT_TOKENS = { "accent-strong": ["accent", "accent-fg"], "accent-text": ["accent", "bg", "surface", "surface-2", "border"] };

function applyTheme(theme, vars) {
  const style = document.documentElement.style;
  for (const key of [...THEME_VARS, ...Object.keys(ACCENT_TOKENS)]) style.removeProperty(`--${key}`);
  const own = Object.entries(vars || {}).filter(([key, value]) => THEME_VARS.includes(key) && HEX_RE.test(value));
  for (const [key, value] of own) style.setProperty(`--${key}`, value);
  // After the colours above: the warning shades it derives are measured on them.
  applyFloatTheme(theme, vars);
  if (!own.length) return;
  // A colour the theme does not set itself comes from its base theme, read off the page.
  const base = getComputedStyle(document.documentElement);
  const colors = {};
  for (const key of THEME_VARS) {
    const value = base.getPropertyValue(`--${key}`).trim();
    if (HEX_RE.test(value)) colors[key] = value;
  }
  for (const [token, value] of Object.entries(readableTokens(colors))) {
    if (ACCENT_TOKENS[token]?.some((key) => own.some(([k]) => k === key))) style.setProperty(`--${token}`, value);
  }
}

// ---------------------------------------------------------------- state

let settings = null;
let kind = "recordings";
let files = [];                 // MediaFile rows of the open kind, as the backend listed them
let view = [];                  // the filtered, sorted subset the grid shows
const probes = new Map();       // "kind|name|mtime|size" -> { duration_ms, width, height }
const posterUrls = new Map();   // "kind|name|mtime" -> asset URL, or "" when none could be made
let selected = new Set();
let focusName = "";
let anchorName = "";            // the shift-click range starts here
let epoch = 0;                  // bumped on every kind switch and relist: late answers are dropped
let lastListAt = 0;
let discarded = [];
let discOpen = false;
let ctxNames = [];
let syncWinButtons = null;
let toastTimer = 0;
let noPosterNote = false;
// The listing whose lengths are being measured.
let measuringFor = 0;
// Why the folder could not be listed; shown instead of "no files" while there is nothing to keep.
let listError = "";

const DEFAULT_VIEW = () => ({ sort: "newest", format: "", age: "", size: "", dur: "" });
let viewPrefs = DEFAULT_VIEW();
let query = "";

const viewKey = (k) => `mm-view-${k}`;
function loadViewPrefs(k) {
  let saved = {};
  try { saved = JSON.parse(localStorage.getItem(viewKey(k)) || "{}") || {}; } catch (_) { saved = {}; }
  const v = { ...DEFAULT_VIEW() };
  for (const key of Object.keys(v)) if (typeof saved[key] === "string") v[key] = saved[key];
  if (!sortsFor(k).includes(v.sort)) v.sort = "newest";
  return v;
}
function saveViewPrefs() {
  try { localStorage.setItem(viewKey(kind), JSON.stringify(viewPrefs)); } catch (_) {}
}
const sortsFor = (k) => (k === "recordings" ? SORTS_VIDEO : SORTS_COMMON);

const fileKey = (f) => `${kind}|${f.name}|${f.modified_ms}|${f.size}`;
const posterKey = (f) => `${kind}|${f.name}|${f.modified_ms}`;
const probeOf = (f) => probes.get(fileKey(f));
const byName = (name) => files.find((f) => f.name === name);

// ---------------------------------------------------------------- formatting

function fmtDate(ms) {
  try {
    return new Intl.DateTimeFormat(LANG, { dateStyle: "medium", timeStyle: "short" }).format(new Date(ms));
  } catch (_) {
    return new Date(ms).toLocaleString();
  }
}
function fmtDuration(ms) {
  const total = Math.max(0, Math.round(ms / 1000));
  const h = Math.floor(total / 3600);
  const m = Math.floor((total % 3600) / 60);
  const s = total % 60;
  const two = (n) => String(n).padStart(2, "0");
  return h > 0 ? `${h}:${two(m)}:${two(s)}` : `${m}:${two(s)}`;
}
function totalSize(list) {
  return list.reduce((sum, f) => sum + f.size, 0);
}
// Line 1 of a tile: date and time. Line 2: size, plus the resolution once the probe has it.
function metaLines(f) {
  const detail = [fmtBytes(f.size, LANG)];
  const p = probeOf(f);
  if (p && p.width > 0 && p.height > 0) detail.push(`${p.width}×${p.height}`);
  return [fmtDate(f.modified_ms), detail.join(" · ")];
}
function metaText(f) {
  return metaLines(f).join(" · ");
}
// Rewrites a tile's meta element as two single-line rows, each with its full text as tooltip.
function paintMeta(el, f) {
  const lines = metaLines(f);
  while (el.children.length < lines.length) {
    const row = document.createElement("div");
    row.className = "mm-meta-line";
    el.appendChild(row);
  }
  lines.forEach((text, i) => {
    el.children[i].textContent = text;
    el.children[i].title = text;
  });
}

// ---------------------------------------------------------------- toast

function toast(msg, action = null, duration = TOAST_PLAIN_MS, failed = false) {
  const el = $("mm-toast");
  clearTimeout(toastTimer);
  el.textContent = "";
  el.classList.toggle("actionable", !!action);
  el.classList.toggle("failed", failed);
  const ico = document.createElement("span");
  ico.className = "toast-ico";
  ico.innerHTML = failed ? TOAST_FAIL_ICON : TOAST_ICON;
  const label = document.createElement("span");
  label.className = "toast-msg";
  label.textContent = msg;
  el.append(ico, label);
  if (action) {
    const btn = document.createElement("button");
    btn.type = "button";
    btn.className = "toast-btn";
    btn.textContent = action.label;
    btn.addEventListener("click", () => { hideToast(); action.onClick(); });
    el.appendChild(btn);
  }
  void el.offsetWidth;
  el.classList.add("show");
  toastTimer = setTimeout(hideToast, duration);
}
function hideToast() {
  clearTimeout(toastTimer);
  const el = $("mm-toast");
  el.classList.remove("show", "actionable");
}
// A failure: the warning badge instead of the check mark.
const failToast = (msg) => toast(msg, null, TOAST_PLAIN_MS, true);
const errToast = (err) => failToast(errMessageLogged(err, t, "manager"));

initDialogs({ t, toast: (msg) => toast(msg) });

// ---------------------------------------------------------------- filter and sort

function buildFilterOptions() {
  const setOptions = (sel, entries, current) => {
    sel.textContent = "";
    for (const [value, label] of entries) {
      const o = document.createElement("option");
      o.value = value;
      o.textContent = label;
      sel.appendChild(o);
    }
    sel.value = entries.some(([v]) => v === current) ? current : entries[0][0];
  };
  const any = ["", t("mmFilterAny")];
  setOptions($("mm-sort"), sortsFor(kind).map((k) => [k, t(SORT_KEYS[k])]), viewPrefs.sort);
  const exts = [...new Set(files.map((f) => f.ext))].sort();
  setOptions($("mm-format"), [any, ...exts.map((e) => [e, e.toUpperCase()])], viewPrefs.format);
  setOptions($("mm-age"), [any, ...Object.entries(AGE_KEYS).map(([k, key]) => [k, t(key)])], viewPrefs.age);
  setOptions($("mm-size"), [any, ...Object.entries(SIZE_KEYS).map(([k, key]) => [k, t(key)])], viewPrefs.size);
  setOptions($("mm-dur"), [any, ...Object.entries(DUR_KEYS).map(([k, key]) => [k, t(key)])], viewPrefs.dur);
  $("mm-f-dur").classList.toggle("hidden", kind !== "recordings");
}

function startOfToday() {
  const d = new Date();
  d.setHours(0, 0, 0, 0);
  return d.getTime();
}

function matchesAge(f, age, now) {
  const age_ms = now - f.modified_ms;
  switch (age) {
    case "today": return f.modified_ms >= startOfToday();
    case "week": return age_ms <= 7 * DAY_MS;
    case "month": return age_ms <= 30 * DAY_MS;
    case "older30": return age_ms > 30 * DAY_MS;
    case "older90": return age_ms > 90 * DAY_MS;
    default: return true;
  }
}
function matchesSize(f, size) {
  switch (size) {
    case "small": return f.size < 10 * MB;
    case "mid": return f.size >= 10 * MB && f.size <= 100 * MB;
    case "large": return f.size > 100 * MB;
    default: return true;
  }
}
function matchesDuration(f, dur) {
  if (!dur) return true;
  const p = probeOf(f);
  if (!p || !(p.duration_ms > 0)) return false; // not probed yet, or no length known
  const s = p.duration_ms / 1000;
  if (dur === "short") return s < 60;
  if (dur === "mid") return s >= 60 && s <= 600;
  return s > 600;
}

function sortCompare(sort) {
  const dur = (f) => probeOf(f)?.duration_ms || 0;
  switch (sort) {
    case "oldest": return (a, b) => a.modified_ms - b.modified_ms || a.name.localeCompare(b.name);
    case "largest": return (a, b) => b.size - a.size || a.name.localeCompare(b.name);
    case "smallest": return (a, b) => a.size - b.size || a.name.localeCompare(b.name);
    case "longest": return (a, b) => dur(b) - dur(a) || b.modified_ms - a.modified_ms;
    case "shortest": return (a, b) => {
      // A file with no known length goes last, not first.
      const da = dur(a) || Infinity;
      const db = dur(b) || Infinity;
      return da === db ? b.modified_ms - a.modified_ms : da - db;
    };
    case "name": return (a, b) => a.name.localeCompare(b.name, LANG, { numeric: true, sensitivity: "base" });
    default: return (a, b) => b.modified_ms - a.modified_ms || a.name.localeCompare(b.name);
  }
}

function computeView() {
  const now = Date.now();
  const q = query.trim().toLowerCase();
  view = files
    .filter((f) => (!q || f.name.toLowerCase().includes(q))
      && (!viewPrefs.format || f.ext === viewPrefs.format)
      && matchesAge(f, viewPrefs.age, now)
      && matchesSize(f, viewPrefs.size)
      && (kind !== "recordings" || matchesDuration(f, viewPrefs.dur)))
    .sort(sortCompare(viewPrefs.sort));
}

// ---------------------------------------------------------------- rendering

function renderAll() {
  const titleKey = kind === "recordings" ? "mmTitleRecs" : "mmTitleShots";
  $("mm-title").textContent = t(titleKey);
  for (const b of document.querySelectorAll("#mm-kind button")) {
    const on = b.dataset.kind === kind;
    b.classList.toggle("active", on);
    b.setAttribute("aria-selected", String(on));
  }
  $("mm-f-format").classList.toggle("hidden", files.length === 0 && !viewPrefs.format);
  computeView();
  renderGrid();
  renderFooter();
  renderDiscarded();
  $("mm-note").classList.toggle("hidden", !(kind === "recordings" && noPosterNote));
}

function renderEmpty() {
  const empty = $("mm-empty");
  const shotsOff = kind === "screenshots" && files.length === 0 && settings?.ui_flags?.screenshotSave !== true;
  const none = view.length === 0;
  empty.classList.toggle("hidden", !none);
  $("mm-grid").classList.toggle("hidden", none);
  if (!none) return;
  const failed = files.length === 0 && listError;
  if (failed) $("mm-empty-text").textContent = listError;
  else if (shotsOff) $("mm-empty-text").textContent = t("mmShotsSaveOff");
  else if (files.length === 0) $("mm-empty-text").textContent = t("mmEmpty");
  // A length filter hides every file that is not measured yet: that is not "nothing matches".
  else $("mm-empty-text").textContent = t(kind === "recordings" && viewPrefs.dur && measuringFor === epoch ? "mmMeasuring" : "mmEmptyFilter");
  $("mm-empty-btn").classList.toggle("hidden", !shotsOff || !!failed);
}

let posterObserver = null;
function ensureObserver() {
  if (posterObserver) posterObserver.disconnect();
  posterObserver = new IntersectionObserver((entries) => {
    for (const e of entries) {
      if (!e.isIntersecting) continue;
      posterObserver.unobserve(e.target);
      const f = byName(e.target.dataset.name);
      if (f) requestPoster(f, e.target);
    }
  }, { root: $("mm-scroll"), rootMargin: "240px" });
}

function renderGrid() {
  const grid = $("mm-grid");
  // The rebuild destroys the focused tile: remember whether the grid held DOM focus and
  // where the focused file sat, so focus lands on the same file, or on its neighbour when
  // that file is gone.
  const hadFocus = grid.contains(document.activeElement);
  const oldIndex = [...grid.children].findIndex((el) => el.dataset.name === focusName);
  grid.textContent = "";
  ensureObserver();
  renderEmpty();
  if (!view.some((f) => f.name === focusName)) {
    focusName = view[oldIndex < 0 ? 0 : Math.min(oldIndex, view.length - 1)]?.name || "";
  }
  const frag = document.createDocumentFragment();
  for (const f of view) frag.appendChild(buildTile(f));
  grid.appendChild(frag);
  for (const tile of grid.children) posterObserver.observe(tile);
  if (hadFocus && focusName) setFocus(focusName, false);
}

function buildTile(f) {
  const tile = document.createElement("div");
  tile.className = "mm-tile";
  tile.dataset.name = f.name;
  tile.setAttribute("role", "option");
  tile.tabIndex = f.name === focusName ? 0 : -1;
  tile.setAttribute("aria-selected", String(selected.has(f.name)));
  tile.classList.toggle("selected", selected.has(f.name));

  const thumb = document.createElement("div");
  thumb.className = "mm-thumb";
  const cached = posterUrls.get(posterKey(f));
  if (cached) setThumbImage(thumb, cached);
  else if (cached === "") setThumbFallback(thumb, f);
  else thumb.innerHTML = kind === "recordings" ? FILM_SVG : IMAGE_SVG;
  thumb.classList.toggle("mm-thumb-empty", !cached);

  const dur = document.createElement("span");
  dur.className = "mm-dur hidden";
  thumb.appendChild(dur);

  const check = document.createElement("label");
  check.className = "mm-check";
  const box = document.createElement("input");
  box.type = "checkbox";
  box.tabIndex = -1;
  box.checked = selected.has(f.name);
  box.setAttribute("aria-label", f.name);
  check.appendChild(box);
  check.addEventListener("click", (e) => e.stopPropagation());
  // The label keeps its click from the grid, so the box picks its file here.
  box.addEventListener("change", () => { markFocus(f.name); toggleSelected(f.name, box.checked); });
  thumb.appendChild(check);

  const name = document.createElement("div");
  name.className = "mm-name";
  name.textContent = f.name;
  name.title = f.name;
  const meta = document.createElement("div");
  meta.className = "mm-meta";
  paintMeta(meta, f);
  tile.append(thumb, name, meta);
  if (f.app) {
    const app = document.createElement("div");
    app.className = "mm-app";
    app.textContent = f.app;
    app.title = f.app;
    tile.appendChild(app);
  }
  paintDuration(tile, f);
  return tile;
}

function paintDuration(tile, f) {
  const p = probeOf(f);
  const badge = tile.querySelector(".mm-dur");
  if (!badge) return;
  const on = kind === "recordings" && p && p.duration_ms > 0;
  badge.classList.toggle("hidden", !on);
  if (on) badge.textContent = fmtDuration(p.duration_ms);
}

function tileOf(name) {
  for (const el of $("mm-grid").children) if (el.dataset.name === name) return el;
  return null;
}

function setThumbImage(thumb, url) {
  const old = thumb.querySelector(".mm-img");
  if (old) old.remove();
  thumb.querySelector("svg")?.remove();
  const img = document.createElement("img");
  img.className = "mm-img";
  img.alt = "";
  img.draggable = false;
  img.decoding = "async";
  img.src = url;
  img.addEventListener("error", () => { img.remove(); thumb.classList.add("mm-thumb-empty"); thumb.insertAdjacentHTML("afterbegin", kind === "recordings" ? FILM_SVG : IMAGE_SVG); });
  thumb.prepend(img);
  thumb.classList.remove("mm-thumb-empty");
}

// No poster could be made (no ffmpeg, or a format it cannot read): show what the webview
// can draw by itself, else a film glyph. Only the recording folder is in the asset scope; the
// screenshot folder is not (and stays out on purpose), so a screenshot whose poster failed gets
// the glyph instead of an asset URL that would be denied.
function setThumbFallback(thumb, f) {
  // buildTile already gives a cached failure its fallback, and the poster request that
  // follows lands here again: a second element would double the hidden media loads.
  if (thumb.querySelector(".mm-img")) return;
  thumb.querySelector("svg")?.remove();
  const src = kind === "recordings" ? convertFileSrc(f.path) : "";
  if (kind === "recordings" && VIDEO_TAG_EXTS.has(f.ext)) {
    const v = document.createElement("video");
    v.className = "mm-img";
    v.muted = true;
    v.preload = "metadata";
    v.src = `${src}#t=0.1`;
    thumb.prepend(v);
    thumb.classList.remove("mm-thumb-empty");
  } else if (kind === "recordings" && IMG_TAG_EXTS.has(f.ext)) {
    const img = document.createElement("img");
    img.className = "mm-img";
    img.alt = "";
    img.loading = "lazy";
    img.draggable = false;
    img.src = src;
    thumb.prepend(img);
    thumb.classList.remove("mm-thumb-empty");
  } else {
    thumb.insertAdjacentHTML("afterbegin", kind === "recordings" ? FILM_SVG : IMAGE_SVG);
  }
}

async function requestPoster(f, tile) {
  const key = posterKey(f);
  const mine = epoch;
  let url = posterUrls.get(key);
  if (url === undefined) {
    let path = null;
    try { path = await invoke("media_poster", { kind, name: f.name }); } catch (_) { path = null; }
    if (mine !== epoch) return;
    url = path ? convertFileSrc(path) : "";
    posterUrls.set(key, url);
  }
  const el = tile.isConnected ? tile : tileOf(f.name);
  const thumb = el?.querySelector(".mm-thumb");
  if (!thumb) return;
  if (url) setThumbImage(thumb, url);
  else setThumbFallback(thumb, f);
}

function renderFooter() {
  const sel = files.filter((f) => selected.has(f.name));
  // The footer text is the selection while there is one, the folder total otherwise.
  $("mm-sel").textContent = sel.length
    ? fill("mmSelected", { n: sel.length, size: fmtBytes(totalSize(sel), LANG) })
    : fill("mmCount", { n: files.length, size: fmtBytes(totalSize(files), LANG) });
  $("mm-del").disabled = sel.length === 0;
  $("mm-export").disabled = sel.length === 0;
  $("mm-export").classList.toggle("hidden", kind !== "recordings");
  $("mm-all").disabled = view.length === 0 || view.every((f) => selected.has(f.name));
  $("mm-none").disabled = sel.length === 0;
  $("mm-grid").classList.toggle("has-selection", sel.length > 0);
}

// ---------------------------------------------------------------- selection and focus

function paintSelection() {
  for (const tile of $("mm-grid").children) {
    const on = selected.has(tile.dataset.name);
    tile.classList.toggle("selected", on);
    tile.setAttribute("aria-selected", String(on));
    const box = tile.querySelector("input");
    if (box) box.checked = on;
  }
  renderFooter();
}

function toggleSelected(name, on) {
  if (on) selected.add(name);
  else selected.delete(name);
  anchorName = name;
  paintSelection();
}

// `fallback` starts the range when the file clicked last is no longer shown.
function selectRangeTo(name, fallback = focusName) {
  const names = view.map((f) => f.name);
  if (!names.includes(anchorName)) anchorName = fallback;
  const a = names.indexOf(anchorName);
  const b = names.indexOf(name);
  if (b < 0) return;
  const [from, to] = a < 0 ? [b, b] : [Math.min(a, b), Math.max(a, b)];
  for (let i = from; i <= to; i++) selected.add(names[i]);
  paintSelection();
}

function clearSelection() {
  selected = new Set();
  paintSelection();
}

// Makes a file the current one without moving the keyboard focus.
function markFocus(name) {
  focusName = name;
  for (const tile of $("mm-grid").children) tile.tabIndex = tile.dataset.name === name ? 0 : -1;
}

function setFocus(name, scroll = true) {
  markFocus(name);
  const tile = tileOf(name);
  if (tile) {
    tile.focus({ preventScroll: !scroll });
    if (scroll) tile.scrollIntoView({ block: "nearest" });
  }
}

function gridColumns() {
  const tiles = [...$("mm-grid").children];
  if (!tiles.length) return 1;
  const top = tiles[0].offsetTop;
  const n = tiles.findIndex((el) => el.offsetTop !== top);
  return n < 0 ? tiles.length : n;
}

function moveFocus(dx, dy) {
  if (!view.length) return;
  const names = view.map((f) => f.name);
  const at = Math.max(0, names.indexOf(focusName));
  const cols = gridColumns();
  let next = at + dx + dy * cols;
  if (dy !== 0 && (next < 0 || next >= names.length)) next = at; // a row edge stays put
  next = Math.max(0, Math.min(names.length - 1, next));
  setFocus(names[next]);
}

// ---------------------------------------------------------------- loading

// Answers whether this listing was taken over; a newer one may have overtaken it.
async function loadList({ keepSelection = false } = {}) {
  const mine = ++epoch;
  let list;
  try {
    list = await invoke("list_media", { kind });
  } catch (err) {
    // The files already listed stay: the folder is unreachable, not empty.
    if (mine === epoch) {
      listError = errMessageLogged(err, t, "manager");
      renderAll();
      failToast(listError);
    }
    return false;
  }
  if (mine !== epoch) return false;
  listError = "";
  files = list;
  lastListAt = Date.now();
  const names = new Set(files.map((f) => f.name));
  selected = keepSelection ? new Set([...selected].filter((n) => names.has(n))) : new Set();
  // A saved format without a matching file would hide the whole folder behind it.
  if (viewPrefs.format && !files.some((f) => f.ext === viewPrefs.format)) {
    viewPrefs.format = "";
    saveViewPrefs();
  }
  buildFilterOptions();
  renderAll();
  preview.sync();
  probeMissing(mine);
  loadDiscarded(mine);
  return true;
}

// The relist of a window that came back. A rebuilt tile or row would swallow the click that
// brought the window back, so an unchanged folder leaves them alone, and `epoch` stays: raising
// it drops the posters and lengths still on their way to the kept tiles.
async function refreshListIfChanged() {
  const mine = epoch;
  let list;
  try {
    list = await invoke("list_media", { kind });
  } catch (_) {
    loadList({ keepSelection: true });
    return;
  }
  if (mine !== epoch) return;
  // A shown ffmpeg button means the lengths are still missing: a full relist retries them.
  if (JSON.stringify(list) === JSON.stringify(files) && $("mm-get-ffmpeg").classList.contains("hidden")) {
    lastListAt = Date.now();
    loadDiscarded(mine, true);
    return;
  }
  loadList({ keepSelection: true });
}

function renderFiles() {
  computeView();
  renderGrid();
  renderFooter();
}

async function probeMissing(mine) {
  const todo = files.filter((f) => !probes.has(fileKey(f))).map((f) => f.name);
  if (todo.length) {
    measuringFor = mine;
    renderEmpty();
  }
  for (let i = 0; i < todo.length; i += PROBE_CHUNK) {
    if (mine !== epoch) return;
    const chunk = todo.slice(i, i + PROBE_CHUNK);
    let out, measured = true;
    try {
      out = await invoke("media_probe", { kind, names: chunk });
    } catch (err) {
      if (mine === epoch && String(err) === "ffmpeg-missing") {
        noPosterNote = true;
        measuringFor = 0;
        renderEmpty();
        $("mm-note").classList.remove("hidden");
        $("mm-get-ffmpeg").classList.remove("hidden");
        return;
      }
      out = [];
      measured = false;
    }
    if (mine !== epoch) return;
    for (const p of out) {
      const f = byName(p.name);
      if (f) probes.set(fileKey(f), p);
    }
    applyProbes(chunk);
    if (i + PROBE_CHUNK >= todo.length) measuringFor = 0;
    // ffmpeg answers again: the note goes and the pictures it could not make are tried anew.
    if (measured && noPosterNote && kind === "recordings") {
      noPosterNote = false;
      $("mm-note").classList.add("hidden");
      $("mm-get-ffmpeg").classList.add("hidden");
      for (const [key, url] of posterUrls) if (url === "") posterUrls.delete(key);
      renderAll();
      preview.sync();
    } else if (viewPrefs.sort === "longest" || viewPrefs.sort === "shortest" || viewPrefs.dur) {
      // The sort and the length filter may depend on lengths that just arrived: every block
      // shows, so a long folder does not look empty until the last one.
      renderFiles();
    }
  }
}

function applyProbes(names) {
  for (const name of names) {
    const f = byName(name);
    const tile = f && tileOf(name);
    if (!tile) continue;
    paintMeta(tile.querySelector(".mm-meta"), f);
    paintDuration(tile, f);
  }
}

async function loadDiscarded(mine = epoch, onlyIfChanged = false) {
  let list;
  // An unreachable folder keeps the rows shown; the file list reports it.
  try { list = await invoke("media_list_discarded", { kind }); } catch (_) { return; }
  if (mine !== epoch) return;
  if (onlyIfChanged && JSON.stringify(list) === JSON.stringify(discarded)) return;
  discarded = list;
  renderDiscarded();
}

function setKind(next) {
  if (!KINDS.includes(next)) return;
  if (next === kind && files.length) return;
  kind = next;
  viewPrefs = loadViewPrefs(kind);
  query = "";
  $("mm-search").value = "";
  selected = new Set();
  focusName = "";
  anchorName = "";
  noPosterNote = false;
  listError = "";
  $("mm-get-ffmpeg").classList.add("hidden");
  files = [];
  discarded = [];
  hideToast();
  closeCtx();
  preview.close();
  buildFilterOptions();
  renderAll();
  loadList();
}

// ---------------------------------------------------------------- discarded section

function renderDiscarded() {
  const box = $("mm-disc");
  const list = $("mm-disc-list");
  // The rebuild destroys a focused row button: remember its row, so the focus does not fall to
  // the page body and leave the next key acting on the tile the grid remembers.
  const held = list.contains(document.activeElement) ? document.activeElement : null;
  const at = held ? [...list.children].indexOf(held.closest("li")) : -1;
  const wasDelete = !!held?.classList.contains("mm-disc-del");
  box.classList.toggle("hidden", discarded.length === 0);
  if (!discarded.length) {
    // The whole section goes: the search field takes no key as a command.
    if (held) $("mm-search").focus();
    return;
  }
  $("mm-disc-label").textContent = `${t("videoDiscardedLabel")} (${discarded.length})`;
  $("mm-disc-head").setAttribute("aria-expanded", String(discOpen));
  box.classList.toggle("open", discOpen);
  list.classList.toggle("hidden", !discOpen);
  list.textContent = "";
  if (!discOpen) return;
  for (const d of discarded) {
    const li = document.createElement("li");
    const name = document.createElement("span");
    name.className = "mm-disc-name";
    name.textContent = d.name;
    name.title = d.name;
    const size = document.createElement("span");
    size.className = "mm-disc-size";
    size.textContent = fmtBytes(d.size, LANG);
    const restore = document.createElement("button");
    restore.type = "button";
    restore.className = "ghost-btn row-acts";
    restore.textContent = t("videoDiscardedRestore");
    restore.addEventListener("click", () => restoreNames([d.name], true));
    const del = document.createElement("button");
    del.type = "button";
    del.className = "ghost-btn mm-disc-del row-acts";
    del.textContent = t("videoDiscardedDeleteNow");
    del.addEventListener("click", () => deleteNow(d.name));
    li.append(name, size, restore, del);
    list.appendChild(li);
  }
  if (at < 0) return;
  const row = list.children[Math.min(at, list.children.length - 1)];
  (row?.querySelectorAll("button")[wasDelete ? 1 : 0] || $("mm-disc-head")).focus();
}

// Each entry is a name in the discarded list, or what a discard answered: the holding name can
// carry a number, so the undo names both.
async function restoreNames(entries, announce) {
  const held = (e) => (typeof e === "string" ? e : e.held);
  const names = entries.filter((e) => !restoring.has(held(e)));
  if (!names.length) return;
  for (const n of names) restoring.add(held(n));
  const asked = kind; // the user may switch the section while the files come back
  try {
    let ok = 0;
    for (const e of names) {
      const args = { kind: asked, name: held(e) };
      if (e !== args.name) args.original = e.name;
      try { if (await invoke("media_restore", args)) ok++; } catch (_) { /* counted below */ }
    }
    if (asked === kind) await loadList({ keepSelection: true });
    if (ok < names.length) failToast(t("mmRestoreFailed"));
    else if (announce) toast(t("mmRestored"));
  } finally {
    for (const n of names) restoring.delete(held(n));
  }
}

// Names a permanent delete is working on: a second click while the question or the delete
// is still open must not ask or delete again, or the failed second call toasts an error.
const deletingNow = new Set();

async function deleteNow(name) {
  if (deletingNow.has(name)) return;
  deletingNow.add(name);
  const asked = kind; // the tray or a hotkey may switch the section while the question is open
  try {
    const sure = await confirmDialog({ title: t("videoDiscardedDeleteNow"), message: t("mmDeleteNowAsk"), confirmLabel: t("videoDiscardedDeleteNow") });
    if (!sure) return;
    let ok = false;
    try { ok = await invoke("media_delete_now", { kind: asked, name }); } catch (_) { ok = false; }
    if (!ok) failToast(t("mmDeleteFailed"));
  } finally {
    deletingNow.delete(name);
  }
  if (asked === kind) loadDiscarded();
}

// ---------------------------------------------------------------- actions

// Names a discard is moving right now: a double click or a held Delete key must not send them
// again, or the second call moves nothing and its failure notice replaces the undo notice.
const discarding = new Set();
// Same for a restore: the per-row button or the undo notice clicked twice.
const restoring = new Set();

// Whether files a prompt still uses may go. A failed look is no reason to block the delete: the
// files stay restorable for a while.
async function usedFilesMayGo(asked, names) {
  let users = [];
  try { users = (await invoke("media_used_by", { kind: asked, names })) || []; } catch (_) { /* see above */ }
  if (!users.length) return true;
  const more = users.length > 3 ? ` (+${users.length - 3})` : "";
  const message = fill("mmDeleteUsedAsk", { names: users.slice(0, 3).join(", ") + more });
  return !!(await confirmDialog({ title: t("mmDelete"), message, confirmLabel: t("mmDelete") }));
}

async function discardNames(names) {
  names = names.filter((n) => byName(n) && !discarding.has(n));
  if (!names.length) return;
  const asked = kind;
  let done;
  for (const n of names) discarding.add(n);
  try {
    // The section may have been switched while the question was open.
    if (!(await usedFilesMayGo(asked, names)) || asked !== kind) return;
    try {
      [done] = await invoke("media_discard", { kind: asked, names });
    } catch (err) {
      errToast(err);
      return;
    }
    if (asked !== kind) return;
    for (const n of names) selected.delete(n);
    await loadList({ keepSelection: true });
    if (asked !== kind) return;
  } finally {
    for (const n of names) discarding.delete(n);
  }
  const moved = done.length;
  if (moved <= 0) {
    if (moved < names.length) failToast(t("mmDeleteFailed"));
    return;
  }
  // There is one toast: the files that stayed are counted beside the undo for the moved ones.
  const stayed = moved < names.length ? ` ${fill("mmDeleteFailedN", { n: names.length - moved })}` : "";
  const msg = fill("mmDeletedUndo", { n: moved }) + stayed;
  toast(msg, { label: t("undo"), onClick: () => restoreNames(done, false) }, UNDO_TOAST_MS, !!stayed);
}

// The footer counts every selected file, so an action takes them all: the shown ones first,
// then those the filter hides.
function currentTargets() {
  if (selected.size) return [...new Set([...view.map((f) => f.name).filter((n) => selected.has(n)), ...selected])];
  return focusName ? [focusName] : [];
}

async function openInEditor(name) {
  try { await invoke("media_open_in_main", { kind, name }); } catch (err) { errToast(err); }
}
async function play(name) {
  try { await invoke("media_play", { kind, name }); } catch (err) { errToast(err); }
}
async function reveal(name) {
  try { await invoke("media_reveal", { kind, name }); } catch (err) { errToast(err); }
}
async function copyFile(name) {
  try {
    const ok = await invoke("media_copy_file", { kind, name });
    if (ok) toast(t("copied")); else failToast(t("mmCopyFailed"));
  } catch (err) { errToast(err); }
}
async function copyImage(name) {
  try { await invoke("media_copy_image", { name }); toast(t("copied")); } catch (err) { errToast(err); }
}
async function copyPath(name) {
  const f = byName(name);
  if (!f) return;
  try { await copyTextChecked(invoke, f.path); toast(t("copied")); } catch (err) { errToast(err); }
}
async function exportNames(names) {
  const list = names.filter((n) => byName(n));
  if (!list.length) return;
  try { await invoke("media_export_in_main", { names: list }); } catch (err) { errToast(err); }
}

// ---------------------------------------------------------------- large view

const preview = createPreview({
  $, t, fill, invoke, convertFileSrc,
  kind: () => kind,
  view: () => view,
  byName,
  metaText,
  posterUrl: (f) => posterUrls.get(posterKey(f)) || "",
  onClose: (name) => { if (byName(name)) setFocus(name); },
  actions: {
    edit: openInEditor,
    copy: (name) => (kind === "screenshots" ? copyImage(name) : copyFile(name)),
    player: play,
    exportOne: (name) => exportNames([name]),
    reveal,
    discard: (name) => discardNames([name]),
  },
});

// ---------------------------------------------------------------- context menu

let ctxOpener = null;
function closeCtx() {
  $("mm-ctx").classList.add("hidden");
  ctxNames = [];
}

function openCtx(name, x, y) {
  const f = byName(name);
  if (!f) return;
  const multi = selected.has(name) && selected.size > 1;
  ctxNames = multi ? currentTargets() : [name];
  const menu = $("mm-ctx");
  menu.textContent = "";
  const add = (label, run, cls = "") => {
    const b = document.createElement("button");
    b.type = "button";
    b.setAttribute("role", "menuitem");
    if (cls) b.className = cls;
    b.textContent = label;
    b.addEventListener("click", () => { closeCtx(); run(); });
    menu.appendChild(b);
  };
  const sep = () => { const s = document.createElement("div"); s.className = "ctx-sep"; menu.appendChild(s); };
  if (!multi) {
    add(t("mmView"), () => preview.open(name));
    add(t("mmOpenEditor"), () => openInEditor(name));
    if (kind === "recordings") add(t("mmOpenPlayer"), () => play(name));
    add(t("mmShowInFolder"), () => reveal(name));
    if (kind === "screenshots") add(t("mmCopyImage"), () => copyImage(name));
    add(t("mmCopyFile"), () => copyFile(name));
    add(t("mmCopyPath"), () => copyPath(name));
  }
  // Closing the menu empties ctxNames before the action runs.
  const names = ctxNames.slice();
  if (kind === "recordings") add(t("videoCleanupExportSelected"), () => exportNames(names));
  sep();
  add(t("mmDelete"), () => discardNames(names), "danger");
  if (!menu.contains(document.activeElement)) ctxOpener = document.activeElement;
  placePopoverAt(menu, x, y);
  menu.querySelector("button")?.focus();
}

$("mm-ctx").addEventListener("keydown", (e) => {
  const items = [...$("mm-ctx").querySelectorAll("button")];
  const at = items.indexOf(document.activeElement);
  if (e.key === "ArrowDown") { e.preventDefault(); items[(at + 1) % items.length]?.focus(); }
  else if (e.key === "ArrowUp") { e.preventDefault(); items[(at - 1 + items.length) % items.length]?.focus(); }
});
document.addEventListener("pointerdown", (e) => {
  if (!$("mm-ctx").classList.contains("hidden") && !$("mm-ctx").contains(e.target)) closeCtx();
});
window.addEventListener("blur", closeCtx);

// ---------------------------------------------------------------- events

const grid = $("mm-grid");

grid.addEventListener("click", (e) => {
  const tile = e.target.closest(".mm-tile");
  if (!tile) return;
  const name = tile.dataset.name;
  const before = focusName;
  setFocus(name, false);
  if (e.shiftKey) { selectRangeTo(name, before); return; }
  anchorName = name;
  if (e.ctrlKey || e.metaKey) { toggleSelected(name, !selected.has(name)); return; }
  // A click shows the file large in this window; editing is one button away there.
  preview.open(name);
});

grid.addEventListener("contextmenu", (e) => {
  const tile = e.target.closest(".mm-tile");
  e.preventDefault();
  if (!tile) return;
  const name = tile.dataset.name;
  if (!selected.has(name)) { selected = new Set(); paintSelection(); }
  setFocus(name, false);
  openCtx(name, e.clientX, e.clientY);
});

document.addEventListener("keydown", (e) => {
  const modal = $("confirm-modal");
  if (!modal.classList.contains("hidden")) {
    if (e.key === "Tab") trapTabWithin(modal, e);
    if (e.key === "Escape") { e.preventDefault(); dismissConfirm(); }
    return;
  }
  const inField = e.target instanceof HTMLElement && e.target.closest("input[type=search], input[type=text], select, textarea");
  // One press removes one thing: a held Delete, or Enter held on the large view's button, must
  // not go on through the neighbours.
  if (e.repeat && (e.key === "Delete" || (e.key === "Enter" && e.target?.id === "mm-view-del"))) { e.preventDefault(); return; }
  if (e.key === "Escape" && !$("mm-ctx").classList.contains("hidden")) {
    closeCtx();
    if (ctxOpener?.isConnected) ctxOpener.focus();
    e.preventDefault();
    return;
  }
  if (preview.isOpen()) {
    if (preview.onKey(e)) e.preventDefault();
    return;
  }
  if (e.key === "Escape") {
    if (inField && e.target.id === "mm-search" && e.target.value) {
      e.target.value = "";
      query = "";
      renderAll();
      e.preventDefault();
      return;
    }
    if (document.querySelector(".num-pop:not(.hidden)")) return;
    if (selected.size) { clearSelection(); e.preventDefault(); return; }
    appWin.close().catch(() => {});
    return;
  }
  if (inField) return;
  if (e.key === "ArrowRight") { e.preventDefault(); moveFocus(1, 0); }
  else if (e.key === "ArrowLeft") { e.preventDefault(); moveFocus(-1, 0); }
  else if (e.key === "ArrowDown") { e.preventDefault(); moveFocus(0, 1); }
  else if (e.key === "ArrowUp") { e.preventDefault(); moveFocus(0, -1); }
  else if (e.key === "Home") { e.preventDefault(); if (view[0]) setFocus(view[0].name); }
  else if (e.key === "End") { e.preventDefault(); if (view.length) setFocus(view[view.length - 1].name); }
  else if (e.key === "Enter") {
    if (e.target instanceof HTMLButtonElement && !e.target.classList.contains("mm-tile")) return;
    if (focusName) { e.preventDefault(); preview.open(focusName); }
  } else if (e.key === " ") {
    if (e.target instanceof HTMLButtonElement || !focusName) return;
    e.preventDefault();
    toggleSelected(focusName, !selected.has(focusName));
  } else if (e.key === "Delete") {
    if (e.target instanceof HTMLButtonElement && !e.target.classList.contains("mm-tile")) return;
    const names = currentTargets();
    if (names.length) { e.preventDefault(); discardNames(names); }
  } else if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "a") {
    e.preventDefault();
    selected = new Set(view.map((f) => f.name));
    paintSelection();
  }
});

$("mm-search").addEventListener("input", (e) => { query = e.target.value; renderAll(); });
function onViewChange() {
  viewPrefs = { sort: $("mm-sort").value, format: $("mm-format").value, age: $("mm-age").value, size: $("mm-size").value, dur: $("mm-dur").value };
  saveViewPrefs();
  renderAll();
}
for (const id of ["mm-sort", "mm-format", "mm-age", "mm-size", "mm-dur"]) {
  attachSelectPicker($(id));
  $(id).addEventListener("change", onViewChange);
}
function refreshMedia() {
  posterUrls.clear();
  probes.clear();
  noPosterNote = false;
  $("mm-get-ffmpeg").classList.add("hidden");
  loadList({ keepSelection: true });
}
$("mm-refresh").addEventListener("click", refreshMedia);
$("mm-get-ffmpeg").addEventListener("click", async (e) => {
  if (ffmpegDownloadActive()) {
    invoke("cancel_ffmpeg_download").catch(() => {});
    return;
  }
  if (await requestFfmpegDownload(t, errToast, e.currentTarget)) {
    toast(t("ffmpegDownloadDone"));
    refreshMedia();
  }
});
$("mm-all").addEventListener("click", () => { selected = new Set(view.map((f) => f.name)); paintSelection(); });
$("mm-none").addEventListener("click", clearSelection);
$("mm-del").addEventListener("click", () => discardNames(currentTargets().filter((n) => selected.has(n))));
$("mm-export").addEventListener("click", () => exportNames([...selected]));
$("mm-close").addEventListener("click", () => { appWin.close().catch(() => {}); });
$("mm-disc-head").addEventListener("click", () => { discOpen = !discOpen; renderDiscarded(); });
$("mm-empty-btn").addEventListener("click", () => { invoke("media_open_setting", { key: "screenshotSave" }).catch(errToast); });
for (const b of document.querySelectorAll("#mm-kind button")) {
  b.addEventListener("click", () => {
    if (b.dataset.kind === kind) return;
    // Through the backend: it also drops the poster jobs queued for the grid being left.
    invoke("open_media_manager", { kind: b.dataset.kind }).catch(() => setKind(b.dataset.kind));
  });
}

syncWinButtons = wireWinButtons({ win: appWin, ...insertWinButtons($("mm-close"), "mm"), translate: t });

// A window that regains focus shows what changed in the folder meanwhile.
window.addEventListener("focus", () => {
  if (Date.now() - lastListAt > REFOCUS_RELIST_MS && TX) refreshListIfChanged();
});

listen("manager-kind", (e) => setKind(String(e.payload)));
let themePushed = false; // a pushed theme is newer than the answer the boot read waits for
listen("theme-changed", (e) => { themePushed = true; applyTheme(e.payload?.theme, e.payload?.vars); });
listen("language-changed", () => { invoke("get_settings").then((s) => { settings = s; return loadTexts(s); }).catch(() => {}); });
listen("settings-changed", () => { invoke("get_settings").then((s) => { settings = s; renderEmpty(); }).catch(() => {}); });

// ---------------------------------------------------------------- boot

(async () => {
  const initial = new URLSearchParams(location.search).get("kind");
  kind = KINDS.includes(initial) ? initial : "recordings";
  viewPrefs = loadViewPrefs(kind);
  try {
    const [theme, vars, s] = await Promise.all([invoke("current_theme"), invoke("theme_vars"), invoke("get_settings")]);
    settings = s;
    if (!themePushed) applyTheme(theme, vars);
    await loadTexts(s);
  } catch (err) {
    errToast(err);
  }
  buildFilterOptions();
  await loadList();
  setFocus(focusName, false);
})();
