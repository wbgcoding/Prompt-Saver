// Main-window fixes (ui/main.js, library.js, core.js, ...): each section runs the real
// extracted source of the function in a vm, or reads the one source line that carries the fix.
// UI_CHECK_DIR points the test at another copy of ui/ (to prove it fails on older code).
// Run:  node tests/ui/main_window_fixes_check.js      Exit: 0 = clean, 1 = problems.
const fs = require("fs");
const path = require("path");
const vm = require("vm");

const uiDir = process.env.UI_CHECK_DIR || path.join(__dirname, "..", "..", "ui");
const read = (name) => fs.readFileSync(path.join(uiDir, name), "utf8").replace(/\r\n/g, "\n");
// The editor is split into several modules; its checks read the parts as one text, in source order.
const readEditor = () => ["editorKernel.js", "editorFields.js", "editorDraft.js", "editorSession.js", "editorVault.js", "editorMd.js", "editorHistory.js", "editorFile.js", "editorRotate.js", "editorBind.js", "editor.js"]
  .map((n) => read(n)).join("\n");
// The library is split into several modules; its checks read the parts as one text, in source order.
const readLibrary = () => ["libraryKernel.js", "libraryThumbs.js", "libraryFilters.js", "librarySearch.js", "libraryList.js", "libraryBatch.js", "libraryCopy.js", "libraryBind.js"]
  .map((n) => read(n)).join("\n").replace(/^import .*$/gm, "");
// The expert menu is split into several modules; its checks read them as one text.
const readExpert = () => ["expertMenu.js", "expertMenuRegistry.js", "expertMenuRows.js", "expertMenuLive.js", "expertMenuControls.js"]
  .filter((n) => fs.existsSync(path.join(uiDir, n))).map(read).join("\n");
function extractBlock(src, marker) {
  const start = src.indexOf(marker);
  if (start === -1) throw new Error(`could not find (text changed?): ${marker}`);
  const braceStart = src.indexOf("{", src.indexOf(")", start));
  let depth = 0;
  for (let i = braceStart; i < src.length; i++) {
    if (src[i] === "{") depth++;
    else if (src[i] === "}" && --depth === 0) return src.slice(start, i + 1);
  }
  throw new Error(`unbalanced braces after: ${marker}`);
}
const problems = [];
const check = (ok, what) => { if (!ok) problems.push(what); };
const pending = [];
const later = (fn) => { pending.push(fn().catch((e) => problems.push(String(e.message || e)))); };
const section = (fn) => { try { fn(); } catch (e) { problems.push(String(e.message || e)); } };
const run = (code, sandbox) => { vm.createContext(sandbox); vm.runInContext(code, sandbox); return sandbox; };

// 1. Escape and Tab dispatchers: every main-window overlay is in both cascades.
section(() => {
  const main = read("main.js");
  const tabAt = main.indexOf('if (e.key !== "Tab"');
  const escAt = main.indexOf('if (e.key !== "Escape")');
  const tabBlock = main.slice(tabAt, escAt);
  const escBlock = main.slice(escAt, main.indexOf('listen("theme-changed"'));
  for (const needle of ['$("global-search")', '$("theme-modal")', "bgOpsPop", "STACKED_DIALOGS"]) {
    if (needle === "STACKED_DIALOGS") {
      check(tabBlock.includes(needle), "Tab dispatcher misses the stacked dialogs");
      check(escBlock.includes("closeStackedDialog"), "Escape dispatcher misses the stacked dialogs");
    } else {
      check(tabBlock.includes(needle), `Tab dispatcher misses ${needle}`);
      check(escBlock.includes(needle), `Escape dispatcher misses ${needle}`);
    }
  }
  // Every overlay the dispatchers list must close through its own button or function.
  const listMatch = /const STACKED_DIALOGS = (\[[^\]]*\]);/.exec(main);
  check(!!listMatch, "STACKED_DIALOGS list not found");
  if (listMatch) {
    const ids = JSON.parse(listMatch[1]);
    for (const id of ["ocr-langs-modal", "ocr-modal", "batch-export-modal", "import-folder-modal", "import-preview-modal", "error-log-modal"]) {
      check(ids.includes(id), `${id} is not a stacked dialog`);
    }
    // closeStackedDialog closes the first visible one and reports it.
    const closed = [];
    const hiddenSet = new Set(ids);
    const closeMap = Object.fromEntries(ids.map((id) => [id, () => closed.push(id)]));
    const sandbox = run(
      `const STACKED_DIALOGS = ${listMatch[1]};\nconst STACKED_DIALOG_CLOSE = closeMap;\n${extractBlock(main, "function closeStackedDialog(")}`,
      { closeMap, stackedOpen: (id) => !hiddenSet.has(id) },
    );
    check(sandbox.closeStackedDialog() === false && closed.length === 0, "closeStackedDialog with nothing open must do nothing");
    hiddenSet.delete("import-preview-modal");
    hiddenSet.delete("error-log-modal");
    check(sandbox.closeStackedDialog() === true && closed.join() === "import-preview-modal", `closeStackedDialog closes the topmost open one (got ${closed})`);
  }
});

