// Backup dialog: storage and retention panels, restore and selective restore.
import { $, armButton, DISARM_MS, PASSWORD_MIN_CHARS, disarmButton, EMPTY_VALUE, errText, errToast, flag, gateOpen, invoke, LANG, LOCK_SVG, optFlag, saveState, settings, settingsEl, t, toast, undoToast, val, withTaskbarBusy } from "./core.js";
import { revealPassword, unroll } from "./motion.js";
import { showSettingsPage } from "./expertMenu.js";
import { applyFlags, applyValues } from "./expertMenuRegistry.js";
import { rowResetBtn, syncRowReset, withTip } from "./expertMenuRows.js";
import { countRange, dataHint, keepSection, nextHintId, retRow, retStepper } from "./backupRetention.js";
import { EXPERT_SELECTS, EXPERT_VALUES } from "./expertConfig.js";
import { openCaptureManager } from "./captureUi.js";
import { collapsibleHead, PROMPT_TYPE_LABELS, recordToolUsage } from "./management.js";
import { fmtBytes, fmtUnit } from "./floatShared.js";
import { restoreClipInbox } from "./journal.js";
import { dynLocale } from "./promptVars.js";
import { fmtBackupParts, fmtAge, fmtMonth } from "./timeFmt.js";
import { runExportAll, runExportForOtherPc, runImportAll } from "./settingsPanel.js";
import { attachSelectPicker } from "./selectpop.js";
import { confirmDialog, EYE_SVG } from "./dialog.js";
import { offerVaultRenew, recoverySavedOn, renewVaultKey, saveSecretRecoveryKey } from "./editor.js";
import { wireClearButtons } from "./windowChrome.js";

// ---- Backups & restore ----
// A backup folder name as a readable local date + time ("29.07.2026 18:15" in German,
// and whatever the picked language writes elsewhere).
// One stat card: the value on top, its label below (labelFirst: label on top).
export function statCard(value, label, labelFirst = false) {
  const c = document.createElement("div"); c.className = "stat-card";
  const vv = document.createElement("div"); vv.className = "stat-val"; vv.textContent = value;
  const ll = document.createElement("div"); ll.className = "stat-label"; ll.textContent = label;
  if (labelFirst) { c.classList.add("stat-card-label-first"); c.append(ll, vv); } else c.append(vv, ll);
  return c;
}

export function prettyStamp(name) {
  const dt = parseStamp(name);
  if (dt) return `${dt.toLocaleDateString(LANG)} ${dt.toLocaleTimeString(LANG, { hour: "2-digit", minute: "2-digit" })}`;
  const [d, tm] = String(name).split("_");
  return tm ? `${d} ${tm.replace(/-/g, ":")}` : d;
}
export function parseStamp(name) {
  const [d, tm] = String(name).split("_");
  if (!d) return null;
  // The backend appends "-2", "-3" for a second backup within one second: not part of the time.
  const dt = new Date(`${d}T${(tm || "00-00-00").split("-").slice(0, 3).join(":")}`);
  return isNaN(dt.getTime()) ? null : dt;
}
// Written optimistically; a refused write (read-only data folder) puts the stored value back,
// so the dialog never shows a setting the backend does not use.
export async function saveBackupSetting(kind, key, value) {
  const flag = kind === "flag";
  const field = flag ? "ui_flags" : "ui_values";
  const had = Object.prototype.hasOwnProperty.call(settings[field] || {}, key);
  const previous = (settings[field] || {})[key];
  settings[field] = { ...(settings[field] || {}), [key]: value };
  try {
    await (flag ? invoke("set_ui_flag", { key, enabled: value }) : invoke("set_ui_value", { key, value }));
  } catch (e) {
    const back = { ...settings[field] };
    if (had) back[key] = previous; else delete back[key];
    settings[field] = back;
    errToast(e);
  }
  if (flag) applyFlags(); else applyValues();
}
// Backups are a page of the settings dialog (reached from the main page, left with the back
// arrow): the page carries settings, diagnostics and a restore list and needs the room.
// What is typed into the backup-password field but not saved yet. The panel is
// rebuilt on every setting change, which would otherwise throw the input away
// mid-typing. Cleared on save and when the page is left.
export let backupPwDraft = "";
export function clearBackupPwDraft() { backupPwDraft = ""; }
export function openBackups() {
  settingsEl.classList.remove("hidden");
  const backups = renderBackupPanel($("backup-panel"));
  showSettingsPage("backup", backups);
  // Storage, error log and the restore list sit under one section that starts closed.
  const slot = $("troubleshooting-head-slot");
  troubleshootHead = collapsibleHead(t("troubleshooting"), $("troubleshooting-body"), "troubleshootingOpen", false);
  troubleshootHead.classList.add("backup-split");
  slot.replaceChildren(troubleshootHead);
  // The promise lets a caller (settings search) wait until every section is drawn.
  return Promise.all([
    renderStoragePanel($("storage-panel")),
    renderRetentionPanel($("retention-panel")),
    backups,
  ]);
}
// Opens the troubleshooting section (and remembers it), e.g. to show a backup that was just made.
let troubleshootHead = null;
function revealTroubleshooting() {
  const box = $("troubleshooting-body");
  if (!box || !box.classList.contains("hidden")) return;
  box.classList.remove("hidden");
  troubleshootHead?.classList.add("open");
  saveUiState("troubleshootingOpen", true);
}

// Remembered UI state (which panel sections are expanded, tour seen). Kept in settings.state, so
// it survives a restart and never shows up as an expert toggle. The write failure is swallowed
// on purpose (see saveState).
export const saveUiState = saveState;

// Label key per storage-breakdown row, in the order the backend returns them.
export const STORAGE_ROW_LABELS = {
  database: "storageKeyDatabase",
  attachments: "storageKeyAttachments",
  screenshots: "storageKeyScreenshots",
  recordings: "storageKeyRecordings",
  discarded_recordings: "storageKeyDiscardedRecordings",
  discarded_screenshots: "storageKeyDiscardedScreenshots",
  backups: "storageKeyBackups",
  temp_files: "storageKeyTempFiles",
  edit_states: "storageKeyEditStates",
  crash_log: "storageKeyCrashLog",
};

