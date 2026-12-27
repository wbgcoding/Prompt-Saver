// A reply that arrives after another editor was opened must leave that editor alone: the
// clipboard button, the paste handler and Duplicate (real extracted sources in a vm), each with
// the normal case beside the late one.
// Run:  node tests/ui/editor_late_reply_check.js      Exit: 0 = clean, 1 = problems.
const { read, readEditor, extractBlock, problems, check, later, pending, run } = require("./main_window_fixes_lib.js");

// Invoke stub: while the command named `lateAt` is pending, another editor opens.
function world(replies, lateAt) {
  const opened = [];
  const sb = {
    modalSession: 1, opened, fileCreateSeq: 0, PDF_EXT: /\.pdf$/i, mediaKind: () => "",
    t: (k) => k, toast() {}, failToast() {}, errToast() {}, withDialog: (fn) => fn(),
    openModal: (o) => opened.push(o.mode), startFileCreate: async () => opened.push("file dialog"),
    ensureSecretVaultUnlocked: async () => true,
  };
  const reply = async (cmd) => {
    await null;
    if (cmd === lateAt) sb.modalSession++;
    const value = replies[cmd];
    if (value instanceof Error) { replies[cmd] = replies.retry; throw value.message; }
    return value;
  };
  sb.invoke = reply;
  sb.loadFilePreview = () => reply("preview");
  return sb;
}

later(async () => {
  const src = [
    extractBlock(read("editorFile.js"), "async function openFileCreate("),
    extractBlock(read("editorFile.js"), "async function startFileFromClipboard("),
  ].join("\n");
  const cases = [
    ["a copied file", { get_clipboard_file_path: "C:/a.txt", preview: "" }, "file-create", ["get_clipboard_file_path", "preview"]],
    ["a copied picture", { get_clipboard_file_path: "", get_clipboard_image: "data:x" }, "image-create", ["get_clipboard_file_path", "get_clipboard_image"]],
    ["an empty clipboard", { get_clipboard_file_path: "", get_clipboard_image: "" }, "file dialog", ["get_clipboard_image"]],
  ];
  for (const [what, replies, normal, late] of cases) {
    for (const lateAt of [null, ...late]) {
      const sb = world({ ...replies }, lateAt);
      await run(src, sb).startFileFromClipboard();
      check(sb.opened.join() === (lateAt ? "" : normal),
        `clipboard button, ${what}${lateAt ? `, editor opened during ${lateAt}` : ""}: opened "${sb.opened}"`);
    }
  }
});

later(async () => {
  const src = extractBlock(read("editorBind.js"), 'inputEl.addEventListener("paste", async (e) => {') + ");";
  const cases = [
    ["a picture", { get_clipboard_image: "data:x" }, "image-create", "get_clipboard_image"],
    ["a file", { get_clipboard_image: "", get_clipboard_file_path: "C:/a.txt" }, "file C:/a.txt", "get_clipboard_image"],
    ["a file", { get_clipboard_image: "", get_clipboard_file_path: "C:/a.txt" }, "file C:/a.txt", "get_clipboard_file_path"],
  ];
  for (const [what, replies, normal, late] of cases) {
    for (const lateAt of [null, late]) {
      const sb = world({ ...replies }, lateAt);
      let handler = null;
      sb.inputEl = { addEventListener: (_, fn) => { handler = fn; } };
      sb.openFileCreate = async (p) => sb.opened.push("file " + p);
      run(src, sb);
      await handler({ clipboardData: { files: [{}], items: [], getData: () => "" }, preventDefault() {} });
      check(sb.opened.join() === (lateAt ? "" : normal),
        `paste of ${what}${lateAt ? `, editor opened during ${lateAt}` : ""}: opened "${sb.opened}"`);
    }
  }
});

