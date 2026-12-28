// Expert menu: the renderer, its rows and the live-state parts of the setting registry.
import { $, armButton, COLORS, debounced, DEFAULT_COLORS, demoActive, DISARM_MS, disarmButton, errToast, EXPERT_ACTIONS, flag, gateOpen, ICON_UNDO, invoke, putIcon, settings, settingsEl, shipsOn, showActiveTab, syncEdgeFade, t, toast } from "./core.js";
import { EXPERT_SELECTS, EXPERT_TABS, EXPERT_VALUES, FLAG_GATES, flagLabelKey, groupFlags } from "./expertConfig.js";
import { glide, unrollAll } from "./motion.js";
import { dealColumns, holdScroll, placeCard, watchColumns } from "./expertColumns.js";
import { confirmDialog } from "./dialog.js";
import { renderGrid, renderViews } from "./views.js";
import { fitAllTiles } from "./tiles.js";
import { loadPalette, refreshColorUI } from "./theme.js";
import { ffmpegDownloadActive, requestFfmpegDownload } from "./floatShared.js";
import { syncSettingsControls } from "./settingsPanel.js";
import { clearBackupPwDraft } from "./backups.js";
import { i18nHit, settingHit, SETTINGS_DIRECTORY, settingsDirectoryHit } from "./settingsSearch.js";
import { EXPERT_NOTICES, noticeRow, noticeActionRow, actionRow } from "./expertNotices.js";
import { EXPERT_DEFS, EXPERT_DROPDOWNS, EXPERT_LABEL_KEYS, EXPERT_PATHS, applyFlags, applyValues, persistUiText } from "./expertMenuRegistry.js";
import { adoptFfmpegButton, afterFlagWrite, afterValueWrite, dropdownRow, ffmpegBtn, ffmpegBtnProxy, flagRow, rowBlocked, rowIdle, selectRow, valueRow } from "./expertMenuRows.js";
import { EXPERT_COLORS, ensureVoiceInfo, assignBannerFront, assignFfmpegAvailable, assignSyncStatusAsked, bannerFront, forgetVideoFolderInfo, pathRow, refreshMics, syncBannerStack, voiceInfoReady } from "./expertMenuLive.js";
import { assignExpertOnlyChanged, assignExpertQuery, assignExpertTab, colorRow, expertCollapsedSet, expertOnlyChanged, expertQuery, expertShownChanged, expertTab, foreignHitRow, isRowChanged, keepChangedRow, paletteRow, queuePaletteSave, remapPaletteColors, syncOnlyChangedChip, toggleExpertGroup } from "./expertMenuControls.js";
import { dropPlace } from "./motion.js";
import { pushContent, pushPages, redrawPage } from "./scenes.js";
export let expertResetTimer = null;
// Rows that carry a label plus one narrow control fit two to a line; a slider needs
// the full width for its track, and anything with children must stay a full row so
// its subtree reads as one block.
export const COMPACT_KINDS = new Set(["dropdowns", "selects"]);
export const isCompactRow = (n) => COMPACT_KINDS.has(n.kind) && !n.kids.length;

// Emit one level of the row tree: runs of compact rows are paired into a two-column
// grid, everything else is a full-width row followed by its own subtree.
export function emitExpertRows(list, parent, actionById, depth) {
  const build = (n) => {
    const row = n.kind === "actions"
      ? actionRow(actionById.get(n.k))
      : { flags: flagRow, values: valueRow, selects: selectRow, dropdowns: dropdownRow, paths: pathRow, colors: colorRow }[n.kind](n.k);
    // Indent by depth: a setting unlocked by a setting that is itself unlocked sits
    // one step further in, so the chain of dependencies reads off the left edge.
    if (depth > 0) {
      row.classList.add("expert-sub");
      row.style.setProperty("--expert-depth", String(depth));
    }
    return row;
  };
  for (let i = 0; i < list.length; i++) {
    if (isCompactRow(list[i])) {
      let j = i;
      while (j < list.length && isCompactRow(list[j])) j++;
      if (j - i >= 2) {
        const cols = document.createElement("div");
        cols.className = "expert-cols";
        if (depth > 0) {
          cols.classList.add("expert-sub");
          cols.style.setProperty("--expert-depth", String(depth));
        }
        for (let x = i; x < j; x++) {
          const row = build(list[x]);
          row.classList.remove("expert-sub"); // the wrapper carries the indent
          row.style.removeProperty("--expert-depth");
          cols.appendChild(row);
        }
        parent.appendChild(cols);
        i = j - 1;
        continue;
      }
    }
    parent.appendChild(build(list[i]));
    if (list[i].kids.length) emitExpertRows(list[i].kids, parent, actionById, depth + 1);
  }
}

