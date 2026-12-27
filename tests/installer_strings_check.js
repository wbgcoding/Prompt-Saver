// The setup's languages, strings and uninstall page, read from installer.nsi and the custom
// language files.
//
//   node tests/installer_strings_check.js
"use strict";
const fs = require("fs");
const path = require("path");

const TAURI = path.resolve(__dirname, "..", "src-tauri");
const read = (name) => fs.readFileSync(path.join(TAURI, name), "utf8").replace(/^\uFEFF/, "").replace(/\r\n/g, "\n");
const nsi = read("installer.nsi");
const nsis = JSON.parse(read("tauri.conf.json")).bundle.windows.nsis;

// The names the bundler's own English language file holds; every custom file replaces one whole.
const BUNDLER = (
  "addOrReinstall alreadyInstalled alreadyInstalledLong appRunning noPermissionToCloseApp appRunningOkKill " +
  "chooseMaintenanceOption chooseHowToInstall createDesktop dontUninstall dontUninstallDowngrade failedToKillApp " +
  "installingWebview2 newerVersionInstalled older olderOrUnknownVersionInstalled silentDowngrades unableToUninstall " +
  "uninstallApp uninstallBeforeInstalling unknown webview2AbortError webview2DownloadError webview2DownloadSuccess " +
  "webview2Downloading webview2InstallError webview2InstallSuccess deleteAppData"
).split(" ");

const problems = [];
const expect = (ok, what) => { if (!ok) problems.push(what); };
const names = (text) => [...text.matchAll(/^LangString\s+(\S+)/gm)].map((m) => m[1]);

// A loaded language the bundler writes no string file for leaves half the setup without text.
const loaded = [...nsi.matchAll(/^!insertmacro MUI_LANGUAGE "(\w+)"/gm)].map((m) => m[1]);
expect([...loaded].sort().join() === [...nsis.languages].sort().join(),
  `installer.nsi loads other languages than tauri.conf.json lists: ${loaded.filter((l) => !nsis.languages.includes(l))}`);

const own = [...nsi.matchAll(/^LangString\s+(\S+)\s+\$\{LANG_(\w+)\}/gm)];
for (const name of new Set(own.map((m) => m[1]))) {
  const have = own.filter((m) => m[1] === name).map((m) => m[2]);
  const missing = loaded.filter((l) => !have.includes(l.toUpperCase()));
  const extra = have.filter((l) => !loaded.some((x) => x.toUpperCase() === l));
  expect(!missing.length && !extra.length, `${name}: missing ${missing}, extra ${extra}`);
}

for (const [language, file] of Object.entries(nsis.customLanguageFiles)) {
  const have = names(read(file));
  const missing = BUNDLER.filter((n) => !have.includes(n));
  const extra = have.filter((n) => !BUNDLER.includes(n));
  expect(!missing.length && !extra.length, `${language}: missing ${missing}, unknown ${extra}`);
}

const known = new Set([...BUNDLER, ...names(nsi)]);
const used = new Set([...nsi.matchAll(/\$\(([A-Za-z]\w*)\)/g)].map((m) => m[1]));
for (const name of used) expect(known.has(name), `$(${name}) has no string`);

// German addresses the user with "du".
for (const line of [...nsi.split("\n").filter((l) => l.includes("${LANG_GERMAN}")), ...read("nsis-languages/German.nsh").split("\n")]) {
  expect(!/\b(Sie|Ihr|Ihre|Ihren|Ihrem|Ihrer|Ihnen)\b/.test(line), `formal German: ${line.slice(0, 90)}`);
}

if (problems.length) {
  console.error(problems.join("\n"));
  process.exit(1);
}
console.log("installer_strings_check: ok");
