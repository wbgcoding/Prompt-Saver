// A second recording result arriving while the result dialog still shows an undecided take
// (ui/capture.js): the earlier take is saved like a plain Save after its running work ended,
// never orphaned; a decided or closed dialog is left alone.
// Runs the real extracted source in a node vm. Run:  node tests/rec_handoff_check.js
const vm = require("vm");
const src = require("./ui_sources.js").mainWindowSource().replace(/\r\n/g, "\n");

function extractBlock(marker) {
  const start = src.indexOf(marker);
  if (start === -1) throw new Error(`could not find ${marker} (source text changed?)`);
  const braceStart = src.indexOf("{", start);
  let depth = 0;
  for (let i = braceStart; i < src.length; i++) {
    if (src[i] === "{") depth++;
    else if (src[i] === "}" && --depth === 0) return src.slice(start, i + 1);
  }
  throw new Error(`unbalanced braces extracting ${marker}`);
}

const problems = [];
const check = (label, actual, expected) => {
  const a = JSON.stringify(actual), e = JSON.stringify(expected);
  if (a !== e) problems.push(`${label}: got ${a}, expected ${e}`);
};

function sandbox(over) {
  const sb = Object.assign({
    calls: [], toasts: [], errs: [],
    recModal: { classList: { contains: () => sb.hidden } }, hidden: false,
    pendingRecPath: "C:/rec/first.mp4", recSavedOrAttached: false, recGen: 3,
    recWork: Promise.resolve(), recActions: new Set(), recSaveBusy: false, recCloseAsking: -1,
    recTakeKey: "C:/rec/first-last.mp4", partCalls: [],
    invoke: async (cmd, args) => {
      if (cmd === "save_recording_parts") { sb.partCalls.push(args); return [2, 0]; }
      sb.calls.push([cmd, args.srcPath]);
      return "C:/saved/first.mp4";
    },
    toast: (m) => sb.toasts.push(m), failToast: (m) => sb.toasts.push(m), errToast: (e) => sb.errs.push(String(e)), t: (k) => k,
  }, over || {});
  vm.createContext(sb);
  vm.runInContext("var recHandoff = Promise.resolve(), recStopNote = globalThis.recStopNote || '';" + extractBlock("function trackRecAction(work) {") + extractBlock("function besideStopNote(msg) {") + extractBlock("async function keepRecParts(besideSaveAs, take = recTakeKey) {") + extractBlock("async function keepUndecidedRecording() {"), sb);
  return sb;
}

// The result dialog with its real Close, Save, Save as, Copy and "keep as button" code; the backend
// call of a running action is held until release().
function dialogSandbox() {
  let release;
  const held = new Promise((r) => { release = r; });
  const el = { classList: { add: (c) => { if (c === "hidden") sb.hidden = true; }, remove() {} }, pause() {}, removeAttribute() {}, load() {} };
  const handlers = {};
  const sb = sandbox({
    recCopiedNotSaved: false, recLateOutput: "", recProgressOff: null, recModal: { classList: { add: () => { sb.hidden = true; }, contains: () => sb.hidden } },
    recPreview: el, recStatus: el, closeRecMorePop() {}, setRecActionsBusy() {}, adoptRecPath(p) { if (p) sb.pendingRecPath = p; },
    setPendingRec(p) { sb.pendingRecPath = p; }, keepRecParts: async () => {}, asked: 0, answer: false,
    confirmDialog: async () => { sb.asked += 1; return sb.answer; }, confirmDiscardOrProceed: (go) => go(), openFileCreate: (p) => sb.calls.push(["create", p]),
    $: (id) => ({ addEventListener: (_, fn) => { handlers[id] = fn; } }),
    invoke: async (cmd, args) => {
      sb.calls.push([cmd, args && (args.srcPath || args.path)]);
      if (cmd === "save_recording_now" || cmd === "save_recording_as") { await held; return "D:/saved/first.mp4"; }
      if (cmd === "copy_recording_to_clipboard") { await held; return ["D:/clip/first.mp4", true]; }
      return null;
    },
  });
  vm.runInContext("var recSaveBusy = false, recSaveAsBusy = false, recCopyBusy = false, recEditBusy = false;"
    + extractBlock("function recActionBusy() {") + extractBlock("async function discardRecFile(file) {")
    + extractBlock("async function closeRecModal() {")
    + extractBlock("async function saveRecNow() {") + extractBlock("async function saveRecAs() {")
    + extractBlock("async function copyRecToClipboard() {")
    + extractBlock('$("rec-modal-yes").addEventListener("click", () => {') + ");", sb);
  return { sb, release, handlers };
}
const discards = (sb) => sb.calls.filter(([c]) => c.startsWith("discard_recording")).map(([c]) => c);