// The tab bar is rebuilt on every render; one observer follows the current bar.
const expertGlide = {};

// A render empties the rows and the tab bar, which destroys the focused control. These two
// hand focus over to its rebuilt twin: the active tab, or the same control of the same row
// (matched by its place among the row's controls), or of the same card when it is no row.
const FOCUSABLE = 'input, select, textarea, button, a[href], [tabindex]:not([tabindex="-1"])';
function captureExpertFocus(box, tabBar) {
  const el = document.activeElement;
  if (!el || el === document.body) return null;
  if (tabBar.contains(el)) return { tab: true };
  if (!box.contains(el)) return null;
  const row = el.closest("[data-setting-row]");
  if (row && box.contains(row)) {
    return { row: row.dataset.settingRow, at: Math.max(0, [...row.querySelectorAll(FOCUSABLE)].indexOf(el)) };
  }
  const card = el.closest(".expert-group");
  const title = card?.querySelector(".expert-group-title")?.textContent;
  if (!title) return null;
  return { card: title, at: Math.max(0, [...card.querySelectorAll(FOCUSABLE)].indexOf(el)) };
}
function restoreExpertFocus(box, tabBar, was) {
  if (!was || (document.activeElement && document.activeElement !== document.body)) return;
  let target = null;
  if (was.tab) target = tabBar.querySelector(".expert-tab.active");
  else if (was.row) {
    const row = box.querySelector('[data-setting-row="' + CSS.escape(was.row) + '"]');
    target = row && [...row.querySelectorAll(FOCUSABLE)][was.at];
  } else {
    const card = [...box.querySelectorAll(".expert-group")]
      .find((c) => c.querySelector(".expert-group-title")?.textContent === was.card);
    target = card && [...card.querySelectorAll(FOCUSABLE)][was.at];
  }
  target?.focus({ preventScroll: true });
}

