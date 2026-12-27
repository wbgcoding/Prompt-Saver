// Tool fixes, real extracted source in node vms: a progress tick keeps the focused button of a
// background job, the search overlay serves the same words in another case, a settings or help hit
// closes the library lying above it, taking a confidential side into an ordinary prompt asks first,
// the statistics keep the keyboard focus over a redraw, and a recording result opens over the
// screenshot editor and owns the keys there.
// Run:  node tests/ui/tool_fixes_check.js      Exit: 0 = clean, 1 = problems.
// UI_CHECK_DIR points it at another copy of ui/.
const { read, extractBlock, problems, check, run } = require("./main_window_fixes_lib.js");
const { makeDoc } = require("./mini_dom.js");

const strip = (s) => s.replace(/^export /gm, "");
const tick = () => new Promise((r) => setTimeout(r, 5));

function checkJobRows() {
  const src = read("bgOps.js");
  const doc = makeDoc();
  const code = strip(src.slice(src.indexOf("export const bgOpsPop"), src.indexOf("// Keyed by \"id:started_at_ms\"")))
    .replace("const bgOpsPop =", "var bgOpsPop =");
  const sb = run(code, { document: doc, t: (k) => k, EMPTY_VALUE: "-", bgOpLabel: (k) => k, BG_OP_CANCEL_CMD: { export: "cancel_export", convert: "c" }, invoke: async () => {}, errToast() {} });
  doc.roots.push(sb.bgOpsPop);
  const op = (id, pct, state = "running") => ({ id, kind: "export", state, pct, started_at_ms: 1 });
  sb.renderBgOpsPop([op("export-1", 10), op("export-2", 20)]);
  const cancel = sb.bgOpsPop.children[1].children[2];
  cancel.focus();
  sb.renderBgOpsPop([op("export-1", 11), op("export-2", 21)]);
  check(doc.activeElement === cancel && sb.bgOpsPop.children[1].children[1].textContent === "21%", "a progress tick updates the figure and keeps the focused Cancel button");
  sb.renderBgOpsPop([op("export-2", 22)]);
  check(sb.bgOpsPop.children.length === 1 && doc.activeElement === cancel, "a finished neighbour leaves without disturbing the row");
  sb.renderBgOpsPop([op("export-2", 100, "done")]);
  check(sb.bgOpsPop.children[0].children.length === 2, "a finished job loses its Cancel button");
  sb.renderBgOpsPop([]);
  check(sb.bgOpsPop.children.length === 1 && sb.bgOpsPop.children[0].className === "pick-history-empty", "no jobs show the empty line");
}

function checkSearchCase() {
  const src = read("globalSearch.js");
  const same = /^const sameQuery = .*$/m.exec(src);
  const sb = run((same ? same[0] : "") + "\n" + extractBlock(src, "function gsReadyRequest("), { gsPromptReq: { done: true, q: "Mail" } });
  check(sb.gsReadyRequest("mail") !== null, "an answer for Mail also serves mail");
  check(sb.gsReadyRequest("mails") === null, "another word is another request");
}

async function checkLibraryCloses() {
  const list = read("libraryList.js");
  const helper = list.includes("function hideOpenLibrary(") ? strip(extractBlock(list, "export function hideOpenLibrary(")) : "";
  const el = () => ({ value: "", checked: false, classList: { add() {}, remove() {}, toggle() {}, contains: () => false }, click() {} });
  const press = async (file, marker, call) => {
    let hidden = 0;
    const known = {
      $: el, settingsEl: el(), libraryEl: { classList: { contains: () => false } }, hideLibrary: () => { hidden++; }, expertShownChanged: new Set(), EXPERT_TABS: [{ groups: [] }], expertTabIndexOf: () => 0, expertCollapsedSet: () => new Set(),
      Set, Promise, setTimeout, document: { querySelector: () => null },
    };
    const sb = new Proxy(known, { has: () => true, get: (o, k) => (k === Symbol.unscopables ? undefined : k in o ? o[k] : () => null), set: (o, k, v) => { o[k] = v; return true; } });
    await new Function("sb", `with (sb) { ${helper}\n${strip(extractBlock(read(file), marker))}\nreturn ${call}; }`)(sb);
    return hidden;
  };
  check(await press("globalSearch.js", "export function gsOpenHelp(", 'gsOpenHelp({ title: "x" })') === 1, "a help hit closes the library above it");
  check(await press("expertMenuControls.js", "export function jumpToExpertSetting(", 'jumpToExpertSetting("a", "flags")') === 1, "an expert setting hit closes the library above it");
  check(await press("settingsSearch.js", "export async function openSettingsDirectoryEntry(", 'openSettingsDirectoryEntry({ area: "normal" })') === 1, "a settings hit closes the library above it");
  check(await press("settingsSearch.js", "export async function openSettingsDirectoryEntry(", 'openSettingsDirectoryEntry({ area: "library" })') === 0, "a hit inside the library leaves it open");
}