later(async () => {
  const editor = readEditor();
  const src = [extractBlock(editor, "function promptToModal("), extractBlock(editor, "async function duplicatePrompt(")].join("\n");
  for (const locked of [false, true]) {
    for (const lateAt of [null, "get_prompt"]) {
      const replies = { get_prompt: { name: "A", text: "body" } };
      if (locked) Object.assign(replies, { get_prompt: new Error("secret-locked"), retry: replies.get_prompt });
      const sb = world(replies, lateAt);
      await run(src, sb).duplicatePrompt("id1");
      check(sb.opened.join() === (lateAt ? "" : "create"),
        `duplicate${locked ? " of a locked prompt" : ""}${lateAt ? ", editor opened meanwhile" : ""}: opened "${sb.opened}"`);
    }
  }
});

// A replacement picture is part of the save: Save waits for it, an unreadable one is named, and a
// later remove wins over the slow load. Real extracted sources.
later(async () => {
  const session = read("editorSession.js"), bind = read("editorBind.js");
  const src = [
    "var filePreviewPending = null, modalSaving = false, previewReq = 0;",
    extractBlock(session, "function trackFilePreview("),
    extractBlock(session, "async function confirmModal("),
    read("editorSave.js").replace(/^import .*$/gm, "").replace(/^export /gm, ""),
    extractBlock(bind, "async function pickReplacementMedia("),
    extractBlock(bind, 'modal.replaceImg.addEventListener("click", async () => {') + ");",
    extractBlock(bind, 'modal.removeImg.addEventListener("click", () => {') + ");",
  ].join("\n");
  const field = () => {
    const el = { value: "", handler: null, classList: { contains: () => false, add() {} }, addEventListener: (_, fn) => { el.handler = fn; } };
    return el;
  };
  const tick = () => new Promise((r) => setTimeout(r, 0));
  async function editor({ saveWhileLoading, removeWhileLoading, loaded }) {
    let finish;
    const saved = [], toasts = [];
    const modal = new Proxy({}, { get: (all, k) => all[k] || (all[k] = field()) });
    modal.name.value = "tile";
    const sb = {
      modal, saved, toasts, modalSession: 1, voiceState: "idle", voiceTargetEl: null,
      modalState: { mode: "edit", id: "1", image: "data:old", imageOpened: "data:old", showImage: true, copyImage: true, iconPath: "" },
      t: (k) => k, toast: (m) => toasts.push(m), failToast: (m) => toasts.push(m), withDialog: (fn) => fn(), mediaKind: (p) => (p ? "image" : ""),
      loadFilePreview: () => new Promise((r) => { finish = r; }),
      invoke: async (cmd, args) => {
        if (cmd === "pick_file_path") return "C:/new.png";
        if (cmd === "update_prompt") saved.push(args);
        return cmd === "update_prompt" ? { id: "1" } : null;
      },
      syncModalImageUi() {}, commitTagInput() {}, editorLocked: () => false, rotationUiOn: () => false, rotationActive: () => false,
      hasEmptyVarToken: () => false, rotateState: new Map(), prompts: [], closeModal() { sb.modalState = null; },
      patchPromptTile: () => true, renderGrid: async () => {}, pollMissingFiles() {}, writeState: (write) => write(),
      libraryEl: { classList: { contains: () => true } }, flag: () => false, maybeShowSimilarHint() {},
    };
    run(src, sb);
    const picking = modal.replaceImg.handler();
    await tick();
    if (removeWhileLoading) modal.removeImg.handler();
    let saving;
    if (saveWhileLoading) { saving = sb.confirmModal(); await tick(); }
    finish(loaded);
    await picking;
    await (saving || (removeWhileLoading ? null : sb.confirmModal()));
    return { saved, toasts, state: sb.modalState };
  }
  for (const saveWhileLoading of [true, false]) {
    const r = await editor({ saveWhileLoading, loaded: "data:new" });
    check(r.saved.length === 1 && r.saved[0].image === "data:new",
      `replacement picture, save ${saveWhileLoading ? "during" : "after"} the load: saved ${r.saved.map((a) => a.image)}`);
  }
  const bad = await editor({ saveWhileLoading: false, loaded: "" });
  check(bad.toasts.includes("unsupportedFile"), `unreadable replacement picture: message "${bad.toasts}"`);
  const removed = await editor({ removeWhileLoading: true, loaded: "data:new" });
  check(removed.state.image === "", `picture removed while the new one loads: ${removed.state.image}`);
});

