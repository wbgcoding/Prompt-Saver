// View tabs, the view modal, the grid-size number popup and the examples banner.
import { $, assignPrompts, assignSettings, cellKey, clampGrid, disarmButton, drag, DRAG_THRESHOLD, errToast, flag, gridEl, gridSelected, hideRestoringFocus, inkShadow, invoke, journalThumbCache, libraryEl, libThumbCache, openColorPop, MORE_ICON, optFlag, PLUS_ICON, prompts, pruneThumbCache, readableInk, rememberOpener, settings, syncEdgeFade, t, TB_CHECK, toast, txt, undoToast, val, viewsEl } from "./core.js";
import { pushContent } from "./scenes.js";
import { placePopover, placePopoverAt } from "./popover.js";
import { EXAMPLE_IMAGE_DATA_URL } from "./exampleAssets.js";
import { buildTile, fitAllTiles, pruneVideoCache, resumeDragVideos } from "./tiles.js";
import { hideTileTip } from "./windowChrome.js";
import { batchErrorToast, clearGridSelection, isArchived, markLibrarySearchStale, pruneGridSelection, renderLibrary } from "./library.js";
import { syncBannerStack } from "./expertMenuLive.js";
import { buildSwatches } from "./editor.js";
import { attachColorDot, closeColorDotPop, paintColorDot } from "./colorDot.js";
import { buildFolderTile, foldersOfView, refreshTileFolderPop, saveFolder } from "./gridFolders.js";
import { renderJournal } from "./journal.js";
import { tagKey } from "./tags.js";
import { closeGlobalSearch } from "./globalSearch.js";
import { redrawKbFocus } from "./copyFlow.js";
import { pruneChain } from "./chain.js";
import { confidentialOnShow, lockOpenViews } from "./editorLock.js";

// ---- Grid-size value picker ----
// Scrollable popup under a grid-size input: lists every value with a visible scrollbar,
// highlights and centers the current selection.
export const numPop = document.createElement("div");

export let popInput = null;
export let popApply = null;

export function renderNumPop() {
  const v = clampGrid(popInput.value, 1);
  numPop.innerHTML = "";
  let selected = null;
  for (let i = 1; i <= val("gridMax"); i++) {
    const row = document.createElement("button");
    row.type = "button";
    row.textContent = i;
    if (i === v) {
      row.className = "sel";
      selected = row;
    }
    row.addEventListener("pointerdown", (e) => {
      e.preventDefault(); // keep the input focused
      popInput.value = i;
      closeNumPop(true);
    });
    numPop.appendChild(row);
  }
  if (selected) selected.scrollIntoView({ block: "center" });
}

export function openNumPop(input, apply) {
  popInput = input;
  popApply = apply;
  // Fill first: the placement needs a laid-out list, and so does centering the selected row.
  numPop.classList.remove("hidden");
  renderNumPop();
  placePopover(numPop, input.getBoundingClientRect());
}

export function closeNumPop(apply) {
  if (!popInput) return;
  numPop.classList.add("hidden");
  const done = popApply;
  popInput = null;
  popApply = null;
  if (apply && done) done();
}

// Combo behaviour: typing stays possible, focus opens the picker, wheel and arrow keys step
// through the values, blur or Enter applies.
export function attachGridPicker(input, apply) {
  let held = input.value; // the value the picker opened with, for Escape
  let typed = false; // changed while the picker was closed, still to be applied
  const open = () => { held = input.value; openNumPop(input, apply); };
  input.addEventListener("focus", open);
  // Re-open on click even when the input kept focus after a pick.
  // Apply a still-open sibling picker first (pointerdown fires before blur).
  input.addEventListener("pointerdown", () => {
    if (popInput === input) return;
    closeNumPop(true);
    open();
  });
  input.addEventListener("input", () => { if (popInput === input) renderNumPop(); else typed = true; });
  input.addEventListener("blur", () => {
    if (popInput === input) closeNumPop(true);
    else if (typed) apply();
    typed = false;
  });
  input.addEventListener("keydown", (e) => {
    if (e.key === "Enter" && !e.isComposing) input.blur();
  });
  // Escape only dismisses the open list. Taken in the capture phase, ahead of the
  // listeners that clear a selection or close the dialog.
  document.addEventListener("keydown", (e) => {
    if (e.key !== "Escape" || popInput !== input) return;
    e.preventDefault();
    e.stopImmediatePropagation();
    input.value = held;
    typed = false;
    closeNumPop(false);
  }, true);
  input.addEventListener(
    "wheel",
    (e) => {
      e.preventDefault();
      const delta = e.deltaY || e.deltaX; // Shift+wheel and sideways swipes report only deltaX
      if (!delta) return;
      // Closing and applying hang on blur, so the box needs the focus.
      if (document.activeElement !== input) input.focus();
      if (popInput !== input) open(); // before the step, so Escape undoes it too
      input.value = clampGrid(Number(input.value) + (delta > 0 ? 1 : -1), 1);
      renderNumPop();
    },
    { passive: false }
  );
}

// ---- View helpers ----
export function activeView() {
  return settings.views.find((v) => v.id === settings.active_view) || settings.views[0];
}
export const gridKeyOf = (v) => `${v.cols}x${v.rows}`;
export const layoutOf = (v) => v.layouts?.[gridKeyOf(v)] || {};
// Every other view currently holding this prompt: a client-side scan, since every view's
// layout is already loaded in `settings`.
export const viewsContaining = (id, exceptViewId) =>
  settings.views.filter((v) => v.id !== exceptViewId && (v.members || []).includes(id));

// ---- Layout normalization (active view, current grid size) ----
export function firstFree(occupied, cols, rows) {
  for (let r = 0; r < rows; r++) {
    for (let c = 0; c < cols; c++) {
      if (!occupied.has(cellKey(c, r))) return [c, r];
    }
  }
  return null;
}

export const cellHolders = (layout) => new Map(Object.entries(layout).map(([id, c]) => [cellKey(...c), id]));

// The first cell nothing holds; with none left, the first one only an archived prompt keeps
// (`kept` names it, the caller drops its entry). `taken` maps a cell key to who holds it.
export function spareCell(taken, cols, rows) {
  let cell = firstFree(taken, cols, rows);
  if (cell) return { cell, kept: null };
  const archived = archivedIds();
  cell = firstFree(new Map([...taken].filter(([, id]) => !archived.has(id))), cols, rows);
  return cell && { cell, kept: taken.get(cellKey(...cell)) };
}

// The prompts that hold a cell in `layout`, in library order: one pass with one Set lookup per
// prompt (a plain object lookup is several times slower at this size), so the grid does no
// other per-prompt work however large the library is (a grid draws at most cols x rows tiles;
// everything else lives in the library).
function placedPrompts(layout) {
  const ids = new Set(Object.keys(layout));
  const placed = [];
  for (const p of prompts) if (ids.has(p.id)) placed.push(p);
  return placed;
}

