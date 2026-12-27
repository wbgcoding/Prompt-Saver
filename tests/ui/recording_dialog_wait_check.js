// The recording result dialog and the prompt editor while an answer is on its way (real extracted
// sources in node vms): closing during a hand-over to the video editor keeps the file, a double
// click on stop opens no new recording, the preview of the take before falls silent, a refused
// shortcut leaves the stored one, an empty rotation points at its first entry, a missing PDF page
// keeps page and picture together, and a locked chain step names no placeholders.
// Run:  node tests/ui/recording_dialog_wait_check.js      Exit: 0 = clean, 1 = problems.
// UI_CHECK_DIR points it at another copy of ui/.
const { read, extractBlock, problems, check, later, pending, run } = require("./main_window_fixes_lib.js");

const capture = read("capture.js");
const session = read("editorSession.js");
const tick = () => new Promise((r) => setTimeout(r, 0));
const list = (...on) => {
  const set = new Set(on);
  return { add: (...c) => c.forEach((x) => set.add(x)), remove: (...c) => c.forEach((x) => set.delete(x)), toggle: (c, v) => (v ? set.add(c) : set.delete(c)), contains: (c) => set.has(c) };
};

later(async () => {
  for (const answer of [true, false]) {
    const calls = [];
    let reply;
    const media = { classList: list(), pause() {}, removeAttribute() {}, load() {} };
    const sb = run(
      "let recSaveBusy = false, recSaveAsBusy = false, recCopyBusy = false; let recCloseAsking = -1;\n"
        + (capture.match(/^ *let recEditBusy.*$/m)?.[0] || "") + "\n"
        + extractBlock(capture, "function recActionBusy()") + "\n" + extractBlock(capture, "async function discardRecFile(")
        + "\n" + extractBlock(capture, "async function closeRecModal()") + "\n" + extractBlock(capture, "async function editRecTake()")
        + "\nconst recActions = new Set();\n" + extractBlock(capture, "function trackRecAction(")
        + "\nthis.edit = () => trackRecAction(editRecTake()); this.close = closeRecModal;",
      {
        recGen: 1, recTakeKey: "k", pendingRecPath: "a.mp4", recSavedOrAttached: false, recCopiedNotSaved: false, recLateOutput: "",
        recWork: Promise.resolve(), recProgressOff: null, recModal: media, recPreview: media, recStatus: { classList: list() },
        setRecActionsBusy() {}, closeRecMorePop() {}, setPendingRec(p) { sb.pendingRecPath = p; }, keepRecParts: async () => {},
        recordToolUsage() {}, errToast() {}, toast() {}, t: (k) => k, confirmDialog: async () => true, renderRecFolder() {},
        openVideoEditor: () => new Promise((r) => { reply = r; }),
        invoke: async (cmd) => { calls.push(cmd); return null; },
      });
    sb.edit();
    sb.close();
    await tick();
    const thrown = () => calls.filter((c) => c === "discard_recording_file").length;
    check(thrown() === 0 && !calls.includes("release_recording_take"), "closing during the hand-over throws the recording away");
    reply(answer);
    await tick(); await tick();
    check(thrown() === (answer ? 0 : 1), `editor answered ${answer}: discarded ${thrown()} time(s)`);
    check(sb.pendingRecPath === "", `editor answered ${answer}: the dialog stays open`);
  }
});

later(async () => {
  for (const live of [true, false]) {
    const calls = [];
    const waits = [];
    const start = capture.indexOf("  const recordBtnActive");
    const code = capture.slice(start, capture.indexOf('  onControl("record-btn"', start));
    const button = { classList: list("is-recording") };
    const sb = run(code + "\nthis.press = startOrStopRecording;", {
      $: () => button, setRecordBtnState: () => button.classList.remove("is-recording"),
      recCountdownTimer: 0, cancelRecCountdown() {}, hideToast() {}, errToast() {},
      invoke: (cmd) => {
        calls.push(cmd);
        // The session is gone for the second question: the first click has taken it.
        if (cmd === "recording_status") return Promise.resolve(live && calls.length === 1 ? { ms: 1 } : null);
        return cmd === "stop_recording" ? new Promise((r) => waits.push(r)) : Promise.resolve();
      },
    });
    const first = sb.press();
    await tick();
    if (live) await sb.press();
    waits.forEach((r) => r());
    await first;
    const want = live ? "recording_status,stop_recording" : "recording_status,open_recorder";
    check(calls.join() === want, `record button, session ${live ? "running, double click" : "gone"}: ${calls.join()}`);
  }
});

