// Main-window fixes, part four: recovery, import and restore flows, the folder window, launcher and countdown.
// Sections run in order from main_window_fixes_check.js; the shared helpers sit in main_window_fixes_lib.js.
const { read, readEditor, readLibrary, readExpert, extractBlock, check, later, section, run } = require("./main_window_fixes_lib.js");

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
      saveDraftNow: async () => {}, draftLastSaved: null,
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

// An over-long restore password is answered with the limit, not with "wrong password", and the
// password fields never cut a paste short.
section(() => {
  const sp = read("settingsPanel.js");
  const errors = run(read("errors.js").replace(/^export /gm, "").replace(/^import .*$/gm, ""), {});
  const t = (k) => (k === "errPasswordTooLong" ? "limit {n}" : k);
  const refusal = "password too long (limit 128 bytes)";
  const asked = [];
  const answers = ["needed", refusal];
  const sb = run(extractBlock(sp, "export async function runImportAll(").replace("export ", ""), {
    withDialog: (f) => f(), $: () => ({ checked: true }), LANG: "en", LOCK_SVG: "", Number, t,
    errText: (e) => errors.errMessage(e, t),
    invoke: async (cmd) => {
      if (cmd === "pick_backup_file") return "p.zip";
      throw answers.shift() === "needed" ? "password-required" : refusal;
    },
    confirmDialog: async (o) => {
      if (!o.input) return true;
      asked.push(o.message);
      return asked.length > 1 ? null : "typed";
    },
    withTaskbarBusy: async (_k, f) => f(),
  });
  later(async () => {
    await sb.runImportAll();
    check(asked.join("|") === "backupPwBody|limit 128", "the retry dialog names the limit, got " + asked.join("|"));
    check(!/pwIn2?\.maxLength/.test(read("backups.js")), "the backup password fields do not truncate");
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
  check(/if \(await saveFolder\(now, \{ color: hex \}\)\) await renderGrid\(true\);\s*else await renderGrid\(\);/.test(src),
    "a colour save redraws the grid, a failed one refetches first");
});

// Archiving a tile: the write runs inside writeState, and the tag lands on the prompt of the list
// as it is after the write, not on an object a refetch has replaced.
later(async () => {
  const gm = read("gridMenus.js");
  const from = gm.indexOf("if (!prompts.some((x) => x.id === id)) return;\n      const tag = await ensureArchiveTagName();");
  const body = gm.slice(from, gm.indexOf("invalidateLibrarySearch();", from));
  const prompts = [{ id: "a", tags: ["x"] }];
  let guarded = false;
  const sb = run("globalThis.go = async (id) => {" + body + "};", {
    prompts, tagKey: (s) => s.toLowerCase(), ensureArchiveTagName: async () => "Archive", assignSettings() {}, errToast() {},
    writeState: async (write) => { guarded = true; return write(); },
    invoke: async () => { prompts[0] = { id: "a", tags: ["x", "new"] }; return {}; },
  });
  await sb.go("a");
  check(guarded, "archiving drops state answers asked before the write");
  check(String(prompts[0].tags) === "x,new,Archive", "the archive tag lands on the current prompt, got " + prompts[0].tags);
});

// A palette change drops state answers asked before the stored colours were rewritten.
later(async () => {
  const code = extractBlock(read("expertMenuControls.js"), "export async function remapPaletteColors(").replace("export ", "") + "\nglobalThis.go = remapPaletteColors;";
  const order = [];
  const sb = run(code, {
    COLORS: ["", "#222222"], PALETTE_LEN: 1, assignPrompts() {}, assignSettings() {}, loadPalette() {}, errToast() {},
    writeState: async (write) => { order.push("cut"); const r = await write(); order.push("done"); return r; },
    invoke: async (cmd) => { order.push(cmd); return { prompts: [], settings: {} }; },
  });
  await sb.go(["#111111"]);
  check(String(order) === "cut,remap_colors,done,get_state", "the colour rewrite is a guarded write, got " + order);
});

// The global search never shows the attached file of a locked prompt.
section(() => {
  const code = extractBlock(read("globalSearch.js"), "export function gsAttachmentHits(").replace("export ", "") + "\nglobalThis.go = gsAttachmentHits;";
  const file = { id: "a", name: "", file_path: "C:/x/salary.pdf" };
  const hits = (locked) => run(code, { prompts: [{ ...file, locked }], editPrompt() {} }).go("salary").length;
  check(hits(true) === 0 && hits(false) === 1, "only an unlocked prompt is found by its file path");
});

// 78. The plus key becomes a name the backend parser accepts (never a bare "+" that the
// separator splits), prettyAccel shows it readably, and the hotkey list returns the focus to
// the row it rebuilt.
section(() => {
  const hk = read("hotkeys.js");
  const sb = run(hk.slice(hk.indexOf("const OEM_BY_VK"), hk.indexOf("// Build a Tauri accelerator")) + "\n"
    + extractBlock(hk, "export function accelFromEvent(").replace("export ", "") + "\n"
    + "const MOD_LABELS = { CommandOrControl: () => 'Ctrl', Shift: () => 'Shift' };\n"
    + hk.slice(hk.indexOf("// Key names the backend parser"), hk.indexOf("export function prettyAccel(")).replace(/^export /gm, "") + "\n"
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
    chainMode: true, afterChainPicks: (fn) => fn(), setChainMode: (v) => calls.push(["mode", v]), flag: () => true, setChainLock: () => calls.push(["lock"]), chainSel: [],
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
    const results = { innerHTML: "<b>secret</b>" };
    const sb = run("let gsOpen = true; let gsOpener = opener; let gsFlatRows = [1]; let gsPromptReq = {};\n" + fn + "\nglobalThis.close = closeGlobalSearch; globalThis.rest = () => [gsFlatRows.length, gsPromptReq];", { opener, document: doc, $: (id) => (id === "gs-results" ? results : overlay) });
    return { sb, log, results };
  };
  let r = mk("overlay"); r.sb.close();
  check(r.log.join() === "opener", "focus inside the overlay returns to the opener");
  check(r.results.innerHTML === "" && r.sb.rest().join() === "0,", "no hit text stays behind the closed overlay");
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
  const fn = extractBlock(src, "export async function restoreBackup(name, vaultOther, unreadable = 0, pressed = null) {").replace("export ", "");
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
    // A snapshot with entries this account cannot open says so, in the singular for one.
    for (const [unreadable, key] of [[1, "backupUnreadableRowsOne"], [3, "backupUnreadableRows"]]) {
      let text = "";
      const helper = extractBlock(src, "function unreadableRowsText(n) {");
      const sb = run("let restoreBusy = false;\n" + helper + "\n" + fn + "\nglobalThis.go = restoreBackup;", {
        t: (k) => k, LANG: "en", confirmDialog: async (o) => { text = o.message; return false; },
        $: () => ({ checked: true }), withTaskbarBusy: async (_k, f) => f(), invoke: async () => ({ unreadable }),
        val: () => 5, errToast() {},
      });
      await sb.go("snap");
      check(text === "backupRestoreConfirm\n\n" + key, "unreadable entries are named before the restore: " + unreadable);
    }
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
      const seen = { toasts: 0, closed: 0, info: "set", resultHidden: false };
      let fn;
      const ctx = {
        updateInfo: { version: "9.9.9" },
        updateModal: { skip: { addEventListener: (_e, f) => { fn = f; } } },
        invoke: async () => { if (fail) throw "no"; }, errToast: () => { seen.toasts++; },
        setStatusText() {}, updateVersion: { classList: { remove() {} } }, appVersion: "1",
        closeUpdateModal: () => { seen.closed++; }, toast() {}, failToast() {}, t: (k) => k,
        $: (id) => ({ classList: { add: () => { if (id === "update-result") seen.resultHidden = true; } } }),
      };
      const sb = run("let updateInfo = ctx.updateInfo; const updateModal = ctx.updateModal;\n" + handler + "\nglobalThis.info = () => updateInfo;", { ...ctx, ctx });
      await fn();
      return { ...seen, info: sb.info() };
    };
    const bad = await go(true);
    check(bad.toasts === 1 && bad.closed === 0 && bad.info !== null, "a failed save shows the error and keeps the notice");
    check(!bad.resultHidden, "a failed save keeps the result line");
    const good = await go(false);
    check(good.closed === 1 && good.info === null, "a saved skip clears the notice");
    check(good.resultHidden, "a saved skip hides the line saying the version is available");
  });
});