export function normalizeLayout(view) {
  const { cols, rows } = view;
  const layout = { ...layoutOf(view) };
  const occupied = new Map();
  let changed = false;

  const placed = placedPrompts(layout);
  if (placed.length !== Object.keys(layout).length) {
    const live = new Set(placed.map((p) => p.id));
    for (const id of Object.keys(layout)) {
      if (!live.has(id)) { delete layout[id]; changed = true; }
    }
  }
  for (const p of placed) {
    const cell = layout[p.id];
    if (cell[0] < cols && cell[1] < rows && !occupied.has(cellKey(...cell))) {
      occupied.set(cellKey(...cell), p.id);
    } else {
      delete layout[p.id];
      changed = true;
    }
  }
  // Unplaced prompts stay reachable via the library. No auto-fill, so saved per-grid-size
  // arrangements stay untouched.
  view.layouts[gridKeyOf(view)] = layout;
  return changed;
}

// Ids of the prompts carrying the archive tag. Runs only while the tag is in use and compares
// the lowered tag names directly instead of going through isArchived per prompt.
function archivedIds() {
  const archived = new Set();
  const name = flag("archiveTag") ? txt("archiveTag") : "";
  const key = name ? tagKey(name) : "";
  if (!key) return archived;
  for (const p of prompts) {
    const tags = p.tags;
    if (!tags || !tags.length) continue;
    for (let i = 0; i < tags.length; i++) {
      if (tagKey(tags[i]) === key) { archived.add(p.id); break; }
    }
  }
  return archived;
}

// The view members the grid has to find a cell for: an archived prompt is never drawn
// there (renderGrid skips it), so it must not count as overflow either.
function gridMemberIds(view) {
  const archived = archivedIds();
  return archived.size ? view.members.filter((id) => !archived.has(id)) : view.members;
}

// ---- Render ----
// The confidential timeout is lazy on the backend: the key is dropped only when something
// asks for it, and nothing tells this window. So while decrypted confidential text sits in
// `prompts`, one refetch is scheduled for the moment the key expires; it brings the locked
// shape back (empty text, lock badge) and re-arms itself only if the vault is still open.
// Every render asks again and moves a waiting timer forward when the key now expires sooner
// (the timeout was shortened in the expert menu).
let vaultRelockTimer = 0;
let vaultRelockAt = 0;
let vaultRelockAsking = false;
let vaultRelocking = false; // its own render must not arm or relock a second time
export async function armVaultRelock() {
  if (vaultRelocking || vaultRelockAsking || !(prompts.some((p) => p.secret && !p.locked) || confidentialOnShow())) return;
  vaultRelockAsking = true; // claimed while the status call is in flight
  let st = null;
  try { st = await invoke("secret_vault_status"); } catch (_) { /* no timer; copies still re-check */ }
  vaultRelockAsking = false;
  if (st && !st.unlocked) { // it ran out before anything was armed
    if (prompts.some((p) => p.secret && !p.locked)) return relockViews(true);
    lockOpenViews();
    return;
  }
  if (!st || st.remaining_secs == null) return;
  const at = Date.now() + (st.remaining_secs + 1) * 1000;
  if (vaultRelockTimer && vaultRelockAt <= at) return;
  clearTimeout(vaultRelockTimer);
  vaultRelockAt = at;
  vaultRelockTimer = setTimeout(() => { vaultRelockTimer = 0; return relockViews(false); }, at - Date.now());
}

// Takes confidential text off the page once the key is gone and draws the prompts again.
async function relockViews(ranOut) {
  if (vaultRelocking) return;
  vaultRelocking = true;
  let expired = ranOut;
  try {
    clearTimeout(vaultRelockTimer);
    vaultRelockTimer = 0;
    closeGlobalSearch(); // its hits show the text that was just locked
    if (!expired) {
      // A use since the arming may have extended the key: the open views stay while it lives.
      // No seconds at all means no timeout any more, not an expired one.
      const now = await invoke("secret_vault_status").catch(() => null);
      expired = !now?.unlocked || now.remaining_secs === 0;
    }
    if (expired) lockOpenViews();
    // A write holds fetched prompts back: nothing is drawn until they arrived without one.
    let seen;
    do {
      await writesSettled();
      seen = writesStarted;
      await renderGrid().catch(() => {});
    } while (stateWrites || seen !== writesStarted);
    // A closed library keeps its last rows in the page, text included.
    if (!libraryEl.classList.contains("hidden") || $("library-list").childElementCount) renderLibrary();
    // A drawn copy history is rebuilt too, on screen or behind the other tab.
    if ($("journal-body").childElementCount) renderJournal();
    hideTileTip(); // one raised from an old row meanwhile
  } finally {
    vaultRelocking = false;
  }
  if (!expired) armVaultRelock();
}

// A fetching render takes a number before its await: an answer that is no longer the newest
// is dropped (the newer fetch carries the newer state) and that render waits for it instead.
let renderGridSeq = 0;
let renderGridNewest = Promise.resolve();
let renderGridFetches = 0; // still under way
let renderGridOwed = false; // a fetch was cut short and no later one has brought its prompts yet
let stateWrites = 0; // changes made here that the backend has not answered yet
let writesStarted = 0;
const writeWaiters = [];
const writesSettled = () => (stateWrites ? new Promise((resolve) => writeWaiters.push(resolve)) : null);

// A get_state answer still on its way predates a change made here: it must not be laid over it.
// What it was bringing is fetched again.
function cutFetches() {
  if (renderGridFetches > 0) renderGridOwed = true;
  renderGridSeq++;
}

// Runs a write of what the grid shows. State answers that may predate it are dropped, and once
// no write is under way the state is fetched again. The caller assigns the write's own answer.
export async function writeState(write) {
  cutFetches();
  stateWrites++;
  writesStarted++;
  try {
    return await write();
  } finally {
    stateWrites--;
    cutFetches(); // a fetch may have started meanwhile
    if (!stateWrites) {
      if (renderGridOwed) renderGrid().catch(() => {});
      writeWaiters.splice(0).forEach((resolve) => resolve());
    }
  }
}

