// Capture results and their menus (real extracted source of ui/capture.js in node vms): a shot whose
// editor is declined still tells that it was not copied or saved, text recognition from a screenshot
// counts as tool use and never replaces the user's own changes.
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

(async () => {
  await Promise.all(pending);
  for (const p of problems) console.log("FAIL " + p);
  console.log(problems.length ? `${problems.length} problem(s)` : "capture_fixes_check: clean");
  process.exit(problems.length ? 1 : 0);
})();
