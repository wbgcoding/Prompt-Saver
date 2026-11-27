// Shrink an element's text to fit a box in one proportional pass (measure at a
// cap size, scale down). The element must already be in the DOM. Shared by the
// grid copy bubble and the floating pill so the "Copied!" text tracks the size.
export function fitText(el, maxW, maxH, cap = 96) {
  // Reset to the stylesheet size first; if the box isn't laid out yet or the text
  // can't be measured, leave that default instead of blowing up to the cap size.
  el.style.fontSize = "";
  if (!(maxW > 0) || !el.textContent) return;
  el.style.fontSize = `${cap}px`;
  // Measure the text itself via a Range, robust inside centered flex/overflow
  // containers where scrollWidth under-reports.
  const range = document.createRange();
  range.selectNodeContents(el);
  const rect = range.getBoundingClientRect();
  if (!rect.width || !rect.height) { el.style.fontSize = ""; return; }
  let s = (cap * maxW) / rect.width;
  if (maxH > 0) s = Math.min(s, (cap * maxH) / rect.height);
  el.style.fontSize = `${Math.max(7, Math.min(cap, Math.floor(s)))}px`;
}

// Shared font catalog for the grid tiles and the floating pills: six fonts that
// read well at tile sizes. Keys are stored in prompts/settings; stacks fall back to
// common Windows fonts. The same six keys live in src-tauri/src/fonts.rs.
export const FONTS = {
  system: '"Segoe UI", system-ui, sans-serif',
  arial: "Arial, Helvetica, sans-serif",
  verdana: "Verdana, Geneva, sans-serif",
  georgia: "Georgia, serif",
  mono: 'Consolas, "Courier New", monospace',
  script: '"Segoe Print", "Segoe Script", "Comic Sans MS", cursive',
};

// Display names; null = translated via i18n (fontSystem / fontScript).
export const FONT_LABELS = {
  system: null,
  arial: "Arial",
  verdana: "Verdana",
  georgia: "Georgia",
  mono: "Consolas",
  script: null,
};

// A font stored by an older version (one of twenty keys, or a plain name) and the kept
// font that looks closest. The list is mirrored in src-tauri/src/fonts.rs.
const FONT_ALIASES = {
  "segoe ui": "system", calibri: "system", bahnschrift: "system", candara: "system",
  corbel: "system", "sans-serif": "system",
  helvetica: "arial", impact: "arial",
  tahoma: "verdana", trebuchet: "verdana", "trebuchet ms": "verdana",
  times: "georgia", "times new roman": "georgia", cambria: "georgia", garamond: "georgia",
  palatino: "georgia", "palatino linotype": "georgia", serif: "georgia",
  consolas: "mono", courier: "mono", "courier new": "mono", lucida: "mono",
  "lucida console": "mono", monospace: "mono",
  "segoe print": "script", "segoe script": "script", comic: "script", "comic sans": "script",
  "comic sans ms": "script", cursive: "script",
};

// The kept font key for a stored value; "" when it is empty or names no known font, so the
// caller falls back to its own default.
export function canonicalFont(stored) {
  const name = String(stored ?? "").trim().toLowerCase();
  if (Object.prototype.hasOwnProperty.call(FONTS, name)) return name;
  return Object.prototype.hasOwnProperty.call(FONT_ALIASES, name) ? FONT_ALIASES[name] : "";
}

// The CSS font stack for a stored font value; `fallback` when the value maps to none.
export function fontStack(stored, fallback = FONTS.system) {
  return FONTS[canonicalFont(stored)] || fallback;
}
