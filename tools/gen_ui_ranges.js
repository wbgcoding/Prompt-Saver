// Range table generator: copies the slider range and the default of every numeric
// expert value in ui/expertConfig.js into src-tauri/src/ui_ranges.rs, so the backend
// clamps a stored or imported value to the same limits the sliders enforce and falls
// back to the same default the slider starts from.
//
//   node tools/gen_ui_ranges.js            write src-tauri/src/ui_ranges.rs
//   node tools/gen_ui_ranges.js --check    fail when the file is out of date
//
// Re-run it whenever an expert value is added, removed or gets a new min or max.
// Selects live in the separate EXPERT_SELECTS export and are emitted apart from the
// sliders, with their option list; an EXPERT_VALUES entry with `options` is an error.
// An entry with `stops` takes its first and last stop as the range.
"use strict";

const fs = require("fs");
const os = require("os");
const path = require("path");
const { pathToFileURL } = require("url");

const ROOT = path.resolve(__dirname, "..");
const OUT = path.join(ROOT, "src-tauri", "src", "ui_ranges.rs");

// The UI files are ES modules inside a package that is not marked as one, so they
// are imported from a private copy next to a package.json that says so.
async function loadConfig() {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), "ui-ranges-"));
  try {
    fs.writeFileSync(path.join(dir, "package.json"), '{"type":"module"}');
    for (const f of ["expertConfig.js", "copyDefaults.js"]) {
      fs.copyFileSync(path.join(ROOT, "ui", f), path.join(dir, f));
    }
    return await import(pathToFileURL(path.join(dir, "expertConfig.js")).href);
  } finally {
    fs.rmSync(dir, { recursive: true, force: true });
  }
}

function lit(v, key) {
  if (typeof v !== "number" || !Number.isFinite(v)) throw new Error(`${key}: range bound ${v} is not a finite number`);
  const s = String(v);
  if (/e/i.test(s)) throw new Error(`${key}: range bound ${s} needs a plain decimal form`);
  return s.includes(".") ? s : `${s}.0`;
}

async function render() {
  const cfg = await loadConfig();
  const rows = [];
  for (const [key, e] of Object.entries(cfg.EXPERT_VALUES)) {
    if (e.options) throw new Error(`${key}: an options list belongs in EXPERT_SELECTS, not EXPERT_VALUES`);
    let min;
    let max;
    if (Array.isArray(e.stops) && e.stops.length) {
      min = e.stops[0];
      max = e.stops[e.stops.length - 1];
    } else {
      min = e.min;
      max = e.max;
    }
    if (min > max) throw new Error(`${key}: min ${min} is above max ${max}`);
    rows.push(`    ("${key}", ${lit(min, key)}, ${lit(max, key)}, ${e.topUnlimited ? "true" : "false"}),`);
  }
  const defaults = [];
  for (const [key, e] of [...Object.entries(cfg.EXPERT_VALUES), ...Object.entries(cfg.EXPERT_SELECTS)]) {
    defaults.push(`    ("${key}", ${lit(e.def, key + " default")}),`);
  }
  const selects = Object.entries(cfg.EXPERT_SELECTS).map(([key, e]) => {
    if (!Array.isArray(e.options) || !e.options.length) throw new Error(`${key}: a select needs its option list`);
    return `    ("${key}", &[${e.options.map((o) => lit(o, key)).join(", ")}]),`;
  });
  return [
    "// Slider ranges of the numeric expert values. GENERATED: run",
    "// `node tools/gen_ui_ranges.js` after changing ui/expertConfig.js.",
    "//",
    "// Each row is key, min, max and whether the top stop means unlimited (0 stays 0).",
    "// Selects (preset lists with a free-entry field) follow below with their options.",
    "",
    "pub(crate) const UI_VALUE_RANGES: &[(&str, f64, f64, bool)] = &[",
    ...rows,
    "];",
    "",
    "// Shipped default of every numeric expert value and select: what the backend uses while",
    "// the key is not stored.",
    "pub(crate) const UI_VALUE_DEFAULTS: &[(&str, f64)] = &[",
    ...defaults,
    "];",
    "",
    "// Preset-or-custom selects: the whole-number range the free-entry field accepts,",
    "// and for each select its preset options.",
    `pub(crate) const SELECT_CUSTOM_MIN: f64 = ${lit(cfg.SELECT_CUSTOM_MIN, "SELECT_CUSTOM_MIN")};`,
    `pub(crate) const SELECT_CUSTOM_MAX: f64 = ${lit(cfg.SELECT_CUSTOM_MAX, "SELECT_CUSTOM_MAX")};`,
    "pub(crate) const UI_SELECT_RANGES: &[(&str, &[f64])] = &[",
    ...selects,
    "];",
    "",
  ].join("\n");
}

module.exports = { render, OUT };

if (require.main === module) {
  render().then((text) => {
    if (process.argv.includes("--check")) {
      const cur = fs.existsSync(OUT) ? fs.readFileSync(OUT, "utf8").replace(/\r\n/g, "\n") : "";
      if (cur !== text) {
        console.error("ui_ranges.rs is out of date: run node tools/gen_ui_ranges.js");
        process.exit(1);
      }
      return;
    }
    fs.writeFileSync(OUT, text, { encoding: "utf8" });
    console.log("wrote " + path.relative(ROOT, OUT));
  }).catch((e) => { console.error("gen_ui_ranges: " + e.message); process.exit(1); });
}