// A later check that finds nothing withdraws the earlier offer: no stale install dialog.
section(() => {
  const src = read("about.js");
  const i = src.indexOf("updateBtn.addEventListener(\"click\", async () => {");
  check(i > 0, "the check handler exists");
  const handler = src.slice(i, src.indexOf("updateModal.install.addEventListener", i));
  later(async () => {
    const go = async (available, modalOpen) => {
      let fn;
      const seen = { closed: 0 };
      const classes = { add() {}, remove() {}, toggle() {} };
      const ctx = {
        updateBtn: { addEventListener: (_e, f) => { fn = f; }, classList: classes, setAttribute() {}, removeAttribute() {} },
        invoke: async () => ({ available, version: "9.9.9" }), setTimeout: (f) => f(),
        $: () => ({ classList: classes }), setStatusText() {}, offerUpdate() {},
        updateVersion: { classList: classes, dataset: {} }, appVersion: "1", LANG: "en", t: (k) => k,
        updateModal: { skip: { classList: { contains: () => false } }, root: { classList: { contains: () => !modalOpen } } },
        closeUpdateModal: () => { seen.closed++; },
      };
      const sb = run("let checking = false, installing = false, updateInfo = { available: true, version: \"9.9.9\" };\n" + handler + "\nglobalThis.info = () => updateInfo;", ctx);
      await fn();
      return { ...seen, info: sb.info() };
    };
    const gone = await go(false, true);
    check(gone.info === null, "a check without an update drops the earlier offer");
    check(gone.closed === 1, "and closes the dialog still showing it");
  });
});

