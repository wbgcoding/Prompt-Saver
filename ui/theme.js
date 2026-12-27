// Themes and the custom theme editor.
import { $, assignCOLORS, assignSettings, CLEAR_SVG, closeColorPop, DEFAULT_COLORS, emit, errToast, flag, HEX_RE, hideRestoringFocus, invoke, libraryEl, openColorPop, PALETTE_LEN, rememberOpener, settings, t, toast } from "./core.js";
import { themeColorScheme } from "./floatShared.js";
import { renderLibrary } from "./library.js";
import { isHistoryTabOpen, renderJournal } from "./journal.js";
import { fontStack } from "./fonts.js";
import { fitCache } from "./tiles.js";
import { confirmDialog } from "./dialog.js";
import { attachSelectPicker } from "./selectpop.js";
import { deriveTheme, readableTokens } from "./themeDerive.js";
import { shake } from "./motion.js";
import { crossfade, fadePending, settleFade } from "./scenes.js";

// ---- Helpers ----
// Custom themes: the colour tokens of the `:root` block in main.css that a
// custom theme may override. Everything else stays with the inherited base theme.
export const THEME_VARS = ["bg", "surface", "surface-2", "fg", "muted", "border", "accent", "accent-fg", "danger"];
// The two colours a theme is authored from, in the order the editor shows them. The other
// seven tokens are derived from them (themeDerive.js) and stored with the theme.
export const THEME_EDIT_VARS = ["bg", "accent"];
// The built-in themes a custom theme can inherit from ("system" is not one of
// them: it has no rules of its own). Order matches the settings dropdown.
export const BUILTIN_THEMES = ["light", "dark", "programmer", "neon", "cyberpunk", "ocean"];

export const customThemes = () => (flag("customThemes") ? settings.custom_themes || [] : []);
export const customThemeId = (pref) => (String(pref || "").startsWith("custom:") ? String(pref).slice(7) : "");
export const findCustomTheme = (pref) => customThemes().find((c) => c.id === customThemeId(pref)) || null;

// Overrides of the active theme, straight from the local settings: the backend
// sends the same set with every theme-changed event.
export function activeThemeVars() {
  return findCustomTheme(settings.theme)?.vars || {};
}

// `theme` is always a built-in key (a custom theme resolves to its base first);
// `vars` are the colour tokens layered on top as inline styles.
let shownTheme = null;
export function applyTheme(theme, vars) {
  const colors = vars ?? activeThemeVars();
  const key = JSON.stringify([theme || "", colors || {}]);
  const first = shownTheme === null;
  // The backend answers the switch and announces it too: the second call must not cut the fade.
  if (key === shownTheme && fadePending()) return;
  const same = key === shownTheme;
  shownTheme = key;
  if (first || same) setTheme(theme, colors);
  else crossfade(() => setTheme(theme, colors));
}

function setTheme(theme, vars) {
  if (theme) document.documentElement.setAttribute("data-theme", theme);
  // Lets a native control we do not style ourselves: the video element's own
  // three-dot menu: follow dark/light instead of always drawing light.
  document.documentElement.style.colorScheme = themeColorScheme(theme);
  applyThemeVars(vars);
}

// Tokens that carry text, with the stored colours that move each. They are never stored: a
// custom theme gets them when it is applied, a built-in one has its own in the stylesheet.
const SURFACE_VARS = ["bg", "surface", "surface-2", "border"];
const TEXT_TOKENS = {
  "accent-strong": ["accent", "accent-fg"],
  "accent-text": ["accent", ...SURFACE_VARS],
  "danger-strong": ["danger"],
  "danger-text": ["danger", ...SURFACE_VARS],
};