// Another prompt opened over a running dictation: its phrases would be dropped, so the mic stops.
later(async () => {
  const src = extractBlock(readEditor(), "export function openModal(").replace("export ", "");
  for (const [state, own, want] of [["listening", true, 1], ["arming", true, 1], ["idle", true, 0], ["listening", false, 0]]) {
    let stopped = 0;
    const text = {};
    const sb = run(src, {
      modal: { text }, voiceState: state, voiceTargetEl: own ? text : {}, stopVoice: () => { stopped++; },
      bumpModalSession() {}, dropLateVoice() {}, document: {}, modalOpener: null,
      assignVarsRevealed: () => { throw new Error("enough"); },
    });
    try { sb.openModal({ mode: "create" }); } catch (e) { if (e.message !== "enough") throw e; }
    check(stopped === want, `editor opened with dictation ${state} in ${own ? "its text field" : "another field"}: ${stopped} stop(s)`);
  }
});

// A save and the favorite star write what the grid shows, so a state answer still on its way is
// dropped. The password question stays outside of the write.
function writes() {
  const box = { open: 0 };
  box.writeState = async (write) => { box.open++; try { return await write(); } finally { box.open--; } };
  return box;
}

later(async () => {
  const src = read("editorSave.js").replace(/^import .*$/gm, "").replace(/^export /gm, "");
  for (const [what, errors, want] of [
    ["a locked vault", ["secret-locked"], "update_prompt:1,password:0,update_prompt:1"],
    ["a text changed elsewhere, kept", ["edit-conflict"], "update_prompt:1,get_prompt:0,update_prompt:1,update_prompt:1"],
  ]) {
    const box = writes(), seen = [];
    const sb = run(src, {
      modalState: { id: "1", base: {} }, writeState: box.writeState, flag: () => true, t: (k) => k, errToast() {}, failToast() {},
      confirmDialog: async () => "alt",
      ensureSecretVaultUnlocked: async () => { seen.push(`password:${box.open}`); return true; },
      invoke: async (cmd) => {
        seen.push(`${cmd}:${box.open}`);
        if (cmd === "update_prompt" && errors.length) throw errors.shift();
        return { id: "1", text: "theirs" };
      },
    });
    await sb.saveEdit({ name: "n" });
    check(seen.join() === want, `save with ${what}: ${seen.join()}, expected ${want}`);
  }
});

later(async () => {
  const src = extractBlock(read("libraryBatch.js"), "export async function toggleFavoritePrompt(").replace("export ", "");
  for (const fail of [false, true]) {
    const box = writes(), patched = [];
    let during = 0;
    const p = { id: "1", favorite: false, text: "old" };
    const sb = run(src, {
      prompts: [p], writeState: box.writeState, errToast() {}, patchPromptTile: (x) => patched.push(x),
      libraryEl: { classList: { contains: () => true } }, glideLibrary() {},
      // A fetch replaces the list while the star is being saved.
      invoke: async () => { during = box.open; sb.prompts = [{ id: "1", favorite: false, text: "new" }]; if (fail) throw "save-failed"; },
    });
    await sb.toggleFavoritePrompt(p);
    const now = sb.prompts[0];
    check(during === 1, `favorite is saved as a write (open writes: ${during})`);
    check(now.favorite === !fail && now.text === "new" && patched[0] === now,
      `favorite${fail ? " refused" : ""}, list replaced meanwhile: star ${now.favorite}, patched "${patched[0]?.text}"`);
  }
});

const finished = require("../finish_guard.js")();
Promise.all(pending).then(() => {
  finished();
  problems.forEach((p) => console.error("FAIL " + p));
  console.log(problems.length ? `${problems.length} problem(s)` : "editor late reply check: clean");
  process.exit(problems.length ? 1 : 0);
});
