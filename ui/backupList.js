// The backup list: one row per snapshot, a long list folded by month.
import { armButton, DISARM_MS, disarmButton, EMPTY_VALUE, errToast, invoke, LANG, t } from "./core.js";
import { holdPlace, unroll, unrollBox } from "./motion.js";
import { CHEVRON_SVG, PROMPT_TYPE_LABELS } from "./management.js";
import { fmtBytes } from "./floatShared.js";
import { dynLocale } from "./promptVars.js";
import { fmtBackupParts, fmtAge, fmtMonth } from "./timeFmt.js";
import { parseStamp, prettyStamp, renderBackupContent, restoreBackup } from "./backups.js";

// From this many snapshots on, the list is split by month.
const BACKUP_GROUP_FROM = 8;
// Rows an open month starts with; the rest waits behind a button.
const BACKUP_MONTH_FIRST = 3;
// What was opened, closed or shown in full, per month, for as long as the settings stay open.
const backupMonths = new Map();
export function forgetBackupMonths() { backupMonths.clear(); }
// After a new backup: the newest month opens with the next draw, even if it was folded before.
let openNewest = false;
export function revealNewestMonth() { openNewest = true; }

const backupCount = (n) => Number(n).toLocaleString(LANG);
const deleteButtons = (root) => [...root.querySelectorAll(".backup-row .danger-btn")];

// The row of one snapshot and the two boxes that unfold below it.
function backupNodes(b, when, newest, onDelete) {
  const row = document.createElement("div"); row.className = "backup-row";
  // Date and time on top, how long ago below; the exact stamp (seconds included) is the tooltip.
  const name = document.createElement("span"); name.className = "backup-name";
  if (when) {
    const parts = fmtBackupParts(when, dynLocale());
    const main = document.createElement("span"); main.className = "backup-when"; main.textContent = `${parts.date} ${parts.time}`;
    const age = document.createElement("span"); age.className = "backup-age"; age.textContent = fmtAge(when, dynLocale());
    name.title = when.toLocaleString(dynLocale());
    name.append(main);
    if (newest) {
      const badge = document.createElement("span"); badge.className = "backup-badge"; badge.textContent = t("backupNewest");
      name.append(badge);
    }
    name.append(age);
  } else { name.textContent = prettyStamp(b.name); }
  if (b.foreign) {
    const badge = document.createElement("span"); badge.className = "backup-badge"; badge.textContent = t("backupForeign");
    badge.title = t("backupForeignTip");
    name.append(badge);
  }
  // What is actually in that snapshot: read from the snapshot itself, not guessed.
  const count = document.createElement("span"); count.className = "backup-count";
  count.textContent = b.prompts === null || b.prompts === undefined ? EMPTY_VALUE
    : b.prompts === 1 ? t("tagUsedOne") : t("tagUsedMany").replace("{n}", () => backupCount(b.prompts));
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
      chars.textContent = item.chars ? backupCount(item.chars) : EMPTY_VALUE;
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
  const restore = document.createElement("button"); restore.type = "button"; restore.className = "ghost-btn btn-busyable";
  const restoreText = document.createElement("span"); restoreText.className = "btn-label"; restoreText.textContent = t("backupRestore");
  const restoreSpin = document.createElement("span"); restoreSpin.className = "btn-spinner"; restoreSpin.setAttribute("aria-hidden", "true");
  restore.append(restoreText, restoreSpin);
  restore.addEventListener("click", () => restoreBackup(b.name, undefined, 0, restore));
  const del = document.createElement("button"); del.type = "button"; del.className = "ghost-btn danger-btn"; del.textContent = t("delete");
  del.addEventListener("click", async () => {
    if (!armButton(del, t("deleteConfirmArmed"))) { setTimeout(() => disarmButton(del, t("delete")), DISARM_MS); return; }
    onDelete(del, b.name);
  });
  const acts = document.createElement("div"); acts.className = "backup-row-acts";
  acts.append(viewContent, restore, del);
  row.append(name, count, size, acts);
  return namesBox ? [row, namesBox, contentBox] : [row, contentBox];
}

