// The vault locks while a question, a save, a dictation or a restore is still under way: nothing
// confidential is written afterwards, no typed or spoken text is lost, and no second password
// question piles up. Runs the real extracted sources in a vm; UI_CHECK_DIR points it at another
// copy of ui/.
// Run:  node tests/ui/vault_lock_check.js      Exit: 0 = clean, 1 = problems.
const { read, extractBlock, problems, check, run } = require("./main_window_fixes_lib.js");

const tick = () => new Promise((r) => setImmediate(r));
// The named functions of a module; one that does not exist yet is left out, so its checks fail
// by themselves.
const fns = (file, ...markers) => {
  const src = read(file);
  return markers.filter((m) => src.includes(m)).map((m) => extractBlock(src, m)).join("\n");
};
function between(file, from, to) {
  const src = read(file);
  const a = src.indexOf(from), b = src.indexOf(to, a);
  if (a === -1 || b === -1) throw new Error(`${file}: could not find (text changed?): ${from}`);
  return src.slice(a, b).replace(/^export /gm, "");
}
const node = (value = "") => ({
  value, textContent: value, selectionStart: value.length, selectionEnd: value.length, dropped: false,
  replaceChildren() { this.dropped = true; }, focus() {}, pause() {}, load() {}, removeAttribute() {},
  classList: { add() {}, remove() {}, toggle() {}, contains: () => false },
});

async function compareQuestion() {
  for (const gone of [false, true]) {
    const written = [], withdrawn = [];
    let answer;
    const sb = run(
      "var compareState = { prompts: [{ id: 's', secret: true }, { id: 'p' }] };\n"
        + between("management.js", "let takeSideBusy", "async function takeCompareSideRun")
        + "\n" + (read("management.js").match(/^let compareQuestion.*$/m)?.[0] || "") + "\n"
        + fns("management.js", "function closeCompareView("),
      {
        t: (k) => k, confirmDialog: () => new Promise((r) => { answer = r; }),
        takeCompareSideRun: async () => { written.push(1); }, withdrawDialog: (o) => withdrawn.push(o.message),
        hideRestoringFocus() {}, $: () => node(),
      });
    const done = sb.takeCompareSide({ id: "p", name: "Plain" }, { id: "s", secret: true });
    await tick();
    if (gone) sb.closeCompareView();
    answer(true);
    await done;
    check(written.length === (gone ? 0 : 1), `compare, view ${gone ? "closed" : "open"} at the answer: wrote ${written.length} time(s)`);
    if (gone) check(withdrawn.length === 1, "compare: closing the view leaves its question on screen");
  }
  // The dialog queue takes a question back, on screen or still waiting.
  const shown = [], answers = [];
  let cancel = null;
  const sb = run(
    between("dialog.js", "const dialogQueue", "// Themed yes/no dialog.")
      + "\nlet confirmCleanup = null;\n" + fns("dialog.js", "function dismissConfirm("),
    {
      setTimeout: (fn) => fn(),
      showConfirmDialog: (opts, onClosed) => new Promise((resolve) => {
        shown.push(opts.title);
        cancel = (v) => { cancel = null; onClosed(); resolve(v); };
        sb.hook(cancel);
      }),
      hook: () => {},
    });
  run("var hook = (c) => { confirmCleanup = c; };", sb);
  if (typeof sb.withdrawDialog !== "function") { check(false, "dialog: a question cannot be taken back"); return; }
  const a = { title: "a" }, b = { title: "b", input: {} }, c = { title: "c" };
  for (const o of [a, b, c]) sb.confirmDialog(o).then((v) => answers.push([o.title, v]));
  sb.withdrawDialog(b);
  await tick();
  check(shown.join() === "a" && JSON.stringify(answers) === '[["b",null]]', `dialog: a waiting question is taken back, got ${shown} ${JSON.stringify(answers)}`);
  sb.withdrawDialog(c);
  sb.withdrawDialog(a);
  await tick();
  check(answers.map((x) => x.join()).sort().join(";") === "a,false;b,;c,false" && shown.join() === "a", `dialog: taken back answers as Cancel, got ${JSON.stringify(answers)}`);
}

