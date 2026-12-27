// Expert menu: the reset button and the row builders for switches, values and selects.
import { errToast, EXPERT_ACTIONS, flagState, ICON_UNDO, invoke, LANG, putIcon, settings, shipsOn, failToast, t, txt, val } from "./core.js";
import { EXPERT_SELECTS, EXPERT_TIP_SET, EXPERT_VALUES, flagLabelKey, GRID_DOM_VALUES, SELECT_CUSTOM_MAX, SELECT_CUSTOM_MIN, TILE_DOM_FLAGS } from "./expertConfig.js";
import { confirmDialog } from "./dialog.js";
import { renderGrid, renderViews } from "./views.js";
import { fitAllTiles } from "./tiles.js";
import { offerClipInboxCleanup } from "./journal.js";
import { attachSelectPicker } from "./selectpop.js";
import { unroll, unrollAll, unrollBox } from "./motion.js";
import { refitPopover } from "./popover.js";
import { ffmpegDownloadActive, fmtUnit, fmtUnitName, sizeUnit } from "./floatShared.js";
import { fillScaleSelect } from "./settingsPanel.js";
import { tellShadowedHotkeys } from "./hotkeys.js";
import { foldExpertRows, renderExpert } from "./expertMenu.js";
import { EXPERT_DROPDOWNS, EXPERT_PATHS, GATING_FLAGS, applyFlags, applyValues } from "./expertMenuRegistry.js";
import { ensureFfmpegStatusChecked, EXPERT_COLORS, ffmpegAvailable } from "./expertMenuLive.js";
import { expertOnlyChanged, expertQuery, isRowChanged } from "./expertMenuControls.js";

// Attach the tooltip for `key` to a rendered expert row, if one is defined.
export function withTip(row, key) {
  if (!EXPERT_TIP_SET.has(key)) return row;
  const tipKey = `tip${key[0].toUpperCase()}${key.slice(1)}`;
  const tip = t(tipKey);
  // t() falls back to the key name itself, so never show a raw "tipFoo" as a tooltip.
  if (tip && tip !== tipKey) row.title = tip; // hover engine themes any [title]
  return row;
}

// A small per-row undo icon, visible only while this row differs from its default: resets just
// this one key, using the same isRowChanged() diff as the group reset and the per-key commands
// resetExpertGroup() uses. No confirmation, since one click back is reversible. `after` lets a
// caller outside the main expert menu (the backup/statistics panels) redraw itself instead of
// renderExpert(). Always built and shown/hidden through a class, so a value changed without a
// menu rebuild (a dragged slider, a flipped switch) still gets its reset button live;
// syncRowReset() flips it.
export function rowResetBtn(kind, key, after) {
  const btn = document.createElement("button");
  btn.type = "button";
  btn.className = "expert-row-reset";
  btn.dataset.expertKind = kind;
  btn.dataset.expertKey = key;
  btn.classList.toggle("hidden", !isRowChanged(kind, key));
  const label = t("expertResetOne");
  btn.title = label;
  btn.setAttribute("aria-label", label);
  putIcon(btn, ICON_UNDO);
  btn.addEventListener("click", (e) => {
    e.preventDefault();
    e.stopPropagation();
    resetOneExpertValue(kind, key, after);
  });
  return btn;
}
// A label hands clicks on its text to its first labelable child, which is the reset button when the
// row has one, hidden or not. Naming the control keeps those clicks on the switch or list.
let labelledSeq = 0;
export function labelControl(label, control) {
  control.id = `setting-control-${++labelledSeq}`;
  label.htmlFor = control.id;
}
// Re-checks one row's changed-from-default state and flips its already-built
// reset button in place: no menu rebuild, so scroll position/focus survive.
// A no-op if that row isn't on screen right now (row list is filtered, or a
// renderExpert() elsewhere already replaced it), which is fine either way. Every copy of the row
// is flipped: the expert menu and the dictation quick menu can hold the same key at once. The
// category reset buttons follow, since this change can be the first or the last one of a category.
export function syncRowReset(kind, key) {
  const changed = isRowChanged(kind, key);
  for (const btn of document.querySelectorAll(`.expert-row-reset[data-expert-kind="${kind}"][data-expert-key="${key}"]`)) {
    btn.classList.toggle("hidden", !changed);
  }
  for (const btn of document.querySelectorAll(".expert-group-reset")) btn.syncGroupReset?.();
}
// What a flag write owes beyond the write itself, shared by the row's switch, the per-row reset
// and the category reset: the message for a refused write and the offer to
// clear the clipboard inbox once its watcher is off.
export async function afterFlagWrite(key, enabled, accepted, err) {
  if (!accepted) {
    const msg = String(err);
    if (msg.startsWith("sync-backup-failed")) failToast(t("syncBackupFailed"));
    else if (msg.startsWith("sync-write-failed")) failToast(t("syncWriteFailed"));
    else if (msg === "save-failed") failToast(t("persistFailed"));
    else errToast(err);
    return;
  }
  if (key === "clipWatcher" && !enabled) await offerClipInboxCleanup();
  if (enabled) tellShadowedHotkeys(key);
}

