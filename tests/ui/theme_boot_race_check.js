// A window that is loading reads the theme once and listens for "theme-changed". A
// theme switched between the two must not be painted over by the older answer.
//
// Cuts each window's theme read and listener out of its real source and runs them in a
// node vm; every other name they touch is an inert stand-in.
// Run:  node tests/ui/theme_boot_race_check.js      Exit: 0 = clean, 1 = problems.
const fs = require("fs");
const path = require("path");
const vm = require("vm");

const uiDir = process.env.UI_CHECK_DIR || path.join(__dirname, "..", "..", "ui");
const read = (name) => fs.readFileSync(path.join(uiDir, name), "utf8").replace(/\r\n/g, "\n");
const finished = require("../finish_guard.js")();

const cut = (src, from, to) => {
  const a = src.indexOf(from);
  const b = a < 0 ? -1 : src.indexOf(to, a);
  if (b < 0) throw new Error(`could not find (text changed?): ${from}`);
  return src.slice(a, b + to.length);
};
const flagLine = (src) => (src.match(/^let themePushed\b.*$/m) || [""])[0];
const listenerLine = (src) => cut(src, 'listen("theme-changed"', "\n");
const bootCall = (src) => {
  const a = src.lastIndexOf("(async () => {", src.indexOf('invoke("current_theme")'));
  return cut(src.slice(a), "(async () => {", "\n})();");
};
const themeImport = (src) => cut(src, 'import("./floattheme.js").then(', "\n});").replace("import(", "__imp(");
const plain = (name) => { const s = read(name); return [flagLine(s), listenerLine(s), bootCall(s)].join("\n"); };

const windows = {
  "floating.js": () => plain("floating.js"),
  "folder.js": () => plain("folder.js"),
  "manager.js": () => plain("manager.js"),
  "camera.js": () => themeImport(read("camera.js")),
  "recbar.js": () => themeImport(read("recbar.js")),
  "video.js": () => [
    cut(read("videoCore.js"), "export const VE = {", "\n};").replace("export ", ""),
    listenerLine(read("videoEvents.js")),
    bootCall(read("video.js")),
  ].join("\n"),
  "main.js": () => {
    const s = read("main.js");
    return [
      flagLine(s),
      "function bind() {\nonBind();\n" + cut(s, '  listen("theme-changed"', "\n  });") + "\n}",
      cut(s, "async function init() {", "\n}\n"),
      "init();",
    ].join("\n");
  },
};

const stub = new Proxy(function () {}, {
  get: (_, k) => (k === "then" ? undefined : k === Symbol.toPrimitive ? () => "" : k === Symbol.iterator ? function* () {} : stub),
  apply: () => stub,
  construct: () => stub,
  set: () => true,
});

const tick = () => new Promise((r) => setTimeout(r, 20));
const problems = [];

async function run(name, code, pushed) {
  const isMain = name === "main.js";
  let shown = null, release = null, answer = "light", reads = 0, handler = null;
  const apply = (theme) => { shown = theme; };
  const held = (value) => new Promise((r) => { release = () => r(value); });
  const known = {
    invoke: (cmd) => {
      if (cmd === "current_theme") {
        // The main window reads twice; its second answer is the one that is held back.
        if (isMain && ++reads === 2) return held(answer);
        return Promise.resolve(answer);
      }
      if (cmd === "theme_vars") return held({});
      return Promise.resolve(stub);
    },
    listen: (event, fn) => { if (event === "theme-changed") handler = fn; return Promise.resolve(() => {}); },
    applyTheme: apply,
    applyFloatTheme: apply,
    __imp: () => Promise.resolve({ applyFloatTheme: apply }),
    applySettingsCore: async () => apply(answer),
    onBind: () => { answer = "dark"; },
    holdThemeForEditor: () => false,
  };
  const context = vm.createContext({});
  const builtins = new Set(vm.runInContext("Object.getOwnPropertyNames(globalThis)", context));
  context.scope = new Proxy(known, {
    has: (t, k) => k in t || !builtins.has(k),
    get: (t, k) => (k === Symbol.unscopables ? undefined : k in t ? t[k] : stub),
  });
  vm.runInContext(`with (scope) {\n${code}\n}`, context, { filename: name });
  await tick();
  if (!handler || (!release && !isMain)) { problems.push(`${name}: the read or the listener never ran`); return; }
  if (pushed) handler({ payload: { theme: pushed, vars: {} } });
  release?.();
  await tick();
  const want = pushed || (isMain ? "dark" : "light");
  if (shown !== want) problems.push(`${name}, ${pushed ? "theme switched while loading" : "no switch"}: got ${shown}, want ${want}`);
}

(async () => {
  for (const [name, code] of Object.entries(windows)) {
    for (const pushed of [name === "main.js" ? "blue" : "dark", null]) await run(name, code(), pushed);
  }
  finished();
  if (problems.length) {
    console.error("theme_boot_race_check: FAILED\n  " + problems.join("\n  "));
    process.exit(1);
  }
  console.log("theme_boot_race_check: ok");
})().catch((e) => { console.error(e); process.exit(1); });