// Inline overrides are the whole custom-theme mechanism, so always clear the full
// set first: switching to a built-in theme must leave nothing behind.
export function applyThemeVars(vars) {
  settleFade(); // a switch still waiting for its frame must not paint over this
  const style = document.documentElement.style;
  for (const key of THEME_VARS) style.removeProperty(`--${key}`);
  style.removeProperty("--shadow");
  for (const token of Object.keys(TEXT_TOKENS)) style.removeProperty(`--${token}`);
  style.removeProperty("--select-chevron");
  for (const [key, value] of Object.entries(vars || {})) {
    if (THEME_VARS.includes(key) && HEX_RE.test(value)) style.setProperty(`--${key}`, value);
  }
  // The window glow is the base theme's, so a custom accent would sit in a shadow of the
  // wrong colour and not follow an edit; derive it.
  const accent = vars?.accent;
  if (HEX_RE.test(accent || "")) {
    style.setProperty("--shadow", `0 8px 28px color-mix(in srgb, ${accent} 32%, transparent)`);
  }
  applyTextTokens(vars || {});
  // Same reasoning as --shadow: a data-URI SVG cannot hold a var(), so a custom theme's
  // muted colour needs its own baked chevron or every select keeps the base theme's arrow
  // colour.
  const muted = vars?.muted;
  if (HEX_RE.test(muted || "")) {
    style.setProperty("--select-chevron", selectChevronVar(muted));
  }
}

// A colour the theme does not set itself still comes from its base theme, read off the page.
function applyTextTokens(vars) {
  const own = THEME_VARS.filter((key) => HEX_RE.test(vars[key] || ""));
  if (!own.length) return;
  const root = document.documentElement;
  const base = typeof getComputedStyle === "function" ? getComputedStyle(root) : null;
  const colors = {};
  for (const key of THEME_VARS) {
    const value = own.includes(key) ? vars[key] : base?.getPropertyValue(`--${key}`).trim();
    if (HEX_RE.test(value || "")) colors[key] = value;
  }
  for (const [token, value] of Object.entries(readableTokens(colors))) {
    if (TEXT_TOKENS[token].some((key) => own.includes(key))) root.style.setProperty(`--${token}`, value);
  }
}

// Built-in themes that no longer exist, and the one each renders as now (the removed
// Black & White theme was a light one). The backend rewrites a stored value on load;
// this keeps a not yet migrated copy from falling through to "system".
const RETIRED_BASES = { mono: "light" };

// Which built-in theme a preference renders as. A custom theme keeps its base even
// while the feature is switched off, so the dropdown still shows something truthful.
export function themeBase(pref) {
  const id = customThemeId(pref);
  if (!id) return pref;
  const raw = (settings.custom_themes || []).find((c) => c.id === id);
  const base = raw && (RETIRED_BASES[raw.base] || raw.base);
  return BUILTIN_THEMES.includes(base) ? base : "system";
}

// The one JS-side copy of the data-URI SVG every built-in theme bakes into main.css (with
// that theme's --muted colour substituted, since a data URI cannot hold a var()); used to
// derive --select-chevron for a custom theme's runtime override. Keep in sync with the
// CSS copy.
export const selectChevronVar = (hex) =>
  `url("data:image/svg+xml,%3Csvg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 24 24' fill='none' stroke='%23${hex.slice(1)}' stroke-width='2' stroke-linecap='round' stroke-linejoin='round'%3E%3Cpath d='M6 9l6 6 6-6'/%3E%3C/svg%3E")`;

// Load the custom palette from settings (ui_texts.palette = JSON hex array), or
// fall back to defaults. Invalid/partial data is ignored so colors never break.
export function loadPalette() {
  let custom = null;
  try {
    const raw = settings.ui_texts?.palette;
    if (raw) {
      const arr = JSON.parse(raw);
      if (Array.isArray(arr) && arr.length === PALETTE_LEN && arr.every((c) => HEX_RE.test(c))) {
        custom = arr;
      }
    }
  } catch (_) { /* malformed -> defaults */ }
  assignCOLORS(custom ? ["", ...custom] : [...DEFAULT_COLORS]);
}

export function refreshColorUI() {
  if (!libraryEl.classList.contains("hidden")) renderLibrary();
  if (isHistoryTabOpen()) renderJournal();
}