// A second backup of the same second carries "-2" on its folder name and still has a date.
section(() => {
  const sb = run(extractBlock(read("backups.js"), "export function parseStamp(").replace("export ", "") + "\nglobalThis.parse = parseStamp;", { Date, String, isNaN });
  const plain = sb.parse("2026-12-24_12-00-00");
  const second = sb.parse("2026-12-24_12-00-00-2");
  check(!!plain && !!second && second.getTime() === plain.getTime(), "a suffixed backup name reads as the same date");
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
      renderExpert() {}, syncSettingsControls() {}, renderViews() {}, renderGrid: async () => {}, toast() {}, failToast() {}, t: (k) => k, COLORS: [], remapPaletteColors: async () => false,
      invoke: async (cmd) => (cmd === "get_settings" ? { ui_values: { historyDays: 0 }, ui_texts: { salt: "s" } } : undefined),
    });
    await sb.onResetExpert();
    check(settings.ui_values.historyDays === 0 && !("b" in settings.ui_values) && settings.ui_texts.salt === "s" && !("c" in settings.ui_texts), "a finished expert reset shows the values and texts the backend kept");
  });
});

const tick = () => new Promise((resolve) => setImmediate(resolve));

// 88b. A theme pushed while the tray window reads its theme is the one that stays.
section(() => {
  later(async () => {
    for (const file of ["tray.js", "launcher.js"]) {
      const painted = [], handlers = {};
      let answer;
      const held = new Promise((resolve) => { answer = resolve; });
      const el = { addEventListener() {}, focus() {}, setAttribute() {}, setSelectionRange() {}, value: "" };
      const sb = run("let bootDone = false, lateFill = null, maxResults = 0, TXT = {}, prompts = [], usage = {}, lastUsed = {}; let OPENED_AT = 0;\n"
        + extractBlock(read(file), "async function boot() {") + "\nglobalThis.boot = boot;", {
        listen: async (name, fn) => { handlers[name] = fn; }, applyFloatTheme: (theme) => painted.push(theme),
        invoke: (cmd) => (cmd === "current_theme" ? held : cmd === "launcher_items" ? Promise.resolve({ prompts: [] }) : Promise.resolve(null)),
        searchEl: el, onSearchInput() {}, openMenu() {}, applyPrefill() {}, seedField() {}, render() {}, buildKeysHint() {},
        resolveLang: () => "en", LANGS: [], compactTexts: () => ({}), MAX_RESULTS_DEFAULT: 8, document: { documentElement: {} }, window: {},
        requestAnimationFrame: (f) => f(), setTimeout,
      });
      const booted = sb.boot();
      await tick();
      check(!!handlers["theme-changed"], `${file} listens before it reads`);
      handlers["theme-changed"]?.({ payload: { theme: "dark", vars: {} } });
      answer("light");
      await booted;
      check(painted.join() === "dark", `${file} keeps the pushed theme, got ${painted}`);
    }
  });
});

