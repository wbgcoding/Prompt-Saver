// Parts of build.bat, run through cmd against stand-ins in a throwaway folder.
//
//   node tests/build_script_check.js
//
// build.bat itself is never run: the test cuts out the block it needs, gives it a stand-in npm
// and signer, and keeps the freshness stamps in the throwaway folder. Windows only.
"use strict";
const fs = require("fs");
const os = require("os");
const path = require("path");
const { spawn, spawnSync } = require("child_process");

if (process.platform !== "win32") {
  console.log("build_script_check: skipped, needs cmd");
  process.exit(0);
}

const REPO = path.resolve(__dirname, "..");
const BAT = fs.readFileSync(path.join(REPO, "build.bat"), "utf8").replace(/\r\n/g, "\n");

// The text of build.bat from the line holding `from` up to the line holding `to`.
function cut(from, to) {
  const a = BAT.indexOf(from);
  const b = BAT.indexOf(to, a);
  if (a < 0 || b < 0) throw new Error(`build.bat: block "${from}" .. "${to}" not found`);
  return BAT.slice(BAT.lastIndexOf("\n", a) + 1, BAT.lastIndexOf("\n", b) + 1);
}

function write(file, text) {
  fs.mkdirSync(path.dirname(file), { recursive: true });
  fs.writeFileSync(file, text);
}

const cmdLines = (lines) => lines.join("\r\n") + "\r\n";

function runBat(dir, lines, env) {
  // Written only when it differs: a new write time alone would count as a changed source.
  const harness = path.join(dir, "harness.cmd");
  const text = cmdLines(lines).replace(/\r?\n/g, "\r\n");
  if (!fs.existsSync(harness) || fs.readFileSync(harness, "utf8") !== text) write(harness, text);
  const clean = { ...process.env, ...env };
  // A parent process may hand the name down in any spelling.
  for (const k of Object.keys(clean)) {
    if (k.toLowerCase() === "nodefaultcurrentdirectoryinexepath") delete clean[k];
  }
  const r = spawnSync("cmd.exe", ["/d", "/c", ".\\harness.cmd"], {
    cwd: dir, encoding: "utf8", windowsHide: true, timeout: 120000,
    env: clean,
  });
  return { code: r.status, out: `${r.stdout}${r.stderr}` };
}

// The stand-ins come first on PATH, so no real npm is ever reached.
const HEAD = ["@echo off", "setlocal enabledelayedexpansion", 'cd /d "%~dp0"', 'set "PATH=%~dp0;%SystemRoot%\\System32;%PATH%"'];
const FAIL = [":fail", "exit /b 1"];

// The build, the copies into dist, the sidecars, the stamp and the closing lines. `again()` runs
// the same folder once more from the freshness check: the harness file itself is part of the
// fingerprint, so it has to stay as it was.
function runTail(dir, { breakCopy = "", editDuringBuild = false } = {}) {
  const app = "Test App";
  write(path.join(dir, "package.json"), '{"version":"1.0.0"}');
  write(path.join(dir, "source.txt"), "before");
  write(path.join(dir, "tools", "build-stamp.ps1"), fs.readFileSync(path.join(REPO, "tools", "build-stamp.ps1")));
  write(path.join(dir, "tools", "sign_update.js"),
    'require("fs").writeFileSync(process.argv[3] + ".sig", "sig");\n');
  const out = "src-tauri\\target\\release";
  write(path.join(dir, "npm.bat"), cmdLines([
    "@echo off",
    `mkdir "%~dp0${out}\\bundle\\nsis" 2>nul`,
    `if not "%BREAK%"=="portable" echo exe> "%~dp0${out}\\app.exe"`,
    `echo setup> "%~dp0${out}\\bundle\\nsis\\App_1.0.0_x64-setup.exe"`,
    ...(editDuringBuild ? ['echo after> "%~dp0source.txt"'] : []),
    "exit /b 0",
  ]));
  const setup = path.join(dir, "dist", "Prompt-Saver-Setup-1.0.0.exe");
  if (breakCopy === "installer") {
    write(setup, "old");
    fs.chmodSync(setup, 0o444);
  }
  if (breakCopy === "portable") {
    write(path.join(dir, "dist", `${app}.exe`), "old");
    // The build leaves an exe that cannot be read as a file, so staging it fails.
    fs.mkdirSync(path.join(dir, out, "app.exe", "empty"), { recursive: true });
  }
  // Outside the project: PowerShell writes its own caches there.
  const local = path.join(dir, "..", "local");
  const lines = [
    ...HEAD,
    `set "APP_NAME=${app}"`, 'set "APP_SLUG=app"', 'set "INTERACTIVE="',
    'set "BS=%~dp0tools\\build-stamp.ps1"', 'set "BSKEY=exe"', 'set "BSEXTRA="',
    "if defined CHECK goto :check",
    cut("Building release exe", "\n:fail"),
    ...FAIL,
    ":check",
    cut('set "BSFRESH="', "\n:bs_start"),
    "echo NOT FRESH", "exit /b 0",
    ":bs_uptodate",
    cut('for %%F in ("%BSFRESH%")', 'if defined INTERACTIVE "%SystemRoot%'),
    "exit /b 0",
  ];
  const env = { LOCALAPPDATA: local, BREAK: breakCopy, CHECK: "", FORCE: "" };
  const r = runBat(dir, lines, env);
  const again = () => runBat(dir, lines, { ...env, CHECK: "1" });
  const stamps = path.join(local, "BuildStamps");
  return { ...r, setup, again, stamped: fs.existsSync(stamps) && fs.readdirSync(stamps).length > 0 };
}