export function applyTileStyle() {
  const root = document.documentElement.style;
  root.setProperty("--tile-font", fontStack(settings.tile_font));
  // tile_size 0 = auto-fit (per-tile, handled after every grid render).
  root.setProperty("--tile-size", `${settings.tile_size || 15}px`);
  fitCache.clear(); // font metrics changed -> cached fit sizes are stale
}

// ---- Custom theme editor ----
export const THEME_LABELS = {
  light: "themeLight", dark: "themeDark", programmer: "themeProgrammer", neon: "themeNeon",
  cyberpunk: "themeCyberpunk", ocean: "themeOcean",
};
export const THEME_VAR_LABELS = { bg: "themeVarBg", accent: "themeVarAccent" };

// The theme tokens are authored as hex or rgba(), and a color picker needs hex.
// Alpha is dropped: only a value the user actually overrides is ever stored.
export function cssColorToHex(value) {
  const v = String(value || "").trim();
  const hex = /^#([0-9a-f]{3}|[0-9a-f]{6})$/i.exec(v);
  if (hex) {
    const d = hex[1];
    return `#${(d.length === 3 ? [...d].map((c) => c + c).join("") : d)}`.toLowerCase();
  }
  const rgb = /^rgba?\(([^)]+)\)$/i.exec(v);
  if (rgb) {
    const parts = rgb[1].split(/[\s,/]+/).filter(Boolean).slice(0, 3);
    if (parts.length === 3) {
      const to = (p) => {
        const n = p.endsWith("%") ? (parseFloat(p) * 255) / 100 : parseFloat(p);
        return Math.max(0, Math.min(255, Math.round(n || 0))).toString(16).padStart(2, "0");
      };
      return `#${parts.map(to).join("")}`;
    }
  }
  return "#808080"; // unreadable value: a neutral starting point beats a broken input
}

// The colours a base theme resolves to. Only :root carries the theme rules, so the
// probe runs on the document element itself and restores its state right away:
// no frame is painted in between, so nothing flickers.
export function baseThemeColors(base) {
  const root = document.documentElement;
  const prevTheme = root.getAttribute("data-theme");
  const prevVars = THEME_VARS.map((key) => [key, root.style.getPropertyValue(`--${key}`)]);
  root.setAttribute("data-theme", base);
  for (const key of THEME_VARS) root.style.removeProperty(`--${key}`);
  const style = getComputedStyle(root);
  const out = {};
  for (const key of THEME_VARS) out[key] = cssColorToHex(style.getPropertyValue(`--${key}`));
  if (prevTheme != null) root.setAttribute("data-theme", prevTheme);
  for (const [key, value] of prevVars) if (value) root.style.setProperty(`--${key}`, value);
  return out;
}

// The theme being edited, and the state to return to when the editor is cancelled
// (it previews on the real window, so cancelling has to undo it).
export let themeDraft = null;
export let themeRestore = null;
// The draft as it looked when the editor opened, so "Revert changes" undoes this
// session's edits without closing the editor. Separate from themeRestore, the real
// window's pre-edit theme (used only when the whole editor is cancelled).
export let themeDraftStart = null;

export function newThemeDraft() {
  const current = document.documentElement.getAttribute("data-theme");
  return {
    id: "",
    name: t("themeNewName"),
    base: BUILTIN_THEMES.includes(current) ? current : "light",
    vars: {},
  };
}

export function draftFrom(theme) {
  return { id: theme.id, name: theme.name, base: theme.base, vars: { ...(theme.vars || {}) } };
}

// Live preview. Writing the variables costs a style recalc the browser coalesces into the
// next frame; there is no grid rebuild. The broadcast to the pill and folder windows
// (each repaints on it) is coalesced to one per frame, so dragging a colour stays smooth.
export function previewThemeDraft() {
  if (!themeDraft) return;
  document.documentElement.setAttribute("data-theme", themeDraft.base);
  document.documentElement.style.colorScheme = themeColorScheme(themeDraft.base);
  applyThemeVars(themeDraft.vars);
  // The pills and folders only hear the backend's theme-changed event, which fires on a
  // real switch; without this broadcast the preview would stop at the main window's edge.
  broadcastThemeSoon(themeDraft.base, themeDraft.vars);
}

