// Expert menu: the changed-row filter, palette, colour and hotkey rows and the category lookups.
import { $, assignPrompts, assignSettings, COLORS, DEFAULT_COLORS, errToast, flagState, HEX_RE, ICON_UNDO, invoke, openColorPop, PALETTE_LEN, putIcon, settings, settingsEl, shipsOn, failToast, t, val } from "./core.js";
import { unrollBox } from "./motion.js";
import { holdScroll } from "./expertColumns.js";
import { EXPERT_SELECTS, EXPERT_TABS, EXPERT_VALUES, groupFlags, SETTINGS_AREA_LABEL } from "./expertConfig.js";
import { renderGrid, renderViews, writeState } from "./views.js";
import { hideOpenLibrary } from "./libraryList.js";
import { loadPalette, refreshColorUI } from "./theme.js";
import { hotkeyClearX } from "./windowChrome.js";
import { bindHotkeyField, commitRecPauseHotkey, commitRecStopHotkey, hotkeyMessage, prettyAccel } from "./hotkeys.js";
import { flashSettingsRow, openSettingsDirectoryEntry } from "./settingsSearch.js";
import { renderExpert, showSettingsPage } from "./expertMenu.js";
import { EXPERT_DROPDOWNS, EXPERT_PATHS, persistUiText } from "./expertMenuRegistry.js";
import { syncRowReset, withTip } from "./expertMenuRows.js";
import { EXPERT_COLORS } from "./expertMenuLive.js";

export let expertTab = 0;
export let expertQuery = ""; // expert-menu search filter
export let expertOnlyChanged = false; // hide every row still at its default
// Rows shown as changed in the current "only changed" view (`kind:key`). A row reset
// while the view is open stays until the view changes, so it does not vanish under the
// pointer; every view change clears the set.
export const expertShownChanged = new Set();
export function keepChangedRow(kind, key, changed, shownSet) {
  const id = `${kind}:${key}`;
  if (!changed && !shownSet.has(id)) return false;
  shownSet.add(id);
  return true;
}
// The filter is a pill whose checkbox is visually hidden, so the "on" look is a
// class rather than :checked (:has() is avoided project-wide, see the .media-hover note in main.css).
export const syncOnlyChangedChip = () =>
  $("expert-only-changed-chip")?.classList.toggle("active", expertOnlyChanged);
// Does this row differ from its shipped default? Actions and the colour palette
// have no single "default value" to diff against, so they are excluded up in
// renderExpert() instead of handled here.
export function isRowChanged(kind, key) {
  if (kind === "flags") return flagState(key) !== shipsOn(key);
  if (kind === "values" || kind === "selects") {
    const cfg = EXPERT_VALUES[key] || EXPERT_SELECTS[key];
    return val(key) !== cfg.def;
  }
  if (kind === "dropdowns") {
    const cfg = EXPERT_DROPDOWNS[key];
    return cfg.def !== undefined && cfg.get() !== cfg.def;
  }
  if (kind === "paths") {
    // Only a path with a "reset to default" button (screenshotDir, syncDir) has a
    // default to diff against: dataDir is always "current", never changed from
    // anything. A stored value equal to the (computed) default is unchanged:
    // picking exactly the default folder must not mark the row as changed.
    const cfg = EXPERT_PATHS[key];
    if (!cfg.onReset || !cfg.def) return false;
    const stored = settings.ui_texts?.[key] || "";
    return !!stored && stored !== cfg.def();
  }
  if (kind === "colors") {
    const stored = settings.ui_texts?.[key] || "";
    const { def } = EXPERT_COLORS[key];
    return HEX_RE.test(stored) && stored !== (typeof def === "function" ? def() : def);
  }
  return false;
}
// Editable default-color palette: one themed color picker per hue + reset.
export function paletteRow() {
  const row = document.createElement("div");
  row.className = "field palette-field";
  const grid = document.createElement("div");
  grid.className = "palette-grid";
  const cur = COLORS.slice(1);
  const hues = [];
  for (let i = 0; i < PALETTE_LEN; i++) {
    hues.push(HEX_RE.test(cur[i]) ? cur[i] : DEFAULT_COLORS[i + 1]);
    const c = document.createElement("button");
    c.type = "button";
    c.className = "palette-swatch";
    const paint = (hex) => { c.style.background = hex; c.title = hex; };
    paint(hues[i]);
    c.setAttribute("aria-label", t("paletteSlot").replace("{n}", () => String(i + 1)));
    c.addEventListener("click", () => openColorPop(c, hues[i], (hex) => {
      hues[i] = hex;
      paint(hex);
      queuePaletteSave(hues.slice());
    }));
    grid.appendChild(c);
  }
  // Only show it while a hue actually differs from DEFAULT_COLORS: same rule
  // as every other row's rowResetBtn(), the palette just has no single key to diff.
  const changed = cur.some((c, i) => (HEX_RE.test(c) ? c : DEFAULT_COLORS[i + 1]) !== DEFAULT_COLORS[i + 1]);
  if (changed) {
    const reset = document.createElement("button");
    reset.type = "button";
    reset.className = "ghost-btn palette-reset";
    reset.textContent = t("paletteReset");
    reset.addEventListener("click", () => queuePaletteSave(null));
    row.append(grid, reset);
  } else {
    row.append(grid);
  }
  return row;
}

