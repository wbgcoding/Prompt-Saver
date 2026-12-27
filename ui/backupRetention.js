// Building blocks of the retention settings on the backups page: one setting per row with a
// short label, a plain line on what it does, a stepper for counts, and live sentences that
// follow the values while they are edited. Used by the "Keep backups" card and by the
// "Retention" panel of the other data.
import { flag, LANG, optFlag, t, val } from "./core.js";
import { EXPERT_VALUES } from "./expertConfig.js";
import { rowResetBtn, syncRowReset } from "./expertMenuRows.js";
import { fmtUnit, numberField } from "./floatShared.js";

let uid = 0;
export const nextHintId = () => `ret-hint-${++uid}`;

const localeNum = (n) => Number(n).toLocaleString(LANG);

// Fills {name} placeholders; a "$" in a value is never read as a replacement pattern.
export function fillText(template, vars) {
  return template.replace(/\{(\w+)\}/g, (m, k) => (k in vars ? String(vars[k]) : m));
}

// The unit alone, written out and capitalised: "Days", "Tage", "Semaines".
export function unitWord(unit) {
  const opts = { style: "unit", unit, unitDisplay: "long" };
  let f;
  try { f = new Intl.NumberFormat(LANG, opts); } catch { f = new Intl.NumberFormat("en", opts); }
  const word = f.formatToParts(2).filter((p) => p.type === "unit").map((p) => p.value).join("").trim();
  return word.charAt(0).toLocaleUpperCase(LANG) + word.slice(1);
}

function joinList(parts) {
  try { return new Intl.ListFormat(LANG, { style: "long", type: "conjunction" }).format(parts); }
  catch { return parts.join(", "); }
}

// A save that is already running is not overlapped: while a stepper is held down the values
// pile up and only the newest one is written once the running write is done.
function latestWins(write) {
  let running = false;
  let pending;
  let has = false;
  const run = async (v) => {
    if (running) { pending = v; has = true; return; }
    running = true;
    try { await write(v); } finally { running = false; }
    if (has) { has = false; run(pending); }
  };
  return run;
}

// The count stepper of a row: reset icon (shown while the value differs from the default) and
// the shared minus/plus number field. The change is applied in place through `onValue` so a
// held button keeps working; nothing re-renders until a reset.
export function retStepper({ key, min, max, step = 1, bigStep, label, hintId, save, onValue, after }) {
  const def = EXPERT_VALUES[key]?.def ?? min;
  const input = document.createElement("input");
  input.className = "ret-num";
  input.value = String(val(key));
  input.setAttribute("aria-label", label);
  if (hintId) input.setAttribute("aria-describedby", hintId);
  // An emptied field means "back to the default", like every other number row.
  input.addEventListener("change", () => { if (input.value.trim() === "") input.value = String(def); });
  const write = latestWins(async (v) => {
    // A refused save shows the stored value again, unless a newer one is already in the field.
    if ((await save(v)) === false && Number(input.value) === v) {
      input.value = String(val(key));
      input.numFieldRefresh?.();
      onValue?.(val(key));
    }
    syncRowReset("values", key);
  });
  const field = numberField({
    input, min, max, step, bigStep,
    wheelEnabled: () => flag("numFieldWheel"),
    decreaseLabel: t("numFieldDecrease"), increaseLabel: t("numFieldIncrease"),
    decreaseAriaKey: "numFieldDecrease", increaseAriaKey: "numFieldIncrease",
    onChange: (v) => { onValue?.(v); write(v); },
  });
  const wrap = document.createElement("span");
  wrap.className = "ret-ctl";
  const reset = rowResetBtn("values", key, after);
  if (reset) wrap.append(reset);
  wrap.append(field);
  return wrap;
}

// One setting row: the text block (label, optional amount, effect line) at the left, the
// control(s) at the right. `hint` may be a string or an element the caller keeps updating; with
// `asTip` it is the row's tooltip and only screen readers get it as text.
export function retRow({ label, hint, asTip, side, settingRow, extraClass, meta, hintId }) {
  const row = document.createElement("div");
  row.className = "ret-row" + (extraClass ? " " + extraClass : "");
  if (settingRow) row.dataset.settingRow = settingRow;
  const text = document.createElement("div");
  text.className = "ret-text";
  const title = document.createElement("div");
  title.className = "ret-title";
  const name = document.createElement("span");
  name.className = "ret-label";
  name.textContent = label;
  title.append(name);
  if (meta) title.append(meta);
  text.append(title);
  if (hint) {
    const p = typeof hint === "string" ? document.createElement("p") : hint;
    if (typeof hint === "string") p.textContent = hint;
    p.classList.add(asTip ? "sr-only" : "ret-hint");
    if (asTip) row.title = p.textContent;
    if (hintId) p.id = hintId;
    text.append(p);
  }
  row.append(text);
  if (side) row.append(side);
  return row;
}