// skipFetch: caller already updated the local state (drag/hide hot path).
export async function renderGrid(skipFetch = false) {
  hideTileTip(); // the hovered tile may be replaced by this render
  if (!skipFetch) {
    const gen = ++renderGridSeq;
    renderGridFetches++;
    const fetched = (async () => {
      let s;
      try { s = await invoke("get_state"); } finally { renderGridFetches--; }
      if (gen !== renderGridSeq) return;
      if (stateWrites) { renderGridOwed = true; return; }
      renderGridOwed = false;
      assignPrompts(s.prompts);
      assignSettings(s.settings);
      await updateExamplesBanner(); // re-evaluate on every real fetch, not just at startup
    })();
    renderGridNewest = fetched;
    try {
      await fetched;
      if (gen !== renderGridSeq) await renderGridNewest.catch(() => {});
    } catch (e) {
      // IPC hiccup: keep the last good state instead of throwing into the global handler and
      // leaving a half-rendered grid.
      errToast(e);
      if (!settings || !prompts) return;
    }
  }
  armVaultRelock();
  const view = activeView();
  // A colored border around the grid itself (expert option, default off) reuses the view's own
  // color, refreshed on every render so it never shows a stale color after switching views.
  document.documentElement.style.setProperty("--active-view-color", view.color || "transparent");
  // Only fetched state is written back: the local one may still miss a prompt that has a cell.
  if (normalizeLayout(view) && !skipFetch && !renderGridOwed) {
    invoke("set_layout", { viewId: view.id, cols: view.cols, rows: view.rows, layout: layoutOf(view) }).catch(() => {});
  }

  const { cols, rows } = view;
  const layout = layoutOf(view);
  gridEl.style.gridTemplateColumns = `repeat(${cols}, 1fr)`;
  gridEl.style.gridTemplateRows = `repeat(${rows}, 1fr)`;
  $("qg-cols").value = cols;
  $("qg-rows").value = rows;
  $("qg-cols").max = val("gridMax");
  $("qg-rows").max = val("gridMax");

  // A prompt inside a grid folder is drawn by that folder, not by itself.
  const folders = foldersOfView(view.id);
  const inFolder = new Set(folders.flatMap((f) => f.members || []));
  const byCell = new Map();
  const archiveOn = flag("archiveTag");
  for (const p of placedPrompts(layout)) {
    if (inFolder.has(p.id)) continue;
    if (archiveOn && isArchived(p)) continue;
    byCell.set(cellKey(...layout[p.id]), p);
  }
  // A folder whose cell fell outside a resized grid (or landed on a taken one) moves to the
  // first free cell, and that repair is written back.
  const folderAt = new Map();
  const moved = [];
  for (const f of folders) {
    const [fc, fr] = f.cell || [0, 0];
    let cell = [fc, fr];
    const free = (c) => c[0] < cols && c[1] < rows &&
      !byCell.has(cellKey(c[0], c[1])) && !folderAt.has(cellKey(c[0], c[1]));
    if (!free(cell)) {
      const spare = spareCell(new Map([...cellHolders(layout), ...folderAt]), cols, rows);
      if (!spare) continue; // no room at all: it reappears when the grid grows again
      cell = spare.cell;
      moved.push([f, cell]);
    }
    folderAt.set(cellKey(cell[0], cell[1]), f);
  }
  // A folder on the cell an archived prompt kept has taken it over: that prompt returns as
  // overflow instead of pushing the folder away.
  const covered = Object.keys(layout).filter((id) => folderAt.has(cellKey(...layout[id])));
  for (const id of covered) delete layout[id];
  // A folder save answers with the stored settings, so a changed layout goes first.
  const written = covered.length ? invoke("set_layout", { viewId: view.id, cols, rows, layout }).catch(() => {}) : null;
  for (const [f, cell] of moved) {
    if (written) written.then(() => saveFolder(f, { cell }));
    else saveFolder(f, { cell });
  }

  // Build off-DOM, attach once (1 reflow instead of cols*rows).
  const frag = document.createDocumentFragment();
  for (let r = 0; r < rows; r++) {
    for (let c = 0; c < cols; c++) {
      const cellEl = document.createElement("div");
      cellEl.className = "cell";
      cellEl.dataset.col = c;
      cellEl.dataset.row = r;
      const f = folderAt.get(cellKey(c, r));
      const p = byCell.get(cellKey(c, r));
      if (f) cellEl.appendChild(buildFolderTile(f));
      else if (p) cellEl.appendChild(buildTile(p));
      frag.appendChild(cellEl);
    }
  }
  // The browser pauses a video that leaves the page: a playing one is marked, and goes on when
  // its tile is drawn again. The ones that stay are already in the new cells.
  gridEl.querySelectorAll("video").forEach((v) => { if (!v.paused) v.dataset.resume = "1"; });
  gridEl.innerHTML = "";
  gridEl.appendChild(frag);
  if (!document.hidden) resumeDragVideos(gridEl);
  pruneGridSelection();
  pruneChain();
  redrawKbFocus();
  // First run, nothing anywhere yet: a plain grid explains nothing on its own.
  $("grid-empty").classList.toggle("hidden", prompts.length > 0);

  // Members that belong to this view but have no cell at this grid size (grid shrunk under
  // them) still belong here: shown as a visible overhang instead of a silent loss.
  const seated = new Set([...byCell.values()].map((p) => p.id));
  const overflowCount = gridMemberIds(view).filter((id) => !seated.has(id) && !inFolder.has(id)).length;
  $("grid-overflow").classList.toggle("hidden", overflowCount === 0);
  if (overflowCount > 0) {
    $("grid-overflow-text").textContent = overflowCount === 1
      ? t("viewOverflowOne")
      : `${t("viewOverflowTitle").replace("{n}", String(overflowCount))} ${t("viewOverflowBody")}`;
  }
  syncBannerStack();

  pruneVideoCache();
  pruneThumbCache(libThumbCache);
  pruneThumbCache(journalThumbCache);
  renderViews();
  fitAllTiles();
  refreshTileFolderPop();
}

// One edited prompt shown again without refetching and rebuilding the whole grid: its entry in
// `prompts` is replaced by what the backend stored and only its own tile is rebuilt. Answers
// false when the change is not a plain in-place one (the tile is not on this grid, or the
// edit moved it in or out of the archive); the caller then runs the full renderGrid().
// Every other grid change (layout, folders, views, settings) still goes through renderGrid:
// the sites that call it all alter more than one tile or the grid structure itself.
export function patchPromptTile(saved) {
  if (!saved || !saved.id) return false;
  const idx = prompts.findIndex((p) => p.id === saved.id);
  if (idx < 0) return false;
  const old = prompts[idx];
  const tile = [...gridEl.querySelectorAll(".tile")].find((el) => el.dataset.id === saved.id);
  if (!tile || tile.parentElement?.className !== "cell") return false;
  if (flag("archiveTag") && isArchived(saved) !== isArchived(old)) return false;
  hideTileTip();
  prompts[idx] = saved;
  markLibrarySearchStale();
  tile.replaceWith(buildTile(saved));
  armVaultRelock();
  if ((settings.example_prompt_ids || []).includes(saved.id)) updateExamplesBanner();
  pruneVideoCache();
  fitAllTiles();
  redrawKbFocus();
  return true;
}