// A picker drag reports a colour on every pointer move. Saves run one after the other, and a
// colour that arrives while one runs replaces any waiting one, so a drag costs a few saves
// (each with its own remap) instead of one per frame, and a slow answer can never put an older
// palette back over a newer one. Resolves when the queue has drained.
let paletteSaving = null;
let paletteQueued; // undefined = nothing waiting, null = reset to defaults
export function queuePaletteSave(colors) {
  paletteQueued = colors;
  if (paletteSaving) return paletteSaving;
  paletteSaving = (async () => {
    try {
      while (paletteQueued !== undefined) {
        const next = paletteQueued;
        paletteQueued = undefined;
        try { await savePalette(next); } catch (e) { errToast(e); }
      }
    } finally {
      paletteSaving = null;
    }
  })();
  return paletteSaving;
}

// Persist the palette (null = reset to defaults), remap every saved prompt/view
// color from the old hue to the new one, and refresh every colour surface live.
export async function savePalette(colors) {
  const oldHues = COLORS.slice(1);
  const value = colors ? JSON.stringify(colors) : "";
  const texts = settings.ui_texts || {};
  const had = Object.prototype.hasOwnProperty.call(texts, "palette");
  const before = texts.palette;
  settings.ui_texts = { ...texts, palette: value };
  try {
    await invoke("set_ui_text", { key: "palette", value });
  } catch (e) {
    // The store kept the old palette: put it back and leave every saved colour alone.
    const back = { ...(settings.ui_texts || {}) };
    if (had) back.palette = before; else delete back.palette;
    settings.ui_texts = back;
    errToast(e);
    loadPalette();
    renderExpert();
    return;
  }
  loadPalette();
  await remapPaletteColors(oldHues);
  refreshColorUI();
  renderViews();
  renderExpert();
  await renderGrid(true);
}

// Moves every saved prompt, view and folder colour from the hues held before a palette change to
// the live ones. True when a hue differed, so the caller has something to redraw.
export async function remapPaletteColors(oldHues) {
  const newHues = COLORS.slice(1);
  const pairs = [];
  for (let i = 0; i < PALETTE_LEN; i++) {
    if (oldHues[i] && newHues[i] && oldHues[i] !== newHues[i]) pairs.push([oldHues[i], newHues[i]]);
  }
  if (!pairs.length) return false;
  try { await writeState(() => invoke("remap_colors", { pairs })); } catch (e) { errToast(e); }
  // Reload the caches so the grid/views reflect the remap without a restart.
  try {
    const s = await invoke("get_state");
    assignPrompts(s.prompts);
    assignSettings(s.settings);
    loadPalette();
  } catch (_) { /* keep going with the in-memory state */ }
  return true;
}