const problems = [];
function expect(ok, what, r) {
  if (!ok) problems.push(`${what}\n  exit ${r.code}\n  ${r.out.trim().split("\n").slice(-6).join("\n  ")}`);
}

// Git's own find.exe on PATH must not switch off the check for a space in the profile path.
function foreignFindCase(dir) {
  write(path.join(dir, "find.bat"), cmdLines(["@exit /b 1"]));
  const r = runBat(dir, [
    ...HEAD,
    'set "USERPROFILE=C:\\no such\\user profile"',
    cut("for %%I in (\"%USERPROFILE%\")", "set \"CARGO_HOME="),
    "echo NOT REFUSED", "exit /b 0",
    ...FAIL,
  ], {});
  expect(r.code === 1 && r.out.includes("still contains a space"), "a foreign find on PATH hides a space in the profile path", r);
}

// A second run finds the build current and names the portable exe, not one of its sidecars.
function upToDateCase(dir) {
  const built = runTail(dir);
  const r = built.again();
  expect(built.stamped && r.out.trim().endsWith("\\dist\\Test App.exe"),
    "the up to date line does not name the exe", r);
}

// A process running from the repo's own release folder is reported.
function devInstanceCase(dir) {
  const slug = `bsprobe${process.pid}`;
  const exe = path.join(dir, "src-tauri", "target", "release", `${slug}.exe`);
  fs.mkdirSync(path.dirname(exe), { recursive: true });
  fs.copyFileSync(path.join(process.env.SystemRoot, "System32", "PING.EXE"), exe);
  const child = spawn(exe, ["-n", "60", "127.0.0.1"], { stdio: "ignore", windowsHide: true });
  try {
    const r = runBat(dir, [
      ...HEAD,
      'set "APP_NAME=Test App"', `set "APP_SLUG=${slug}"`,
      cut("for /f \"delims=\" %%P in", "where npm"),
      "echo NOT FOUND", "exit /b 0",
      ...FAIL,
    ], {});
    expect(r.code === 1 && r.out.includes("running straight from"), "a running dev instance is missed in " + path.basename(dir), r);
  } finally {
    child.kill();
  }
}

const made = [];
function folder(name) {
  // Long names throughout: a temp folder handed down in its short 8.3 form (as on CI runners)
  // would not match the path Windows reports for a running process.
  const base = fs.realpathSync.native(fs.mkdtempSync(path.join(os.tmpdir(), "ps-bat-")));
  made.push(base);
  const dir = path.join(base, name);
  fs.mkdirSync(dir);
  return dir;
}

try {
  // Brackets and an apostrophe are ordinary in folder names.
  for (const name of ["plain", "copy (1)", "O'Neil [old]"]) {
    const r = runTail(folder(name));
    const hashed = fs.existsSync(`${r.setup}.sha256`);
    expect(r.code === 0 && r.out.includes("DONE") && r.out.includes("Installer:") && hashed,
      `build does not finish in a folder named "${name}"`, r);
    expect(r.stamped, `no freshness stamp in a folder named "${name}"`, r);
    devInstanceCase(folder(name));
  }
  foreignFindCase(folder("plain"));
  upToDateCase(folder("plain"));

  for (const breakCopy of ["installer", "portable"]) {
    const r = runTail(folder("plain"), { breakCopy });
    expect(!r.stamped, `the build counts as fresh although the ${breakCopy} did not reach dist`, r);
    expect(r.code === 1 && !r.out.includes("DONE"), `the build reports success although the ${breakCopy} did not reach dist`, r);
  }

  const edited = runTail(folder("plain"), { editDuringBuild: true });
  expect(!edited.stamped, "a source edited during the build counts as built", edited);
} finally {
  for (const dir of made) {
    for (const f of fs.readdirSync(dir, { recursive: true })) {
      try { fs.chmodSync(path.join(dir, f), 0o666); } catch (e) { /* gone already */ }
    }
    try {
      fs.rmSync(dir, { recursive: true, force: true, maxRetries: 10, retryDelay: 200 });
    } catch (e) {
      console.warn(`left behind: ${dir} (${e.code})`);
    }
  }
}

if (problems.length) {
  console.error(problems.join("\n\n"));
  process.exit(1);
}
console.log("build_script_check: ok");