later(async () => {
  const log = [];
  const body = extractBlock(capture, "async function openRecModal(");
  const sb = run(body, {
    setPendingRec() {}, recLateOutput: "", recSavedOrAttached: false, recCopiedNotSaved: false, recGen: 1, settings: { ui_texts: {} },
    recPreview: { classList: list(), pause: () => log.push("pause"), removeAttribute: () => log.push("empty"), load: () => log.push("load") },
    requestFfmpegDownload: async () => true, t: (k) => k, errToast() {}, setRecActionsBusy() {}, renderRecFolder() {},
    $: () => ({ classList: list() }), flag: () => false, recModal: { classList: list() }, normRecFormat: () => "webm", showRecErrorDetails() {},
    convertRecording: async () => { log.push("convert"); },
  });
  await sb.openRecModal("b.mp4", false);
  check(log.join() === "pause,empty,load,convert", `the take before plays on under a conversion: ${log.join()}`);
});

// The real save with a scripted backend.
async function save(state, backend, rotating) {
  const seen = { focus: 0, error: "", sent: 0 };
  const entry = { focus: () => { seen.focus++; } };
  const sb = run(
    extractBlock(session, "function pointAtMissing(") + "\n"
      + (session.includes("function focusEditorText(") ? extractBlock(session, "function focusEditorText(") : "") + "\n"
      + extractBlock(read("hotkeys.js"), "function setPromptHotkey(") + "\n" + extractBlock(session, "async function confirmModal(").replace("export ", ""),
    {
      modalState: state, modalSaving: false, modalSession: 1, filePreviewPending: null, voiceState: "idle", voiceTargetEl: null,
      modal: { name: { value: "n", focus() {} }, text: { value: "x" }, confirm: { focus() {} }, rotateEntries: { querySelector: () => entry } },
      $: () => ({ classList: list("hidden") }), editorLocked: () => false, commitTagInput() {}, focusModalText() {},
      rotationUiOn: () => rotating, rotationActive: () => rotating, editorTexts: () => ["", ""], hasEmptyVarToken: () => false,
      editorValues: () => ({ name: "n", text: rotating ? "" : "x", hotkey: state.hotkey || "" }), saveEdit: backend, invoke: backend,
      HOTKEY_ERRORS: { taken: "k" }, hotkeyMessage: () => "taken", failToast() {}, errToast() {}, t: (k) => k,
      renderPromptHotkey() {}, showHotkeyError: (m) => { seen.error = m; }, inputEl: {},
    });
  await sb.confirmModal();
  return { seen, state };
}

later(async () => {
  for (const mode of ["create", "edit"]) {
    const { seen } = await save({ mode, textOpened: "was" }, async () => { throw new Error("nothing may be saved"); }, true);
    check(seen.focus === 1, `${mode}: saving an empty rotation focused its first entry ${seen.focus} time(s)`);
  }
  const refuse = async () => { throw "taken"; };
  const edited = await save({ mode: "edit", hotkey: "Ctrl+B", hotkeyPaste: "copy", base: { hotkey: "Ctrl+A", hotkeyPaste: "paste" } }, refuse, false);
  check(edited.state.hotkey === "Ctrl+A" && edited.state.hotkeyPaste === "paste" && edited.seen.error === "taken",
    `a refused shortcut leaves "${edited.state.hotkey}" (${edited.state.hotkeyPaste}) instead of the stored one`);
  const fresh = await save({ mode: "create", hotkey: "Ctrl+B", hotkeyPaste: "" }, refuse, false);
  check(fresh.state.hotkey === "", "a refused shortcut stays in a new prompt");
});

later(async () => {
  const bind = read("editorBind.js");
  const code = extractBlock(bind, 'modal.pdfPage.addEventListener("change", async () => {') + ");";
  for (const [data, page, image, toasts] of [["data:3", 2, "data:3", 0], ["", 0, "data:1", 1]]) {
    let handler, told = 0;
    const state = { filePath: "a.pdf", pdfPage: 0, image: "data:1" };
    const field = { value: "3", addEventListener: (_, fn) => { handler = fn; } };
    run(code, {
      replacing: null, modal: { pdfPage: field, img: { src: "data:1" } }, modalState: state, modalSession: 1, previewReq: 0,
      loadFilePreview: async () => data, trackFilePreview() {}, failToast: () => { told++; }, t: (k) => k,
    });
    await handler();
    check(state.pdfPage === page && state.image === image && told === toasts && field.value === String(page + 1),
      `PDF page 3 ${data ? "drawn" : "missing"}: page ${state.pdfPage + 1}, field ${field.value}, picture ${state.image}, ${told} notice(s)`);
  }
});