// What a value write owes beyond the write: the settings dialog's scale select shows the new
// scale, and the grid's relock refetch is timed from the old secret timeout, so a render asks the
// backend again. `rerender` is off for a caller that renders the grid itself afterwards.
export async function afterValueWrite(key, rerender = true) {
  if (key === "uiScale") fillScaleSelect("ui-scale", "uiScale");
  if (key === "secretTimeoutMin" && rerender) await renderGrid(true);
}

export async function resetOneExpertValue(kind, key, after) {
  if (kind === "flags") {
    const enabled = shipsOn(key);
    const had = Object.prototype.hasOwnProperty.call(settings.ui_flags || {}, key);
    const before = settings.ui_flags?.[key];
    settings.ui_flags = { ...(settings.ui_flags || {}), [key]: enabled };
    let failure;
    try {
      await invoke("set_ui_flag", { key, enabled });
    } catch (err) {
      failure = err;
      const back = { ...(settings.ui_flags || {}) };
      if (had) back[key] = before; else delete back[key];
      settings.ui_flags = back;
    }
    applyFlags();
    await afterFlagWrite(key, enabled, failure === undefined, failure);
    renderViews();
    if (TILE_DOM_FLAGS.has(key)) await renderGrid(true); else fitAllTiles();
  } else if (kind === "values" || kind === "selects") {
    const cfg = EXPERT_VALUES[key] || EXPERT_SELECTS[key];
    const had = Object.prototype.hasOwnProperty.call(settings.ui_values || {}, key);
    const before = settings.ui_values?.[key];
    settings.ui_values = { ...(settings.ui_values || {}), [key]: cfg.def };
    try {
      await invoke("set_ui_value", { key, value: cfg.def });
    } catch (err) {
      const back = { ...(settings.ui_values || {}) };
      if (had) back[key] = before; else delete back[key];
      settings.ui_values = back;
      errToast(err);
    }
    applyValues();
    await refreshTiles(key);
    await afterValueWrite(key);
  } else if (kind === "dropdowns") {
    const cfg = EXPERT_DROPDOWNS[key];
    await cfg.set(cfg.def);
  } else if (kind === "paths") {
    EXPERT_PATHS[key].onReset(); // already re-renders itself
    return;
  }
  // A window that redraws itself leaves the expert row underneath to be brought along.
  if (!after) renderExpert();
  else {
    if (kind === "flags") {
      syncFlagSwitches(key);
      syncRowReset("flags", key);
    }
    after();
  }
}

// What a row needs beyond its declared gate: the note in the tile tooltip needs tooltips at all.
export const rowBlocked = (key) => (key === "notesInTooltip" || key === "notesTipLen") && !flagState("tooltipsEnabled");
// A row that is built hidden, because the choice made elsewhere leaves it nothing to act on:
// the quality slider is JPEG only, the microphone belongs to the local speech engine.
export const rowIdle = (key) => (key === "snipSaveQuality" && txt("screenshotFormat") !== "jpeg")
  || (key === "voiceMic" && txt("voiceEngine") !== "whisper");

// Every copy of a switch on screen (the expert menu, the dictation quick menu, the model window)
// follows the stored state after a write, and a window that shows the effect hears about it.
function syncFlagSwitches(key) {
  for (const sw of document.querySelectorAll(`[data-setting-row="${key}"] > input.switch`)) sw.checked = flagState(key);
  document.dispatchEvent(new CustomEvent("flag-written", { detail: { key } }));
}

