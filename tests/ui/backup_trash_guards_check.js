// Backup, storage, statistics and trash in-flight guards (real extracted source of ui/backups.js
// and ui/management.js in node vms): a backup restore ignores a second start while one runs and
// can be retried after a failure, a failed content load is retried on the next open, a forced
// storage walk is not started twice, a stale usage_stats answer never paints over a newer one,
// and a trash restore or purge ignores a second click.
// Run:  node tests/ui/backup_trash_guards_check.js      Exit: 0 = clean, 1 = problems.
const fs = require("fs");
const path = require("path");
const vm = require("vm");

const read = (rel) => fs.readFileSync(path.join(__dirname, "..", "..", "ui", rel), "utf8").replace(/\r\n/g, "\n");
const backupsSrc = read("backups.js");
const mgmtSrc = read("management.js");
const coreSrc = read("core.js");

// The text from `marker` to the end of the brace block that follows its parameter list.
function extractBlock(src, marker) {
  const start = src.indexOf(marker);
  if (start === -1) throw new Error(`could not find (source text changed?): ${marker}`);
  const braceStart = src.indexOf("{", src.indexOf(")", start));
  let depth = 0;
  for (let i = braceStart; i < src.length; i++) {
    if (src[i] === "{") depth++;
    else if (src[i] === "}" && --depth === 0) return src.slice(start, i + 1);
  }
  throw new Error(`unbalanced braces after: ${marker}`);
}
const stripExport = (s) => s.replace(/^export /, "");
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

const problems = [];
const check = (ok, msg) => { if (!ok) problems.push(msg); };

// Run `prefix` (module-level lets the function reads) plus the extracted function in a sandbox
// and hand back the function.
function load(src, marker, name, sandbox, prefix) {
  vm.createContext(sandbox);
  vm.runInContext([prefix, stripExport(extractBlock(src, marker)), `this.__fn = ${name};`].join("\n"), sandbox);
  return sandbox.__fn;
}

// ---- restoreBackup: one restore at a time, retry after an error
async function checkRestoreOnce() {
  let calls = 0;
  const sandbox = {
    t: (k) => k, val: () => 5, errToast() {},
    confirmDialog: async () => true,
    $: () => ({ checked: true }),
    withTaskbarBusy: (_, f) => f(),
    invoke: async (cmd) => {
      if (cmd !== "restore_backup") return { vault_other: false };
      calls++;
      await sleep(50);
      if (calls === 1) throw new Error("restore failed");
    },
  };
  const restoreBackup = load(backupsSrc, "export async function restoreBackup(", "restoreBackup", sandbox, "let restoreBusy = false;");
  const a = restoreBackup("snap");
  const b = restoreBackup("snap");
  await Promise.all([a, b]);
  check(calls === 1, `two overlapping restores start one restore_backup (got ${calls})`);
  await restoreBackup("snap");
  check(calls === 2, `a restore after a failed one goes through again (got ${calls})`);
}

// ---- restoreBackup: the pressed button is busy while the snapshot's content is checked
async function checkRestoreButtonBusy() {
  let answer;
  const asked = [];
  const state = { busy: false };
  const button = {
    disabled: false,
    classList: { toggle: (_, on) => { state.busy = on; } },
    setAttribute() {}, focus() {},
  };
  const sandbox = {
    t: (k) => k, val: () => 5, errToast() {},
    confirmDialog: async () => { asked.push([button.disabled, state.busy]); return false; },
    invoke: () => new Promise((r) => { answer = r; }),
  };
  const restoreBackup = load(backupsSrc, "export async function restoreBackup(", "restoreBackup", sandbox, "let restoreBusy = false;");
  const run = restoreBackup("snap", undefined, 0, button);
  check(button.disabled && state.busy, "the pressed Restore button is disabled and busy while the content is checked");
  answer({ vault_other: false });
  await run;
  check(asked.length === 1 && !asked[0][0] && !asked[0][1], "the button is free again when the question opens");
}