let themeBroadcastFrame = 0;
let themeBroadcastPending = null;
function broadcastThemeSoon(theme, vars) {
  themeBroadcastPending = { theme, vars: { ...vars } };
  if (themeBroadcastFrame) return;
  themeBroadcastFrame = requestAnimationFrame(() => {
    themeBroadcastFrame = 0;
    const pending = themeBroadcastPending;
    themeBroadcastPending = null;
    if (pending) broadcastTheme(pending.theme, pending.vars, true);
  });
}
function cancelThemeBroadcast() {
  if (themeBroadcastFrame) cancelAnimationFrame(themeBroadcastFrame);
  themeBroadcastFrame = 0;
  themeBroadcastPending = null;
}

// Same payload shape the backend emits, so the small windows need no new listener. A preview is
// marked: the event also reaches the sending window, which has painted the draft already.
export function broadcastTheme(theme, vars, preview) {
  emit("theme-changed", { theme, vars: vars || {}, ...(preview && { preview }) }).catch(() => {});
}

// A theme the backend announces while the editor is open (Windows switching between light and
// dark) is what Cancel returns to, and the draft stays on screen. Not while the editor saves or
// deletes: that announcement is its own result.
export function holdThemeForEditor(theme, vars) {
  if (!themeDraft || writingTheme) return false;
  themeRestore = { theme, vars };
  previewThemeDraft();
  return true;
}

export function openThemeEditor() {
  if (!flag("customThemes")) return;
  themeRestore = {
    theme: document.documentElement.getAttribute("data-theme"),
    vars: { ...activeThemeVars() },
  };
  const active = findCustomTheme(settings.theme);
  themeDraft = active ? draftFrom(active) : newThemeDraft();
  themeDraftStart = draftFrom(themeDraft);
  rememberOpener($("theme-modal"));
  $("theme-modal").classList.remove("hidden");
  renderThemeEditor();
  previewThemeDraft();
}

export function closeThemeEditor(revert = true) {
  if (revert && writingTheme) return; // the running save or delete closes the editor itself
  hideRestoringFocus($("theme-modal"));
  closeColorPop();
  cancelThemeBroadcast(); // a queued preview frame must not land after the revert, save or delete
  if (revert && themeRestore) {
    applyTheme(themeRestore.theme, themeRestore.vars);
    broadcastTheme(themeRestore.theme, themeRestore.vars); // undo the preview in the pills too
  }
  themeDraft = null;
  themeRestore = null;
  themeDraftStart = null;
}

// Edits of the draft that closing it or picking another one would drop.
function themeDraftChanged() {
  if (!themeDraft || !themeDraftStart) return false;
  const shape = (d) => JSON.stringify([d.name, d.base, Object.entries(d.vars).sort()]);
  return shape(themeDraft) !== shape(themeDraftStart);
}

// True when the draft may go: nothing was changed, or the question was answered with
// Discard while the same draft is still open.
async function mayDropThemeDraft() {
  const asked = themeDraft;
  const ok = await confirmDialog({
    title: t("discardTitle"),
    message: t("discardMsg"),
    confirmLabel: t("discardConfirm"),
    danger: true,
  });
  return ok && themeDraft === asked;
}

// Closing by a press beside the dialog, its close button or Escape: these are easy to hit
// by accident, so edits are asked about first. The Cancel button closes directly.
export async function dismissThemeEditor() {
  if (!themeDraftChanged() || await mayDropThemeDraft()) closeThemeEditor();
}

// Undo every change made since the editor opened, without closing it.
export function revertThemeDraft() {
  if (!themeDraftStart) return;
  themeDraft = draftFrom(themeDraftStart);
  renderThemeEditor();
  previewThemeDraft();
}