// 2. Selection Escape listeners stand back for any other open overlay.
section(() => {
  const lib = readLibrary();
  const make = (open, libraryFront, popOpen = false, ctxOpen = false) => run(extractBlock(lib, "export function otherOverlayOpen(").replace("export ", ""), {
    isValuePopOpen: () => popOpen,
    $: (id) => ({ classList: { contains: (c) => id === "ctx" && c === "hidden" && !ctxOpen } }),
    document: {
      body: { classList: { contains: (c) => c === "library-front" && libraryFront } },
      querySelectorAll: () => open.map((id) => ({ id })),
    },
  });
  check(make([], false).otherOverlayOpen("") === false, "no overlay open: selection may take Escape");
  check(make(["library"], false).otherOverlayOpen("library") === false, "only the library itself is open");
  check(make(["library", "confirm-modal"], false).otherOverlayOpen("library") === true, "a confirm over the library keeps Escape");
  check(make(["modal"], false).otherOverlayOpen("") === true, "the editor open: the grid selection keeps its hands off Escape");
  check(make(["library", "settings"], true).otherOverlayOpen("library") === false, "settings under a raised library do not count");
  check(make(["library", "settings", "confirm-modal"], true).otherOverlayOpen("library") === true, "a confirm over a raised library still counts");
  check(make([], false, true).otherOverlayOpen("") === true, "an open value list keeps Escape for itself");
  check(make([], false, false, true).otherOverlayOpen("") === true, "an open tile menu keeps Escape for itself");
  check(/Escape" && libSelectMode[^\n]*otherOverlayOpen\("library"\)/.test(lib), "library select Escape listener must use otherOverlayOpen");
  check(/Escape" && gridSelected\.size[^\n]*otherOverlayOpen\(""\)/.test(lib), "grid select Escape listener must use otherOverlayOpen");
});

// 3. Add to layout never picks a folder's cell.
section(() => {
  const lib = readLibrary();
  const at = lib.indexOf("classList.contains(\"lib-add\")");
  const seg = lib.slice(at, at + 1500);
  check(/foldersOfView\(view\.id\)/.test(seg) && seg.indexOf("foldersOfView") < seg.indexOf("firstFree("), "add-to-layout must count folder cells as occupied before firstFree");
});

// 4. Media-meta backfill repaints once for a burst of answers and not at all while the panel is closed.
section(() => {
  const lib = readLibrary();
  const timers = new Map();
  let nextId = 1;
  let hidden = false;
  const sandbox = run(
    `const backfillRepaint = new Map();\n${extractBlock(lib, "function scheduleBackfillRepaint(")}`,
    {
      libraryEl: { classList: { contains: () => hidden } },
      setTimeout: (fn) => { const id = nextId++; timers.set(id, fn); return id; },
      clearTimeout: (id) => { timers.delete(id); },
    },
  );
  let paints = 0;
  const rerender = () => { paints++; };
  for (let i = 0; i < 20; i++) sandbox.scheduleBackfillRepaint(rerender);
  for (const [id, fn] of [...timers]) { timers.delete(id); fn(); }
  check(paints === 1, `20 backfill answers repaint once (got ${paints})`);
  hidden = true;
  sandbox.scheduleBackfillRepaint(rerender);
  for (const [id, fn] of [...timers]) { timers.delete(id); fn(); }
  check(paints === 1, "a closed library is not repainted by a backfill answer");
});

// 5. Keyboard activation in the grid: a focused control keeps Enter/Space, a cooldown shakes the tile.
section(() => {
  const cf = read("copyFlow.js");
  const keyFn = run(extractBlock(cf, "function controlOwnsActivateKey("), {}).controlOwnsActivateKey;
  const target = (matches) => ({ closest: (sel) => (sel.split(",").map((x) => x.trim()).some((x) => matches.includes(x)) ? {} : null) });
  check(keyFn(target(["button"])) === true, "Enter on a focused button must not copy the focused tile");
  check(keyFn(target(["select"])) === true, "Enter on a focused select must not copy the focused tile");
  check(keyFn(target(["[tabindex]"])) === true, "Enter on a tabindex element must not copy the focused tile");
  check(keyFn(target([])) === false, "Enter on the plain page still activates the focused tile");
  check(/&& kbFocus && !controlOwnsActivateKey\(e\.target\)/.test(cf), "the Enter/Space branch must ask controlOwnsActivateKey");
  check(/if \(!kbFocus \|\| !flag\("chainPrompts"\)/.test(cf), "Shift arms chain mode only while the focus ring is in use");

  let cooling = true;
  const timers = [];
  const sandbox = run(extractBlock(cf, "export function blockedByCooldown(").replace("export ", ""), {
    copyOnCooldown: () => cooling,
    setTimeout: (fn) => timers.push(fn),
  });
  const classes = new Set();
  const el = { classList: { add: (c) => classes.add(c), remove: (c) => classes.delete(c) } };
  check(sandbox.blockedByCooldown("a", el) === true && classes.has("cooldown-blocked"), "a blocked keyboard activation shakes the tile");
  timers.forEach((fn) => fn());
  check(!classes.has("cooldown-blocked"), "the shake class is removed again");
  check(sandbox.blockedByCooldown("a", null) === true, "a blocked copy without a tile element still reports blocked");
  cooling = false;
  check(sandbox.blockedByCooldown("a", el) === false && !classes.has("cooldown-blocked"), "no cooldown: nothing blocked, nothing shaken");
  check(/if \(blockedByCooldown\(id, el\)\) return;\n  if \(dialogTokens/.test(cf), "activateTile must use the shared cooldown shake");
});

// 6. Launch-time steps: a failing consent write or a failing step does not stop the ones after it.
section(() => {
  const main = read("main.js");
  const toasts = [];
  const sbG = run(extractBlock(main, "async function runGuarded("), { errToast: (e) => toasts.push(String(e)) });
  const order = [];
  later(async () => {
    await sbG.runGuarded(async () => { throw new Error("boom"); });
    await sbG.runGuarded(async () => { order.push("second"); });
    check(order.join() === "second" && toasts.length === 1, "a failing launch step is reported and the next one still runs");
  });
  check(/runGuarded\(\(\) => maybeOpenFirstRunTour\(sealWarned\)\)/.test(main) && /runGuarded\(maybeOfferEditorDraftRecovery\)/.test(main), "the reveal chain guards the tour and the draft recovery");

  const settings = { update_consent: "unasked", auto_update: true };
  const errs = [];
  let invokeFails = true;
  const sbC = run(extractBlock(main, "async function maybeAskUpdateConsent("), {
    settings, flag: () => false, demoActive: () => false, t: (k) => k, errToast: (e) => errs.push(String(e)),
    confirmDialog: async () => true,
    invoke: async (cmd) => { if (cmd === "set_update_consent" && invokeFails) throw new Error("locked"); },
  });
  later(async () => {
    await sbC.maybeAskUpdateConsent(false);
    check(errs.length === 1 && settings.update_consent === "unasked", "a refused consent write is reported and leaves the question open");
    invokeFails = false;
    await sbC.maybeAskUpdateConsent(false);
    check(settings.update_consent === "yes", "an accepted consent write is remembered");
  });
  check(/toLocaleString\(LANG\)/.test(main), "the crash-draft time is formatted in the UI language");
});

// 7. A toast shown right after hideToast() is not hidden by the stale 200 ms timer.
section(() => {
  const core = read("core.js");
  const timers = new Map();
  let nextId = 1;
  const classes = new Set(["show"]);
  const sandbox = run(`let toastHideTimer = null; let toastTimer = null; const resetToastPause = () => {};\n${extractBlock(core, "export function hideToast(").replace("export ", "")}`, {
    toastEl: { classList: { remove: (c) => classes.delete(c), add: (c) => classes.add(c) } },
    setTimeout: (fn) => { const id = nextId++; timers.set(id, fn); return id; },
    clearTimeout: (id) => { timers.delete(id); },
  });
  sandbox.hideToast();
  sandbox.hideToast();
  check(timers.size === 1, `hideToast keeps a single pending hide timer (got ${timers.size})`);
  const toastHead = core.slice(core.indexOf("export function toast("), core.indexOf("export function toast(") + 200);
  check(/clearTimeout\(toastHideTimer\)/.test(toastHead), "toast() must cancel the pending hide timer first");
});

// 8. Tile drag cleanup and the move undo.
section(() => {
  const gf = read("gridFolders.js");
  const removed = [];
  const layer = (name) => ({ classList: { remove: (c) => removed.push(name + ":" + c), add: () => {} } });
  const sandbox = run(extractBlock(gf, "export function endMemberDragLayers(").replace("export ", ""), {
    tileFolderBackdrop: layer("backdrop"), tileFolderPop: layer("pop"),
  });
  sandbox.endMemberDragLayers();
  check(removed.join() === "backdrop:member-dragging,pop:member-dragging", "endMemberDragLayers frees both folder layers");
  const closeFn = extractBlock(gf, "export function closeTileFolderPop(");
  check(/endMemberDragLayers\(\)/.test(closeFn), "closing a folder popover frees the drag layers");
  const tiles = read("tiles.js");
  const cancelAt = tiles.indexOf('addEventListener("pointercancel"');
  check(/endMemberDragLayers\(\)/.test(tiles.slice(cancelAt, cancelAt + 700)), "pointercancel frees the folder layers");
  check(/undoToast\(t\("tileMoved"\)/.test(tiles), "the tile move offers its undo through undoToast");
  check(/toast\(t\("undoNotHere"\)\)/.test(tiles), "an undo after a view switch says so");
  check(/lock\.innerHTML = LOCK_SVG;/.test(tiles), "the tile lock badge reuses LOCK_SVG");
});

// 9. Views: one save per dialog confirm, a refused grid write restores the size boxes,
// a cancelled tab drag lets go, the test hooks stay out of the shipped window.
section(() => {
  const views = read("views.js");
  let release;
  const calls = [];
  const sb = run(`let viewModalSaving = false;\n${extractBlock(views, "export async function confirmViewModal(").replace("export ", "")}`, {
    viewModal: { name: { value: "Work", focus: () => {} } },
    viewModalId: null, viewModalColor: "",
    settings: { views: [] }, clampGrid: (v) => v,
    invoke: (cmd) => { calls.push(cmd); return new Promise((r) => { release = () => r({}); }); },
    assignSettings: () => {}, errToast: () => {}, closeViewModal: () => {}, renderViews: () => {}, renderGrid: async () => {},
  });
  later(async () => {
    const a = sb.confirmViewModal();
    const b = sb.confirmViewModal();
    release();
    await Promise.all([a, b]);
    check(calls.filter((c) => c === "add_view").length === 1, `two fast confirms create one view (got ${calls.length} calls)`);
    const c = sb.confirmViewModal();
    release();
    await c;
    check(calls.length === 2, "a later confirm works again after the first finished");
  });

  const inputs = { "qg-cols": { value: "9" }, "qg-rows": { value: "9" } };
  const toasts = [];
  let rendered = 0;
  const sb2 = run(extractBlock(views, "async function applyViewGrid("), {
    $: (id) => inputs[id], activeView: () => ({ cols: 3, rows: 2 }),
    invoke: async () => { throw new Error("locked"); }, assignSettings: () => {},
    errToast: (e) => toasts.push(String(e)), renderGrid: async () => { rendered++; },
  });
  later(async () => {
    await sb2.applyViewGrid({ id: "v", cols: 3, rows: 2 }, 9, 9);
    check(toasts.length === 1 && rendered === 0, "a refused grid write is reported and nothing is redrawn");
    check(inputs["qg-cols"].value === 3 && inputs["qg-rows"].value === 2, "the size boxes show the real grid again");
  });

  const wire = extractBlock(views, "export function wireViews(");
  check(/addEventListener\("pointercancel"[\s\S]*tabDrag = null/.test(wire), "a cancelled tab press ends the drag");
  check(/if \(window\.__SMOKE_ERRORS__\) \{\s*window\.__runViewMutation/.test(wire), "the view-mutation test hooks exist only under the test stub");
});

// 10. A cancelled fill-in dialog does not use up a counter value.
section(() => {
  const pv = read("promptVars.js");
  let counter = 0;
  let answer = null;
  const sb = run(extractBlock(pv, "export async function resolveVarsList(").replace("export ", ""), {
    CLIP_VAR_MAX: 10, toast: () => {}, t: (k) => k,
    extractVars: (text) => text.split(" "),
    parseVar: (tok) => ({ name: tok }),
    isDynVar: (name) => name === "@counter",
    dynName: (raw) => (raw.startsWith("@") ? raw.slice(1) : ""),
    dynValue: (name, now, ctx) => (name === "counter" ? String(ctx.counter) : name),
    fillVars: (text, values) => text.split(" ").map((tok) => values[tok] ?? tok).join(" "),
    nextVarCounter: () => ++counter,
    promptVarsWindow: async () => answer,
    invoke: async () => "",
  });
  later(async () => {
    answer = null; // the dialog is cancelled
    const cancelled = await sb.resolveVarsList(["@counter name"]);
    check(cancelled === null && counter === 0, `a cancelled dialog leaves the counter alone (counter ${counter})`);
    answer = { name: "Ann" };
    const done = await sb.resolveVarsList(["@counter name"]);
    check(counter === 1 && done[0] === "1 Ann", `a finished dialog uses one counter value (got ${JSON.stringify(done)}, counter ${counter})`);
    const only = await sb.resolveVarsList(["@counter"]);
    check(counter === 2 && only[0] === "2", "a text with only the counter still gets the next value");
  });
});

// 11. The live theme preview tells the other windows once per frame.
section(() => {
  const th = read("theme.js");
  const frames = new Map();
  let nextFrame = 1;
  const sent = [];
  const code = [
    "let themeBroadcastFrame = 0;\nlet themeBroadcastPending = null;",
    extractBlock(th, "function broadcastThemeSoon("),
    extractBlock(th, "function cancelThemeBroadcast("),
  ].join("\n");
  const sb = run(code, {
    requestAnimationFrame: (fn) => { const id = nextFrame++; frames.set(id, fn); return id; },
    cancelAnimationFrame: (id) => { frames.delete(id); },
    broadcastTheme: (theme, vars) => sent.push({ theme, vars }),
  });
  const vars = { "--bg": "#000" };
  for (let i = 0; i < 30; i++) { vars["--bg"] = "#" + i; sb.broadcastThemeSoon("dark", vars); }
  check(sent.length === 0 && frames.size === 1, "30 drag steps queue a single frame");
  for (const [id, fn] of [...frames]) { frames.delete(id); fn(); }
  check(sent.length === 1 && sent[0].vars["--bg"] === "#29", `one broadcast with the latest colours (got ${JSON.stringify(sent)})`);
  sb.broadcastThemeSoon("dark", vars);
  sb.cancelThemeBroadcast();
  check(frames.size === 0, "a revert cancels the queued preview frame");
  const preview = extractBlock(th, "export function previewThemeDraft(");
  check(/broadcastThemeSoon\(/.test(preview) && !/\bbroadcastTheme\(/.test(preview), "previewThemeDraft uses the throttled broadcast");
});

// 12. A refused write puts the previous value back instead of leaving UI and backend apart.
section(() => {
  const em = readExpert();
  const settings = { ui_values: { gridMax: 8 } };
  let rendered = 0;
  let fail = true;
  const toasts = [];
  const code = [
    "const offAtZeroWas = {};\nconst valueBeforeDrag = {};\nlet liveRenderQueued = false;\nlet expertOnlyChanged = false;",
    extractBlock(em, "export function previewValue(").replace("export ", ""),
    extractBlock(em, "async function afterValueWrite("),
    extractBlock(em, "export async function commitValue(").replace("export ", ""),
  ].join("\n");
  const sb = run(code, {
    EXPERT_VALUES: {}, settings, val: (k) => settings.ui_values[k] || 0, fillScaleSelect() {},
    applyValues: () => {}, refreshTiles: async () => {}, renderGrid: async () => {}, renderExpert: () => { rendered++; }, syncRowReset: () => {},
    requestAnimationFrame: () => 0, errToast: (e) => toasts.push(String(e)),
    invoke: async () => { if (fail) throw new Error("locked"); },
  });
  later(async () => {
    sb.previewValue("gridMax", 12); // dragging
    sb.previewValue("gridMax", 14);
    await sb.commitValue("gridMax", 14);
    check(settings.ui_values.gridMax === 8, `a refused slider write restores the value the drag started from (got ${settings.ui_values.gridMax})`);
    check(toasts.length === 1 && rendered === 1, "the failure is reported and the control redrawn");
    await sb.commitValue("newKey", 3);
    check(!("newKey" in settings.ui_values), "a refused write of a key that was unset removes it again");
    fail = false;
    sb.previewValue("gridMax", 10);
    await sb.commitValue("gridMax", 10);
    check(settings.ui_values.gridMax === 10, "an accepted write keeps the new value");
  });
  const sp = read("settingsPanel.js");
  check(/settings\.theme = prevTheme;/.test(sp), "a refused theme write restores settings.theme");
  check(/set_language[\s\S]{0,200}setLangSelect\(\);/.test(sp), "a refused language write restores the select");
  check(/\[key\]: !next/.test(read("gridMenus.js")), "a refused toolbar switch is flipped back");
});

// 13. Background job labels have their own strings; empty values use one shared mark.
section(() => {
  const bg = read("bgOps.js");
  const sb = run(extractBlock(bg, "export function bgOpLabel(").replace("export ", ""), { t: (k) => k });
  const labels = ["export", "convert", "ocr-index", "ffmpeg-download"].map((k) => sb.bgOpLabel(k));
  check(new Set(labels).size === 4 && labels.every((l) => /^bgOpLabel/.test(l)), `each job kind has its own label key (got ${labels})`);
  const bs = String.fromCharCode(92);
  for (const file of ["bgOps.js", "backups.js", "dictation.js", "management.js"]) {
    check(!read(file).includes(bs + "u2014"), `${file} writes no em dash escape`);
  }
  check(read("core.js").includes('export const EMPTY_VALUE = "' + bs + 'u2013";'), "core.js defines EMPTY_VALUE as a lone en dash");
  check(read("backups.js").includes('armButton(del, t("deleteConfirmArmed"))'), "the armed delete label is a translated string");
});

// 14. Destructive one-click clears now ask first.
section(() => {
  const mg = read("management.js");
  let answer = false;
  const calls = [];
  const sb = run(`let errorLogList = ["a"];\n${extractBlock(mg, "export async function clearErrorLogAll(").replace("export ", "")}`, {
    t: (k) => k, confirmDialog: async () => answer, invoke: async (c) => { calls.push(c); },
    errToast: () => {}, renderErrorLogList: () => {},
  });
  later(async () => {
    await sb.clearErrorLogAll();
    check(calls.length === 0, "declining the confirm keeps the error log");
    answer = true;
    await sb.clearErrorLogAll();
    check(calls.join() === "clear_error_log", "confirming clears the error log");
  });
  const em = read("manager.js");
  const at = em.indexOf('invoke("media_delete_now"');
  check(at > 0 && em.slice(at - 400, at).includes("mmDeleteNowAsk"), "deleting a discarded file asks first");
});

// 15. The chain overview keeps the placeholder syntax of the copy path: same pattern, same reserved names.
section(() => {
  const literal = (src, name) => {
    const m = new RegExp("const " + name + " = (/.*/[a-z]*);").exec(src);
    if (!m) throw new Error("pattern not found: " + name);
    return m[1];
  };
  const list = (src, name) => {
    const m = new RegExp("const " + name + " = \\[([^\\]]*)\\]").exec(src);
    if (!m) throw new Error("list not found: " + name);
    return m[1].replace(/\s+/g, " ").trim();
  };
  const chain = read("chainvars.js");
  check(literal(chain, "CHAIN_VAR_RE") === literal(read("floatShared.js"), "VAR_RE"), "CHAIN_VAR_RE drifted from VAR_RE in floatShared.js");
  check(list(chain, "CHAIN_DYN_VARS") === list(read("promptVars.js"), "DYN_VARS"), "CHAIN_DYN_VARS drifted from DYN_VARS in promptVars.js");
});

// 16. Grid tile and folder member tile derive their media and type badge in one place.
section(() => {
  const tiles = read("tiles.js");
  const code = [extractBlock(tiles, "export function tileMedia(").replace("export ", ""), extractBlock(tiles, "export function tileTypeIcon(").replace("export ", "")].join("\n");
  const sb = run(code, {
    mediaKind: (path) => (/\.mp4$/.test(path) ? "video" : /\.png$/.test(path) ? "image" : /\.gif$/.test(path) ? "gif" : ""),
    hasImage: (p) => !!p.has_image, imageOf: (p) => (p.has_image ? "data:x" : ""),
    ICON_VIDEO: "V", ICON_IMAGE: "I", ICON_PDF: "P", ICON_FILE: "F", PDF_EXT: /\.pdf$/i,
  });
  const m = sb.tileMedia({ file_path: "a.mp4", icon_path: "" });
  check(m.kind === "video" && m.showKind === "video" && m.showPath === "a.mp4" && !m.has, "a video file shows as a video");
  const m2 = sb.tileMedia({ file_path: "a.txt", icon_path: "b.gif" });
  check(m2.showKind === "gif" && m2.showPath === "b.gif", "an icon path wins for display when there is no stored image");
  const m3 = sb.tileMedia({ has_image: true, file_path: "a.png" });
  check(m3.has && m3.stored === "data:x" && m3.showKind === "", "a stored image decides the layout");
  check(sb.tileTypeIcon({ file_path: "a.mp4" }, "video") === "V" && sb.tileTypeIcon({ file_path: "a.pdf" }, "") === "P"
    && sb.tileTypeIcon({ file_path: "a.zip" }, "") === "F" && sb.tileTypeIcon({ copy_image: true }, "") === "I" && sb.tileTypeIcon({}, "") === "", "type badge icon by what the button copies");
  const gf = read("gridFolders.js");
  check(/tileMedia\(p\)/.test(gf) && /tileTypeIcon\(p, kind\)/.test(gf), "the folder member tile uses the shared helpers");
  check(/data-folder-id="\$\{CSS\.escape\(f\.id\)\}"/.test(gf), "the folder tile lookup escapes the id");
});

// 17. A text dropped into a field stays with the field.
section(() => {
  const ed = readEditor();
  const sb = run(extractBlock(ed, "function dropTargetsField("), {});
  const target = (matches) => ({ target: { closest: (sel) => (sel.split(",").some((x) => matches.includes(x.trim())) ? {} : null) } });
  check(sb.dropTargetsField(target(["textarea"])) === true, "a drop on a textarea is left to the field");
  check(sb.dropTargetsField(target(["input"])) === true, "a drop on an input is left to the field");
  check(sb.dropTargetsField(target(["[contenteditable]"])) === true, "a drop on an editable element is left to the field");
  check(sb.dropTargetsField(target([])) === false, "a drop on the page still creates a prompt");
  check(/if \(dropTargetsField\(e\)\) return/.test(ed), "the window drop handler asks dropTargetsField");
});

// 18. U7: a close request is ignored while a save is in flight.
section(() => {
  const ed = readEditor();
  const mk = (saving) => run(
    `let modalSaving = ${saving};\nvar confirmAsked = 0;\nfunction flag() { return true; }\nconst modalState = { mode: "create" };\nfunction modalSnapshot() { return "x"; }\nlet modalInitial = "";\nconst confirmDialog = async () => { confirmAsked++; return "alt"; };\nfunction t(k) { return k; }\n${extractBlock(ed, "export async function confirmDiscardIfDirty(").replace("export ", "")}`,
    {},
  );
  const sb = mk(true);
  later(async () => {
    check((await sb.confirmDiscardIfDirty()) === false && sb.confirmAsked === 0, "no discard prompt and no close while a save is in flight");
    const idle = mk(false);
    check((await idle.confirmDiscardIfDirty()) === true, "an idle editor still asks and closes");
  });
  check(/export function closeModal\(\) \{\n  \/\/[^\n]*\n  if \(modalSaving\) return;/.test(ed), "closeModal waits for the save in flight");
});

// 19. U25: a failed safety backup before a wipe asks before the wipe goes on.
section(() => {
  const sp = read("settingsPanel.js");
  const src = extractBlock(sp, "export async function maybeBackupBeforeWipe(").replace("export ", "");
  const make = (backupFails, answer) => {
    const asked = [];
    const sb = run(src, {
      flag: () => true, val: () => 3, t: (k) => k, errText: (e) => String(e),
      invoke: async () => { if (backupFails) throw "disk-full"; },
      confirmDialog: async (o) => { asked.push(o); return answer; },
    });
    return { sb, asked };
  };
  later(async () => {
    const ok = make(false, false);
    check((await ok.sb.maybeBackupBeforeWipe("delete")) === true && ok.asked.length === 0, "a made backup lets the wipe go on without a question");
    const no = make(true, false);
    check((await no.sb.maybeBackupBeforeWipe("delete")) === false && no.asked.length === 1, "a failed backup, Cancel: the wipe stops");
    check(no.asked[0] && no.asked[0].focusCancel === true && no.asked[0].message === "backupFailedDelete", "the question defaults to Cancel and names the delete");
    const yes = make(true, true);
    check((await yes.sb.maybeBackupBeforeWipe("reset")) === true, "a failed backup, confirmed: the reset goes on");
  });
  check(/if \(!\(await maybeBackupBeforeWipe\("delete"\)\)\) return;/.test(sp) && /if \(!\(await maybeBackupBeforeWipe\("reset"\)\)\) return;/.test(sp), "both wipes honour the answer");
});

// 20. U57: the Escape dispatcher bows out for the tour like the Tab trap does.
section(() => {
  const main = read("main.js");
  const escAt = main.indexOf('if (e.key !== "Escape")');
  const escBlock = main.slice(escAt, main.indexOf('listen("theme-changed"'));
  const guardAt = escBlock.indexOf('$("tour-modal").classList.contains("hidden") && $("confirm-modal").classList.contains("hidden")');
  check(guardAt > 0 && guardAt < escBlock.indexOf("closeShortcutsModal"), "Escape returns early while the tour is topmost, before any overlay closes");
});

// 21. U1: the thumb cache prune builds the live id set once, not a scan per cached id.
section(() => {
  const src = extractBlock(read("core.js"), "export function pruneThumbCache(").replace("export ", "");
  let reads = 0;
  const list = [{ id: "a" }, { id: "b" }];
  const prompts = new Proxy(list, { get(t, k) { if (k === "some") reads += 100; return t[k]; } });
  const sb = run(src, { prompts });
  const cache = new Map([["a", 1], ["b", 2], ["gone", 3]]);
  sb.pruneThumbCache(cache);
  check([...cache.keys()].join() === "a,b", "prune drops only ids no prompt has");
  check(reads === 0, "prune does not scan the prompts once per cached id");
});

// 22. U5: the grid batch bar builds its palette once and keeps a picked view while the selection grows.
section(() => {
  const lib = readLibrary();
  const bc = extractBlock(lib, "export function buildBatchColors(").replace("export ", "");
  let built = 0;
  const wrap = { childElementCount: 0 };
  const sb = run(bc, { $: () => wrap, doGridBatch() {}, doBatch() {}, openColorPop() {}, buildSwatches: () => { built++; wrap.childElementCount = 5; } });
  sb.buildBatchColors("grid-batch-colors");
  sb.buildBatchColors("grid-batch-colors");
  check(built === 1, "the batch palette is built once, not on every checkbox click");
  const upd = extractBlock(lib, "export function updateGridBatchBar(").replace("export ", "");
  const make = (hidden) => {
    let filled = 0;
    const bar = { classList: { contains: () => hidden, toggle() {} } };
    const el = { classList: { toggle() {} }, textContent: "" };
    const s = run(upd, { $: (id) => (id === "grid-batch-bar" ? bar : el), gridSelected: new Set(["a"]), t: () => "", LANG: "en", tagsOn: () => true, buildBatchColors() {}, fillBatchViews: () => { filled++; } });
    s.updateGridBatchBar();
    return filled;
  };
  check(make(true) === 1, "the view list is filled when a selection starts");
  check(make(false) === 0, "the view list is left alone while the bar is already showing");
});

// 23. U8: closing the editor drops the draft only after a tick's write has landed.
section(() => {
  const ed = readEditor();
  const src = ["let draftWrite = null;", extractBlock(ed, "export async function saveDraftNow(").replace("export ", ""), extractBlock(ed, "export async function discardEditorDraft(").replace("export ", "")].join("\n");
  later(async () => {
    const log = [];
    let release;
    const gate = new Promise((r) => { release = r; });
    const sb = run(src, {
      draftEditorFields: () => ({ promptId: "x", name: "n", text: "t", variants: "[]" }),
      draftLastSaved: null,
      invoke: async (cmd) => { if (cmd === "save_editor_draft") { await gate; log.push("saved"); } else log.push("discarded"); },
    });
    const tick = sb.saveDraftNow();
    const drop = sb.discardEditorDraft();
    await new Promise((r) => setTimeout(r, 5));
    check(log.length === 0, "the discard waits while the draft write is in flight");
    release();
    await Promise.all([tick, drop]);
    check(log.join() === "saved,discarded", "the discard lands after the write");
    const idle = [];
    const sb2 = run(src, { draftEditorFields: () => null, invoke: async (c) => { idle.push(c); } });
    await sb2.discardEditorDraft();
    check(idle.join() === "discard_editor_draft", "an idle editor discards at once");
  });
  check(!/invoke\("discard_editor_draft"\)\.catch/.test(ed), "no unordered discard call is left in the editor");
});

// 24. U9: typing keeps the chip row; only a flag change or an explicit refresh rebuilds it.
section(() => {
  const ed = readEditor();
  const src = extractBlock(ed, "export function renderVarHelper(").replace("export ", "");
  const make = (dynOn) => {
    const chips = { childElementCount: 0, classList: { toggle() {} }, appendChild() { this.childElementCount++; }, set innerHTML(_) { this.childElementCount = 0; } };
    const other = { classList: { toggle() {} } };
    const doc = { createElement: () => ({ addEventListener() {}, set className(_) {} }) };
    const sb = run(src, { $: (id) => (id === "modal-vars-chips" ? chips : other), flag: (k) => (k === "dynVars" ? dynOn : false), document: doc, DYN_VARS: ["a", "b", "c"], dynToken: (n) => n, t: (k) => k, DYN_TIPS: { a: "", b: "", c: "" }, insertVarToken() {} });
    return { sb, chips };
  };
  const on = make(true);
  on.sb.renderVarHelper();
  const first = on.chips.childElementCount;
  let rebuilt = 0;
  const orig = Object.getOwnPropertyDescriptor(on.chips, "innerHTML");
  Object.defineProperty(on.chips, "innerHTML", { set(v) { rebuilt++; orig.set.call(on.chips, v); }, configurable: true });
  on.sb.renderVarHelper(false);
  check(first === 3 && on.chips.childElementCount === 3 && rebuilt === 0, "typing does not rebuild matching chips");
  on.sb.renderVarHelper();
  check(rebuilt === 1 && on.chips.childElementCount === 3, "a plain render still rebuilds the chips");
  const fresh = make(true);
  fresh.sb.renderVarHelper(false);
  check(fresh.chips.childElementCount === 3, "typing still builds chips that are missing");
  check(/syncVarsUi\(modal\.root\.classList\.contains\("tall"\), rotationUiOn\(\), true\), 60\)/.test(ed), "the input handler settles for 60 ms");
});

// 25. Expert menu: a refused write puts the previous value back instead of keeping the optimistic one.
section(() => {
  const src = readExpert();
  const persist = extractBlock(src, "export async function persistUiText(").replace("export ", "");
  const reset = extractBlock(src, "async function afterFlagWrite(") + "\n" + extractBlock(src, "async function afterValueWrite(") + "\n" + extractBlock(src, "export async function resetOneExpertValue(").replace("export ", "");
  const make = (fail, settings) => {
    const toasts = [];
    const sb = run([persist, reset].join("\n"), {
      settings, invoke: async () => { if (fail) throw new Error("denied"); }, errToast: (e) => toasts.push(String(e.message || e)),
      toast() {}, t: (k) => k, offerClipInboxCleanup: async () => {}, shipsOn: () => true, applyFlags() {}, applyValues() {}, fitAllTiles() {}, refreshTiles: async () => {},
      renderGrid: async () => {}, renderExpert() {}, TILE_DOM_FLAGS: new Set(), EXPERT_VALUES: { gap: { def: 9 } }, EXPERT_SELECTS: {}, EXPERT_DROPDOWNS: {},
    });
    return { sb, toasts };
  };
  later(async () => {
    const kept = { ui_texts: { ocrLang: "eng" } };
    const a = make(true, kept);
    const ok = await a.sb.persistUiText("ocrLang", "deu");
    check(ok === false && kept.ui_texts.ocrLang === "eng" && a.toasts.length === 1, "a refused text write keeps the old value");
    const fresh = { ui_texts: {} };
    const b = make(true, fresh);
    await b.sb.persistUiText("voiceLang", "de");
    check(!("voiceLang" in fresh.ui_texts), "a refused first write leaves no key behind");
    const good = { ui_texts: {} };
    const c = make(false, good);
    check((await c.sb.persistUiText("voiceLang", "de")) === true && good.ui_texts.voiceLang === "de", "an accepted write stays");
    const flags = { ui_flags: { dynVars: false }, ui_values: { gap: 3 } };
    const d = make(true, flags);
    await d.sb.resetOneExpertValue("flags", "dynVars");
    await d.sb.resetOneExpertValue("values", "gap");
    check(flags.ui_flags.dynVars === false && flags.ui_values.gap === 3, "a refused reset keeps the flag and the value");
  });
});

// 26. Expert menu: the screenshot format toggles the quality row; a refused select write rolls back.
section(() => {
  const src = readExpert();
  const dd = extractBlock(src, "export function dropdownRow(");
  check(/key === "screenshotFormat"[\s\S]*snipSaveQuality[\s\S]*classList\.toggle\("hidden"/.test(dd), "the format dropdown toggles the quality row");
  const sel = extractBlock(src, "export function selectRow(").replace("export ", "");
  const el = () => {
    const cl = new Set();
    return { value: "", dataset: {}, children: [], classList: { toggle: (c, on) => (on ? cl.add(c) : cl.delete(c)), remove: (c) => cl.delete(c), add: (c) => cl.add(c), has: (c) => cl.has(c) }, appendChild(c) { this.children.push(c); }, append() {}, setAttribute() {}, addEventListener(ev, fn) { (this.h = this.h || {})[ev] = fn; }, focus() {} };
  };
  const made = [];
  const settings = { ui_values: { retentionDays: 7 } };
  const sb = run(sel, {
    settings, EXPERT_SELECTS: { retentionDays: { label: "x", options: [1, 7, 30], def: 7, unit: "d" } },
    document: { createElement: () => { const e = el(); made.push(e); return e; } }, t: (k) => k, withTip() {}, rowResetBtn: () => null,
    formatValue: (c, o) => String(o), TIME_UNITS: { d: "day" }, fmtUnitName: () => "d", LANG: "en", attachSelectPicker() {}, SELECT_CUSTOM_MIN: 1, SELECT_CUSTOM_MAX: 999,
    invoke: async () => { throw new Error("denied"); }, errToast() {}, syncRowReset() {}, expertOnlyChanged: false, renderExpert() {},
  });
  sb.selectRow("retentionDays");
  later(async () => {
    const select = made.find((e) => e.h && e.h.change);
    select.value = "30";
    select.h.change();
    await new Promise((r) => setTimeout(r, 20));
    check(settings.ui_values.retentionDays === 7 && select.value === "7", "a refused select write restores the value and the control");
  });
});

// 27. Expert menu: a capture folder the backend refuses is shown as the old one again.
section(() => {
  const src = readExpert();
  const fn = extractBlock(src, "export async function setDirText(").replace("export ", "");
  const make = (fail, settings) => {
    let renders = 0;
    const calls = [];
    const sb = run(fn, { settings, invoke: async (cmd, args) => {
      calls.push([cmd, args]);
      if (fail) throw new Error("denied");
    }, errToast() {}, renderExpert() { renders++; } });
    return { sb, calls, renders: () => renders };
  };
  later(async () => {
    const st = { ui_texts: { screenshotDir: "C:/old" } };
    const a = make(true, st);
    await a.sb.setDirText("screenshot", "C:/new");
    check(st.ui_texts.screenshotDir === "C:/old" && a.renders() === 1, "a refused folder keeps the old one");
    const st2 = { ui_texts: {} };
    await make(true, st2).sb.setDirText("recording", "C:/new");
    check(!("recordingDir" in st2.ui_texts), "a refused first folder leaves no key");
    const st3 = { ui_texts: {} };
    const b = make(false, st3);
    await b.sb.setDirText("recording", "C:/new");
    check(st3.ui_texts.recordingDir === "C:/new", "an accepted folder stays");
    await b.sb.setDirText("videoExport", "");
    check(JSON.stringify(b.calls) === JSON.stringify([
      ["set_dir", { kind: "recording", path: "C:/new" }],
      ["set_dir", { kind: "videoExport", path: "" }],
    ]), "folder changes and resets send their kind and path");
  });
});

// 28. Expert menu palette: themed swatch buttons, never a native colour input.
section(() => {
  const src = readExpert();
  const row = extractBlock(src, "export function paletteRow(");
  check(!/type\s*=\s*"color"/.test(row) && /openColorPop\(/.test(row) && /aria-label/.test(row), "the palette swatches use the themed picker with a label");
});

// 29. A refused palette write skips the colour remap and restores the stored palette.
section(() => {
  const src = readExpert();
  const fn = extractBlock(src, "export async function savePalette(").replace("export ", "");
  later(async () => {
    const calls = [];
    const settings = { ui_texts: { palette: "[\"#111111\"]" } };
    const sb = run(fn, {
      settings, COLORS: ["", "#111111"], PALETTE_LEN: 1, loadPalette() {}, renderExpert() {}, refreshColorUI() {}, renderViews() {}, renderGrid: async () => {},
      assignPrompts() {}, assignSettings() {}, errToast() {},
      invoke: async (cmd) => { calls.push(cmd); if (cmd === "set_ui_text") throw new Error("denied"); return {}; },
    });
    await sb.savePalette(["#222222"]);
    check(!calls.includes("remap_colors") && settings.ui_texts.palette === "[\"#111111\"]", "a refused palette write neither remaps colours nor keeps the new palette");
  });
});

// 30. Expert group titles: a real button with aria-expanded that follows the fold state.
section(() => {
  const src = readExpert();
  check(/createElement\(globalView \? "span" : "button"\)/.test(src) && /setAttribute\("aria-expanded", String\(!isCollapsed\)\)/.test(src), "the collapsible group title is a button with aria-expanded");
  const fn = extractBlock(src, "export function toggleExpertGroup(").replace("export ", "");
  const attrs = {};
  const set = new Set();
  const sec = { classList: { toggle() {} }, querySelector: () => ({ setAttribute: (k, v) => { attrs[k] = v; } }) };
  const sb = run(fn, { expertCollapsedSet: () => set, settings: {}, invoke: async () => {}, renderExpert() {} });
  sb.toggleExpertGroup("g", sec);
  check(attrs["aria-expanded"] === "false", "folding sets aria-expanded to false");
  sb.toggleExpertGroup("g", sec);
  check(attrs["aria-expanded"] === "true", "opening sets aria-expanded to true");
});

// 31. A refused expert reset restores the three setting maps and shows no success toast.
section(() => {
  const src = readExpert();
  const fn = extractBlock(src, "export async function onResetExpert(").replace("export ", "");
  later(async () => {
    const settings = { ui_flags: { a: true }, ui_values: { b: 1 }, ui_texts: { c: "x" } };
    const toasts = [];
    const sb = run(fn, {
      settings, demoActive: () => false, flag: () => false, invoke: async () => { throw new Error("denied"); }, errToast() {}, loadPalette() {}, refreshColorUI() {}, applyFlags() {},
      renderExpert() {}, syncSettingsControls() {}, renderViews() {}, renderGrid: async () => {}, toast: (m) => toasts.push(m), t: (k) => k,
    });
    await sb.onResetExpert();
    check(settings.ui_flags.a === true && settings.ui_values.b === 1 && settings.ui_texts.c === "x" && !toasts.length, "a refused reset keeps the stored settings and says nothing is done");
  });
});

// 32. Every dialog overlay is named: aria-labelledby points at an existing id, or an aria label key is set.
section(() => {
  const html = read("index.html");
  const ids = new Set([...html.matchAll(/ id="([^"]+)"/g)].map((m) => m[1]));
  const dialogs = [...html.matchAll(/<div id="([^"]+)"[^>]*role="dialog"[^>]*>/g)];
  const bad = dialogs.filter((m) => {
    const ref = /aria-labelledby="([^"]+)"/.exec(m[0]);
    return ref ? !ids.has(ref[1]) : !/data-i18n-aria=|aria-label=/.test(m[0]);
  }).map((m) => m[1]);
  check(dialogs.length >= 24 && !bad.length, "every dialog has an accessible name: " + bad.join(","));
});

// 33. Settings switches: a refused write puts the switch and the stored value back; a refused settings reset still reloads.
section(() => {
  const src = read("settingsPanel.js");
  const persist = extractBlock(src, "export async function persistFlagSwitch(").replace("export ", "");
  const onTop = extractBlock(src, "function paintOnTop(") + "\n" + extractBlock(src, "export async function setOnTop(").replace("export ", "");
  const reset = extractBlock(src, "export async function resetSettings(").replace("export ", "");
  later(async () => {
    const pin = { classes: {}, attrs: {}, classList: { toggle(c, v) { pin.classes[c] = v; } }, setAttribute(k, v) { pin.attrs[k] = v; } };
    const ontop = { checked: false };
    const els = { "opt-ontop": ontop, "pin-top": pin };
    const settings = { ui_flags: { autoPaste: true }, always_on_top: false };
    const errs = [];
    const sb = run([persist, onTop].join("\n"), { settings, $: (id) => els[id], invoke: async () => { throw new Error("denied"); }, errToast: (e) => errs.push(e) });
    const box = { checked: false };
    await sb.persistFlagSwitch(box, "autoPaste");
    check(box.checked === true && settings.ui_flags.autoPaste === true && errs.length === 1, "a refused flag write flips the switch back and keeps the old flag");
    const fresh = { checked: true };
    await sb.persistFlagSwitch(fresh, "tooltipsEnabled");
    check(fresh.checked === false && !("tooltipsEnabled" in settings.ui_flags), "a refused first write leaves no flag behind");
    await sb.setOnTop(true);
    check(settings.always_on_top === false && ontop.checked === false && pin.attrs["aria-pressed"] === "false" && pin.classes.active === false, "a refused pin restores state, switch and pin");
    let reloaded = 0;
    const r = run(reset, { $: () => ({}), armButton: () => true, clearTimeout() {}, disarmButton() {}, t: (k) => k, maybeBackupBeforeWipe: async () => true, resetSettingsTimer: null,
      invoke: async () => { throw new Error("denied"); }, errToast: (e) => errs.push(e), reloadEverything: async () => { reloaded++; } });
    await r.resetSettings();
    check(errs.length === 4 && reloaded === 1, "a refused settings reset is reported and the window still resyncs");
  });
});

// 34. Tile style and interface size: a refused write restores the stored values and the selects.
section(() => {
  const src = read("settingsPanel.js");
  const tile = extractBlock(src, "export async function tileStyleChanged(").replace("export ", "");
  const scale = extractBlock(src, "export const scaleChanged = ").replace("export const scaleChanged", "var scaleChanged");
  later(async () => {
    const font = { value: "mono" };
    const size = { value: "20" };
    const els = { "tile-font": font, "tile-size": size };
    const settings = { tile_font: "system", tile_size: 14, ui_values: { uiScale: 100 } };
    const errs = [];
    let applied = 0;
    const filled = [];
    const sb = run([tile, scale].join("\n"), {
      settings, $: (id) => els[id], normSize: (n) => n, applyTileStyle() { applied++; }, renderGrid: async () => {}, applyValues() {},
      fillScaleSelect: (id, key) => filled.push(id + ":" + key), invoke: async () => { throw new Error("denied"); }, errToast: (e) => errs.push(e),
    });
    await sb.tileStyleChanged();
    check(settings.tile_font === "system" && settings.tile_size === 14 && font.value === "system" && size.value === "14" && errs.length === 1 && applied === 2, "a refused tile style restores font, size and both selects");
    await sb.scaleChanged("uiScale")({ target: { value: "150", id: "ui-scale" } });
    check(settings.ui_values.uiScale === 100 && filled.join() === "ui-scale:uiScale" && errs.length === 2, "a refused scale restores the value and the select");
    await sb.scaleChanged("tileRadius")({ target: { value: "90", id: "x" } });
    check(!("tileRadius" in settings.ui_values), "a refused first scale write leaves no key behind");
  });
});

// 35. Every settings directory area has a badge label key.
section(() => {
  const dir = read("settingsSearch.js");
  const areas = new Set([...dir.matchAll(/area: "([a-z]+)"/g)].map((m) => m[1]));
  const cfg = read("expertConfig.js");
  const labels = /SETTINGS_AREA_LABEL = \{([^}]*)\}/.exec(cfg)[1];
  const missing = [...areas].filter((a) => !new RegExp("\\b" + a + ":").test(labels));
  check(areas.size >= 4 && !missing.length, "area badge labels missing for: " + missing.join(","));
});

// 36. A backup hit from settings search opens the dialog through the shared path and waits for every panel.
section(() => {
  const open = extractBlock(read("backups.js"), "export function openBackups(");
  check(/renderStoragePanel/.test(open) && /renderRetentionPanel/.test(open) && /renderBackupPanel/.test(open) && /Promise\.all/.test(open), "openBackups returns the render of all three panels");
  const search = extractBlock(read("settingsSearch.js"), "export async function openSettingsDirectoryEntry(");
  check(/await openBackups\(\)/.test(search) && !/renderBackupPanel/.test(search), "settings search uses the shared backup open path");
});

// 37. Views: a half-finished undo still redraws; a half-saved edit shows what landed.
section(() => {
  const src = read("views.js");
  const restore = extractBlock(src, "export async function restoreDeletedView(").replace("export ", "");
  const confirm = extractBlock(src, "export async function confirmViewModal(").replace("export ", "");
  later(async () => {
    const calls = [];
    const settings = { active_view: "v9", views: [] };
    const sb = run(restore, {
      settings, val: () => 8, libraryEl: { classList: { contains: () => true } }, renderLibrary() {}, batchErrorToast() {},
      assignSettings: () => {}, invoke: async (cmd) => { if (cmd === "set_view_grid") throw new Error("denied"); return {}; },
      renderViews: () => calls.push("views"), renderGrid: async () => { calls.push("grid"); },
    });
    let threw = false;
    try { await sb.restoreDeletedView({ name: "A", cols: 2, rows: 2, members: [] }, null); } catch (_) { threw = true; }
    check(threw && calls.join() === "views,grid", "a failing undo step still redraws the tab bar and the grid");

    const assigned = [];
    const redraw = [];
    const errs = [];
    const modal = { name: { value: "New name", focus() {} }, cols: { value: "2" }, rows: { value: "2" } };
    const sb2 = run(confirm, {
      viewModal: modal, viewModalId: "v1", viewModalColor: "", viewModalSaving: false, settings: { views: [] }, clampGrid: (v) => Number(v),
      assignSettings: (r) => assigned.push(r), errToast: (e) => errs.push(e), closeViewModal() {}, renderViews: () => redraw.push("views"), renderGrid: async () => {},
      invoke: async (cmd) => { if (cmd === "set_view_color") throw new Error("denied"); return { renamed: true }; },
    });
    await sb2.confirmViewModal();
    check(assigned.length === 1 && assigned[0].renamed && redraw.length === 1 && errs.length === 1, "a rename that landed is assigned and drawn even when a later step fails");
  });
});

// 38. Placing a tile: a refused write reads the stored layout back and redraws; no undo is offered.
section(() => {
  const src = read("tiles.js");
  const place = extractBlock(src, "export async function placeTile(").replace("export ", "");
  later(async () => {
    for (const bad of ["set_layout", "batch_prompts"]) {
      const view = { id: "v1", members: [], layouts: {}, cols: 2, rows: 2 };
      const other = { id: "v2", members: ["p1"], layouts: { k: { p1: [0, 0] } } };
      const log = [];
      const sb = run(place, {
        gridEl: { querySelector: () => null }, activeView: () => view, optFlag: () => false, viewsContaining: () => [other],
        layoutOf: (v) => v.layouts.k || (v.layouts.k = {}), gridKeyOf: () => "k", moveTileDom: () => true,
        invoke: async (cmd) => { log.push(cmd); if (cmd === bad) throw new Error("denied"); return {}; },
        errToast: () => log.push("toast"), assignSettings: () => log.push("assign"), renderGrid: async () => { log.push("grid"); },
        folderById: () => null, saveFolder: async () => true,
      });
      const ok = await sb.placeTile("p1", 1, 1);
      check(ok === false && log.includes("toast") && log.includes("assign") && log[log.length - 1] === "grid", "a refused " + bad + " is toasted, re-read and redrawn");
    }
    const okLog = [];
    const sb2 = run(place, {
      gridEl: { querySelector: () => null }, activeView: () => ({ id: "v1", members: [], layouts: {} }), optFlag: () => true, viewsContaining: () => [],
      layoutOf: (v) => v.layouts.k || (v.layouts.k = {}), gridKeyOf: () => "k", moveTileDom: () => true,
      invoke: async () => ({}), errToast: () => okLog.push("toast"), assignSettings: () => okLog.push("assign"), renderGrid: async () => okLog.push("grid"),
      folderById: () => null, saveFolder: async () => true,
    });
    check((await sb2.placeTile("p1", 0, 0)) === true && !okLog.length, "an accepted placement stays quiet and returns true");
  });
});

// 39. Grid tiles carry a role and a name, and the keyboard ring is announced.
section(() => {
  const build = extractBlock(read("tiles.js"), "export function buildTile(");
  check(/setAttribute\("role", "button"\)/.test(build) && /setAttribute\("aria-label", p\.locked/.test(build), "a tile is a named button");
  const focus = extractBlock(read("copyFlow.js"), "export function focusTile(");
  check(/aria-current/.test(focus) && /grid-live/.test(focus), "the focus ring moves aria-current and a live region");
  check(/id="grid-live"[^>]*aria-live="polite"/.test(read("index.html")), "the live region exists in the page");
});

// 40. A refused backup setting is rolled back so the dialog shows what the backend uses.
section(() => {
  const save = extractBlock(read("backups.js"), "export async function saveBackupSetting(").replace("export ", "");
  later(async () => {
    const settings = { ui_flags: { autoBackup: true }, ui_values: { backupKeep: 5 } };
    const errs = [];
    let applied = 0;
    const sb = run(save, { settings, invoke: async () => { throw new Error("readonly"); }, errToast: (e) => errs.push(e), applyFlags() { applied++; }, applyValues() { applied++; } });
    await sb.saveBackupSetting("flag", "autoBackup", false);
    await sb.saveBackupSetting("value", "backupKeep", 9);
    await sb.saveBackupSetting("value", "backupGfsDays", 3);
    check(settings.ui_flags.autoBackup === true && settings.ui_values.backupKeep === 5 && !("backupGfsDays" in settings.ui_values) && errs.length === 3 && applied === 3, "a refused backup write restores the old value and redraws");
    const ok = { ui_flags: {}, ui_values: {} };
    const sb2 = run(save, { settings: ok, invoke: async () => ({}), errToast() {}, applyFlags() {}, applyValues() {} });
    await sb2.saveBackupSetting("value", "backupKeep", 7);
    check(ok.ui_values.backupKeep === 7, "an accepted backup write stays");
  });
});

// 41. Rebuilding the hotkey list while one of its inputs has the focus ends the capture switch.
section(() => {
  const render = extractBlock(read("hotkeys.js"), "export function renderHotkeysList(");
  const i = render.indexOf("box.innerHTML");
  const guardAt = render.indexOf("hotkeyCapture(false)");
  check(guardAt !== -1 && guardAt < i && /box\.contains\(document\.activeElement\)/.test(render), "the list ends hotkey capture before it drops a focused input");
});

// 42. Two overlapping copies of a rotating prompt advance the rotation once.
section(() => {
  const src = read("copyFlow.js");
  const set = "const rotatingInFlight = new Set();";
  const fn = extractBlock(src, "export async function peekResolveCommit(").replace("export ", "");
  check(src.includes(set), "the in-flight set exists");
  later(async () => {
    const calls = [];
    const sb = run(set + "\n" + fn, {
      invoke: async (cmd) => { calls.push(cmd); return cmd === "rotation_peek" ? { text: "x" } : {}; },
      resolveVars: async (x) => x, recordToolUsage() {}, readyForCopy: async (x) => x,
    });
    const p = { id: "a", text: "t", variants: ["v"] };
    const slow = async () => { await new Promise((r) => setTimeout(r, 5)); return true; };
    const [one, two] = await Promise.all([sb.peekResolveCommit(p, slow), sb.peekResolveCommit(p, slow)]);
    check(one === true && two === false && calls.filter((c) => c === "rotation_commit").length === 1 && calls.filter((c) => c === "rotation_peek").length === 1, "the second overlapping copy is dropped");
    check((await sb.peekResolveCommit(p, slow)) === true, "a later copy works again");
    const plain = { id: "b", text: "t", variants: [] };
    const both = await Promise.all([sb.peekResolveCommit(plain, slow), sb.peekResolveCommit(plain, slow)]);
    check(both[0] === true && both[1] === true, "a plain prompt is never dropped");
  });
});

// 43. The auto update switch rolls back when the write is refused.
section(() => {
  const src = read("about.js");
  const m = /\$\("opt-autoupdate"\)\.addEventListener\("change", (async \(e\) => \{[\s\S]*?\n  \})\);/.exec(src);
  check(!!m, "the auto update handler is async");
  if (!m) return;
  later(async () => {
    let handler = null;
    const settings = { auto_update: true };
    const errs = [];
    const sb = run("var h = " + m[1] + ";", { settings, errToast: (e) => errs.push(e), invoke: async () => { throw new Error("save-failed"); } });
    const box = { checked: false };
    await sb.h({ target: box });
    check(settings.auto_update === true && box.checked === true && errs.length === 1, "a refused auto update write restores the setting and the switch");
  });
});

// 44. A dictation delivered to the composer fires an input event.
section(() => {
  const src = read("dictation.js");
  const fn = extractBlock(src, "export async function deliverVoiceHotkeyText(").replace("export ", "");
  later(async () => {
    const events = [];
    const inputEl = { value: "", dispatchEvent: (e) => events.push(e.type) };
    const sb = run(fn, { inputEl, txt: () => "input", autoGrow() {}, Event: class { constructor(type) { this.type = type; } } });
    await sb.deliverVoiceHotkeyText("hello");
    check(inputEl.value === "hello" && events.join() === "input", "dictated text into the composer dispatches an input event");
  });
});

// 45. A help article head is a button that reports its folded state.
section(() => {
  const src = read("helpView.js");
  check(/titleSpan = document\.createElement\("button"\)/.test(src), "the help article title is a button");
  check(/titleSpan\.setAttribute\("aria-expanded", String\(!collapsedNow\)\)/.test(src), "the button starts with its folded state");
  check(/titleSpan\.setAttribute\("aria-expanded", String\(!sec\.classList\.contains\("collapsed"\)\)\)/.test(src), "a toggle updates aria-expanded");
});

// 46. The all-hotkeys list carries the dictation hotkey row.
section(() => {
  const src = read("hotkeys.js");
  check(/voice: \{ slot: "voice", current: \(\) => settings\.voice_hotkey, onCommit: commitVoiceHotkey \}/.test(src), "the list has a voice kind that skips its own slot in the conflict check");
  check(/global: \{ slot: "app",/.test(src) && /slot: kindDef\.slot,/.test(src), "the list rows pass their kind's slot to the capture field");
  check(/flagState\("voiceHotkey"\) \? \[\{ kind: "voice"/.test(src), "the voice row is gated by the voiceHotkey flag");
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
  const fn = extractBlock(src, "export async function runImport(");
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

// 70. The introduction tour can be shown again from the expert menu with the automatic open off,
// as the firstRunTour tip and the help say: its action carries no gate.
section(() => {
  const cfg = read("expertConfig.js");
  const at = cfg.indexOf('id: "tour-open"');
  check(at > 0, "the expert menu keeps the tour-open action");
  const entry = cfg.slice(at, cfg.indexOf("}", at));
  check(!/gate *:/.test(entry), "the tour-open action is not gated on the automatic-open switch");
});

// 71. Crash-draft recovery: only the explicit Discard deletes the draft; a dismiss keeps it.
section(() => {
  const main = read("main.js");
  const src = extractBlock(main, "async function maybeOfferEditorDraftRecovery(");
  const draft = { updatedAt: 1, name: "n", text: "body", promptId: "neu", variants: null };
  const mk = (answer) => {
    const calls = [];
    const sb = run(src, {
      val: () => 30, LANG: "en", t: (k) => k, Array,
      invoke: async (cmd) => { calls.push(cmd); return cmd === "load_editor_draft" ? draft : undefined; },
      confirmDialog: async (o) => { calls.push("altLabel:" + o.altLabel); return answer; },
      openModal: () => calls.push("open"), promptToModal: (p) => p,
    });
    return { sb, calls };
  };
  later(async () => {
    for (const [answer, expectDiscard, expectOpen] of [[false, false, false], [true, false, true], ["alt", true, false]]) {
      const { sb, calls } = mk(answer);
      await sb.maybeOfferEditorDraftRecovery();
      check(calls.includes("discard_editor_draft") === expectDiscard, `draft answer ${answer}: discard call is ${expectDiscard}`);
      check(calls.includes("open") === expectOpen, `draft answer ${answer}: editor opens is ${expectOpen}`);
      check(calls.includes("altLabel:draftRecoverDiscard"), "Discard is the alt choice");
    }
  });
});

// 72. A text attachment whose preview read fails shows the unreadable note, not a blank frame;
// closeModal ends the editor session so a late reply cannot land in it.
section(() => {
  const ed = readEditor();
  const src = extractBlock(ed, "export async function renderAttachTextPreview(").replace("export ", "");
  const el = () => { const s = new Set(["hidden"]); return { textContent: "x", classList: { add: (c) => s.add(c), remove: (c) => s.delete(c), toggle: (c, on) => (on ? s.add(c) : s.delete(c)), contains: (c) => s.has(c) } }; };
  const modal = { textAttachPreview: el(), textAttachContent: el(), textAttachTruncated: el(), textAttachUnreadable: el() };
  const sb = run(src, {
    modal, flag: () => true, TEXT_PREVIEW_EXT: /\.(txt|md|json|csv)$/i, modalSession: 1, modalState: { filePath: "a.txt" },
    ATTACH_PREVIEW_KB: { s: 1 }, EXPERT_DROPDOWNS: { attachPreviewSize: { get: () => "s" } },
    invoke: async () => { throw new Error("gone"); },
  });
  later(async () => {
    await sb.renderAttachTextPreview("a.txt");
    check(!modal.textAttachUnreadable.classList.contains("hidden"), "a failed text preview shows the unreadable note");
    modal.textAttachUnreadable.classList.add("hidden");
    sb.invoke = async () => { sb.modalSession = 2; throw new Error("gone"); };
    await sb.renderAttachTextPreview("a.txt");
    check(modal.textAttachUnreadable.classList.contains("hidden"), "a failed preview of a replaced editor stays quiet");
  });
  const close = extractBlock(ed, "export function closeModal(");
  check(/bumpModalSession\(\)/.test(close), "closeModal bumps the editor session");
});

// 73. A batch delete works on the ids it snapshotted placements for, not on a selection that
// grew during the snapshot wait.
section(() => {
  const lib = readLibrary();
  const sent = [];
  const gridSelected = new Set(["a", "b"]);
  const sb = run(extractBlock(lib, "export async function doGridBatch(").replace("export ", ""), {
    gridSelected, mirrorBatch: async (action, ids) => { sent.push(ids.join()); return true; },
    clearGridSelection() {}, renderGrid: async () => {},
  });
  later(async () => {
    await sb.doGridBatch("delete", {}, ["a", "b"].filter(() => { gridSelected.add("c"); return true; }));
    check(sent[0] === "a,b", "the grid batch uses the pinned ids");
    await sb.doGridBatch("favorite", { favorite: true });
    check(sent[1] === "a,b,c", "without pinned ids the live selection is used");
  });
  const libSrc = extractBlock(lib, "export async function doBatch(");
  check(/onIds \? \[\.\.\.onIds\]/.test(libSrc), "the library batch accepts pinned ids");
  check(/doBatch\("delete", \{\}, ids\)/.test(lib) && /doGridBatch\("delete", \{\}, ids\)/.test(lib), "both delete buttons pass the captured ids");
});

// 74. The ffmpeg download progress survives an expert-menu redraw: a rebuilt button adopts the
// running label, and the old (detached) one no longer receives writes.
section(() => {
  const em = readExpert();
  const a = em.indexOf("const ffmpegBtn = {");
  const b = em.indexOf("export function recFfmpegHintEl");
  check(a > 0 && b > a, "the progress stand-in is in expertMenu.js");
  let active = false;
  const sb = run(em.slice(a, b).replace(/^export /gm, "") + "\nthis.p = ffmpegBtnProxy; this.st = ffmpegBtn; this.adopt = adoptFfmpegButton;", { Map, Set, ffmpegDownloadActive: () => active });
  const mkBtn = () => { const attrs = {}; return { isConnected: true, textContent: "Download", title: "", attrs, setAttribute: (k, v) => { attrs[k] = v; }, removeAttribute: (k) => { delete attrs[k]; } }; };
  active = true;
  const otherSurface = mkBtn();
  sb.adopt(otherSurface);
  check(otherSurface.textContent === "Download", "a download launched elsewhere leaves the expert button label intact");
  const one = mkBtn();
  sb.st.live = new Set([one]);
  sb.p.setAttribute("role", "progressbar");
  sb.p.textContent = "Downloading 40%";
  sb.p.setAttribute("aria-valuenow", "40");
  check(one.textContent === "Downloading 40%" && one.attrs["aria-valuenow"] === "40", "progress lands on the live button");
  one.isConnected = false;
  const two = mkBtn();
  sb.adopt(two);
  check(two.textContent === "Downloading 40%" && two.attrs["aria-valuenow"] === "40", "a rebuilt button adopts the running progress");
  sb.p.textContent = "Downloading 50%";
  check(two.textContent === "Downloading 50%" && one.textContent === "Downloading 40%", "later progress goes to the live button only");
  active = false;
  const three = mkBtn();
  sb.adopt(three);
  check(three.textContent === "Download", "an idle redraw leaves the button alone");
});

// 75. A redraw failure after a successful restore is no "import failed" and never re-imports.
section(() => {
  const sp = read("settingsPanel.js");
  const calls = [], infos = [], errs = [];
  const sb = run(extractBlock(sp, "export async function runImportAll(").replace("export ", ""), {
    withDialog: (f) => f(), $: () => ({ checked: true }), LANG: "en", LOCK_SVG: "", t: (k) => k, Number,
    invoke: async (cmd) => { calls.push(cmd); return cmd === "pick_backup_file" ? "p.zip" : { name: "n", count: 1 }; },
    confirmDialog: async () => true, withTaskbarBusy: async (_k, f) => f(),
    reloadEverything: async () => { throw new Error("redraw password boom"); },
    infoDialog: async (title) => { infos.push(title); }, errToast: (e) => errs.push(String(e)),
  });
  later(async () => {
    await sb.runImportAll();
    check(calls.filter((c) => c === "import_all").length === 1, "the file is imported once");
    check(infos.join() === "backupImport" && errs.length === 1, "a redraw failure is a toast and the success summary still shows");
  });
});

// 76. The compare view's keep-one and take-side actions run once per click burst.
section(() => {
  const mg = read("management.js");
  let runs = 0, release;
  const gate = () => new Promise((r) => { release = r; });
  const sb = run("let keepOneBusy = false; let takeSideBusy = false;\n"
    + extractBlock(mg, "export async function keepOneDup(").replace("export ", "") + "\n"
    + extractBlock(mg, "export async function takeCompareSide(").replace("export ", ""), {
    keepOneDupRun: async () => { runs++; await gate(); },
    takeCompareSideRun: async () => { runs++; await gate(); },
  });
  later(async () => {
    const group = { members: [{ id: "a" }, { id: "b" }] };
    const first = sb.keepOneDup(group, "a");
    await sb.keepOneDup(group, "b");
    check(runs === 1, "a second keep click during the first is ignored");
    release(); await first;
    await Promise.resolve();
    const again = sb.keepOneDup(group, "b");
    check(runs === 2, "keep works again once the first finished");
    release(); await again;
    runs = 0;
    const t1 = sb.takeCompareSide({}, {});
    await sb.takeCompareSide({}, {});
    check(runs === 1, "a second take click during the first is ignored");
    release(); await t1;
  });
});

// 77. A refused folder colour write redraws from the stored state (renderGrid without skipFetch).
section(() => {
  const gf = read("gridFolders.js");
  const src = extractBlock(gf, "export function pickTileFolderColor(");
  check(/await saveFolder\(now, \{ color: hex \}\)\)\) await renderGrid\(\)/.test(src), "a failed colour save refetches and redraws the grid");
});

// 78. The plus key becomes a name the backend parser accepts (never a bare "+" that the
// separator splits), prettyAccel shows it readably, and the hotkey list returns the focus to
// the row it rebuilt.
section(() => {
  const hk = read("hotkeys.js");
  const sb = run(extractBlock(hk, "export function accelFromEvent(").replace("export ", "") + "\n"
    + "const MOD_LABELS = { CommandOrControl: () => 'Ctrl', Shift: () => 'Shift' };\n"
    + hk.slice(hk.indexOf("// Key names the backend parser"), hk.indexOf("export function prettyAccel(")) + "\n"
    + extractBlock(hk, "export function prettyAccel(").replace("export ", ""), {});
  const ev = (o) => ({ key: "", code: "", ctrlKey: false, altKey: false, shiftKey: false, metaKey: false, ...o });
  check(sb.accelFromEvent(ev({ ctrlKey: true, shiftKey: true, key: "+", code: "Equal" })) === "CommandOrControl+Shift+Equal", "a typed plus maps to Equal");
  check(sb.accelFromEvent(ev({ ctrlKey: true, key: "+", code: "NumpadAdd" })) === "CommandOrControl+NumpadAdd", "the numpad plus maps to NumpadAdd");
  check(sb.accelFromEvent(ev({ ctrlKey: true, key: "p" })) === "CommandOrControl+P", "a letter stays a letter");
  check(sb.prettyAccel("CommandOrControl+Shift+Equal") === "Ctrl + Shift + =", "prettyAccel shows Equal as the character");
  check(sb.prettyAccel("CommandOrControl+NumpadAdd") === "Ctrl + Num +", "prettyAccel shows the numpad plus");
  const list = extractBlock(hk, "export function renderHotkeysList(");
  check(/\.hotkeys-row"\)\?\.querySelector\("input"\)\?\.dataset\.hkRow/.test(list) && /input\.focus\(\)/.test(list), "the hotkey list refocuses the rebuilt row");
});

// 79. A window blur while Shift is held ends the Shift chain like the keyup would.
section(() => {
  const src = read("copyFlow.js");
  const body = extractBlock(src, "const endShiftChain = () => {");
  check(/window\.addEventListener\("blur", endShiftChain\)/.test(src), "blur ends the Shift chain");
  const calls = [];
  const sb = run("let shiftChain = true; let chainSel = [];\n" + body + "\nglobalThis.end = endShiftChain; globalThis.state = () => shiftChain;", {
    setChainMode: (v) => calls.push(["mode", v]), flag: () => true, setChainLock: () => calls.push(["lock"]), chainSel: [],
  });
  sb.end();
  check(sb.state() === false && calls.length === 1 && calls[0][0] === "mode" && calls[0][1] === false, "an empty chain is switched off");
  sb.end();
  check(calls.length === 1, "a second call without a held Shift does nothing");
});

// 80. Closing the global search hands focus back to where it was, unless a hit moved it.
section(() => {
  const src = read("globalSearch.js");
  check(/gsOpener = document\.activeElement;/.test(src), "opening remembers the focused element");
  const fn = extractBlock(src, "export function closeGlobalSearch() {").replace("export ", "");
  const mk = (activeIs) => {
    const log = [];
    const opener = { isConnected: true, focus: () => { log.push("opener"); doc.activeElement = opener; } };
    const overlayInner = {};
    const overlay = { classList: { add() {} }, contains: (n) => n === overlayInner };
    const doc = { body: {}, activeElement: null };
    doc.activeElement = activeIs === "overlay" ? overlayInner : activeIs === "other" ? { x: 1 } : doc.body;
    const sb = run("let gsOpen = true; let gsOpener = opener;\n" + fn + "\nglobalThis.close = closeGlobalSearch;", { opener, document: doc, $: () => overlay });
    return { sb, log };
  };
  let r = mk("overlay"); r.sb.close();
  check(r.log.join() === "opener", "focus inside the overlay returns to the opener");
  r = mk("body"); r.sb.close();
  check(r.log.join() === "opener", "focus lost to the body returns to the opener");
  r = mk("other"); r.sb.close();
  check(r.log.length === 0, "focus already moved elsewhere is left alone");
});

// 81. The recordings cleanup button opens the media manager window, and the old dialog is gone.
section(() => {
  const src = read("recordingTools.js");
  const fn = extractBlock(src, "export function openVideoCleanup() {").replace("export ", "");
  later(async () => {
    const calls = [];
    const sb = run(fn + "\nglobalThis.open = openVideoCleanup;", {
      invoke: async (cmd, args) => { calls.push([cmd, args]); },
      errToast: () => {},
    });
    await sb.open();
    check(calls.length === 1 && calls[0][0] === "open_media_manager" && calls[0][1].kind === "recordings", "the button opens the manager on the recordings");
    check(!/video-cleanup-modal/.test(read("index.html")) && !/video-cleanup-modal/.test(read("main.js")), "the old cleanup dialog is not in the page any more");
  });
});

// 82. The seek slider stops scrubbing on a release anywhere, or a cancelled pointer.
section(() => {
  const src = read("media.js");
  const body = extractBlock(src, "const endScrub = () => {");
  check(/seek\.addEventListener\("pointerdown", \(\) => \{\s*scrubbing = true;\s*window\.addEventListener\("pointerup", endScrub\);\s*window\.addEventListener\("pointercancel", endScrub\);/.test(src), "press arms a window release and cancel");
  const removed = [];
  const sb = run("let scrubbing = true;\n" + body + "\nglobalThis.end = endScrub; globalThis.on = () => scrubbing;", {
    window: { removeEventListener: (n) => removed.push(n) },
  });
  sb.end();
  check(sb.on() === false && removed.join() === "pointerup,pointercancel", "ending clears the flag and both listeners");
});

// 83. A restore with neither box checked restores nothing.
section(() => {
  const src = read("backups.js");
  const fn = extractBlock(src, "export async function restoreBackup(name, vaultOther) {").replace("export ", "");
  later(async () => {
    const run1 = async (data, settings) => {
      const calls = [];
      const sb = run("let restoreBusy = false;\n" + fn + "\nglobalThis.go = restoreBackup;", {
        t: (k) => k, confirmDialog: async () => true,
        $: (id) => ({ checked: id === "confirm-cb-data" ? data : settings }),
        withTaskbarBusy: async (_k, f) => f(), invoke: async (c, a) => { if (c === "restore_backup") calls.push([c, a.scope]); },
        val: () => 5, errToast() {},
      });
      await sb.go("snap");
      return calls;
    };
    check((await run1(false, false)).length === 0, "neither checked: no restore call");
    check((await run1(true, false))[0][1] === "data", "data only keeps scope data");
    check((await run1(false, true))[0][1] === "settings", "settings only keeps scope settings");
    check((await run1(true, true))[0][1] === "all", "both keeps scope all");
    // A snapshot of another vault adds the vault warning to the confirm text; same vault does not.
    const msg = async (vaultOther) => {
      let text = "";
      const sb = run("let restoreBusy = false;\n" + fn + "\nglobalThis.go = restoreBackup;", {
        t: (k) => k, confirmDialog: async (o) => { text = o.message; return false; },
        $: () => ({ checked: true }), withTaskbarBusy: async (_k, f) => f(), invoke: async () => ({}),
        val: () => 5, errToast() {},
      });
      await sb.go("snap", vaultOther);
      return text;
    };
    check((await msg(true)) === "backupRestoreConfirm backupRestoreVaultOther", "another vault: the warning joins the confirm text");
    check((await msg(false)) === "backupRestoreConfirm", "same vault: no warning");
  });
});

// 84. A failed skip_version keeps the update notice.
section(() => {
  const src = read("about.js");
  const i = src.indexOf("updateModal.skip.addEventListener(\"click\", async () => {");
  check(i > 0, "the skip handler exists");
  const j = src.indexOf("updateModal.cancel.addEventListener", i);
  const handler = src.slice(i, j);
  later(async () => {
    const go = async (fail) => {
      const seen = { toasts: 0, closed: 0, info: "set" };
      let fn;
      const ctx = {
        updateInfo: { version: "9.9.9" },
        updateModal: { skip: { addEventListener: (_e, f) => { fn = f; } } },
        invoke: async () => { if (fail) throw "no"; }, errToast: () => { seen.toasts++; },
        setStatusText() {}, updateVersion: { classList: { remove() {} } }, appVersion: "1",
        closeUpdateModal: () => { seen.closed++; }, toast() {}, t: (k) => k,
      };
      const sb = run("let updateInfo = ctx.updateInfo; const updateModal = ctx.updateModal;\n" + handler + "\nglobalThis.info = () => updateInfo;", { ...ctx, ctx });
      await fn();
      return { ...seen, info: sb.info() };
    };
    const bad = await go(true);
    check(bad.toasts === 1 && bad.closed === 0 && bad.info !== null, "a failed save shows the error and keeps the notice");
    const good = await go(false);
    check(good.closed === 1 && good.info === null, "a saved skip clears the notice");
  });
});

// 85. An unreadable pill video still sizes the pill, like a broken image does; a decode
// error after the size is known keeps that size.
section(() => {
  const src = read("floating.js");
  check(/videoEl\.onloadedmetadata = \(\) =>\s*onRatio\([^)]*\);[\s\S]{0,200}?videoEl\.onerror = \(\) => \{ if \(!videoEl\.videoWidth\) onRatio\(1\); \};/.test(src), "the video branch has an error fallback that keeps a known size");
});

// 86. Dragging the left or top edge outward grows the folder instead of shrinking it.
section(() => {
  const src = read("folder.js");
  check(/sx: e\.clientX < window\.innerWidth \/ 2 \? -1 : 1/.test(src) && /sy: e\.clientY < window\.innerHeight \/ 2 \? -1 : 1/.test(src), "the press side is stored");
  const fn = extractBlock(src, "function gripResize(e) {");
  const mk = (drag, e) => {
    const sb = run("let gripDrag = " + JSON.stringify(drag) + "; let gripPainted = 0; let gripSave = 0; const GRIP_PAINT_MS = 16; const FOLDER_BOX = 100;\n"
      + fn + "\nglobalThis.go = gripResize;", {
      state: { scale: drag.scale }, performance: { now: () => 1e6 }, gripPaint() {}, requestAnimationFrame: () => 1,
      invoke: async () => {}, folderId: "f", Math,
    });
    sb.go(e);
    return sb.state.scale;
  };
  const base = { x: 500, y: 500, scale: 1 };
  check(Math.abs(mk({ ...base, sx: 1, sy: 1 }, { screenX: 550, screenY: 500 }) - 1.5) < 1e-9, "right edge outward grows");
  check(Math.abs(mk({ ...base, sx: -1, sy: 1 }, { screenX: 450, screenY: 500 }) - 1.5) < 1e-9, "left edge outward grows");
  check(Math.abs(mk({ ...base, sx: 1, sy: -1 }, { screenX: 500, screenY: 450 }) - 1.5) < 1e-9, "top edge outward grows");
  check(Math.abs(mk({ ...base, sx: -1, sy: 1 }, { screenX: 550, screenY: 500 }) - 0.5) < 1e-9, "left edge inward shrinks");
});

// 87. The launcher's blur grace starts when the window is handed over, not at script load.
section(() => {
  const src = read("launcher.js");
  check(/let OPENED_AT = Date\.now\(\);/.test(src), "OPENED_AT can be restamped");
  check(/OPENED_AT = Date\.now\(\);\s*invoke\("launcher_ready"\)/.test(src), "it is restamped right before launcher_ready");
});

// 88. An expert reset shows what the backend kept (retention windows, keys), not empty maps.
section(() => {
  const src = readExpert();
  const fn = extractBlock(src, "export async function onResetExpert(").replace("export ", "");
  later(async () => {
    const settings = { ui_flags: { a: true }, ui_values: { historyDays: 0, b: 1 }, ui_texts: { c: "x" } };
    const sb = run(fn, {
      settings, demoActive: () => false, flag: () => false, errToast() {}, loadPalette() {}, refreshColorUI() {}, applyFlags() {},
      renderExpert() {}, syncSettingsControls() {}, renderViews() {}, renderGrid: async () => {}, toast() {}, t: (k) => k,
      invoke: async (cmd) => (cmd === "get_settings" ? { ui_values: { historyDays: 0 }, ui_texts: { salt: "s" } } : undefined),
    });
    await sb.onResetExpert();
    check(settings.ui_values.historyDays === 0 && !("b" in settings.ui_values) && settings.ui_texts.salt === "s" && !("c" in settings.ui_texts), "a finished expert reset shows the values and texts the backend kept");
  });
});

// 89. The tour help names only the route that exists: the settings dialog has no tour entry.
section(() => {
  const src = read("helpContentEn.js") + read("helpContentDe.js");
  check(!/reopen it from the settings dialog/.test(src) && !/Später: über den Einstellungsdialog/.test(src), "the tour help does not send people to the settings dialog");
  check(/Later: reopen it with the expert menu's/.test(src) && /Später: über die Aktion/.test(src), "the tour help names the expert menu action");
});

// 90. A failed clipboard inbox listing is reported, not shown as an empty inbox.
section(() => {
  const src = read("backups.js");
  const fn = extractBlock(src, "clipInbox: async () => {").replace("clipInbox:", "const clipInbox =");
  later(async () => {
    const log = [];
    const sb = run(fn + ";globalThis.clipInbox = clipInbox;", {
      invoke: async (cmd) => { log.push(cmd); if (cmd === "clip_inbox_list") throw new Error("boom"); },
      errToast: (e) => log.push("err:" + e.message), toast: (m) => log.push("toast:" + m), undoToast() {}, restoreClipInbox() {}, t: (k) => k,
    });
    await sb.clipInbox();
    check(log.includes("err:boom") && !log.some((l) => l.startsWith("toast:")) && !log.includes("clip_inbox_clear"), "a failed inbox listing shows the error and clears nothing");
  });
});

// 91. A reset flag write owes what the row's own switch owes: the refusal message and the
// clipboard inbox cleanup offer once its watcher is off.
section(() => {
  const src = readExpert();
  check(/afterValueWrite\(key\)/.test(extractBlock(src, "export async function commitValue(")), "the expert slider commit runs the value side effects");
  const code = extractBlock(src, "async function afterFlagWrite(") + "\n" + extractBlock(src, "async function afterValueWrite(") + "\n"
    + extractBlock(src, "export async function resetOneExpertValue(").replace("export ", "") + "\n"
    + extractBlock(src, "export async function resetExpertGroup(").replace("export ", "")
    + ";globalThis.api = { resetOneExpertValue, resetExpertGroup };";
  const mk = (refuse) => {
    const log = [];
    const sb = run(code, {
      settings: { ui_flags: {}, ui_values: {} }, TILE_DOM_FLAGS: new Set(), EXPERT_VALUES: {}, EXPERT_SELECTS: {}, EXPERT_DROPDOWNS: {}, EXPERT_PATHS: {},
      shipsOn: () => false,
      invoke: async (cmd, a) => { if (refuse && cmd === "set_ui_flag") throw refuse; },
      errToast: (e) => log.push("err:" + e), toast: (m) => log.push("toast:" + m), t: (k) => k,
      offerClipInboxCleanup: async () => { log.push("inbox"); },
      applyFlags() {}, applyValues() {}, renderViews() {}, renderGrid: async () => {}, fitAllTiles() {}, renderExpert() {}, savePalette: async () => {},
      confirmDialog: async () => true,
    });
    return { api: sb.api, log };
  };
  later(async () => {
    let r = mk();
    await r.api.resetOneExpertValue("flags", "clipWatcher", () => {});
    check(r.log.includes("inbox"), "resetting clipWatcher to off offers the inbox cleanup");
    r = mk("sync-backup-failed: x");
    await r.api.resetOneExpertValue("flags", "promptSync", () => {});
    check(r.log.includes("toast:syncBackupFailed") && !r.log.includes("inbox"), "a refused reset shows the row's own message");
    r = mk();
    await r.api.resetExpertGroup({ title: "g" }, { flags: ["clipWatcher"], values: [], selects: [], dropdowns: [], paths: [], palette: false }, 2);
    check(r.log.includes("inbox"), "a category reset owes the same side effects");
  });
});

// 92. The settings dialog's scale select follows the scale: after a settings re-sync and after the
// expert menu changes or resets the scale value.
section(() => {
  check(/fillScaleSelect\("ui-scale", "uiScale"\)/.test(extractBlock(read("settingsPanel.js"), "export function syncSettingsControls(")), "syncSettingsControls refills the scale select");
  const src = readExpert();
  const code = extractBlock(src, "async function afterValueWrite(") + "\n"
    + extractBlock(src, "export async function resetOneExpertValue(").replace("export ", "")
    + ";globalThis.api = { resetOneExpertValue };";
  later(async () => {
    const calls = [];
    const sb = run(code, {
      settings: { ui_values: { uiScale: 150 } }, EXPERT_VALUES: { uiScale: { def: 100 } }, EXPERT_SELECTS: {},
      invoke: async () => {}, errToast() {}, applyValues() {}, refreshTiles: async () => {}, renderExpert() {},
      fillScaleSelect: (id, key) => calls.push(id + ":" + key),
    });
    await sb.api.resetOneExpertValue("values", "uiScale", () => {});
    check(calls.join() === "ui-scale:uiScale", "resetting the scale refills the settings scale select");
  });
});

// 93. Resetting the secret timeout re-renders the grid like a slider change does.
section(() => {
  const src = readExpert();
  const code = extractBlock(src, "async function afterValueWrite(") + "\n"
    + extractBlock(src, "export async function resetOneExpertValue(").replace("export ", "")
    + ";globalThis.api = { resetOneExpertValue };";
  later(async () => {
    let renders = 0;
    const sb = run(code, {
      settings: { ui_values: { secretTimeoutMin: 30 } }, EXPERT_VALUES: { secretTimeoutMin: { def: 5 } }, EXPERT_SELECTS: {},
      invoke: async () => {}, errToast() {}, applyValues() {}, refreshTiles: async () => {}, renderExpert() {}, fillScaleSelect() {},
      renderGrid: async () => { renders++; },
    });
    await sb.api.resetOneExpertValue("values", "secretTimeoutMin", () => {});
    check(renders === 1, "resetting secretTimeoutMin renders the grid again");
  });
});

// 94. Clearing an expert-menu hotkey: a refused clear keeps the old text and says why.
section(() => {
  const src = readExpert();
  const code = extractBlock(src, "export async function clearHotkeyField(").replace("export ", "")
    + ";globalThis.api = { clearHotkeyField };";
  later(async () => {
    const toasts = [];
    const sb = run(code, { prettyAccel: (a) => a, hotkeyMessage: (e) => "msg:" + e, toast: (m) => toasts.push(m) });
    const input = { value: "F9" };
    await sb.api.clearHotkeyField(input, { onCommit: async () => { throw "hotkey-system"; } });
    check(input.value === "F9" && toasts.join() === "msg:hotkey-system", "a refused clear keeps the old hotkey text and shows the reason");
    await sb.api.clearHotkeyField(input, { onCommit: async (a) => a });
    check(input.value === "" && toasts.length === 1, "an accepted clear empties the field");
  });
});

// 95. The import previews take keyboard focus when they open (confirm, or Cancel while confirm is
// disabled) and hand it back to the opener when they close.
section(() => {
  const src = read("settingsPanel.js");
  const code = extractBlock(src, "function focusPreview(") + ";globalThis.api = { focusPreview };";
  const mk = (disabled) => {
    const log = [];
    const confirm = { disabled, focus: () => log.push("confirm") };
    const cancel = { focus: () => log.push("cancel") };
    const opener = { isConnected: true, focus: () => log.push("opener") };
    const sb = run(code, { document: { activeElement: opener } });
    return { log, confirm, cancel, opener, back: sb.api.focusPreview(confirm, cancel) };
  };
  let r = mk(false);
  check(r.log.join() === "confirm", "an import preview focuses its confirm button");
  r.back();
  check(r.log.join() === "confirm,opener", "closing an import preview hands focus back");
  r = mk(true);
  check(r.log.join() === "cancel", "a preview with nothing to import focuses Cancel");
  r = mk(false);
  r.opener.isConnected = false;
  r.back();
  check(r.log.join() === "confirm", "focus is not returned to an opener that is gone");
  check(/focusPreview\(confirmBtn, \$\("import-preview-cancel"\)\)/.test(extractBlock(src, "export async function runImportPreview(")), "the import preview uses focusPreview");
  check(/focusPreview\(confirmBtn, \$\("import-folder-cancel"\)\)/.test(extractBlock(src, "export async function runImportFolder(")), "the folder import uses focusPreview");
});

// 96. The language-pack update notices offer the manage dialog as their action and put the snooze
// under "Later" instead of "Cancel".
section(() => {
  const src = read("dictation.js");
  const code = extractBlock(src, "function langUpdateNotice(") + ";globalThis.api = { langUpdateNotice };";
  const log = [];
  let shown;
  const sb = run(code, {
    t: (k) => k, toast: (...a) => { shown = a; }, hideToast: () => log.push("hide"),
    invoke: (c) => { log.push("invoke:" + c); return Promise.resolve(); },
  });
  const manage = () => log.push("manage");
  sb.api.langUpdateNotice([{ label: "German" }], "ocrLangsManage", manage, "ocr_lang_snooze", 5000);
  const [msg, action, tint, chips, ms] = shown;
  check(action.label === "ocrLangsManage" && action.onClick === manage, "the notice action opens the manage dialog");
  check(chips.length === 1 && chips[0].label === "later" && ms === 5000, "the snooze sits under Later");
  action.onClick();
  check(log.join() === "manage", "the manage action does not snooze");
  chips[0].onClick();
  check(log.slice(1).join() === "hide,invoke:ocr_lang_snooze", "Later closes the toast and snoozes");
  shown = undefined;
  sb.api.langUpdateNotice([], "ocrLangsManage", manage, "ocr_lang_snooze", 5000);
  check(shown === undefined, "an empty list shows nothing");
  check(/langUpdateNotice\(e\.payload, "voiceLangsManage", openVoiceLangsModal, "voice_lang_snooze"/.test(src), "the voice notice opens the voice dialog");
});

// 97. The recording start countdown can be cancelled: Escape while it runs, and a Cancel action on
// its toast; Escape does nothing when no countdown runs.
section(() => {
  const src = read("capture.js");
  const code = "let recCountdownTimer = 7;\n" + extractBlock(src, "function cancelRecCountdown(") + "\n"
    + extractBlock(src, "function recCountdownEscape(") + ";globalThis.api = { recCountdownEscape, cancelRecCountdown, timer: () => recCountdownTimer };";
  const log = [];
  const sb = run(code, { clearTimeout: (id) => log.push("clear:" + id), hideToast: () => log.push("hide") });
  const key = (k) => ({ key: k, preventDefault: () => log.push("prevent") });
  sb.api.recCountdownEscape(key("Enter"));
  check(log.length === 0 && sb.api.timer() === 7, "other keys leave the countdown alone");
  sb.api.recCountdownEscape(key("Escape"));
  check(log.join() === "prevent,clear:7,hide" && sb.api.timer() === 0, "Escape stops the countdown and closes its toast");
  log.length = 0;
  sb.api.recCountdownEscape(key("Escape"));
  check(log.length === 0, "Escape without a countdown does nothing");
  check(/toast\(t\("recCountdownToast"\)[^\n]*onClick: cancelRecCountdown/.test(src), "the countdown toast carries a Cancel action");
  check(/document\.addEventListener\("keydown", recCountdownEscape\)/.test(src), "the Escape handler is registered");
});

// Backup diagnostics cards read label first, then value; the content preview and the
// statistics panel keep value first (a shared card helper with a labelFirst switch).
section(() => {
  const src = read("backups.js");
  const mkEl = () => ({ className: "", textContent: "", children: [], classList: { add(c) { this.owner.className += " " + c; } },
    append(...k) { this.children.push(...k); } });
  const doc = { createElement: () => { const e = mkEl(); e.classList.owner = e; return e; } };
  const sb = run(extractBlock(src, "export function statCard(").replace("export ", "") + ";globalThis.api = { statCard };", { document: doc });
  const first = (c) => c.children[0].className;
  check(first(sb.api.statCard("1", "A")) === "stat-val", "a plain stat card keeps the value first");
  const lf = sb.api.statCard("1", "A", true);
  check(first(lf) === "stat-label" && /stat-card-label-first/.test(lf.className), "a label-first stat card puts the label on top and marks itself");
  const dt = extractBlock(src, "const dtCard = ");
  check(/c\.append\(ll, vv\)/.test(dt) && /stat-card-label-first/.test(dt), "the date card puts its label on top");
  const ov = src.slice(src.indexOf("cards.append("), src.indexOf("const actions = "));
  for (const k of ["backupCount", "backupTotalSize"]) {
    check(ov.includes(`t("${k}"), true)`), `the ${k} card is label first`);
  }
  check(!/statCard\([^\n]*backupContent[^\n]*true\)/.test(src), "the content preview cards stay value first");
});

// The video editor opens through one in-flight promise: a burst of clicks asks the backend once.
later(async () => {
  const core = read("core.js");
  check(core.includes("createVideoEditorOpener("), "core.js opens the editor through the shared opener");
  const src = extractBlock(read("floatShared.js"), "export function createVideoEditorOpener(").replace("export ", "") + ";globalThis.api = { openVideoEditor: createVideoEditorOpener(invoke, () => toast(t(\"veOpening\"))) };";
  let calls = 0;
  const toasts = [];
  const invoke = () => { calls++; return new Promise((resolve) => setTimeout(() => resolve(true), 5)); };
  const sb = run(src, { invoke, toast: (m) => toasts.push(m), t: (k) => k, setTimeout, clearTimeout });
  const a = sb.api.openVideoEditor({ srcPath: "a.mp4" });
  const b = sb.api.openVideoEditor({ srcPath: "a.mp4" });
  check(a === b, "a second open while the first is pending returns the same promise");
  await a;
  check(calls === 1, "invoke runs once for a burst of opens, ran " + calls);
  await sb.api.openVideoEditor({ srcPath: "a.mp4" });
  check(calls === 2, "a later open asks the backend again, ran " + calls);
  check(toasts.length === 0, "a fast start shows no note");
  for (const f of ["gridMenus.js", "capture.js"]) {
    check(!read(f).includes('invoke("open_video_editor"'), f + " opens the editor through openVideoEditor");
  }
});

// Tags carry no colour: no chip colour, no dot, no colour command, no colorize button.
section(() => {
  const tags = read("tags.js");
  for (const needle of ["tagColor", "tag-dot", "set_tag_color", "--chip-color"]) {
    check(!tags.includes(needle), "tags.js still has " + needle);
  }
  check(!read("index.html").includes("tag-colorize"), "index.html still has the colorize button");
});

// Only the library filters by tag: no grid tag button or popover, no dimmed tiles.
section(() => {
  check(!read("index.html").includes("grid-tag"), "index.html still has the grid tag button");
  check(!read("gridMenus.js").includes("grid-tag"), "gridMenus.js still has the grid tag popover");
  check(!read("tiles.js").includes("tile-dimmed"), "tiles.js still dims tiles");
});

let guard;
const timedOut = new Promise((resolve) => { guard = setTimeout(() => { problems.push("an async check never finished"); resolve(); }, 3000); });
Promise.race([Promise.all(pending), timedOut]).then(() => {
  clearTimeout(guard);
  if (problems.length) {
    console.error("FAIL");
    for (const p of problems) console.error("  - " + p);
    process.exit(1);
  }
  console.log("main window fixes: ok");
});
