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
    const toasts = [], labels = [];
    const settings = { ui_texts: { outline: "#ff0000" }, ui_flags: {}, ui_values: {} };
    const sb = run(code, {
      settings, toasts, HEX_RE: /^#[0-9a-fA-F]{6}$/, EXPERT_COLORS: { outline: { def: "#2563eb" }, pen: { def: () => "#00ff00" } },
      groupFlags: () => [], confirmDialog: async (o) => { labels.push(o.confirmLabel); return true; }, t: (k) => k, toast: (m) => toasts.push(m),
      persistUiText: async (key, value) => { if (refuse) { toasts.push("error"); return false; } settings.ui_texts[key] = value; return true; },
      applyFlags: () => {}, applyValues: () => {}, renderViews: () => {}, renderGrid: async () => {}, fitAllTiles: () => {}, renderExpert: () => {},
    });
    return { api: sb.api, settings, toasts, labels };
  };
  const group = { title: "g", colors: ["outline", "pen"] };
  let r = make(false);
  const changed = r.api.changedKeysInGroup(group);
  check(String(changed.colors) === "outline", "a changed colour row counts, an unset one does not");
  await r.api.resetExpertGroup(group, changed, 1);
  check(r.settings.ui_texts.outline === "", "the category reset clears the stored colour, so the default applies");
  check(String(r.toasts) === "expertResetGroupDone", "a clean reset says done");
  check(String(r.labels) === "expertResetGroupBtn", "the confirm button names the category reset, not the whole menu");
  r = make(true);
  await r.api.resetExpertGroup(group, r.api.changedKeysInGroup(group), 1);
  check(String(r.toasts) === "error", "a refused write keeps its error on screen");
});

// The category reset counts on the click, so a change made after the menu was built is reset too,
// and its button shows with the first change.
later(async () => {
  const rows = read("expertMenuRows.js");
  const code = [block("export function isRowChanged("), block("export function changedKeysInGroup("),
    block("export async function resetExpertGroup("), src.match(/const changedTotal = [^;]+;/)[0], block("export function groupResetButton("),
    extractBlock(rows, "export function syncRowReset(").replace(/^export /, "")].join("\n")
    + ";globalThis.api = { groupResetButton, syncRowReset };";
  const settings = { ui_texts: {}, ui_flags: {}, ui_values: {} };
  const questions = [], buttons = [];
  const el = () => {
    const cl = new Set();
    const node = { on: {}, setAttribute() {}, classList: { toggle: (c, on) => (on ? cl.add(c) : cl.delete(c)), has: (c) => cl.has(c) } };
    node.addEventListener = (type, cb) => { node.on[type] = cb; };
    buttons.push(node);
    return node;
  };
  const sb = run(code, {
    settings, HEX_RE: /^#[0-9a-fA-F]{6}$/, EXPERT_COLORS: { outline: { def: "#2563eb" }, pen: { def: "#00ff00" } },
    document: { createElement: el, querySelectorAll: (sel) => (sel === ".expert-group-reset" ? buttons : []) },
    groupFlags: () => [], t: (k) => (k === "expertResetGroupConfirm" ? "{n}" : k), toast: () => {}, putIcon: () => {}, ICON_UNDO: "",
    confirmDialog: async (o) => { questions.push(o.message); return true; },
    persistUiText: async (key, value) => { settings.ui_texts[key] = value; return true; },
    applyFlags: () => {}, applyValues: () => {}, renderViews: () => {}, renderGrid: async () => {}, fitAllTiles: () => {}, renderExpert: () => {},
  });
  const btn = sb.api.groupResetButton({ title: "g", colors: ["outline", "pen"] });
  check(btn.classList.has("hidden"), "nothing changed: the category reset is hidden");
  settings.ui_texts.outline = "#ff0000";
  sb.api.syncRowReset("colors", "outline");
  check(!btn.classList.has("hidden"), "the first change shows the category reset without a rebuild");
  settings.ui_texts.pen = "#123456";
  btn.on.click({ stopPropagation() {} });
  await new Promise((r) => setTimeout(r, 20));
  check(String(questions) === "2", "the question counts both changes, got " + questions);
  check(settings.ui_texts.outline === "" && settings.ui_texts.pen === "", "both changes are reset");
});

