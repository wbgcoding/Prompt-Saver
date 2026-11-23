// Statistics, duplicate finder, compare view, trash, error log.
import { $, assignLibraryTab, assignPrompts, assignSettings, EMPTY_VALUE, errToast, EXPERT_ACTIONS, flag, hideToast, invoke, LANG, libraryEl, optFlag, prompts, rememberOpener, settings, t, toast, txt, undoToast, val } from "./core.js";
import { EXPERT_VALUES } from "./expertConfig.js";
import { applyFlags, applyValues, jumpToExpertSetting, renderExpert, rowResetBtn } from "./expertMenu.js";
import { loadPalette, refreshColorUI } from "./theme.js";
import { attachSelectPicker } from "./selectpop.js";
import { runStatsExport, syncSettingsControls } from "./settingsPanel.js";
import { lastEdited, libLabel, libQuery, presetLibQuery, refreshImageHits, renderLibrary, restoreBatchDelete } from "./library.js";
import { renderGrid, renderViews } from "./views.js";
import { confirmDialog } from "./dialog.js";
import { copyTextChecked, fmtBytes, varPreview } from "./floatShared.js";
import { saveBackupSetting, saveUiState, statCard } from "./backups.js";
import { editPrompt, ensureSecretVaultUnlocked, renderDiffInto, splitDiffSides } from "./editor.js";
import { ocrErrToast } from "./dictation.js";

// ---- Usage statistics dashboard (opened from the expert menu) ----
export function statSection(text) {
  const h = document.createElement("div");
  h.className = "stat-section";
  h.textContent = text;
  return h;
}
// Collapsible section head (chevron) shared by the backup and statistics panels: it
// folds `contentEl` away and remembers the state under `stateKey`.
export function collapsibleHead(labelText, contentEl, stateKey) {
  const open = optFlag(stateKey);
  const h = document.createElement("button");
  h.type = "button";
  h.className = "stat-section backup-list-head" + (open ? " open" : "");
  const s = document.createElement("span");
  s.textContent = labelText;
  h.appendChild(s);
  h.insertAdjacentHTML("beforeend", '<svg class="collapse-chevron" viewBox="0 0 24 24" width="16" height="16" aria-hidden="true"><path fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" d="M6 9l6 6 6-6"/></svg>');
  contentEl.classList.toggle("hidden", !open);
  h.addEventListener("click", () => {
    const o = !contentEl.classList.toggle("hidden");
    h.classList.toggle("open", o);
    saveUiState(stateKey, o);
  });
  return h;
}
// Label + bounded number field. Clearing the field means "back to the default", committed
// on blur so an empty field mid-typing is left alone. `after` redraws the caller's panel
// once a reset restores the default.
export function numRow(labelKey, key, min, max, onSet, extraClass, after) {
  const l = document.createElement("label");
  l.className = "field backup-set-row" + (extraClass ? " " + extraClass : "");
  const s = document.createElement("span"); s.textContent = t(labelKey);
  const i = document.createElement("input");
  i.type = "number"; i.min = min; i.max = max; i.className = "modal-input"; i.value = String(val(key));
  const def = EXPERT_VALUES[key]?.def ?? min;
  const commit = async (raw) => {
    // Only an empty or non-numeric entry falls back to the default: a typed 0 is valid (a
    // GFS retention tier min 0 = "none").
    const n = Number(raw);
    const v = raw === "" || !Number.isFinite(n) ? def : Math.max(min, Math.min(max, n));
    i.value = String(v);
    // The clear-X wipes the field programmatically, so only an `input` event
    // brings it back once the default has been written into the field again.
    i.dispatchEvent(new Event("input", { bubbles: true }));
    await onSet(v);
  };
  i.addEventListener("change", () => commit(i.value.trim()));
  i.addEventListener("blur", () => { if (i.value.trim() === "") commit(""); });
  const right = document.createElement("span"); right.className = "numrow-right";
  const resetBtn = rowResetBtn("values", key, after);
  if (resetBtn) right.append(resetBtn);
  right.append(i);
  l.append(s, right);
  return l;
}

// Shared with the backup list's per-prompt type chip: one classifier's worth of i18n
// keys.
export const PROMPT_TYPE_LABELS = { text: "statTypeText", image: "filterImage", video: "filterVideo", pdf: "filterPdf", file: "filterFile" };

// Fire-and-forget: a missed count is not worth interrupting or even toasting
// over, and the backend itself already counts nothing while statistics are
// off, so there is no client-side gate to duplicate here.
export function recordToolUsage(tool) {
  invoke("record_tool_usage", { tool }).catch(() => {});
}