export function renderThemeEditor() {
  if (!themeDraft) return;
  const target = $("theme-edit-target");
  target.innerHTML = "";
  const fresh = document.createElement("option");
  fresh.value = "";
  fresh.textContent = t("themeNew");
  target.appendChild(fresh);
  for (const theme of customThemes()) {
    const opt = document.createElement("option");
    opt.value = theme.id;
    opt.textContent = theme.name;
    target.appendChild(opt);
  }
  target.value = themeDraft.id;
  $("theme-edit-name").value = themeDraft.name;
  const baseSel = $("theme-edit-base");
  baseSel.innerHTML = "";
  for (const key of BUILTIN_THEMES) {
    const opt = document.createElement("option");
    opt.value = key;
    opt.textContent = t(THEME_LABELS[key]);
    baseSel.appendChild(opt);
  }
  baseSel.value = themeDraft.base;
  $("theme-edit-delete").classList.toggle("hidden", !themeDraft.id);
  $("theme-edit-export")?.classList.toggle("hidden", !themeDraft.id);
  renderThemeVars();
}

// Repaint callbacks of the rows on screen: setting one colour re-derives the stored palette,
// so both rows have to follow without being rebuilt (the hex field being typed in keeps focus).
let themeRowPainters = [];
const paintThemeRows = () => themeRowPainters.forEach((paint) => paint());

export function renderThemeVars() {
  const box = $("theme-edit-vars");
  box.innerHTML = "";
  themeRowPainters = [];
  const defaults = baseThemeColors(themeDraft.base);
  for (const key of THEME_EDIT_VARS) box.appendChild(themeVarRow(key, defaults[key], defaults));
  const hint = document.createElement("div");
  hint.className = "theme-var-hint";
  hint.textContent = t("themeDerivedHint");
  box.appendChild(hint);
}

export function themeVarRow(key, fallback, defaults = {}) {
  const row = document.createElement("div");
  row.className = "theme-var-row";
  const name = document.createElement("span");
  name.className = "theme-var-name";
  name.textContent = t(THEME_VAR_LABELS[key]);
  const swatch = document.createElement("button");
  swatch.type = "button";
  swatch.className = "theme-swatch";
  swatch.title = t("colorCustom");
  swatch.setAttribute("aria-label", `${t("colorCustom")}: ${name.textContent}`);
  const hex = document.createElement("input");
  hex.type = "text";
  hex.className = "modal-input theme-hex";
  hex.setAttribute("aria-label", name.textContent);
  hex.maxLength = 7;
  hex.spellcheck = false;
  const reset = document.createElement("button");
  reset.type = "button";
  reset.className = "icon-btn theme-var-reset";
  reset.innerHTML = CLEAR_SVG;
  reset.title = t("themeVarReset");
  reset.setAttribute("aria-label", t("themeVarReset"));

  const paint = () => {
    const value = themeDraft.vars[key] || fallback;
    swatch.style.background = value;
    if (document.activeElement !== hex) hex.value = value;
    const overridden = !!themeDraft.vars[key];
    row.classList.toggle("overridden", overridden);
    reset.disabled = !overridden;
  };
  // Both authored colours (the base theme's own where one is not set yet) give the whole palette.
  const setVar = (value) => {
    const bg = key === "bg" ? value : themeDraft.vars.bg || defaults.bg;
    const accent = key === "accent" ? value : themeDraft.vars.accent || defaults.accent;
    themeDraft.vars = deriveTheme(bg, accent);
    paintThemeRows();
    previewThemeDraft();
  };
  // Back to the base theme: the derived colours go with the two authored ones.
  const clearVar = () => {
    themeDraft.vars = {};
    hex.value = fallback;
    paintThemeRows();
    previewThemeDraft();
  };

  swatch.addEventListener("click", () => openColorPop(swatch, themeDraft.vars[key] || fallback, setVar));
  // Typing applies as soon as the value is a complete colour; an unfinished or
  // invalid entry is rejected on blur and the last valid one comes back.
  hex.addEventListener("input", () => {
    hex.classList.remove("invalid");
    if (HEX_RE.test(hex.value.trim())) setVar(hex.value.trim().toLowerCase());
  });
  hex.addEventListener("change", () => {
    const raw = hex.value.trim();
    if (!raw) { clearVar(); return; }
    const value = raw[0] === "#" ? raw : `#${raw}`;
    // Enter fires this while the field keeps the focus, and painting leaves a focused field alone.
    const showUsed = () => { hex.value = themeDraft.vars[key] || fallback; };
    if (HEX_RE.test(value)) { setVar(value.toLowerCase()); showUsed(); return; }
    hex.classList.add("invalid");
    shake(hex);
    setTimeout(() => hex.classList.remove("invalid"), 900);
    showUsed();
  });
  reset.addEventListener("click", clearVar);
  themeRowPainters.push(paint);
  paint();
  row.append(name, swatch, hex, reset);
  return row;
}