// Both full resets drop an own palette, so saved colours move to the default hues with it.
later(async () => {
  const remap = src.includes("async function remapPaletteColors(") ? block("export async function remapPaletteColors(") : "";
  const panel = read("settingsPanel.js");
  const resets = [
    ["expert reset", block("export async function onResetExpert(") + "\nglobalThis.go = onResetExpert;"],
    ["settings reset", extractBlock(panel, "export async function resetSettings(").replace(/^export /, "") + "\nglobalThis.go = resetSettings;"],
  ];
  for (const [name, code] of resets) {
    const calls = [];
    let reset = false;
    const sb = run(remap + "\n" + code, {
      COLORS: ["", "#111111"], PALETTE_LEN: 1, settings: { ui_texts: {}, ui_flags: {}, ui_values: {} }, demoActive: () => false,
      loadPalette: () => { if (reset) sb.COLORS = ["", "#222222"]; }, reloadEverything: async () => { sb.loadPalette(); },
      invoke: async (cmd, args) => { calls.push([cmd, args]); if (cmd.startsWith("reset_")) reset = true; return { ui_values: {}, ui_texts: {}, prompts: [] }; },
      assignPrompts() {}, assignSettings() {}, errToast() {}, refreshColorUI() {}, applyFlags() {}, renderExpert() {}, syncSettingsControls() {},
      renderViews() {}, renderGrid: async () => {}, writeState: (write) => write(), toast() {}, t: (k) => k, $: () => ({}), armButton: () => true, clearTimeout() {}, disarmButton() {},
      maybeBackupBeforeWipe: async () => true, resetSettingsTimer: null,
    });
    await sb.go();
    const remaps = calls.filter((c) => c[0] === "remap_colors");
    check(remaps.length === 1 && JSON.stringify(remaps[0][1].pairs) === JSON.stringify([["#111111", "#222222"]]),
      name + ": one remap from the own hue to the default, got " + JSON.stringify(remaps));
  }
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
    openColorPop: () => {}, putIcon: () => {}, ICON_UNDO: "", withTip: (row) => row, syncRowReset: () => {},
    persistUiText: async (key, value) => { settings.ui_texts[key] = value; return true; },
  });
  sb.go("pen");
  const reset = nodes.find((n) => n.className === "expert-row-reset");
  reset.on.click({ preventDefault() {}, stopPropagation() {} });
  check(settings.ui_texts.pen === "", "the row reset clears the stored colour, got " + settings.ui_texts.pen);
  check(nodes.find((n) => n.className === "color-swatch").style.background === "#00ff00", "the swatch shows the default");
});

// A jump to a setting opens its folded category before the page is drawn.
later(async () => {
  const code = ["export function expertTabIndexOf(", "function saveExpertCollapsed(", "export function expertCollapsedSet(", "export function jumpToExpertSetting("]
    .filter((m) => src.includes(m.replace("export ", ""))).map(block).join("\n") + ";globalThis.go = jumpToExpertSetting;";
  const settings = { ui_texts: { expertCollapsed: '["voiceGroup","otherGroup"]' } };
  const writes = [];
  let drawnWith = "";
  const node = { classList: { remove() {} } };
  const sb = run(code, {
    settings, expertTab: 0, expertQuery: "", expertOnlyChanged: false, expertShownChanged: new Set(), settingsEl: node,
    EXPERT_TABS: [{ groups: [] }, { groups: [{ title: "voiceGroup", dropdowns: ["voiceEngine"] }, { title: "otherGroup" }] }], groupFlags: () => [],
    hideOpenLibrary() {}, $: () => ({}), syncOnlyChangedChip() {}, flashSettingsRow() {}, document: { querySelector: () => null },
    showSettingsPage: () => { drawnWith = settings.ui_texts.expertCollapsed; },
    invoke: async (cmd, a) => { writes.push(a.key + "=" + a.value); },
  });
  sb.go("voiceEngine", "dropdowns");
  check(drawnWith === '["otherGroup"]', "the page is drawn with the target category open, got " + drawnWith);
  check(String(writes) === 'expertCollapsed=["otherGroup"]', "the opened category is stored, got " + writes);
});