const settingsBox = () => settingsEl.querySelector(":scope > .modal");
// Late answers and switches redraw the page at any moment, a change of tab on its way included.
export function renderExpert() {
  const onScreen = !$("settings-expert").classList.contains("hidden");
  redrawPage($("expert-flags"), onScreen ? settingsBox() : null, drawExpert);
}
// While a search narrows the page the dialog keeps the height it had, so the search field stays
// where it is typed into.
function keepSearchHeight(searching) {
  const box = settingsBox();
  if (!searching) box.style.minHeight = "";
  else if (!box.style.minHeight && box.offsetHeight) box.style.minHeight = `min(${box.offsetHeight}px, var(--full-modal-h))`;
}
// Builds the cards of these tabs into the stack and answers how many there are.
function fillExpertCards(stack, tabs, q) {
  const searching = q.length > 0;
  const globalView = searching || expertOnlyChanged;
  const collapsed = expertCollapsedSet();
  let shown = 0;
  for (const tab of tabs) {
    for (const group of tab.groups) {
      if (!gateOpen(group.gate)) continue;
      const groupHit = searching && i18nHit(group.title, q);
      // A row whose gating feature is off is dropped in every mode, search included:
      // a setting the user cannot act on has no business being on screen. "Only
      // changed" stacks on top: a row also needs to differ from its default.
      const keep = (kind) => (group[kind] || []).filter((k) => {
        if (!gateOpen(EXPERT_DEFS[kind]?.[k]?.gate) || rowBlocked(k)) return false;
        // A row built hidden is no hit: it would leave an empty card in a narrowed view.
        if (globalView && rowIdle(k)) return false;
        if (expertOnlyChanged && !keepChangedRow(kind, k, isRowChanged(kind, k), expertShownChanged)) return false;
        return !searching || groupHit || settingHit(k, EXPERT_LABEL_KEYS[kind](k), q);
      });
      const flags = groupFlags(group)
        .filter((f) => gateOpen(f.gate) && !rowBlocked(f.key) && (!expertOnlyChanged || keepChangedRow("flags", f.key, isRowChanged("flags", f.key), expertShownChanged)))
        .filter((f) => !searching || groupHit || settingHit(f.key, flagLabelKey(f.key), q))
        .map((f) => f.key);
      const values = keep("values");
      const selects = keep("selects");
      const dropdowns = keep("dropdowns");
      const paths = keep("paths");
      // Neither has a single "default" to diff against (a palette colour would need
      // its own per-swatch compare; an action is a button, not a value): "only
      // changed" drops both rather than showing them unconditionally.
      const palette = !expertOnlyChanged && group.palette && (!searching || groupHit || i18nHit("expGroupColors", q));
      const colors = (group.colors || [])
        .filter((k) => gateOpen(EXPERT_COLORS[k]?.gate) && (!expertOnlyChanged || keepChangedRow("colors", k, isRowChanged("colors", k), expertShownChanged)))
        .filter((k) => (!searching || groupHit || settingHit(k, EXPERT_COLORS[k]?.label, q)));
      const actions = expertOnlyChanged ? [] : (group.actions || []).filter((a) => gateOpen(a.gate) && (!searching || groupHit || i18nHit(a.label, q)));
      // A card with a heading and nothing under it is never drawn; browsing, a notice counts.
      if (!flags.length && !values.length && !selects.length && !dropdowns.length && !paths.length && !palette && !colors.length && !actions.length
        && (globalView || !(group.notices || []).some((id) => EXPERT_NOTICES[id]?.when()))) continue;
      shown++;
      // Categories collapse on click (persisted); scanning every tab always shows them.
      const isCollapsed = !globalView && collapsed.has(group.title);
      const sec = document.createElement("div");
      sec.className = "expert-group" + (isCollapsed ? " collapsed" : "");
      sec.dataset.group = group.title;
      const head = document.createElement("div");
      head.className = "expert-group-title";
      // A collapsible title is a real button so the keyboard can open and fold the group; its
      // click bubbles to the header, which owns the one toggle listener.
      const titleSpan = document.createElement(globalView ? "span" : "button");
      titleSpan.textContent = t(group.title);
      head.appendChild(titleSpan);
      if (!globalView) {
        titleSpan.type = "button";
        titleSpan.className = "expert-group-title-btn";
        titleSpan.setAttribute("aria-expanded", String(!isCollapsed));
        head.classList.add("collapsible");
        head.addEventListener("click", () => toggleExpertGroup(group.title, sec));
      }
      // Data & system (expGroupData) mixes ordinary settings with destructive one-click data actions
      // (emergency purge, delete all data), so a bulk-reset button there could look like another
      // destructive action and never appears.
      const right = document.createElement("span");
      right.className = "expert-group-title-right";
      if (group.title !== "expGroupData") right.appendChild(groupResetButton(group));
      head.appendChild(right);
      sec.appendChild(head);
      // State first, settings after: and nothing at all while the state does not
      // hold, so a healthy install sees no placeholder where a notice would go.
      for (const id of group.notices || []) {
        if (!EXPERT_NOTICES[id]?.when()) continue;
        sec.appendChild(noticeRow(id));
        const actionBtn = noticeActionRow(id);
        if (actionBtn) sec.appendChild(actionBtn);
      }
      const actionById = new Map(actions.map((a) => [a.id, a]));
      if (searching) {
        // Flat list while searching (grouping a match under a non-matching toggle
        // would hide it); adjacency only matters for the calm, browsable view.
        for (const key of flags) sec.appendChild(flagRow(key));
        for (const key of values) sec.appendChild(valueRow(key));
        for (const key of selects) sec.appendChild(selectRow(key));
        for (const key of dropdowns) sec.appendChild(dropdownRow(key));
        for (const key of paths) sec.appendChild(pathRow(key));
        for (const a of actions) sec.appendChild(actionRow(a));
      } else {
        // Every kind of row obeys the same contract: a setting whose gate names a toggle in this group
        // renders right beneath that toggle and vanishes with it, nested as deep as the gates go.
        const shownFlags = new Set(flags);
        const ownerOf = (kind, k) => {
          const g = kind === "flags" ? FLAG_GATES[k]
            : kind === "actions" ? actionById.get(k)?.gate
            : kind === "colors" ? EXPERT_COLORS[k]?.gate
            : EXPERT_DEFS[kind]?.[k]?.gate;
          return g && g[0] !== "!" && g !== k && shownFlags.has(g) ? g : null;
        };
        const byFlag = new Map();
        const roots = [];
        const lists = { flags, values, selects, dropdowns, paths, actions: actions.map((a) => a.id), colors };
        // Flags first, so a parent always exists before anything hangs off it.
        for (const kind of ["flags", "values", "selects", "dropdowns", "paths", "actions", "colors"]) {
          for (const k of lists[kind]) {
            const n = { kind, k, kids: [] };
            if (kind === "flags") byFlag.set(k, n);
            const owner = ownerOf(kind, k);
            (owner && byFlag.has(owner) ? byFlag.get(owner).kids : roots).push(n);
          }
        }
        emitExpertRows(roots, sec, actionById, 0);
      }
      if (palette) sec.appendChild(paletteRow());
      // Browsing mode already placed the list and the colours under their
      // switch; only the flat search list appends them here.
      if (searching) {
        for (const key of colors) sec.appendChild(colorRow(key));
      }
      stack.appendChild(sec);
    }
  }
  return shown;
}