async function closeWhileSaving() {
  for (const action of ["saveRecNow", "saveRecAs"]) {
    const { sb, release } = dialogSandbox();
    sb.trackRecAction(sb[action]());
    const closing = [sb.closeRecModal(), sb.closeRecModal()]; // X pressed twice
    await new Promise((r) => setTimeout(r, 5));
    check(`closing during ${action} discards nothing`, discards(sb), []);
    check(`closing during ${action} keeps the dialog until it ends`, sb.hidden, false);
    release();
    await Promise.all(closing);
    check(`${action} then close keeps the file and closes`, [discards(sb), sb.hidden], [[], true]);
  }
  {
    const { sb, release } = dialogSandbox();
    sb.trackRecAction(sb.copyRecToClipboard());
    const closing = sb.closeRecModal();
    await new Promise((r) => setTimeout(r, 5));
    check("closing during a copy discards nothing", discards(sb), []);
    release();
    await closing;
    check("after a copy the close asks first and a refusal keeps the file", [sb.asked, discards(sb), sb.hidden], [1, [], false]);
    await sb.closeRecModal();
    check("a refused close can be asked again", sb.asked, 2);
  }
  {
    // X pressed twice during a copy: one question, not two on top of each other.
    const { sb, release } = dialogSandbox();
    let answer;
    sb.confirmDialog = () => { sb.asked += 1; return new Promise((r) => { answer = r; }); };
    sb.trackRecAction(sb.copyRecToClipboard());
    const closing = [sb.closeRecModal(), sb.closeRecModal()];
    release();
    await new Promise((r) => setTimeout(r, 5));
    check("two closes during a copy ask once", sb.asked, 1);
    answer(false);
    await Promise.all(closing.map((c) => Promise.race([c, new Promise((r) => setTimeout(r, 20))])));
  }
  {
    // A new take is saving the undecided one: a close waits for that save and discards nothing.
    const { sb, release } = dialogSandbox();
    const keeping = sb.keepUndecidedRecording();
    await new Promise((r) => setTimeout(r, 5));
    const closing = sb.closeRecModal();
    await new Promise((r) => setTimeout(r, 5));
    check("closing while the take is being kept discards nothing", [discards(sb), sb.hidden], [[], false]);
    release();
    await Promise.all([keeping, closing]);
    check("the kept take survives the close", [discards(sb), sb.hidden], [[], true]);
  }
  {
    // The discard question is open while a new take saves the old one: a yes comes too late.
    const { sb, release } = dialogSandbox();
    let answer;
    sb.recCopiedNotSaved = true;
    sb.confirmDialog = () => new Promise((r) => { answer = r; });
    const closing = sb.closeRecModal();
    await new Promise((r) => setTimeout(r, 5));
    const keeping = sb.keepUndecidedRecording();
    await new Promise((r) => setTimeout(r, 5));
    answer(true);
    await closing;
    check("a late yes leaves the file being saved alone", discards(sb), []);
    release();
    await keeping;
  }
  {
    const { sb, release, handlers } = dialogSandbox();
    sb.trackRecAction(sb.saveRecNow());
    handlers["rec-modal-yes"]();
    check("keep as button waits for a running save", sb.calls.filter(([c]) => c === "create"), []);
    release();
  }
  {
    const { sb } = dialogSandbox();
    await sb.closeRecModal();
    check("a plain discard still discards", discards(sb), ["discard_recording_file", "discard_recording_parts"]);
  }
}

