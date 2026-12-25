// Derived custom-theme palettes (ui/themeDerive.js, real module import): from a background and
// an accent the other seven colours follow, and every derived text colour reads at 4.5:1 or
// better on the background and on both panel colours; the text on the accent reads on the
// accent. Ten ordinary pairs plus the extremes (pure black and white, middle greys, saturated
// backgrounds) are run, and the keys returned are exactly the stored custom-theme keys.
// Run:  node tests/theme_derive_check.js      Exit: 0 = clean, 1 = problems.
const path = require("path");
const { pathToFileURL } = require("url");

const problems = [];
let count = 0;
const check = (label, actual, expected) => {
  count++;
  const a = JSON.stringify(actual), e = JSON.stringify(expected);
  if (a !== e) problems.push(`${label}: got ${a}, expected ${e}`);
};

const PAIRS = [
  ["#f7f7f8", "#2563eb"], ["#1b1b1d", "#3b82f6"], ["#0d1117", "#39ff14"], ["#fdf6e3", "#b58900"],
  ["#0b1d33", "#00b4d8"], ["#ffffff", "#e11d48"], ["#000000", "#ffd400"], ["#2d1b4e", "#ff2bd6"],
  ["#e8f5e9", "#2e7d32"], ["#202020", "#ff7a00"],
  // Extremes: middle greys sit where neither black nor white text has room to spare.
  ["#777777", "#2563eb"], ["#808080", "#ffffff"], ["#767676", "#000000"], ["#8a8a8a", "#ff0000"],
  ["#ff0000", "#00ff00"], ["#00ff00", "#0000ff"], ["#0000ff", "#ffff00"], ["#bdbdbd", "#bdbdbd"],
];
const STORED_KEYS = ["bg", "surface", "surface-2", "fg", "muted", "border", "accent", "accent-fg", "danger"];

const finished = require("./finish_guard.js")();
async function main() {
  const d = await import(pathToFileURL(path.join(__dirname, "..", "ui", "themeDerive.js")).href);

  check("contrast black on white", Math.round(d.contrastRatio("#000000", "#ffffff") * 100) / 100, 21);
  check("contrast is symmetric", d.contrastRatio("#123456", "#fedcba"), d.contrastRatio("#fedcba", "#123456"));
  check("mix halfway", d.mixHex("#000000", "#ffffff", 0.5), "#808080");
  check("mix keeps an end", d.mixHex("#336699", "#ffffff", 0), "#336699");

  for (const [bg, accent] of PAIRS) {
    const p = d.deriveTheme(bg, accent);
    const tag = `${bg}/${accent}`;
    check(`${tag} keys`, Object.keys(p), STORED_KEYS);
    check(`${tag} bg kept`, p.bg, bg);
    check(`${tag} accent kept`, p.accent, accent);
    for (const k of STORED_KEYS) check(`${tag} ${k} is hex`, /^#[0-9a-f]{6}$/.test(p[k]), true);
    for (const back of ["bg", "surface", "surface-2"]) {
      for (const text of ["fg", "muted", "danger"]) {
        const r = d.contrastRatio(p[text], p[back]);
        check(`${tag} ${text} on ${back} >= 4.5 (${r.toFixed(2)})`, r >= 4.5, true);
      }
    }
    const onAccent = d.contrastRatio(p["accent-fg"], p.accent);
    check(`${tag} accent-fg on accent >= 4.5 (${onAccent.toFixed(2)})`, onAccent >= 4.5, true);
    check(`${tag} fg stronger than muted`, d.contrastRatio(p.fg, p.bg) >= d.contrastRatio(p.muted, p.bg), true);
  }

  // Every derived palette also gets readable fills and text shades, none of them stored.
  for (const [bg, accent] of PAIRS) {
    const p = d.deriveTheme(bg, accent);
    const tokens = d.readableTokens(p);
    const tag = `${bg}/${accent}`;
    check(`${tag} token keys`, Object.keys(tokens), ["accent-strong", "accent-text", "danger-strong", "danger-text"]);
    check(`${tag} accent fill`, d.contrastRatio(p["accent-fg"], tokens["accent-strong"]) >= 4.5, true);
    check(`${tag} warning fill`, d.contrastRatio("#ffffff", tokens["danger-strong"]) >= 4.5, true);
    for (const back of ["bg", "surface", "surface-2", "border"]) {
      for (const name of ["accent-text", "danger-text"]) {
        const r = d.contrastRatio(tokens[name], p[back]);
        // On a middle grey not even black or white reads on the hover fill.
        const need = back === "border" ? Math.min(4.5, d.contrastRatio(p.fg, p.border) - 0.5) : 4.5;
        check(`${tag} ${name} on ${back} >= ${need.toFixed(2)} (${r.toFixed(2)})`, r >= need, true);
      }
    }
  }
  check("no colours, no tokens", d.readableTokens({}), {});

  // A dark background gets light text and a light one dark text.
  check("dark bg gets light fg", d.relativeLuminance(d.deriveTheme("#1b1b1d", "#3b82f6").fg) > 0.5, true);
  check("light bg gets dark fg", d.relativeLuminance(d.deriveTheme("#f7f7f8", "#2563eb").fg) < 0.1, true);
}

main().then(() => {
  finished();
  if (problems.length) {
    console.error(problems.join("\n"));
    console.error(`theme_derive_check: ${problems.length} problem(s) in ${count} checks`);
    process.exit(1);
  }
  console.log(`theme_derive_check: ${count} checks ok`);
}).catch((e) => { console.error(e); process.exit(1); });
