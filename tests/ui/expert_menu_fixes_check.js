// The expert menu keeps itself true (real source of ui/expertMenu*.js and ui/management.js in a
// node vm): a reset from another window moves the row underneath, no card is drawn empty, a row
// built hidden is no search hit, folder numbers and the default sync folder are asked again, a
// refused choice shows the stored one, tooltip rows go with the tooltips and an imported palette
// takes the saved colours along.
// Run:  node tests/ui/expert_menu_fixes_check.js      Exit: 0 = clean, 1 = problems.
const fs = require("fs");
const path = require("path");
const vm = require("vm");

const read = (rel) => fs.readFileSync(path.join(__dirname, "..", "..", "ui", rel), "utf8").replace(/\r\n/g, "\n");
const bare = (src) => src.replace(/^import .*$/gm, "").replace(/^export /gm, "");
const problems = [];
const check = (ok, msg) => { if (!ok) problems.push(msg); };
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

// From the marker to the brace that closes the block it opens.
function block(src, marker) {
  const start = src.indexOf(marker);
  if (start === -1) throw new Error(`source text changed, not found: ${marker}`);
  let depth = 0;
  for (let i = src.indexOf("{", start + marker.length - 1); i < src.length; i++) {
    if (src[i] === "{") depth++;
    else if (src[i] === "}" && --depth === 0) return src.slice(start, i + 1);
  }
  throw new Error(`unbalanced braces after: ${marker}`);
}

function el(tag) {
  const classes = new Set();
  const e = {
    tag, children: [], dataset: {}, style: {}, textContent: "", value: "", checked: false, on: {}, classes,
    classList: {
      add: (c) => classes.add(c), remove: (c) => classes.delete(c), contains: (c) => classes.has(c),
      toggle: (c, on) => ((on ?? !classes.has(c)) ? classes.add(c) : classes.delete(c)),
    },
    set className(v) { classes.clear(); String(v).split(" ").filter(Boolean).forEach((c) => classes.add(c)); },
    get className() { return [...classes].join(" "); },
    setAttribute() {}, focus() {}, closest: () => null,
    addEventListener(type, fn) { e.on[type] = fn; },
    appendChild(c) { e.children.push(c); return c; },
    append(...cs) { e.children.push(...cs); },
    all() { return e.children.flatMap((c) => [c, ...c.all()]); },
  };
  return e;
}

// ui/expertMenuRows.js with everything around it stubbed.
function rows({ flags = {}, texts = {}, values = {}, invoke, onlyChanged = false, query = "" } = {}) {
  const page = el("div");
  const log = { renders: 0 };
  const settings = { ui_flags: { ...flags }, ui_texts: { ...texts }, ui_values: { ...values } };
  const sandbox = {
    console, settings, expertOnlyChanged: onlyChanged, expertQuery: query, LANG: "en",
    document: {
      createElement: el,
      querySelector: () => null,
      querySelectorAll: (sel) => {
        const m = /\[data-setting-row="(\w+)"\] > input\.switch/.exec(sel);
        return m ? page.all().filter((c) => c.dataset.settingRow === m[1]).map((r) => r.children.find((c) => c.tag === "input")) : [];
      },
      dispatchEvent() {},
    },
    CustomEvent: class {},
    invoke: invoke || (async () => null),
    flagState: (k) => settings.ui_flags[k] ?? true, shipsOn: () => true,
    txt: (k) => settings.ui_texts[k] || "", t: (k) => k, val: () => 0,
    isRowChanged: (kind, k) => kind === "flags" && settings.ui_flags[k] === false,
    flagLabelKey: (k) => k, EXPERT_TIP_SET: new Set(), EXPERT_VALUES: {}, EXPERT_DROPDOWNS: {}, EXPERT_PATHS: {},
    EXPERT_SELECTS: { keepDays: { label: "keep", def: 7, options: [1, 7, 30], unit: "d" } },
    GRID_DOM_VALUES: new Set(), TILE_DOM_FLAGS: new Set(), GATING_FLAGS: new Set(), EXPERT_COLORS: {},
    SELECT_CUSTOM_MIN: 1, SELECT_CUSTOM_MAX: 999, ICON_UNDO: "", TIME_UNITS: {},
    tellShadowedHotkeys() {}, putIcon() {}, errToast() {}, failToast() {}, applyFlags() {}, applyValues() {}, renderViews() {}, fitAllTiles() {},
    renderGrid: async () => {}, attachSelectPicker() {}, unrollBox: (row, fn) => fn(), formatStub: null,
    fmtUnit: (v) => String(v), fmtUnitName: () => "d", sizeUnit: () => "MB",
    renderExpert: () => { log.renders++; },
  };
  vm.createContext(sandbox);
  vm.runInContext(bare(read("expertMenuRows.js")) + "\nglobalThis.api = { flagRow, selectRow,\n  rowBlocked: typeof rowBlocked === \"function\" ? rowBlocked : () => false, rowIdle: typeof rowIdle === \"function\" ? rowIdle : () => false };", sandbox);
  return { ...sandbox.api, page, settings, log };
}