// A failed action keeps the dialog and the take for the close that waited for it, one action at a
// time runs, and a discard that did not happen is told.
async function failuresAndGuards() {
  for (const [action, command] of [["saveRecNow", "save_recording_now"], ["saveRecAs", "save_recording_as"], ["copyRecToClipboard", "copy_recording_to_clipboard"]]) {
    const { sb } = dialogSandbox();
    let fail;
    sb.invoke = (cmd) => { sb.calls.push([cmd]); return cmd === command ? new Promise((_, no) => { fail = no; }) : Promise.resolve(null); };
    sb.trackRecAction(sb[action]());
    const closing = sb.closeRecModal();
    await new Promise((r) => setTimeout(r, 5));
    fail("disk full");
    await closing;
    check(`a failed ${action} keeps the take`, [discards(sb), sb.hidden, sb.calls.filter(([c]) => c === "release_recording_take").length], [[], false, 0]);
    check(`a failed ${action} leaves its error on screen`, [sb.errs, sb.toasts], [["disk full"], []]);
  }
  {
    const { sb, release } = dialogSandbox();
    sb.trackRecAction(sb.saveRecNow());
    sb.trackRecAction(sb.saveRecAs());
    sb.trackRecAction(sb.copyRecToClipboard());
    check("a running save holds off Save as and Copy", sb.calls.map(([c]) => c), ["save_recording_now"]);
    release();
  }
  {
    const { sb } = dialogSandbox();
    sb.invoke = async (cmd) => { if (cmd === "discard_recording_file") throw "recording-not-discarded"; return null; };
    await sb.closeRecModal();
    check("a failed discard says so", sb.toasts, ["recDiscardFailed"]);
    const gone = dialogSandbox().sb;
    await gone.closeRecModal();
    check("a file already gone says nothing", gone.toasts, []);
  }
  {
    const buttons = {};
    const sb = { REC_ACTION_IDS: ["rec-modal-save", "rec-modal-copy"], recSavedOrAttached: true, $: (id) => (buttons[id] ??= {}) };
    vm.createContext(sb);
    vm.runInContext(extractBlock("function setRecActionsBusy(busy) {"), sb);
    sb.setRecActionsBusy(false);
    check("a saved take disables Save", [buttons["rec-modal-save"].disabled, buttons["rec-modal-copy"].disabled], [true, false]);
  }
}

// The toasts of a finished recording, as the event handler raises them (one toast element: the last
// one is what stays on screen).
async function capturedToasts(payload) {
  let handler = null;
  const toasts = [];
  const sb = {
    onCapture: (_, fn) => { handler = fn; }, setRecordBtnState() {}, toast: (m) => toasts.push(m), failToast: (m) => toasts.push(m), t: (k) => k,
    flag: () => true, requestAnimationFrame: (f) => f(), setTimeout() {}, settings: {}, invoke: async () => {},
  };
  vm.createContext(sb);
  vm.runInContext(extractBlock('onCapture("recording-captured", async (e) => {') + ");", sb);
  await handler({ payload: { path: "", ...payload } });
  return toasts;
}