// Header view switcher: one button per view (switch on click, manage on right-click) plus a
// trailing "+" to add a view via the name popup. Tabs that do not fit the free width move into
// a "More views" menu; the active view's tab always stays on the bar.
export function renderViews() {
  // The tabs are built anew: a focused one hands the focus to its successor.
  const focused = viewsEl.contains(document.activeElement) ? document.activeElement : null;
  viewsEl.innerHTML = "";
  // Multi-view disabled (expert menu): no switcher, no add button.
  if (!flag("multiView")) {
    viewsEl.classList.add("hidden");
    return;
  }
  const tabs = settings.views.map((v) => viewTabEl(v));
  for (const tab of tabs) viewsEl.appendChild(tab);
  let add = null;
  if (settings.views.length < val("maxViews")) {
    add = document.createElement("button");
    add.className = "view-btn view-add-top";
    add.innerHTML = PLUS_ICON;
    add.setAttribute("aria-label", t("addView")); // aria only: no hover tooltip
    add.addEventListener("click", () => openViewModal(null));
    viewsEl.appendChild(add);
  }
  viewsEl.classList.toggle("hidden", viewsEl.childElementCount === 0);
  fitViewTabs(tabs, add);
  if (focused) {
    const id = focused.dataset.viewId;
    const next = id ? viewTab(id) || viewsEl.querySelector(".view-btn.active")
      : viewsEl.querySelector(focused.classList.contains("view-add-top") ? ".view-add-top" : ".view-more");
    next?.focus({ preventScroll: true });
  }
  syncEdgeFade(viewsEl);
}

const viewTab = (id) => viewsEl.querySelector(`.view-btn[data-view-id="${CSS.escape(id)}"]`);

// Tucks the tabs that overflow the strip away behind a "More views" button placed before the
// "+". The strip shrinks to the free header width, so its clientWidth is the room there is.
// Tabs leave from the end, never the active one; they stay in the DOM, only not drawn. Widths
// are measured once, then summed.
function fitViewTabs(tabs, add) {
  const room = viewsEl.clientWidth;
  if (!room || viewsEl.scrollWidth <= room + 1) return;
  const more = document.createElement("button");
  more.className = "view-btn view-more";
  more.type = "button";
  more.innerHTML = MORE_ICON;
  more.title = t("moreViews");
  more.setAttribute("aria-label", t("moreViews"));
  more.setAttribute("aria-haspopup", "menu");
  viewsEl.insertBefore(more, add);
  const gap = parseFloat(getComputedStyle(viewsEl).columnGap) || 0;
  const widths = tabs.map((tab) => tab.getBoundingClientRect().width);
  const fixed = more.getBoundingClientRect().width + (add ? add.getBoundingClientRect().width : 0);
  const limit = room;
  let total = widths.reduce((a, w) => a + w, 0) + fixed + gap * (tabs.length + (add ? 1 : 0));
  const hidden = [];
  for (let i = tabs.length - 1; i >= 0 && total > limit; i--) {
    if (tabs[i].classList.contains("active")) continue;
    total -= widths[i] + gap;
    hidden.unshift(i);
  }
  if (!hidden.length) {
    more.remove();
    return;
  }
  for (const i of hidden) tabs[i].classList.add("view-overflow");
  // The summed widths can fall a few pixels short of what the browser lays out (the header's
  // title also claims width back once the strip is shorter): check the laid-out strip and tuck
  // away one more tab at a time until it really fits.
  for (let j = tabs.length - 1; j >= 0 && viewsEl.scrollWidth > viewsEl.clientWidth + 1; j--) {
    if (tabs[j].classList.contains("active") || hidden.includes(j)) continue;
    tabs[j].classList.add("view-overflow");
    hidden.push(j);
  }
  hidden.sort((a, b) => a - b);
  more.addEventListener("click", () => {
    const r = more.getBoundingClientRect();
    openMiniMenu(hidden.map((i) => ({ label: settings.views[i].name, run: () => switchToView(settings.views[i].id) })), r.left, r.bottom + 4);
  });
}

export async function switchToView(id) {
  const order = viewOrder().map((v) => v.id);
  const steps = order.indexOf(id) - order.indexOf(settings.active_view);
  // A get_state answer still on its way predates this switch: it must not put the old active
  // view back over the settings set_active_view returns. What it was bringing is fetched again,
  // and until then the new settings stay out: laid out with the old prompts they would drop the
  // cell of a prompt that is not known here yet. While a write is under way that fetch waits, so
  // the switch takes the settings at once.
  cutFetches();
  try {
    const next = await invoke("set_active_view", { id });
    cutFetches(); // one may have started meanwhile
    if (!renderGridOwed || stateWrites) assignSettings(next);
  } catch (err) {
    errToast(err);
    if (renderGridOwed) await renderGrid();
    return;
  }
  const refetch = renderGridOwed;
  if (gridSelected.size) clearGridSelection(); // a selection belongs to what's on screen
  // Without a fetch cut short the prompts are unchanged and the settings already fresh.
  await pushContent(gridEl, Math.sign(steps), () => renderGrid(!refetch), { also: [$("grid-empty")] });
}

export function viewTabEl(v) {
  const btn = document.createElement("button");
  btn.className = "view-btn" + (v.id === settings.active_view ? " active" : "");
  btn.dataset.viewId = v.id;
  if (btn.classList.contains("active")) btn.setAttribute("aria-current", "true");
  if (v.color) {
    btn.classList.add("colored");
    btn.style.setProperty("--view-color", v.color);
    btn.style.setProperty("--view-ink", readableInk(v.color));
    btn.style.setProperty("--ink-shadow", inkShadow(v.color));
  }
  // The name lives in its own span so the merge preview can shrink it back into the tab like a
  // folder tab's spans.
  const label = document.createElement("span");
  label.textContent = v.name;
  btn.appendChild(label);
  btn.title = t("viewSwitchHint");
  btn.addEventListener("click", () => { if (!tabDragBlockClick) switchToView(v.id); });
  btn.addEventListener("contextmenu", (e) => {
    e.preventDefault();
    e.stopPropagation();
    const items = [
      { label: t("gridSizeMenu"), run: () => openGridSizeFor(v) },
      { label: t("editViewTitle"), run: () => openViewModal(v) },
      { label: t("duplicate"), run: () => duplicateView(v) },
      ...moveTabMenuItems(`v:${v.id}`),
    ];
    openMiniMenu(items, e.clientX, e.clientY);
  });
  makeTabDraggable(btn, v.id);
  return btn;
}

export const viewById = (id) => settings.views.find((v) => v.id === id);
// The order the tab bar shows the views in, and the order Ctrl+Tab walks.
export const viewOrder = () => settings.views;