// The reset keeps some switches (a clean-up turned off): the page takes over what is stored.
later(async () => {
  const code = block("export async function onResetExpert(") + ";globalThis.go = onResetExpert;";
  const settings = { ui_flags: { cleanupFiles: false, other: true }, ui_values: {}, ui_texts: {} };
  const none = () => {};
  const sb = run(code, {
    settings, demoActive: () => false, COLORS: [""], errToast: none, loadPalette: none, remapPaletteColors: async () => false,
    refreshColorUI: none, applyFlags: none, renderExpert: none, syncSettingsControls: none, renderViews: none, renderGrid: async () => {},
    toast: none, t: (k) => k, invoke: async (cmd) => (cmd === "get_settings" ? { ui_flags: { cleanupFiles: false } } : undefined),
  });
  await sb.go();
  check(JSON.stringify(settings.ui_flags) === '{"cleanupFiles":false}', "the kept switches are shown after a reset, got " + JSON.stringify(settings.ui_flags));
});

// A switch that gates a colour row rebuilds the menu like any other gating switch.
later(async () => {
  const code = extractBlock(read("expertMenuRows.js"), "export function flagRow(").replace(/^export /, "") + ";globalThis.go = flagRow;";
  let renders = 0, input;
  const el = (tag) => {
    const node = { on: {}, dataset: {}, append() {}, setAttribute() {}, addEventListener(type, cb) { node.on[type] = cb; } };
    if (tag === "input") input = node;
    return node;
  };
  const sb = run(code, {
    settings: { ui_flags: {} }, document: { createElement: el }, t: (k) => k, flagLabelKey: String, withTip() {}, shipsOn: () => true, flagState: () => false,
    invoke: async () => {}, applyFlags() {}, syncFlagSwitches() {}, afterFlagWrite: async () => {}, syncRowReset() {}, renderViews() {},
    renderGrid: async () => {}, fitAllTiles() {}, rowResetBtn: () => null, labelControl() {}, TILE_DOM_FLAGS: new Set(), GATING_FLAGS: new Set(), expertOnlyChanged: false,
    EXPERT_COLORS: { recOutlineColor: { gate: "recOutline" } }, renderExpert() {}, foldExpertRows: () => { renders++; },
  });
  for (const [key, want] of [["recOutline", 1], ["compact", 1]]) {
    sb.go(key);
    input.checked = true;
    await input.on.change();
    check(renders === want, key + ": menu updates expected " + want + ", got " + renders);
  }
});

// A second waiting notice stays queued while the window is hidden again.
later(async () => {
  const core = read("core.js");
  const code = ["function showNotices(", "export function noticeToast("]
    .map((m) => extractBlock(core, m).replace(/^export /, "")).join("\n") + ";globalThis.go = noticeToast;";
  const shown = [], timers = [], listeners = new Set();
  const document = { hidden: true, addEventListener: (_, f) => listeners.add(f), removeEventListener: (_, f) => listeners.delete(f) };
  const sb = run(code, { document, hiddenNotices: [], noticeBusy: false, windowUp: true, toast: (m) => shown.push(m), TOAST_NOTICE_MS: 1, setTimeout: (f) => timers.push(f) });
  const flip = (hidden) => { document.hidden = hidden; [...listeners].forEach((f) => f()); };
  sb.go("one");
  sb.go("two");
  flip(false);
  flip(true);
  timers.splice(0).forEach((f) => f());
  check(String(shown) === "one", "no notice runs out unseen, got " + shown);
  flip(false);
  check(String(shown) === "one,two" && !listeners.size, "the second notice shows with the window, got " + shown);
});