async function resetFromAnotherWindow() {
  const w = rows({ flags: { whisperGpu: false } });
  const under = w.flagRow("whisperGpu");
  let redrawn = 0;
  const over = w.flagRow("whisperGpu", () => { redrawn++; });
  w.page.append(under, over);
  const input = (row) => row.children.find((c) => c.tag === "input");
  check(input(under).checked === false, "reset: the switched-off row starts checked");
  over.children.find((c) => c.classes.has("expert-row-reset")).on.click({ preventDefault() {}, stopPropagation() {} });
  await sleep(10);
  check(redrawn === 1, "reset: the other window did not redraw itself");
  check(input(under).checked === true, "reset: the expert row underneath keeps the old switch position");
}

async function refusedChoice() {
  let reject;
  const w = rows({ onlyChanged: true, values: { keepDays: 7 }, invoke: () => new Promise((_, no) => { reject = no; }) });
  const row = w.selectRow("keepDays");
  const sel = row.children.find((c) => c.tag === "select");
  sel.value = "30";
  sel.on.change();
  check(w.log.renders === 0, "refused: the page is drawn again before the write answered");
  reject(new Error("refused"));
  await sleep(10);
  check(sel.value === "7", `refused: the list shows ${sel.value}, stored is 7`);
  check(w.log.renders === 1, "refused: the narrowed page is not drawn again after the answer");
}

function cards(tab, { gates = {}, texts = {}, flags = {}, query = "" } = {}) {
  const w = rows({ texts, flags });
  const stack = el("div");
  const sandbox = {
    document: { createElement: el }, stack,
    expertOnlyChanged: false, expertShownChanged: new Set(), expertCollapsedSet: () => new Set(),
    gateOpen: (g) => !g || gates[g] !== false, i18nHit: () => false,
    settingHit: (k, label, q) => k.toLowerCase().includes(q), flagLabelKey: (k) => k,
    EXPERT_LABEL_KEYS: new Proxy({}, { get: () => (k) => k }),
    EXPERT_DEFS: tab.defs || {}, EXPERT_COLORS: {}, FLAG_GATES: {}, EXPERT_NOTICES: tab.notices || {},
    groupFlags: (g) => (g.flags || []).map((f) => (typeof f === "string" ? { key: f } : f)),
    keepChangedRow: () => true, isRowChanged: () => false, t: (k) => k, toggleExpertGroup() {},
    groupResetButton: () => el("button"), noticeRow: () => el("div"), noticeActionRow: () => null,
    emitExpertRows() {}, paletteRow: () => el("div"), colorRow: () => el("div"), actionRow: () => el("div"),
    flagRow: () => el("div"), valueRow: () => el("div"), selectRow: () => el("div"), dropdownRow: () => el("div"), pathRow: () => el("div"),
    rowBlocked: w.rowBlocked, rowIdle: w.rowIdle,
  };
  vm.createContext(sandbox);
  vm.runInContext(block(read("expertMenu.js"), "function fillExpertCards(stack, tabs, q) {"), sandbox);
  sandbox.fillExpertCards(stack, [tab], query);
  return stack.children.map((c) => c.dataset.group);
}

function emptyCards() {
  const tab = {
    groups: [
      { title: "editor", values: ["snipDelayMs"] },
      { title: "note", notices: ["n"] },
    ],
    defs: { values: { snipDelayMs: { gate: "screenshot" } } },
    notices: { n: { when: () => true } },
  };
  check(cards(tab, { gates: { screenshot: false } }).join() === "note", "empty: a card with a heading and nothing else is drawn");
  check(cards(tab).join() === "editor,note", "empty: a card with a row or a notice is gone");

  const quality = { groups: [{ title: "shot", values: ["snipSaveQuality"], dropdowns: ["voiceMic"] }] };
  check(cards(quality, { query: "quality" }).length === 0, "idle: the hidden JPEG quality row counts as a search hit");
  check(cards(quality, { query: "quality", texts: { screenshotFormat: "jpeg" } }).length === 1, "idle: the JPEG quality row is no hit with JPEG chosen");
  check(cards(quality, { query: "voicemic" }).length === 0, "idle: the hidden microphone row counts as a search hit");
  check(cards(quality, { query: "voicemic", texts: { voiceEngine: "whisper" } }).length === 1, "idle: the microphone row is no hit with the local engine");

  const tips = { groups: [{ title: "tips", flags: ["notesInTooltip"], values: ["notesTipLen"] }] };
  check(cards(tips).length === 1, "tooltip: the note rows are gone with tooltips on");
  check(cards(tips, { flags: { tooltipsEnabled: false } }).length === 0, "tooltip: the note rows stay with tooltips off");
}

