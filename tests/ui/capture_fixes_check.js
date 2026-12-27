// Capture results and their menus (real extracted source of ui/capture.js in node vms): a shot whose
// editor is declined still tells that it was not copied or saved, text recognition from a screenshot
// counts as tool use and never replaces the user's own changes, a running conversion has a real Cancel
// button, the start countdown leaves no notice in the picture and every menu takes keyboard focus.
// Run:  node tests/ui/capture_fixes_check.js      Exit: 0 = clean, 1 = problems.
// UI_CHECK_DIR points it at another copy of ui/.
const { read, extractBlock, problems, check, later, pending, run } = require("./main_window_fixes_lib.js");

const capture = read("capture.js");
const line = (start) => capture.match(new RegExp("^ *" + start + ".*$", "m"))?.[0] || "";

// A new shot over an open editor: the declined question must not swallow the lost notice.
later(async () => {
  for (const answer of [false, true]) {
    let handler;
    const toasts = [];
    run(extractBlock(capture, "function tellLostShot(") + "\n" + extractBlock(capture, 'onCapture("snip-captured", async (e) => {') + ");", {
      onCapture: (_, fn) => { handler = fn; }, snipEditState: () => ({ active: true }), snipEditRequestClose: async () => answer,
      failToast: (m) => toasts.push(m), errText: (m) => m, t: (k) => k, snipCaptureGen: 0, recordToolUsage() {}, snipEditOpen() {}, onSnipShotClose() {}, snipEditActions: {},
      pendingSnipPath: "", pendingSnipName: "", pendingSnipStem: "", pendingSnipOriginDir: "", optFlag: () => true,
    });
    await handler({ payload: { data_url: "data:x", clipboard_failed: true, save_failed: true } });
    check(toasts.join("|") === "clipboard write failed. snipSaveFailed", `declined question ${!answer}: lost notice (got ${toasts.join("|")})`);
  }
});

later(async () => {
  let handler;
  const log = [];
  run(line('onCapture\\("ocr-captured"'), {
    onCapture: (_, fn) => { handler = fn; }, recordToolUsage: (k) => log.push("use " + k), showOcrResult: (r) => log.push("show " + r.text),
  });
  handler({ payload: { text: "a" } });
  check(log.join() === "use ocr,show a", `recognition from a screenshot counts as use (got ${log.join()})`);
});

// Three results while the dialog is open: what the user typed survives all of them.
later(async () => {
  const hidden = new Set(["hidden"]);
  const els = {};
  const sb = run([line("let lastOcrText"), line("let ocrEdited"), extractBlock(capture, "function showOcrResult(result) {")].join("\n"), {
    $: (id) => (els[id] ??= { value: "", textContent: "", classList: { add() {}, remove() {} } }),
    ocrModal: { classList: { contains: (c) => hidden.has(c), remove: (...c) => c.forEach((x) => hidden.delete(x)) } },
    flag: () => false, t: (k) => k, toast() {},
  });
  const box = () => els["ocr-result-text"].value;
  sb.showOcrResult({ text: "first" });
  els["ocr-result-text"].value = "first, edited";
  sb.showOcrResult({ text: "second" });
  sb.showOcrResult({ text: "third" });
  check(box() === "first, edited\n\nsecond\n\nthird", `edits survive a third result (got ${JSON.stringify(box())})`);
  hidden.add("hidden");
  sb.showOcrResult({ text: "fresh" });
  sb.showOcrResult({ text: "newer" });
  check(box() === "newer", `a reopened dialog starts clean (got ${JSON.stringify(box())})`);
});

// Crop and conversion: a button cancels, the seconds are hidden from screen readers.
later(async () => {
  const classes = new Set(["hidden"]);
  const button = { classList: { toggle: (c, on) => (on ? classes.add(c) : classes.delete(c)) }, onclick: null };
  const parts = [], attrs = {};
  let back = 0;
  const document = { activeElement: button, createElement: () => ({ setAttribute: (k, v) => { attrs[k] = v; }, textContent: "" }) };
  const sb = run(extractBlock(capture, "function offerRecCancel(run) {") + "\n" + extractBlock(capture, "function recProgress(key) {"), {
    recCancelBtn: button, recMoreBtn: { focus() { back += 1; } }, document, t: () => "Working… {s}s",
    recStatus: { replaceChildren: (...p) => parts.push(...p) },
  });
  const cancel = () => {};
  sb.offerRecCancel(cancel);
  check(!classes.has("hidden") && button.onclick === cancel && back === 0, "the Cancel button shows while work runs");
  sb.offerRecCancel(null);
  check(classes.has("hidden") && !button.onclick && back === 1, "it goes with the work and hands its focus on");
  sb.recProgress("recConverting")(7);
  check(parts[0] === "Working… " && parts[1].textContent === "7s" && attrs["aria-hidden"] === "true", "only the seconds are hidden from screen readers");
  check(!/recStatus\.onclick/.test(capture), "no click handler sits on the status text");
});

later(async () => {
  const log = [], timers = [];
  const from = capture.indexOf("    const tick = () => {");
  const body = capture.slice(from, capture.indexOf("    tick();", from) + 11);
  run(`let n = 2; ${body}`, {
    recCountdownTimer: 0, toast: (m) => log.push(m), hideToast: () => log.push("hide"), startNow: () => log.push("start"),
    t: () => "in {n}", cancelRecCountdown() {}, setTimeout: (fn) => { timers.push(fn); return 1; },
  });
  while (timers.length) timers.shift()();
  check(log.join() === "in 2,in 1,hide,start", `the countdown clears its notice before the start (got ${log.join()})`);
});

for (const [name, close] of [["pickHistory", "closePickHistoryPop"], ["ocrMenu", "closeOcrMenu"]]) {
  check(read("main.js").split(`${name}Open()) {`).length === 3 && read("main.js").includes(`captureUi.${close}()`), `${name}: Tab stays inside and Escape closes it`);
}
check(/focusRecMore = bindMenuArrows\(recMorePop\)/.test(capture) && /focusPickHistory = bindMenuArrows\(pickHistoryPop\)/.test(capture)
  && /menuitem"\]:not\(\.hidden\):not\(:disabled\)/.test(capture), "both menus open on their first entry that can be used");

(async () => {
  await Promise.all(pending);
  for (const p of problems) console.log("FAIL " + p);
  console.log(problems.length ? `${problems.length} problem(s)` : "capture_fixes_check: clean");
  process.exit(problems.length ? 1 : 0);
})();