async function saveWhileLocking() {
  for (const [when, how] of [["question", "closed"], ["question", "covered"], ["preview", "covered"]]) {
    const calls = [];
    let covered = false;
    const lock = () => { if (how === "closed") sb.modalState = null; else covered = true; };
    const sb = run(fns("editorSession.js", "async function confirmModal("), {
      modalState: { mode: "create" }, modalSaving: false, modalSession: 1, voiceState: "idle", voiceTargetEl: null,
      editorLocked: () => covered, commitTagInput() {}, pointAtMissing() {}, rotationUiOn: () => false,
      filePreviewPending: when === "preview" ? { then: (ok) => { lock(); ok(); }, catch() { return this; } } : null,
      modal: { name: node("n"), text: node("{?}"), confirm: {} }, editorTexts: () => ["{?}"], hasEmptyVarToken: () => when === "question",
      confirmDialog: async () => { lock(); return true; }, t: (k) => k, focusModalText() {}, rotationActive: () => false,
      editorValues: () => { calls.push("values"); return {}; }, invoke: async (cmd) => { calls.push(cmd); throw "stop"; },
      errToast() {},
    });
    if (when === "preview") sb.filePreviewPending = { catch: async () => { lock(); } };
    let thrown = "";
    await sb.confirmModal().catch((e) => { thrown = String(e.message || e); });
    check(!thrown && !calls.length, `save, editor ${how} during the ${when}: went on (${calls.join()} ${thrown})`);
  }
}

// The prompt was deleted elsewhere and the vault locks under the question "save as a new one".
async function goneWhileLocking() {
  for (const opens of [true, false]) {
    const calls = [];
    const { sb } = editorWorld({ mode: "edit", secret: true, id: "s", rotateEntries: [] }, {
      modalSession: 1, filePreviewPending: null, pointAtMissing() {}, rotationUiOn: () => false, hasEmptyVarToken: () => false,
      editorTexts: () => ["x"], rotationActive: () => false, focusModalText() {}, t: (k) => k, errToast() {}, failToast() {},
      editorValues: () => ({}), modalSaveBase: {}, HOTKEY_ERRORS: {},
      saveEdit: async () => null, invoke: async (cmd) => { calls.push(cmd); if (cmd === "add_prompt") throw "stop"; return null; },
      confirmDialog: async () => { sb.lockOpenViews(); return true; },
      unlockEditor: async () => { if (opens) { sb.modal.text.value = sb.modalState.covered.text; delete sb.modalState.covered; } },
      ensureSecretVaultUnlocked: async () => opens,
    });
    run(GONE, sb);
    let thrown = "";
    await sb.askGone().catch((e) => { thrown = String(e.message || e); });
    check(!thrown, `deleted elsewhere, locked under the question: ${thrown}`);
    check(!!sb.modalState && !!sb.modalState.covered === !opens, `deleted elsewhere: the editor is ${sb.modalState ? "in the wrong state" : "gone with its text"}`);
    check((sb.retried || 0) === (opens ? 1 : 0), `deleted elsewhere: saved again ${sb.retried || 0} time(s)`);
  }
}
// The question's branch of confirmModal, its retry counted.
const GONE = (() => {
  const src = read("editorSession.js");
  const at = src.indexOf('if (!saved && modalState.mode === "edit") {');
  const body = extractBlock(src.slice(at), 'if (!saved && modalState.mode === "edit") {').replace("await confirmModal()", "globalThis.retried = 1");
  return "const saved = null, filePath = '', copyImage = false;\nglobalThis.askGone = async () => { " + body + " };";
})();

// A question that closes over a covered editor hands the focus to Unlock: its opener is hidden.
function questionOverCover() {
  const done = read("dialog.js").split("opener?.focus?.();")[1].split("onClosed?.();")[0];
  for (const [what, shown, active, want] of [["covered", {}, "body", 1], ["covered, opener outside", {}, "opener", 0], ["open", null, "opener", 0], ["open, opener gone", null, "body", 0]]) {
    let focused = 0;
    run(done, { $: () => ({ offsetParent: shown, focus: () => { focused++; } }), opener: "opener", document: { activeElement: active } });
    check(focused === want, `question over an editor, ${what}: Unlock focused ${focused} time(s), expected ${want}`);
  }
}

function coverFocus() {
  for (const where of ["editor", "nowhere", "dialog on top"]) {
    let focused = 0;
    const field = {}, button = {}, body = {};
    const unlock = { ...node(), focus: () => { focused++; } };
    const sb = run(fns("editorLock.js", "function wipeEditorText(", "function coverEditor("), {
      voiceState: "idle", voiceTargetEl: null, stopVoice() {}, dropLateVoice() {}, closeColorPop() {}, closeColorDotPop() {},
      closeTagSuggest() {}, assignMdLastText() {}, updateCaptionPreview() {}, updateLenCounter() {}, clearHistory() {}, setFace() {},
      modalState: { rotateEntries: [] },
      modal: {
        root: { contains: (x) => x === field }, text: node("a"), notesText: node(), caption: node(),
        rotateEntries: node(), rotateNext: node(), mdPreview: node(), img: node(),
      },
      document: { body, activeElement: { editor: field, nowhere: body, "dialog on top": button }[where] },
      $: () => unlock,
    });
    sb.coverEditor();
    const want = where === "dialog on top" ? 0 : 1;
    check(focused === want, `cover, focus ${where}: Unlock focused ${focused} time(s), expected ${want}`);
  }
}

