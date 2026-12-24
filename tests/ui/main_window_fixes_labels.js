// Main-window fixes, part three: accessible names, keyboard cursors, announcements and the pause on a drag region.
// Sections run in order from main_window_fixes_check.js; the shared helpers sit in main_window_fixes_lib.js.
const { read, readEditor, readLibrary, readExpert, extractBlock, check, section, run } = require("./main_window_fixes_lib.js");

// 46. The all-hotkeys list carries the dictation hotkey row.
section(() => {
  const src = read("hotkeys.js");
  check(/voice: \{ slot: "voice", current: \(\) => settings\.voice_hotkey, onCommit: commitVoiceHotkey \}/.test(src), "the list has a voice kind that skips its own slot in the conflict check");
  check(/global: \{ slot: "app",/.test(src) && /slot: kindDef\.slot,/.test(src), "the list rows pass their kind's slot to the capture field");
  check(/hotkeySlotOn\("voice"\) \? \[\{ kind: "voice"/.test(src) && /flag\("voice"\) && flagState\("voiceHotkey"\)/.test(src), "the voice row is gated by the voice and voiceHotkey flags");
  const fn = extractBlock(src, "export async function commitVoiceHotkey(");
  check(fn.includes("renderHotkeysList()"), "committing the dictation hotkey refreshes an open list");
});

// 47. The favorite context entry carries its translation key.
section(() => {
  const html = read("index.html");
  check(html.includes('<span class="ctx-label" data-i18n="favoriteAdd">Add to favorites</span>'), "the favorite menu label has data-i18n");
});

// 48. The confirm dialog is named and described.
section(() => {
  const html = read("index.html");
  check(/id="confirm-modal"[^>]*aria-labelledby="confirm-title"[^>]*aria-describedby="confirm-msg"/.test(html), "the confirm alertdialog names its title and message");
});

// 49. Camera fallback names use a keyed template and the draft preview cuts by code point.
section(() => {
  const cameraSettings = read("expertMenuLive.js");
  check(cameraSettings.includes('t("cameraDeviceN").replace("{n}", () => String(i + 1))'), "the camera fallback name uses the {n} template");
  check(!cameraSettings.includes('${t("cameraMenuItem")} ${i + 1}'), "no hard-coded word order remains");
  check(/Array\.from\([^;]*\.trim\(\)\)\.slice\(0, 140\)\.join\(""\)/.test(read("main.js")), "the draft preview is cut by code point");
});

// 50. Rotation entry inputs carry an accessible name.
section(() => {
  const src = readEditor();
  check(src.includes('ta.setAttribute("aria-label", t("rotateEntryN").replace("{n}", () => String(i + 1)))'), "a rotation text field is named by its position");
});

// 51. Undo toast label is cut by code point.
section(() => {
  const src = readLibrary();
  check(src.includes('Array.from(String(found?.text || "").trim()).slice(0, 40).join("")'), "the undo label is cut by code point");
});

// 52. Expert value controls are named by their row label.
section(() => {
  const src = readExpert();
  const n = (src.match(/\.setAttribute\("aria-label", span\.textContent\)/g) || []).length;
  check(n === 5, "the input, slider, both select rows and the custom number are named (" + n + ")");
});

// 53. The expert colour swatch reopens at the colour last picked.
section(() => {
  const src = readExpert();
  check(src.includes("openColorPop(swatch, hexOut.textContent, setColor)"), "the popup starts at the live colour");
  check(!src.includes("openColorPop(swatch, cur, setColor)"), "no stale render-time colour is passed");
});

// 54. The custom-entry unit of a select row is localized and follows the count.
section(() => {
  const src = readExpert();
  check(src.includes("fmtUnitName(n, TIME_UNITS[cfg.unit], LANG)"), "the custom unit goes through the Intl unit name");
  check(!src.includes("unit.textContent = cfg.unit;"), "no raw config unit is written beside the number");
  const fn = extractBlock(src, "export function selectRow(");
  check((fn.match(/setUnit\(/g) || []).length >= 3, "the unit refreshes on resync and on a typed value");
});

// 55. A prompts-only import re-renders once and applies no settings.
section(() => {
  const src = read("settingsPanel.js");
  const fn = extractBlock(src, "export async function runImport(") + extractBlock(src, "async function showImported(");
  check((fn.match(/renderGrid\(/g) || []).length === 1, "the grid is built once after an import");
  check(!/applyTheme|applyTileStyle|applyBars|setLang\(/.test(fn), "no preference is re-applied after a prompts-only import");
});

// 56. The scale select follows the UI language.
section(() => {
  const src = read("settingsPanel.js");
  const sc = extractBlock(src, "export function fillScaleSelect(").replace("export ", "");
  check(sc.includes('style: "percent"') && !sc.includes("`${p}"), "scale options use the Intl percent style");
  check(!src.includes("fillUpdateIntervalSelect"), "the update interval select is gone");
  const lc = src.slice(src.indexOf('$("lang-select").addEventListener("change"'));
  check(/fillScaleSelect\("ui-scale", "uiScale"\)/.test(lc.slice(0, 900)), "a language switch refills the scale select");
});

// 57. The active view tab exposes its state.
section(() => {
  const src = read("views.js");
  check(/classList\.contains\("active"\)\) btn\.setAttribute\("aria-current", "true"\)/.test(src), "the active view tab carries aria-current");
});

// 58. The folder popover is a named container, not an empty menu.
section(() => {
  const f = read("gridFolders.js");
  check(/tileFolderPop\.setAttribute\("role", "dialog"\)/.test(f) && /tileFolderPop\.setAttribute\("aria-label", title\.textContent\)/.test(f), "the folder popover is a dialog named by the folder");
});

// 59. The themed select list announces its keyboard cursor through the active descendant.
section(() => {
  const src = read("selectpop.js");
  check(src.includes('row.id = `select-pop-opt-${pop.children.length}`'), "every option row has an id");
  check(extractBlock(src, "function highlight(").includes('"aria-activedescendant", rows[cursor].id'), "arrowing moves the active descendant");
  check(extractBlock(src, "export function closeValuePop(").includes('removeAttribute("aria-activedescendant")'), "closing clears it");
});

// 60. The error log list shows the date only; the origin id stays in the copy.
section(() => {
  const src = read("management.js");
  check(src.includes("head.textContent = new Date(entry.ts * 1000).toLocaleString(LANG);"), "the row head carries no raw origin id");
  check(extractBlock(src, "export async function copyErrorLogAll(").includes("${e.origin}"), "the copied text keeps the origin");
});

// 61. Global search announces its keyboard cursor and is a labelled listbox.
section(() => {
  const src = read("globalSearch.js");
  const html = read("index.html");
  check(/id="gs-results"[^>]*role="listbox"/.test(html), "the result container is a listbox");
  check(/id="gs-input"[^>]*aria-controls="gs-results"/.test(html), "the field controls the list");
  check(/aria-labelledby="global-search-title"/.test(html), "the dialog is named by its title");
  // Hit rows are built here; recent-search rows come from the shared row builder.
  check((src.match(/setAttribute\("role", "option"\)/g) || []).length === 1, "hit rows are options");
  check(/recentRow\(term, \{\s*id: `gs-opt-\$\{\+\+gsRowSeq\}`/.test(src), "recent rows get an id from the same counter");
  check(extractBlock(read("recentSearches.js"), "export function recentRow(").includes('row.setAttribute("role", "option")'), "recent rows are options");
  check(extractBlock(src, "export function gsSetActive(").includes('"aria-activedescendant"'), "the cursor row is the active descendant");
});

// 62. A failed var-window open clears only its own pending resolver.
section(() => {
  const src = read("promptVars.js");
  check(src.includes("if (varsWindowPending === resolve) varsWindowPending = null; resolve(false);"), "a newer pending resolver survives an older failed open");
});

// 63. Chain overview steps can be moved and removed by keyboard.
section(() => {
  const src = read("chain.js");
  check(src.includes("row.tabIndex = 0;"), "a step row is focusable");
  const kd = extractBlock(src, 'row.addEventListener("keydown"');
  check(kd.includes("removeChainStep(i)") && kd.includes("moveChainStep(i, i - 1)") && kd.includes("moveChainStep(i, i + 1)"), "Delete and Alt+arrows act on the step");
  const mv = extractBlock(src, "export function moveChainStep(").replace("export ", "");
  const sb = run("var chainSel = [1, 2, 3], pushed = 0; function refreshChainUi() {} function pushChainClipboard() { pushed++; } function focusChainStep() {} " + mv + "; moveChainStep(0, 1); var a = chainSel.join(); moveChainStep(2, 3); var b = chainSel.join(); moveChainStep(1, 0); var c = chainSel.join();", {});
  check(sb.a === "2,1,3" && sb.b === "2,1,3" && sb.c === "1,2,3", "a move reorders and an out of range move is ignored");
  // A blank-line chain hands its prompts to the copy one by one (the formatted copy keeps the
  // blank line in rich editors); any other separator sends the joined text only.
  const sepFns = ["export const CHAIN_SEPARATORS", "export function chainSeparator(", "export function chainText("]
    .map((h) => (h.endsWith("(") ? extractBlock(src, h) : src.slice(src.indexOf(h)).split("\n")[0]).replace("export ", ""));
  const push = extractBlock(src, "export function pushChainClipboard(").replace("export ", "");
  const pushRun = (sep) => run(
    "var sent = null, chainPushSeq = 0, chainPendingCommits = new Map(), chainSecret = new Set(), prompts = []; var chainSel = ['a', 'b'];" +
    " var chainTexts = new Map([['a', '1. one'], ['b', 'two']]); var settings = { ui_texts: { chainSeparator: " + JSON.stringify(sep) + " } };" +
    " function serialInvoke(k, c, args) { sent = args; return { then() { return { catch() {} }; } }; }" +
    sepFns.join("\n") + "\n" + push + "\npushChainClipboard();", {});
  const blank = pushRun("blank").sent, brk = pushRun("break").sent;
  check(blank.text === "1. one\n\ntwo" && JSON.stringify(blank.chainParts) === '["1. one","two"]', "a blank-line chain sends its prompts one by one");
  check(brk.text === "1. one\ntwo" && brk.chainParts === undefined, "another separator sends only the joined text");
});

// 64. The journal refetch drops stale results.
section(() => {
  const src = read("journal.js");
  const fn = extractBlock(src, "export async function loadJournal(");
  check(fn.includes("const seq = ++journalLoadSeq;") && fn.includes("if (seq !== journalLoadSeq) return;"), "an older refetch no longer overwrites a newer one");
  check(fn.indexOf("journalLog = log;") > fn.indexOf("if (seq !== journalLoadSeq) return;"), "the log is written only after the sequence check");
});

// 65. Undo of clear history merges counters instead of replacing them.
section(() => {
  const src = read("journal.js");
  const fn = extractBlock(src, "export function mergeRestoredCounts(").replace("export ", "");
  const sb = run(fn + "; var out = mergeRestoredCounts({ a: 3, b: 1 }, { a: 100, b: 50 }, { a: 2, c: 4 }, { a: 90, c: 200 });", {});
  check(sb.out.usage.a === 5 && sb.out.usage.b === 1 && sb.out.usage.c === 4, "counts add up");
  check(sb.out.lastUsed.a === 100 && sb.out.lastUsed.b === 50 && sb.out.lastUsed.c === 200, "the newer last-used time wins");
  const restore = extractBlock(src, "export async function restoreCopyHistory(");
  check(restore.includes("mergeRestoredCounts(") && restore.includes("usage: merged.usage"), "the restore sends the merged counters");
  check(src.includes("Copies made while the dialog was open"), "the snapshot is taken again after the confirmation");
});

// 66. The media bar names its seek and volume sliders.
section(() => {
  const media = read("media.js");
  check(media.includes("nameBtn(seek, L.seek);") && media.includes("nameBtn(vol, L.volume);"), "applyLabels names both sliders");
  check(read("core.js").includes('seek: t("mediaSeek"), volume: t("mediaVolume")'), "the main window passes both labels");
  check(read("floating.js").includes("seek: t.mediaSeek, volume: t.mediaVolume"), "the pill passes both labels");
});

// 67. The recent search list is announced as a combobox listbox.
section(() => {
  const src = read("windowChrome.js");
  const fn = extractBlock(src, "export function wireSearchSuggest(");
  check(/input\.setAttribute\("role", "combobox"\)/.test(fn) && /pop\.setAttribute\("role", "listbox"\)/.test(fn), "the field is a combobox and the list a listbox");
  const rowFn = extractBlock(read("recentSearches.js"), "export function recentRow(");
  check(rowFn.includes('row.setAttribute("role", "option")') && rowFn.includes("row.id = opts.id") && /recentRow\(term, \{\s*id: `\$\{popId\}-opt-/.test(fn), "each row is an option with an id");
  check(extractBlock(fn, "const hide = () =>").includes('input.setAttribute("aria-expanded", "false")'), "hide collapses the combobox");
  check(extractBlock(fn, "const setActive = (i) =>").includes('input.setAttribute("aria-activedescendant", rows[activeIdx].id)'), "the arrow keys move aria-activedescendant");
  check(fn.includes('input.setAttribute("aria-expanded", "true")'), "show expands the combobox");
});

// 68. The elevated language scan keeps one live poll chain.
section(() => {
  const src = read("dictation.js");
  const poll = extractBlock(src, "export function pollElevatedCaps(");
  check(poll.includes("const chain = st.elevChain = (st.elevChain || 0) + 1;"), "each poll start takes a new chain id");
  check(/if \(st\.elevChain !== chain\) return;\s+if \(--st\.elevLeft/.test(poll), "a stale chain stops after the await, before re-arming (a delivered list is kept first)");
  check(extractBlock(src, "export function closeLangsModal(").includes("st.elevChain = (st.elevChain || 0) + 1"), "closing the dialog retires the chain");
});

// 69. A pause started by a pointerdown on a drag region always ends, also when the window never
// moves (no pointerup, no onMoved): the settle timer, focus and the hard cap resume the toast.
section(() => {
  const core = read("core.js");
  let now = 1000;
  let nextId = 1;
  const timers = new Map();
  const classes = new Set();
  const doc = {};
  const docState = { hidden: false, addEventListener: (n, fn) => { doc[n] = fn; } };
  const win = {};
  const el = {};
  let moved = () => {};
  const advance = (ms) => {
    const end = now + ms;
    for (;;) {
      const due = [...timers.entries()].filter(([, t]) => t.at <= end).sort((a, b) => a[1].at - b[1].at)[0];
      if (!due) break;
      timers.delete(due[0]);
      now = due[1].at;
      due[1].fn();
    }
    now = end;
  };
  const code = `let toastTimer = null; let toastHideTimer = null;
${extractBlock(core, "export function hideToast(").replace("export ", "")}
${core.slice(core.indexOf("export const TOAST_RESUME_MIN_MS"), core.indexOf("// Default toast icon")).replace(/export /g, "")}
function showFor(ms) { clearTimeout(toastTimer); resetToastPause(); toastEl.classList.add("show"); armToastTimer(ms); }`;
  class FakeElement { closest() { return { getAttribute: () => "" }; } }
  const target = new FakeElement();
  const sb = run(code, {
    Date: { now: () => now }, Element: FakeElement,
    setTimeout: (fn, ms) => { const id = nextId++; timers.set(id, { fn, at: now + ms }); return id; },
    clearTimeout: (id) => { timers.delete(id); },
    toastEl: {
      classList: { add: (c) => classes.add(c), remove: (c) => classes.delete(c), contains: (c) => classes.has(c) },
      addEventListener: (n, fn) => { el[n] = fn; },
    },
    document: docState,
    window: { addEventListener: (n, fn) => { win[n] = fn; } },
    getCurrentWindow: () => ({ onMoved: (fn) => { moved = fn; return Promise.resolve(); } }),
  });
  check(typeof sb.showFor === "function" && typeof doc.pointerdown === "function", "the toast pause block loads in the sandbox");
  const shown = () => classes.has("show");
  // A plain click on the header: pointerdown only, nothing moves, nothing else fires.
  sb.showFor(2000);
  doc.pointerdown({ target });
  advance(300);
  check(shown(), "the toast is paused right after the press");
  advance(100 + 3000 - 1);
  check(shown(), "a still press leaves the toast at least the resume minimum");
  advance(2);
  check(!shown(), "a still press lets the toast end after the settle time, not after the 30 s cap");
  // A real drag: moves keep the pause, the last move starts the settle.
  sb.showFor(2000);
  doc.pointerdown({ target });
  for (let i = 0; i < 20; i++) { advance(200); moved(); }
  check(shown(), "the toast stays while the window keeps moving");
  advance(400 + 3000 + 10);
  check(!shown(), "the toast ends after the window stopped moving");
  // Focus ends a press at once.
  sb.showFor(2000);
  doc.pointerdown({ target });
  win.focus();
  advance(3000 + 10);
  check(!shown(), "window focus resumes a paused toast");
  // A hover pause has no upper limit; leaving resumes with the time that was left.
  sb.showFor(20000);
  advance(5000);
  el.pointerenter();
  advance(60000);
  check(shown(), "a toast hovered for 60 s is still shown");
  el.pointerleave();
  advance(15000 - 1);
  check(shown(), "after leaving, the toast keeps the remaining time");
  advance(2);
  check(!shown(), "after leaving, the toast hides once the remaining time is over");
  // A leave with less than the minimum left still gets the minimum.
  sb.showFor(2000);
  el.pointerenter();
  advance(120000);
  el.pointerleave();
  advance(3000 - 1);
  check(shown(), "a hovered toast gets at least the resume minimum after leaving");
  advance(2);
  check(!shown(), "and hides after it");
  // A pointerleave that never comes: losing focus or hiding the page resumes the clock.
  sb.showFor(2000);
  el.pointerenter();
  advance(60000);
  win.blur();
  advance(3000 + 10);
  check(!shown(), "window blur resumes a hovered toast whose pointerleave was lost");
  sb.showFor(2000);
  el.pointerenter();
  advance(60000);
  docState.hidden = true;
  doc.visibilitychange();
  advance(3000 + 10);
  docState.hidden = false;
  check(!shown(), "a hidden page resumes a hovered toast whose pointerleave was lost");
  // A visibilitychange to visible must not end a hover.
  sb.showFor(2000);
  el.pointerenter();
  doc.visibilitychange();
  advance(60000);
  check(shown(), "becoming visible keeps a hovered toast paused");
  el.pointerleave();
  advance(3000 + 10);
  // The cap still frees a window drag that never ends.
  sb.showFor(2000);
  doc.pointerdown({ target });
  for (let i = 0; i < 160; i++) { advance(200); moved(); }
  check(shown(), "a drag pause keeps the toast while the window moves");
  advance(31000);
  check(!shown(), "the cap still ends a drag pause that never settles");
  // A toast with an action button defaults to 20 s.
  check(/TOAST_ACTION_MS\s*=\s*20000/.test(core), "an action toast lasts 20 s by default");
  check(/duration \?\? \(action \? TOAST_ACTION_MS/.test(core), "toast() uses the action duration for an action");
});

