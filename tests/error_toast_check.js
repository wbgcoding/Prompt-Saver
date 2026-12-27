// Error toasts (ui/core.js, ui/manager.js): a failure must not carry the check mark of a
// success. Runs the real toast functions in a node vm over a minimal DOM.
// Run:  node tests/error_toast_check.js
const fs = require("fs");
const path = require("path");
const vm = require("vm");
const { mainCss, mainWindowSource } = require("./ui_sources.js");

const read = (...p) => fs.readFileSync(path.join(__dirname, "..", ...p), "utf8").replace(/\r\n/g, "\n");
const core = read("ui", "core.js");
const manager = read("ui", "manager.js");

const problems = [];
const check = (label, actual, expected) => {
  const a = JSON.stringify(actual), e = JSON.stringify(expected);
  if (a !== e) problems.push(`${label}: got ${a}, expected ${e}`);
};

// One top-level declaration: a function up to its closing brace in column 0, or a one-liner.
function declaration(src, head, optional = false) {
  const m = new RegExp(`^(export )?${head}.*$`, "m").exec(src);
  if (!m) {
    if (!optional) problems.push(`${head}: not found`);
    return "";
  }
  if (!m[0].trimEnd().endsWith("{")) return m[0].replace(/^export /, "");
  const end = src.indexOf("\n}", m.index);
  return src.slice(m.index, end + 2).replace(/^export /, "");
}
function constant(src, name) {
  const m = new RegExp(`^(export )?const ${name} =\\s*'[^']*';$`, "m").exec(src);
  return m ? m[0].replace(/^export /, "").replace(/^const /, "var ") : "";
}

function element() {
  const set = new Set();
  const el = {
    children: [], className: "", innerHTML: "", textContent: "", style: { setProperty() {} },
    classList: {
      add: (...c) => c.forEach((x) => set.add(x)),
      remove: (...c) => c.forEach((x) => set.delete(x)),
      toggle: (c, on) => (on ? set.add(c) : set.delete(c)),
      contains: (c) => set.has(c),
    },
    appendChild: (child) => el.children.push(child),
    append: (...c) => el.children.push(...c),
    addEventListener() {}, matches: () => false, offsetWidth: 0,
  };
  return el;
}

function sandbox(el) {
  const sb = {
    toastEl: el, $: () => el, document: { createElement: element }, t: (k) => k,
    clearTimeout() {}, setTimeout: () => 0, resetToastPause() {}, armToastTimer() {}, hideToast() {},
    errText: (e) => String(e), errMessageLogged: (e) => String(e), readableInk: () => "#000",
    pendingUndo: null, runPendingUndo() {}, toastHideTimer: 0, toastTimer: 0, toastHovered: false,
    TOAST_STACK_CHARS: 40, TOAST_ACTION_MS: 8000, TOAST_MS: 1400, TOAST_PLAIN_MS: 2000, UNDO_TOAST_MS: 7000,
  };
  return vm.createContext(sb);
}

// What the toast on screen says: its badge icon and whether it is styled as a failure.
function shown(el) {
  const ico = el.children.filter((c) => c.className === "toast-ico").pop();
  return { icon: ico ? ico.innerHTML : null, failed: el.classList.contains("failed") };
}
function run(el, sb, code) {
  el.children.length = 0;
  vm.runInContext(code, sb);
  return shown(el);
}

{
  const el = element();
  const sb = sandbox(el);
  vm.runInContext([
    constant(core, "TOAST_ICON"), constant(core, "ICON_WARN"),
    declaration(core, "function toast\\("), declaration(core, "function failToast\\(", true),
    declaration(core, "function errToast\\("), declaration(core, "function undoToast\\("),
    declaration(core, "function errUndoToast\\("),
  ].join("\n"), sb);
  const ok = { icon: sb.TOAST_ICON, failed: false };
  const bad = { icon: sb.ICON_WARN, failed: true };
  check("main: plain toast", run(el, sb, `toast("done")`), ok);
  check("main: errToast", run(el, sb, `errToast("boom")`), bad);
  check("main: plain toast after a failure", run(el, sb, `toast("done")`), ok);
  check("main: errUndoToast", run(el, sb, `errUndoToast("boom", () => {})`), bad);
  check("main: undoToast", run(el, sb, `undoToast("deleted", () => {})`), ok);
}

{
  const el = element();
  const sb = sandbox(el);
  vm.runInContext([
    constant(manager, "TOAST_ICON"), constant(manager, "TOAST_FAIL_ICON"),
    declaration(manager, "function toast\\("), declaration(manager, "const failToast =", true),
    declaration(manager, "const errToast ="),
    "var failIcon = typeof TOAST_FAIL_ICON === 'string' ? TOAST_FAIL_ICON : null;",
  ].join("\n").replace(/^const /gm, "var "), sb);
  check("manager: plain toast", run(el, sb, `toast("done")`), { icon: sb.TOAST_ICON, failed: false });
  check("manager: errToast", run(el, sb, `errToast("boom")`), { icon: sb.failIcon, failed: true });
  const shape = (s) => (s || "").replace(/ (width|height)="\d+"/g, "");
  check("manager: same warning icon as the main window", shape(sb.failIcon),
    shape(/ICON_WARN =\s*'([^']*)'/.exec(core)?.[1]));
}

// Texts that name a failure never go through the plain toast.
const FAILURE_KEY = /\btoast\(\s*t\(\s*"(err[A-Z]\w*|\w+(Failed|Fail|BadFile|NotMedia|TooBig|Mismatch|NotSaved)|unsupportedFile|compareMissing|editConflictTitle|voiceDeniedMsg|ocrNoLanguageMsg|tagInvalid|backupPasswordEmpty|backupFolderLeft|saveNeedsNameText|secretWrongPassword|pasteNoTarget)"\s*\)/g;
for (const [name, src] of [["main window", mainWindowSource()], ["manager.js", manager]]) {
  for (const m of src.matchAll(FAILURE_KEY)) problems.push(`${name}: plain toast for the failure "${m[1]}"`);
}

const css = mainCss();
const badge = /\.toast\.failed \.toast-ico\s*\{([^}]*)\}/.exec(css);
check("badge on the danger fill", !!badge && /background:\s*var\(--danger-strong\)/.test(badge[1]), true);

if (problems.length) {
  console.log(problems.join("\n"));
  process.exit(1);
}
console.log("error_toast_check: OK");