// The two start switches remember what was saved, so a later redraw does not bring back the old state.
later(async () => {
  const panel = read("settingsPanel.js");
  const code = panel.slice(panel.indexOf('$("opt-autostart").addEventListener'), panel.indexOf('$("opt-ontop").addEventListener'));
  const nodes = {};
  const $ = (id) => nodes[id] || (nodes[id] = { on: {}, addEventListener(type, cb) { this.on[type] = cb; } });
  const settings = { autostart: false, start_minimized: false };
  let refuse = false;
  run(code, { $, settings, invoke: async () => { if (refuse) throw "denied"; }, errToast() {}, syncStartMinRow() {} });
  for (const [id, key] of [["opt-autostart", "autostart"], ["opt-startmin", "start_minimized"]]) {
    refuse = false;
    await nodes[id].on.change({ target: { checked: true } });
    check(settings[key] === true, key + ": the saved choice is remembered");
    refuse = true;
    await nodes[id].on.change({ target: { checked: false } });
    check(settings[key] === true, key + ": a refused write keeps the stored choice");
  }
});

// A colour code typed into the picker counts when the click beside it closes the popup.
later(async () => {
  const code = read("colorpop.js").replace(/^import .*$/gm, "").replace(/^export /gm, "") + "\n;globalThis.make = createColorPop;";
  const make = () => ({ on: {}, style: {}, value: "", classList: { has: false, add() { this.has = true; }, contains() { return this.has; } },
    addEventListener(type, cb) { this.on[type] = cb; } });
  const parts = {};
  const el = Object.assign(make(), { querySelector: (s) => parts[s] || (parts[s] = make()), contains: () => false });
  let outside;
  const document = { createElement: () => el, body: { appendChild() {} }, activeElement: null, addEventListener: (_, f) => { outside = f; } };
  const sb = run(code, { document, placePopover: () => { el.classList.has = false; }, window: { __TAURI__: { core: { invoke: async () => {} } } } });
  const pop = sb.make();
  const hex = parts[".cp-hex"];
  const click = () => outside({ target: { closest: () => null } });
  for (const [typed, focused, want] of [["#ff0000", true, "#ff0000"], [null, true, ""], ["#ff0000", false, ""], ["#ff00", true, ""]]) {
    const picked = [];
    document.activeElement = null;
    pop.open({ getBoundingClientRect: () => ({}) }, "#00ff00", (c) => picked.push(c));
    if (focused) document.activeElement = hex;
    if (typed) hex.value = typed;
    click();
    check(String(picked) === want, `click beside: ${typed} focused=${focused} picks ${want || "nothing"}, got ${picked}`);
  }
});

// The clear X also follows a value the app sets itself, which fires no input event.
later(async () => {
  const code = extractBlock(read("windowChrome.js"), "export function wireClear(").replace(/^export /, "") + ";globalThis.go = wireClear;";
  let btn;
  const el = () => {
    const cl = new Set();
    return { dataset: {}, setAttribute() {}, appendChild() {}, addEventListener() {},
      classList: { toggle: (c, on) => (on ? cl.add(c) : cl.delete(c)), has: (c) => cl.has(c), contains: () => false } };
  };
  class Field {
    constructor() { Object.assign(this, el(), { tagName: "INPUT", text: "", parentNode: { insertBefore() {} } }); }
    getAttribute() { return "text"; }
    get value() { return this.text; }
    set value(v) { this.text = String(v); }
  }
  const sb = run(code, { document: { createElement: (tag) => (tag === "button" ? (btn = el()) : el()) }, t: (k) => k, CLEAR_SVG: "" });
  const field = new Field();
  sb.go(field);
  field.value = "name";
  check(btn.classList.has("show") && field.value === "name", "a value set in code shows the X");
  field.value = "";
  check(!btn.classList.has("show"), "emptying the field in code hides the X");
});