// ---- A switch shows and hides rows ----

const leavingRows = new WeakSet(); // rows and cards rolled up or on their way there, no longer part of the page

// What a row is known by, the same before and after a redraw; "" for one that cannot be told.
function rowKey(row) {
  if (row.classList.contains("expert-cols")) {
    const keys = [...row.children].map(rowKey);
    return keys.every(Boolean) ? `cols ${keys.join()}` : "";
  }
  const { settingRow, notice, action } = row.dataset;
  if (settingRow) return `setting ${settingRow}`;
  if (notice) return `notice ${notice}`;
  if (row.classList.contains("palette-field")) return "palette";
  const id = action || row.querySelector("[data-action]")?.dataset.action;
  return id ? `action ${id}` : "";
}

// The rows of a card by key without its title; null when one cannot be told from the others.
function cardRows(card) {
  const rows = [...card.children].filter((el) => !el.matches(".expert-group-title, .motion-edge"));
  const byKey = new Map(rows.map((row) => [rowKey(row), row]));
  return byKey.size === rows.length && !byKey.has("") ? byKey : null;
}

const depthOf = (row) => (row.classList.contains("expert-sub") ? row.style.getPropertyValue("--expert-depth") : "");
const partsOfRow = (row) => (row.classList.contains("expert-cols") ? [...row.children] : [row]);

// What a row shows: its text, attributes and the state of its controls. Left out is what differs
// without a change of content: numbered ids, marks of an opened list, a fold on its way, where
// its hint is kept, and whether the row itself is hidden, which folds.
const ROW_NOISE = ["id", "for", "aria-expanded", "aria-haspopup", "aria-activedescendant", "data-select-picker"];
function rowLook(row) {
  const copy = row.cloneNode(true);
  copy.querySelectorAll(".motion-edge").forEach((el) => el.remove());
  for (const part of new Set([copy, ...partsOfRow(copy)])) {
    part.classList.remove("hidden", "unrolling", "motion-host", "settings-search-hit");
    part.removeAttribute("style");
    part.removeAttribute("inert");
  }
  for (const el of [copy, ...copy.querySelectorAll("*")]) {
    ROW_NOISE.forEach((name) => el.removeAttribute(name));
    // The first hover moves a title into data-tip for good; both are the same hint.
    const hint = el.getAttribute("title") ?? el.getAttribute("data-tip");
    el.removeAttribute("title");
    el.removeAttribute("data-tip");
    if (hint !== null) el.setAttribute("data-tip", hint);
    if (!el.getAttribute("style")) el.removeAttribute("style");
  }
  const states = [...row.querySelectorAll("input, select, textarea, button")].map((el) => [el.value, el.checked, el.disabled]);
  return copy.outerHTML + JSON.stringify(states);
}

// What turns the card on screen into the one just built, or null when only a redraw can.
function cardChange(card, built) {
  const old = cardRows(card);
  const next = cardRows(built);
  if (!old || !next) return null;
  const kept = [...next.keys()].filter((key) => old.has(key));
  if ([...old.keys()].filter((key) => next.has(key)).join("\n") !== kept.join("\n")) return null;
  if (kept.some((key) => depthOf(old.get(key)) !== depthOf(next.get(key)))) return null;
  // A row that stays is not touched, so it has to show already what a new one would.
  if (kept.some((key) => rowLook(old.get(key)) !== rowLook(next.get(key)))) return null;
  // A row that changes between a line of its own and a pair would have to move there.
  const gone = [...old].filter(([key]) => !next.has(key)).map(([, row]) => row);
  const fresh = [...next].filter(([key]) => !old.has(key)).map(([, row]) => row);
  const goneParts = new Set(gone.flatMap(partsOfRow).map(rowKey));
  if (fresh.flatMap(partsOfRow).some((row) => goneParts.has(rowKey(row)))) return null;
  return { card, old, next, gone };
}

