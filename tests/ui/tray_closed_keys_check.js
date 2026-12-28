// A closed tray menu is only hidden: its page (ui/tray.js, real file in a node vm) must neither
// keep the typed filter text nor take keys, so nothing typed elsewhere can end up in it.
// Run:  node tests/ui/tray_closed_keys_check.js      Exit: 0 = clean, 1 = problems.
const fs = require("fs");
const path = require("path");
const vm = require("vm");
const finished = require("../finish_guard.js")();

const code = fs.readFileSync(path.join(process.env.UI_CHECK_DIR || path.join(__dirname, "..", "..", "ui"), "tray.js"), "utf8")
  .replace(/\r\n/g, "\n").replace(/^import .*$/gm, "");
const tick = () => new Promise((r) => setTimeout(r, 5));
const problems = [];
const check = (ok, what) => { if (!ok) problems.push(what); };

function page() {
  const on = {};
  const heard = {};
  const calls = [];
  const els = {};
  const el = () => ({ value: "", style: {}, dataset: {}, on: {}, focused: false, classList: { add() {}, remove() {}, toggle() {} },
    addEventListener(type, fn) { this.on[type] = fn; }, setAttribute() {}, removeAttribute() {}, replaceChildren() {}, append() {}, appendChild() {},
    focus() { this.focused = true; }, blur() { this.focused = false; }, scrollIntoView() {} });
  let plan = null;
  const sb = {
    console, setTimeout, clearTimeout, Promise, Date, APP_NAME: "App", applyFloatTheme() {}, resolveLang: () => "en",
    document: { getElementById: (id) => (els[id] ||= el()), createElement: el, body: el(), documentElement: {}, hasFocus: () => true, addEventListener: (type, fn) => { on[type] = fn; } },
    addEventListener() {},
    __TAURI__: {
      core: { invoke: async (cmd, args) => { calls.push([cmd, args?.query]); if (cmd === "tray_window_plan") { const p = plan; plan = null; return p; } if (cmd === "tray_window_reveal" && sb.onReveal) sb.onReveal(); return null; } },
      event: { listen: async (name, fn) => { heard[name] = fn; } },
    },
  };
  sb.window = sb;
  vm.createContext(sb);
  vm.runInContext(code + "\nrender = () => {};", sb);
  const key = (k) => { const e = { key: k, prevented: false, preventDefault() { e.prevented = true; } }; on.keydown(e); return e; };
  return { sb, calls, key, search: () => els["tray-search"], open: async () => { plan = { searchOn: true }; heard["tray-open"](); await tick(); } };
}

(async () => {
  const p = page();
  await tick();
  await p.open();
  const s = p.search();
  check(s.focused, "an open menu has the keyboard in its search field");
  s.value = "ab";
  check(!p.key("a").prevented, "an open menu takes letters");
  p.key("Escape");
  await tick();
  check(p.calls.some(([c]) => c === "tray_window_close"), "Escape closes the menu");
  check(s.value === "" && !s.focused, `a closed menu keeps neither text nor keyboard: ${JSON.stringify(s.value)}, focused ${s.focused}`);
  check(p.key("s").prevented, "a closed menu refuses a letter");
  s.value = "s";
  s.on.input({});
  await tick();
  check(s.value === "" && !p.calls.some(([c]) => c === "tray_open_launcher"), "text that arrives all the same is dropped, not handed to the launcher");
  await p.open();
  s.value = "x";
  s.on.input({});
  await tick();
  check(p.calls.some(([c, q]) => c === "tray_open_launcher" && q === "x"), "reopened, typing starts the launcher again");

  // Closed while it was still being shown: the field stays out of it.
  const q = page();
  await tick();
  q.sb.onReveal = () => q.key("Escape");
  await q.open();
  check(!q.search().focused, "a menu closed during its opening does not take the keyboard");

  finished();
  if (problems.length) { console.error(problems.join("\n")); process.exit(1); }
  console.log("tray_closed_keys_check: ok");
})().catch((e) => { console.error(e); process.exit(1); });