async function checkCompareAsks() {
  const src = read("management.js");
  const take = async (target, source, answer) => {
    const calls = [];
    const sb = run("let takeSideBusy = false, compareQuestion = null, compareState = {};\n" + strip(extractBlock(src, "export async function takeCompareSide(")), {
      confirmDialog: async () => { calls.push("ask"); return answer; }, takeCompareSideRun: async () => { calls.push("take"); }, t: (k) => k,
    });
    await sb.takeCompareSide(target, source);
    return calls.join();
  };
  const open = { name: "a", secret: false }, sealed = { name: "b", secret: true };
  check(await take(open, sealed, false) === "ask", "confidential text into an ordinary prompt asks, and a no changes nothing");
  check(await take(open, sealed, true) === "ask,take", "a yes takes the side");
  check(await take(sealed, open, false) === "take" && await take(sealed, sealed, false) === "take", "the other directions ask nothing");
}

// The compare view reads the edit dates itself: it can open before the library ever did.
async function checkCompareDates() {
  const src = read("management.js");
  const doc = makeDoc();
  const els = {};
  const sb = run("var compareState = null;\n" + [extractBlock(src, "export async function openCompareView("), extractBlock(src, "export function renderCompareView(")].map(strip).join("\n"), {
    document: doc, $: (id) => els[id] || (els[id] = doc.createElement("div")), t: (k) => k, toast() {}, failToast() {}, errToast(e) { problems.push(String(e)); },
    invoke: async (_, { id }) => ({ id, name: id, text: "x" }), flag: () => true, LANG: "en", lastEdited: {},
    refreshLastEdited: async () => { sb.lastEdited = { a: 100, b: 200 }; }, compareEntryList: (p) => [p.text], splitDiffSides: () => null,
    rememberOpener() {}, takeCompareSide() {}, closeCompareView() {},
  });
  await sb.openCompareView(["a", "b"]);
  const dates = els["compare-body"].querySelectorAll(".dup-meta").map((e) => e.textContent);
  check(dates.length === 2 && dates.every(Boolean), `the compare view shows both edit dates (got ${JSON.stringify(dates)})`);
}

// Taking a side takes its attachment along, and the columns name the file they would hand over.
async function checkCompareTakesFile() {
  const src = read("management.js");
  let sent = null;
  const sb = run(extractBlock(src, "async function takeCompareSideRun("), {
    writeState: (write) => write(), invoke: async (_, args) => { sent = args; return null; }, errToast(e) { problems.push(String(e)); }, prompts: [],
    closeCompareView() {}, renderGrid: async () => {}, libraryEl: { classList: { contains: () => true } }, toast() {}, failToast() {}, t: (k) => k,
  });
  const said = [];
  sb.toast = sb.failToast = (text) => said.push(text);
  const source = { name: "doc", text: "doc", file_path: "C:/in/a.pdf", pdf_page: 2, icon_path: "C:/in/i.gif", caption: "cap", caption_size: 14 };
  await sb.takeCompareSideRun({ id: "t" }, source);
  const got = JSON.stringify([sent.filePath, sent.pdfPage, sent.iconPath, sent.caption, sent.captionSize]);
  check(got === JSON.stringify(["C:/in/a.pdf", 2, "C:/in/i.gif", "cap", 14]), `the attachment goes with the side (got ${got})`);
  await sb.takeCompareSideRun({ id: "t" }, { name: "plain", text: "body" });
  check(said.join() === "compareMissing,compareMissing", `a target that is gone is not reported as taken (got ${said})`);
  check(sent.filePath === "" && sent.iconPath === "" && sent.caption === "", "a side without a file leaves none behind");
  const doc = makeDoc();
  const els = {};
  const view = run("var compareState = { prompts: [{ id: 'a', name: 'a', text: 'x', file_path: 'C:\\\\in\\\\a.pdf' }, { id: 'b', name: 'b', text: 'y' }] };\n" + strip(extractBlock(src, "export function renderCompareView(")), {
    document: doc, $: (id) => els[id] || (els[id] = doc.createElement("div")), t: (k) => k, flag: () => false, lastEdited: {},
    compareEntryList: (p) => [p.text], splitDiffSides: () => null, takeCompareSide() {}, closeCompareView() {},
  });
  view.renderCompareView();
  const files = els["compare-body"].querySelectorAll(".compare-file").map((e) => e.textContent);
  check(files.join() === "a.pdf", `the file column names its attachment (got ${files})`);
}