// ---- Tab-bar order: settings.views is the only place that decides it, so moving a tab is
// just reordering that array. A slot is one draggable unit of the bar: a view's own id. ----
export function topLevelSlots() {
  return settings.views.map((v) => ({ viewId: v.id, ids: [v.id] }));
}
export const slotKey = (s) => `v:${s.viewId}`;

export async function applyViewOrder(order) {
  try {
    assignSettings(await writeState(() => invoke("reorder_views", { order })));
  } catch (e) {
    errToast(e);
    return;
  }
  renderViews();
}

// Moves the slot `key` to sit right before/after the slot `targetKey`: one operation for the
// one-step menu move (target = the current neighbour) and an arbitrary drag drop.
export async function moveTopLevelSlot(key, targetKey, side) {
  const slots = topLevelSlots();
  const fromIdx = slots.findIndex((s) => slotKey(s) === key);
  if (fromIdx < 0) return;
  const [moved] = slots.splice(fromIdx, 1);
  let toIdx = slots.findIndex((s) => slotKey(s) === targetKey);
  if (toIdx < 0) return;
  if (side === "after") toIdx += 1;
  slots.splice(toIdx, 0, moved);
  await applyViewOrder(slots.flatMap((s) => s.ids));
}

// The "move further left/right" menu entries: swap with the immediate neighbour.
export async function stepTopLevelSlot(key, dir) {
  const slots = topLevelSlots();
  const idx = slots.findIndex((s) => slotKey(s) === key);
  const targetIdx = idx + dir;
  if (idx < 0 || targetIdx < 0 || targetIdx >= slots.length) return;
  await moveTopLevelSlot(key, slotKey(slots[targetIdx]), dir < 0 ? "before" : "after");
}

// The tab context menu's move entries are greyed out (never hidden) at an end that has
// nothing further to move past.
export function moveTabMenuItems(key) {
  const slots = topLevelSlots();
  const idx = slots.findIndex((s) => slotKey(s) === key);
  return [
    { label: t("moveTabLeft"), disabled: idx <= 0, run: () => stepTopLevelSlot(key, -1) },
    { label: t("moveTabRight"), disabled: idx < 0 || idx >= slots.length - 1, run: () => stepTopLevelSlot(key, 1) },
  ];
}

// Builds the checkbox + optional colour dot + name row of a view in the "Also show in"
// popover.
export function viewRowBase(v, on) {
  const row = document.createElement("button");
  row.type = "button";
  row.className = "view-row" + (on ? " on" : "");
  const check = document.createElement("span");
  check.className = "tb-check";
  check.innerHTML = on ? TB_CHECK : "";
  const label = document.createElement("span");
  label.className = "view-row-name";
  label.textContent = v.name;
  if (v.color) {
    const dot = document.createElement("span");
    dot.className = "view-row-dot";
    dot.style.background = v.color;
    label.prepend(dot);
  }
  row.append(check, label);
  return row;
}

// Small shared right-click menu for view tabs and group tabs.
export const miniMenu = document.createElement("div");

export function closeMiniMenu() { miniMenu.classList.add("hidden"); }
export function openMiniMenu(items, x, y) {
  miniMenu.innerHTML = "";
  for (const it of items) {
    const b = document.createElement("button");
    b.type = "button";
    b.setAttribute("role", "menuitem");
    b.className = it.danger ? "danger" : "";
    // A move-left/-right entry stays visible at either end of the tab bar, disabled rather than
    // removed, so the menu does not reflow under the pointer.
    if (it.disabled) {
      b.disabled = true;
      b.setAttribute("aria-disabled", "true");
    }
    // The shared folder glyph on a "group into a folder" / "ungroup" entry.
    if (it.icon) {
      b.classList.add("has-icon");
      const ic = document.createElement("span");
      ic.className = "menu-icon";
      ic.innerHTML = it.icon;
      b.appendChild(ic);
    }
    const lbl = document.createElement("span");
    lbl.textContent = it.label;
    b.appendChild(lbl);
    b.addEventListener("click", () => { if (it.disabled) return; closeMiniMenu(); it.run(); });
    miniMenu.appendChild(b);
  }
  placePopoverAt(miniMenu, x, y);
}

// Dragging a tab onto another one reorders them. Pointer events rather than HTML5
// drag-and-drop, which the webview reserves for file drops.
export let tabDrag = null;
export let tabDragBlockClick = false;
export function assignTabDragBlockClick(v) { tabDragBlockClick = v; }

export function makeTabDraggable(el, viewId) {
  el.addEventListener("pointerdown", (e) => {
    if (e.button !== 0 || !flag("multiView")) return;
    tabDrag = { viewId, el, startX: e.clientX, startY: e.clientY, moved: false, target: null, zone: null };
  });
}

// A tab-bar button: the hit test shared by tab-to-tab and tile-to-tab drags, so hovering
// either looks and behaves identically.
export const tabDropTarget = (x, y) => {
  const hit = document.elementFromPoint(x, y)?.closest(".view-btn");
  return hit && !hit.classList.contains("view-more") ? hit : null;
};

// Which half of `el` the pointer sits over: the left half drops before the tab, the right
// half after it.
export function tabDropZone(el, x) {
  const rect = el.getBoundingClientRect();
  if (!rect.width) return "after";
  return x - rect.left < rect.width / 2 ? "before" : "after";
}

// Takes the element explicitly rather than reading it off `tabDrag`: pointerup has already
// cleared `tabDrag` by the time it cleans up here.
export function clearTabDropMark(el) {
  el?.classList.remove("tab-drop", "tab-drop-edge", "tab-drop-before", "tab-drop-after");
}

export function markTabDrop(el, zone) {
  if (tabDrag.target === el && tabDrag.zone === zone) return;
  clearTabDropMark(tabDrag.target);
  tabDrag.target = el;
  tabDrag.zone = el ? zone : null;
  if (!el) return;
  el.classList.add("tab-drop-edge", zone === "before" ? "tab-drop-before" : "tab-drop-after");
}

// ---- Dragging a grid tile onto a view tab ----
// The tile's own drag state (`drag`, defined with the grid below) gets a second target next to
// `tabDrag` rather than sharing its state: the two gestures start on different elements and
// are never live together.
export function clearViewDropHover() {
  if (!drag) return;
  drag.viewTarget?.classList.remove("tab-drop");
  if (drag.viewTarget) drag.viewTarget.title = drag.viewTargetTitle ?? drag.viewTarget.title;
  drag.viewTarget = null;
}

// Resolves a drop target element to the view it means.
export const resolveViewDropTarget = (el) => (el?.dataset.viewId ? viewById(el.dataset.viewId) : null);

