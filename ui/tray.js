// Custom Windows-11-style tray context menu, opened instead of the native popup when
// trayCustomMenu is on. Every entry runs the same activation as the plain tray menu
// (tray_window_activate -> handle_tray_menu_id -> fire_tray_copy), so placeholder
// dialogs, cooldown and chains stay in the main window. All text comes pre-translated
// from the backend; this file draws rows.
import { applyFloatTheme } from "./floattheme.js";
import { APP_NAME } from "./brand.js";
import { hexToRgb, inkFor, onPointerMoved, resolveLang } from "./floatShared.js";

// Frameless window: the title is invisible in the app but shows in the Alt-Tab
// switcher, so it comes from the brand rather than a hardcoded English word.
document.title = APP_NAME;

const { invoke } = window.__TAURI__.core;
const { listen } = window.__TAURI__.event;

const cardEl = document.getElementById("card");
const rowsEl = document.getElementById("rows");
const searchEl = document.getElementById("tray-search");

let rows = []; // flattened, in visual order: { id, el }
let active = -1;
let closed = true; // hidden until the first open

// A closed menu is only hidden: its field keeps neither the text nor the keyboard.
function release() {
  closed = true;
  searchEl.value = "";
  searchEl.blur();
}

function close() {
  if (closed) return;
  release();
  invoke("tray_window_close").catch(() => { closed = false; });
}

function activate(id) {
  if (closed) return;
  release();
  invoke("tray_window_activate", { id }).catch(() => { closed = false; });
}

// Same four kinds, same fallback tint as the native menu's tray_kind_tint.
const KIND_TINT = { text: [90, 100, 114], image: [47, 111, 237], media: [139, 92, 246], file: [224, 138, 30] };

// Same four glyphs as the native menu's hand-drawn 16x16 icon chips (tray_icon_pixels in
// tray.rs), redrawn as vectors: a colored chip (the prompt's tile color, or the kind's
// tint) with a glyph on top, ink flipped light/dark by the chip's brightness. Glyphs are
// plain lists of SVG shape descriptors built with createElementNS, so a prompt's color
// string never runs through innerHTML.
const KIND_GLYPH = {
  text: [
    { tag: "path", d: "M4 5h10M4 8.2h10M4 11.4h7", strokeWidth: "1.6", strokeLinecap: "round" },
  ],
  image: [
    { tag: "rect", x: "3", y: "3.5", width: "12", height: "10", rx: "1.3", strokeWidth: "1.4", fill: "none" },
    { tag: "circle", cx: "6.3", cy: "7", r: "1.05" },
    {
      tag: "path",
      d: "M3.8 12.2l3.3-3.5 2.5 2.4 2-2.1 3.1 3.2",
      strokeWidth: "1.4",
      fill: "none",
      strokeLinecap: "round",
      strokeLinejoin: "round",
    },
  ],
  media: [{ tag: "path", d: "M5.5 4v10l8-5-8-5z" }],
  file: [
    { tag: "path", d: "M5 2.5h5l3 3v10H5z", fill: "none", strokeWidth: "1.4", strokeLinejoin: "round" },
    { tag: "path", d: "M10 2.5v3h3", fill: "none", strokeWidth: "1.4", strokeLinejoin: "round" },
    { tag: "path", d: "M7 9.5h4M7 12h4", strokeWidth: "1.3", strokeLinecap: "round" },
  ],
};

const SVG_NS = "http://www.w3.org/2000/svg";
const ATTR_NAME = { strokeWidth: "stroke-width", strokeLinecap: "stroke-linecap", strokeLinejoin: "stroke-linejoin" };

function iconEl(kind, color) {
  const fill = hexToRgb(color) || KIND_TINT[kind] || KIND_TINT.text;
  const ink = inkFor("#" + fill.map((c) => c.toString(16).padStart(2, "0")).join("")) === "#000000" ? "#181a1f" : "#fff";
  const chip = document.createElement("span");
  chip.className = "tray-menu-icon";
  chip.style.background = `rgb(${fill[0]}, ${fill[1]}, ${fill[2]})`;
  const svg = document.createElementNS(SVG_NS, "svg");
  svg.setAttribute("viewBox", "0 0 18 18");
  svg.setAttribute("width", "14");
  svg.setAttribute("height", "14");
  svg.setAttribute("fill", ink);
  svg.setAttribute("stroke", ink);
  for (const shape of KIND_GLYPH[kind] || KIND_GLYPH.text) {
    const el = document.createElementNS(SVG_NS, shape.tag);
    for (const [key, val] of Object.entries(shape)) {
      if (key === "tag") continue;
      el.setAttribute(ATTR_NAME[key] || key, val);
    }
    svg.appendChild(el);
  }
  chip.appendChild(svg);
  return chip;
}