// The "Speicher" section of the statistics/backups window: how much disk space the app's
// data uses, independent of the usage-statistics switch (storage is not usage tracking,
// so no shared toggle). The backend caches the scan; only the "measure again" button
// forces a fresh walk. A forced walk reads every data, recordings and screenshot folder
// with no cache (seconds on a network share), so only one runs at a time.
let storageWalkBusy = false;
export async function renderStoragePanel(root, force) {
  if (force) {
    if (storageWalkBusy) return;
    storageWalkBusy = true;
  }
  let data;
  try { data = await invoke("storage_breakdown", { force: !!force }); }
  catch (e) { errToast(e); return; }
  finally { if (force) storageWalkBusy = false; }
  root.innerHTML = "";
  const panel = document.createElement("div");
  panel.className = "stats-panel-body";
  const head = collapsibleHead(t("storageTitle"), panel, "storagePanelOpen");
  head.classList.add("backup-split"); // divider from the section above
  root.append(head, panel);
  const body = panel;

  const headRow = document.createElement("div");
  headRow.className = "storage-head-row";
  const totalWrap = document.createElement("div");
  totalWrap.className = "storage-total-wrap";
  const totalEl = document.createElement("span");
  totalEl.className = "storage-total";
  totalEl.textContent = `${t("storageTotal")}: ${fmtBytes(data.total_bytes, LANG)}`;
  const measuredEl = document.createElement("span");
  measuredEl.className = "storage-measured";
  measuredEl.textContent = t("storageMeasured").replace("{when}", () => new Date(data.measured_at * 1000).toLocaleString(LANG));
  totalWrap.append(totalEl, measuredEl);
  const remeasureBtn = document.createElement("button");
  remeasureBtn.type = "button";
  remeasureBtn.id = "storage-remeasure-btn";
  remeasureBtn.className = "ghost-btn";
  remeasureBtn.textContent = t("storageRemeasure");
  remeasureBtn.addEventListener("click", () => {
    if (remeasureBtn.disabled) return;
    remeasureBtn.disabled = true; // the rebuilt panel replaces the button; a failed walk re-enables it
    renderStoragePanel(root, true).finally(() => { remeasureBtn.disabled = false; });
  });
  headRow.append(totalWrap, remeasureBtn);
  body.appendChild(headRow);

  const list = document.createElement("div");
  list.className = "storage-list";
  for (const item of data.items) {
    const row = document.createElement("div");
    row.className = "storage-row";
    row.dataset.key = item.key;
    const name = document.createElement("span");
    name.className = "storage-name";
    name.textContent = t(STORAGE_ROW_LABELS[item.key] || item.key);
    const size = document.createElement("span");
    size.className = "storage-size";
    if (item.denied) {
      size.textContent = t("storageDenied");
    } else {
      size.textContent = item.capped ? `${fmtBytes(item.bytes, LANG)} (${t("storageCapped")})` : fmtBytes(item.bytes, LANG);
    }
    row.append(name, size);
    if (item.path) {
      const openBtn = document.createElement("button");
      openBtn.type = "button";
      openBtn.className = "ghost-btn storage-open-btn";
      openBtn.textContent = t("storageOpenFolder");
      openBtn.addEventListener("click", () => invoke("open_storage_folder", { path: item.path }).catch((e) => errToast(e)));
      row.appendChild(openBtn);
    }
    // The screenshot folder opens in the manager, where files can be looked at and deleted.
    if (item.key === "screenshots") {
      const manageBtn = document.createElement("button");
      manageBtn.type = "button";
      manageBtn.className = "ghost-btn storage-open-btn";
      manageBtn.dataset.captureControl = "";
      manageBtn.textContent = t("manageScreenshotsItem");
      manageBtn.addEventListener("click", () => openCaptureManager("screenshots"));
      row.appendChild(manageBtn);
    }
    // The error log is the one row the user can empty here: it holds nothing the app needs.
    if (item.key === "crash_log" && item.bytes > 0) {
      const clearBtn = document.createElement("button");
      clearBtn.type = "button";
      clearBtn.className = "ghost-btn storage-open-btn";
      clearBtn.textContent = t("storageClearLog");
      clearBtn.addEventListener("click", async () => {
        const ok = await confirmDialog({ title: t("storageClearLogAsk"), message: t("storageClearLogInfo"), confirmLabel: t("storageClearLog"), danger: true });
        if (!ok) return;
        try { await invoke("clear_error_log_file"); } catch (e) { errToast(e); return; }
        renderStoragePanel(root, true);
      });
      row.appendChild(clearBtn);
    }
    list.appendChild(row);
  }
  body.appendChild(list);
}

// How long a throwaway video clip export survives before the background sweep
// removes it; fixed, so its row has a number but no setting behind it.
const VIDEO_CLIP_TTL_MIN = 60;

// One row per kept-data category, in the order the table shows them. Each entry names its own
// value/select key (for the in-place control that edits it) and its own on-demand cleanup
// action; `wording` is its unit: a plain count for copy history/clipboard inbox, days for
// trash/recordings/edit states, hours for discarded recordings, minutes for temporary exports.
export const RETENTION_ROWS = [
  { key: "trash", nameKey: "trashTitle", settingKey: "trashRetentionDays", settingKind: "selects", wording: "days" },
  { key: "copyHistory", nameKey: "retentionCatCopyHistory", settingKey: "historyMax", settingKind: "values", wording: "count" },
  { key: "clipInbox", nameKey: "retentionCatClipInbox", settingKey: "clipInboxMax", settingKind: "values", wording: "count" },
  { key: "recordings", nameKey: "storageKeyRecordings", settingKey: "recordingRetentionDays", settingKind: "selects", wording: "days" },
  { key: "discardedRecordings", nameKey: "storageKeyDiscardedRecordings", settingKey: "recDiscardKeepH", settingKind: "values", wording: "hours", presets: [0, 6, 12, 24, 48, 168, 720] },
  { key: "tempExports", nameKey: "retentionCatTempExports", fixed: VIDEO_CLIP_TTL_MIN, wording: "minutes" },
  { key: "editStates", nameKey: "storageKeyEditStates", settingKey: "editStateKeepDays", settingKind: "values", wording: "days", presets: [0, 7, 14, 30, 90, 365] },
];

export async function retentionCleanupResult(promise, nothingKey) {
  try {
    const [n, bytes] = await promise;
    toast(n > 0 ? t("retentionCleanupDone").replace("{n}", String(n)).replace("{v}", fmtBytes(bytes, LANG)) : t(nothingKey));
  } catch (e) {
    errToast(e);
  }
}

// One backend action per row. The clipboard inbox reuses the full clear of the copy
// history: it is kept at its cap on every insert, so nothing is "expired" to sweep and a
// fake cleanup that removes zero items would be dishonest. Recordings opens the existing
// preview-then-confirm cleanup dialog instead of a silent delete.
export const RETENTION_CLEANUP = {
  trash: () => retentionCleanupResult(invoke("sweep_trash_now"), "recSweepNothing"),
  copyHistory: () => retentionCleanupResult(invoke("trim_copy_history_now"), "recSweepNothing"),
  clipInbox: async (undone) => {
    const items = await invoke("clip_inbox_list").catch((e) => { errToast(e); return null; });
    if (!items) return;
    if (!items.length) { toast(t("recSweepNothing")); return; }
    try { await invoke("clip_inbox_clear"); } catch (e) { errToast(e); return; }
    undoToast(t("clipInboxClearedToast"), async () => { await restoreClipInbox(items); undone?.(); });
  },
  recordings: () => openCaptureManager("recordings"),
  discardedRecordings: () => retentionCleanupResult(invoke("sweep_discarded_recordings_now"), "recSweepNothing"),
  tempExports: () => retentionCleanupResult(invoke("sweep_clip_export_temp_now"), "recSweepNothing"),
  editStates: async () => {
    try {
      const n = await invoke("sweep_edit_states_now");
      toast(n > 0 ? t("retentionCleanupDoneCount").replace("{n}", String(n)) : t("recSweepNothing"));
    } catch (e) { errToast(e); }
  },
};