// `after` is handed to the row's reset button: a menu outside the expert menu (the dictation quick
// menu) redraws itself there instead of the expert menu.
export function flagRow(key, after) {
  const row = document.createElement("label");
  row.className = "field switch-field";
  row.dataset.settingRow = key; // same jump-to-setting hook as valueRow
  withTip(row, key);
  const span = document.createElement("span");
  span.textContent = t(flagLabelKey(key));
  row.append(span);
  // Features that ship OFF get a small badge so it is clear which settings are additions beyond
  // the standard configuration. Read from the shipped default, so a brand that turns a feature
  // off is labelled correctly too.
  if (!shipsOn(key)) {
    const badge = document.createElement("span");
    badge.className = "default-off-badge";
    badge.title = t("defaultOff");
    badge.setAttribute("role", "img");
    badge.setAttribute("aria-label", t("defaultOff"));
    row.append(badge);
  }
  const input = document.createElement("input");
  input.type = "checkbox";
  input.className = "switch";
  input.checked = flagState(key);
  labelControl(row, input);
  input.addEventListener("change", async () => {
    const enabled = input.checked;
    // Turning sync on starts writing every text prompt as a plain-text .md file
    // next to the encrypted DB: say so before it happens, not just in the help doc.
    if (key === "promptSync" && enabled) {
      const ok = await confirmDialog({
        title: t(flagLabelKey(key)),
        message: t("syncPlaintextConfirm"),
        confirmLabel: t("syncPlaintextConfirmOk"),
      });
      if (!ok) { input.checked = false; return; }
    }
    settings.ui_flags = { ...(settings.ui_flags || {}), [key]: enabled };
    let failure;
    try {
      await invoke("set_ui_flag", { key, enabled });
    } catch (err) {
      failure = err;
      // The backend refused to switch the feature on (e.g. prompt sync whose safety backup or first
      // folder write failed) and left the flag off; the switch has to follow, since a checkbox
      // showing a state the store lacks is worse than the error.
      settings.ui_flags = { ...(settings.ui_flags || {}), [key]: !enabled };
      input.checked = !enabled;
    }
    applyFlags();
    syncFlagSwitches(key);
    await afterFlagWrite(key, enabled, failure === undefined, failure);
    // "only changed" must recompute after every flag, not just gating ones: the row set depends on
    // this flag's own value.
    // Colour rows are read here, not into GATING_FLAGS: that module and theirs load each other.
    const gatesColor = Object.values(EXPERT_COLORS).some((c) => c.gate === key);
    syncRowReset("flags", key); // reset icon must not wait for an unrelated rebuild, nor stay stale in a second menu
    if (expertOnlyChanged) renderExpert();
    else if (GATING_FLAGS.has(key) || gatesColor) foldExpertRows();
    renderViews();
    // Only these flags change what a tile contains; the rest are body classes,
    // so a full grid rebuild (and its flash) is unnecessary.
    if (TILE_DOM_FLAGS.has(key)) await renderGrid(true);
    else fitAllTiles();
  });
  const resetBtn = rowResetBtn("flags", key, after);
  if (resetBtn) row.append(resetBtn);
  row.append(input);
  return row;
}

// Re-fit the tile text to the new box size without touching the DOM.
export const refreshTiles = (key) => {
  // A view tab paints its ink as an inline style, so it needs its own
  // re-render: no CSS var carries the ink rule.
  if (key === "inkHaloStrength") renderViews();
  return GRID_DOM_VALUES.has(key) ? renderGrid(true) : (fitAllTiles(), undefined);
};