// ---- backup overview: the first automatic backup is due at once
function checkNextWithoutBackup() {
  const body = extractBlock(backupsSrc, "async function drawBackupPanel(");
  const at = body.indexOf('dtCard(t("backupNext"),');
  const expr = body.slice(body.indexOf(",", at) + 1, body.indexOf("statCard(nf(", at)).trim().replace(/\),$/, "");
  const next = (on, backups) => {
    const sb = { flag: () => on, newest: null, backups, val: () => 24 };
    vm.createContext(sb);
    return vm.runInContext(expr, sb);
  };
  check(!!next(true, []), "automatic backup on and no backup yet: the next one has a date");
  check(next(false, []) === null, "automatic backup off: no next date");
  check(next(true, [{ name: "renamed" }]) === null, "only undated copies: no next date");
}

// ---- renderBackupContent: a failed load reports false so the next open retries
async function checkContentRetry() {
  let calls = 0;
  const el = () => ({
    children: [], textContent: "", value: "", innerHTML: "", className: "", dataset: {},
    classList: { toggle() {}, add() {}, remove() {}, contains: () => false },
    append() {}, appendChild() {}, addEventListener() {}, setAttribute() {},
  });
  const sandbox = {
    t: (k) => k, errText: (e) => String(e), LANG: "en", EMPTY_VALUE: "-", PROMPT_TYPE_LABELS: {},
    statCard: () => el(), restoreBackup() {},
    document: { createElement: el },
    invoke: async () => {
      calls++;
      if (calls === 1) throw new Error("locked");
      return { entries: 0, views: 0, tags: 0, last_change: 0, program_version: "", encrypted: false, items: [] };
    },
  };
  const render = load(backupsSrc, "export async function renderBackupContent(", "renderBackupContent", sandbox, "");
  const first = await render(el(), "snap");
  const second = await render(el(), "snap");
  check(first === false, `a failed content load returns false (got ${first})`);
  check(second === true, `a successful content load returns true (got ${second})`);
}

// ---- renderStoragePanel: one forced walk at a time
async function checkStorageWalkOnce() {
  let forced = 0;
  const SENTINEL = new Error("painting reached");
  const root = { set innerHTML(_) { throw SENTINEL; } };
  const sandbox = {
    errToast() {},
    invoke: async (cmd, args) => {
      if (cmd === "storage_breakdown" && args.force) forced++;
      await sleep(50);
      return {};
    },
  };
  const render = load(backupsSrc, "export async function renderStoragePanel(", "renderStoragePanel", sandbox, "let storageWalkBusy = false;");
  const swallow = (p) => p.catch((e) => { if (e !== SENTINEL) throw e; });
  await Promise.all([swallow(render(root, true)), swallow(render(root, true))]);
  check(forced === 1, `two overlapping forced storage walks start one (got ${forced})`);
  await swallow(render(root, true));
  check(forced === 2, `a forced walk after the first finished goes through (got ${forced})`);
}

// ---- renderStatsPanel: a stale answer never paints
async function checkStatsStale() {
  let n = 0;
  let lastAnswer = null;
  const painted = [];
  const SENTINEL = new Error("painting reached");
  const body = { set innerHTML(_) { painted.push(lastAnswer); throw SENTINEL; } };
  const sandbox = {
    optFlag: () => true, statsPeriodKey: () => "30", val: () => 10, STATS_PERIODS: [["30", 30]], errToast() {},
    invoke: async () => {
      const mine = ++n;
      const [marker, ms] = mine === 1 ? ["old", 80] : ["new", 10];
      await sleep(ms);
      lastAnswer = marker;
      return { marker };
    },
  };
  const render = load(mgmtSrc, "export async function renderStatsPanel(", "renderStatsPanel", sandbox, "let statsGen = 0;");
  const swallow = (p) => p.catch((e) => { if (e !== SENTINEL) throw e; });
  const a = swallow(render(body));
  const b = swallow(render(body));
  await sleep(120);
  await Promise.all([a, b]);
  check(JSON.stringify(painted) === JSON.stringify(["new"]), `only the newest usage_stats answer paints (painted ${JSON.stringify(painted)})`);
}