// True while a save or delete is in flight: a second click on Save must not create the theme twice
// (a new theme's draft id stays empty until the editor closes).
let writingTheme = false;

export async function saveThemeDraft() {
  if (!themeDraft || writingTheme) return;
  const name = $("theme-edit-name").value.trim();
  if (!name) {
    toast(t("themeNameRequired"));
    $("theme-edit-name").focus();
    return;
  }
  themeDraft.name = name;
  // Read once: the fields can still be changed while the backend call runs.
  const draftId = themeDraft.id;
  const { base, vars } = themeDraft;
  const themeSaveEl = $("theme-edit-save");
  writingTheme = true;
  if (themeSaveEl) themeSaveEl.disabled = true;
  try {
    try {
      assignSettings(await invoke("save_custom_theme", { id: draftId, name, base, vars }));
    } catch (err) {
      errToast(err);
      return;
    }
    // A new theme is created active by the backend; editing an existing one switches
    // to it, so the live preview simply carries on instead of snapping away.
    const id = draftId || customThemeId(settings.theme);
    const pref = `custom:${id}`;
    if (settings.theme !== pref) {
      settings.theme = pref;
      await invoke("set_theme", { theme: pref }).catch((err) => errToast(err));
    }
    fillThemeSelect();
    applyTheme(themeBase(pref));
    if (themeDraft) closeThemeEditor(false);
  } finally {
    writingTheme = false;
    if (themeSaveEl) themeSaveEl.disabled = false;
  }
}

export async function deleteThemeDraft() {
  if (!themeDraft?.id) return;
  const ok = await confirmDialog({
    title: t("themeDeleteTitle"),
    message: t("themeDeleteMsg").replace("{name}", () => themeDraft.name),
    confirmLabel: t("delete"),
  });
  if (!ok) return;
  writingTheme = true;
  try {
    try {
      assignSettings(await invoke("delete_custom_theme", { id: themeDraft.id }));
    } catch (err) {
      errToast(err);
      return;
    }
    fillThemeSelect();
    // Deleting the active theme drops back to "system", which only the backend can
    // resolve to light or dark.
    applyTheme(await invoke("current_theme").catch(() => themeBase(settings.theme)));
    closeThemeEditor(false);
  } finally {
    writingTheme = false;
  }
}

// Value of the "Custom theme..." entry at the end of the theme list.
export const THEME_EDITOR_ENTRY = "__theme-editor";

// Settings dropdown: the built-in themes, then the custom ones under a separator.
export function fillThemeSelect() {
  const sel = $("theme-select");
  if (!sel) return;
  for (const opt of [...sel.querySelectorAll("option.custom-theme")]) opt.remove();
  const list = customThemes();
  const editorEntry = flag("customThemes");
  if (list.length || editorEntry) {
    const sep = document.createElement("option");
    sep.className = "custom-theme";
    sep.dataset.sep = "1"; // a heading row in the picker popup, not a choice
    sep.disabled = true;
    sep.textContent = t("themeCustomGroup");
    sel.appendChild(sep);
  }
  for (const theme of list) {
    const opt = document.createElement("option");
    opt.className = "custom-theme";
    opt.value = `custom:${theme.id}`;
    opt.textContent = theme.name;
    sel.appendChild(opt);
  }
  // The way into the theme editor is the last entry of the list; it is never the
  // selected value (the settings change handler opens the editor and puts the
  // current theme back).
  if (editorEntry) {
    const opt = document.createElement("option");
    opt.className = "custom-theme theme-editor-entry";
    opt.value = THEME_EDITOR_ENTRY;
    opt.textContent = t("themeEditorEntry");
    sel.appendChild(opt);
  }
  sel.value = settings.theme || "system";
  // A parked custom theme (feature off) has no entry: show the base it renders as.
  if (!sel.value) sel.value = themeBase(settings.theme);
  // A theme that was dropped from the product leaves the select with no match at
  // all; fall back to the automatic one rather than showing an empty picker.
  if (!sel.value) sel.value = "system";
}