// Live slider preview: reflect the value visually while dragging (CSS vars + at most
// one refit per frame), then persist it on release.
export let liveRenderQueued = false;
// offAtZero value -> was it above 0 when the current drag began. A drag writes the
// value live, so commitValue() could not tell otherwise whether it crossed zero.
export const offAtZeroWas = {};
// The stored value a drag started from: previewValue overwrites it live, and a refused
// write has to put this one back, not the last dragged position.
const valueBeforeDrag = {};
export function previewValue(key, value) {
  if (EXPERT_VALUES[key]?.offAtZero && !(key in offAtZeroWas)) offAtZeroWas[key] = val(key) > 0;
  if (!(key in valueBeforeDrag)) valueBeforeDrag[key] = (settings.ui_values || {})[key];
  settings.ui_values = { ...(settings.ui_values || {}), [key]: value };
  applyValues();
  if (liveRenderQueued) return;
  liveRenderQueued = true;
  requestAnimationFrame(() => { liveRenderQueued = false; refreshTiles(key); });
}
export async function commitValue(key, value) {
  const before = key in valueBeforeDrag ? valueBeforeDrag[key] : (settings.ui_values || {})[key];
  delete valueBeforeDrag[key];
  const wasOn = key in offAtZeroWas ? offAtZeroWas[key] : val(key) > 0;
  delete offAtZeroWas[key];
  settings.ui_values = { ...(settings.ui_values || {}), [key]: value };
  let failed = false;
  try { await invoke("set_ui_value", { key, value }); } catch (err) {
    errToast(err);
    // The backend kept the old value: show that one again.
    failed = true;
    const kept = { ...settings.ui_values };
    if (before === undefined) delete kept[key]; else kept[key] = before;
    settings.ui_values = kept;
  }
  applyValues();
  await refreshTiles(key);
  await afterValueWrite(key);
  // Fires once on release, not per drag frame: same "no flash mid-drag" reason
  // previewValue() never calls this, safe to rebuild the (possibly filtered) list here.
  // An off-at-zero value that crossed zero opens or closes the rows gated on it.
  const crossedZero = EXPERT_VALUES[key]?.offAtZero && wasOn !== (val(key) > 0);
  if (failed || expertOnlyChanged || crossedZero) renderExpert();
  syncRowReset("values", key); // reset icon must not wait for an unrelated rebuild, nor stay stale in a second menu
}

// Config unit abbreviation to the Intl unit it stands for.
const unitText = (cfg) => (cfg.unit === "MB" ? sizeUnit("MB", LANG) : cfg.unit);
const TIME_UNITS = { d: "day", h: "hour", min: "minute" };

// How a number reads on its row. The stored value never changes, only the text:
// milliseconds show as seconds.
// A 0-stop can carry a special label (e.g. auto-advance "unlimited") instead of "0 min".
export function formatValue(cfg, v) {
  if (v === 0 && cfg.zeroLabel) return t(cfg.zeroLabel);
  const nf = (opts) => new Intl.NumberFormat(LANG, opts);
  // Seconds that read as minutes from one minute on: "45 s", "1 min 30 s", "10 min".
  if (cfg.display === "secmin" && v >= 60) {
    const m = Math.floor(v / 60), s = v % 60;
    return s ? `${fmtUnit(m, "minute", LANG)} ${fmtUnit(s, "second", LANG)}` : fmtUnit(m, "minute", LANG);
  }
  // seconds keep the SI symbol, which reads the same in every language
  if (cfg.unit === "ms") return `${nf({ minimumFractionDigits: 0, maximumFractionDigits: (cfg.step ?? 100) < 100 ? 2 : 1 }).format(v / 1000)} s`;
  const timeUnit = TIME_UNITS[cfg.unit];
  if (timeUnit) return fmtUnit(v, timeUnit, LANG, 2);
  // One style for every unit: number, space, unit; percent, the times sign and a per-minute rate hug the number.
  return `${v}${cfg.unit && !/^[%×]$|^\//.test(cfg.unit) ? " " : ""}${unitText(cfg)}`;
}