// Brings the rows on screen to what the switches say now: rows that stay keep their element, and
// with it focus and a half-typed value, the others roll in and out. Anything more is a redraw.
export function foldExpertRows() {
  const box = $("expert-flags");
  const stack = box.querySelector(":scope > .expert-masonry");
  if (!stack || !box.offsetWidth || expertQuery.trim() || expertOnlyChanged || box.querySelector(":scope > .page-leaving")
    || settingsBox().classList.contains("resizing")) {
    renderExpert();
    return;
  }
  const built = document.createElement("div");
  fillExpertCards(built, [EXPERT_TABS[expertTab]], "");
  const cards = new Map([...stack.querySelectorAll(".expert-group")].map((card) => [card.dataset.group, card]));
  const wantedCards = [...built.children];
  const changes = wantedCards.filter((card) => cards.has(card.dataset.group)).map((card) => cardChange(cards.get(card.dataset.group), card));
  if (!changes.length || !changes.every(Boolean)) {
    renderExpert();
    return;
  }
  if (flag("voice") || flag("recAudioMic")) ensureVoiceInfo();
  const folds = [];
  // A card is there only while it has rows, so the switch of its last one folds the whole card.
  const groups = new Set(wantedCards.map((card) => card.dataset.group));
  for (const [group, card] of cards) {
    if (groups.has(group) || leavingRows.has(card)) continue;
    leavingRows.add(card);
    folds.push({ el: card, open: false });
  }
  const page = wantedCards.map((card) => cards.get(card.dataset.group) || card);
  page.forEach((card, i) => {
    card.dataset.order = String(i);
    if (!cards.has(card.dataset.group)) {
      card.classList.add("hidden");
      placeCard(stack, page, card);
    } else if (!leavingRows.delete(card)) return;
    folds.push({ el: card, open: true });
  });
  for (const { card, old, next, gone } of changes) {
    let last = card.querySelector(":scope > .expert-group-title");
    for (const [key, row] of next) {
      const here = old.get(key);
      if (!here) {
        if (!row.classList.contains("hidden")) folds.push({ el: row, open: true });
        row.classList.add("hidden");
        last.after(row);
        last = row;
        continue;
      }
      last = here;
      const wanted = partsOfRow(row);
      partsOfRow(here).forEach((part, i) => {
        const open = !wanted[i].classList.contains("hidden");
        if (part !== here && open === part.classList.contains("hidden")) folds.push({ el: part, open });
      });
      const open = !row.classList.contains("hidden");
      leavingRows.delete(here);
      if (open === here.classList.contains("hidden")) folds.push({ el: here, open });
    }
    for (const row of gone) {
      if (leavingRows.has(row)) continue;
      leavingRows.add(row);
      folds.push({ el: row, open: false });
    }
  }
  if (!folds.length) return;
  holdScroll(stack);
  unrollAll(folds).forEach((end, i) => {
    const { el } = folds[i];
    end.then(() => { if (leavingRows.has(el)) el.remove(); });
  });
  for (const b of box.querySelectorAll('button[data-action="ffmpeg-download"]')) adoptFfmpegButton(b);
}

