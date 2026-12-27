// Expert flag defaults: what the backend does with an unset flag must match what the switch shows.
// Scans src-tauri/src (tests excluded) for reads of ui_flags and compares each default with
// ui/expertConfig.js: a key in FLAG_LABELS ships on, a key in OPT_FLAG_LABELS ships off.
// Run:  node tests/ui/expert_flag_defaults_check.js      Exit: 0 = clean, 1 = problems.
const fs = require("fs");
const path = require("path");
const { pathToFileURL } = require("url");

const root = path.join(__dirname, "..", "..");
const rustFiles = (dir) => fs.readdirSync(dir, { withFileTypes: true }).flatMap((e) => {
  const at = path.join(dir, e.name);
  if (e.isDirectory()) return e.name === "tests" ? [] : rustFiles(at);
  return e.name.endsWith(".rs") ? [at] : [];
});

const finished = require("../finish_guard.js")();
async function main() {
  const cfg = await import(pathToFileURL(path.join(root, "ui", "expertConfig.js")).href);
  const sources = rustFiles(path.join(root, "src-tauri", "src")).map((file) => ({ file, src: fs.readFileSync(file, "utf8") }));
  const consts = new Map();
  for (const { src } of sources) {
    for (const [, name, value] of src.matchAll(/const\s+([A-Z][A-Z0-9_]*)\s*:\s*&(?:'static\s+)?str\s*=\s*"(\w+)"/g)) consts.set(name, value);
  }
  // `!= Some(&false)` and `== Some(&false)` both leave an unset flag on; `Some(&true)` leaves it off.
  const READ = /\b(?:ui_flags|flags)\s*\.\s*get\(\s*(?:"(\w+)"|(?:\w+::)*([A-Z][A-Z0-9_]*))\s*\)\s*(?:\.copied\(\)\s*\.unwrap_or\((true|false)\)|[!=]=\s*Some\(&(true|false)\))/g;
  const problems = [];
  const seen = new Set();
  for (const { file, src } of sources) {
    for (const [, literal, constName, fallback, compared] of src.matchAll(READ)) {
      const key = literal || consts.get(constName);
      if (!(key in cfg.FLAG_LABELS) && !(key in cfg.OPT_FLAG_LABELS)) continue;
      const backendOn = fallback ? fallback === "true" : compared === "false";
      const uiOn = !cfg.isOptFlag(key);
      seen.add(key);
      if (backendOn !== uiOn) {
        problems.push(`${key}: unset is ${backendOn ? "on" : "off"} in ${path.relative(root, file)}, the switch shows ${uiOn ? "on" : "off"}`);
      }
    }
  }
  // Guards the pattern itself: a scan that finds next to nothing proves nothing.
  if (seen.size < 30) problems.push(`only ${seen.size} flags found in the backend, the scan pattern is stale`);
  finished();
  if (problems.length) {
    console.error("expert_flag_defaults_check: FAILED\n  " + problems.join("\n  "));
    process.exit(1);
  }
  console.log(`expert_flag_defaults_check: ok (${seen.size} flags)`);
}
main().catch((e) => { console.error(e); process.exit(1); });