// The in-place control of a data row: a stepper for a count, a themed list with the unit
// written out for a duration. Null while the row's feature is off (the row then keeps its
// effect line) or when the row has no setting behind it.
function retentionControl(row, hintId, onValue, rerender) {
  const cfg = row.settingKey && (row.settingKind === "selects" ? EXPERT_SELECTS : EXPERT_VALUES)[row.settingKey];
  if (!cfg || !gateOpen(cfg.gate)) return null;
  const label = t(row.nameKey);
  const save = (v) => saveBackupSetting("value", row.settingKey, v);
  if (row.wording === "count") {
    const stepper = retStepper({ key: row.settingKey, ...countRange(cfg), label, hintId, save, onValue, after: rerender });
    const field = stepper.querySelector(".numfield");
    const fill = document.createElement("span");
    fill.className = "ret-fill";
    const unit = document.createElement("span");
    unit.className = "ret-unit";
    unit.textContent = t("retentionUnitEntries");
    field.replaceWith(fill);
    fill.append(field, unit);
    return stepper;
  }
  const sel = document.createElement("select");
  sel.className = "modal-input retention-keep";
  sel.setAttribute("aria-label", label);
  sel.setAttribute("aria-describedby", hintId);
  const cur = val(row.settingKey);
  const presets = [...(cfg.options || row.presets)];
  if (!presets.includes(cur)) { presets.push(cur); presets.sort((a, b) => a - b); }
  const unit = row.wording === "hours" ? "hour" : "day";
  for (const v of presets) {
    const o = document.createElement("option"); o.value = String(v);
    o.textContent = v === 0 ? t("retentionForever") : fmtUnit(v, unit, LANG, 0, "long");
    sel.appendChild(o);
  }
  sel.value = String(cur);
  sel.addEventListener("change", async () => {
    const v = Number(sel.value);
    onValue(v);
    await save(v);
    syncRowReset(row.settingKind, row.settingKey);
  });
  attachSelectPicker(sel);
  const wrap = document.createElement("span");
  wrap.className = "ret-ctl";
  const reset = rowResetBtn(row.settingKind, row.settingKey, rerender);
  if (reset) wrap.append(reset);
  wrap.append(sel);
  return wrap;
}

export async function renderRetentionPanel(root, force) {
  const refocus = holdFocus(root);
  await drawRetentionPanel(root, force);
  refocus();
}

async function drawRetentionPanel(root, force) {
  let data;
  try { data = await invoke("retention_overview", { force: !!force }); }
  catch (e) { errToast(e); return; }
  const byKey = Object.fromEntries(data.items.map((i) => [i.key, i]));
  root.innerHTML = "";
  const panel = document.createElement("div");
  panel.className = "stats-panel-body";
  const head = collapsibleHead(t("retentionSectionTitle"), panel, "retentionPanelOpen");
  head.classList.add("backup-split");
  root.append(head, panel);

  const intro = document.createElement("p");
  intro.className = "ret-intro";
  const introText = document.createElement("span");
  introText.textContent = t("retentionIntro");
  const measuredEl = document.createElement("span");
  measuredEl.className = "storage-measured";
  measuredEl.textContent = t("storageMeasured").replace("{when}", () => new Date(data.measured_at * 1000).toLocaleString(LANG));
  intro.append(introText, measuredEl);

  const table = document.createElement("div");
  table.className = "ret-table";
  const colHead = document.createElement("div");
  colHead.className = "ret-colhead";
  colHead.setAttribute("aria-hidden", "true");
  const colName = document.createElement("span");
  colName.textContent = t("retentionColData");
  const colSide = document.createElement("div");
  colSide.className = "ret-side";
  const colKept = document.createElement("span");
  colKept.className = "ret-cell";
  colKept.textContent = t("retentionColKept");
  colSide.append(colKept);
  colHead.append(colName, colSide);
  table.append(colHead);
  panel.append(intro, table);

  const rerender = () => renderRetentionPanel(root);
  for (const row of RETENTION_ROWS) {
    const item = byKey[row.key] || { count: 0, bytes: 0 };
    const hint = document.createElement("p");
    const hintId = nextHintId();
    hint.textContent = dataHint(row, row.fixed ?? val(row.settingKey));
    const amount = document.createElement("span");
    amount.className = "storage-size ret-meta";
    amount.textContent = amountText(item);

    const side = document.createElement("div");
    side.className = "ret-side";
    const cell = document.createElement("div");
    cell.className = "ret-cell";
    const ctl = retentionControl(row, hintId, (v) => {
      hint.textContent = dataHint(row, v);
      hint.parentElement.parentElement.title = hint.textContent;
    }, rerender);
    if (ctl) cell.append(ctl);
    else cell.textContent = row.fixed ? fmtUnit(row.fixed, "minute", LANG, 0, "long") : t("valOff");
    const cleanBtn = document.createElement("button");
    cleanBtn.type = "button";
    cleanBtn.className = "ghost-btn retention-clean";
    cleanBtn.textContent = t("recSweepNowAction");
    // Nothing stored means nothing to sweep: the button is off and says why. The recordings row
    // stays live because it opens the manager rather than deleting by itself. A re-render
    // after the count changes turns it back on.
    const nothingToClean = item.count === 0 && row.key !== "recordings";
    cleanBtn.disabled = nothingToClean;
    if (nothingToClean) cleanBtn.title = t("recSweepNothing");
    cleanBtn.addEventListener("click", async () => {
      await RETENTION_CLEANUP[row.key](() => renderRetentionPanel(root, true));
      if (row.key !== "recordings") renderRetentionPanel(root, true);
    });
    side.append(cell, cleanBtn);

    const el = retRow({ label: t(row.nameKey), hint, asTip: true, hintId, meta: amount, side, extraClass: "ret-item", settingRow: `retention-${row.key}` });
    if (["recordings", "discardedRecordings", "tempExports", "editStates"].includes(row.key)) el.dataset.captureControl = "";
    table.append(el);
  }
  wireClearButtons(panel); // the number fields get the same clear-X as the ones of the schedule cards
}

// What a category holds right now: how many items and how much room they take.
function amountText({ count, bytes }) {
  if (!count) return t("retentionAmountNone");
  return t(count === 1 ? "retentionAmountOne" : "retentionAmount")
    .replace("{n}", () => count.toLocaleString(LANG))
    .replace("{size}", () => fmtBytes(bytes, LANG));
}

// A path that shortens in the middle: the drive end gives way, the last folder stays readable.
function pathText(path) {
  const out = document.createElement("span"); out.className = "value-out path-mid";
  const cut = path.search(/[\\/][^\\/]*[\\/]?$/);
  const start = document.createElement("span"); start.className = "path-mid-start"; start.textContent = cut > 0 ? path.slice(0, cut) : path;
  const end = document.createElement("span"); end.className = "path-mid-end"; end.textContent = cut > 0 ? path.slice(cut) : "";
  out.append(start, end);
  out.title = path;
  return out;
}

