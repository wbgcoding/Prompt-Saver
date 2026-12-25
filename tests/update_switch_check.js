// The automatic update check is one switch with no interval setting: the settings page has no
// interval list, no UI code or expert row names the old interval value, and the switch reads
// "Check for updates automatically" (German "Automatisch nach Updates suchen").
// The fixed daily loop on the Rust side is pinned by cargo tests.
// Run:  node tests/update_switch_check.js      Exit: 0 = clean, 1 = problems.
const fs = require("fs");
const path = require("path");
const { pathToFileURL } = require("url");

const uiDir = path.join(__dirname, "..", "ui");
const problems = [];

const finished = require("./finish_guard.js")();
async function main() {
  const cfg = await import(pathToFileURL(path.join(uiDir, "expertConfig.js")).href);
  if (cfg.EXPERT_SELECTS.updateCheckH) problems.push("EXPERT_SELECTS still offers updateCheckH");
  const stale = ["updateCheckH", "opt-update-interval", "fillUpdateIntervalSelect", "UPDATE_INTERVALS", "update-interval"];
  for (const f of fs.readdirSync(uiDir)) {
    if (!/\.(js|html|css)$/.test(f)) continue;
    const src = fs.readFileSync(path.join(uiDir, f), "utf8");
    for (const s of stale) if (src.includes(s)) problems.push(`${f} still mentions ${s}`);
  }
  const en = (await import(pathToFileURL(path.join(uiDir, "i18n", "en.js")).href)).default;
  const de = (await import(pathToFileURL(path.join(uiDir, "i18n", "de.js")).href)).default;
  if (en.autoUpdate !== "Check for updates automatically") problems.push(`English label is ${JSON.stringify(en.autoUpdate)}`);
  if (de.autoUpdate !== "Automatisch nach Updates suchen") problems.push(`German label is ${JSON.stringify(de.autoUpdate)}`);
  for (const k of ["updateDaily", "updateWeekly", "updateEvery6h", "valUpdateCheckH", "updateIntervalLabel"]) {
    if (k in en) problems.push(`en still defines ${k}`);
  }
}

main().then(() => {
  finished();
  if (problems.length) {
    console.log(`FAIL (${problems.length})`);
    for (const p of problems) console.log("  - " + p);
    process.exit(1);
  }
  console.log("PASS: the update check has one switch and no interval");
}, (e) => { console.log("FAIL: " + e.message); process.exit(1); });