export function valueRow(key, after) {
  const cfg = EXPERT_VALUES[key];
  const fmt = (v) => formatValue(cfg, v);
  const row = document.createElement("div");
  row.className = "field value-field";
  // A stable hook a caller elsewhere (the retention overview's jump-to-setting
  // button, so far) can scroll to and flash without re-deriving DOM structure.
  row.dataset.settingRow = key;
  withTip(row, key);
  const head = document.createElement("div");
  head.className = "value-head";
  const span = document.createElement("span");
  span.textContent = t(cfg.label);
  const out = document.createElement("span");
  out.className = "value-out";
  const slider = document.createElement("input");
  slider.type = "range";
  slider.className = "value-range";
  slider.setAttribute("aria-label", span.textContent);
  // A `stops` list drives a stepped slider (e.g. history length up to a million,
  // coarser as it climbs); everything else is a plain min/max/step slider.
  const cur = cfg.stops
    ? () => cfg.stops[Number(slider.value)]
    : () => Number(slider.value);
  const show = cfg.stops ? (v) => (cfg.unit ? fmt(v) : String(v)) : fmt;
  // Puts the slider and its readout on the stored value; also what resyncValue reruns when
  // another control writes this value (recQuality re-suggests recBitrateKbps).
  const showStored = () => {
    if (cfg.stops) {
      const idx = cfg.stops.findIndex((s) => s >= val(key));
      slider.value = idx < 0 ? cfg.stops.length - 1 : idx;
    } else {
      slider.value = val(key);
    }
    out.textContent = show(cur());
  };
  if (cfg.stops) {
    slider.min = 0;
    slider.max = cfg.stops.length - 1;
    slider.step = 1;
  } else {
    slider.min = cfg.min;
    slider.max = cfg.max;
    slider.step = cfg.step;
  }
  showStored();
  row.resyncValue = showStored;
  slider.addEventListener("input", () => { out.textContent = show(cur()); previewValue(key, cur()); });
  slider.addEventListener("change", () => commitValue(key, cur()));
  // .value-head is `justify-content: space-between` over exactly two children;
  // a 3rd sibling would misplace, so the reset icon joins `out` in one flex group.
  const right = document.createElement("span");
  right.className = "value-head-right";
  right.append(out);
  const resetBtn = rowResetBtn("values", key, after);
  if (resetBtn) right.append(resetBtn);
  head.append(span, right);
  row.append(head, slider);
  // The quality slider is JPEG-only (every other screenshot format is lossless, see
  // encode_screenshot in capture.rs). dropdownRow's change handler toggles this row when
  // screenshotFormat changes, so it needs no listener of its own.
  if (key === "snipSaveQuality") row.classList.toggle("hidden", rowIdle(key));
  return row;
}

// A preset dropdown (e.g. 1d/3d/7d/30d) plus a free-entry "custom" option.
export function selectRow(key) {
  const cfg = EXPERT_SELECTS[key];
  const cur = Number.isFinite(settings.ui_values?.[key]) ? settings.ui_values[key] : cfg.def;
  const row = document.createElement("div");
  row.className = "field value-field expert-dropdown-row"; // label left of the dropdown
  row.dataset.settingRow = key; // same jump-to-setting hook as valueRow
  withTip(row, key);
  const head = document.createElement("div");
  head.className = "value-head";
  const span = document.createElement("span");
  span.textContent = t(cfg.label);
  head.appendChild(span);
  const resetBtn = rowResetBtn("selects", key);
  if (resetBtn) head.appendChild(resetBtn);
  const sel = document.createElement("select");
  sel.className = "modal-input expert-select";
  sel.setAttribute("aria-label", span.textContent);
  for (const o of cfg.options) {
    const opt = document.createElement("option");
    opt.value = String(o);
    // A 0-stop can carry a special label (e.g. retention "∞ forever") instead of "0d".
    opt.textContent = formatValue(cfg, o);
    sel.appendChild(opt);
  }
  const customOpt = document.createElement("option");
  customOpt.value = "custom";
  customOpt.textContent = t("valCustom");
  sel.appendChild(customOpt);
  const num = document.createElement("input");
  num.type = "number";
  num.min = SELECT_CUSTOM_MIN;
  num.max = SELECT_CUSTOM_MAX;
  num.className = "modal-input expert-num";
  num.setAttribute("aria-label", span.textContent);
  // The presets show their unit ("7d", "24h") on the option, but the free-entry field holds only
  // the number, so the unit sits beside it: otherwise a typed value looks unit-less and invites
  // typing the unit into it, which a number input silently discards.
  const unit = document.createElement("span");
  unit.className = "expert-num-unit";
  // Written the way the presets beside it are, in the UI language, and agreeing with the count.
  const setUnit = (n) => { unit.textContent = TIME_UNITS[cfg.unit] ? fmtUnitName(n, TIME_UNITS[cfg.unit], LANG) : unitText(cfg); };
  setUnit(cur);
  const isPreset = cfg.options.includes(cur);
  sel.value = isPreset ? String(cur) : "custom";
  num.value = cur;
  num.classList.toggle("hidden", isPreset);
  unit.classList.toggle("hidden", isPreset);
  attachSelectPicker(sel); // themed popup instead of the native OS dropdown
  // The field and its unit come and go with the choice; the row takes its new height softly.
  const showNum = (shows) => {
    if (num.classList.contains("hidden") !== shows) return;
    unrollBox(row, () => { for (const el of [num, unit]) el.classList.toggle("hidden", !shows); });
  };
  // Show what the store really holds: the select, the number field and its unit.
  const resync = () => {
    const now = Number.isFinite(settings.ui_values?.[key]) ? settings.ui_values[key] : cfg.def;
    const preset = cfg.options.includes(now);
    sel.value = preset ? String(now) : "custom";
    num.value = now;
    setUnit(now);
    showNum(!preset);
  };
  // A refused write puts the previous value back and resyncs the controls.
  const persist = async (value) => {
    const had = Object.prototype.hasOwnProperty.call(settings.ui_values || {}, key);
    const before = settings.ui_values?.[key];
    settings.ui_values = { ...(settings.ui_values || {}), [key]: value };
    try {
      await invoke("set_ui_value", { key, value });
    } catch (err) {
      const back = { ...(settings.ui_values || {}) };
      if (had) back[key] = before; else delete back[key];
      settings.ui_values = back;
      errToast(err);
      resync();
    }
  };
  // Only after the write answered: a refused one is put back into the row still on screen.
  const written = () => {
    syncRowReset("selects", key);
    if (expertOnlyChanged) renderExpert();
  };
  sel.addEventListener("change", () => {
    if (sel.value === "custom") {
      showNum(true);
      // Nothing is stored before a number is entered: a guessed one could delete data at once.
      if (Number(num.value) < SELECT_CUSTOM_MIN) num.value = "";
      num.focus();
    } else {
      showNum(false);
      persist(Number(sel.value)).then(written);
    }
  });
  num.addEventListener("blur", () => {
    if (num.value === "" || Number(num.value) === settings.ui_values?.[key]) resync();
  });
  num.addEventListener("change", () => {
    if (num.value === "") return; // blur shows the stored value again
    // A typed 0 means the 0 preset ("forever") where there is one, never the smallest number.
    const typed = Math.round(Number(num.value)); // the backend stores whole numbers only
    const zero = Number(num.value) === 0 && cfg.options.includes(0);
    const v = zero ? 0 : Math.max(SELECT_CUSTOM_MIN, Math.min(SELECT_CUSTOM_MAX, typed));
    num.value = v;
    setUnit(v);
    persist(v).then(written);
  });
  row.append(head, sel, num, unit);
  return row;
}

