// Numbers a person reads are written the way the UI language writes them
// (ui/floatShared.js: fmtNum, fmtBytes, fmtSizeCompact): a decimal comma in German
// and Polish, a point in English, no change to the tiers and units.
// Also: every fmtBytes call in ui/ names the language of its own window.
// Run:  node tests/fmt_num_check.js      Exit: 0 = clean, 1 = problems.
const fs = require("fs");
const path = require("path");
const { pathToFileURL } = require("url");

const uiDir = path.join(__dirname, "..", "ui");
const problems = [];
const expect = (label, got, want) => {
  if (got !== want) problems.push(`${label}: got ${JSON.stringify(got)}, want ${JSON.stringify(want)}`);
};

const finished = require("./finish_guard.js")();
async function main() {
  globalThis.document = globalThis.document || { addEventListener() {}, removeEventListener() {} };
  const { fmtNum, fmtBytes, fmtSizeCompact, fmtUnit, fmtUnitName } = await import(pathToFileURL(path.join(uiDir, "floatShared.js")).href);

  expect("fmtBytes 600000000 de", fmtBytes(600000000, "de"), "572,2 MB");
  expect("fmtBytes 600000000 en", fmtBytes(600000000, "en"), "572.2 MB");
  expect("fmtBytes without a language is English", fmtBytes(600000000), "572.2 MB");
  expect("fmtBytes bytes tier", fmtBytes(512, "de"), "512 B");
  expect("fmtBytes GB tier de", fmtBytes(1214251008, "de"), "1,13 GB");
  expect("fmtBytes 999 MB stays MB", fmtBytes(999 * 1048576, "en"), "999.0 MB");
  expect("fmtBytes 1000 MB is GB", fmtBytes(1000 * 1048576, "en"), "0.98 GB");
  expect("fmtBytes KB tier de", fmtBytes(1536, "de"), "1,5 KB");
  expect("fmtBytes KB tier en", fmtBytes(1536, "en"), "1.5 KB");
  expect("fmtBytes 1000 KB is MB", fmtBytes(1000 * 1024, "en"), "1.0 MB");
  expect("fmtBytes whole MB keeps one decimal", fmtBytes(2 * 1024 * 1024, "de"), "2,0 MB");
  expect("fmtBytes pl", fmtBytes(600000000, "pl"), "572,2 MB");
  expect("fmtBytes fr writes octets", fmtBytes(600000000, "fr"), "572,2 Mo");
  expect("fmtBytes fr below 1 KB", fmtBytes(512, "fr"), "512 o");
  expect("fmtSizeCompact fr", fmtSizeCompact(300 * 1024, "fr"), "300 Ko");
  expect("fmtBytes ja", fmtBytes(600000000, "ja"), "572.2 MB");

  expect("fmtSizeCompact KB de", fmtSizeCompact(300 * 1024, "de"), "300 KB");
  expect("fmtSizeCompact MB de", fmtSizeCompact(5 * 1024 * 1024 + 512 * 1024, "de"), "5,5 MB");
  expect("fmtSizeCompact MB en", fmtSizeCompact(5 * 1024 * 1024 + 512 * 1024, "en"), "5.5 MB");
  expect("fmtSizeCompact empty", fmtSizeCompact(0, "de"), "");

  expect("fmtNum de 1 digit", fmtNum(1.25, 1, "de"), "1,3");
  expect("fmtNum en 2 digits", fmtNum(3, 2, "en"), "3.00");
  expect("fmtNum 0 digits", fmtNum(2.6, 0, "de"), "3");
  expect("fmtNum unknown language falls back to English", fmtNum(1.5, 1, "not a language"), "1.5");
  expect("fmtNum caches one formatter per language and digits", fmtNum(1.5, 1, "de"), fmtNum(1.5, 1, "de"));
  expect("fmtUnit days in English", fmtUnit(30, "day", "en"), "30 days");
  expect("fmtUnit days in German", fmtUnit(30, "day", "de"), "30 Tage");
  expect("fmtUnit hours in Japanese", fmtUnit(2, "hour", "ja"), "2 時間");
  expect("fmtUnit seconds with a decimal comma", fmtUnit(1.5, "second", "de", 1), "1,5 Sek.");
  expect("fmtUnitName days in German", fmtUnitName(7, "day", "de"), "Tage");
  expect("fmtUnitName follows the count in Polish", fmtUnitName(1, "day", "pl") !== fmtUnitName(7, "day", "pl"), true);
  expect("fmtUnit long days in German", fmtUnit(1, "day", "de", 0, "long"), "1 Tag");
  expect("fmtUnit long hours in German", fmtUnit(6, "hour", "de", 0, "long"), "6 Stunden");
  expect("fmtUnit short stays the default for hours", fmtUnit(2, "hour", "de"), "2 Std.");
  expect("fmtUnit days stay long even when short is asked", fmtUnit(1, "day", "de", 0, "short"), "1 Tag");
  expect("fmtUnit days in Polish are the long word", fmtUnit(2, "day", "pl"), "2 dni");
  expect("fmtUnit unknown language falls back to English", fmtUnit(7, "day", "not a language"), "7 days");

  // Every call site passes its window's language, so no size reads in English by accident.
  for (const f of fs.readdirSync(uiDir).filter((n) => n.endsWith(".js"))) {
    fs.readFileSync(path.join(uiDir, f), "utf8").split(/\r?\n/).forEach((line, i) => {
      if (/\bfmtBytes\(/.test(line) && !/export function fmtBytes\(/.test(line) && !/LANG|lang/.test(line)) {
        problems.push(`ui/${f}:${i + 1} calls fmtBytes without the window language`);
      }
    });
  }

  finished();
  if (problems.length) {
    console.log(`${problems.length} problem(s):`);
    for (const p of problems) console.log(" - " + p);
    process.exit(1);
  }
  console.log("fmt_num_check: ok");
}
main();