// The usage statistics dialog: the export row, eight figures, the most used prompts by name
// and the never used ones. The full numbers stay in the export.
const STATS_TOP_CHOICES = [5, 10, 20];
// The period choice (ui text `statsPeriod`) and the day count the backend takes for it.
const STATS_PERIODS = [["7", 7, "statsPeriod7"], ["30", 30, "statsPeriod30"], ["365", 365, "statsPeriod365"], ["all", 0, "statsPeriodAll"]];
export function statsPeriodKey() {
  const k = settings.ui_texts?.statsPeriod;
  return STATS_PERIODS.some((p) => p[0] === k) ? k : "30";
}
// Counts renders so a slow usage_stats answer (all time over a big history) that arrives
// after a newer one (a shorter period clicked afterwards) is dropped instead of painted last.
let statsGen = 0;
export async function renderStatsPanel(body) {
  const gen = ++statsGen;
  const on = optFlag("usageStats");
  const periodKey = statsPeriodKey();
  // Fetch BEFORE clearing, or the panel paints empty during the await and flashes on
  // every re-render.
  let s = null;
  if (on) {
    try { s = await invoke("usage_stats", {
      topN: Math.round(val("statsTopN")),
      periodDays: STATS_PERIODS.find((p) => p[0] === periodKey)[1],
    }); }
    catch (e) { if (gen !== statsGen) return; errToast(e); return; }
    if (gen !== statsGen) return;
  }
  body.innerHTML = "";
  // Re-render the container the caller handed in, not the inner panel, so a toggle
  // replaces the content instead of nesting one panel deeper each time.
  const root = body;
  const panel = document.createElement("div");
  panel.className = "stats-panel-body";
  root.appendChild(panel);
  body = panel;
  if (!on) {
    // Off: one hint and a jump to the switch, which lives in the expert menu only.
    const hint = document.createElement("div");
    hint.className = "hint";
    hint.textContent = t("statsOffHint");
    const openBtn = document.createElement("button");
    openBtn.type = "button";
    openBtn.id = "stats-off-open";
    openBtn.className = "ghost-btn";
    openBtn.textContent = t("statsOffOpen");
    openBtn.addEventListener("click", () => { closeStats(); jumpToExpertSetting("usageStats", "flags"); });
    body.append(hint, openBtn);
    return;
  }
  // Period: the pill row of the expert menu; the choice is kept and the panel is drawn again.
  const periodRow = document.createElement("div");
  periodRow.className = "stats-period-row";
  periodRow.setAttribute("role", "group");
  periodRow.setAttribute("aria-label", t("statsPeriodLabel"));
  const periodLabel = document.createElement("span");
  periodLabel.className = "stats-period-label";
  periodLabel.textContent = t("statsPeriodLabel");
  periodRow.appendChild(periodLabel);
  for (const [key, , labelKey] of STATS_PERIODS) {
    const chip = document.createElement("button");
    chip.type = "button";
    chip.className = "expert-chip" + (key === periodKey ? " active" : "");
    chip.dataset.period = key;
    chip.setAttribute("aria-pressed", key === periodKey ? "true" : "false");
    chip.textContent = t(labelKey);
    chip.addEventListener("click", () => {
      if (key === periodKey) return;
      settings.ui_texts = { ...(settings.ui_texts || {}), statsPeriod: key };
      invoke("set_ui_text", { key: "statsPeriod", value: key }).catch((err) => errToast(err));
      renderStatsPanel(root);
    });
    periodRow.appendChild(chip);
  }
  body.appendChild(periodRow);
  // Counted per day only since the first stored day: say so when that is inside the period.
  if (s.data_since != null && (s.period_start == null || s.data_since > s.period_start)) {
    const since = document.createElement("div");
    since.className = "hint stats-period-since";
    since.textContent = t("statsPeriodSince").replace("{date}", () => new Date(s.data_since * 1000).toLocaleDateString(LANG, { timeZone: "UTC" }));
    body.appendChild(since);
  }
  const exportRow = document.createElement("div");
  exportRow.className = "export-row stats-export-row";
  const exportSelect = document.createElement("select");
  exportSelect.id = "stats-export-format";
  exportSelect.className = "batch-view-select";
  exportSelect.setAttribute("aria-label", t("exportFormatLabel"));
  for (const fmt of ["csv", "txt", "json"]) {
    const opt = document.createElement("option");
    opt.value = fmt;
    opt.textContent = t(fmt === "csv" ? "exportCsv" : fmt === "txt" ? "exportTxt" : "exportJson");
    exportSelect.appendChild(opt);
  }
  attachSelectPicker(exportSelect);
  const exportBtn = document.createElement("button");
  exportBtn.type = "button";
  exportBtn.id = "stats-export-btn";
  exportBtn.className = "ghost-btn";
  exportBtn.textContent = t("statsExport");
  exportBtn.addEventListener("click", () => runStatsExport(exportSelect.value));
  exportRow.append(exportSelect, exportBtn);
  body.appendChild(exportRow);
  const nf = (n) => Number(n).toLocaleString(LANG);
  // Row 1: the library itself. Row 2: copies over time. The dated counts come from the per-day
  // counts (or, before any exist, the copy history), so they show a dash only when neither is there.
  const fromHistory = (n) => (s.history_on || s.daily_counted ? nf(n ?? 0) : EMPTY_VALUE);
  const cardRow = (list) => {
    const row = document.createElement("div");
    row.className = "stat-cards";
    // As many equal columns as cards, so a row with a feature switched off has no hole.
    row.style.setProperty("--stat-cols", String(list.length));
    row.append(...list);
    return row;
  };
  body.append(
    cardRow([
      statCard(nf(s.total_prompts), t("statTotalPrompts")),
      // Favorites and Archived only while their feature is on.
      ...(flag("favorites") ? [statCard(nf(s.favorites ?? 0), t("expGroupFavorites"))] : []),
      statCard(`${nf(s.used_prompts ?? 0)} / ${nf(s.total_prompts)}`, t("statUsedPrompts")),
      ...(flag("archiveTag") ? [statCard(nf(s.archived ?? 0), t("statArchived"))] : []),
    ]),
    cardRow([
      ...(periodKey === "all" ? [] : [statCard(nf(s.period_copies ?? 0), t("statCopiesPeriod"))]),
      statCard(fromHistory(s.copies_today), t("statCopiesToday")),
      statCard(fromHistory(s.copies7), t("statCopies7")),
      statCard(fromHistory(s.copies30), t("statCopies30")),
      statCard(nf(s.copies_total ?? 0), t("statCopiesTotal")),
    ]),
  );
  if (s.daily && s.daily.length) {
    const kind = periodKey === "365" ? "weeks" : periodKey === "all" ? "months" : "days";
    body.append(statSection(t(kind === "weeks" ? "statChartWeeks" : kind === "months" ? "statChartMonths" : "statChartDays")), dailyChart(s.daily, kind));
  }
  // Most used: the heading shares its row with the list length choice.
  const topHead = document.createElement("div");
  topHead.className = "stats-top-head";
  const topSel = document.createElement("select");
  topSel.id = "stats-topn";
  topSel.className = "batch-view-select";
  topSel.setAttribute("aria-label", t("valStatsTopN"));
  const curN = Math.round(val("statsTopN"));
  for (const n of [...new Set([...STATS_TOP_CHOICES, curN])].sort((a, b) => a - b)) {
    const o = document.createElement("option");
    o.value = String(n);
    o.textContent = String(n);
    topSel.appendChild(o);
  }
  topSel.value = String(curN);
  attachSelectPicker(topSel);
  topSel.addEventListener("change", async () => {
    await saveBackupSetting("value", "statsTopN", Number(topSel.value));
    renderStatsPanel(root);
  });
  topHead.append(statSection(t("statTop")), topSel);
  body.appendChild(topHead);
  if (s.top.length) {
    body.appendChild(statBars(s.top.map((b) => ({ label: b.name, count: b.count }))));
  } else {
    const none = document.createElement("div"); none.className = "hint"; none.textContent = t("statTopEmpty");
    body.appendChild(none);
  }
  if (s.never_used.length) {
    body.appendChild(statSection(t("statCleanup")));
    const list = document.createElement("div"); list.className = "stat-cleanup";
    for (const b of s.never_used) {
      const item = document.createElement("button");
      item.type = "button"; item.className = "stat-cleanup-item"; item.textContent = b.name;
      item.title = t("statJump");
      item.addEventListener("click", () => jumpToPrompt(b.name));
      list.appendChild(item);
    }
    body.appendChild(list);
  }
  // Tools used at least once; the counters run only while the statistics are on.
  if (s.tools && s.tools.length) {
    body.appendChild(statSection(t("statsTools")));
    body.appendChild(statBars(s.tools.map((x) => ({
      label: t(STATS_TOOL_LABELS[x.name] || x.name),
      count: x.count,
      title: x.last_used ? `${t("statLastUsed")}: ${new Date(x.last_used * 1000).toLocaleDateString(LANG)}` : "",
    }))));
    if (periodKey !== "all") {
      const note = document.createElement("div");
      note.className = "hint stats-tools-note";
      note.textContent = t("statsToolsAllTime");
      body.appendChild(note);
    }
  }
}