// The shortcut and the rotation switch write their own field only, the compare view the side's
// fields: a note or tag changed elsewhere since this window loaded the prompt stays.
async function checkDirectWritesKeepTheRest() {
  const loaded = { id: "p", name: "Old", text: "old text", color: "#111111", tags: ["old"], notes: "old note", variants: ["two"], rotate_auto: false, hotkey: "", hotkey_paste: "" };
  const elsewhere = { color: "#222222", tags: ["new"], notes: "new note" };
  const stored = { ...loaded, ...elsewhere };
  const write = async (cmd, args) => {
    if (cmd !== "update_prompt") return undefined;
    for (const [key, value] of Object.entries(args)) {
      if (key !== "id" && !key.startsWith("base") && value !== undefined) stored[key.replace(/[A-Z]/g, (c) => "_" + c.toLowerCase())] = value;
    }
    return { ...stored };
  };
  const rest = () => JSON.stringify([stored.color, stored.tags, stored.notes]);
  const want = JSON.stringify([elsewhere.color, elsewhere.tags, elsewhere.notes]);
  const hot = read("hotkeys.js");
  const keys = run(["export async function commitPromptHotkeyDirect(", "export async function toggleRotateAutoDirect("].map((m) => strip(extractBlock(hot, m))).join("\n"), {
    writeState: (write) => write(), invoke: write, prompts: [{ ...loaded }], modalState: null, errToast(e) { problems.push(String(e)); }, toast() {}, failToast() {}, t: (k) => k, renderPromptHotkey() {}, renderHotkeysList() {},
  });
  await keys.commitPromptHotkeyDirect("p", "Ctrl+5");
  check(stored.hotkey === "Ctrl+5" && rest() === want, `setting a shortcut keeps the other fields (got ${rest()})`);
  Object.assign(stored, elsewhere);
  await keys.toggleRotateAutoDirect("p");
  check(stored.rotate_auto === true && rest() === want, `the rotation switch keeps the other fields (got ${rest()})`);
  Object.assign(stored, elsewhere);
  const mg = read("management.js");
  const sides = [{ ...loaded }, { id: "s", name: "Source", text: "taken", color: "#333333", variants: [] }];
  const view = run(extractBlock(mg, "async function takeCompareSideRun("), {
    writeState: (write) => write(), invoke: write, errToast(e) { problems.push(String(e)); }, prompts: [], invalidateLibrarySearch() {},
    closeCompareView() {}, renderGrid: async () => {}, libraryEl: { classList: { contains: () => true } }, toast() {}, failToast() {}, t: (k) => k,
  });
  await view.takeCompareSideRun(sides[0], sides[1]);
  const got = JSON.stringify([stored.name, stored.text, stored.color, stored.variants, stored.tags, stored.notes]);
  check(got === JSON.stringify(["Source", "taken", "#333333", [], elsewhere.tags, elsewhere.notes]), `taking a side writes the side and keeps tags and notes (got ${got})`);
}

