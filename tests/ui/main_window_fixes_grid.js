// Main-window fixes, part one: the Escape and Tab dispatchers, grid, toasts, views, counters, clears and the editor drafts.
// Sections run in order from main_window_fixes_check.js; the shared helpers sit in main_window_fixes_lib.js.
const { read, readEditor, readLibrary, readExpert, extractBlock, check, later, section, run } = require("./main_window_fixes_lib.js");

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
  check(/foldersOfView\(view\.id\)/.test(seg) && seg.indexOf("foldersOfView") < seg.indexOf("spareCell("), "add-to-layout must count folder cells as occupied before firstFree");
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
  check(/!controlOwnsActivateKey\(e\.target\) && kbFocus/.test(cf), "the Enter/Space branch must ask controlOwnsActivateKey");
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
  check(!/undoToast/.test(tiles), "moving a tile shows no undo toast (dragging it back is the undo)");
  check(/lock\.innerHTML = LOCK_SVG;/.test(tiles), "the tile lock badge reuses LOCK_SVG");
});

// 9. Views: one save per dialog confirm, a refused grid write restores the size boxes,
// a cancelled tab drag lets go, the test hooks stay out of the shipped window.
section(() => {
  const views = read("views.js");
  let release;
  const calls = [];
  const sb = run(`let viewModalSaving = false;\n${extractBlock(views, "export async function confirmViewModal(").replace("export ", "")}`, {
    viewModal: { name: { value: "Work", focus: () => {} }, cols: { value: "3" }, rows: { value: "2" } },
    viewModalId: null, viewModalColor: "",
    settings: { views: [] }, clampGrid: (v) => v,
    invoke: (cmd) => { calls.push(cmd); return new Promise((r) => { release = () => r({}); }); },
    assignSettings: () => {}, errToast: () => {}, closeViewModal: () => {}, renderViews: () => {}, renderGrid: async () => {}, writeState: (write) => write(),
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
    errToast: (e) => toasts.push(String(e)), renderGrid: async () => { rendered++; }, writeState: (write) => write(),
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
    CLIP_VAR_MAX: 10, toast: () => {}, failToast: () => {}, t: (k) => k,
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
    broadcastTheme: (theme, vars, preview) => sent.push({ theme, vars, preview }),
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

// 11b. The preview comes back to the main window without a second paint; a theme announced by
// the backend while the editor is open is what Cancel returns to, except during save and delete.
const themeEditor = () => {
  const th = read("theme.js");
  const main = read("main.js");
  const at = main.indexOf('listen("theme-changed"');
  const firstLine = main.slice(at, main.indexOf("\n", at));
  const listener = firstLine.endsWith("{") ? main.slice(at, main.indexOf("\n  });", at) + 6) : firstLine;
  const fns = ["export function previewThemeDraft(", "function broadcastThemeSoon(", "function cancelThemeBroadcast(",
    "export function broadcastTheme(", "export function holdThemeForEditor(", "export function closeThemeEditor(",
    "export async function saveThemeDraft(", "export async function deleteThemeDraft("]
    .filter((marker) => th.includes(marker))
    .map((marker) => extractBlock(th, marker).replace("export ", ""));
  const code = ["var themeBroadcastFrame = 0, themeBroadcastPending = null, savingTheme = false, writingTheme = false;", ...fns, listener].join("\n");
  const frames = new Map();
  let nextFrame = 1;
  const sent = [];
  const applied = [];
  let heard = null;
  const el = { value: "Night", disabled: false, focus: () => {}, classList: { add: () => {}, contains: () => false } };
  const sb = run(code, {
    themeDraft: null, themeRestore: null, themeDraftStart: null,
    settings: { theme: "custom:t1" },
    requestAnimationFrame: (fn) => { const id = nextFrame++; frames.set(id, fn); return id; },
    cancelAnimationFrame: (id) => { frames.delete(id); },
    emit: (name, payload) => { sent.push(payload); return Promise.resolve(); },
    listen: (name, fn) => { heard = fn; },
    applyTheme: (theme, vars) => applied.push({ theme, vars }),
    applyThemeVars: () => {},
    themeColorScheme: () => "dark",
    document: { documentElement: { setAttribute: () => {}, style: {} } },
    $: () => el,
    hideRestoringFocus: () => {}, closeColorPop: () => {}, fillThemeSelect: () => {},
    assignSettings: () => {}, toast: () => {}, failToast: () => {}, errToast: (e) => problems.push(`theme editor: ${e}`),
    t: (key) => key, themeBase: () => "dark", customThemeId: () => "t1",
    confirmDialog: async () => true,
  });
  sb.hear = (payload) => heard({ payload });
  sb.open = () => {
    sb.themeRestore = { theme: "light", vars: {} };
    sb.themeDraft = { id: "t1", name: "Night", base: "dark", vars: { accent: "#111111" } };
  };
  sb.flush = () => { for (const [id, fn] of [...frames]) { frames.delete(id); fn(); } };
  return { sb, sent, applied, frames };
};

section(() => {
  const { sb, sent, applied, frames } = themeEditor();
  sb.open();
  sb.previewThemeDraft();
  sb.flush();
  check(sent.length === 1 && sent[0].preview === true, `a preview frame is marked as one (got ${JSON.stringify(sent)})`);
  sb.hear(sent[0]);
  check(applied.length === 0, "the main window ignores the echo of its own preview");

  sb.hear({ theme: "ocean", vars: {} });
  check(applied.length === 0, "a theme announced while the editor is open does not replace the preview");
  sb.flush();
  const again = sent[sent.length - 1];
  check(again.preview === true && again.vars.accent === "#111111", "the other windows get the preview painted again");
  sb.closeThemeEditor();
  check(applied[applied.length - 1]?.theme === "ocean", `Cancel returns to the announced theme (got ${JSON.stringify(applied)})`);
  check(!sent[sent.length - 1].preview && sent[sent.length - 1].theme === "ocean", "the revert is not a preview");

  sb.hear({ theme: "neon", vars: {} });
  check(applied[applied.length - 1]?.theme === "neon", "with the editor closed an announced theme is applied");

  sb.open();
  sb.previewThemeDraft();
  sb.closeThemeEditor(false);
  check(frames.size === 0, "closing after save or delete drops the queued preview frame");
});

for (const action of ["saveThemeDraft", "deleteThemeDraft"]) {
  later(async () => {
    const { sb, applied } = themeEditor();
    sb.invoke = async (cmd) => {
      if (cmd === "current_theme") return "light";
      sb.hear({ theme: "programmer", vars: {} });
      return {};
    };
    sb.open();
    await sb[action]();
    check(applied.some((a) => a.theme === "programmer"), `${action}: the backend's theme is applied, not held back by the draft`);
    sb.open();
    const before = applied.length;
    sb.hear({ theme: "neon", vars: {} });
    check(applied.length === before, `${action}: afterwards an open editor holds announcements again`);
  });
}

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
  // Kinds the window wraps in a busy entry: each has its own label, and their callers toast the outcome.
  const busy = [...new Set(["backups.js", "settingsPanel.js"].flatMap((f) => [...read(f).matchAll(/withTaskbarBusy\("([a-z-]+)"/g)].map((m) => m[1])))].sort();
  check(busy.join() === "backup,import,restore", `backup, restore and import are busy kinds of their own (got ${busy})`);
  const busyLabels = busy.map((k) => sb.bgOpLabel(k));
  check(!busyLabels.includes("bgOpLabelDownload") && new Set(busyLabels).size === busy.length, `no busy kind is announced as a download (got ${busyLabels})`);
  const toasts = [];
  const start = bg.indexOf("export const bgOpsToasted"), end = bg.indexOf("export function wireBgOps");
  let ops = [];
  const job = run(bg.slice(start, end).replace(/^export /gm, ""), {
    $: () => ({ classList: { toggle() {} } }), invoke: async () => ops, t: (k) => k, toast: (m) => toasts.push(m), failToast: (m) => toasts.push(m),
    errToast() {}, bgKindNoun: (k) => k, bgOpsPop: { classList: { contains: () => true } }, renderBgOpsPop() {},
  });
  later(async () => {
    await job.refreshBgOps();
    ops = busy.map((k, i) => ({ id: k, kind: k, state: "done", started_at_ms: i + 1 }));
    await job.refreshBgOps();
    check(!toasts.length, `a finished busy entry raises no toast of its own (got ${toasts.length})`);
  });
  const bs = String.fromCharCode(92);
  for (const file of ["bgOps.js", "backups.js", "backupList.js", "dictation.js", "management.js"]) {
    check(!read(file).includes(bs + "u2014"), `${file} writes no em dash escape`);
  }
  check(read("core.js").includes('export const EMPTY_VALUE = "' + bs + 'u2013";'), "core.js defines EMPTY_VALUE as a lone en dash");
  check(read("backupList.js").includes('armButton(del, t("deleteConfirmArmed"))'), "the armed delete label is a translated string");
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
    `let modalSaving = ${saving};\nvar confirmAsked = 0;\nfunction flag() { return true; }\nconst modalState = { mode: "create" };\nfunction commitTagInput() {}\nfunction editorLocked() { return false; }\nfunction modalSnapshot() { return "x"; }\nlet modalInitial = "";\nconst confirmDialog = async () => { confirmAsked++; return "alt"; };\nfunction t(k) { return k; }\n${extractBlock(ed, "export async function confirmDiscardIfDirty(").replace("export ", "")}`,
    {},
  );
  const sb = mk(true);
  later(async () => {
    check((await sb.confirmDiscardIfDirty()) === false && sb.confirmAsked === 0, "no discard prompt and no close while a save is in flight");
    const idle = mk(false);
    check((await idle.confirmDiscardIfDirty()) === true, "an idle editor still asks and closes");
  });
  check(/export function closeModal\([^)]*\) \{\n  \/\/[^\n]*\n  if \(modalSaving\) return;/.test(ed), "closeModal waits for the save in flight");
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
  const core = read("core.js");
  const src = (/export const THUMB_CACHE_MAX = [0-9]+;/.exec(core)[0] + "\n" + extractBlock(core, "export function pruneThumbCache(")).replace(/export /g, "");
  let reads = 0;
  const list = [{ id: "a" }, { id: "b" }];
  const prompts = new Proxy(list, { get(t, k) { if (k === "some") reads += 100; return t[k]; } });
  const sb = run(src, { prompts });
  const cache = new Map([["a", 1], ["b", 2], ["gone", 3]]);
  sb.pruneThumbCache(cache);
  check([...cache.keys()].join() === "a,b", "prune drops only ids no prompt has");
  check(reads === 0, "prune does not scan the prompts once per cached id");
});

// 21b. A very large library keeps only the newest thumbnails in each panel's cache.
section(() => {
  const core = read("core.js");
  const src = (/export const THUMB_CACHE_MAX = [0-9]+;/.exec(core)[0] + "\n" + extractBlock(core, "export function pruneThumbCache(")).replace(/export /g, "");
  const list = Array.from({ length: 4000 }, (_, i) => ({ id: "p" + i }));
  const sb = run(src, { prompts: list });
  const cache = new Map(list.map((p) => [p.id, 1]));
  sb.pruneThumbCache(cache);
  check(cache.size === Number(/THUMB_CACHE_MAX = ([0-9]+)/.exec(core)[1]), `the cache is cut to its cap (got ${cache.size})`);
  check(cache.has("p3999") && !cache.has("p0"), "the oldest entries go first");
});

// 22. U5: the grid batch bar builds its palette once and keeps a picked view while the selection grows.
section(() => {
  const lib = readLibrary();
  const bc = extractBlock(lib, "export function buildBatchColors(").replace("export ", "");
  let built = 0;
  const wrap = { childElementCount: 0, dataset: {} };
  const sb = run(bc, { $: () => wrap, COLORS: ["", "#111111"], doGridBatch() {}, doBatch() {}, openColorPop() {}, buildSwatches: () => { built++; wrap.childElementCount = 5; } });
  sb.buildBatchColors("grid-batch-colors");
  sb.buildBatchColors("grid-batch-colors");
  check(built === 1, "the batch palette is built once, not on every checkbox click");
  sb.COLORS = ["", "#222222"];
  sb.buildBatchColors("grid-batch-colors");
  check(built === 2, "a changed palette rebuilds the batch colour row");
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