export function updateViewDropHover(x, y, copy) {
  const hit = tabDropTarget(x, y);
  if (drag.viewTarget !== hit) {
    if (drag.viewTarget) {
      drag.viewTarget.classList.remove("tab-drop");
      drag.viewTarget.title = drag.viewTargetTitle ?? drag.viewTarget.title;
    }
    drag.viewTarget = hit;
    if (hit) {
      drag.viewTargetTitle = hit.title;
      // Ctrl copies only while a prompt may sit in several views, so only then is it named.
      hit.title = t(optFlag("multiViewPrompt") ? "viewDropMoveHint" : "viewDropMoveOnlyHint");
      hit.classList.add("tab-drop");
    }
  }
  drag.ghost?.el.classList.toggle("will-copy", !!copy && !!hit);
}

// Serialises view-tab drops: two dragged onto a tab back to back could both reach the
// backend, the slower landing after the faster one rendered, so its stale source view rode
// along and left the tile in both views. While one drop's round trip is open, a second is
// dropped here instead of sent; its tile stays where it was, nothing to undo.
export let viewDropBusy = false;
// Bumped once per accepted drop; a response is applied only while it still carries the newest
// number, so an out-of-order answer cannot overwrite what a later call put on screen.
export let viewMutationSeq = 0;

// One invoke moves or copies the dragged id(s) into `targetViewId`, then re-renders whatever
// the source view's grid shows now. A rejected drop (the target is full) leaves both views
// untouched: batch_prompts is all-or-nothing. Split from dropTilesOnView so the UI test suite
// can call it directly with two overlapping invocations and prove the ordering rule without
// racing real timers.
export async function runViewMutation(ids, targetViewId, fromViewId, copy, mySeq) {
  let result;
  try {
    result = await writeState(() => invoke("batch_prompts", {
      ids, action: copy ? "addView" : "moveView",
      color: null, favorite: null, viewId: targetViewId, fromViewId,
    }));
  } catch (e) {
    if (mySeq !== viewMutationSeq) return; // superseded meanwhile -- its own toast would be stale too
    const m = String(e).match(/view-full:(\d+)/);
    if (m) toast(t("viewDropFull").replace("{name}", () => viewById(targetViewId)?.name || "").replace("{n}", () => m[1]));
    else errToast(e);
    return;
  }
  if (mySeq !== viewMutationSeq) return; // a later drop already applied; this answer is stale
  assignSettings(result);
  clearGridSelection();
  await renderGrid(true);
}

export async function dropTilesOnView(ids, targetViewId, fromViewId, copy) {
  if (viewDropBusy) return;
  viewDropBusy = true;
  try {
    await runViewMutation(ids, targetViewId, fromViewId, copy, ++viewMutationSeq);
  } finally {
    viewDropBusy = false;
  }
}

// ---- View add / rename / delete popup ----
export const viewModal = {
  root: $("view-modal"),
  title: $("view-modal-title"),
  name: $("view-modal-name"),
  colorRow: $("view-color-row"),
  colorDot: $("view-color-dot"),
  colorPopEl: $("view-color-pop"),
  gridField: $("view-modal-grid-field"),
  cols: $("view-modal-cols"),
  rows: $("view-modal-rows"),
  confirm: $("view-modal-confirm"),
  delete: $("view-modal-delete"),
  close: $("view-modal-close"),
};
export let viewModalId = null; // null = create, otherwise the view being edited
export let viewModalColor = ""; // empty = default

export function renderViewColor() {
  paintColorDot(viewModal.colorDot, viewModalColor);
  buildSwatches(
    viewModal.colorRow,
    viewModalColor,
    (hex) => { viewModalColor = hex; renderViewColor(); closeColorDotPop(true); },
    (anchor, cur) => openColorPop(anchor, cur, (hex) => { viewModalColor = hex; renderViewColor(); })
  );
}

let viewModalOpenerTab = null; // view id of the tab that opened the dialog
export function openViewModal(view) {
  // The tab menu is gone by the time the dialog closes: its tab stands in for it.
  if (view && miniMenu.contains(document.activeElement)) viewTab(view.id)?.focus({ preventScroll: true });
  viewModalOpenerTab = document.activeElement?.dataset.viewId || null;
  rememberOpener(viewModal.root);
  viewModalId = view ? view.id : null;
  viewModalColor = view ? (view.color || "") : "";
  // The add-view label carries a leading "+"; the popup title drops it.
  viewModal.title.textContent = view ? t("editViewTitle") : t("addView").replace(/^\+\s*/, "");
  viewModal.name.value = view ? view.name : "";
  renderViewColor();
  // Grid size (columns x rows) is editable only for an existing view; a new one starts at the
  // default and can be resized here afterwards.
  viewModal.gridField.classList.toggle("hidden", !view);
  if (view) {
    const gm = val("gridMax");
    viewModal.cols.max = gm; viewModal.rows.max = gm;
    viewModal.cols.value = String(view.cols);
    viewModal.rows.value = String(view.rows);
  }
  const canDelete = !!view && settings.views.length > 1;
  viewModal.delete.classList.toggle("hidden", !canDelete);
  disarmButton(viewModal.delete, t("delete"));
  viewModal.root.classList.remove("hidden");
  viewModal.name.focus();
  viewModal.name.select();
}

// Entry point for the grid size: the view dialog with the columns field ready.
export function openGridSizeFor(view) {
  if (!view) return;
  openViewModal(view);
  viewModal.cols.focus();
  viewModal.cols.select();
}

export function closeViewModal() {
  closeColorDotPop();
  hideRestoringFocus(viewModal.root);
  // The opening tab may have been rebuilt meanwhile.
  if (viewModalOpenerTab && !viewsEl.contains(document.activeElement)) viewTab(viewModalOpenerTab)?.focus({ preventScroll: true });
  viewModalOpenerTab = null;
  viewModalId = null;
}

