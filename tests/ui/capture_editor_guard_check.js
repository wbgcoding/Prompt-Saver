// A capture result that opens the editor asks first when the editor holds unsaved work: the recording
// result's "use as new button", "create" in the text recognition result and the screenshot editor's
// "keep as button". Real extracted source of ui/capture.js in node vms.
// Run:  node tests/ui/capture_editor_guard_check.js      Exit: 0 = clean, 1 = problems.
// UI_CHECK_DIR points it at another copy of ui/.
const { read, extractBlock, problems, check, run } = require("./main_window_fixes_lib.js");

const src = read("capture.js");

// The handler with the given marker, a scripted answer to the unsaved-work question.
function press(marker, wrap, sandbox, answer) {
  const calls = [];
  let handler = null;
  const sb = {
    $: (id) => ({ value: "recognized", addEventListener: (_, fn) => { if (marker.includes(id)) handler = fn; } }),
    confirmDiscardOrProceed: (go) => { calls.push("ask"); if (answer) go(); },
    openModal: () => calls.push("open"), openFileCreate: () => calls.push("open"), t: (k) => k,
    ...sandbox(calls),
  };
  run(wrap(extractBlock(src, marker)), sb);
  (handler || sb.actions.keep)("data:image/png;base64,x");
  return { calls: calls.join(), sb };
}

const rec = (answer) => press('$("rec-modal-yes").addEventListener("click", () => {', (b) => b + ");",
  (calls) => ({
    pendingRecPath: "a.mp4", recTakeKey: "1", recSavedOrAttached: false, recSaveBusy: false, recSaveAsBusy: false, recCopyBusy: false,
    keepRecParts: () => calls.push("parts"), closeRecModal: () => calls.push("close"),
  }), answer);
const ocr = (answer) => press('$("ocr-modal-create").addEventListener("click", () => {', (b) => b + ");",
  (calls) => ({ closeOcrModal: () => calls.push("close") }), answer);
const keep = (answer) => press("keep: (dataUrl) => {", (b) => `var actions = { ${b} };`,
  () => ({ pendingSnipName: "" }), answer);

check(rec(true).calls === "ask,parts,close,open", `recording result asks, then opens (got ${rec(true).calls})`);
const kept = rec(false);
check(kept.calls === "ask", `a declined question leaves the recording result open (got ${kept.calls})`);
check(kept.sb.recSavedOrAttached === false, "a declined question does not count the recording as saved");
check(ocr(true).calls === "ask,close,open", `text result asks, then opens (got ${ocr(true).calls})`);
check(ocr(false).calls === "ask", `a declined question leaves the text result open (got ${ocr(false).calls})`);
check(keep(true).calls === "ask,open", `screenshot keep asks, then opens (got ${keep(true).calls})`);
check(keep(false).calls === "ask", `a declined question opens nothing (got ${keep(false).calls})`);

for (const p of problems) console.log("FAIL " + p);
console.log(problems.length ? `${problems.length} problem(s)` : "capture_editor_guard_check: clean");
process.exit(problems.length ? 1 : 0);