// The recording folder's numbers belong to one visit of the page.
async function folderNumbers() {
  const live = read("expertMenuLive.js");
  const asked = [];
  const sandbox = { invoke: async (cmd, args) => { asked.push(args.dir); return [asked.length, 1]; }, renderExpert() {}, errText: String };
  vm.createContext(sandbox);
  const state = live.slice(live.indexOf("export let videoFolderInfo = null;"), live.indexOf("// Switching the Markdown-sync folder."));
  vm.runInContext(bare(state).replace(/\blet /g, "var "), sandbox);
  const view = () => { if ("D:/v" !== sandbox.videoFolderInfoDir) sandbox.refreshVideoFolderInfo("D:/v"); };
  Object.assign(sandbox, {
    $: () => el("div"), settingsEl: el("div"), t: (k) => k, SETTINGS_PAGE_TITLE: {}, clearBackupPwDraft() {},
    expertShownChanged: new Set(), keepSearchHeight() {}, assignSyncStatusAsked() {}, drawExpert: view,
    voiceInfoReady: false, mainPageTop: 0,
  });
  vm.runInContext(block(read("expertMenu.js"), "function drawSettingsPage(name, was, scroller) {"), sandbox);
  sandbox.drawSettingsPage("expert", "main", null);
  await sleep(5);
  view();
  check(asked.length === 1, "folder: a redraw of the open page asks again");
  sandbox.drawSettingsPage("main", "expert", null);
  sandbox.drawSettingsPage("expert", "main", null);
  await sleep(5);
  check(asked.length === 2 && sandbox.videoFolderInfo.count === 2, "folder: reopening the page keeps the old count and size");
}

async function syncFolderAfterMove() {
  const src = read("expertMenuRegistry.js");
  const entry = block(src, "  dataDir: {");
  const shown = [];
  let dir = "C:/old";
  const sandbox = {
    dataDirMoving: false, currentDataDir: "C:/old", defaultSyncDir: "C:/old/sync",
    invoke: async (cmd) => {
      if (cmd === "pick_folder") return "D:/new";
      if (cmd === "set_data_dir") { dir = "D:/new"; return "C:/old"; }
      if (cmd === "current_data_dir") return dir;
      if (cmd === "default_sync_dir") return `${dir}/sync`;
      return false;
    },
    confirmSyncFolderChoice: async () => true, assignCurrentDataDir() {}, reloadEverything: async () => {},
    errToast() {}, refreshDataDirLock() {},
  };
  sandbox.assignDefaultSyncDir = (v) => { sandbox.defaultSyncDir = v; };
  sandbox.renderExpert = () => shown.push(sandbox.defaultSyncDir);
  vm.createContext(sandbox);
  vm.runInContext(`var paths = {${entry}};`, sandbox);
  await sandbox.paths.dataDir.change();
  check(shown[0] === "D:/new/sync", `sync folder: the row is drawn with ${shown[0]} after the data folder moved`);
}

async function importedPalette() {
  const COLORS = ["", "#111111", "#222222"];
  const remapped = [];
  const sandbox = {
    COLORS, EXPERT_ACTIONS: {}, t: (k) => k, toast() {}, errToast(e) { problems.push(`palette: ${e}`); }, failToast() {},
    writeState: (write) => write(), confirmDialog: async () => true,
    invoke: async (cmd) => (cmd === "pick_settings_import_file" ? "s.json" : cmd === "preview_settings_import" ? [1, 1, 0] : cmd === "get_state" ? {} : null),
    loadPalette: () => { COLORS[2] = "#333333"; },
    remapPaletteColors: async (old) => { remapped.push(old.filter((h, i) => h !== COLORS[i + 1]).join()); },
    assignPrompts() {}, assignSettings() {}, applyFlags() {}, applyValues() {}, refreshColorUI() {},
    syncSettingsControls() {}, renderExpert() {}, renderViews() {}, renderGrid() {},
  };
  vm.createContext(sandbox);
  vm.runInContext(block(read("management.js"), 'EXPERT_ACTIONS["settings-import"] = async () => {'), sandbox);
  await sandbox.EXPERT_ACTIONS["settings-import"]();
  check(remapped.join("|") === "#222222", "palette: saved colours do not follow an imported palette");
}

(async () => {
  for (const test of [resetFromAnotherWindow, refusedChoice, emptyCards, folderNumbers, syncFolderAfterMove, importedPalette]) {
    try { await test(); } catch (e) { problems.push(`${test.name}: ${e.message}`); }
  }
  for (const p of problems) console.log("FAIL: " + p);
  if (!problems.length) console.log("expert_menu_fixes_check: ok");
  process.exit(problems.length ? 1 : 0);
})();