// Undo for a deleted view: rebuilt through the normal view commands (a new id, never the old
// one) rather than writing the View struct back whole, so members and layouts stay in
// lockstep. The per-size layout arrangement is not restored, only membership and the current
// grid size: the members reflow into free cells, as a resize would. `order` is the tab order
// from before the delete.
export async function restoreDeletedView(deleted, reactivateId, folders = [], order = []) {
  // The view may exist after only some of the steps ran, so the tab bar and the grid are
  // redrawn whatever happens (a thrown step still reaches the undo handler's error toast).
  try {
    await writeState(async () => {
      assignSettings(await invoke("add_view", { name: deleted.name, color: deleted.color || "" }));
      const newId = settings.active_view;
      if (order.includes(deleted.id)) {
        assignSettings(await invoke("reorder_views", { order: order.map((id) => (id === deleted.id ? newId : id)) }));
      }
      assignSettings(await invoke("set_view_grid", { id: newId, cols: deleted.cols, rows: deleted.rows }));
      // Before the members: a folder member must never be seated as a tile of its own.
      await restoreViewFolders(folders, newId, deleted.cols, deleted.rows);
      if (deleted.members && deleted.members.length) {
        const addAll = async () => assignSettings(await invoke("batch_prompts", { ids: deleted.members, action: "addView", color: null, favorite: null, viewId: newId }));
        try {
          await addAll();
        } catch (e) {
          // A view that had more members than cells (the overflow row) is all-or-nothing on the way
          // back in: grow it by the missing rows once, so no member is lost.
          const m = String(e).match(/view-full:(\d+)/);
          let restored = false;
          if (m) {
            const rows = Math.min(val("gridMax"), deleted.rows + Math.ceil(Number(m[1]) / Math.max(1, deleted.cols)));
            try {
              assignSettings(await invoke("set_view_grid", { id: newId, cols: deleted.cols, rows }));
              await addAll();
              restored = true;
            } catch (_) { /* reported below */ }
          }
          if (!restored) batchErrorToast(e);
        }
      }
      if (reactivateId && settings.views.some((v) => v.id === reactivateId)) {
        assignSettings(await invoke("set_active_view", { id: reactivateId }));
      }
    });
  } finally {
    renderViews();
    await renderGrid(true);
    if (!libraryEl.classList.contains("hidden")) renderLibrary();
  }
}

// The grid folders of a deleted view, created anew under the rebuilt one. A cell outside the grid
// (a folder keeps one across resizes) moves to the first cell no other restored folder holds. A
// folder the backend refuses is reported and does not stop the rest.
async function restoreViewFolders(folders, viewId, cols, rows) {
  const inGrid = ([c, r]) => c < cols && r < rows;
  const taken = new Set(folders.filter((f) => inGrid(f.cell)).map((f) => f.cell.join()));
  const known = new Set(prompts.map((p) => p.id));
  for (const f of folders) {
    const members = f.members.filter((id) => known.has(id));
    if (members.length < 2) continue; // a folder needs two prompts
    let cell = f.cell;
    if (!inGrid(cell)) {
      for (let i = 0; i < cols * rows; i++) {
        const free = [i % cols, Math.floor(i / cols)];
        if (!taken.has(free.join())) { cell = free; break; }
      }
      taken.add(cell.join());
    }
    try {
      assignSettings(await invoke("save_tile_folder", { id: "", name: f.name, color: f.color, viewId, cell, members }));
    } catch (err) {
      errToast(err);
    }
  }
}

let viewModalSaving = false; // a double Enter or Enter plus a click must not save twice
let viewDeleting = false; // a double click on Delete (no confirm dialog with undo on) must not delete twice
export async function confirmViewModal() {
  const name = viewModal.name.value.trim();
  if (!name) { viewModal.name.focus(); return; }
  if (viewModalSaving) return;
  viewModalSaving = true;
  // Read once: the dialog may be closed, or opened for another view, while the save runs.
  const id = viewModalId;
  const color = viewModalColor;
  const size = { cols: viewModal.cols.value, rows: viewModal.rows.value };
  try {
    await writeState(async () => {
      if (id) {
        assignSettings(await invoke("rename_view", { id, name }));
        assignSettings(await invoke("set_view_color", { id, color }));
        // Apply the grid size too (clamped to the expert gridMax).
        const view = settings.views.find((v) => v.id === id);
        const cols = clampGrid(size.cols, view?.cols ?? 1);
        const rows = clampGrid(size.rows, view?.rows ?? 1);
        assignSettings(await invoke("set_view_grid", { id, cols, rows }));
      } else {
        assignSettings(await invoke("add_view", { name, color }));
      }
    });
  } catch (err) {
    errToast(err);
    renderViews(); // a rename that already landed shows even though a later step failed
    return;
  } finally {
    viewModalSaving = false;
  }
  if (viewModalId === id) closeViewModal();
  renderViews();
  await renderGrid(true);
}

// A new, empty view with the same name, color and grid size as the source. Its prompts and
// their places are not copied.
export async function duplicateView(v) {
  try {
    await writeState(async () => {
      assignSettings(await invoke("add_view", { name: `${v.name} (${t("duplicateSuffix")})`, color: v.color || "" }));
      const newId = settings.active_view; // add_view switches to the view it just created
      assignSettings(await invoke("set_view_grid", { id: newId, cols: v.cols, rows: v.rows }));
    });
  } catch (err) {
    errToast(err);
  }
  // Also after a refused grid size: the new view already exists and is the active one.
  renderViews();
  await renderGrid(true);
}

// Writes a new grid size for the view on screen. A refused write (settings locked, read-only
// data folder) leaves the size boxes showing what the grid really has.
async function applyViewGrid(view, cols, rows) {
  try {
    assignSettings(await writeState(() => invoke("set_view_grid", { id: view.id, cols, rows })));
  } catch (err) {
    errToast(err);
    const current = activeView();
    $("qg-cols").value = current.cols;
    $("qg-rows").value = current.rows;
    return;
  }
  await renderGrid(true);
}