// A side changed elsewhere since the view loaded it is not written over: the view reloads it.
async function checkCompareConflict() {
  const mg = read("management.js");
  const calls = [], said = [];
  let draws = 0, closed = 0;
  const view = run(extractBlock(mg, "async function takeCompareSideRun("), {
    compareState: { prompts: [{ id: "t", text: "loaded", variants: ["b"] }, { id: "s", text: "taken" }] },
    writeState: (write) => write(), invoke: async (cmd, args) => { calls.push([cmd, args]); if (cmd === "update_prompt") throw "edit-conflict"; return { id: "t", text: "elsewhere" }; },
    errToast(e) { problems.push(String(e)); }, toast: (m) => said.push(m), failToast: (m) => said.push(m), t: (k) => k, renderCompareView() { draws++; }, closeCompareView() { closed++; },
    $: () => ({ lastElementChild: null }), prompts: [], invalidateLibrarySearch() {}, renderGrid: async () => {}, libraryEl: { classList: { contains: () => true } },
  });
  await view.takeCompareSideRun(view.compareState.prompts[0], view.compareState.prompts[1]);
  const sent = calls[0][1];
  check(sent.baseText === "loaded" && String(sent.baseVariants) === "b", "the write names the text and entries the view loaded");
  check(calls.map((c) => c[0]).join() === "update_prompt,get_prompt" && view.compareState.prompts[0].text === "elsewhere" && draws === 1, "a conflict reloads the stored side");
  check(said.join() === "editConflictTitle" && closed === 0, `a conflict says so and leaves the view open (got ${said.join()})`);
}

// The statistics jump searches for the label, which the search must not read as a filter.
function checkStatsJump() {
  const src = read("management.js");
  let query = null;
  const sb = run([extractBlock(src, "function jumpQuery("), extractBlock(src, "export function jumpToPrompt(")].map(strip).join("\n"), {
    document: { body: { classList: { add() {} } } }, assignLibraryTab() {}, presetLibQuery: (q) => { query = q; },
    $: () => ({ click() {} }), prompts: [{ id: "p-1", name: "", secret: true }],
  });
  const cases = [["Git commit -m", "Git commit"], ["a -x longer part", "longer part"], ["-m", ""], ["list tag:x var:y now", "list"],
    ["one  two three", "two three"], ["first\nsecond line", "second line"], ["a - b", "a - b"], ["p-1", ""]];
  for (const [name, want] of cases) {
    sb.jumpToPrompt(name);
    check(query === want, `jump from ${JSON.stringify(name)} searches ${JSON.stringify(want)} (got ${JSON.stringify(query)})`);
  }
}

// The voice menu's gear leads to a page below the editor: the editor is left first.
async function checkVoiceGear() {
  const src = read("dictation.js");
  check(src.includes('gear.addEventListener("click", openVoiceSettings);'), "the gear runs openVoiceSettings");
  for (const [open, answer, saved, want] of [[false, true, false, "jump"], [true, true, false, "ask,close,jump"],
    [true, true, true, "ask,jump"], [true, false, false, "ask"]]) {
    const log = [];
    const sb = run(extractBlock(src, "async function openVoiceSettings("), {
      closeVoicePop() {}, modal: { root: { classList: { contains: () => !open } } }, modalState: {},
      confirmDiscardIfDirty: async () => { log.push("ask"); if (saved) sb.modalState = null; return answer; },
      closeModal: () => log.push("close"), jumpToExpertSetting: () => log.push("jump"),
    });
    await sb.openVoiceSettings();
    check(log.join() === want, `gear with editor ${open ? "open" : "closed"}, answer ${answer}, saved ${saved}: ${log} (want ${want})`);
  }
}