// Label key per counted tool, in the backend's TOOL_KEYS order.
export const STATS_TOOL_LABELS = {
  screenshot: "statsToolScreenshot",
  screenshot_editor: "statsToolScreenshotEditor",
  ocr: "statsToolOcr",
  recording_start: "statsToolRecordingStart",
  video_editor: "statsToolVideoEditor",
  video_export: "statsToolVideoExport",
  dictation: "statsToolDictation",
  color_pick: "statsToolColorPick",
  chain: "statsToolChain",
  rotation_advance: "statsToolRotationAdvance",
  folder_create: "statsToolFolderCreate",
  duplicate_finder: "statsToolDuplicateFinder",
  backup_create: "statsToolBackupCreate",
};

// Name, proportional bar, count: one row per item, scaled to the largest count.
function statBars(items) {
  const nf = (n) => Number(n).toLocaleString(LANG);
  const list = document.createElement("div"); list.className = "stat-bars";
  const max = Math.max(1, ...items.map((x) => x.count));
  for (const it of items) {
    const row = document.createElement("div"); row.className = "stat-bar-row";
    if (it.title) row.title = it.title;
    const name = document.createElement("span"); name.className = "stat-bar-name"; name.textContent = it.label;
    const track = document.createElement("div"); track.className = "stat-bar-track";
    const fill = document.createElement("div"); fill.className = "stat-bar-fill";
    fill.style.width = `${Math.max(4, (it.count / max) * 100)}%`;
    track.appendChild(fill);
    const cnt = document.createElement("span"); cnt.className = "stat-bar-count"; cnt.textContent = nf(it.count);
    row.append(name, track, cnt);
    list.appendChild(row);
  }
  return list;
}