export function bindViews() {
  // Quick grid-size control (top-right of the layout, active view).
  const applyQuickGrid = async () => {
    const view = activeView();
    const cols = clampGrid($("qg-cols").value, view.cols);
    const rows = clampGrid($("qg-rows").value, view.rows);
    if (cols === view.cols && rows === view.rows) return;
    await applyViewGrid(view, cols, rows);
  };
  attachGridPicker($("qg-cols"), applyQuickGrid);
  attachGridPicker($("qg-rows"), applyQuickGrid);

  // Overhang row: grow the grid one step at a time, capped at gridMax, until the view has
  // enough cells for every member and folder (or it hits the cap, and the row stays; nothing
  // was lost). The write also runs at an unchanged size: it seats members that have no cell.
  $("grid-overflow-grow").addEventListener("click", async () => {
    const view = activeView();
    const gm = val("gridMax");
    let cols = view.cols;
    let rows = view.rows;
    // Archived members count too: the backend seats them like any other.
    const folders = foldersOfView(view.id);
    const inFolder = new Set(folders.flatMap((f) => f.members || []));
    const live = new Set(prompts.map((p) => p.id));
    const wanted = view.members.filter((id) => live.has(id) && !inFolder.has(id)).length + folders.length;
    while (cols * rows < wanted && (cols < gm || rows < gm)) {
      if (cols <= rows && cols < gm) cols++;
      else if (rows < gm) rows++;
      else break;
    }
    await applyViewGrid(view, cols, rows);
  });

  // View add / rename / delete popup.
  viewModal.confirm.addEventListener("click", confirmViewModal);
  // Grid size uses the same dropdown number picker as the main layout; values are applied on
  // Save, so the pick callback is a no-op here.
  attachGridPicker(viewModal.cols, () => {});
  attachGridPicker(viewModal.rows, () => {});
  viewModal.name.addEventListener("keydown", (e) => {
    if (e.key === "Enter" && !e.isComposing) confirmViewModal();
  });
  attachColorDot(viewModal.colorDot, viewModal.colorPopEl);
  viewModal.close.addEventListener("click", closeViewModal);
  viewModal.root.addEventListener("pointerdown", (e) => {
    if (e.target === viewModal.root) closeViewModal();
  });
  // Deletes at once; the Undo toast brings the view back.
  viewModal.delete.addEventListener("click", async () => {
    if (viewDeleting) return;
    viewDeleting = true;
    try {
      const id = viewModalId; // another view's dialog may be open once the delete answers
      // Snapshot before the delete call: `settings` is replaced only once it resolves, so the
      // pre-delete view is still in the current list.
      const deleted = settings.views.find((v) => v.id === id);
      const wasActive = settings.active_view === id;
      const prevActive = settings.active_view;
      // The delete drops the view's grid folders with it, so the undo needs its own copy.
      const folders = (settings.tile_folders || []).filter((f) => f.view_id === id);
      const order = settings.views.map((v) => v.id);
      try {
        assignSettings(await writeState(() => invoke("delete_view", { id })));
      } catch (err) {
        errToast(err);
        return;
      }
      if (viewModalId === id) closeViewModal();
      renderViews();
      await renderGrid(true);
      if (deleted) {
        undoToast(t("viewDeletedToast").replace("{name}", () => deleted.name), () => restoreDeletedView(deleted, wasActive ? null : prevActive, folders, order));
      }
    } finally {
      viewDeleting = false;
    }
  });

}

// Three onboarding examples: placeholder, image, Markdown. Text comes from i18n.js (LANG is
// resolved by the time this runs, see applySettingsCore), so each install sees them in its own
// language.
export const EXAMPLES = [
  { name: "example1Name", text: "example1Text", image: "" },
  { name: "example2Name", text: "example2Text", image: EXAMPLE_IMAGE_DATA_URL },
  { name: "example3Name", text: "example3Text", image: "" },
];

// The backend re-checks "library still empty and never seeded before" itself, so this is safe
// and cheap to call on every launch. Returns the prompts it seeded (empty when the library
// already had something; the backend decides).
export async function seedExamplesIfNeeded() {
  const examples = EXAMPLES.map((e) => ({ name: t(e.name), text: t(e.text), image: e.image }));
  return invoke("seed_example_prompts", { examples }).catch(() => []);
}

export async function updateExamplesBanner() {
  const banner = $("examples-banner");
  if (!banner) return;
  const ids = settings.example_prompt_ids || [];
  const wanted = new Set(ids);
  const stillHere = wanted.size > 0 && prompts.some((p) => wanted.has(p.id));
  if (!stillHere) {
    banner.classList.add("hidden");
    syncBannerStack();
    return;
  }
  const pending = await invoke("example_prompts_pending").catch(() => ids.length);
  banner.classList.toggle("hidden", pending === 0);
  $("examples-dismiss").textContent = t("examplesDismiss").replace("{n}", String(pending));
  syncBannerStack();
}

export function wireNumPop() {
  numPop.className = "num-pop hidden";
  document.body.appendChild(numPop);
}

export function wireViews() {
  // A narrow window scrolls the view tabs sideways; a soft fade marks the hidden side.
  viewsEl.addEventListener("scroll", () => syncEdgeFade(viewsEl), { passive: true });
  if (typeof ResizeObserver === "function") {
    new ResizeObserver(() => syncEdgeFade(viewsEl)).observe(viewsEl);
    // The free width decides which tabs fit, so a resized header lays the bar out again. The
    // bar's own box follows its content, hence the header's brand block is what is watched.
    let lastW = 0;
    new ResizeObserver(() => {
      const w = viewsEl.parentElement.clientWidth;
      if (w === lastW || !settings.views) return;
      lastW = w;
      // Next frame: laying the bar out inside the observer's own delivery would resize the
      // strip it also watches and trip the browser's loop guard.
      requestAnimationFrame(renderViews);
    }).observe(viewsEl.parentElement);
  }
  miniMenu.className = "ctx tab-menu hidden";
  miniMenu.setAttribute("role", "menu");
  document.body.appendChild(miniMenu);
  // Exercised directly by the UI test suite to prove the sequence-number rule without two real
  // drags racing in wall-clock time. Only the test stub defines __SMOKE_ERRORS__; the shipped
  // window carries no hooks.
  if (window.__SMOKE_ERRORS__) {
    window.__runViewMutation = runViewMutation;
    window.__nextViewMutationSeq = () => ++viewMutationSeq;
  }
  window.addEventListener("pointermove", (e) => {
    if (!tabDrag) return;
    if (!tabDrag.moved) {
      if (Math.abs(e.clientX - tabDrag.startX) < DRAG_THRESHOLD &&
          Math.abs(e.clientY - tabDrag.startY) < DRAG_THRESHOLD) return;
      tabDrag.moved = true;
      tabDragBlockClick = true; // the click that follows the drop must not switch views
      tabDrag.el.classList.add("tab-dragging");
    }
    const hit = tabDropTarget(e.clientX, e.clientY);
    const valid = hit && hit !== tabDrag.el && !hit.classList.contains("view-add-top") ? hit : null;
    if (!valid) { markTabDrop(null); return; }
    markTabDrop(valid, tabDropZone(valid, e.clientX));
  });
  // A press the system cancels (focus loss, a touch turned into a gesture) must not leave the
  // drag armed: the next pointermove would keep dragging with the button up.
  window.addEventListener("pointercancel", () => {
    if (!tabDrag) return;
    const d = tabDrag;
    tabDrag = null;
    tabDragBlockClick = false; // no click follows a cancelled press
    d.el.classList.remove("tab-dragging");
    clearTabDropMark(d.target);
  });
  window.addEventListener("pointerup", async (e) => {
    if (!tabDrag) return;
    const d = tabDrag;
    tabDrag = null;
    d.el.classList.remove("tab-dragging");
    clearTabDropMark(d.target);
    if (!d.moved) return;
    // The click that follows the drop is dispatched first; a later one (keyboard) switches again.
    setTimeout(() => { tabDragBlockClick = false; }, 0);
    const target = d.target;
    if (target && d.zone && target.classList.contains("view-btn") && target.dataset.viewId && target.dataset.viewId !== d.viewId) {
      await moveTopLevelSlot(`v:${d.viewId}`, `v:${target.dataset.viewId}`, d.zone);
    }
  });
}