// ---- Keep backups ----

const TIERS = [
  { key: "backupDaily", unit: "day", max: 30, dataKey: "backup-daily" },
  { key: "backupWeekly", unit: "week", max: 52, dataKey: "backup-weekly" },
  { key: "backupMonthly", unit: "month", max: 60, dataKey: "backup-monthly" },
  { key: "backupYearly", unit: "year", max: 20, dataKey: "backup-yearly" },
];

// The rows of the "Keep backups" card: the newest-N stepper, the per-period switch with its
// tier steppers (only while it is on), and one sentence that states what the current values
// keep and what they delete. `gfsRow` is the page's switch row for the per-period flag.
export function keepSection({ gfsRow, save, rerender }) {
  const gfsOn = optFlag("backupGfs");
  const state = { backupKeep: val("backupKeep") };
  for (const tier of TIERS) state[tier.key] = val(tier.key);

  const summary = document.createElement("p");
  summary.className = "ret-summary";
  summary.setAttribute("role", "status");
  const sync = () => {
    const parts = gfsOn ? TIERS.filter((tr) => state[tr.key] > 0).map((tr) => fmtUnit(state[tr.key], tr.unit, LANG, 0, "long")) : [];
    summary.textContent = parts.length
      ? fillText(t("backupSumTiers"), { n: localeNum(state.backupKeep), tiers: joinList(parts) })
      : fillText(t("backupSumKeep"), { n: localeNum(state.backupKeep) });
  };
  const track = (key) => (v) => { state[key] = v; sync(); };
  const saveKey = (key) => (v) => save("value", key, v);

  const keepHintId = nextHintId();
  const keepLabel = t("valBackupKeep");
  const keepRow = retRow({
    label: keepLabel, hint: t("backupKeepHint"), asTip: true, hintId: keepHintId, extraClass: "backup-keep-row", settingRow: "backup-keep",
    side: retStepper({ key: "backupKeep", min: 1, max: 50, label: keepLabel, hintId: keepHintId, save: saveKey("backupKeep"), onValue: track("backupKeep"), after: rerender }),
  });

  const gfsBlock = document.createElement("div");
  gfsBlock.className = "ret-switch";
  const gfsHint = document.createElement("p");
  gfsHint.className = "sr-only";
  gfsHint.id = nextHintId();
  gfsHint.textContent = t("tipBackupGfs");
  gfsBlock.title = gfsHint.textContent;
  gfsRow.querySelector("input")?.setAttribute("aria-describedby", gfsHint.id);
  gfsBlock.append(gfsRow, gfsHint);

  const out = [keepRow, gfsBlock];
  if (gfsOn) {
    const tiers = document.createElement("div");
    tiers.className = "backup-tier-grid ret-sub";
    tiers.title = t("backupTierHint");
    for (const tier of TIERS) {
      const label = unitWord(tier.unit);
      tiers.append(retRow({
        label, settingRow: tier.dataKey, extraClass: "ret-tier",
        side: retStepper({ key: tier.key, min: 0, max: tier.max, label, save: saveKey(tier.key), onValue: track(tier.key), after: rerender }),
      }));
    }
    out.push(tiers);
  }
  sync();
  out.push(summary);
  return out;
}

// ---- Other data ----

// What the current value of a data row means in one plain line.
export function dataHint(row, v) {
  if (row.wording === "count") return fillText(t("retentionHintCount"), { n: localeNum(v) });
  if (row.wording === "minutes") return fillText(t("retentionHintAge"), { x: fmtUnit(v, "minute", LANG, 0, "long") });
  if (v <= 0) return t("retentionHintNever");
  return fillText(t("retentionHintAge"), { x: fmtUnit(v, row.wording === "hours" ? "hour" : "day", LANG, 0, "long") });
}

// The stepper range of a count row and the step of its arrows (the copy history spans up to
// a million, so its arrows move in tens).
export function countRange(cfg) {
  const min = cfg.stops ? cfg.stops[0] : cfg.min;
  const max = cfg.stops ? cfg.stops.at(-1) : cfg.max;
  const step = cfg.step ?? 10;
  return { min, max, step, bigStep: step * 10 };
}