// A plain value/font dropdown (no custom entry), like the settings selects.
export function dropdownRow(key, after) {
  const cfg = EXPERT_DROPDOWNS[key];
  const row = document.createElement("div");
  row.className = "field value-field expert-dropdown-row"; // label left of the dropdown
  row.dataset.settingRow = key; // same jump-to-setting hook as valueRow
  withTip(row, key);
  const head = document.createElement("div");
  head.className = "value-head";
  const span = document.createElement("span");
  span.textContent = t(cfg.label);
  head.appendChild(span);
  const resetBtn = rowResetBtn("dropdowns", key, after);
  if (resetBtn) head.appendChild(resetBtn);
  const sel = document.createElement("select");
  sel.className = "modal-input expert-select";
  sel.setAttribute("aria-label", span.textContent);
  for (const [value, lbl, stack] of cfg.options()) {
    const o = document.createElement("option");
    o.value = value;
    o.textContent = lbl;
    if (stack) o.style.fontFamily = stack;
    if (cfg.disabled?.(value)) o.disabled = true;
    sel.appendChild(o);
  }
  sel.value = cfg.get();
  sel.addEventListener("change", async () => {
    await cfg.set(sel.value);
    // A setter may decline the picked value; resync so the select never shows a choice that did
    // not take effect (a no-op when get() already reports what set() wrote).
    sel.value = cfg.get();
    // The JPEG-only quality slider follows the format without rebuilding the menu.
    if (key === "screenshotFormat") {
      const quality = document.querySelector('[data-setting-row="snipSaveQuality"]');
      if (quality) unroll(quality, cfg.get() === "jpeg");
    }
    // The microphone choice and the model manager belong to the local engine only; both the
    // expert menu and the dictation button's quick menu may show them.
    if (key === "voiceEngine") {
      const local = cfg.get() === "whisper";
      const parts = document.querySelectorAll('[data-setting-row="voiceMic"], .voice-pop [data-setting-row="whisperGpu"], .voice-pop-models');
      unrollAll([...parts].map((el) => ({ el, open: local })));
    }
    // A search leaves an idle row out altogether, so there is nothing to unfold: draw again.
    if (expertOnlyChanged || (expertQuery && (key === "screenshotFormat" || key === "voiceEngine"))) renderExpert();
    syncRowReset("dropdowns", key); // reset icon must not wait for an unrelated rebuild, nor stay stale in a second menu
    // Last: the reset icon makes its row taller.
    const pop = sel.closest(".voice-pop");
    if (pop) refitPopover(pop);
  });
  attachSelectPicker(sel); // themed popup instead of the native OS dropdown
  row.append(head, sel);
  if (key === "recQuality" || key === "recFormat") row.appendChild(recFfmpegHintEl(key, sel));
  const hintText = cfg.hint?.();
  if (hintText) {
    const hint = document.createElement("div");
    hint.className = "expert-row-hint";
    hint.textContent = hintText;
    row.appendChild(hint);
  }
  if (key === "voiceMic") row.classList.toggle("hidden", rowIdle(key));
  return row;
}

