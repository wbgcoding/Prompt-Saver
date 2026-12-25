// Recording bar size (ui/recbar.js + recBarScale in ui/floatShared.js): the bar grows with the
// work area height of the screen it sits on, never below 1.15 (buttons of at least 36 px) or
// above 1.8, and the page re-reads it when it moves to another screen. Also pins the style
// sheet: the base button size times the smallest factor reaches 36 px, every button is
// sized from --bar-scale.
// Runs the real file in a node vm against a scripted backend.
// Run:  node tests/ui/recbar_scale_check.js      Exit: 0 = clean, 1 = problems.
const fs = require("fs");
const path = require("path");
const vm = require("vm");
const { pathToFileURL } = require("url");

const uiDir = path.join(__dirname, "..", "..", "ui");
const src = fs.readFileSync(path.join(uiDir, "recbar.js"), "utf8").replace(/\r\n/g, "\n");
const code = src
  .replace(/^import \{[^}]*\} from "\.\/floatShared\.js";$/m, "const { fmtTimeMMSS, fmtSizeCompact, fmtNum, recBarScale } = __shared;")
  .replace(/import\("\.\/([\w.]+)"\)/g, "__imp(\"$1\")");

function fakeEl() {
  return {
    textContent: "", title: "", disabled: false, style: {},
    classList: { add() {}, remove() {}, toggle() {}, contains: () => false },
    addEventListener() {}, setAttribute() {}, getAttribute: () => null, closest: () => null,
    getBoundingClientRect: () => ({ width: 300, height: 40 }),
  };
}

const finished = require("../finish_guard.js")();
async function main() {
  globalThis.document = globalThis.document || { addEventListener() {}, removeEventListener() {} };
  const shared = await import(pathToFileURL(path.join(uiDir, "floatShared.js")).href);
  const problems = [];
  const expect = (label, got, want) => {
    if (got !== want) problems.push(`${label}: got ${JSON.stringify(got)}, want ${JSON.stringify(want)}`);
  };

  // The factor: 1.25 per 1080 logical px of work area, clamped to 1.15 .. 1.8.
  expect("1040 px (1080p at 100 %)", shared.recBarScale(1040), 1.2);
  expect("1080 px", shared.recBarScale(1080), 1.25);
  expect("1400 px (4K at 150 %)", shared.recBarScale(1400), 1.62);
  expect("2120 px (4K at 100 %)", shared.recBarScale(2120), 1.8);
  expect("720 px (small laptop)", shared.recBarScale(720), 1.15);
  expect("no height known", shared.recBarScale(0), 1.25);
  expect("garbage height", shared.recBarScale(undefined), 1.25);

  // The page: the factor lands on the root, follows a changed screen on resize and on poll,
  // and the window is asked for the content plus a margin that grows with it.
  const roots = [];
  const fits = [];
  const listeners = {};
  const winH = {};
  const sandbox = {
    console, navigator: { language: "en-US" },
    setTimeout, clearTimeout, setInterval, clearInterval,
    screen: { availHeight: 1040 },
    ResizeObserver: class { observe() {} },
    document: {
      documentElement: { style: { setProperty: (k, v) => roots.push([k, v]) } },
      getElementById: (() => { const els = {}; return (id) => (els[id] ||= fakeEl()); })(),
      querySelectorAll: () => [],
      addEventListener() {},
    },
    __shared: shared,
    __imp: (f) => f === "floattheme.js" ? Promise.resolve({ applyFloatTheme() {} }) : import(pathToFileURL(path.join(uiDir, f)).href),
  };
  sandbox.window = sandbox;
  sandbox.addEventListener = (t, fn) => { winH[t] = fn; };
  sandbox.__TAURI__ = {
    core: {
      invoke: async (cmd, args) => {
        if (cmd === "fit_rec_bar") fits.push(args);
        if (cmd === "recording_status") {
          return { paused: false, elapsed_ms: 10000, bytes: 0, show_size: false, target_switch_enabled: false, stop_hotkey_ok: true, pause_hotkey_ok: true };
        }
        if (cmd === "get_settings") return { language: "en" };
        return null;
      },
    },
    event: { listen: (name, fn) => { listeners[name] = fn; return Promise.resolve(() => {}); } },
    webviewWindow: { getCurrentWebviewWindow: () => ({}) },
  };
  vm.createContext(sandbox);
  vm.runInContext(code, sandbox, { filename: "recbar.js" });
  const tick = (ms) => new Promise((r) => setTimeout(r, ms));

  await tick(100);
  expect("start: the factor is set on the root", roots.length > 0 && roots[roots.length - 1].join("="), "--bar-scale=1.2");
  // The fake bar is 300 x 40: the margin is 8 * 1.2 = 9.6, rounded up to 10.
  expect("start: the window fits the content plus the scaled margin", fits.length > 0 && `${fits[fits.length - 1].width}x${fits[fits.length - 1].height}`, "320x60");

  // The bar is dragged onto a 4K screen at 100 %: the next resize event re-reads it.
  sandbox.screen.availHeight = 2120;
  expect("a resize handler is registered", typeof winH.resize, "function");
  if (winH.resize) winH.resize();
  expect("another screen: the factor follows", roots[roots.length - 1].join("="), "--bar-scale=1.8");

  // And back, through the poll instead of the event.
  sandbox.screen.availHeight = 1040;
  await tick(700);
  expect("back on the first screen: the poll re-reads it", roots[roots.length - 1].join("="), "--bar-scale=1.2");
  const last = fits[fits.length - 1];
  expect("back on the first screen: the window is asked for the smaller size", `${last.width}x${last.height}`, "320x60");

  // The style sheet: sizes are the base times the factor; base 32 px at the smallest factor
  // 1.15 is 36.8 px.
  const css = fs.readFileSync(path.join(uiDir, "styles", "recbar.css"), "utf8").replace(/\r\n/g, "\n");
  const rule = (sel) => { const m = css.match(new RegExp("(?:^|\\n)" + sel.replace(/[\\^$.*+?()[\]{}|#\/-]/g, "\\$&") + " \\{([^}]*)\\}")); return m ? m[1] : ""; };
  const base = (decl, prop) => { const m = decl.match(new RegExp(prop + ":\\s*calc\\((\\d+)px \\* var\\(--bar-scale\\)\\)")); return m ? Number(m[1]) : 0; };
  for (const sel of [".rec-btn", ".rec-btn-stop", ".rec-audio-btn"]) {
    const w = base(rule(sel), "width");
    if (w * shared.REC_BAR_SCALE_MIN < 36) problems.push(`${sel}: ${w} px base is under 36 px at the smallest factor`);
  }
  if (/\bheight:\s*\d+px/.test(rule(".rec-bar"))) problems.push(".rec-bar: a fixed pixel height is left");
  if (!/--bar-scale:\s*[\d.]+;/.test(css)) problems.push("recbar.css: no default --bar-scale on the root");

  finished();
  if (problems.length) {
    console.error("recbar_scale_check: FAILED\n  " + problems.join("\n  "));
    process.exit(1);
  }
  console.log("recbar_scale_check: ok");
  process.exit(0);
}
main().catch((e) => { console.error(e); process.exit(1); });