// Copies per day as columns with the day of the month below. `ts` is the local midnight
// written as UTC, so it is formatted in UTC to land on the user's calendar day.
const DAILY_BAR_MAX_PX = 56;
// `kind` is "days" (7, 30), "weeks" or "months" (all time). Many columns get thin bars,
// no value labels above 14 and a date label only under every k-th column.
const DAILY_CHART_LABELS = 14;
export function dailyChart(daily, kind = "days") {
  const nf = (n) => Number(n).toLocaleString(LANG);
  const chart = document.createElement("div"); chart.className = "stat-daily-chart";
  chart.setAttribute("role", "img");
  chart.style.setProperty("--stat-chart-cols", String(daily.length));
  const dense = daily.length > DAILY_CHART_LABELS;
  if (dense) chart.classList.add("dense");
  const step = Math.ceil(daily.length / DAILY_CHART_LABELS);
  const max = Math.max(1, ...daily.map((d) => d.count));
  const parts = [];
  daily.forEach((d, i) => {
    const date = new Date(d.ts * 1000);
    const long = kind === "months"
      ? date.toLocaleDateString(LANG, { timeZone: "UTC", month: "long", year: "numeric" })
      : date.toLocaleDateString(LANG, { timeZone: "UTC", weekday: kind === "days" ? "short" : undefined, day: "numeric", month: "short", year: kind === "weeks" ? "numeric" : undefined });
    parts.push(`${long}: ${nf(d.count)}`);
    const col = document.createElement("div");
    col.className = "stat-daily-col" + (i === daily.length - 1 ? " today" : "");
    col.title = `${long}: ${nf(d.count)}`;
    const val = document.createElement("span"); val.className = "stat-daily-val"; val.textContent = d.count && !dense ? nf(d.count) : "";
    const slot = document.createElement("div"); slot.className = "stat-daily-slot";
    const bar = document.createElement("div"); bar.className = "stat-daily-bar" + (d.count ? "" : " zero");
    // Pixels, not percent: the count sits right on top of its bar inside the same slot.
    bar.style.height = d.count ? `${Math.max(4, Math.round((d.count / max) * DAILY_BAR_MAX_PX))}px` : "";
    slot.append(val, bar);
    const day = document.createElement("span"); day.className = "stat-daily-day";
    // The last column always carries its label; the others every `step`-th counted back from it.
    const labelled = (daily.length - 1 - i) % step === 0;
    day.textContent = !labelled ? ""
      : kind === "months" ? date.toLocaleDateString(LANG, { timeZone: "UTC", month: "short" })
      : kind === "weeks" ? date.toLocaleDateString(LANG, { timeZone: "UTC", day: "numeric", month: "numeric" })
      : date.toLocaleDateString(LANG, { timeZone: "UTC", day: "numeric" });
    col.append(slot, day);
    chart.appendChild(col);
  });
  chart.setAttribute("aria-label", parts.join(", "));
  return chart;
}
export async function openStats() {
  $("stats-modal").classList.remove("hidden");
  await renderStatsPanel($("stats-panel"));
}
export function closeStats() {
  $("stats-modal").classList.add("hidden");
}
export function bindStats() {
  $("stats-close").addEventListener("click", closeStats);
  $("settings-stats-btn").addEventListener("click", openStats);
  $("stats-modal").addEventListener("pointerdown", (e) => {
    if (e.target === $("stats-modal")) closeStats();
  });
}
export function jumpToPrompt(name) {
  // The settings and the statistics dialog stay open underneath: the library is only
  // raised above them, so closing it lands back on the statistics it was opened from.
  document.body.classList.add("library-front");
  assignLibraryTab("prompts");
  presetLibQuery(name || ""); // the open handler resets the query, so it takes this one along
  $("library-btn").click(); // resets + opens the library
}
// Inline expert panels (backups + statistics): filled on demand by renderExpert.

// ---- Duplicate finder ----
export async function openDupes() {
  rememberOpener($("dupes-modal"));
  $("dupes-modal").classList.remove("hidden");
  await scanDupes();
}
// A found group is a summary card (name list plus score) with a "Compare" button that
// opens the same view as the library's free compare (openCompareView below), passing the
// group so the view shows the finder's "keep one side" actions instead of "take
// left/right".
// The Rescan button shows a ring for at least a second (opts.minBusyMs) so a scan
// that answers in a few milliseconds still visibly did something. Only one scan
// runs at a time: a second click on the button is ignored, any other caller that
// arrives meanwhile (a list change) is replayed once the running scan is done.
export let dupScanBusy = false;
export let dupScanPending = false;
export async function scanDupes(opts = {}) {
  if (dupScanBusy) {
    if (!opts.fromButton) dupScanPending = true;
    return;
  }
  dupScanBusy = true;
  const body = $("dupes-body");
  const btn = $("dupes-rescan");
  btn.classList.add("is-busy");
  btn.setAttribute("aria-busy", "true");
  // Old cards stay until the new list is ready; only an empty dialog shows the
  // scanning line, so a rescan never flashes it.
  if (!body.children.length) {
    const loading = document.createElement("div");
    loading.className = "hint";
    loading.textContent = t("dupScanning");
    body.appendChild(loading);
  }
  const started = Date.now();
  let groups = null;
  let failure = null;
  try { groups = await invoke("find_duplicates", { threshold: Math.round(val("similarThreshold")) }); }
  catch (e) { failure = e; }
  const left = (opts.minBusyMs || 0) - (Date.now() - started);
  if (left > 0) await new Promise((r) => setTimeout(r, left));
  dupScanBusy = false;
  btn.classList.remove("is-busy");
  btn.removeAttribute("aria-busy");
  if (dupScanPending) { dupScanPending = false; scanDupes(); return; }
  if (failure) { errToast(failure); body.innerHTML = ""; return; }
  recordToolUsage("duplicate_finder");
  body.innerHTML = "";
  if (!groups.length) {
    const e = document.createElement("div");
    e.className = "hint";
    e.textContent = t("dupNone");
    body.appendChild(e);
    return;
  }
  for (const g of groups) {
    const card = document.createElement("div");
    card.className = "dup-group";
    const head = document.createElement("div");
    head.className = "dup-head";
    const score = document.createElement("span");
    score.className = "dup-score";
    score.textContent = `${Math.round(g.score * 100)}%`;
    head.appendChild(score);
    card.appendChild(head);
    const names = document.createElement("div");
    names.className = "dup-names";
    names.textContent = g.members.map((m) => m.name).join(" · ");
    card.appendChild(names);
    const actions = document.createElement("div");
    actions.className = "dup-actions";
    const compare = document.createElement("button");
    compare.type = "button";
    compare.className = "ghost-btn";
    compare.textContent = t("compareBtn");
    compare.addEventListener("click", () => openCompareView(g.members.map((m) => m.id), g));
    actions.appendChild(compare);
    const ignore = document.createElement("button");
    ignore.type = "button";
    ignore.className = "ghost-btn";
    ignore.textContent = t("dupIgnore");
    ignore.addEventListener("click", async () => {
      await invoke("ignore_dups", { ids: g.members.map((m) => m.id) }).catch((e) => errToast(e));
      scanDupes();
    });
    actions.appendChild(ignore);
    card.appendChild(actions);
    body.appendChild(card);
  }
}
// Deletes every OTHER member of the group, keeping only `keepId`; reachable only from the
// compare view (one button per column, see renderCompareView).
// The compare view stays open across the awaits, so a second click on the other column would
// delete the kept side too: one run at a time.
let keepOneBusy = false;
export async function keepOneDup(group, keepId) {
  const remove = group.members.filter((m) => m.id !== keepId).map((m) => m.id);
  if (!remove.length || keepOneBusy) return;
  keepOneBusy = true;
  try {
    await keepOneDupRun(remove);
  } finally {
    keepOneBusy = false;
  }
}
async function keepOneDupRun(remove) {
  const placements = await invoke("placement_snapshot", { ids: remove }).catch(() => null);
  try {
    const gone = new Set(remove);
    assignSettings(await invoke("batch_prompts", { ids: remove, action: "delete", color: null, favorite: null, viewId: null }));
    assignPrompts(prompts.filter((p) => !gone.has(p.id)));
  } catch (e) { errToast(e); return; }
  closeCompareView();
  renderViews();
  await renderGrid(true);
  if (!libraryEl.classList.contains("hidden")) renderLibrary();
  scanDupes();
  undoToast(t("batchDeleteDone").replace("{n}", String(remove.length)), async () => {
    await restoreBatchDelete(remove, placements);
    scanDupes();
  });
}