// The page number typed while a replaced file is still loading: the replacement settles first.
later(async () => {
  const bind = read("editorBind.js");
  const from = bind.indexOf("  let replacing = null;");
  const code = (from < 0 ? "" : "let replacing = null;\n")
    + extractBlock(bind, 'modal.replaceFile.addEventListener("click", async () => {') + ");\n"
    + extractBlock(bind, 'modal.pdfPage.addEventListener("change", async () => {') + ");";
  for (const path of ["new.pdf", "new.txt"]) {
    const on = {};
    const button = (name) => ({ value: "3", addEventListener: (_, fn) => { on[name] = fn; } });
    const state = { filePath: "old.pdf", pdfPage: 0, image: "data:old", mode: "edit", showImage: false };
    let first, synced = 0;
    run(code, {
      modal: { replaceFile: button("replace"), pdfPage: button("page"), img: {} }, modalState: state, modalSession: 1, previewReq: 0,
      withDialog: (fn) => fn(), invoke: async () => path, reportEditorFile() {}, mediaKind: () => "", PDF_EXT: /\.pdf$/i,
      loadFilePreview: (_, page = 0) => (page ? Promise.resolve("data:" + page) : new Promise((r) => { first = r; })),
      syncModalImageUi: () => { synced++; }, trackFilePreview() {}, failToast() {}, t: (k) => k,
    });
    const replaced = on.replace();
    await tick();
    const paged = on.page();
    await tick();
    const pdf = path.endsWith(".pdf");
    first(pdf ? "data:0" : "");
    await replaced; await paged;
    check(synced === 1, `${path}: the editor still shows the file before it was replaced`);
    check(state.image === (pdf ? "data:2" : "") && state.pdfPage === (pdf ? 2 : 0) && state.showImage === pdf,
      `${path}: picture "${state.image}", page ${state.pdfPage}, shown as picture ${state.showImage}`);
  }
});

later(async () => {
  const chain = read("chain.js");
  const make = () => {
    const el = { children: [], classList: list(), textContent: "", setAttribute() {}, addEventListener() {}, append(...c) { this.children.push(...c); }, appendChild(c) { this.children.push(c); } };
    Object.defineProperty(el, "innerHTML", { get: () => "", set: () => { el.children = []; } });
    return el;
  };
  const text = (el) => [el.textContent, ...el.children.map(text)].join(" ");
  const bar = make();
  const from = chain.indexOf("// Which confidential steps are locked");
  const code = (from < 0 ? "" : chain.slice(from, chain.indexOf("export function renderChainOverview"))).replace(/\/\/ The chain overview strip[\s\S]*$/, "")
    + extractBlock(chain, "function renderChainOverview(") + "\n" + extractBlock(chain, "function pruneChain(");
  const sb = run(code, {
    $: () => bar, document: { createElement: make }, chainMode: true, chainSel: ["a"], chainRaw: new Map([["a", "x"]]), chainTexts: new Map(),
    chainSecret: new Set(["a"]), prompts: [{ id: "a", name: "Name", secret: true }], t: (k) => k, setChainMode() {},
    chainVarReport: () => [{ needs: ["customer"], fills: [], missing: ["customer"] }], attachChainRow() {}, chainDrag: null, refreshChainUi() {}, pushChainClipboard() {},
  });
  sb.renderChainOverview();
  check(text(bar).includes("customer"), "an open confidential step names its placeholders");
  sb.prompts = [{ id: "a", name: "Name", secret: true, locked: true }];
  sb.pruneChain();
  check(!text(bar).includes("customer") && text(bar).includes("Name"), "a locked confidential step still names its placeholders");
});

const finished = require("../finish_guard.js")();
(async () => {
  await Promise.all(pending);
  finished();
  for (const p of problems) console.log("FAIL " + p);
  console.log(problems.length ? `recording_dialog_wait_check: ${problems.length} problem(s)` : "recording_dialog_wait_check: ok");
  process.exit(problems.length ? 1 : 0);
})();