function drawExpert() {
  keepSearchHeight(!!expertQuery.trim());
  // The voice and microphone dropdowns list what the backend reports; asked once, on first need.
  if (flag("voice") || flag("recAudioMic")) ensureVoiceInfo();
  const box = $("expert-flags");
  const tabBar = $("expert-tabs-bar");
  const keepScroll = box.scrollTop; // survive live re-renders (e.g. a toggled gate)
  const keepFocus = captureExpertFocus(box, tabBar);
  const keepTabScroll = tabBar.querySelector(".expert-tabs")?.scrollLeft || 0;
  box.innerHTML = "";
  tabBar.innerHTML = "";
  expertGlide.release?.();
  if (expertTab >= EXPERT_TABS.length) assignExpertTab(0);
  const q = expertQuery.trim().toLowerCase();
  const searching = q.length > 0;
  // Like searching, "only changed" scans every tab at once: a per-tab filter
  // would defeat the point of a diff view across the whole expert menu.
  const globalView = searching || expertOnlyChanged;
  // Tab bar lives in the fixed header (stays visible while the rows scroll); it is
  // hidden while scanning every tab at once.
  if (!globalView) {
    const bar = document.createElement("div");
    bar.className = "expert-tabs";
    EXPERT_TABS.forEach((tab, i) => {
      const b = document.createElement("button");
      b.type = "button";
      b.className = "expert-tab" + (i === expertTab ? " active" : "");
      if (i === expertTab) b.setAttribute("aria-current", "true");
      b.textContent = t(tab.title);
      b.addEventListener("click", () => {
        const dir = Math.sign(i - expertTab);
        pushContent(box, dir, () => { assignExpertTab(i); box.scrollTop = 0; drawExpert(); }, { inside: true, box: settingsBox() });
      });
      bar.appendChild(b);
    });
    tabBar.appendChild(bar);
    // The bar is rebuilt on every render: put it back where it was, then bring the
    // chosen tab fully into view.
    bar.scrollLeft = keepTabScroll;
    showActiveTab(bar);
    syncEdgeFade(bar);
    glide(bar, expertGlide, () => { showActiveTab(bar); syncEdgeFade(bar); });
    bar.addEventListener("scroll", () => syncEdgeFade(bar), { passive: true });
  }
  const tabs = globalView ? EXPERT_TABS : [EXPERT_TABS[expertTab]];
  // The cards are dealt into columns inside this auto-height wrapper once they are all built;
  // the box itself stays the one scroll container.
  const stack = document.createElement("div");
  stack.className = "expert-masonry";
  stack.dataset.view = JSON.stringify([q, expertOnlyChanged, globalView ? -1 : expertTab]);
  box.appendChild(stack);
  const shown = fillExpertCards(stack, tabs, q);
  // Hits outside the expert menu: normal settings, the toolbar, the library
  // dialog and the backup manager. Search only: "only changed" has no
  // meaning for a directory entry, there is nothing here to diff.
  let foreignShown = 0;
  if (searching) {
    const hits = SETTINGS_DIRECTORY.filter((e) => settingsDirectoryHit(e, q));
    if (hits.length) {
      foreignShown = hits.length;
      const sec = document.createElement("div");
      sec.className = "expert-group expert-foreign-group";
      const head = document.createElement("div");
      head.className = "expert-group-title";
      const titleSpan = document.createElement("span");
      titleSpan.textContent = t("expertForeignHits");
      head.appendChild(titleSpan);
      sec.appendChild(head);
      for (const entry of hits) sec.appendChild(foreignHitRow(entry));
      stack.appendChild(sec);
    }
  }
  if (globalView && !shown && !foreignShown) {
    const empty = document.createElement("div");
    empty.className = "hint";
    empty.textContent = t(!searching && expertOnlyChanged ? "expertNothingChanged" : searching ? "expertSearchNoHits" : "libraryNoResults");
    box.appendChild(empty);
  }
  if (stack.firstChild) dealColumns(stack);
  else stack.remove();
  for (const b of box.querySelectorAll('button[data-action="ffmpeg-download"]')) adoptFfmpegButton(b);
  restoreExpertFocus(box, tabBar, keepFocus);
  box.scrollTop = keepScroll;
}

// Which of this group's rows currently differ from their default, using the same isRowChanged()
// diff as renderExpert()'s keep(), standalone so the reset button can decide whether to show
// and what to touch. Deliberately not gated on gateOpen(): a row behind a switched-off toggle
// can still hold a changed value, and a group reset must clear that too.
export function changedKeysInGroup(group) {
  const out = { flags: [], values: [], selects: [], dropdowns: [], paths: [], colors: [], palette: false };
  for (const f of groupFlags(group)) {
    if (isRowChanged("flags", f.key)) out.flags.push(f.key);
  }
  for (const kind of ["values", "selects", "dropdowns", "paths", "colors"]) {
    for (const k of group[kind] || []) {
      if (isRowChanged(kind, k)) out[kind].push(k);
    }
  }
  // Closes the one category the per-kind loop above cannot see: the colour
  // palette has no single key, just PALETTE_LEN live hues to diff against defaults.
  if (group.palette) out.palette = COLORS.slice(1).some((c, i) => c !== DEFAULT_COLORS[i + 1]);
  return out;
}

const changedTotal = (c) => c.flags.length + c.values.length + c.selects.length + c.dropdowns.length +
  c.paths.length + c.colors.length + (c.palette ? 1 : 0);

// Rows change without a menu rebuild, so the category reset is always built, hidden while nothing
// differs (syncRowReset() flips it), and counts again on the click.
export function groupResetButton(group) {
  const btn = document.createElement("button");
  btn.type = "button";
  btn.className = "expert-group-reset";
  btn.title = t("expertResetGroupBtn");
  btn.setAttribute("aria-label", t("expertResetGroupBtn"));
  putIcon(btn, ICON_UNDO);
  btn.syncGroupReset = () => btn.classList.toggle("hidden", !changedTotal(changedKeysInGroup(group)));
  btn.syncGroupReset();
  btn.addEventListener("click", (e) => {
    e.stopPropagation(); // must not also toggle the collapse
    const changed = changedKeysInGroup(group);
    resetExpertGroup(group, changed, changedTotal(changed));
  });
  return btn;
}

