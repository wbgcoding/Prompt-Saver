// Update dialog (ui/about.js): closing it while an install runs cancels that run, silently, and a
// later run is left alone. The real module runs in a node vm over stand-in elements.
// UI_CHECK_DIR points the test at another copy of ui/ (to prove it fails on older code).
// Run:  node tests/ui/update_cancel_check.js      Exit: 0 = clean, 1 = problems.
const { read, problems, check, pending, later, run } = require("./main_window_fixes_lib.js");

const source = read("about.js").replace(/^import .*$/gm, "").replace("export function bindAbout", "function bindAbout");

function element() {
  const on = {}, classes = new Set();
  const el = {
    disabled: false, dataset: {}, textContent: "", title: "", value: "",
    classList: {
      add: (c) => classes.add(c), remove: (c) => classes.delete(c), contains: (c) => classes.has(c),
      toggle: (c, force) => { const want = force ?? !classes.has(c); if (want) classes.add(c); else classes.delete(c); },
    },
    addEventListener: (type, fn) => { on[type] = fn; },
    append() {}, appendChild() {}, setAttribute() {}, removeAttribute() {},
    // A disabled button never gets its click, as in the browser.
    fire: (type, target = el) => (type === "click" && el.disabled ? undefined : on[type]?.({ target })),
  };
  return el;
}

function dialog() {
  const els = {}, calls = [], toasts = [], installs = [], events = {};
  const $ = (id) => (els[id] ??= element());
  const sb = run(source + "\nglobalThis.bound = bindAbout();", {
    $, LANG: "en", appVersion: "1.0.0", settings: {}, document: { createElement: element },
    rememberOpener() {}, hideRestoringFocus() {}, setStatusText() {}, unroll() {}, t: (k) => k,
    toast: (text) => { toasts.push(text); }, errToast: (e) => { toasts.push(String(e)); },
    listen: (name, fn) => { events[name] = fn; },
    invoke: (cmd, args) => {
      calls.push([cmd, args]);
      if (cmd === "install_update") return new Promise((resolve, reject) => installs.push({ resolve, reject, run: args.run }));
      if (cmd === "whats_new_check") return Promise.resolve({ sections: [] });
      return Promise.resolve();
    },
  });
  // The toast of an automatic check opens the dialog, as does a click on the status line.
  const open = () => { events["update-available"]({ payload: { available: true, version: "9.9.9", url: "u", notes: "" } }); toasts.length = 0; $("update-version").fire("click"); };
  const cancels = () => calls.filter((c) => c[0] === "cancel_update").map((c) => c[1].run);
  const hidden = () => $("update-modal").classList.contains("hidden");
  return { $, open, cancels, hidden, toasts, installs, escape: () => sb.bound.closeUpdateModal() };
}

const settle = () => new Promise((resolve) => setImmediate(resolve));

const ways = {
  Cancel: (d) => d.$("update-modal-cancel").fire("click"),
  X: (d) => d.$("update-modal-close").fire("click"),
  Escape: (d) => d.escape(),
  backdrop: (d) => d.$("update-modal").fire("pointerdown"),
};

for (const [name, close] of Object.entries(ways)) {
  later(async () => {
    const d = dialog();
    d.open();
    d.$("update-modal-install").fire("click");
    check(d.installs.length === 1, `${name}: the install starts`);
    check(d.$("update-modal-skip").disabled, `${name}: Skip is off while installing`);
    close(d);
    check(d.hidden(), `${name}: the dialog closes`);
    check(d.cancels().length === 1 && d.cancels()[0] === d.installs[0]?.run, `${name}: the running install is cancelled`);
    d.installs[0]?.reject("update-cancelled");
    await settle();
    check(d.toasts.length === 0, `${name}: a cancelled install shows nothing, got ${d.toasts.join(", ")}`);
    check(!d.$("update-modal-install").disabled && !d.$("update-modal-skip").disabled, `${name}: the buttons work again`);
  });
}

later(async () => {
  const d = dialog();
  d.open();
  d.$("update-modal-install").fire("click");
  d.$("update-modal-cancel").fire("click");
  d.open();
  d.$("update-modal-install").fire("click");
  check(d.installs.length === 2 && d.installs[1].run > d.cancels()[0], "a new install gets a number above the cancelled one");
  // The old run ends late, with any error: the new run's dialog is left as it is.
  d.installs[0].reject("download: broken");
  await settle();
  check(d.toasts.length === 0, "the late error of a cancelled run stays silent");
  check(d.$("update-modal-install").disabled && d.$("update-modal-skip").disabled, "the new run keeps its buttons off");
  d.installs[1]?.reject("download: broken");
  await settle();
  check(d.toasts.join() === "download: broken", "a real error still shows");
  check(!d.$("update-modal-install").disabled && !d.$("update-modal-skip").disabled, "a failed run frees the buttons");
  d.$("update-modal-cancel").fire("click");
  check(d.cancels().length === 1, "closing after a failed run cancels nothing");
});

later(async () => {
  const d = dialog();
  d.open();
  d.$("update-modal-cancel").fire("click");
  d.open();
  d.$("update-modal-install").fire("click");
  d.installs[0].reject("portable-update-manual");
  await settle();
  check(d.hidden() && d.toasts.join() === "errUpdatePortableManual", "the manual update still closes the dialog with its note");
  check(d.cancels().length === 0, "nothing is cancelled when no install is running");
});

const finished = require("../finish_guard.js")();
Promise.all(pending).then(() => {
  finished();
  if (problems.length) {
    console.error("FAIL");
    for (const p of problems) console.error("  - " + p);
    process.exit(1);
  }
  console.log("update cancel: ok");
});