async function oneUnlockQuestion() {
  let asked = 0, open = false;
  const answers = [];
  const sb = run(
    between("editorVault.js", "// Ensures the vault has", "// \"Recovery file last saved"),
    {
      invoke: async (cmd) => {
        if (cmd === "secret_vault_status") return { unlocked: open, configured: true, recovery: true };
        open = true;
        return null;
      },
      confirmDialog: () => { asked++; return new Promise((r) => answers.push(r)); },
      t: (k) => k, recoveryDateSuffix: () => "", renderGrid: async () => {}, errToast() {}, failToast() {},
    });
  const first = sb.ensureSecretVaultUnlocked(), second = sb.ensureSecretVaultUnlocked();
  await tick();
  check(asked === 1, `two quick presses ask for the password ${asked} times`);
  answers.forEach((r) => r("pw"));
  check((await Promise.all([first, second])).join() === "true,true", "both presses go on after the one answer");
  open = false;
  const third = sb.ensureSecretVaultUnlocked();
  await tick();
  check(asked === 2, "a later lock asks again");
  answers.at(-1)(null);
  check((await third) === false, "a declined question stays declined");
}

// The editor's close and lock paths, with the real wipe.
function editorWorld(state, extra = {}) {
  const log = [];
  const modal = {
    root: { ...node(), contains: () => true }, text: node("secret text"), notesText: node("secret note"),
    caption: node("secret caption"), rotateEntries: node(), rotateNext: node("next"), mdPreview: node(), video: node(),
    img: { ...node(), src: "data:image/png;base64,secret", removeAttribute(k) { delete this[k]; } },
    confirm: {},
  };
  const sb = run(
    fns("editorLock.js", "function wipeEditorText(", "function wipeConfidentialEditor(", "function coverEditor(", "function closeConfidentialPictures(", "function lockOpenViews(")
      + "\n" + fns("editorSession.js", "function closeModal("),
    {
      modalState: state, modal, modalSaving: false, modalInitial: "same", modalOpener: null, voiceState: "idle", voiceTargetEl: null,
      editorConfidential: () => !!sb.modalState && !!(sb.modalState.secret || sb.modalState.draftless),
      compareConfidential: () => false, editorLocked: () => !!sb.modalState?.covered, modalSnapshot: () => "same",
      tileFolderPopId: null, prompts: [],
      stopVoice() {}, dropLateVoice() {}, closeColorPop() {}, closeColorDotPop() {}, closeTagSuggest() {}, commitTagInput() {},
      assignMdLastText() {}, updateCaptionPreview() {}, updateLenCounter() {}, clearHistory: () => log.push("history"), setFace() {},
      shrinkTo() {}, tileOnShow() {}, dialogBox() {}, bumpModalSession() {}, disarmDraftAutosave() {}, discardEditorDraft() {}, reportEditorFile() {},
      assignModalState: (v) => { log.push("closed"); sb.modalState = v; }, assignModalInitial() {},
      document: { body: {}, activeElement: null }, $: () => node(), ...extra,
    });
  return { sb, modal, log };
}

function closeWipes() {
  for (const [what, how] of [["lock", (sb) => sb.lockOpenViews()], ["close", (sb) => sb.closeModal()]]) {
    const { modal, log, sb } = editorWorld({ mode: "edit", secret: true, rotateEntries: [] });
    how(sb);
    check(log.includes("closed"), `${what}: the unchanged confidential editor stays open`);
    check(modal.text.value + modal.notesText.value + modal.caption.value + modal.rotateNext.textContent === "",
      `${what}: the closed confidential editor keeps its text in the hidden page`);
    check(modal.mdPreview.dropped && modal.rotateEntries.dropped && log.includes("history"),
      `${what}: the closed confidential editor keeps preview, entries or versions`);
    check(!modal.img.src, `${what}: the closed confidential editor keeps its picture in the hidden page`);
  }
  const plain = editorWorld({ mode: "edit", secret: false, rotateEntries: [] });
  plain.sb.closeModal();
  check(plain.modal.text.value === "secret text", "closing a plain editor leaves its fields alone");
}

