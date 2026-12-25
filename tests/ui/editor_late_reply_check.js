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
    t: (k) => k, toast() {}, errToast() {}, withDialog: (fn) => fn(),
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

Promise.all(pending).then(() => {
  problems.forEach((p) => console.error("FAIL " + p));
  console.log(problems.length ? `${problems.length} problem(s)` : "editor late reply check: clean");
  process.exit(problems.length ? 1 : 0);
});
