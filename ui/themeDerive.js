// Derives a whole custom-theme palette from its two authored colours, the window background
// and the accent. Pure helpers (no DOM), so the contrast guarantee can be tested on its own.
// The keys returned are the stored custom-theme keys (src-tauri/src/theme.rs).

const WHITE = "#ffffff";
const BLACK = "#000000";
// Smallest contrast ratio for normal-size text (WCAG AA).
export const TEXT_CONTRAST = 4.5;

const toRgb = (hex) => [1, 3, 5].map((i) => parseInt(hex.slice(i, i + 2), 16));
const toHex = (rgb) => "#" + rgb.map((c) => Math.round(Math.min(255, Math.max(0, c))).toString(16).padStart(2, "0")).join("");

// Colour a fraction `amount` of the way from `a` to `b`.
export function mixHex(a, b, amount) {
  const ra = toRgb(a), rb = toRgb(b);
  return toHex(ra.map((c, i) => c + (rb[i] - c) * amount));
}

// WCAG relative luminance, 0 (black) to 1 (white).
export function relativeLuminance(hex) {
  const [r, g, b] = toRgb(hex).map((c) => {
    const s = c / 255;
    return s <= 0.03928 ? s / 12.92 : Math.pow((s + 0.055) / 1.055, 2.4);
  });
  return 0.2126 * r + 0.7152 * g + 0.0722 * b;
}

export function contrastRatio(a, b) {
  const la = relativeLuminance(a), lb = relativeLuminance(b);
  return (Math.max(la, lb) + 0.05) / (Math.min(la, lb) + 0.05);
}

const worstContrast = (color, backs) => Math.min(...backs.map((back) => contrastRatio(color, back)));

// `color` moved toward `target` in small steps until it reads at `min` against every
// background; the target itself when no step does.
function pullToward(color, target, backs, min) {
  for (let step = 0; step <= 20; step++) {
    const c = mixHex(color, target, step / 20);
    if (worstContrast(c, backs) >= min) return c;
  }
  return target;
}

// The palette for a background and an accent (both "#rrggbb"). Text on the background and on
// both panel colours reads at 4.5:1 or better, and so do the secondary text, the warning
// colour and the text on the accent.
export function deriveTheme(bg, accent) {
  const dark = contrastRatio(bg, WHITE) > contrastRatio(bg, BLACK);
  const ink = dark ? WHITE : BLACK;
  // Panels sit a little lighter than the window (a card on a page); raised panels step
  // further away. On a middle grey the steps shrink until pure ink still reads on all three.
  let strength = 1;
  let surface, surface2, inkColor;
  for (;;) {
    surface = dark ? mixHex(bg, WHITE, 0.05 * strength) : mixHex(bg, WHITE, 0.6 * strength);
    surface2 = dark ? mixHex(bg, WHITE, 0.09 * strength) : mixHex(bg, BLACK, 0.04 * strength);
    const backs = [bg, surface, surface2];
    const white = worstContrast(WHITE, backs), black = worstContrast(BLACK, backs);
    inkColor = white >= black ? WHITE : BLACK;
    if (Math.max(white, black) >= TEXT_CONTRAST + 0.3 || strength < 0.02) break;
    strength /= 2;
  }
  const backs = [bg, surface, surface2];
  const fg = pullToward(mixHex(inkColor, bg, 0.08), inkColor, backs, 7);
  const muted = pullToward(mixHex(fg, bg, 0.4), inkColor, backs, TEXT_CONTRAST);
  const danger = pullToward(dark ? "#ff6b6b" : "#c62828", inkColor, backs, TEXT_CONTRAST);
  return {
    bg,
    surface,
    "surface-2": surface2,
    fg,
    muted,
    border: mixHex(bg, inkColor, 0.18),
    accent,
    "accent-fg": contrastRatio(accent, WHITE) >= contrastRatio(accent, BLACK) ? WHITE : BLACK,
    danger,
  };
}

// The filled controls darken by this much under the pointer (a brightness filter), so the ink
// has to read on the shaded fill as well.
export const HOVER_SHADE = 0.92;
// Strength of the tint a warning or a badge lays under text of its own colour.
const TINT = 0.14;

// `color` as a fill behind `ink`: unchanged when the ink already reads on it, at rest and
// hovered, otherwise moved away from the ink just far enough.
function fillFor(color, ink) {
  const reads = (c) => Math.min(contrastRatio(ink, c), contrastRatio(ink, mixHex(BLACK, c, HOVER_SHADE))) >= TEXT_CONTRAST;
  const poles = relativeLuminance(ink) > 0.4 ? [BLACK, WHITE] : [WHITE, BLACK];
  for (const pole of poles) {
    for (let step = 0; step <= 100; step++) {
      const c = step ? mixHex(color, pole, step / 100) : color;
      if (reads(c)) return c;
    }
  }
  return poles[0];
}

// `color` as text on the window and panel colours, on the hover fill (`border`) and under its
// own light tint. A middle grey carries no colour on all of those; there the tints are left out,
// and failing that too the strongest ink is taken.
function textFor(color, panels, border) {
  const tinted = panels.map((back) => mixHex(back, color, TINT));
  const main = panels.length ? panels : [border];
  const ink = worstContrast(WHITE, main) >= worstContrast(BLACK, main) ? WHITE : BLACK;
  for (const backs of [main.concat(tinted, border || []), main.concat(border || [])]) {
    for (let step = 0; step <= 100; step++) {
      const c = step ? mixHex(color, ink, step / 100) : color;
      if (worstContrast(c, backs) >= TEXT_CONTRAST) return c;
    }
  }
  return ink;
}

// The tokens that carry text, from whatever colours a palette has ("#rrggbb", any subset of
// the stored keys). They are worked out when a theme is applied and never stored.
export function readableTokens(colors) {
  const out = {};
  const panels = ["bg", "surface", "surface-2"].map((key) => colors[key]).filter(Boolean);
  const { border } = colors;
  const onPage = panels.length || border;
  const { accent, danger } = colors;
  if (accent) {
    const ink = colors["accent-fg"] || (contrastRatio(accent, WHITE) >= contrastRatio(accent, BLACK) ? WHITE : BLACK);
    out["accent-strong"] = fillFor(accent, ink);
    if (onPage) out["accent-text"] = textFor(accent, panels, border);
  }
  if (danger) {
    out["danger-strong"] = fillFor(danger, WHITE);
    if (onPage) out["danger-text"] = textFor(danger, panels, border);
  }
  return out;
}
