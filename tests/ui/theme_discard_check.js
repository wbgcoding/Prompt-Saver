// Theme editor (ui/theme.js): closing it beside the dialog, or picking another theme or an
// import, must not drop edited colours without asking. The Cancel button stays direct.
// Run:  node tests/ui/theme_discard_check.js      Exit: 0 = clean, 1 = problems.
const fs = require("fs");
const path = require("path");
const vm = require("vm");

const src = fs.readFileSync(path.join(__dirname, "..", "..", "ui", "theme.js"), "utf8")
  .replace(/\r\n/g, "\n").replace(/^import .*$/gm, "").replace(/^export /gm, "");

const finished = require("../finish_guard.js")();
const tick = () => new Promise((r) => setTimeout(r, 0));

function el() {
  const cls = new Set();
  const on = {};
  return {
    value: "",
    on,
    addEventListener: (type, fn) => { on[type] = fn; },
    classList: { add: (c) => cls.add(c), remove: (c) => cls.delete(c), contains: (c) => cls.has(c) },
    focus() {},
  };
}

async function main() {
  const problems = [];
  const els = {};
  const $ = (id) => (els[id] ||= el());
  const asked = [];
  const invoked = [];
  const themes = [{ id: "t1", name: "One", base: "light", vars: { accent: "#112233" } }, { id: "t2", name: "Two", base: "light", vars: {} }];
  const sb = {
    $, t: (k) => k,
    settings: { theme: "custom:t1", custom_themes: themes },
    flag: () => true,
    rememberOpener() {}, hideRestoringFocus: (m) => m.classList.add("hidden"), closeColorPop() {},
    emit: () => Promise.resolve(),
    invoke: (cmd) => { invoked.push(cmd); return Promise.reject("canceled"); },
    errToast() {},
    confirmDialog: (opts) => new Promise((resolve) => asked.push({ opts, resolve })),
    requestAnimationFrame: () => 1, cancelAnimationFrame() {},
    themeColorScheme: () => "light",
    document: { documentElement: { getAttribute: () => "light", setAttribute() {}, style: { setProperty() {}, removeProperty() {} } } },
  };
  vm.createContext(sb);
  vm.runInContext(src + "\nthis.api = { openThemeEditor, wireTheme, draft: () => themeDraft };", sb);
  Object.assign(sb, {
    renderThemeEditor() {}, previewThemeDraft() {}, applyTheme() {}, fillThemeSelect() {},
    customThemes: () => themes, findCustomTheme: (v) => themes.find((c) => v === `custom:${c.id}`), activeThemeVars: () => ({}),
  });
  const { api } = sb;
  api.wireTheme();
  const modal = $("theme-modal");
  const closed = () => api.draft() === null;
  const beside = () => modal.on.pointerdown({ target: modal });
  const edit = () => { api.openThemeEditor(); api.draft().vars.accent = "#ff0000"; };

  api.openThemeEditor();
  beside();
  await tick();
  if (!closed() || asked.length) problems.push("an untouched editor closes at once");

  edit();
  beside();
  await tick();
  if (closed() || asked.length !== 1) problems.push("a press beside an edited theme asks before it closes");
  asked.pop()?.resolve(false);
  await tick();
  if (closed() || api.draft()?.vars.accent !== "#ff0000") problems.push("declined: the draft stays");

  const target = $("theme-edit-target");
  target.value = "t2";
  const change = target.on.change({ target });
  await tick();
  if (asked.length !== 1 || api.draft().id !== "t1") problems.push("picking another theme asks first");
  if (target.value !== "t1") problems.push("the list names the open draft while the question is open");
  asked.pop()?.resolve(false);
  await change;
  if (api.draft().id !== "t1") problems.push("declined: the same theme stays open");
  target.value = "t2";
  const again = target.on.change({ target });
  await tick();
  asked.pop()?.resolve(true);
  await again;
  if (api.draft().id !== "t2" || target.value !== "t2") problems.push("accepted: the picked theme opens");

  api.draft().name = "Renamed";
  const importing = $("theme-edit-import").on.click();
  await tick();
  if (asked.length !== 1 || invoked.length) problems.push("an import asks before it replaces an edited draft");
  asked.pop()?.resolve(false);
  await importing;
  if (invoked.length) problems.push("declined: nothing is imported");

  $("theme-edit-cancel").on.click();
  if (!closed() || asked.length) problems.push("Cancel closes without a question");

  finished();
  if (problems.length) {
    console.error("theme_discard_check: FAILED\n  " + problems.join("\n  "));
    process.exit(1);
  }
  console.log("theme_discard_check: ok");
}
main().catch((e) => { console.error(e); process.exit(1); });