function dictationWhileLocked() {
  // A dictation running into an unchanged editor: covered, so the phrase to come has a place.
  const busy = editorWorld({ mode: "edit", secret: true, rotateEntries: [] }, { voiceState: "listening" });
  busy.sb.voiceTargetEl = busy.modal.text;
  busy.sb.lockOpenViews();
  check(!busy.log.includes("closed") && !!busy.sb.modalState?.covered, "lock during dictation closes the editor and drops the phrase");

  const speak = (extra) => {
    const field = node("");
    const covered = { text: "one wor", notes: "", caption: "", entries: [], caret: 7 };
    const sb = run(
      "let voiceInterim = null, voicePrev = null, voiceSuppressInput = false, voiceModalSession = 1;\n"
        + fns("dictation.js", "function voiceJoiner(", "function voiceInterimAt(", "function holdCoveredVoice(",
          "function insertVoiceText(", "function deliverLateVoiceText(")
        + "\nglobalThis.setInterim = (v) => { voiceInterim = v; }; globalThis.setPrev = (v) => { voicePrev = v; };",
      {
        VOICE_LATE_GRACE_MS: 3000, voiceTargetEl: field, modal: { text: field }, modalState: { covered },
        modalSession: 1, voiceFieldStale: () => false, voiceFieldTakes: () => true, carryVoiceIntoRotation() {},
        txt: () => "", flag: () => false, LANG: "en", applyVoiceCommands: (x) => x, insertLateVoiceText: (el, x) => { el.value += x; },
        Event: class {}, Date, ...extra,
      });
    field.dispatchEvent = () => {};
    return { sb, field, covered };
  };
  const part = { start: 4, len: 3, text: "wor" };
  const live = speak();
  live.sb.setInterim({ ...part });
  live.sb.insertVoiceText("word", true);
  check(live.field.value === "" && live.covered.text === "one wor", "a live partial lands in the covered field");
  live.sb.insertVoiceText("world", false);
  check(live.field.value === "" && live.covered.text === "one world", `the final phrase under a lock: field "${live.field.value}", held "${live.covered.text}"`);
  live.sb.insertVoiceText("again", false);
  check(live.covered.text === "one world again", `a further phrase is held behind it, got "${live.covered.text}"`);

  const late = speak();
  late.sb.setPrev({ token: 1, el: late.field, endedAt: Date.now(), interim: { ...part }, modalSession: 1, caret: 0 });
  late.sb.deliverLateVoiceText({ token: 1, text: "world" });
  check(late.field.value === "" && late.covered.text === "one world", `the late phrase under a lock: field "${late.field.value}", held "${late.covered.text}"`);

  const cover = fns("editorLock.js", "function coverEditor(");
  check(!cover.includes("dropLateVoice("), "covering forgets the phrase still on the way");
}

async function restoreAfterLock() {
  for (const locks of [false, true]) {
    let handler = null, covered = false;
    const modal = { name: node(""), text: node("") };
    const src = read("editorHistory.js");
    const at = src.indexOf('restore.addEventListener("click"');
    const block = extractBlock(src.slice(at), 'restore.addEventListener("click", async () => {') + ");";
    run(block, {
      restore: { addEventListener: (_, fn) => { handler = fn; } }, v: { id: 1 }, id: "s", modal,
      modalState: { id: "s", mode: "edit" }, prompts: [], rotateState: new Map(), editorLocked: () => covered,
      restoreWouldOverwrite: () => false, invalidateLibrarySearch() {}, toast() {}, t: (k) => k, errToast() {},
      invoke: async () => { covered = locks; return { id: "s", name: "N", text: "restored secret" }; },
      renderGrid: async () => {}, refreshOpenLibraryViews: async () => {}, assignMdLastText() {}, syncModalImageUi() {},
      updateLenCounter() {}, modalSnapshot: () => "[]", modalInitial: "[]", SNAP_RESTORED: {}, assignModalInitial() {},
      rebaseSaveBase() {}, loadHistory: async () => {}, document: { body: {}, activeElement: null }, body: {},
    });
    await handler();
    check(modal.text.value === (locks ? "" : "restored secret"), `restore, ${locks ? "locked meanwhile" : "open"}: the field reads "${modal.text.value}"`);
  }
}