// The snapshot folder: where it is, a button to choose another one, one to go back to the
// built-in one, and a warning while it shares a drive with the data.
async function backupFolderRow(body) {
  const info = await invoke("backup_dir_status").catch(() => null);
  const row = document.createElement("div");
  row.className = "field value-field path-field backup-folder-row";
  row.dataset.settingRow = "backup-folder";
  const label = document.createElement("span"); label.textContent = t("backupFolderLabel");
  const out = pathText(info ? info.path : t("pathDefault"));
  const btns = document.createElement("div"); btns.className = "path-btns";
  const apply = async (dir) => {
    try {
      const res = await invoke("set_backup_dir", { dir });
      if (res && res.moved) toast(t("backupFolderMoved").replace("{n}", () => res.moved));
      if (res && res.left) toast(t("backupFolderLeft").replace("{n}", () => res.left));
    } catch (e) { errToast(e); }
    renderBackupPanel(body);
  };
  const change = document.createElement("button");
  change.type = "button"; change.className = "ghost-btn"; change.textContent = t("pathChange");
  change.addEventListener("click", async () => {
    const dir = await invoke("pick_folder", { purpose: "backups" }).catch(() => null);
    if (dir) await apply(dir);
  });
  btns.appendChild(change);
  if (info && info.custom) {
    const reset = document.createElement("button");
    reset.type = "button"; reset.className = "ghost-btn"; reset.textContent = t("backupFolderUseDefault");
    reset.addEventListener("click", () => apply(""));
    btns.appendChild(reset);
  }
  row.append(label, out, btns);
  if (info && info.sameDrive) {
    const hint = document.createElement("div");
    hint.className = "expert-row-hint backup-folder-hint";
    hint.setAttribute("role", "status");
    hint.textContent = t("backupFolderSameDrive");
    row.appendChild(hint);
  }
  return row;
}

// A redraw replaces the control that caused it: the keyboard goes back to its new copy, found by
// its row and its place in there, unless the user moved on meanwhile.
const FOCUSABLE = "button, input, select";
function holdFocus(root) {
  const el = root.contains(document.activeElement) ? document.activeElement : null;
  const row = el?.closest("[data-setting-row]");
  if (!row) return () => {};
  const at = row === el ? -1 : [...row.querySelectorAll(FOCUSABLE)].indexOf(el);
  return () => {
    if (document.activeElement !== document.body) return;
    const again = root.querySelector(`[data-setting-row="${row.dataset.settingRow}"]`);
    const all = again ? [...again.querySelectorAll(FOCUSABLE)] : [];
    const next = again?.matches(FOCUSABLE) ? again : all[at]?.disabled || !all[at] ? all.find((e) => !e.disabled) : all[at];
    next?.focus({ preventScroll: true });
  };
}

const renderGen = new WeakMap();
// From this many snapshots on, the list is split by month.
const BACKUP_GROUP_FROM = 8;

export async function renderBackupPanel(body) {
  const refocus = holdFocus(body);
  await drawBackupPanel(body);
  refocus();
}