// ---- Compare view ----
// Takes any set of prompt ids (normally two, from the library's selection or a tile's
// "Compare with..."), fetching each fresh via get_prompt rather than trusting a cached
// copy. The duplicate finder opens this same view for a found group, passing the group so
// its "keep one side" buttons show instead of "take left/right".
export let compareState = null;
export async function openCompareView(ids, dupGroup = null) {
  const fetched = [];
  let unlockTried = false;
  for (const id of ids) {
    let p = null;
    for (;;) {
      try { p = await invoke("get_prompt", { id }); break; } catch (e) {
        // A confidential entry with no vault key: ask once, then fetch it again.
        if (String(e) === "secret-locked" && !unlockTried) {
          unlockTried = true;
          if (await ensureSecretVaultUnlocked()) continue;
          return;
        }
        errToast(e);
        return;
      }
    }
    fetched.push(p);
  }
  if (fetched.some((p) => !p)) { toast(t("compareMissing")); return; }
  compareState = { ids, prompts: fetched, dupGroup };
  renderCompareView();
  $("compare-modal").classList.remove("hidden");
}
export function closeCompareView() {
  $("compare-modal").classList.add("hidden");
  compareState = null;
}
// A rotating prompt's full entry list, entry 1 first.
export const compareEntryList = (p) => ((p.variants || []).length ? [p.text || "", ...p.variants] : [p.text || ""]);
export function renderCompareView() {
  if (!compareState) return;
  const { prompts: ps, dupGroup } = compareState;
  const body = $("compare-body");
  body.innerHTML = "";
  // Word-diff only makes sense between exactly two entries; a group of three or more
  // (rare, but pairwise matching can produce one) shows plain text per column instead of
  // guessing which column to diff against.
  const entries = ps.map(compareEntryList);
  ps.forEach((p, idx) => {
    const col = document.createElement("div");
    col.className = "dup-col compare-col";
    const head = document.createElement("div");
    head.className = "compare-col-head";
    const swatch = document.createElement("span");
    swatch.className = "compare-swatch";
    swatch.style.background = p.color || "transparent";
    const name = document.createElement("div");
    name.className = "dup-name";
    name.textContent = p.name;
    head.append(swatch, name);
    col.appendChild(head);
    if (p.image) {
      const img = document.createElement("img");
      img.className = "compare-image";
      img.src = p.image;
      img.alt = "";
      col.appendChild(img);
    }
    const meta = document.createElement("div");
    meta.className = "dup-meta";
    const ts = flag("promptHistory") ? lastEdited[p.id] : null;
    meta.textContent = ts ? new Date(ts * 1000).toLocaleString(LANG, { dateStyle: "short", timeStyle: "short" }) : "";
    col.appendChild(meta);
    const txt = document.createElement("div");
    txt.className = "dup-text";
    if (ps.length === 2) {
      const mine = entries[idx], other = entries[1 - idx];
      const del = idx === 0 ? "diff-del" : "diff-add";
      const maxLen = Math.max(mine.length, other.length);
      for (let i = 0; i < maxLen; i++) {
        const block = document.createElement("div");
        block.className = "compare-entry";
        const hasMine = i < mine.length;
        const hasOther = i < other.length;
        if (!hasMine) continue; // this side has fewer entries
        if (!hasOther) {
          const span = document.createElement("span");
          span.className = del;
          span.textContent = mine[i];
          block.appendChild(span);
        } else {
          const split = idx === 0 ? splitDiffSides(mine[i], other[i]) : splitDiffSides(other[i], mine[i]);
          if (split) renderDiffInto(block, idx === 0 ? split.left : split.right);
          else block.textContent = mine[i]; // DIFF_WORD_CAP fallback: plain text
        }
        txt.appendChild(block);
      }
    } else {
      txt.textContent = p.text;
    }
    col.appendChild(txt);
    if (dupGroup) {
      const keep = document.createElement("button");
      keep.type = "button";
      keep.className = "ghost-btn dup-keep";
      keep.textContent = t("dupKeep");
      keep.addEventListener("click", () => keepOneDup(dupGroup, p.id));
      col.appendChild(keep);
    }
    body.appendChild(col);
  });
  const actions = $("compare-actions");
  actions.innerHTML = "";
  if (dupGroup) {
    // The finder's actions: keep exactly one of the group, deleting the rest
    // (keepOneDup). Each column has its own keep button; only "ignore" stays here.
    const ignore = document.createElement("button");
    ignore.type = "button";
    ignore.className = "ghost-btn";
    ignore.textContent = t("dupIgnore");
    ignore.addEventListener("click", async () => {
      await invoke("ignore_dups", { ids: dupGroup.members.map((m) => m.id) }).catch((e) => errToast(e));
      closeCompareView();
      scanDupes();
    });
    actions.appendChild(ignore);
  } else {
    const takeLeft = document.createElement("button");
    takeLeft.type = "button";
    takeLeft.className = "ghost-btn";
    takeLeft.textContent = t("compareTakeLeft");
    takeLeft.addEventListener("click", () => takeCompareSide(ps[1], ps[0]));
    const takeRight = document.createElement("button");
    takeRight.type = "button";
    takeRight.className = "ghost-btn";
    takeRight.textContent = t("compareTakeRight");
    takeRight.addEventListener("click", () => takeCompareSide(ps[0], ps[1]));
    actions.append(takeLeft, takeRight);
  }
  const closeBtn = document.createElement("button");
  closeBtn.type = "button";
  closeBtn.className = "ghost-btn";
  closeBtn.textContent = t("close");
  closeBtn.addEventListener("click", closeCompareView);
  actions.appendChild(closeBtn);
}
// Overwrites `target` with `source`'s name/text/colour/image: the normal
// update_prompt path, so it snapshots the overwritten side into its own version
// history first (see update_prompt) instead of silently discarding it.
let takeSideBusy = false; // a double click would write the same version snapshot twice
export async function takeCompareSide(target, source) {
  if (takeSideBusy) return;
  takeSideBusy = true;
  try {
    await takeCompareSideRun(target, source);
  } finally {
    takeSideBusy = false;
  }
}
async function takeCompareSideRun(target, source) {
  let updated;
  try {
    updated = await invoke("update_prompt", {
      id: target.id,
      name: source.name,
      text: source.text,
      color: source.color,
      image: source.image,
      showImage: source.show_image,
      copyImage: source.copy_image,
      variants: source.variants || [],
      rotateMode: source.rotate_mode || "",
      rotateAuto: source.rotate_auto || false,
    });
  } catch (err) {
    errToast(err);
    return;
  }
  // update_prompt hands back the same shape get_state delivers (a confidential
  // entry decrypted, never its sealed text), so it can go straight into the cache.
  if (updated) {
    const idx = prompts.findIndex((x) => x.id === updated.id);
    if (idx >= 0) prompts[idx] = updated;
  }
  closeCompareView();
  await renderGrid(true);
  if (!libraryEl.classList.contains("hidden")) renderLibrary();
  toast(t("compareTaken"));
}
// Import hook: after an import, flag near-duplicates with a toast linking to the tool.
export async function maybeDupImportToast() {
  if (!flag("dupFinder") || !flag("dupImportCheck")) return;
  try {
    const groups = await invoke("find_duplicates", { threshold: Math.round(val("similarThreshold")) });
    if (groups.length) toast(t("dupImportToast").replace("{n}", String(groups.length)));
  } catch (_) {}
}
// Save-time cousin of maybeDupImportToast above: runs after EVERY save (create or edit,
// called without await from saveModal), never holds anything up and never asks a
// question; ignoring the toast loses nothing. Shares similarThreshold with the duplicate
// finder: one number, one notion of "similar".
export async function maybeShowSimilarHint(id) {
  if (!flag("similarHint")) return;
  try {
    const hit = await invoke("similar_to_saved", { id, threshold: Math.round(val("similarThreshold")) });
    if (!hit) return;
    toast(t("similarHintToast").replace("{name}", () => hit.name), null, "", [
      { label: t("similarHintOpen"), onClick: () => { hideToast(); editPrompt(hit.id); } },
      { label: t("compareBtn"), onClick: () => { hideToast(); openCompareView([id, hit.id]); } },
    ]);
  } catch (_) {}
}