// One month: a heading that folds it, and its rows, built when first opened.
function backupMonth(key, label, entries, openByDefault, onDelete) {
  const state = backupMonths.get(key) || {};
  backupMonths.set(key, state);
  const open = state.open ?? openByDefault;

  const title = document.createElement("h4"); title.className = "backup-group-title";
  const head = document.createElement("button");
  head.type = "button";
  head.className = "backup-group-head" + (open ? " open" : "");
  head.id = `backup-month-head-${key}`;
  head.dataset.month = key;
  head.setAttribute("aria-expanded", String(open));
  head.setAttribute("aria-controls", `backup-month-${key}`);
  for (const [cls, text] of [
    ["backup-group-label", label],
    ["backup-group-count", backupCount(entries.length)],
    ["backup-group-size", fmtBytes(entries.reduce((sum, e) => sum + e.b.size, 0), LANG)],
  ]) {
    const s = document.createElement("span"); s.className = cls; s.textContent = text;
    head.appendChild(s);
  }
  // Constant markup, no outside text.
  head.insertAdjacentHTML("beforeend", CHEVRON_SVG);
  title.appendChild(head);

  const box = document.createElement("div");
  box.className = "backup-group-rows" + (open ? "" : " hidden") + (state.all ? " all" : "");
  box.id = `backup-month-${key}`;
  box.dataset.month = key;
  box.setAttribute("role", "group");
  box.setAttribute("aria-labelledby", head.id);

  const first = Math.min(BACKUP_MONTH_FIRST, entries.length);
  let built = false;
  const fill = () => {
    if (built) return;
    built = true;
    entries.forEach(({ b, when, newest }, at) => {
      const item = document.createElement("div");
      item.className = "backup-item" + (at < first ? "" : " backup-extra");
      item.append(...backupNodes(b, when, newest, onDelete));
      box.appendChild(item);
    });
    if (first === entries.length) return;
    const more = document.createElement("button");
    more.type = "button";
    more.className = "ghost-btn backup-more";
    const say = (all) => {
      more.textContent = all ? t("historyShowLess") : t("globalSearchMore").replace("{n}", () => backupCount(entries.length - first));
      more.setAttribute("aria-expanded", String(all));
    };
    say(!!state.all);
    more.addEventListener("click", async () => {
      const all = !box.classList.contains("all");
      state.all = all;
      say(all);
      holdPlace(more);
      await unrollBox(box, () => box.classList.toggle("all", all));
      if (!all) more.scrollIntoView({ block: "nearest" });
    });
    box.appendChild(more);
  };
  if (open) fill();

  head.addEventListener("click", () => {
    const o = head.getAttribute("aria-expanded") !== "true";
    if (o) fill();
    state.open = o;
    holdPlace(head);
    unroll(box, o);
    head.setAttribute("aria-expanded", String(o));
    head.classList.toggle("open", o);
  });
  return [title, box];
}

// Fills `list` with the snapshots, newest first. `reload` redraws the panel after a delete.
export function fillBackupList(list, backups, reload) {
  const host = () => list.parentElement;
  // After a delete the focus stays where the row was: the next row of its month, else the
  // month's heading.
  const onDelete = async (del, name) => {
    const home = host();
    const month = del.closest(".backup-group-rows")?.dataset.month;
    const at = deleteButtons(del.closest(".backup-group-rows") || list).indexOf(del);
    const headsBefore = [...list.querySelectorAll(".backup-group-head")].map((h) => h.dataset.month);
    await invoke("delete_backup", { name }).catch((e) => errToast(e));
    await reload();
    if (document.activeElement !== document.body) return;
    const heads = [...home.querySelectorAll(".backup-group-head")];
    if (!heads.length) {
      const rest = deleteButtons(home);
      rest[Math.min(at, rest.length - 1)]?.focus();
      return;
    }
    const box = month && home.querySelector(`.backup-group-rows[data-month="${month}"]`);
    const next = box ? deleteButtons(box)[at] || heads.find((h) => h.dataset.month === month)
      : heads[Math.max(0, Math.min(headsBefore.indexOf(month), heads.length - 1))];
    next?.focus();
  };

  const entries = backups.map((b) => ({ b, when: parseStamp(b.name), newest: false }));
  // The badge goes to the first name with a readable date.
  const latest = entries.find((e) => e.when && !e.b.foreign);
  if (latest) latest.newest = true;
  const reveal = openNewest;
  openNewest = false;
  if (backups.length <= BACKUP_GROUP_FROM) {
    for (const { b, when, newest } of entries) list.append(...backupNodes(b, when, newest, onDelete));
    return;
  }
  // Names without a readable date share one group at the end.
  const months = new Map();
  for (const e of entries) {
    const key = e.when ? `${e.when.getFullYear()}-${e.when.getMonth()}` : "nodate";
    if (!months.has(key)) months.set(key, []);
    months.get(key).push(e);
  }
  const groups = [...months].sort(([a], [b]) => (a === "nodate") - (b === "nodate"));
  groups.forEach(([key, month], i) => {
    const label = month[0].when ? fmtMonth(month[0].when, dynLocale()) : t("backupGroupNoDate");
    if (i === 0 && reveal) backupMonths.set(key, { ...backupMonths.get(key), open: true });
    list.append(...backupMonth(key, label, month, i === 0, onDelete));
  });
}
