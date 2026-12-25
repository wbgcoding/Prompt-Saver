// Fonts (ui/fonts.js): the catalog holds exactly six fonts, every font an older version could
// store (the twenty old keys and the plain names) maps to the closest kept one, and the table
// is the same list as the Rust one in src-tauri/src/fonts.rs (both are read and compared).
// Run:  node tests/fonts_check.js      Exit: 0 = clean, 1 = problems.
const fs = require("fs");
const path = require("path");
const { pathToFileURL } = require("url");

const root = path.join(__dirname, "..");
const problems = [];
let count = 0;
const check = (label, actual, expected) => {
  count++;
  const a = JSON.stringify(actual), e = JSON.stringify(expected);
  if (a !== e) problems.push(`${label}: got ${a}, expected ${e}`);
};

const OLD_KEYS = {
  system: "system", arial: "arial", calibri: "system", verdana: "verdana", tahoma: "verdana",
  trebuchet: "verdana", bahnschrift: "system", candara: "system", corbel: "system",
  georgia: "georgia", times: "georgia", cambria: "georgia", garamond: "georgia",
  palatino: "georgia", mono: "mono", courier: "mono", lucida: "mono", script: "script",
  comic: "script", impact: "arial",
};

const finished = require("./finish_guard.js")();
async function main() {
  const fonts = await import(pathToFileURL(path.join(root, "ui", "fonts.js")).href);
  const keys = Object.keys(fonts.FONTS);
  check("six fonts", keys, ["system", "arial", "verdana", "georgia", "mono", "script"]);
  check("labels cover the same keys", Object.keys(fonts.FONT_LABELS), keys);

  for (const [old, kept] of Object.entries(OLD_KEYS)) {
    check(`old key ${old}`, fonts.canonicalFont(old), kept);
  }
  check("display name", fonts.canonicalFont("Segoe UI"), "system");
  check("display name, padded", fonts.canonicalFont("  Times New Roman "), "georgia");
  check("empty stays empty", fonts.canonicalFont(""), "");
  check("undefined stays empty", fonts.canonicalFont(undefined), "");
  check("unknown", fonts.canonicalFont("Wingdings"), "");
  check("prototype name is no font", fonts.canonicalFont("constructor"), "");
  check("stack of a retired font", fonts.fontStack("tahoma"), fonts.FONTS.verdana);
  check("stack default", fonts.fontStack(""), fonts.FONTS.system);
  check("stack custom fallback", fonts.fontStack("", ""), "");

  // The Rust table: every (alias, kept) pair is the same as in fonts.js.
  const rs = fs.readFileSync(path.join(root, "src-tauri", "src", "fonts.rs"), "utf8");
  const rustPairs = {};
  for (const m of rs.matchAll(/^\s*\("([^"]+)", "([^"]+)"\),$/gm)) rustPairs[m[1]] = m[2];
  const rustKeys = /FONT_KEYS: \[&str; \d+\] = \[([^\]]+)\]/.exec(rs);
  check("rust keys", rustKeys && rustKeys[1].split(",").map((s) => s.trim().replace(/"/g, "")), keys);
  check("rust aliases present", Object.keys(rustPairs).length > 20, true);
  for (const [alias, kept] of Object.entries(rustPairs)) {
    check(`rust alias ${alias}`, fonts.canonicalFont(alias), kept);
  }
  const jsSrc = fs.readFileSync(path.join(root, "ui", "fonts.js"), "utf8");
  const block = /const FONT_ALIASES = \{([\s\S]*?)\n\};/.exec(jsSrc)[1];
  const jsAliases = [...block.matchAll(/"?([a-z -]+)"?: "([a-z]+)"/g)].map((m) => m[1]);
  check("js alias count equals rust", jsAliases.length, Object.keys(rustPairs).length);
}

main().then(() => {
  finished();
  if (problems.length) {
    console.error(problems.join("\n"));
    console.error(`fonts_check: ${problems.length} problem(s) in ${count} checks`);
    process.exit(1);
  }
  console.log(`fonts_check: ${count} checks ok`);
}).catch((e) => { console.error(e); process.exit(1); });