// Re-apply after the feature was toggled: switching it off parks every custom theme
// on its base theme without touching the stored data.
export function refreshCustomThemes() {
  fillThemeSelect();
  const base = themeBase(settings.theme);
  if (customThemeId(settings.theme) && BUILTIN_THEMES.includes(base)) {
    document.documentElement.setAttribute("data-theme", base);
  }
  applyThemeVars(activeThemeVars());
}

export function bindTheme() {
  attachSelectPicker($("theme-edit-target"));
  attachSelectPicker($("theme-edit-base"));
}

export function wireTheme() {
  $("theme-modal-close")?.addEventListener("click", () => dismissThemeEditor());
  $("theme-edit-cancel")?.addEventListener("click", () => closeThemeEditor());
  $("theme-edit-revert")?.addEventListener("click", revertThemeDraft);
  // Export the currently selected SAVED theme (an unsaved draft has no id to
  // look up on the backend, hence the button hides for one: see renderThemeEditor).
  $("theme-edit-export")?.addEventListener("click", async () => {
    if (!themeDraft?.id) return;
    try {
      await invoke("export_custom_theme", { id: themeDraft.id });
    } catch (err) {
      if (err !== "canceled") errToast(err);
    }
  });
  // Import creates a saved theme on the backend right away (same validation as typing
  // values by hand), then opens it in the editor for tweaks or a plain Cancel/Save.
  $("theme-edit-import")?.addEventListener("click", async () => {
    if (themeDraftChanged() && !await mayDropThemeDraft()) return;
    try {
      assignSettings(await invoke("import_custom_theme"));
    } catch (err) {
      if (err !== "canceled") errToast(err);
      return;
    }
    fillThemeSelect();
    const imported = findCustomTheme(settings.theme);
    // The backend made the imported theme the active one: that is now the state
    // Cancel returns to, not the theme the editor was opened on.
    if (imported) themeRestore = { theme: imported.base, vars: { ...(imported.vars || {}) } };
    themeDraft = imported ? draftFrom(imported) : newThemeDraft();
    themeDraftStart = draftFrom(themeDraft);
    renderThemeEditor();
    previewThemeDraft();
  });
  $("theme-modal")?.addEventListener("pointerdown", (e) => {
    if (e.target === $("theme-modal")) dismissThemeEditor();
  });
  $("theme-edit-save")?.addEventListener("click", saveThemeDraft);
  $("theme-edit-delete")?.addEventListener("click", deleteThemeDraft);
  $("theme-edit-name")?.addEventListener("input", (e) => {
    if (themeDraft) themeDraft.name = e.target.value;
  });
  $("theme-edit-target")?.addEventListener("change", async (e) => {
    const picked = e.target.value;
    if (themeDraftChanged()) {
      e.target.value = themeDraft.id; // the list names the open draft until the answer
      if (!await mayDropThemeDraft()) return;
      e.target.value = picked;
    }
    const theme = customThemes().find((c) => c.id === picked);
    themeDraft = theme ? draftFrom(theme) : newThemeDraft();
    // "Revert changes" goes back to the theme being edited now, not to the one the
    // editor was opened on.
    themeDraftStart = draftFrom(themeDraft);
    renderThemeEditor();
    previewThemeDraft();
  });
  $("theme-edit-base")?.addEventListener("change", (e) => {
    if (!themeDraft) return;
    themeDraft.base = e.target.value;
    renderThemeVars(); // the un-overridden colours now come from another theme
    previewThemeDraft();
  });
}
