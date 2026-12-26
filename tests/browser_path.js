// Which browser the browser-driven tests start, and how it is started without a window.
// Same rules as tests/browser_path.py: the newest headless shell in the Playwright folder, else
// an installed Chrome or Edge (one printed line says so), else null. TEST_BROWSER names another
// binary.
const fs = require("fs");
const path = require("path");

const OVERRIDE = "TEST_BROWSER";
// Newer builds first, then the folder layout of older ones.
const SHELL_LAYOUTS = ["chrome-headless-shell-win64/chrome-headless-shell.exe", "chrome-win/headless_shell.exe"];
const INSTALLED = [
  "C:/Program Files/Google/Chrome/Application/chrome.exe",
  "C:/Program Files (x86)/Google/Chrome/Application/chrome.exe",
  "C:/Program Files (x86)/Microsoft/Edge/Application/msedge.exe",
  "C:/Program Files/Microsoft/Edge/Application/msedge.exe",
];

const isFile = (file) => fs.existsSync(file) && fs.statSync(file).isFile();

function headlessShell() {
  let root = process.env.PLAYWRIGHT_BROWSERS_PATH;
  if (!root || root === "0") {
    if (!process.env.LOCALAPPDATA) return null;
    root = path.join(process.env.LOCALAPPDATA, "ms-playwright");
  }
  if (!fs.existsSync(root)) return null;
  const builds = fs.readdirSync(root)
    .map((name) => ({ name, build: Number((/^chromium_headless_shell-(\d+)$/.exec(name) || [])[1]) }))
    .filter((entry) => Number.isFinite(entry.build))
    .sort((a, b) => b.build - a.build);
  for (const { name } of builds) {
    for (const layout of SHELL_LAYOUTS) {
      const exe = path.join(root, name, layout);
      if (isFile(exe)) return exe;
    }
  }
  return null;
}

function findBrowser() {
  const named = process.env[OVERRIDE];
  if (named) {
    if (!isFile(named)) throw new Error(`${OVERRIDE} does not name a file: ${named}`);
    return named;
  }
  const shell = headlessShell();
  if (shell) return shell;
  const installed = INSTALLED.find(isFile);
  if (installed) console.error(`note: no headless shell found, testing with ${installed}`);
  return installed || null;
}

// A headless shell, whose --window-size is the page's viewport: it has no window frame.
const isShell = (browser) => path.basename(browser).toLowerCase().includes("headless");

function headlessArgs(browser) {
  if (isShell(browser)) return ["--headless"];
  // edge-ok: a full browser is only started when no headless shell is installed
  return ["--headless=new"];
}

module.exports = { findBrowser, headlessArgs, isShell };