export function colorRow(key) {
  const cfg = EXPERT_COLORS[key];
  // `def` is usually a fixed hex, but snipDefaultColor's is a function that
  // reads the user's live custom palette: resolve it fresh every render.
  const defColor = typeof cfg.def === "function" ? cfg.def() : cfg.def;
  const row = document.createElement("div");
  row.className = "field value-field color-field";
  row.dataset.settingRow = key; // same jump-to-setting hook as valueRow
  const head = document.createElement("div");
  head.className = "value-head";
  const span = document.createElement("span");
  span.textContent = t(cfg.label);
  const cur = HEX_RE.test(settings.ui_texts?.[key] || "") ? settings.ui_texts[key] : defColor;
  // .value-head is space-between over exactly two children: label plus this
  // wrapper, the same reason valueRow's slider reset joins .value-out instead
  // of becoming a 3rd sibling.
  const right = document.createElement("span");
  right.className = "value-head-right";
  const swatch = document.createElement("button");
  swatch.type = "button";
  swatch.className = "color-swatch";
  swatch.style.background = cur;
  swatch.title = cur;
  const hexOut = document.createElement("span");
  hexOut.className = "value-out";
  hexOut.textContent = cur;
  let reset = null;
  const show = (hex) => {
    swatch.style.background = hex;
    swatch.title = hex;
    hexOut.textContent = hex;
    if (reset) reset.classList.toggle("hidden", hex === defColor);
  };
  // The popup picks on every pointer move: one save runs at a time and only the newest pick waits.
  let queued;
  let saving = null;
  const drain = async () => {
    try {
      while (queued !== undefined) {
        const next = queued;
        queued = undefined;
        // The store refused it: show what is stored again.
        if (!(await persistUiText(key, next)) && queued === undefined) {
          show(HEX_RE.test(settings.ui_texts?.[key] || "") ? settings.ui_texts[key] : defColor);
        }
        syncRowReset("colors", key);
      }
    } finally {
      saving = null;
    }
  };
  // `store` is "" for a reset: the default then applies and follows a later palette change.
  const setColor = (hex, store = hex) => {
    show(hex);
    queued = store;
    if (!saving) saving = drain();
    return saving;
  };
  // The live value, not the render-time one: a colour picked earlier must be where the popup restarts.
  swatch.addEventListener("click", () => openColorPop(swatch, hexOut.textContent, setColor));
  right.append(swatch, hexOut);
  reset = document.createElement("button");
  reset.type = "button";
  reset.className = "expert-row-reset";
  reset.classList.toggle("hidden", cur === defColor);
  const label = t("expertResetOne");
  reset.title = label;
  reset.setAttribute("aria-label", label);
  putIcon(reset, ICON_UNDO);
  reset.addEventListener("click", (e) => { e.preventDefault(); e.stopPropagation(); setColor(defColor, ""); });
  right.append(reset);
  head.append(span, right);
  row.appendChild(head);
  return withTip(row, key);
}

// Which EXPERT_TABS tab a value/select key lives in, so a caller outside the
// expert menu (the retention overview, so far) can open the right tab
// before flashing the row: unlike SETTINGS_DIRECTORY above, which is only
// for settings OUTSIDE the expert menu, this walks EXPERT_TABS itself.
export function expertTabIndexOf(key, kind) {
  for (let i = 0; i < EXPERT_TABS.length; i++) {
    for (const g of EXPERT_TABS[i].groups) {
      // A flag entry is a bare key or { key, gate }; the other kinds are plain keys.
      if (kind === "flags" ? groupFlags(g).some((f) => f.key === key) : (g[kind] || []).includes(key)) return i;
    }
  }
  return 0;
}

// A click on the retention overview's "go to setting" button: leave the
// backup page, open the expert menu on the right tab (query and "only
// changed" cleared so the row cannot be filtered out of view), then scroll
// it into view and flash it: same shape as openSettingsDirectoryEntry
// above, for a setting the expert search already owns.
export function jumpToExpertSetting(key, kind) {
  hideOpenLibrary();
  settingsEl.classList.remove("hidden");
  expertTab = expertTabIndexOf(key, kind);
  expertQuery = "";
  $("expert-search").value = "";
  expertOnlyChanged = false;
  expertShownChanged.clear();
  $("expert-only-changed").checked = false;
  syncOnlyChangedChip();
  // A folded category would keep the row off screen.
  const folded = expertCollapsedSet();
  const group = EXPERT_TABS[expertTab].groups.find((g) =>
    kind === "flags" ? groupFlags(g).some((f) => f.key === key) : (g[kind] || []).includes(key));
  if (group && folded.delete(group.title)) saveExpertCollapsed(folded);
  showSettingsPage("expert");
  flashSettingsRow(document.querySelector(`#settings-expert [data-setting-row="${key}"]`));
}

