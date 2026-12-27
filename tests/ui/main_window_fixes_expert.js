// Main-window fixes, part two: the expert menu, settings write rollbacks, hotkey fields and the dialog names.
// Sections run in order from main_window_fixes_check.js; the shared helpers sit in main_window_fixes_lib.js.
const { read, readExpert, extractBlock, check, later, section, run } = require("./main_window_fixes_lib.js");

// 25. Expert menu: a refused write puts the previous value back instead of keeping the optimistic one.
section(() => {
  const src = readExpert();
  const persist = extractBlock(src, "export async function persistUiText(").replace("export ", "");
  const reset = extractBlock(src, "async function afterFlagWrite(") + "\n" + extractBlock(src, "async function afterValueWrite(") + "\n" + extractBlock(src, "export async function resetOneExpertValue(").replace("export ", "");
  const make = (fail, settings) => {
    const toasts = [];
    const sb = run([persist, reset].join("\n"), {
      settings, invoke: async () => { if (fail) throw new Error("denied"); }, errToast: (e) => toasts.push(String(e.message || e)),
      toast() {}, failToast() {}, t: (k) => k, offerClipInboxCleanup: async () => {}, shipsOn: () => true, applyFlags() {}, applyValues() {}, fitAllTiles() {}, refreshTiles: async () => {},
      renderGrid: async () => {}, renderExpert() {}, renderViews() {}, TILE_DOM_FLAGS: new Set(), EXPERT_VALUES: { gap: { def: 9 } }, EXPERT_SELECTS: {}, EXPERT_DROPDOWNS: {},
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
    return { value: "", dataset: {}, children: [], classList: { toggle: (c, on) => (on ? cl.add(c) : cl.delete(c)), remove: (c) => cl.delete(c), add: (c) => cl.add(c), contains: (c) => cl.has(c), has: (c) => cl.has(c) }, appendChild(c) { this.children.push(c); }, append() {}, setAttribute() {}, addEventListener(ev, fn) { (this.h = this.h || {})[ev] = fn; }, focus() {} };
  };
  const made = [];
  const settings = { ui_values: { retentionDays: 7 } };
  const sb = run(sel, {
    settings, EXPERT_SELECTS: { retentionDays: { label: "x", options: [1, 7, 30], def: 7, unit: "d" } },
    document: { createElement: () => { const e = el(); made.push(e); return e; } }, t: (k) => k, withTip() {}, rowResetBtn: () => null, labelControl() {},
    formatValue: (c, o) => String(o), TIME_UNITS: { d: "day" }, fmtUnitName: () => "d", LANG: "en", attachSelectPicker() {}, SELECT_CUSTOM_MIN: 1, SELECT_CUSTOM_MAX: 999,
    invoke: async () => { throw new Error("denied"); }, errToast() {}, syncRowReset() {}, expertOnlyChanged: false, renderExpert() {}, unrollBox: (_, change) => change(),
  });
  sb.selectRow("retentionDays");
  later(async () => {
    const select = made.find((e) => e.h && e.h.change);
    select.value = "30";
    select.h.change();
    await new Promise((r) => setTimeout(r, 20));
    check(settings.ui_values.retentionDays === 7 && select.value === "7", "a refused select write restores the value and the control");
  });
  // Picking "custom" stores nothing until a number is entered: a guessed one could delete data.
  const own = [], writes = [];
  const kept = { ui_values: { keepDays: 0 } };
  const sb2 = run(sel, {
    settings: kept, EXPERT_SELECTS: { keepDays: { label: "x", options: [0, 30, 90], def: 30, unit: "d" } },
    document: { createElement: () => { const e = el(); e.addEventListener = (ev, fn) => { (e.h = e.h || {})[ev] = fn; }; own.push(e); return e; } }, t: (k) => k, withTip() {}, rowResetBtn: () => null, labelControl() {},
    formatValue: (c, o) => String(o), TIME_UNITS: { d: "day" }, fmtUnitName: () => "d", LANG: "en", attachSelectPicker() {}, SELECT_CUSTOM_MIN: 1, SELECT_CUSTOM_MAX: 999,
    invoke: async (_, a) => { writes.push(a.value); }, errToast() {}, syncRowReset() {}, expertOnlyChanged: false, renderExpert() {}, unrollBox: (_, change) => change(),
  });
  sb2.selectRow("keepDays");
  later(async () => {
    const select = own.find((e) => e.h && e.h.change && e.type !== "number");
    const num = own.find((e) => e.type === "number");
    const pick = () => { select.value = "custom"; select.h.change(); };
    pick();
    await new Promise((r) => setTimeout(r, 20));
    check(!writes.length && kept.ui_values.keepDays === 0 && num.value === "", "picking custom writes nothing and leaves the field empty");
    num.h.blur();
    check(select.value === "0" && num.classList.has("hidden"), "leaving the empty field shows the stored choice again");
    pick();
    num.value = "0"; num.h.change();
    await new Promise((r) => setTimeout(r, 20));
    check(kept.ui_values.keepDays === 0, "a typed 0 keeps the 0 choice instead of one day");
    num.value = "0.4"; num.h.change();
    await new Promise((r) => setTimeout(r, 20));
    check(kept.ui_values.keepDays === 1, "a small decimal becomes the smallest number, not the 0 choice, got " + kept.ui_values.keepDays);
    num.value = "45"; num.h.change();
    await new Promise((r) => setTimeout(r, 20));
    check(kept.ui_values.keepDays === 45 && writes.at(-1) === 45, "a typed number is stored");
    num.value = "3.5"; num.h.change();
    await new Promise((r) => setTimeout(r, 20));
    check(writes.at(-1) === 4 && String(num.value) === "4", "a decimal is stored and shown as a whole number, got " + num.value);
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
  const fn = extractBlock(src, "export async function savePalette(").replace("export ", "");  // the refused path never reaches the remap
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
  const sec = { classList: { toggle() {} }, closest: () => null, querySelector: () => ({ setAttribute: (k, v) => { attrs[k] = v; } }) };
  const sb = run(fn, { expertCollapsedSet: () => set, settings: {}, saveExpertCollapsed() {}, renderExpert() {}, unrollBox: (el, change) => change() });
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
      renderExpert() {}, syncSettingsControls() {}, renderViews() {}, renderGrid: async () => {}, toast: (m) => toasts.push(m), failToast: (m) => toasts.push(m), t: (k) => k, COLORS: [], remapPaletteColors: async () => false,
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
      invoke: async () => { throw new Error("denied"); }, errToast: (e) => errs.push(e), reloadEverything: async () => { reloaded++; }, COLORS: [], remapPaletteColors: async () => false });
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
  check(/renderStoragePanel/.test(open) && /remeasuredRetentionPanel/.test(open) && /renderBackupPanel/.test(open) && /Promise\.all/.test(open), "openBackups returns the render of all three panels");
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
      assignSettings: () => {}, writeState: (write) => write(), invoke: async (cmd) => { if (cmd === "set_view_grid") throw new Error("denied"); return {}; },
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
      assignSettings: (r) => assigned.push(r), writeState: (write) => write(), errToast: (e) => errs.push(e), closeViewModal() {}, renderViews: () => redraw.push("views"), renderGrid: async () => {},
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
        writeState: (write) => write(),
        gridEl: { querySelector: () => null }, activeView: () => view, optFlag: () => false, viewsContaining: () => [other],
        layoutOf: (v) => v.layouts.k || (v.layouts.k = {}), gridKeyOf: () => "k", moveTileDom: () => true, flipRows: (box, change) => change(),
        invoke: async (cmd) => { log.push(cmd); if (cmd === bad) throw new Error("denied"); return {}; },
        errToast: () => log.push("toast"), assignSettings: () => log.push("assign"), renderGrid: async () => { log.push("grid"); },
        folderById: () => null, saveFolder: async () => true,
        cellHolders: () => new Map(), spareCell: () => null, foldersOfView: () => [], cellKey: (c, r) => c + "," + r,
      });
      const ok = await sb.placeTile("p1", 1, 1);
      check(ok === false && log.includes("toast") && log.includes("assign") && log[log.length - 1] === "grid", "a refused " + bad + " is toasted, re-read and redrawn");
    }
    const okLog = [];
    const sb2 = run(place, {
      gridEl: { querySelector: () => null }, activeView: () => ({ id: "v1", members: [], layouts: {} }), optFlag: () => true, viewsContaining: () => [],
      layoutOf: (v) => v.layouts.k || (v.layouts.k = {}), gridKeyOf: () => "k", moveTileDom: () => true, flipRows: (box, change) => change(),
      invoke: async () => ({}), writeState: (write) => write(), errToast: () => okLog.push("toast"), assignSettings: () => okLog.push("assign"), renderGrid: async () => okLog.push("grid"),
      folderById: () => null, saveFolder: async () => true, foldersOfView: () => [],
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

