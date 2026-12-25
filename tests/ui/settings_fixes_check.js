// Settings and expert menu fixes, real extracted source in a node vm.
// Run:  node tests/ui/settings_fixes_check.js      Exit: 0 = clean, 1 = problems.
const { read, readExpert, extractBlock, problems, pending, check, later, run } = require("./main_window_fixes_lib.js");

const src = readExpert();
const block = (marker) => extractBlock(src, marker).replace(/^export /, "");

// Category reset: colour rows count as changed and are reset, and "done" is only said when
// nothing stayed changed.
later(async () => {
  const code = [block("export function isRowChanged("), block("export function changedKeysInGroup("),
    block("export async function resetExpertGroup(")].join("\n") + ";globalThis.api = { changedKeysInGroup, resetExpertGroup };";
  const make = (refuse) => {
    const toasts = [];
    const settings = { ui_texts: { outline: "#ff0000" }, ui_flags: {}, ui_values: {} };
    const sb = run(code, {
      settings, toasts, HEX_RE: /^#[0-9a-fA-F]{6}$/, EXPERT_COLORS: { outline: { def: "#2563eb" }, pen: { def: () => "#00ff00" } },
      groupFlags: () => [], confirmDialog: async () => true, t: (k) => k, toast: (m) => toasts.push(m),
      persistUiText: async (key, value) => { if (refuse) { toasts.push("error"); return false; } settings.ui_texts[key] = value; return true; },
      applyFlags: () => {}, applyValues: () => {}, renderViews: () => {}, renderGrid: async () => {}, fitAllTiles: () => {}, renderExpert: () => {},
    });
    return { api: sb.api, settings, toasts };
  };
  const group = { title: "g", colors: ["outline", "pen"] };
  let r = make(false);
  const changed = r.api.changedKeysInGroup(group);
  check(String(changed.colors) === "outline", "a changed colour row counts, an unset one does not");
  await r.api.resetExpertGroup(group, changed, 1);
  check(r.settings.ui_texts.outline === "", "the category reset clears the stored colour, so the default applies");
  check(String(r.toasts) === "expertResetGroupDone", "a clean reset says done");
  r = make(true);
  await r.api.resetExpertGroup(group, r.api.changedKeysInGroup(group), 1);
  check(String(r.toasts) === "error", "a refused write keeps its error on screen");
});

// A stored folder import stays a success when the redraw after it fails.
later(async () => {
  const panel = read("settingsPanel.js");
  const fn = (marker) => extractBlock(panel, marker).replace(/^export /, "");
  const shared = panel.includes("async function showImported(") ? fn("async function showImported(") : "";
  const toasts = [], errors = [];
  const el = () => {
    const node = { on: {}, classList: { add() {}, remove() {} }, appendChild() {} };
    node.addEventListener = (type, cb) => { node.on[type] = cb; };
    node.removeEventListener = () => {};
    return node;
  };
  const byId = {};
  const $ = (id) => (byId[id] = byId[id] || el());
  const sb = run([shared, fn("export async function runImportFolder(")].join("\n") + ";globalThis.go = runImportFolder;", {
    $, document: { createElement: el }, t: (k) => k, toast: (m) => toasts.push(m), errToast: (e) => errors.push(String(e)),
    withDialog: (f) => f(), withTaskbarBusy: (_, f) => f(), fmtBytes: () => "", LANG: "en", IMPORT_FOLDER_REASON_KEY: {},
    invoke: async (cmd) => cmd === "preview_import_folder"
      ? { dir: "d", items: [{ readable: true, rel_path: "a.md", name: "a", tags: [], size: 1 }] } : { count: 1 },
    focusPreview: (confirm) => { setTimeout(() => confirm.on.click(), 0); return () => {}; },
    renderGrid: async () => { throw "redraw-broke"; }, importedMessage: () => "imported", maybeDupImportToast: () => {}, setTimeout,
  });
  await sb.go();
  check(String(toasts) === "imported", "a failed redraw after a folder import still reports the import, got " + toasts);
  check(String(errors) === "redraw-broke", "the redraw error is shown");
});

// A sync folder switch the backend could not save shows the old folder again and asks
// nothing about it.
later(async () => {
  const code = block("export async function applySyncDir(") + ";globalThis.go = applySyncDir;";
  for (const refusal of ["save-failed", "dir-not-picked"]) {
    const settings = { ui_texts: { syncDir: "old" } };
    const notices = [], errors = [];
    const sb = run(code, {
      settings, t: (k) => k, renderExpert: () => {}, refreshSyncStatus: () => {}, errToast: (e) => errors.push(String(e)),
      invoke: async (cmd) => { if (cmd === "sync_dir_info") return { ours: 2, path: "old" }; throw refusal; },
      confirmDialog: async () => true, infoDialog: async (title) => notices.push(title), syncKeptWhat: String,
    });
    await sb.go("new");
    check(settings.ui_texts.syncDir === "old", refusal + ": the folder shown goes back, got " + settings.ui_texts.syncDir);
    check(String(errors) === refusal && !notices.length, refusal + ": an error notice, no old-folder dialog");
  }
});

// The row's own reset shows the default but stores nothing, so a later palette change does
// not read as a change.
later(async () => {
  const code = block("export function colorRow(") + ";globalThis.go = colorRow;";
  const settings = { ui_texts: { pen: "#ff0000" } };
  const nodes = [];
  const el = (tag) => {
    const node = { tag, on: {}, style: {}, dataset: {}, classList: { toggle() {} }, append() {}, appendChild() {}, setAttribute() {} };
    node.addEventListener = (type, cb) => { node.on[type] = cb; };
    nodes.push(node);
    return node;
  };
  const sb = run(code, {
    settings, document: { createElement: el }, t: (k) => k, HEX_RE: /^#[0-9a-fA-F]{6}$/, EXPERT_COLORS: { pen: { def: () => "#00ff00" } },
    openColorPop: () => {}, putIcon: () => {}, ICON_UNDO: "", withTip: (row) => row,
    persistUiText: async (key, value) => { settings.ui_texts[key] = value; return true; },
  });
  sb.go("pen");
  const reset = nodes.find((n) => n.className === "expert-row-reset");
  reset.on.click({ preventDefault() {}, stopPropagation() {} });
  check(settings.ui_texts.pen === "", "the row reset clears the stored colour, got " + settings.ui_texts.pen);
  check(nodes.find((n) => n.className === "color-swatch").style.background === "#00ff00", "the swatch shows the default");
});

const finished = require("../finish_guard.js")();
Promise.all(pending).then(() => {
  for (const p of problems) console.log("FAIL: " + p);
  finished();
  console.log(problems.length ? `${problems.length} problem(s)` : "OK");
  process.exit(problems.length ? 1 : 0);
});