async function drawBackupPanel(body) {
  // Numbered before the first await: a render that started later wins, and an older one that
  // wakes up afterwards must not paint its stale list over it or append to the same body.
  const gen = (renderGen.get(body) || 0) + 1;
  renderGen.set(body, gen);
  const superseded = () => renderGen.get(body) !== gen;
  // Fetch everything BEFORE clearing: emptying first and then awaiting lets the browser paint the
  // empty or half-built state, a visible flash on every re-render.
  let backups, hadPw, folderRow, vault;
  try {
    [backups, hadPw, folderRow, vault] = await Promise.all([
      invoke("list_backups"),
      invoke("has_backup_password").catch(() => false),
      backupFolderRow(body),
      flag("secretPrompts") ? invoke("secret_vault_status").catch(() => null) : null,
    ]);
  }
  catch (e) { if (!superseded()) errToast(e); return; }
  if (superseded()) return;
  body.innerHTML = "";
  const nf = (n) => Number(n).toLocaleString(LANG);
  // Date/time card: label on top, then the day (named for yesterday, today and tomorrow) and the
  // time without seconds below it; the full stamp is the tooltip.
  const dtCard = (l, d) => {
    const c = document.createElement("div"); c.className = "stat-card stat-card-label-first";
    const vv = document.createElement("div"); vv.className = "stat-val stat-dt";
    if (d) {
      const parts = fmtBackupParts(d, dynLocale());
      const dd = document.createElement("div"); dd.className = "dt-date"; dd.textContent = parts.date;
      const tt = document.createElement("div"); tt.className = "dt-time"; tt.textContent = parts.time;
      vv.append(dd, tt);
      c.title = d.toLocaleString(dynLocale()); // the exact stamp, seconds included
    } else { vv.textContent = EMPTY_VALUE; }
    const ll = document.createElement("div"); ll.className = "stat-label"; ll.textContent = l;
    c.append(ll, vv); return c;
  };
  const collapseHead = collapsibleHead;

  const fmtInterval = (h) => (h < 24 ? fmtUnit(h, "hour", LANG, 0, "long") : fmtUnit(h / 24, "day", LANG, 1, "long")); // ≥24h shown in days

  const switchRow = (labelText, on, onChange, tipKey) => {
    const l = document.createElement("label"); l.className = "field switch-field";
    const s = document.createElement("span"); s.textContent = labelText;
    const i = document.createElement("input"); i.type = "checkbox"; i.className = "switch"; i.checked = on;
    i.addEventListener("change", () => onChange(i.checked));
    l.append(s, i);
    return tipKey ? withTip(l, tipKey) : l;
  };

  // Category cards: an overview with the actions, then schedule and how many to keep side by
  // side, then the password, then the stored backups.
  const card = (titleText, extraClass) => {
    const c = document.createElement("section"); c.className = "backup-card" + (extraClass ? " " + extraClass : "");
    const h = document.createElement("h3"); h.className = "backup-card-title"; h.textContent = titleText;
    c.appendChild(h);
    return c;
  };
  const newest = backups.length ? parseStamp(backups[0].name) : null;
  const oldest = backups.length ? parseStamp(backups[backups.length - 1].name) : null;
  const total = backups.reduce((s, b) => s + b.size, 0);

  // ---- Overview: where things stand at a glance, then the four actions in one row ----
  const overview = card(t("backupSecOverview"), "backup-overview");
  const cards = document.createElement("div"); cards.className = "stat-cards backup-overview-cards";
  cards.append(
    dtCard(t("backupNewest"), newest),
    // An overdue backup runs on the next check (every few minutes), so never show a past date.
    dtCard(t("backupNext"), newest && flag("autoBackup") ? new Date(Math.max(Date.now(), newest.getTime() + val("backupIntervalH") * 3600000)) : null),
    statCard(nf(backups.length), t("backupCount"), true),
    statCard(fmtBytes(total, LANG), t("backupTotalSize"), true),
  );
  overview.appendChild(cards);
  const actions = document.createElement("div"); actions.className = "backup-actions";
  overview.appendChild(actions);
  overview.appendChild(folderRow);
  body.appendChild(overview);

  // The library is sealed with the Windows account, so a reinstall or another PC can only read
  // an exported backup: say so here, next to the button that makes one with a password.
  const bindCard = card(t("backupSecBinding"), "backup-bind-card backup-bind-line");
  const bindInfo = document.createElement("p"); bindInfo.className = "modal-hint"; bindInfo.textContent = t("backupBindInfo");
  const otherPcBtn = document.createElement("button");
  otherPcBtn.type = "button"; otherPcBtn.id = "backup-for-other-pc"; otherPcBtn.className = "ghost-btn";
  otherPcBtn.dataset.settingRow = "backup-for-other-pc";
  otherPcBtn.textContent = t("backupForOtherPc");
  otherPcBtn.title = t("backupBindTip");
  otherPcBtn.addEventListener("click", async () => { await runExportForOtherPc(); renderBackupPanel(body); });
  bindCard.append(bindInfo, otherPcBtn);
  body.appendChild(bindCard);

  // A vault of confidential prompts has no reset: the recovery file is the only way back in
  // after a forgotten password, so it can be saved again from here at any time.
  if (vault && vault.configured) {
    const recCard = card(t("backupSecRecovery"), "backup-bind-card backup-bind-line");
    const recInfo = document.createElement("p"); recInfo.className = "modal-hint"; recInfo.textContent = t("backupRecoveryInfo");
    const recBtn = document.createElement("button");
    recBtn.type = "button"; recBtn.id = "backup-recovery-save"; recBtn.className = "ghost-btn";
    recBtn.dataset.settingRow = "backup-recovery-save";
    recBtn.textContent = t("secretRecoverySave");
    recBtn.title = t("backupRecoveryTip");
    recBtn.addEventListener("click", async () => {
      const pw = await saveSecretRecoveryKey();
      if (pw) {
        // A replaced file leaves the vault key as it was: the renewal is offered next to it, with
        // the password just given. The first file of a vault has nothing to renew.
        if (vault.recovery) await offerVaultRenew(pw);
        renderBackupPanel(body);
      }
    });
    const recDate = document.createElement("p"); recDate.className = "modal-hint"; recDate.id = "backup-recovery-date";
    recDate.textContent = recoverySavedOn(vault.recovery_at) || (vault.recovery ? "" : t("backupRecoveryNone"));
    // The key itself stays as it is when the file or the password changes; this replaces it.
    const renewInfo = document.createElement("p"); renewInfo.className = "modal-hint"; renewInfo.id = "backup-renew-info";
    renewInfo.textContent = t("backupRenewInfo");
    const renewBtn = document.createElement("button");
    renewBtn.type = "button"; renewBtn.id = "backup-vault-renew"; renewBtn.className = "ghost-btn";
    renewBtn.dataset.settingRow = "backup-vault-renew";
    renewBtn.textContent = t("backupRenewBtn");
    renewBtn.title = t("backupRenewTip");
    renewBtn.addEventListener("click", async () => {
      if (await renewVaultKey()) renderBackupPanel(body);
    });
    recCard.append(recInfo, recBtn, recDate, renewInfo, renewBtn);
    body.appendChild(recCard);
  }

  const set =document.createElement("div"); set.className = "backup-settings backup-card-grid";
  const left = card(t("backupSecSchedule"), "backup-schedule");
  const right = card(t("backupSecKeep"), "backup-keep");
  // The schedule and the password share the left column, the retention rules take the right one.
  const leftCol = document.createElement("div"); leftCol.className = "backup-col";
  leftCol.append(left);
  set.append(leftCol, right);

  const nowBtn = document.createElement("button"); nowBtn.type = "button"; nowBtn.className = "primary-btn backup-now-btn"; nowBtn.textContent = t("backupNow"); nowBtn.title = t("backupNowTip");
  nowBtn.addEventListener("click", async () => {
    // A second click while the first backup is still being written would start another one.
    nowBtn.disabled = true;
    try {
      await withTaskbarBusy("backup", () => invoke("create_backup", { keep: Math.round(val("backupKeep")) }));
      recordToolUsage("backup_create");
      toast(t("backupDone"));
    } catch (e) { errToast(e); } finally { nowBtn.disabled = false; }
    await saveUiState("backupListOpen", true); // reveal the fresh backup right away
    revealTroubleshooting();
    renderBackupPanel(body);
  });
  actions.appendChild(nowBtn);
  const openFolderBtn = document.createElement("button");
  openFolderBtn.type = "button";
  openFolderBtn.className = "ghost-btn";
  openFolderBtn.textContent = t("backupOpenFolder");
  openFolderBtn.addEventListener("click", () => invoke("open_backups_folder").catch((e) => errToast(e)));
  actions.appendChild(openFolderBtn);
  const saveFileBtn = document.createElement("button");
  saveFileBtn.type = "button";
  saveFileBtn.id = "backup-save-file";
  saveFileBtn.className = "ghost-btn";
  saveFileBtn.dataset.settingRow = "backup-save-file";
  saveFileBtn.textContent = t("backupSave");
  saveFileBtn.title = t("backupSaveTip");
  saveFileBtn.addEventListener("click", () => runExportAll());
  actions.appendChild(saveFileBtn);
  const importFileBtn = document.createElement("button");
  importFileBtn.type = "button";
  importFileBtn.id = "backup-import-file";
  importFileBtn.className = "ghost-btn";
  importFileBtn.dataset.settingRow = "backup-import-file";
  importFileBtn.textContent = t("backupImport");
  importFileBtn.addEventListener("click", async () => { await runImportAll(); renderBackupPanel(body); });
  actions.appendChild(importFileBtn);
  const autoBackupRow = switchRow(t("flagAutoBackup"), flag("autoBackup"), async (on) => {
    await saveBackupSetting("flag", "autoBackup", on);
    renderBackupPanel(body);
  });
  autoBackupRow.dataset.settingRow = "backup-auto";
  left.appendChild(autoBackupRow);
  // The interval only means something while automatic backups run.
  if (flag("autoBackup")) {
    const iv = document.createElement("label"); iv.className = "field backup-set-row backup-interval-row";
    iv.dataset.settingRow = "backup-interval";
    const ivl = document.createElement("span"); ivl.textContent = t("valBackupInterval");
    const ivs = document.createElement("select"); ivs.className = "modal-input backup-interval";
    for (const h of [6, 12, 24, 48, 168]) { const o = document.createElement("option"); o.value = String(h); o.textContent = fmtInterval(h); ivs.appendChild(o); }
    ivs.value = String(val("backupIntervalH"));
    ivs.addEventListener("change", async () => { await saveBackupSetting("value", "backupIntervalH", Number(ivs.value)); renderBackupPanel(body); });
    attachSelectPicker(ivs); // themed popup instead of the native OS dropdown
    const ivRight = document.createElement("span"); ivRight.className = "numrow-right";
    const ivReset = rowResetBtn("selects", "backupIntervalH", () => renderBackupPanel(body));
    if (ivReset) ivRight.append(ivReset);
    ivRight.append(ivs);
    iv.append(ivl, ivRight); left.appendChild(iv);
  }

  // Right column: how many backups stay. The newest N are always kept; the per-period switch
  // adds the newest backup of each of the last days, weeks, months and years on top.
  const gfsRow = switchRow(t("flagBackupGfs"), optFlag("backupGfs"), async (on) => {
    await saveBackupSetting("flag", "backupGfs", on);
    renderBackupPanel(body);
  });
  gfsRow.dataset.settingRow = "backup-gfs";
  right.append(...keepSection({ gfsRow, save: saveBackupSetting, rerender: () => renderBackupPanel(body) }));
  // Optional backup password. Without one, backups use a fixed key and restore on any
  // PC; with one they need exactly this password. The stored password is never sent
  // back to the UI: the eye only reveals what was just typed in this session.
  const pwRow = document.createElement("div"); pwRow.className = "field backup-pw-row";
  pwRow.dataset.settingRow = "backup-password";
  // Dots as the PLACEHOLDER, never as a value: they show that a password exists
  // without putting anything revealable (or accidentally saveable) in the field.
  const PW_DOTS = "••••••••";
  const pwLabel = document.createElement("span"); pwLabel.textContent = t("backupPasswordLabel");
  const pwWrap = document.createElement("div"); pwWrap.className = "backup-pw-wrap";
  const pwIn = document.createElement("input");
  pwIn.type = "password"; pwIn.className = "modal-input"; pwIn.maxLength = 128;
  pwIn.autocomplete = "new-password";
  let hasPw = hadPw; // placeholder + the remove button follow this (syncPwButtons)
  pwIn.value = backupPwDraft; // survives the re-render a setting change triggers
  pwIn.addEventListener("input", () => { backupPwDraft = pwIn.value; });
  // The repeat field is never kept as a draft: a re-render asks for it again.
  const pwWrap2 = document.createElement("div"); pwWrap2.className = "backup-pw-wrap";
  const pwIn2 = document.createElement("input");
  pwIn2.type = "password"; pwIn2.className = "modal-input"; pwIn2.maxLength = 128;
  pwIn2.autocomplete = "new-password";
  pwIn2.placeholder = t("pwConfirmPh");
  pwWrap2.appendChild(pwIn2);
  const eye = document.createElement("button");
  eye.type = "button"; eye.className = "icon-btn backup-pw-eye";
  eye.title = t("showPassword");
  eye.setAttribute("aria-label", t("showPassword"));
  eye.innerHTML = EYE_SVG;
  // Reveals what is typed right now. A stored password is never loaded back into
  // the field, so there is nothing secret to leak here.
  eye.addEventListener("click", () => {
    const show = pwIn.type === "password";
    revealPassword([pwIn, pwIn2], show);
    eye.title = t(show ? "hidePassword" : "showPassword");
    eye.setAttribute("aria-label", t(show ? "hidePassword" : "showPassword"));
  });
  // Saving happens ONLY through this button: leaving the field must never change
  // the password by accident.
  const save = document.createElement("button");
  save.type = "button";
  save.className = "ghost-btn backup-pw-save";
  save.textContent = t("save");
  // Removing is its own button below: an empty field here saves nothing, so the
  // password can never be dropped by an absent-minded click on Save.
  const remove = document.createElement("button");
  const syncPwButtons = () => {
    pwIn.placeholder = hasPw ? PW_DOTS : t("backupPasswordPh");
    remove.classList.toggle("hidden", !hasPw);
  };
  save.addEventListener("click", async () => {
    const pw = pwIn.value;
    if (!pw) { toast(t("backupPasswordEmpty")); return; }
    if ([...pw].length < PASSWORD_MIN_CHARS) { toast(t("errPasswordTooShort")); return; }
    if (pw !== pwIn2.value) { toast(t("errPasswordMismatch")); return; }
    try {
      await invoke("set_backup_password", { password: pw, confirm: pwIn2.value });
      toast(t("backupPasswordWarn"));
      hasPw = true;
      backupPwDraft = "";
      pwIn.value = "";
      pwIn2.value = "";
      pwIn.type = "password";
      pwIn2.type = "password";
      syncPwButtons();
    } catch (e) { errToast(e); }
  });
  remove.type = "button";
  remove.className = "ghost-btn danger-btn backup-pw-remove";
  remove.textContent = t("backupPasswordRemove");
  remove.addEventListener("click", async () => {
    const ok = await confirmDialog({
      title: t("backupPasswordRemove"),
      message: t("backupPasswordClearConfirm"),
      confirmLabel: t("backupPasswordRemove"),
      icon: LOCK_SVG,
    });
    if (!ok) return;
    try {
      await invoke("set_backup_password", { password: "", confirm: "" });
      toast(t("backupPasswordCleared"));
      hasPw = false;
      backupPwDraft = "";
      pwIn.value = "";
      pwIn2.value = "";
      pwIn.type = "password";
      pwIn2.type = "password";
      syncPwButtons();
    } catch (e) { errToast(e); }
  });
  syncPwButtons();
  pwWrap.append(pwIn, eye);
  // The fields are stacked at the width of the column, the two buttons share a row below them.
  const pwControls = document.createElement("div"); pwControls.className = "backup-pw-controls";
  const pwBtns = document.createElement("div"); pwBtns.className = "backup-pw-btns";
  pwBtns.append(save, remove);
  pwControls.append(pwWrap, pwWrap2, pwBtns);
  pwRow.append(pwControls);
  const pwCard = card(pwLabel.textContent, "backup-pw-card");
  pwCard.appendChild(pwRow);
  leftCol.appendChild(pwCard);
  // The consequence of forgetting it is spelled out where it is set, not only in a toast
  // that is easy to miss.
  const pwWarn = document.createElement("p");
  pwWarn.className = "modal-hint backup-pw-hint";
  pwWarn.textContent = `${t("backupPasswordForgetWarn")} ${t("backupPasswordMinHint")}`;
  pwCard.appendChild(pwWarn);
  body.appendChild(set);

  // The remaining figures as one quiet line above the list.
  const sizes = backups.map((b) => b.size);
  const details = document.createElement("div"); details.className = "backup-details";
  if (backups.length) {
    const parts = [
      [t("backupOldest"), oldest ? prettyStamp(backups[backups.length - 1].name) : EMPTY_VALUE],
      [t("backupSpan"), newest && oldest ? fmtUnit(Math.max(0, Math.round((newest - oldest) / 86400000)), "day", LANG, 0, "long") : EMPTY_VALUE],
      [t("backupLargest"), fmtBytes(Math.max(...sizes), LANG)],
      [t("backupSmallest"), fmtBytes(Math.min(...sizes), LANG)],
    ];
    for (const [k, v] of parts) {
      const item = document.createElement("span"); item.className = "backup-detail";
      const kk = document.createElement("span"); kk.className = "backup-detail-key"; kk.textContent = k;
      const vv = document.createElement("span"); vv.className = "backup-detail-val"; vv.textContent = v;
      item.append(kk, vv);
      details.appendChild(item);
    }
  }

  // ---- List (opened right after a manual backup, otherwise last known state) ----
  const list = document.createElement("div"); list.className = "backups-list";
  const listHead = collapseHead(`${t("backupList")} (${backups.length})`, list, "backupListOpen");
  listHead.classList.add("backup-split");
  if (details.childElementCount) list.appendChild(details);
  if (!backups.length) {
    // Nothing to list yet: say what shows up here and offer the one action that fills it.
    const empty = document.createElement("div"); empty.className = "backup-empty";
    const emptyTitle = document.createElement("strong"); emptyTitle.textContent = t("backupsEmpty");
    const emptyHint = document.createElement("p"); emptyHint.className = "modal-hint"; emptyHint.textContent = t("backupsEmptyHint");
    const emptyBtn = document.createElement("button");
    emptyBtn.type = "button"; emptyBtn.className = "primary-btn"; emptyBtn.textContent = t("backupNow");
    emptyBtn.addEventListener("click", () => nowBtn.click());
    empty.append(emptyTitle, emptyHint, emptyBtn);
    list.appendChild(empty);
  } else {
    // A long list gets a heading per month; a short one stays a plain list.
    const monthKey = (d) => `${d.getFullYear()}-${d.getMonth()}`;
    const stamps = backups.map((b) => parseStamp(b.name));
    const grouped = backups.length > BACKUP_GROUP_FROM && stamps.every(Boolean);
    const perMonth = new Map();
    if (grouped) for (const d of stamps) perMonth.set(monthKey(d), (perMonth.get(monthKey(d)) || 0) + 1);
    let shownMonth = "";
    for (const [idx, b] of backups.entries()) {
      const when = stamps[idx];
      if (grouped && monthKey(when) !== shownMonth) {
        shownMonth = monthKey(when);
        const gh = document.createElement("div"); gh.className = "backup-group-head";
        gh.setAttribute("role", "heading"); gh.setAttribute("aria-level", "4");
        const gl = document.createElement("span"); gl.textContent = fmtMonth(when, dynLocale());
        const gc = document.createElement("span"); gc.className = "backup-group-count"; gc.textContent = nf(perMonth.get(shownMonth));
        gh.append(gl, gc);
        list.appendChild(gh);
      }
      const row = document.createElement("div"); row.className = "backup-row";
      // Date and time on top, how long ago below; the exact stamp (seconds included) is the tooltip.
      const name = document.createElement("span"); name.className = "backup-name";
      if (when) {
        const parts = fmtBackupParts(when, dynLocale());
        const main = document.createElement("span"); main.className = "backup-when"; main.textContent = `${parts.date} ${parts.time}`;
        const age = document.createElement("span"); age.className = "backup-age"; age.textContent = fmtAge(when, dynLocale());
        name.title = when.toLocaleString(dynLocale());
        name.append(main);
        if (idx === 0) {
          const badge = document.createElement("span"); badge.className = "backup-badge"; badge.textContent = t("backupNewest");
          name.append(badge);
        }
        name.append(age);
      } else { name.textContent = prettyStamp(b.name); }
      // What is actually in that snapshot: read from the snapshot itself, not guessed.
      const count = document.createElement("span"); count.className = "backup-count";
      count.textContent = b.prompts === null || b.prompts === undefined ? EMPTY_VALUE
        : b.prompts === 1 ? t("tagUsedOne") : t("tagUsedMany").replace("{n}", () => nf(b.prompts));
      count.title = t("backupPrompts");
      // Names are read from the snapshot (DPAPI-sealed like the live library; a local
      // snapshot is never password-protected, only the manual export-to-file is), so
      // nothing needs asking. An empty list means an older backup made before names were
      // stored.
      let namesBox = null;
      if (b.items && b.items.length) {
        namesBox = document.createElement("ul");
        namesBox.className = "backup-names-list hidden";
        for (const item of b.items) {
          const li = document.createElement("li"); li.className = "backup-name-row";
          const nm = document.createElement("span"); nm.className = "backup-name-row-name"; nm.textContent = item.name;
          const kind = document.createElement("span");
          kind.className = "backup-name-row-kind";
          kind.textContent = t(PROMPT_TYPE_LABELS[item.kind] || item.kind);
          const chars = document.createElement("span");
          chars.className = "backup-name-row-chars";
          chars.textContent = item.chars ? nf(item.chars) : EMPTY_VALUE;
          li.append(nm, kind, chars);
          namesBox.appendChild(li);
        }
        count.classList.add("backup-count-toggle");
        count.setAttribute("role", "button");
        count.tabIndex = 0;
        count.title = t("backupNamesToggle");
        count.setAttribute("aria-expanded", "false");
        const toggle = () => {
          const open = namesBox.classList.contains("hidden");
          unroll(namesBox, open);
          count.setAttribute("aria-expanded", String(open));
        };
        count.addEventListener("click", toggle);
        count.addEventListener("keydown", (e) => {
          if (e.key === "Enter" || e.key === " ") { e.preventDefault(); toggle(); }
        });
      }
      const size = document.createElement("span"); size.className = "backup-size"; size.textContent = fmtBytes(b.size, LANG);
      // Opens the read rail restoring uses (stage, validate, read), but never writes the
      // result anywhere (see backup_contents).
      const contentBox = document.createElement("div");
      contentBox.className = "backup-content hidden";
      let contentLoaded = false;
      const viewContent = document.createElement("button");
      viewContent.type = "button"; viewContent.className = "ghost-btn"; viewContent.textContent = t("backupViewContent");
      viewContent.addEventListener("click", async () => {
        const opening = contentBox.classList.toggle("hidden") === false;
        if (opening && !contentLoaded) {
          contentLoaded = true; // set before the await: a double click must not start a second load
          contentLoaded = await renderBackupContent(contentBox, b.name) !== false; // a failed load retries on the next open
        }
      });
      const restore = document.createElement("button"); restore.type = "button"; restore.className = "ghost-btn"; restore.textContent = t("backupRestore");
      restore.addEventListener("click", () => restoreBackup(b.name));
      const del = document.createElement("button"); del.type = "button"; del.className = "ghost-btn danger-btn"; del.textContent = t("delete");
      del.addEventListener("click", async () => {
        if (!armButton(del, t("deleteConfirmArmed"))) { setTimeout(() => disarmButton(del, t("delete")), DISARM_MS); return; }
        await invoke("delete_backup", { name: b.name }).catch((e) => errToast(e));
        await saveUiState("backupListOpen", true); // stay in the list after delete
        revealTroubleshooting();
        renderBackupPanel(body);
      });
      const acts = document.createElement("div"); acts.className = "backup-row-acts";
      acts.append(viewContent, restore, del);
      row.append(name, count, size, acts);
      list.appendChild(row);
      if (namesBox) list.appendChild(namesBox);
      list.appendChild(contentBox);
    }
  }
  $("backup-list-host").replaceChildren(listHead, list);
  wireClearButtons(body); // clear-X on the number fields
}
// One restore at a time: it takes a safety snapshot and copies the store (seconds), and a
// second one in parallel would rotate the chosen snapshot away and relaunch twice. A cancel
// or an error clears the flag so the user can retry.
let restoreBusy = false;
// `vaultOther` (the content viewer already knows it) says the snapshot holds a different vault
// than this PC has now; undefined = ask.
export async function restoreBackup(name, vaultOther) {
  if (restoreBusy) return;
  restoreBusy = true;
  try {
    if (vaultOther === undefined) {
      vaultOther = await invoke("backup_contents", { name }).then((d) => !!(d && d.vault_other)).catch(() => false);
    }
    // Both checked (the default) = full "all" restore; only one checked = selective merge;
    // the dialog refuses zero checked.
    const ok = await confirmDialog({
      title: t("backupRestore"),
      message: vaultOther ? `${t("backupRestoreConfirm")} ${t("backupRestoreVaultOther")}` : t("backupRestoreConfirm"),
      confirmLabel: t("backupRestore"),
      checkboxes: [
        { key: "data", label: t("backupRestoreData"), checked: true },
        { key: "settings", label: t("backupRestoreSettings"), checked: true },
      ],
    });
    if (!ok) return;
    const dataOn = $("confirm-cb-data").checked;
    const settingsOn = $("confirm-cb-settings").checked;
    if (!dataOn && !settingsOn) return; // nothing chosen: never fall through to a settings restore
    const scope = dataOn && settingsOn ? "all" : dataOn ? "data" : "settings";
    // No extra backup here: the restore itself takes a safety snapshot first, and
    // one more made with the same keep count would rotate the chosen snapshot away.
    try { await withTaskbarBusy("restore", () => invoke("restore_backup", { name, keep: Math.round(val("backupKeep")), scope })); }
    catch (e) { errToast(e); } // on success the app relaunches
  } finally { restoreBusy = false; }
}