async function cutAfterCopy() {
  for (const [what, ok, moved] of [["copy fails", false, false], ["copy works", true, false], ["selection moved", true, true]]) {
    const deleted = [];
    const field = { value: "one two", selectionStart: 4, selectionEnd: 7, readOnly: false };
    const root = { classList: { contains: () => false }, contains: (x) => x === field };
    const sb = run(between("editorLock.js", "function privateCopy", "export function bindEditorLock"), {
      modal: { root }, $: () => root, errToast() {}, invoke: async () => true,
      editorConfidential: () => true, compareConfidential: () => false,
      window: { getSelection: () => ({ containsNode: () => false, toString: () => "" }) },
      document: { activeElement: field, execCommand: (c) => deleted.push(c) },
      copyTextChecked: async () => { await null; if (moved) field.selectionStart = 0; if (!ok) throw "clipboard busy"; },
    });
    sb.privateCopy({ type: "cut", target: field, preventDefault() {} });
    await tick();
    check(deleted.length === (ok && !moved ? 1 : 0), `cut, ${what}: ${deleted.length} deletion(s)`);
  }
}

// The timeout runs out: what was drawn while the vault was open is redrawn, in a closed library too.
async function relockRedraw() {
  for (const [drawn, closed] of [[2, false], [0, false], [2, true], [0, true]]) {
    const log = [];
    let fire = null;
    const sb = run(
      "var vaultRelockTimer = 0, vaultRelockAt = 0, vaultRelockAsking = false, vaultRelocking = false, stateWrites = 0, writesStarted = 0;\n" +
        fns("views.js", "async function armVaultRelock(", "async function relockViews("),
      {
        prompts: [{ id: "s", secret: true }], confidentialOnShow: () => false, writesSettled: () => null, setTimeout: (f) => { fire = f; return 1; }, clearTimeout() {},
        invoke: async () => (fire ? { unlocked: false } : { unlocked: true, remaining_secs: 1 }),
        closeGlobalSearch() {}, lockOpenViews: () => log.push("lock"), renderGrid: async () => log.push("grid"),
        libraryEl: { classList: { contains: () => closed } }, renderLibrary: () => log.push("library"),
        $: () => ({ childElementCount: drawn }), renderJournal: () => log.push("journal"), hideTileTip: () => log.push("tip"),
      });
    await sb.armVaultRelock();
    await fire();
    const want = drawn ? "lock,grid,library,journal,tip" : closed ? "lock,grid,tip" : "lock,grid,library,tip";
    check(log.join() === want, `relock with ${drawn} drawn rows, library ${closed ? "closed" : "open"}: ${log.join()}, expected ${want}`);
  }
}

// An open grid folder, its member menu and the lightbox go when they can show a confidential picture.
function lockedPictures() {
  for (const [what, members, want] of [
    ["confidential member with a picture", [{ id: "s", secret: true, has_image: true }], "menu,folder,lightbox"],
    ["confidential member without one", [{ id: "s", secret: true }], "menu,folder"],
    ["plain members", [{ id: "p", has_image: true }], ""],
  ]) {
    const log = [];
    const sb = run(fns("editorLock.js", "function closeConfidentialPictures(", "function lockOpenViews("), {
      compareConfidential: () => false, editorConfidential: () => false, editorLocked: () => false,
      tileFolderPopId: "f", folderById: () => ({ id: "f" }), folderMembers: () => members, prompts: members,
      hasImage: (p) => !!p.has_image, closeCtx: () => log.push("menu"), closeTileFolderPop: () => log.push("folder"),
      closeLightbox: () => log.push("lightbox"),
    });
    sb.lockOpenViews();
    check(log.join() === want, `lock with a ${what}: closed "${log.join()}", expected "${want}"`);
  }
}

function lockedThumbs() {
  const sb = run(fns("core.js", "function pruneThumbCache("), {
    prompts: [{ id: "s", secret: true, locked: true }, { id: "open", secret: true }, { id: "p" }], THUMB_CACHE_MAX: 10,
  });
  const cache = new Map([["s", 1], ["open", 1], ["p", 1], ["gone", 1]]);
  sb.pruneThumbCache(cache);
  check([...cache.keys()].join() === "open,p", `thumbnails kept after the lock: ${[...cache.keys()].join()}`);
}

const finished = require("../finish_guard.js")();
(async () => {
  for (const part of [compareQuestion, saveWhileLocking, goneWhileLocking, questionOverCover, coverFocus, oneUnlockQuestion, closeWipes, dictationWhileLocked, restoreAfterLock, cutAfterCopy, relockRedraw, lockedPictures, lockedThumbs]) {
    try { await part(); } catch (e) { check(false, `${part.name}: ${e.message || e}`); }
  }
  finished();
  for (const p of problems) console.log("FAIL", p);
  console.log(problems.length ? `vault_lock_check: ${problems.length} problem(s)` : "vault_lock_check: ok");
  process.exit(problems.length ? 1 : 0);
})().catch((e) => { console.log(String(e.stack || e)); process.exit(1); });