// Dialogs that open out of the edit dialog lie above it, with the screenshot editor open too.
function overEditor(id) {
  const open = { "snip-edit": true, [id]: true };
  const main = read("main.js");
  const at = main.indexOf("const editorOwnsKeys = ");
  const sb = run(main.slice(at, main.indexOf(";\n", at) + 1).replace("const ", "var "), {
    captureOpen: (name) => !!open[name], $: (name) => ({ classList: { contains: () => !open[name] } }),
  });
  check(sb.editorOwnsKeys() === false, `Escape and Tab reach #${id} over the screenshot editor`);
  check(new RegExp(`SNIP_EDIT_OVER_DIALOGS = \\[[^\\]]*"${id}"`).test(read("snipEditorPointer.js")), `the editor's own shortcuts rest under #${id}`);
  check(new RegExp(`body:has\\(#snip-edit:not\\(\\.hidden\\)\\) :is\\([^)]*#${id}\\b[^)]*\\)\\.overlay:not\\(\\.under-editor\\) \\{ z-index: 94; \\}`).test(read("styles/main-composer.css")),
    `#${id} lies above the open screenshot editor`);
  // Same layer as the edit dialog there, so the later element is the one on top.
  const html = read("index.html");
  check(html.indexOf(`id="${id}"`) > html.indexOf('id="modal"'), `#${id} follows the edit dialog in the page`);
}
function checkModelDialogs() {
  const css = read("styles/main-composer.css");
  check(/#whisper-models-modal\.overlay,\s*#ocr-langs-modal\.overlay \{ z-index: 68; \}/.test(css), "the model and language dialogs lie above the edit dialog (55, raised 67)");
  overEditor("whisper-models-modal");
  overEditor("ocr-langs-modal");
}

// The voice menu and the compare view open out of the edit dialog over the screenshot editor.
function checkEditorExtras() {
  overEditor("compare-modal");
  const css = read("styles/main-composer.css");
  const layer = Number(/\.ctx\.voice-pop \{[^}]*z-index: (\d+)/.exec(css)[1]);
  // Level with the raised edit dialog (appended last, so on top), below the question at 95.
  check(layer === 94, `the voice menu lies above the raised edit dialog and below a question (got ${layer})`);
}

async function checkStatsFocus() {
  const src = read("management.js");
  const helper = src.includes("function refocusRedrawn(") ? extractBlock(src, "function refocusRedrawn(") : "";
  const doc = makeDoc();
  const root = doc.createElement("div"), chip = doc.createElement("button");
  root.append(chip); doc.roots.push(root); chip.focus();
  root.querySelector = (sel) => (sel === '[data-period="30"]' ? root.children[0] : null);
  run(helper + "\n" + extractBlock(src, 'chip.addEventListener("click", () => {') + ");", {
    document: doc, root, chip, key: "30", periodKey: "7", settings: {}, invoke: async () => {}, errToast() {},
    renderStatsPanel: async () => { await tick(); root.innerHTML = ""; root.append(doc.createElement("button")); },
  });
  chip.on.click();
  await tick(); await tick(); await tick();
  check(doc.activeElement === root.children[0], "a new period keeps the focus on its button");
  for (const id of ["dupes", "trash", "error-log"]) {
    check(src.includes(`$("${id}-close").addEventListener("click", () => hideRestoringFocus($("${id}-modal")));`), `closing ${id} gives the focus back`);
  }
}

function checkRecordingOverEditor() {
  const css = read("styles/main-composer.css");
  check(/body:has\(#snip-edit:not\(\.hidden\)\) :is\([^)]*#rec-modal[^)]*\)\.overlay:not\(\.under-editor\) \{ z-index: 94; \}/.test(css), "the recording result lies above the open screenshot editor");
  const open = { "snip-edit": true, "rec-modal": true };
  const main = read("main.js");
  const at = main.indexOf("const editorOwnsKeys = ");
  const sb = run(main.slice(at, main.indexOf(";\n", at) + 1).replace("const ", "var "), {
    captureOpen: (id) => !!open[id], $: (id) => ({ classList: { contains: () => !open[id] } }),
  });
  check(sb.editorOwnsKeys() === false, "Escape and Tab reach the recording result over the editor");
  open["rec-modal"] = false;
  check(sb.editorOwnsKeys() === true, "without it the editor owns the keys");
  check(/SNIP_EDIT_OVER_DIALOGS = \[[^\]]*"rec-modal"/.test(read("snipEditorPointer.js")), "the editor's own shortcuts rest under the recording result");
}

const finished = require("../finish_guard.js")();
(async () => {
  for (const fn of [checkJobRows, checkSearchCase, checkLibraryCloses, checkCompareAsks, checkCompareDates, checkCompareTakesFile, checkDirectWritesKeepTheRest, checkCompareConflict, checkStatsJump, checkVoiceGear, checkModelDialogs, checkEditorExtras, checkStatsFocus, checkRecordingOverEditor]) {
    try { await fn(); } catch (e) { problems.push(`${fn.name}: ${e.message}`); }
  }
  finished();
  if (problems.length) {
    console.error("tool_fixes_check: FAILED\n  " + problems.join("\n  "));
    process.exit(1);
  }
  console.log("tool_fixes_check: ok");
})();