// ---- Trash ----
// Deleting a prompt (grid tile, library row, editor, multi-select) always moves it here
// first; delete_prompt/batch_prompts("delete") do not hard-remove. This dialog is the
// only place it can come back from or be purged for good.
export let trashList = [];
export async function openTrash() {
  rememberOpener($("trash-modal"));
  $("trash-modal").classList.remove("hidden");
  try { trashList = await invoke("list_trash"); } catch (e) { errToast(e); trashList = []; }
  renderTrashList();
}
export function renderTrashList() {
  const body = $("trash-body");
  body.innerHTML = "";
  if (!trashList.length) {
    const e = document.createElement("div");
    e.className = "hint";
    e.textContent = t("trashEmpty");
    body.appendChild(e);
    return;
  }
  for (const p of trashList) {
    const row = document.createElement("div");
    row.className = "clip-row";
    const head = document.createElement("span");
    head.className = "clip-time";
    head.textContent = `${libLabel(p)} · ${new Date(p.trashed_at * 1000).toLocaleDateString(LANG)}`;
    const prev = document.createElement("div");
    prev.className = "clip-preview";
    prev.textContent = p.file_path || varPreview(p.text);
    const actions = document.createElement("div");
    actions.className = "clip-actions";
    const restore = document.createElement("button");
    restore.type = "button"; restore.className = "ghost-btn"; restore.textContent = t("trashRestore");
    restore.addEventListener("click", () => restoreTrashItem(p.id));
    const purge = document.createElement("button");
    purge.type = "button"; purge.className = "ghost-btn"; purge.textContent = t("trashPurge");
    purge.addEventListener("click", () => purgeTrashItem(p.id, libLabel(p)));
    actions.append(restore, purge);
    row.append(head, prev, actions);
    body.appendChild(row);
  }
}
// Ids with a restore or purge in flight: the row buttons stay clickable until the list is
// rebuilt, and a second restore of the same prompt would answer with an error after the first
// one succeeded.
const trashRestoring = new Set();
const trashPurging = new Set();
export async function restoreTrashItem(id) {
  if (trashRestoring.has(id)) return;
  trashRestoring.add(id);
  try {
    let st;
    try { st = await invoke("restore_prompt", { id }); } catch (e) { errToast(e); return; }
    assignPrompts(st.prompts);
    assignSettings(st.settings);
    trashList = trashList.filter((p) => p.id !== id);
    renderTrashList();
    renderViews();
    await renderGrid(true);
    if (!libraryEl.classList.contains("hidden")) renderLibrary();
  } finally { trashRestoring.delete(id); }
}
export async function purgeTrashItem(id, name) {
  if (trashPurging.has(id)) return;
  trashPurging.add(id);
  try {
    const ok = await confirmDialog({ title: t("trashPurge"), message: `${t("trashPurgeConfirm")}\n\n${name}`, confirmLabel: t("trashPurge") });
    if (!ok) return;
    try { trashList = await invoke("purge_prompt", { id }); } catch (e) { errToast(e); return; }
    renderTrashList();
  } finally { trashPurging.delete(id); }
}
export async function emptyTrashAll() {
  if (!trashList.length) return;
  const ok = await confirmDialog({ title: t("trashTitle"), message: t("trashEmptyConfirm").replace("{n}", String(trashList.length)), confirmLabel: t("trashPurge") });
  if (!ok) return;
  try { trashList = await invoke("empty_trash"); } catch (e) { errToast(e); return; }
  renderTrashList();
}

