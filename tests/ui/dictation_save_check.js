// Saving the editor while its last dictated phrase is still being transcribed: the save waits for
// it, and says so when it does not arrive in time. Real extracted sources in a vm.
// Run:  node tests/ui/dictation_save_check.js      Exit: 0 = clean, 1 = problems.
const { read, extractBlock, problems, check, pending, later, run } = require("./main_window_fixes_lib.js");

later(async () => {
  const session = read("editorSession.js"), dictation = read("dictation.js");
  const src = [
    "var filePreviewPending = null, modalSaving = false;",
    extractBlock(session, "async function finishDictation("),
    extractBlock(session, "async function confirmModal("),
    extractBlock(dictation, "async function voiceFinished("),
    read("editorSave.js").replace(/^import .*$/gm, "").replace(/^export /gm, ""),
  ].join("\n");
  for (const arrives of [true, false]) {
    const saved = [], toasts = [], labels = [];
    const field = () => ({ value: "", textContent: "Save", classList: { contains: () => false, add() {} }, addEventListener() {} });
    const modal = new Proxy({}, { get: (all, k) => all[k] || (all[k] = field()) });
    modal.name.value = "tile";
    modal.text.value = "first";
    const sb = {
      modal, modalSession: 1, voiceState: "listening", voiceToken: 7, voicePrev: null, voiceTargetEl: modal.text,
      VOICE_SAVE_WAIT_MS: arrives ? 5000 : 120, setTimeout,
      txt: () => "whisper",
      stopVoice() {
        labels.push(modal.confirm.textContent);
        if (arrives) setTimeout(() => { modal.text.value += " last"; sb.voiceState = "idle"; }, 80);
      },
      modalState: { mode: "edit", id: "1", iconPath: "" },
      t: (k) => k, toast: (m) => toasts.push(m), failToast: (m) => toasts.push(m), mediaKind: () => "",
      invoke: async (cmd, args) => { if (cmd === "update_prompt") saved.push(args); return cmd === "update_prompt" ? { id: "1" } : null; },
      syncModalImageUi() {}, commitTagInput() {}, editorLocked: () => false, rotationUiOn: () => false, rotationActive: () => false,
      hasEmptyVarToken: () => false, rotateState: new Map(), prompts: [], closeModal() { sb.modalState = null; },
      patchPromptTile: () => true, renderGrid: async () => {}, pollMissingFiles() {}, writeState: (write) => write(),
      libraryEl: { classList: { contains: () => true } }, flag: () => false, maybeShowSimilarHint() {},
    };
    run(src, sb);
    await sb.confirmModal();
    const what = arrives ? "phrase on the way" : "phrase that never comes";
    const text = arrives ? "first last" : "first";
    check(saved.length === 1 && saved[0].text === text, `${what}: saved ${saved.map((a) => a.text)}`);
    check(labels[0] === "voiceSaveWaiting" && modal.confirm.textContent === "Save", `${what}: the button does not show the wait`);
    check(toasts.includes("voiceEndMissing") === !arrives, `${what}: notices ${toasts}`);
  }
});
Promise.all(pending).then(() => {
  problems.forEach((p) => console.error("FAIL " + p));
  console.log(problems.length ? `${problems.length} problem(s)` : "dictation_save_check: ok");
  process.exit(problems.length ? 1 : 0);
});