// Reset only what this category owns, through the same per-key
// set_ui_flag/set_ui_value/set_ui_text commands a manual edit uses: the backend's side effects
// (screensaver exclusion, tray, clipboard watcher, ...) are keyed on the setting touched, so
// resetting one category cannot drag in another's.
export async function resetExpertGroup(group, changed, count) {
  const ok = await confirmDialog({
    title: t(group.title),
    message: t("expertResetGroupConfirm").replace("{n}", String(count)),
    confirmLabel: t("expertResetGroupBtn"),
  });
  if (!ok) return;
  const flagWrites = [];
  for (const key of changed.flags) {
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
    flagWrites.push([key, enabled, failure]);
  }
  for (const key of [...changed.values, ...changed.selects]) {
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
  }
  for (const key of changed.dropdowns) {
    const cfg = EXPERT_DROPDOWNS[key];
    if (cfg.def === undefined) continue;
    await cfg.set(cfg.def);
  }
  // One at a time: a path reset may ask a question (the old sync folder), which must be answered
  // before the done toast claims the category is back to its defaults.
  for (const key of changed.paths) await EXPERT_PATHS[key].onReset?.();
  for (const key of changed.colors) await persistUiText(key, ""); // "" means the default
  if (changed.palette) await queuePaletteSave(null); // does its own remap + refresh
  // Batched once for the whole category instead of per key: same reasoning as
  // onResetExpert()'s own full-reset refresh below.
  applyFlags();
  applyValues();
  renderViews();
  await renderGrid(true);
  fitAllTiles();
  for (const [key, enabled, failure] of flagWrites) await afterFlagWrite(key, enabled, failure === undefined, failure);
  for (const key of [...changed.values, ...changed.selects]) await afterValueWrite(key, false);
  // "Done" only when nothing is left changed: a refused write keeps its own error on screen.
  const left = Object.values(changedKeysInGroup(group));
  if (!left.some((v) => v === true || v.length > 0)) toast(t("expertResetGroupDone"));
  renderExpert();
}

export async function onResetExpert() {
  // The backend keeps the demo marker in the same write that clears the other flags
  // (RESET_KEEPS_FLAGS in settings_cmds.rs): a running demo session stays one, and the local
  // copy below mirrors that until the answer brings everything the reset kept.
  const keep = demoActive() ? ["demoMode"] : [];
  const snapshot = { ui_flags: settings.ui_flags, ui_values: settings.ui_values, ui_texts: settings.ui_texts };
  const oldHues = COLORS.slice(1);
  // The remembered app state (tour seen, open panels, pins) sits in settings.state: no reset touches it.
  settings.ui_flags = Object.fromEntries(keep.map((k) => [k, true]));
  settings.ui_values = {};
  settings.ui_texts = {};
  let refused = false;
  try {
    await invoke("reset_expert");
  } catch (err) {
    // The store kept everything: bring the three maps back before the redraw.
    refused = true;
    Object.assign(settings, snapshot);
    errToast(err);
  }
  if (!refused) {
    try {
      // The reset keeps some switches, values and texts (retention windows, keys): read what it left.
      const left = await invoke("get_settings");
      settings.ui_flags = left.ui_flags || {};
      settings.ui_values = left.ui_values || {};
      settings.ui_texts = left.ui_texts || {};
    } catch (err) {
      errToast(err);
    }
  }
  loadPalette();
  // The reset dropped an own palette: saved colours follow, as with the palette's own reset.
  await remapPaletteColors(oldHues);
  refreshColorUI();
  applyFlags();
  renderExpert();
  // ui_flags also holds NORMAL settings (auto-paste, tooltips, screenshot saving,
  // favourites view). Wiping it resets those too, so the settings page has to be
  // redrawn or its checkboxes keep showing the old, no longer stored state.
  syncSettingsControls();
  renderViews();
  await renderGrid(true);
  if (!refused) toast(t("expertResetDone"));
}

// The settings dialog is one window with four pages: the main page and the sub-pages
// expert menu, backups and statistics, each left with the shared back arrow.
const SETTINGS_PAGES = ["main", "expert", "backup", "stats"];
const SETTINGS_PAGE_TITLE = { main: "settings", expert: "expertMenu", backup: "settingsBackupBtn", stats: "statsSection" };
let settingsPage = "main";
let mainPageTop = 0;
export function currentSettingsPage() { return settingsPage; }
// "content" is a promise for a page that is filled by an answer of the backend.
export function showSettingsPage(name, content) {
  if (!SETTINGS_PAGES.includes(name)) name = "main";
  const was = settingsPage;
  settingsPage = name;
  const scroller = settingsEl.querySelector(":scope > .modal");
  if (was === "main" && name !== "main") mainPageTop = scroller?.scrollTop || 0;
  dropPlace(scroller);
  // A dialog that is only just opening shows the page at once: one movement at a time.
  const onScreen = scroller && !settingsEl.classList.contains("hidden") && getComputedStyle(settingsEl).opacity === "1";
  const dir = onScreen ? Math.sign(SETTINGS_PAGES.indexOf(name) - SETTINGS_PAGES.indexOf(was)) : 0;
  pushPages(scroller, $(`settings-${was}`), $(`settings-${name}`), dir, () => drawSettingsPage(name, was, scroller), content);
}