// ---- restoreTrashItem and purgeTrashItem: a second click on the same row is ignored
async function checkTrashOnce() {
  let restores = 0;
  const sandbox = {
    t: (k) => k, errToast() {}, writeState: (write) => write(), adoptRestored() {}, renderTrashList() {}, renderViews() {},
    renderGrid: async () => {}, renderLibrary() {}, libraryEl: { classList: { contains: () => true } },
    invoke: async () => { restores++; await sleep(30); return { prompt: { id: "p1" }, settings: {} }; },
  };
  const restore = load(mgmtSrc, "export async function restoreTrashItem(", "restoreTrashItem", sandbox, "let trashList = []; const trashRestoring = new Set();");
  await Promise.all([restore("p1"), restore("p1")]);
  check(restores === 1, `two overlapping trash restores send one restore_prompt (got ${restores})`);
  await restore("p1");
  check(restores === 2, `a restore after the first settled goes through (got ${restores})`);

  let dialogs = 0, purges = 0;
  const sb2 = {
    t: (k) => k, errToast() {}, renderTrashList() {},
    confirmDialog: async () => { dialogs++; await sleep(20); return true; },
    invoke: async () => { purges++; await sleep(30); return []; },
  };
  const purge = load(mgmtSrc, "export async function purgeTrashItem(", "purgeTrashItem", sb2, "let trashList = []; const trashPurging = new Set();");
  await Promise.all([purge("p1", "n"), purge("p1", "n")]);
  check(dialogs === 1 && purges === 1, `two overlapping trash purges open one dialog and send one purge_prompt (dialogs ${dialogs}, purges ${purges})`);
}

// ---- the answer of restore_prompt is one prompt and the settings, patched into the list
function checkRestoreAnswer() {
  const sandbox = {};
  vm.createContext(sandbox);
  vm.runInContext([
    'let prompts = [{ id: "a" }, { id: "b" }, { id: "c" }]; let settings = { old: true };',
    stripExport(extractBlock(coreSrc, "export function adoptRestored(")),
    "this.__adopt = adoptRestored; this.__state = () => ({ ids: prompts.map((p) => p.id), settings });",
  ].join("\n"), sandbox);
  sandbox.__adopt({ prompt: { id: "d" }, settings: { fresh: 1 } });
  let st = sandbox.__state();
  check(st.ids.join() === "a,b,c,d" && st.settings.fresh === 1, `a restored prompt joins the end of the list and the settings are replaced (got ${st.ids.join()})`);
  sandbox.__adopt({ prompt: { id: "b" }, settings: { fresh: 2 } });
  st = sandbox.__state();
  check(st.ids.join() === "a,c,d,b", `a prompt that is already listed moves to the end instead of appearing twice (got ${st.ids.join()})`);
}

// ---- two overlapping panel renders: the newer one is numbered before it awaits anything, and an
// older one that wakes up afterwards stops instead of painting a stale list over it
function checkRenderOrder() {
  const body = extractBlock(backupsSrc, "async function drawBackupPanel(");
  const gen = body.indexOf("renderGen.set(body");
  const wait = body.indexOf("await Promise.all");
  check(gen !== -1 && wait !== -1 && gen < wait, "renderBackupPanel numbers its render before the first await");
  const after = body.slice(wait);
  check(/superseded\(\)/.test(after.slice(0, after.indexOf("body.innerHTML"))), "renderBackupPanel checks superseded() right after the list loads, before it clears the body");
  const drawn = after.slice(after.indexOf("body.innerHTML"), after.indexOf("vault.configured"));
  check(drawn.length > 0 && !/await (backupFolderRow|invoke)\(/.test(drawn), "renderBackupPanel fetches nothing between clearing the body and drawing its cards");
}

const finished = require("../finish_guard.js")();
async function main() {
  checkRestoreAnswer();
  checkRenderOrder();
  await checkRestoreOnce();
  await checkRestoreButtonBusy();
  checkNextWithoutBackup();
  await checkContentRetry();
  await checkStorageWalkOnce();
  await checkStatsStale();
  await checkTrashOnce();
  finished();
  if (problems.length) {
    console.error("backup_trash_guards_check: FAILED\n  " + problems.join("\n  "));
    process.exit(1);
  }
  console.log("backup_trash_guards_check: ok");
}
main().catch((e) => { console.error(e); process.exit(1); });