// ---- Recent messages (error log) ----
// The `errorLog` ring buffer, filled from errToast. Reloaded each time the window opens:
// it is a look-back tool, not live.
export let errorLogList = [];
export async function openErrorLog() {
  $("error-log-modal").classList.remove("hidden");
  try { errorLogList = await invoke("list_error_log"); } catch (e) { errToast(e); errorLogList = []; }
  renderErrorLogList();
}
export function renderErrorLogList() {
  const body = $("error-log-body");
  body.innerHTML = "";
  if (!flag("errorLog")) {
    const e = document.createElement("div");
    e.className = "hint";
    e.textContent = t("errorLogOff");
    body.appendChild(e);
    return;
  }
  if (!errorLogList.length) {
    const e = document.createElement("div");
    e.className = "hint";
    e.textContent = t("errorLogEmpty");
    body.appendChild(e);
    return;
  }
  for (const entry of errorLogList) {
    const row = document.createElement("div");
    row.className = "clip-row";
    const head = document.createElement("span");
    head.className = "clip-time";
    // The internal origin id is not translated, so it only goes into the copied text.
    head.textContent = new Date(entry.ts * 1000).toLocaleString(LANG);
    const prev = document.createElement("div");
    prev.className = "clip-preview";
    prev.textContent = entry.text;
    row.append(head, prev);
    if (entry.raw && entry.raw !== entry.text) {
      const actions = document.createElement("div");
      actions.className = "clip-actions";
      const toggle = document.createElement("button");
      toggle.type = "button"; toggle.className = "ghost-btn"; toggle.textContent = t("errorLogDetails");
      const raw = document.createElement("div");
      raw.className = "clip-preview hidden";
      raw.textContent = entry.raw;
      toggle.addEventListener("click", () => raw.classList.toggle("hidden"));
      actions.appendChild(toggle);
      row.append(actions, raw);
    }
    body.appendChild(row);
  }
}
export async function copyErrorLogAll() {
  if (!errorLogList.length) return;
  const text = errorLogList
    .map((e) => `${new Date(e.ts * 1000).toLocaleString(LANG)} · ${e.origin} · ${e.text}${e.raw && e.raw !== e.text ? ` (${e.raw})` : ""}`)
    .join("\n");
  try { await copyTextChecked(invoke, text); toast(t("copied")); } catch (e) { errToast(e); }
}
export async function clearErrorLogAll() {
  if (!errorLogList.length) return;
  const ok = await confirmDialog({ title: t("errorLogTitle"), message: t("errorLogClearAsk"), confirmLabel: t("delete") });
  if (!ok) return;
  try { await invoke("clear_error_log"); } catch (e) { errToast(e); return; }
  errorLogList = [];
  renderErrorLogList();
}