export function foreignHitRow(entry) {
  const row = document.createElement("button");
  row.type = "button";
  row.className = "field expert-foreign-row";
  const label = document.createElement("span");
  label.textContent = t(entry.label);
  const badge = document.createElement("span");
  badge.className = "expert-foreign-badge";
  badge.textContent = t(SETTINGS_AREA_LABEL[entry.area]);
  row.append(label, badge);
  row.addEventListener("click", () => openSettingsDirectoryEntry(entry));
  return row;
}

// Collapsed expert categories, persisted as a JSON title list in ui_texts. Unset
// (first ever open) → everything expanded; after that the stored list wins.
export function expertCollapsedSet() {
  const stored = settings.ui_texts?.expertCollapsed;
  if (stored == null) return new Set();
  try { return new Set(JSON.parse(stored)); } catch (_) { return new Set(); }
}
function saveExpertCollapsed(set) {
  const value = JSON.stringify([...set]);
  settings.ui_texts = { ...(settings.ui_texts || {}), expertCollapsed: value };
  invoke("set_ui_text", { key: "expertCollapsed", value }).catch(() => {});
}
// Collapsing is a pure CSS state, so flip the class on the section itself. Going
// through renderExpert() rebuilt the whole tab (and re-fetched the backup/stats
// panels), which flashed on every click.
export function toggleExpertGroup(title, sec, fill) {
  const set = expertCollapsedSet();
  const collapsed = !set.has(title); // the state we are switching to
  collapsed ? set.add(title) : set.delete(title);
  saveExpertCollapsed(set);
  if (!sec) { renderExpert(); return; }
  sec.querySelector(".expert-group-title-btn")?.setAttribute("aria-expanded", String(!collapsed));
  const fold = () => {
    sec.classList.toggle("collapsed", collapsed);
    if (!collapsed) fill?.(); // custom panels fill on first open
  };
  const stack = sec.closest(".expert-masonry");
  if (stack) holdScroll(stack);
  unrollBox(sec, fold);
}

// A hotkey-capture row for the expert menu itself (click the input, press a combo, like every
// other hotkey field via bindHotkeyField). Rebuilt on every renderExpert() call, so the field
// is bound fresh each time rather than once at boot.
export const HOTKEY_ROW_DEFS = {
  recStopHotkey: { slot: "recStop", current: () => settings.rec_stop_hotkey, onCommit: commitRecStopHotkey },
  recPauseHotkey: { slot: "recPause", current: () => settings.rec_pause_hotkey, onCommit: commitRecPauseHotkey },
};
// The field shows what the clear really left: a refused clear (the backend keeps the old hotkey
// registered) keeps the old text and says why.
export async function clearHotkeyField(input, def) {
  try { input.value = prettyAccel(await def.onCommit("")); } catch (err) { failToast(hotkeyMessage(String(err))); }
}
export function hotkeyRow(key, labelKey) {
  const def = HOTKEY_ROW_DEFS[key];
  const row = document.createElement("div");
  // Label above the capture field, stacked like pathRow: the expert menu's column is narrower
  // than the settings dialog's .field-inline layout, which would overflow.
  row.className = "field value-field hotkey-field";
  const head = document.createElement("div");
  head.className = "value-head";
  const span = document.createElement("span");
  span.textContent = t(labelKey);
  head.appendChild(span);
  const wrap = document.createElement("div");
  wrap.className = "hotkey-row";
  const input = document.createElement("input");
  input.className = "modal-input";
  input.type = "text";
  input.readOnly = true;
  input.placeholder = t("hotkeyPh");
  input.setAttribute("aria-label", t(labelKey));
  input.value = prettyAccel(def.current());
  wrap.append(input);
  row.append(head, wrap);
  hotkeyClearX(input, () => clearHotkeyField(input, def));
  bindHotkeyField(input, { slot: def.slot, current: def.current, onCommit: def.onCommit });
  return withTip(row, key);
}

export function assignExpertTab(v) { expertTab = v; }
export function assignExpertQuery(v) { expertQuery = v; }
export function assignExpertOnlyChanged(v) { expertOnlyChanged = v; }