const finished = require("./finish_guard.js")();
(async () => {
  await closeWhileSaving();
  await failuresAndGuards();
  for (const [reason, message] of [["low-disk-space", "recDiskStoppedMsg"], ["max-limit-reached", "recStoppedByLimit"],
    ["capture-source-lost", "recSourceLost"], ["disk full", "recEncodeError"]]) {
    for (const note of ["window", "monitor"]) {
      check(`${reason} with a ${note} canvas note keeps the stop reason on screen`,
        await capturedToasts({ encode_error: reason, canvas_note: note, resize_crop_at_ms: 4000 }), [message]);
    }
  }
  check("a normal take still names its window canvas", await capturedToasts({ canvas_note: "window" }), ["recCanvasFallbackWindow"]);
  check("a normal take still offers the crop notice", await capturedToasts({ resize_crop_at_ms: 4000 }), ["recCropNoticeMsg"]);
  {
    // The first take's conversion is still running: it is saved only after that finished.
    let release;
    const sb = sandbox({ recWork: new Promise((r) => { release = r; }) });
    const done = sb.keepUndecidedRecording();
    await Promise.resolve();
    check("undecided take waits for its running work", sb.calls, []);
    release();
    await done;
    check("undecided take is saved as a plain save", sb.calls, [["save_recording_now", "C:/rec/first.mp4"]]);
    check("saved note shown", sb.toasts, ["recContinuePartsSaved", "recPrevSaved"]);
    check("marked decided", sb.recSavedOrAttached, true);
    // The new take was cut short: its reason stays readable beside the note.
    const cut = sandbox({ recStopNote: "recSourceLost" });
    await cut.keepUndecidedRecording();
    check("the saved note keeps the stop reason", cut.toasts.at(-1), "recSourceLost recPrevSaved");
    // The displaced take's extra parts go with it, named by its own take key.
    check("displaced take's parts are saved with it", sb.partCalls, [{ besideSaveAs: false, take: "C:/rec/first-last.mp4" }]);
  }
  {
    const sb = sandbox({ recSavedOrAttached: true });
    await sb.keepUndecidedRecording();
    check("already saved or attached: untouched", [sb.calls, sb.partCalls], [[], []]);
  }
  {
    const sb = sandbox({ hidden: true });
    await sb.keepUndecidedRecording();
    check("closed dialog: untouched", [sb.calls, sb.partCalls], [[], []]);
  }
  {
    // The user closed the dialog while the work ran: the close owns the take.
    let release;
    const sb = sandbox({ recWork: new Promise((r) => { release = r; }) });
    const done = sb.keepUndecidedRecording();
    sb.recGen = 4;
    release();
    await done;
    check("closed while waiting: untouched", [sb.calls, sb.partCalls], [[], []]);
  }
  {
    const sb = sandbox({ invoke: async () => { throw "disk full"; } });
    await sb.keepUndecidedRecording();
    check("failed save: error shown, no saved note", [sb.errs, sb.toasts], [["disk full"], []]);
    check("failed save: no parts moved", sb.partCalls, []);
  }
  {
    // The new dialog's take key is set only after the displaced take was saved with its own key,
    // and a parts save reads the key when it starts (a later swap cannot redirect it).
    const m = src.match(/const mine = recHandoff[\s\S]*?await keepUndecidedRecording\(\);([\s\S]*?)recWork = openRecModal/);
    check("result handler sets the new take key after the handoff", !!m && /recTakeKey = path;/.test(m[1]), true);
    const keep = extractBlock("async function keepRecParts(besideSaveAs, take = recTakeKey) {");
    check("parts save takes the key as an argument that defaults to the current one", /await invoke\("save_recording_parts", \{ besideSaveAs, take \}\)/.test(keep), true);
    const discard = src.match(/invoke\("discard_recording_parts"[^)]*\)/);
    check("discard names the take", !!discard && discard[0].includes("take"), true);
  }
  {
    // A new take arrives while the "discard after copy" question is open: confirming it must not
    // close the dialog or discard anything of the new take (the old one was already kept).
    let answer;
    const el = () => ({ classList: { add() {}, remove() {} }, pause() {}, removeAttribute() {}, load() {} });
    const sb = {
      calls: [], toasts: [],
      pendingRecPath: "C:/rec/first.mp4", recTakeKey: "C:/rec/first-last.mp4",
      recSavedOrAttached: false, recCopiedNotSaved: true, recGen: 3, recLateOutput: "", recSaveBusy: false, recSaveAsBusy: false, recCopyBusy: false, recEditBusy: false, recCloseAsking: -1,
      recWork: Promise.resolve(), recProgressOff: null,
      recModal: el(), recPreview: el(), recStatus: { classList: { remove() {} }, onclick: null },
      confirmDialog: () => new Promise((r) => { answer = r; }),
      invoke: async (cmd, args) => { sb.calls.push([cmd, args && (args.path || args.take)]); return null; },
      closeRecMorePop() {}, setPendingRec(p) { sb.pendingRecPath = p; },
      toast: (m) => sb.toasts.push(m), failToast: (m) => sb.toasts.push(m), t: (k) => k,
    };
    vm.createContext(sb);
    vm.runInContext(extractBlock("function recActionBusy() {") + extractBlock("async function discardRecFile(file) {") + extractBlock("async function closeRecModal() {"), sb);
    const done = sb.closeRecModal();
    await Promise.resolve();
    sb.pendingRecPath = "C:/rec/second.mp4";
    sb.recTakeKey = "C:/rec/second-last.mp4";
    answer(true);
    await done;
    check("new take during the close question: nothing discarded", sb.calls, []);
    check("new take during the close question: dialog stays on the new take", sb.pendingRecPath, "C:/rec/second.mp4");
    // Same question with no new take: the close goes ahead and discards that take.
    sb.calls = []; sb.recCopiedNotSaved = true;
    const again = sb.closeRecModal();
    await Promise.resolve();
    answer(true);
    await again;
    check("confirmed close without a new take discards it", sb.calls.filter(([c]) => c.startsWith("discard")).map((c) => c[1]), ["C:/rec/second.mp4", "C:/rec/second-last.mp4"]);
  }
  {
    // Save / Save as / Edit still running when the next take opens its dialog: the new take is
    // never adopted into, marked by or closed by the old action; only the old take's own parts
    // are finished.
    const handlers = (over) => {
      const sb = Object.assign({
        pendingRecPath: "C:/rec/a.mp4", recSavedOrAttached: false, recGen: 3, recTakeKey: "A-last",
        recSaveBusy: false, recSaveAsBusy: false, recCopyBusy: false, recEditBusy: false, recCopiedNotSaved: false,
        partCalls: [], adopted: [], toasts: [], errs: [], closed: 0, gate: null,
        adoptRecPath: (p) => sb.adopted.push(p), recordToolUsage() {}, closeRecModal: () => { sb.closed++; },
        openVideoEditor: () => sb.gate, setRecActionsBusy() {},
        invoke: async (cmd, args) => {
          if (cmd === "save_recording_parts") { sb.partCalls.push(args); return [1, 0]; }
          if (cmd === "copy_recording_to_clipboard") { await sb.gate; return ["C:/rec/a-copy.mp4", true]; }
          await sb.gate;
          return "C:/saved/a.mp4";
        },
        toast: (m) => sb.toasts.push(m), failToast: (m) => sb.toasts.push(m), errToast: (e) => sb.errs.push(String(e)), t: (k) => k,
      }, over || {});
      vm.createContext(sb);
      vm.runInContext(extractBlock("function recActionBusy() {") + extractBlock("async function keepRecParts(besideSaveAs, take = recTakeKey) {") + extractBlock("async function saveRecNow() {") + extractBlock("async function saveRecAs() {") + extractBlock("async function editRecTake() {") + extractBlock("async function copyRecToClipboard() {"), sb);
      return sb;
    };
    const swap = (sb) => { sb.recGen = 4; sb.recTakeKey = "B-last"; sb.pendingRecPath = "C:/rec/b.mp4"; };
    for (const [name, fn, besideSaveAs, edit] of [["Save", "saveRecNow", false], ["Save as", "saveRecAs", true], ["Edit", "editRecTake", false, true]]) {
      let release;
      const sb = handlers({ gate: new Promise((r) => { release = r; }) });
      if (edit) sb.gate = sb.gate.then(() => true);
      const done = sb[fn]();
      await Promise.resolve();
      swap(sb);
      release();
      await done;
      check(name + " superseded: new take's path not adopted", sb.adopted, []);
      check(name + " superseded: new take not marked decided", sb.recSavedOrAttached, false);
      check(name + " superseded: new take's dialog not closed", sb.closed, 0);
      check(name + " superseded: only the old take's parts are finished", sb.partCalls, [{ besideSaveAs, take: "A-last" }]);
    }
    {
      let release;
      const sb = handlers({ gate: new Promise((r) => { release = r; }) });
      const done = sb.copyRecToClipboard();
      await Promise.resolve();
      swap(sb);
      release();
      await done;
      check("Copy superseded: new take's path not replaced", [sb.adopted, sb.recCopiedNotSaved], [[], false]);
    }
    {
      const sb = handlers({ gate: Promise.resolve() });
      await sb.saveRecNow();
      check("Save without a new take: adopted, marked, parts of its own take", [sb.adopted, sb.recSavedOrAttached, sb.partCalls], [["C:/saved/a.mp4"], true, [{ besideSaveAs: false, take: "A-last" }]]);
    }
  }
  {
    // A new result arriving during Save as waits for the picker: a cancelled picker leaves the
    // take undecided and it is then saved like a plain Save; a finished Save leaves it alone.
    for (const outcome of ["cancelled", "saved"]) {
      let finish;
      const sb = sandbox();
      const running = new Promise((r) => { finish = r; });
      sb.recActions.add(running);
      running.then(() => sb.recActions.delete(running));
      const done = sb.keepUndecidedRecording();
      await Promise.resolve(); await Promise.resolve(); await Promise.resolve();
      check(outcome + ": waits for the running action", sb.calls, []);
      if (outcome === "saved") sb.recSavedOrAttached = true;
      finish();
      await done;
      check(outcome + " picker", sb.calls, outcome === "saved" ? [] : [["save_recording_now", "C:/rec/first.mp4"]]);
    }
  }
  for (const p of problems) console.log("FAIL", p);
  finished();
  console.log(problems.length ? `${problems.length} problem(s)` : "PASS");
  process.exit(problems.length ? 1 : 0);
})();
