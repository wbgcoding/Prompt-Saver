// Theme mapping for the small always-on-top windows (pills, pill folders and the other satellite windows). They carry
// their OWN tokens (floating.css), so a custom theme's colours are mapped onto them; a
// floating button follows the main window's palette instead of the base theme's.
import { INK_THRESHOLD_PCT } from "./copyDefaults.js";
import { inkShadowFor, readableInkFor, themeColorScheme } from "./floatShared.js";
import { readableTokens } from "./themeDerive.js";

const FLOAT_THEME_MAP = {
  accent: "--pill-bg",
  "accent-fg": "--pill-fg",
  surface: "--menu-bg",
  fg: "--menu-fg",
  border: "--menu-line",
  danger: "--danger",
};
const FLOAT_HEX = /^#[0-9a-fA-F]{6}$/;

// The ink rule (expert menu: "Pick the text colour on coloured areas" /
// "Black text from this brightness" / "Dark shadow behind white text" /
// "Shadow strength"), kept fresh from two sources: the theme-changed event's
// payload and one ink_prefs() fetch at module load (covers the window before
// the first event arrives). Defaults match the backend's own shipped default.
const INK_DEFAULTS = { auto: true, threshold: INK_THRESHOLD_PCT, halo: true, haloStrength: 75 };
let INK = { ...INK_DEFAULTS };
let lastTheme = null;
let lastVars = null;
let applied = false; // true once applyFloatTheme has run at least once

// The ink rule lives in floatShared.js (shared with core.js); these read the kept INK.
const readableInk = (hex) => readableInkFor(hex, { auto: INK.auto, threshold: INK.threshold / 100 });
const inkShadow = (hex) => inkShadowFor(hex, { auto: INK.auto, threshold: INK.threshold / 100, halo: INK.halo, haloStrength: INK.haloStrength });

// Ink for a surface of its own colour (a floating button with a chosen colour):
// the same rule the theme accent gets. Null when the colour is not a plain hex,
// so the caller falls back to the theme's ink.
export function inkForColor(hex) {
  if (!FLOAT_HEX.test(hex || "")) return null;
  return { fg: readableInk(hex), shadow: inkShadow(hex) };
}

// A window with own-colour surfaces registers here to repaint them when the
// ink rule changes.
let inkListener = null;
export function onInkChange(fn) {
  inkListener = fn;
}

export function applyFloatTheme(theme, vars) {
  lastTheme = theme;
  lastVars = vars;
  applied = true;
  if (theme) document.documentElement.setAttribute("data-theme", theme);
  document.documentElement.style.colorScheme = themeColorScheme(theme);
  const style = document.documentElement.style;
  for (const target of Object.values(FLOAT_THEME_MAP)) style.removeProperty(target);
  for (const [key, value] of Object.entries(vars || {})) {
    const target = FLOAT_THEME_MAP[key];
    if (target && FLOAT_HEX.test(value)) style.setProperty(target, value);
  }
  applyWarningTokens(vars?.danger);
  // The pill's own text sits directly on --pill-bg, so its ink is derived
  // from that colour instead of trusting the backend's accent-fg: a theme's
  // accent can be light enough that fixed white text no longer clears
  // WCAG's 4.5:1 minimum.
  const pillBg = style.getPropertyValue("--pill-bg").trim();
  style.removeProperty("--pill-strong");
  if (FLOAT_HEX.test(pillBg)) {
    const ink = readableInk(pillBg);
    style.setProperty("--pill-fg", ink);
    // Small labels need more than the pill's own ink rule promises, so their fill may shift.
    const fill = readableTokens({ accent: pillBg, "accent-fg": ink === "#000" ? "#000000" : "#ffffff" });
    style.setProperty("--pill-strong", fill["accent-strong"]);
  }
  style.setProperty("--pill-ink-shadow", FLOAT_HEX.test(pillBg) ? inkShadow(pillBg) : "none");
  if (inkListener) inkListener();
}

// A custom warning red brings its own fill and text shade. The text shade is measured on the
// page colours of the windows that use the main stylesheet, on the menu of the small ones.
function applyWarningTokens(danger) {
  const root = document.documentElement;
  root.style.removeProperty("--danger-strong");
  root.style.removeProperty("--danger-text");
  if (!FLOAT_HEX.test(danger || "")) return;
  const now = typeof getComputedStyle === "function" ? getComputedStyle(root) : null;
  const read = (name) => (now ? now.getPropertyValue(name).trim() : root.style.getPropertyValue(name));
  const colors = { danger };
  for (const key of ["bg", "surface", "surface-2", "border"]) {
    if (FLOAT_HEX.test(read(`--${key}`))) colors[key] = read(`--${key}`);
  }
  if (!colors.bg && FLOAT_HEX.test(read("--menu-bg"))) colors.surface = read("--menu-bg");
  for (const [token, value] of Object.entries(readableTokens(colors))) {
    root.style.setProperty(`--${token}`, value);
  }
}

// Keep INK current without waiting for the next theme change and repaint the pill ink at
// once when it arrives: a satellite window must never need a restart to pick up a changed
// threshold or switch.
function setInk(ink) {
  if (!ink) return;
  if (typeof ink.animations === "boolean") document.body?.classList.toggle("noflag-animations", !ink.animations);
  INK = {
    auto: ink.auto !== false,
    threshold: Number.isFinite(ink.threshold) ? ink.threshold : INK_DEFAULTS.threshold,
    halo: ink.halo !== false,
    haloStrength: Number.isFinite(ink.haloStrength) ? ink.haloStrength : INK_DEFAULTS.haloStrength,
  };
  if (applied) applyFloatTheme(lastTheme, lastVars);
}
window.__TAURI__.event.listen("theme-changed", (e) => setInk(e.payload?.ink)).catch(() => {});
const fetchInk = () => window.__TAURI__.core.invoke("ink_prefs").then(setInk).catch(() => {});
fetchInk();
// A pill or folder window is told that a setting changed, but not which one --
// re-read the rule instead of waiting for the next theme change.
window.__TAURI__.event.listen("settings-changed", fetchInk).catch(() => {});