const settingsPageIsExpert = () => !$("settings-expert").classList.contains("hidden");

function drawSettingsPage(name, was, scroller) {
  $("settings-main").classList.toggle("hidden", name !== "main");
  $("settings-expert").classList.toggle("hidden", name !== "expert");
  $("settings-backup").classList.toggle("hidden", name !== "backup");
  $("settings-stats").classList.toggle("hidden", name !== "stats");
  $("expert-back").classList.toggle("hidden", name === "main");
  // Expert rows are single-line; keep the panel ~2 columns wide instead of the
  // wider 3-across settings width.
  settingsEl.classList.toggle("expert-active", name === "expert");
  $("settings-title").textContent = t(SETTINGS_PAGE_TITLE[name]);
  if (was === "backup" && name !== "backup") clearBackupPwDraft();
  if (name !== "expert") {
    expertShownChanged.clear();
    keepSearchHeight(false);
  }
  if (name === "expert") {
    assignSyncStatusAsked(false); // the sync readout is live: ask again on every open
    forgetVideoFolderInfo(); // so are the size and count of the recording folder
    drawExpert();
    // A microphone plugged in since the last time: the page follows once the list is read again.
    if (voiceInfoReady) refreshMics().then((changed) => {
      if (changed && settingsPageIsExpert() && !document.querySelector(".select-pop:not(.hidden)")) renderExpert();
    });
  }
  // Every page starts at its top; the main page comes back where it was left.
  if (scroller && name !== was) scroller.scrollTop = name === "main" ? mainPageTop : 0;
}

export function bindExpertMenu() {
  watchColumns($("expert-flags"));
  $("expert-open").addEventListener("click", () => {
    assignExpertQuery("");
    $("expert-search").value = "";
    assignExpertOnlyChanged(false);
    expertShownChanged.clear();
    $("expert-only-changed").checked = false;
    syncOnlyChangedChip();
    showSettingsPage("expert");
  });
  $("expert-back").addEventListener("click", () => showSettingsPage("main"));
  const renderExpertDebounced = debounced(renderExpert);
  $("expert-search").addEventListener("input", (e) => { assignExpertQuery(e.target.value); expertShownChanged.clear(); renderExpertDebounced(); });
  $("expert-only-changed").addEventListener("change", (e) => {
    assignExpertOnlyChanged(e.target.checked);
    expertShownChanged.clear();
    syncOnlyChangedChip();
    renderExpert();
  });
  // Two-step confirm: first click arms it red, second within 3s resets.
  EXPERT_ACTIONS["expert-reset"] = (btn) => {
    if (!armButton(btn, t("expertResetConfirm"))) {
      clearTimeout(expertResetTimer);
      expertResetTimer = setTimeout(() => disarmButton(btn, t("expertReset")), DISARM_MS);
      return;
    }
    clearTimeout(expertResetTimer);
    disarmButton(btn, t("expertReset"));
    onResetExpert();
  };

  $("banner-more").addEventListener("click", () => { assignBannerFront(bannerFront + 1); syncBannerStack(); });

  // ---------- ffmpeg ----------
  // Set across the status and consent awaits, so a double click cannot queue a second offer.
  let ffmpegOffering = false;
  EXPERT_ACTIONS["ffmpeg-download"] = async (btn) => {
    if (ffmpegDownloadActive()) {
      invoke("cancel_ffmpeg_download").catch(() => {});
      return;
    }
    if (ffmpegOffering) return;
    ffmpegOffering = true;
    try {
      const found = await invoke("ffmpeg_status").catch(() => null);
      assignFfmpegAvailable(!!found);
      if (found) {
        toast(t("ffmpegFoundMsg").replace("{path}", () => found));
        return;
      }
      ffmpegBtn.text = btn.textContent;
      ffmpegBtn.title = btn.title;
      ffmpegBtn.attrs.clear();
      ffmpegBtn.live = new Set([btn]);
      if (!btn.isConnected) renderExpert();
      if (await requestFfmpegDownload(t, errToast, ffmpegBtnProxy)) {
        assignFfmpegAvailable(true);
        toast(t("ffmpegDownloadDone"));
      }
    } finally {
      ffmpegOffering = false;
      renderExpert();
    }
  };
}
