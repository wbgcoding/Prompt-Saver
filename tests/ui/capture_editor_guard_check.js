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

const rec = (answer) => press('$("rec-modal-yes").addEventListener("click", () => {', (b) => extractBlock(src, "function recActionBusy() {") + b + ");",
  (calls) => ({
    pendingRecPath: "a.mp4", recTakeKey: "1", recSavedOrAttached: false, recSaveBusy: false, recSaveAsBusy: false, recCopyBusy: false, recEditBusy: false,
    keepRecParts: () => calls.push("parts"), closeRecModal: () => calls.push("close"), invoke: async () => {},
  }), answer);
const ocr = (answer) => press('$("ocr-modal-create").addEventListener("click", () => {', (b) => b + ");",
  (calls) => ({ closeOcrModal: () => calls.push("close") }), answer);
// "Keep as button" in the screenshot editor: its real click handler with the real actions, so the
// question is asked while the editor still holds the picture.
function keep(answer) {
  const calls = [];
  let click = null;
  const session = read("snipEditorSession.js");
  const gate = src.match(/^ *beforeKeep: .*$/m)?.[0] || "";
  const sb = {
    $: () => ({ addEventListener: (_, fn) => { click = fn; } }),
    confirmDiscardOrProceed: (go) => { calls.push("ask"); if (answer) go(); },
    openModal: () => calls.push("open"), t: (k) => k, pendingSnipName: "", errToast() {},
    blobToDataUrl: async () => "data:image/png;base64,x", SE: { img: {} },
    snipEditApply: (after) => { calls.push("close"); after("blob"); },
  };
  run(`var actions = { ${gate}\n ${extractBlock(src, "keep: (dataUrl) => {")} };`, sb);
  sb.SE.actions = sb.actions;
  run(extractBlock(session, '$("snip-edit-keep").addEventListener("click", () => {') + ");", sb);
  click();
  return new Promise((r) => setTimeout(() => r(calls.join()), 0));
}

check(rec(true).calls === "ask,parts,close,open", `recording result asks, then opens (got ${rec(true).calls})`);
const kept = rec(false);
check(kept.calls === "ask", `a declined question leaves the recording result open (got ${kept.calls})`);
check(kept.sb.recSavedOrAttached === false, "a declined question does not count the recording as saved");
check(ocr(true).calls === "ask,close,open", `text result asks, then opens (got ${ocr(true).calls})`);
check(ocr(false).calls === "ask", `a declined question leaves the text result open (got ${ocr(false).calls})`);
(async () => {
  const taken = await keep(true);
  check(taken === "ask,close,open", `screenshot keep asks before the editor closes, then opens (got ${taken})`);
  const declined = await keep(false);
  check(declined === "ask", `a declined question leaves the screenshot editor open (got ${declined})`);

  // A file that is still loading does not take the editor over from a screenshot made meanwhile.
  for (const answer of [false, true]) {
    const log = [];
    let loaded;
    let active = false;
    const sb = {
      flag: () => true, t: (k) => k, toast() {}, errToast() {}, snipCaptureGen: 0,
      pendingSnipPath: "", pendingSnipName: "", pendingSnipStem: "", pendingSnipOriginDir: "", snipEditActions: {},
      invoke: () => new Promise((r) => { loaded = r; }),
      snipEditState: () => ({ active }),
      snipEditRequestClose: async (o) => { log.push(o?.replacing ? "ask" : "close"); return answer; },
      snipEditOpen: () => log.push("open"),
    };
    run(`${extractBlock(src, "async function openExternalFileInEditor(existingPath) {")}
      async ${extractBlock(src, "function openImageFileInEditor(res) {")}`, sb);
    const opening = sb.openExternalFileInEditor("C:/big.png");
    await new Promise((r) => setTimeout(r, 0));
    active = true; // the screenshot's editor opened while the file was read
    loaded({ kind: "image", data_url: "data:image/png;base64,x", name: "big.png" });
    await opening;
    await new Promise((r) => setTimeout(r, 0));
    const want = answer ? "ask,open" : "ask";
    check(log.join() === want, `a late file over a newer screenshot, answer ${answer}: ${log.join()} (want ${want})`);
    check(sb.snipCaptureGen === (answer ? 1 : 0), "a declined file leaves the screenshot's capture number alone");
  }

  for (const p of problems) console.log("FAIL " + p);
  console.log(problems.length ? `${problems.length} problem(s)` : "capture_editor_guard_check: clean");
  process.exit(problems.length ? 1 : 0);
})();