// What a single snapshot holds: header counts, then every entry with name, date, size and
// kind, searchable and sortable. Restoring from here goes through restoreBackup() above.
// Resolves true once the content is shown, false when the load failed (the box then holds the error).
export async function renderBackupContent(box, name) {
  box.innerHTML = "";
  let data;
  try { data = await invoke("backup_contents", { name }); }
  catch (e) { box.textContent = errText(e); return false; } // load failed
  const nf = (n) => Number(n).toLocaleString(LANG);
  const cards = document.createElement("div"); cards.className = "stat-cards backup-content-cards";
  cards.append(
    statCard(nf(data.entries), t("backupContentEntries")),
    statCard(nf(data.views), t("backupContentViews")),
    statCard(nf(data.tags), t("backupContentTags")),
    statCard(data.last_change ? new Date(data.last_change * 1000).toLocaleDateString(LANG) : EMPTY_VALUE, t("backupContentLastChange")),
    statCard(data.program_version || EMPTY_VALUE, t("backupContentVersion")),
    statCard(data.encrypted ? t("backupContentEncryptedYes") : t("backupContentEncryptedNo"), t("backupContentEncrypted")),
  );
  box.appendChild(cards);

  const toolbar = document.createElement("div"); toolbar.className = "backup-content-toolbar";
  const search = document.createElement("input");
  search.type = "text"; search.className = "modal-input backup-content-search";
  search.placeholder = t("backupContentSearch");
  const restoreBtn = document.createElement("button");
  restoreBtn.type = "button"; restoreBtn.className = "ghost-btn"; restoreBtn.textContent = t("backupRestore");
  restoreBtn.addEventListener("click", () => restoreBackup(name, !!data.vault_other));
  toolbar.append(search, restoreBtn);
  box.appendChild(toolbar);

  const table = document.createElement("div"); table.className = "backup-content-table";
  const head = document.createElement("div"); head.className = "backup-content-row backup-content-head";
  const cols = [
    ["name", t("backupContentColName")],
    ["date", t("backupContentColDate")],
    ["chars", t("backupContentColSize")],
    ["kind", t("backupContentColKind")],
  ];
  let sortKey = "name";
  let sortDir = 1;
  const headBtns = {};
  for (const [key, label] of cols) {
    const cell = document.createElement("button");
    cell.type = "button"; cell.className = `backup-content-col-btn backup-content-cell-${key}`;
    cell.textContent = label;
    cell.addEventListener("click", () => {
      if (sortKey === key) sortDir = -sortDir; else { sortKey = key; sortDir = 1; }
      renderRows();
    });
    headBtns[key] = cell;
    head.appendChild(cell);
  }
  table.appendChild(head);
  const rowsBox = document.createElement("div"); rowsBox.className = "backup-content-rows";
  table.appendChild(rowsBox);
  const emptyHint = document.createElement("div"); emptyHint.className = "hint backup-content-empty hidden";
  emptyHint.textContent = t("backupContentNoMatch");
  table.appendChild(emptyHint);
  box.appendChild(table);

  function renderRows() {
    for (const [key, cell] of Object.entries(headBtns)) {
      cell.classList.toggle("sorted", key === sortKey);
      cell.classList.toggle("sorted-desc", key === sortKey && sortDir === -1);
    }
    const q = search.value.trim().toLowerCase();
    const items = data.items
      .filter((it) => !q || it.name.toLowerCase().includes(q))
      .slice()
      .sort((a, b) => {
        if (sortKey === "name" || sortKey === "kind") {
          const av = (a[sortKey] || "").toLowerCase();
          const bv = (b[sortKey] || "").toLowerCase();
          if (av < bv) return -1 * sortDir;
          if (av > bv) return 1 * sortDir;
          return 0;
        }
        // A never-edited entry has no date and always sorts to the very end, in either
        // direction.
        const av = a[sortKey];
        const bv = b[sortKey];
        if (av == null && bv == null) return 0;
        if (av == null) return 1;
        if (bv == null) return -1;
        if (av < bv) return -1 * sortDir;
        if (av > bv) return 1 * sortDir;
        return 0;
      });
    rowsBox.innerHTML = "";
    emptyHint.classList.toggle("hidden", items.length > 0);
    for (const it of items) {
      const row = document.createElement("div"); row.className = "backup-content-row";
      const nm = document.createElement("span"); nm.className = "backup-content-cell-name"; nm.textContent = it.name;
      const dt = document.createElement("span"); dt.className = "backup-content-cell-date";
      dt.textContent = it.date ? new Date(it.date * 1000).toLocaleDateString(LANG) : EMPTY_VALUE;
      const sz = document.createElement("span"); sz.className = "backup-content-cell-chars"; sz.textContent = it.chars ? nf(it.chars) : EMPTY_VALUE;
      const kd = document.createElement("span"); kd.className = "backup-content-cell-kind"; kd.textContent = t(PROMPT_TYPE_LABELS[it.kind] || it.kind);
      row.append(nm, dt, sz, kd);
      rowsBox.appendChild(row);
    }
  }
  search.addEventListener("input", renderRows);
  renderRows();
  return true; // content shown
}