// 88c. A cancel while the editor saves or deletes neither closes it nor sends the old colours.
section(() => {
  const log = [];
  const sb = run("let writingTheme = true, themeRestore = { theme: 'old', vars: {} }, themeDraft = {}, themeDraftStart = {};\n"
    + extractBlock(read("theme.js"), "export function closeThemeEditor(").replace("export ", "")
    + "\nglobalThis.close = closeThemeEditor; globalThis.done = () => { writingTheme = false; };", {
    hideRestoringFocus: () => log.push("hide"), $: () => ({}), closeColorPop() {}, cancelThemeBroadcast() {},
    applyTheme: () => log.push("apply"), broadcastTheme: () => log.push("send"),
  });
  sb.close();
  check(log.length === 0, `nothing happens during the write, got ${log}`);
  sb.close(false);
  check(log.join() === "hide", `the write itself closes without a revert, got ${log}`);
});

// 88d. The settings import writes through the guard and takes the state from the guarded fetch.
section(() => {
  const src = read("management.js");
  const body = src.slice(src.indexOf('EXPERT_ACTIONS["settings-import"]'), src.indexOf('EXPERT_ACTIONS["ocr-index-backfill"]'));
  check(/await writeState\(\(\) => invoke\("apply_settings_import", \{ path \}\)\);\s*await renderGrid\(\);/.test(body), "import through writeState, then the guarded fetch");
  check(!/get_state/.test(body), "no fetch of its own");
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
  const fn = extractBlock(src, "clipInbox: async (undone) => {").replace("clipInbox:", "const clipInbox =");
  later(async () => {
    const log = [];
    const sb = run(fn + ";globalThis.clipInbox = clipInbox;", {
      invoke: async (cmd) => { log.push(cmd); if (cmd === "clip_inbox_list") throw new Error("boom"); },
      errToast: (e) => log.push("err:" + e.message), toast: (m) => log.push("toast:" + m), failToast: (m) => log.push("toast:" + m), undoToast() {}, restoreClipInbox() {}, t: (k) => k,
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
      errToast: (e) => log.push("err:" + e), toast: (m) => log.push("toast:" + m), failToast: (m) => log.push("toast:" + m), t: (k) => k,
      offerClipInboxCleanup: async () => { log.push("inbox"); },
      applyFlags() {}, applyValues() {}, renderViews: () => log.push("views"), renderGrid: async () => {}, fitAllTiles() {}, renderExpert() {}, savePalette: async () => {},
      syncFlagSwitches() {}, syncRowReset() {},
      confirmDialog: async () => true, changedKeysInGroup: () => ({}),
    });
    return { api: sb.api, log };
  };
  later(async () => {
    let r = mk();
    await r.api.resetOneExpertValue("flags", "clipWatcher", () => {});
    check(r.log.includes("inbox"), "resetting clipWatcher to off offers the inbox cleanup");
    check(r.log.includes("views"), "resetting a switch redraws the view bar");
    r = mk("sync-backup-failed: x");
    await r.api.resetOneExpertValue("flags", "promptSync", () => {});
    check(r.log.includes("toast:syncBackupFailed") && !r.log.includes("inbox"), "a refused reset shows the row's own message");
    r = mk();
    await r.api.resetExpertGroup({ title: "g" }, { flags: ["clipWatcher"], values: [], selects: [], dropdowns: [], paths: [], colors: [], palette: false }, 2);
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
    const sb = run(code, { prettyAccel: (a) => a, hotkeyMessage: (e) => "msg:" + e, toast: (m) => toasts.push(m), failToast: (m) => toasts.push(m) });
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
    t: (k) => k, toast: (...a) => { shown = a; }, failToast: (...a) => { shown = a; }, hideToast: () => log.push("hide"),
    invoke: (c) => { log.push("invoke:" + c); return Promise.resolve(); },
  });
  const manage = () => log.push("manage");
  sb.api.langUpdateNotice([{ label: "German" }], "ocrLangsManage", manage, "ocr_lang_snooze", "ocr_lang_ack", 5000);
  const [msg, action, tint, chips, ms] = shown;
  check(action.label === "ocrLangsManage", "the notice action opens the manage dialog");
  check(chips.length === 1 && chips[0].label === "later" && ms === 5000, "the snooze sits under Later");
  action.onClick();
  check(log.join() === "invoke:ocr_lang_ack,manage", "the manage action answers the notice and opens the dialog");
  chips[0].onClick();
  check(log.slice(2).join() === "hide,invoke:ocr_lang_snooze", "Later closes the toast and snoozes");
  shown = undefined;
  sb.api.langUpdateNotice([], "ocrLangsManage", manage, "ocr_lang_snooze", "ocr_lang_ack", 5000);
  check(shown === undefined, "an empty list shows nothing");
  check(/langUpdateNotice\(e\.payload, "voiceLangsManage", openVoiceLangsModal, "voice_lang_snooze", "voice_lang_ack"/.test(src), "the voice notice opens the voice dialog");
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

// Picking a new target while the start countdown runs stops that countdown: it must not start a take
// with the old target under the open picker.
section(() => {
  const src = read("capture.js");
  const code = "let recCountdownTimer = setTimeout(() => {}, 0), recStopping = false;\n" + extractBlock(src, "function cancelRecCountdown(") + "\n"
    + extractBlock(src, "const startOrStopRecording = async () => {")
    + ";globalThis.api = { startOrStopRecording, timer: () => recCountdownTimer };";
  const log = [];
  const sb = run(code, {
    setTimeout, clearTimeout: () => log.push("clear"), hideToast: () => log.push("hide"), recordBtnActive: () => false, errToast() {},
    invoke: (cmd) => { log.push(cmd); return Promise.resolve(); },
  });
  sb.api.startOrStopRecording();
  check(log.join() === "clear,hide,open_recorder" && sb.api.timer() === 0, `a new pick cancels the running countdown first (got ${log.join()})`);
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

// The introduction leaves out a hint whose control is not on screen, and the expert action closes
// the settings before it starts.
section(() => {
  const tour = read("tour.js");
  const steps = run(read("tourContent.js").replace("export const", "var"), {}).TOUR_STEPS;
  const el = (rects) => ({ getClientRects: () => Array(rects).fill({}) });
  const page = { "#input": el(1), "#grid .tile:not(.folder-tile)": el(1), "#library-btn": el(0) };
  const sb = run(extractBlock(tour, "export async function openTour(").replace("export ", ""), {
    TOUR_STEPS: steps, tourSteps: [], tourStep: 0, tourWatch: null, tourAside: null, tourKeydown: () => {},
    otherOverlays: () => [], stepAside: () => {},
    MutationObserver: class { observe() {} }, placeTourHint() {}, renderTourStep: () => {},
    $: () => ({ classList: { remove: () => {} } }),
    document: { querySelector: (s) => page[s] || null, addEventListener: () => {} },
  });
  later(async () => {
    await sb.openTour();
    const targets = sb.tourSteps.map((s) => s.target);
    check(targets.length === 2 && !targets.includes("#library-btn"),
      "the hidden library button gets no hint, got " + targets.join(", "));
  });
  const calls = [];
  const wired = run(extractBlock(tour, "export function wireTour(").replace("export ", ""), {
    EXPERT_ACTIONS: {}, hideSettings: () => calls.push("hide"), openTour: () => calls.push("open"),
  });
  wired.wireTour();
  wired.EXPERT_ACTIONS["tour-open"]();
  check(calls.join() === "hide,open", "tour-open closes the settings before the introduction, got " + calls.join());
});