// The ffmpeg download writes its progress into a button, but every expert-menu redraw replaces
// the buttons. Progress therefore goes through this stand-in, which keeps the last label and
// mirrors it onto every live download button; a freshly built button picks it up through
// adoptFfmpegButton, so the progress and the cancel click survive a redraw.
export const ffmpegBtn = { text: "", title: "", attrs: new Map(), live: new Set() };
function eachLiveFfmpegBtn(fn) {
  for (const b of ffmpegBtn.live) {
    if (b.isConnected) fn(b); else ffmpegBtn.live.delete(b);
  }
}
export const ffmpegBtnProxy = {
  get textContent() { return ffmpegBtn.text; },
  set textContent(v) { ffmpegBtn.text = v; eachLiveFfmpegBtn((b) => { b.textContent = v; }); },
  get title() { return ffmpegBtn.title; },
  set title(v) { ffmpegBtn.title = v; eachLiveFfmpegBtn((b) => { b.title = v; }); },
  setAttribute(k, v) { ffmpegBtn.attrs.set(k, v); eachLiveFfmpegBtn((b) => b.setAttribute(k, v)); },
  removeAttribute(k) { ffmpegBtn.attrs.delete(k); eachLiveFfmpegBtn((b) => b.removeAttribute(k)); },
};
export function adoptFfmpegButton(btn) {
  if (!ffmpegDownloadActive() || !ffmpegBtn.attrs.has("role")) return;
  ffmpegBtn.live.add(btn);
  btn.textContent = ffmpegBtn.text;
  btn.title = ffmpegBtn.title;
  for (const [k, v] of ffmpegBtn.attrs) btn.setAttribute(k, v);
}

// The reason line under recQuality/recFormat: the GIF format's fixed 30s cap (always shown)
// and, when ffmpeg is missing, why the picked step/format cannot be produced plus an inline
// offer to fetch it, on the control itself and not only in the help.
export function recFfmpegHintEl(key, sel) {
  const hint = document.createElement("div");
  hint.className = "expert-row-hint";
  const update = () => {
    ensureFfmpegStatusChecked();
    const v = sel.value;
    const needsFfmpeg = key === "recQuality" ? v === "lossless" : v !== "mp4";
    const parts = [];
    if (key === "recFormat" && v === "gif") parts.push(t("recFormatGifHint"));
    if (key === "recQuality" && v === "lossless") parts.push(t("recQualityLosslessHint"));
    if (needsFfmpeg && ffmpegAvailable === false) parts.push(t("recFfmpegMissingHint"));
    hint.classList.toggle("hidden", parts.length === 0);
    hint.replaceChildren(document.createTextNode(parts.join(" ")));
    if (needsFfmpeg && ffmpegAvailable === false) {
      const btn = document.createElement("button");
      btn.type = "button";
      btn.className = "ghost-btn expert-row-hint-btn";
      btn.textContent = t("ffmpegOfferConfirm");
      btn.dataset.action = "ffmpeg-download";
      btn.addEventListener("click", () => EXPERT_ACTIONS["ffmpeg-download"]?.(btn));
      adoptFfmpegButton(btn);
      hint.appendChild(btn);
    }
  };
  update();
  sel.addEventListener("change", update);
  return hint;
}