// The two app actions (open, quit) carry a plain monochrome glyph instead of a coloured
// chip, so they read as commands and not as prompts. Same 20px slot as the chip.
const ACTION_PATH = { open: "M3 4.5h12v9H3zM3 7h12", quit: "M9 2.5v6M5.2 5a5.5 5.5 0 1 0 7.6 0" };
function actionIcon(kind) {
  const slot = document.createElement("span");
  slot.className = "tray-menu-action-icon";
  const svg = document.createElementNS(SVG_NS, "svg");
  svg.setAttribute("viewBox", "0 0 18 18");
  svg.setAttribute("width", "14");
  svg.setAttribute("height", "14");
  svg.setAttribute("fill", "none");
  svg.setAttribute("stroke", "currentColor");
  svg.setAttribute("stroke-width", "1.4");
  svg.setAttribute("stroke-linecap", "round");
  svg.setAttribute("stroke-linejoin", "round");
  const path = document.createElementNS(SVG_NS, "path");
  path.setAttribute("d", ACTION_PATH[kind]);
  svg.appendChild(path);
  slot.appendChild(svg);
  return slot;
}

function setActive(i) {
  rows[active]?.el.classList.remove("active");
  rows[active]?.el.setAttribute("aria-selected", "false");
  active = i;
  rows[active]?.el.classList.add("active");
  rows[active]?.el.setAttribute("aria-selected", "true");
  // The search field keeps the focus, so the highlighted row is announced through it.
  if (rows[active]) searchEl.setAttribute("aria-activedescendant", rows[active].el.id);
  else searchEl.removeAttribute("aria-activedescendant");
  rows[active]?.el.scrollIntoView({ block: "nearest" });
}

function addRow(id, label, icon, cls) {
  const row = document.createElement("div");
  row.className = "tray-menu-row" + (cls ? " " + cls : "");
  row.dataset.id = id;
  row.id = `tray-opt-${rows.length}`;
  row.setAttribute("role", "option");
  row.setAttribute("aria-selected", "false");
  if (icon) row.appendChild(icon);
  const name = document.createElement("span");
  name.className = "tray-menu-row-name";
  name.textContent = label;
  row.appendChild(name);
  // Keep focus (and the keyboard highlight) inside the window on a mouse click.
  row.addEventListener("mousedown", (e) => e.preventDefault());
  row.addEventListener("click", () => activate(id));
  onPointerMoved(row, () => {
    const i = rows.findIndex((r) => r.el === row);
    if (i !== active) setActive(i);
  });
  rowsEl.appendChild(row);
  rows.push({ id, el: row });
}

function addHeader(text) {
  if (!text) return; // the search-result section has no title, so it draws no bar
  const head = document.createElement("div");
  head.className = "tray-menu-head";
  head.setAttribute("role", "presentation");
  head.textContent = text;
  rowsEl.appendChild(head);
}

function addSeparator() {
  const sep = rowsEl.appendChild(document.createElement("div"));
  sep.className = "tray-menu-sep";
  sep.setAttribute("role", "presentation");
}

// Draws the rows below the always-present search field: the recording controls, then the
// fixed favourites/recents sections or the caller's search-result list, then show/quit.
// Cheap enough to re-run on every keystroke (a couple dozen rows).
function renderRows(recEntries, sections, showLabel, quitLabel) {
  rowsEl.innerHTML = "";
  rows = [];
  for (const entry of recEntries || []) addRow(entry.id, entry.label, null);
  if ((recEntries || []).length) addSeparator();
  for (const section of sections || []) {
    const entries = section.entries || [];
    if (!entries.length) continue;
    addHeader(section.title);
    for (const entry of entries) addRow(entry.id, entry.label, iconEl(entry.kind, entry.color));
    addSeparator();
  }
  addRow("show", showLabel || "", actionIcon("open"), "tray-menu-action");
  addSeparator();
  addRow("quit", quitLabel || "", actionIcon("quit"), "tray-menu-action");
  setActive(rows.length ? 0 : -1);
}

function render(plan) {
  renderRows(plan.recEntries, plan.sections, plan.showLabel, plan.quitLabel);
}