// Picture placeholders are drawn as icons, so their names are no search text.
later(async () => {
  const code = [read("helpView.js").match(/export const helpNorm = [^\n]+/)[0].replace("export ", ""),
    extractBlock(read("globalSearch.js"), "export function gsHelpHits(").replace("export ", "")].join("\n") + ";globalThis.go = gsHelpHits;";
  const sb = run(code, {
    helpCategories: () => [{ title: "Aufnahme", whatItIs: "Der Knopf {icon:record} startet.", howTo: [], settings: [], section: "s" }],
    helpSectionLabel: String, gsOpenHelp() {},
  });
  check(sb.go("icon").length === 0 && sb.go("record").length === 0, "a placeholder name finds nothing");
  check(sb.go("aufnahme").length === 1 && sb.go("knopf").length === 1, "the visible words still find the article");
});

// A restore the sync folder keeps refusing is said beside the folder.
later(async () => {
  const code = `${block("export function syncStatusText(")};globalThis.go = syncStatusText;`;
  const sb = run(code, { t: (k) => k, syncAgoText: String });
  check(sb.go({ paused: false, restore_stuck: true }) === "syncStatsRestoreStuck", "a refused restore is named");
  check(sb.go({ paused: false, restore_stuck: false }) === "syncStatsLine", "the line is back once the folder took it");
  check(sb.go({ paused: true, reason: "gone", restore_stuck: true }) === "syncStatsPaused", "an unreachable folder is named first");
  check(sb.go(null) === "syncStatsLoading", "no answer yet");
});

// Dragging in the colour popup: the row follows at once, and only the last pick is queued behind
// the save in flight.
later(async () => {
  const code = `${block("export function colorRow(")};globalThis.go = colorRow;`;
  const settings = { ui_texts: {} };
  const calls = [];
  let pick, stored;
  const nodes = [];
  const el = () => {
    const node = { style: {}, dataset: {}, on: {}, append() {}, appendChild() {}, setAttribute() {},
      classList: { toggle() {} } };
    node.addEventListener = (type, cb) => { node.on[type] = cb; };
    nodes.push(node);
    return node;
  };
  const sb = run(code, {
    settings, HEX_RE: /^#[0-9a-fA-F]{6}$/, EXPERT_COLORS: { outline: { label: "o", def: "#2563eb" } },
    document: { createElement: el }, t: (k) => k, putIcon() {}, ICON_UNDO: "", withTip: (row) => row, syncRowReset() {},
    openColorPop: (anchor, current, onPick) => { pick = onPick; },
    persistUiText: async (key, value) => {
      settings.ui_texts[key] = value;
      calls.push(value);
      await new Promise((r) => setTimeout(r, 5));
      stored = value;
      return true;
    },
  });
  sb.go("outline");
  const swatch = nodes.find((n) => n.className === "color-swatch");
  swatch.on.click();
  const hex = (i) => "#0000" + (16 + i).toString(16);
  for (let i = 0; i < 20; i++) pick(hex(i));
  check(swatch.title === hex(19), "the swatch shows the newest pick at once, got " + swatch.title);
  await new Promise((r) => setTimeout(r, 200));
  check(calls.length <= 2, "20 picks send at most 2 saves, got " + calls.length);
  check(stored === hex(19) && settings.ui_texts.outline === hex(19), "the last pick is the stored one, got " + stored);
});

const finished = require("../finish_guard.js")();
Promise.all(pending).then(() => {
  for (const p of problems) console.log("FAIL: " + p);
  finished();
  console.log(problems.length ? `${problems.length} problem(s)` : "OK");
  process.exit(problems.length ? 1 : 0);
});