export function bindManagement() {
  $("dupes-close").addEventListener("click", () => $("dupes-modal").classList.add("hidden"));
  $("dupes-modal").addEventListener("pointerdown", (e) => { if (e.target === $("dupes-modal")) $("dupes-modal").classList.add("hidden"); });
  $("dupes-rescan").addEventListener("click", () => scanDupes({ fromButton: true, minBusyMs: 1000 }));
  // Compare view, shared by the duplicate finder's pairs and the library's/tile's free
  // compare.
  $("compare-close").addEventListener("click", closeCompareView);
  $("compare-modal").addEventListener("pointerdown", (e) => { if (e.target === $("compare-modal")) closeCompareView(); });
  $("trash-close").addEventListener("click", () => $("trash-modal").classList.add("hidden"));
  $("trash-modal").addEventListener("pointerdown", (e) => { if (e.target === $("trash-modal")) $("trash-modal").classList.add("hidden"); });
  $("trash-clear").addEventListener("click", () => emptyTrashAll());
  $("error-log-close").addEventListener("click", () => $("error-log-modal").classList.add("hidden"));
  $("error-log-modal").addEventListener("pointerdown", (e) => { if (e.target === $("error-log-modal")) $("error-log-modal").classList.add("hidden"); });
  $("error-log-copy").addEventListener("click", () => copyErrorLogAll());
  $("error-log-clear").addEventListener("click", () => clearErrorLogAll());

  $("library-dupes").addEventListener("click", openDupes);
}

export function wireManagement() {
  EXPERT_ACTIONS["trash-open"] = openTrash;
  EXPERT_ACTIONS["error-log-open"] = openErrorLog;
  // Runs the same sweep on demand: an explicit click always gets an answer, even "nothing
  // to clean up".
  EXPERT_ACTIONS["rec-sweep-now"] = async () => {
    try {
      const [count, bytes] = await invoke("sweep_recordings_now");
      toast(count > 0 ? t("recSweepDone").replace("{n}", String(count)).replace("{v}", fmtBytes(bytes, LANG)) : t("recSweepNothing"));
    } catch (e) {
      errToast(e);
    }
  };
  // The parking notion's escape hatch: every floating/folder position moves back onto the
  // main screen, valid ones included, and every stored screen identity is forgotten, for
  // when nothing about the current placement is trusted.
  EXPERT_ACTIONS["float-recall"] = async () => {
    try {
      await invoke("float_recall");
    } catch (e) {
      errToast(e);
    }
  };
  // Only ui_flags/ui_values/ui_texts, plain JSON, no encryption; never prompts or hotkeys
  // (see export_settings_only in the backend for why this is a separate pair of commands
  // from the full-backup export/import).
  EXPERT_ACTIONS["settings-export"] = async () => {
    try {
      const path = await invoke("export_settings_only");
      toast(t("settingsExportDone").replace("{path}", () => path));
    } catch (e) {
      if (e !== "canceled") errToast(e);
    }
  };
  EXPERT_ACTIONS["settings-import"] = async () => {
    const path = await invoke("pick_settings_import_file").catch(() => null);
    if (!path) return;
    let changed, total, skipped;
    try {
      [changed, total, skipped] = await invoke("preview_settings_import", { path });
    } catch (e) {
      toast(t("settingsImportBadFile"));
      return;
    }
    if (changed === 0) {
      toast(t("settingsImportNone"));
      return;
    }
    const ok = await confirmDialog({
      title: t("settingsImportAction"),
      message: t("settingsImportPreview").replace("{n}", String(changed)).replace("{total}", String(total))
        + (skipped > 0 ? " " + t("settingsImportSkipped").replace("{s}", String(skipped)) : ""),
      confirmLabel: t("settingsImportAction"),
      cancelLabel: t("cancel"),
      danger: false,
    });
    if (!ok) return;
    try {
      await invoke("apply_settings_import", { path });
      const s = await invoke("get_state");
      assignPrompts(s.prompts);
      assignSettings(s.settings);
      // The file carried flags, values and texts (palette included): every place
      // that reads them is brought in line, not only the expert menu.
      loadPalette();
      applyFlags();
      applyValues();
      refreshColorUI();
      syncSettingsControls();
      renderExpert();
      renderViews();
      renderGrid(true);
    } catch (e) {
      errToast(e);
    }
  };
  // Reads every picture that has none yet, one at a time: progress, the
  // running badge and cancel all come from the shared background-jobs popover
  // (see BG_OP_CANCEL_CMD and bgOpLabel in bgOps.js), so this only has to start the job.
  EXPERT_ACTIONS["ocr-index-backfill"] = async () => {
    try {
      await invoke("ocr_index_backfill");
      // New picture text is searchable now: refresh the hits of a query already typed.
      const q = libQuery.trim().toLowerCase();
      if (q) refreshImageHits(q);
    } catch (e) {
      // A pass is already running: its progress and cancel button are in the jobs popover.
      if (String(e) !== "ocr-index-busy") ocrErrToast(e);
    }
  };
}