// The first keystroke in the filter field hands over to the quick launcher, which the
// backend builds with what was typed so far. This window keeps the focus and every
// further key lands in this field until the launcher page is up and the backend gives it
// the focus; that is when this window blurs, so the field holds exactly what was typed up
// to the switch. It is passed on once, complete, and this window closes. Keys typed after
// the switch go to the launcher, which puts the passed-on text in front of them. A
// launcher that never takes the focus gets the text after HANDOFF_MAX_MS anyway. Arrow
// keys and Enter on the fixed rows work before typing.
const HANDOFF_MAX_MS = 3000;
let handover = null; // set once the first keystroke started the hand-off
let tailSent = false;
let tailTimer = 0;
function sendTail() {
  if (tailSent || !handover) return;
  tailSent = true;
  clearTimeout(tailTimer);
  invoke("tray_launcher_prefill", { query: searchEl.value }).catch(() => {}).then(close);
}
// Escape while the launcher is still coming up takes that launcher down again.
function cancelHandover() {
  tailSent = true;
  clearTimeout(tailTimer);
  handover.then(() => invoke("launcher_close")).catch(() => {});
}
function onSearchInput(e) {
  if (closed) { searchEl.value = ""; return; }
  // A half-composed input method text is not passed on; compositionend hands over the whole word.
  if (handover || e?.isComposing) return;
  handover = invoke("tray_open_launcher", { query: searchEl.value }).catch(() => {});
  tailTimer = setTimeout(sendTail, HANDOFF_MAX_MS);
}

document.addEventListener("keydown", (e) => {
  if (closed) { e.preventDefault(); return; }
  if (e.isComposing) return; // the IME owns its own keys
  // Once the launcher has the typed text the rows are no longer in play: an Enter
  // that lands before the focus moves must not activate the first row (a favourite,
  // or Stop while a recording runs).
  if (handover && (e.key === "Enter" || e.key === "ArrowDown" || e.key === "ArrowUp")) return;
  if (e.key === "Escape") {
    e.preventDefault();
    if (handover) cancelHandover();
    close();
  } else if (e.key === "ArrowDown") {
    e.preventDefault();
    setActive(Math.min(active + 1, rows.length - 1));
  } else if (e.key === "ArrowUp") {
    e.preventDefault();
    setActive(Math.max(active - 1, 0));
  } else if (e.key === "Enter") {
    e.preventDefault();
    const id = rows[active]?.id;
    if (id) activate(id);
  }
});

// Grace period: the backend shows the window and only then takes focus, and a blur fired
// in that hand-off would close the menu before anything was on screen.
let openedAt = Date.now();
const BLUR_GRACE_MS = 400;
let blurTimer = 0; // the deferred close of a blur inside the grace window
window.addEventListener("blur", () => {
  if (handover) { sendTail(); return; } // the launcher took the focus: pass on the text, then close
  if (closed) return; // hidden between opens: nothing to close
  const left = BLUR_GRACE_MS - (Date.now() - openedAt);
  if (left <= 0) close();
  // A blur inside the hand-off window is deferred, not dropped: if the user clicks
  // another app in that same instant, ignoring the blur would strand this always-on-top
  // menu on screen. Close once the grace window ends, unless this window is focused again
  // by then.
  else {
    clearTimeout(blurTimer);
    blurTimer = setTimeout(() => { if (!document.hasFocus() && !handover) close(); }, left);
  }
});
document.body.addEventListener("mousedown", (e) => {
  if (!cardEl.contains(e.target) && !handover) close();
});

// The page language follows the UI language so a screen reader picks the right voice; it
// is not on the critical path of an open, so it never delays the reveal.
function syncDocLang() {
  Promise.all([invoke("get_settings"), import("./i18n.js")])
    .then(([s, { LANGS }]) => { document.documentElement.lang = resolveLang(s.language, LANGS); })
    .catch(() => {});
}

// The window lives on between opens (hidden), so every open starts from a clean
// slate: the backend parks the plan, says "tray-open", and this page takes it, draws
// it and only then asks to be shown. No plan waiting (the warm-up boot) = nothing.
async function openMenu() {
  const plan = await invoke("tray_window_plan").catch(() => null);
  if (!plan) return;
  clearTimeout(tailTimer);
  clearTimeout(blurTimer); // a stale deferred close must not hit this fresh open
  handover = null;
  tailSent = false;
  closed = false;
  searchEl.value = "";
  render(plan);
  searchEl.placeholder = plan.searchPh || "";
  searchEl.setAttribute("aria-label", plan.searchPh || "");
  searchEl.hidden = !plan.searchOn;
  syncDocLang();
  openedAt = Date.now();
  await invoke("tray_window_reveal").catch(() => {});
  if (plan.searchOn && !closed) searchEl.focus();
}

async function boot() {
  let pushed = false; // a change that arrives while the answers are on their way is newer
  await listen("theme-changed", (e) => { pushed = true; applyFloatTheme(e.payload?.theme, e.payload?.vars); });
  const [theme, themeVars] = await Promise.all([
    invoke("current_theme").catch(() => null),
    invoke("theme_vars").catch(() => ({})),
  ]);
  if (!pushed) applyFloatTheme(theme, themeVars);
  searchEl.addEventListener("input", onSearchInput);
  searchEl.addEventListener("compositionend", onSearchInput);
  await listen("tray-open", openMenu);
  openMenu(); // an open that arrived while this page was still loading
}

boot();
