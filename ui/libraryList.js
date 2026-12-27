// Library list: sorting, paged rendering, rows and their icon actions.
import { $, GRID_PLUS, ICON_EDIT, ICON_TRASH, LANG, assignDrag, assignPrompts, cellKey, flag, invoke, libThumbCache, libraryEl, optFlag, prompts, putIcon, settings, t, toast } from "./core.js";
import { activeView, cellHolders, layoutOf, renderGrid, spareCell } from "./views.js";
import { armDragOut, placeTile } from "./tiles.js";
import { editPrompt } from "./editor.js";
import { foldersOfView } from "./gridFolders.js";
import { openCtx } from "./gridMenus.js";
import { renderStatsPanel } from "./management.js";
import { hideSettings } from "./settingsPanel.js";
import { renderTagFilter, tagsOn } from "./tags.js";
import { tileTimeLines } from "./journal.js";
import { varPreview } from "./floatShared.js";
import { _libObs, assignActiveVidObs, assignGridDirty, assignLibDisplayOrder, assignLibIndexedScores, assignLibItems, assignLibObs, assignLibShown, gridDirty, libFav, libIndexRequest, libIndexedScores, libItems, libQuery, libSelectMode, libSelected, libShown, libTags, libTypes } from "./libraryKernel.js";
import { LIB_HIT_PAGE, archiveHidden, archiveTagName, invalidateLibrarySearch, isArchived, libMatches, libScoreCache, libraryHitsPartial, libraryMatchCount, libraryRowScore, loadMoreSearchHits, markHits, prepareIndexedSearch } from "./librarySearch.js";
import { fillLibraryType } from "./libraryFilters.js";
import { libLabel, makeVideoObserver, maybeBackfillMediaMeta, mediaThumb, mediaTipLine, thumbEl } from "./libraryThumbs.js";
import { libraryCopy, showRowCheck } from "./libraryCopy.js";
import { syncLibraryCols } from "./libraryBind.js";
import { toggleFavoritePrompt, toggleLibSelect, trashPromptWithUndo, updateBatchBar } from "./libraryBatch.js";
import { flipRows } from "./motion.js";

export let lastEdited = {};
export async function refreshLastEdited() {
  if (!flag("promptHistory")) { lastEdited = {}; return; }
  try { lastEdited = await invoke("last_edited_map"); } catch { lastEdited = {}; }
}
// Smart sort: order the library list. The usage-based options gate on smartSort.
export function libSortMode() {
  const raw = settings.ui_texts?.librarySort || "default";
  if ((raw === "mostUsed" || raw === "recentUsed") && !flag("smartSort")) return "default";
  if (raw === "lastEdited" && !flag("promptHistory")) return "default";
  return raw;
}
export function sortLibraryItems(items) {
  const mode = libSortMode();
  const q = libQuery.trim();
  // Each row's sort key is computed once, not on every comparison.
  const keys = new Map();
  const nameOf = (p) => {
    let k = keys.get(p);
    if (k === undefined) { k = libLabel(p).toLowerCase(); keys.set(p, k); }
    return k;
  };
  // One Collator for the whole sort: localeCompare(str, locale) builds a fresh one on every
  // call.
  const collator = new Intl.Collator(LANG);
  const byName = (a, b) => collator.compare(nameOf(a), nameOf(b));
  if (mode === "default") {
    // Default + active query = relevance order (exact/prefix above fuzzy).
    if (q) items.sort((a, b) => (libraryRowScore(b).score - libraryRowScore(a).score) || byName(a, b));
    return;
  }
  if (mode === "name") { items.sort(byName); return; }
  // Usage/recency descending; unused (0) fall last, ties resolve by name.
  if (mode === "mostUsed") {
    items.sort((a, b) => ((settings.usage?.[b.id] || 0) - (settings.usage?.[a.id] || 0)) || byName(a, b));
  } else if (mode === "recentUsed") {
    items.sort((a, b) => ((settings.last_used?.[b.id] || 0) - (settings.last_used?.[a.id] || 0)) || byName(a, b));
  } else if (mode === "lastEdited") {
    items.sort((a, b) => ((lastEdited[b.id] || 0) - (lastEdited[a.id] || 0)) || byName(a, b));
  }
}
export function fillLibrarySort() {
  const sel = $("library-sort");
  if (!sel) return;
  const opts = [["default", "sortDefault"], ["name", "sortName"]];
  if (flag("smartSort")) opts.push(["mostUsed", "sortMostUsed"], ["recentUsed", "sortRecentUsed"]);
  if (flag("promptHistory")) opts.push(["lastEdited", "sortLastEdited"]);
  sel.innerHTML = "";
  for (const [v, k] of opts) {
    const o = document.createElement("option");
    o.value = v; o.textContent = t(k);
    sel.appendChild(o);
  }
  sel.value = libSortMode();
}

// The library was raised over the statistics page by jumpToPrompt. Put it back down;
// `closeBehind` also dismisses the settings underneath (dragging onto the grid needs the
// grid). Returns true if the library was raised at all.
export function dropLibraryFront(closeBehind) {
  if (!document.body.classList.contains("library-front")) return false;
  document.body.classList.remove("library-front");
  if (closeBehind) hideSettings();
  return true;
}
// Close the library and flush any deferred grid rebuild from batch edits.
export function hideLibrary() {
  libraryEl.classList.add("hidden");
  // Prompts may have been edited or deleted while the library was up; the statistics
  // underneath would show the old numbers.
  if (dropLibraryFront(false)) renderStatsPanel($("stats-panel"));
  flushGridDirty();
}

// Redraw the grid that a batch edit in the library left stale.
export function flushGridDirty() {
  if (gridDirty) { assignGridDirty(false); renderGrid(true); }
}

// The library lies above the settings and the help: whoever opens one of those from outside closes
// it first.
export function hideOpenLibrary() {
  if (!libraryEl.classList.contains("hidden")) hideLibrary();
}

// How hard the filters are biting, in the header where the filters are.
export function updateLibraryCount(shown) {
  const count = $("library-count");
  if (!count) return;
  // A prompt the archive toggle hides counts neither as shown nor in the total.
  const all = archiveHidden() ? prompts.filter((p) => !isArchived(p)).length : prompts.length;
  count.textContent = shown === all
    ? String(all)
    : t("libraryCount").replace("{n}", () => shown).replace("{v}", () => all);
  const tabCount = $("library-tab-prompts-count");
  if (tabCount) tabCount.textContent = `(${count.textContent})`;
}

// A big library lets the index answer with its best hits only, when the list can be told from
// them alone: relevance order, no filter that needs a hit's neighbours and no picture hits. The
// starred prompts are named because they float to the top whatever their rank.
const LIB_STARRED_MAX = 5000;
function searchPaging() {
  if (prompts.length < 2 * LIB_HIT_PAGE || optFlag("ocrIndex") || libSortMode() !== "default") return null;
  if (libFav || libTypes.size || (tagsOn() && libTags.size)) return null;
  const favorites = [];
  for (const p of prompts) if (p.favorite && !p.secret) favorites.push(p.id);
  return favorites.length > LIB_STARRED_MAX ? null : { favorites };
}

// The prompts the list shows, in order: filters, the chosen sort (stable), then the favorites float
// to the top (stable otherwise, one pass, not a second sort).
function libraryItems() {
  // An index answer names the only prompts that can match (the confidential ones are scored here,
  // and the picture-text index is off in this path), so the filters run on those alone.
  const named = libIndexedScores && !optFlag("ocrIndex") ? libIndexedScores : null;
  let items = named ? prompts.filter((p) => (p.secret || named.has(p.id)) && libMatches(p)) : prompts.filter(libMatches);
  sortLibraryItems(items);
  if (items.some((p) => p.favorite)) {
    items = items.filter((p) => p.favorite).concat(items.filter((p) => !p.favorite));
  }
  return items;
}

// A rebuild replaces every row, so keyboard focus is handed on to the same control of the same
// row; a row that is gone passes it to the one now in its place.
function holdRowFocus(list) {
  const el = document.activeElement;
  const row = el?.closest?.(".lib-item");
  if (!row || !list.contains(row)) return () => {};
  const at = [...list.querySelectorAll(".lib-item")].indexOf(row);
  const icon = el === row ? null : ["lib-add", "lib-edit", "lib-delete", "lib-fav"].find((c) => el.classList.contains(c));
  return () => {
    const rows = [...list.querySelectorAll(".lib-item")];
    const again = rows.find((r) => r.dataset.id === row.dataset.id) || rows[Math.min(at, rows.length - 1)];
    const next = (icon && again?.querySelector(`.${icon}`)) || again;
    next?.focus({ preventScroll: true });
  };
}

// keepPlace: a change to one row (star, add, delete, image hits, thumbnail backfill) rebuilds
// the rows that were already paged in and puts the scroll position back, instead of falling
// back to the first page at the top. Search, filter, sort and view changes keep the reset.
export function renderLibrary({ keepPlace = false } = {}) {
  if (libQuery.trim()) {
    if (!prepareIndexedSearch(keepPlace, searchPaging())) return;
    assignLibIndexedScores(libIndexRequest.scores);
  } else {
    invalidateLibrarySearch();
    assignLibIndexedScores(null);
  }
  // The switch names the tag it filters by, so a renamed archive tag shows where it is used.
  const archiveTip = t("showArchiveTagged").replace("{name}", () => archiveTagName());
  $("library-archive").closest("label").title = archiveTip;
  const list = $("library-list");
  const prevShown = keepPlace ? libShown : 0;
  const prevTop = keepPlace ? list.scrollTop : 0;
  const refocus = holdRowFocus(list);
  list.innerHTML = "";
  libScoreCache.clear(); // fresh scores each render (query / prompt content may have changed)
  fillLibrarySort();
  fillLibraryType();
  syncLibraryCols();
  libMoreObs?.disconnect();
  libMoreObs = null;
  assignLibItems([]);
  assignLibShown(0);
  if (_libObs) _libObs.disconnect();
  assignLibObs(makeVideoObserver());
  assignActiveVidObs(_libObs);
  renderTagFilter();
  $("library-search").classList.toggle("hidden", !prompts.length);
  $("library-filter-rows").classList.toggle("hidden", !(flag("libraryTypeFilter") || tagsOn() || libTags.size));
  if (!prompts.length) {
    const empty = document.createElement("div");
    empty.className = "hint";
    empty.textContent = t("libraryEmpty");
    list.appendChild(empty);
    assignLibDisplayOrder([]); // nothing on screen: select-all and range select must not reuse the last render
    if (libSelected.size) updateBatchBar();
    updateLibraryCount(0);
    return;
  }
  // Hidden filters keep their default state, so this is inert when they are off.
  const items = libraryItems();
  updateLibraryCount(libraryHitsPartial() ? libraryMatchCount() : items.length);
  if (!items.length) {
    const empty = document.createElement("div");
    empty.className = "hint";
    empty.textContent = t("libraryNoResults");
    list.appendChild(empty);
    assignLibDisplayOrder([]);
    if (libSelected.size) updateBatchBar();
    return;
  }
  const placed = new Set(Object.keys(layoutOf(activeView())));
  // A folder member has no layout entry of its own (the folder draws it), so without this it
  // would show as addable although renderGrid skips ids listed in a folder's members.
  for (const f of foldersOfView(activeView().id)) for (const id of f.members || []) placed.add(id);
  assignLibDisplayOrder(items.map((p) => p.id)); // Range-select uses display order
  if (libSelected.size) updateBatchBar();
  libById = new Map(); // filled as rows are built; only a built row can be clicked
  assignLibItems(items);
  assignLibShown(0);
  libCtx = { placed, hasQuery: !!libQuery.trim() };
  appendLibRows();
  if (keepPlace) {
    // A delete leaves fewer items than before, so the target is clamped to what exists.
    const target = Math.min(prevShown, libItems.length);
    while (libShown < target) appendLibRows();
    list.scrollTop = prevTop;
  }
  refocus();
}
// For a deliberate change of the list: rows on screen glide to their new place.
export const glideLibrary = (options) => flipRows($("library-list"), () => renderLibrary(options));

// One stable function reference for the thumbnail backfill: its repaint is debounced per
// function, and the journal passes its own renderer to the same helper.
const renderLibraryKeepPlace = () => renderLibrary({ keepPlace: true });

// Rows are built a page at a time: a 10000-prompt library would otherwise build 10000 rows on
// every keystroke. libDisplayOrder keeps the whole order, so select-all and range select reach
// rows that are not on screen yet; a row built later picks its selected state up from libSelected.
const LIB_PAGE = 100;
let libCtx = null;
let libById = new Map();
let libMoreObs = null;
function appendLibRows() {
  const list = $("library-list");
  libMoreObs?.disconnect();
  libMoreObs = null;
  list.querySelector(":scope > .lib-more")?.remove();
  const end = Math.min(libItems.length, libShown + LIB_PAGE);
  // Batch through a fragment; appending into the live list forced a reflow per row.
  const frag = document.createDocumentFragment();
  for (let i = libShown; i < end; i++) {
    libById.set(libItems[i].id, libItems[i]);
    frag.appendChild(buildLibRow(libItems[i], libCtx));
  }
  assignLibShown(end);
  list.appendChild(frag);
  showRowCheck();
  if (libShown >= libItems.length && !libraryHitsPartial()) return;
  const more = document.createElement("div");
  more.className = "lib-more";
  more.style.gridColumn = "1 / -1";
  more.style.height = "1px";
  list.appendChild(more);
  libMoreObs = new IntersectionObserver((entries) => {
    if (entries.some((e) => e.isIntersecting)) appendOrFetch();
  }, { root: list, rootMargin: "600px 0px" });
  libMoreObs.observe(more);
}

// The end of the rows: draw the next page of the items, or, with every item drawn and hits still
// at the index, fetch the next page of hits and draw what they add.
function appendOrFetch() {
  if (libShown < libItems.length) appendLibRows();
  else fetchMoreHits();
}
let libFetchingHits = false;
async function fetchMoreHits() {
  if (libFetchingHits) return;
  libFetchingHits = true;
  const request = libIndexRequest;
  try {
    if (!(await loadMoreSearchHits()) || libIndexRequest !== request) return;
  } finally {
    libFetchingHits = false;
  }
  // New hits usually rank below the rows already drawn: those stay and only the next page is built.
  // One that ranks among them (a locale's name order differs from the index's) redraws the list.
  const items = libraryItems();
  const drawn = libItems.slice(0, libShown);
  if (drawn.some((p, i) => items[i] !== p)) {
    renderLibrary({ keepPlace: true });
    return;
  }
  assignLibItems(items);
  assignLibDisplayOrder(items.map((p) => p.id));
  updateLibraryCount(libraryHitsPartial() ? libraryMatchCount() : items.length);
  appendLibRows();
}

function buildLibRow(p, { placed, hasQuery }) {
  const row = document.createElement("button");
  row.type = "button";
  row.className = "lib-item";
  row.dataset.id = p.id; // In-place selection toggle finds the row by id
  row.dataset.flip = p.id;
  // Dim rows that only matched via the typo-tolerant tier.
  const scoreHit = hasQuery ? libraryRowScore(p) : null;
  if (scoreHit?.fuzzy) row.classList.add("lib-fuzzy");
  // Selection state (the checkbox is a CSS ::before shown while the list has .selecting, so
  // toggling select mode never re-renders).
  if (libSelectMode && libSelected.has(p.id)) row.classList.add("lib-selected");
  // The rich tooltip names the row and says what a click does; the row has no copy button.
  row.dataset.tipName = libLabel(p);
  const rowPreview = p.file_path || p.text || "";
  if (rowPreview && rowPreview !== row.dataset.tipName) row.dataset.tipBody = rowPreview;
  row.dataset.tipHint = t("rowClickCopies");
  const rowTimes = tileTimeLines(p.id);
  if (rowTimes) row.dataset.tipTimes = rowTimes;
  const rowMedia = mediaTipLine(p);
  if (rowMedia) row.dataset.tipMedia = rowMedia;

  const body = document.createElement("span");
  body.className = "lib-body";
  const name = document.createElement("span");
  name.className = "lib-name";
  name.textContent = libLabel(p);
  // A search hit inside entry 2+ shows that entry (why the row matched) plus a small
  // "n/total" tag naming it.
  const hitEntry = scoreHit?.entryIndex || 0;
  const hitVariant = hitEntry > 0 ? (p.variants || [])[hitEntry - 1] : null;
  // file_path still wins over a variant hit: a file/image prompt never has variants (the
  // editor gates rotation to text-only prompts).
  const text = document.createElement("span");
  text.className = "lib-text";
  text.textContent = p.file_path || varPreview(hitVariant ?? p.text);
  // Literal hits are marked in the name and the preview; a typo-tolerant or picture hit has
  // no substring to mark. A hit that only lives in the private note gets a label instead.
  const markQ = scoreHit && !scoreHit.fuzzy && !scoreHit.fromImage ? scoreHit.q : "";
  if (markQ) {
    markHits(name, libLabel(p), markQ);
    markHits(text, text.textContent, markQ);
  }
  const nameRow = document.createElement("span");
  nameRow.className = "lib-name-row";
  nameRow.appendChild(name);
  body.appendChild(nameRow);
  if (hitVariant != null) {
    const tag = document.createElement("span");
    tag.className = "lib-rotate-tag";
    tag.textContent = `${hitEntry + 1}/${1 + p.variants.length}`;
    body.appendChild(tag);
  }
  // Otherwise this hit would look like a random match, since neither the name nor the body
  // contains the query.
  if (scoreHit?.fromImage) {
    const imgTag = document.createElement("span");
    imgTag.className = "lib-image-hit-tag";
    imgTag.textContent = t("libFoundInImage");
    body.appendChild(imgTag);
  }
  if (scoreHit && scoreHit.field === "notes" && !scoreHit.fuzzy) {
    const noteTag = document.createElement("span");
    noteTag.className = "lib-note-hit-tag";
    noteTag.textContent = t("libFoundInNote");
    body.appendChild(noteTag);
  }
  body.appendChild(text);
  // Tags are small flat labels beside the name, not controls: at most three, then "+N".
  if (tagsOn() && (p.tags || []).length) {
    const marks = document.createElement("span");
    marks.className = "lib-tag-marks";
    const mark = (label) => {
      const m = document.createElement("span");
      m.className = "tag-mark";
      m.textContent = label;
      marks.appendChild(m);
    };
    for (const tn of p.tags.slice(0, 3)) mark(tn);
    if (p.tags.length > 3) mark(`+${p.tags.length - 3}`);
    nameRow.appendChild(marks);
  }

  // Per-type preview: video plays inline, image/gif as a thumbnail, else a dot.
  row.appendChild(mediaThumb(p, thumbEl(p, libThumbCache)));
  row.appendChild(body);
  maybeBackfillMediaMeta(p, renderLibraryKeepPlace);

  // Add-to-view icon (leftmost of the action group): place on the current layout.
  if (!placed.has(p.id)) {
    const add = document.createElement("span");
    add.className = "icon-btn lib-add row-acts";
    add.title = t("addToLayout");
    add.setAttribute("aria-label", t("addToLayout"));
    putIcon(add, GRID_PLUS);
    libIconKeyable(add);
    row.appendChild(add);
  }
  const edit = document.createElement("span");
  edit.className = "icon-btn lib-edit row-acts";
  edit.setAttribute("aria-label", t("edit"));
  putIcon(edit, ICON_EDIT);
  libIconKeyable(edit);
  row.appendChild(edit);

  const del = document.createElement("span");
  del.className = "icon-btn lib-delete row-acts";
  del.setAttribute("aria-label", t("delete"));
  putIcon(del, ICON_TRASH);
  libIconKeyable(del);
  row.appendChild(del);

  // Star (rightmost, last in tab order): mark/unmark this prompt as a favorite.
  const fav = document.createElement("span");
  fav.className = "icon-btn lib-fav row-acts" + (p.favorite ? " active" : "");
  fav.textContent = "★";
  fav.title = t(p.favorite ? "favoriteRemove" : "favoriteAdd");
  libIconKeyable(fav);
  row.appendChild(fav);

  return row;
}

// The row actions are plain spans inside the row's own button, so they reach the keyboard here
// and the pointer/click/context-menu behaviour of every row goes through the delegated listeners
// bindLibraryList puts on the list.
const LIB_ICON_SEL = ".lib-add, .lib-edit, .lib-fav, .lib-delete";
function libIconKeyable(el) {
  el.tabIndex = 0;
  el.setAttribute("role", "button");
}
function libRowOf(e) {
  const row = e.target.closest?.(".lib-item");
  return row && $("library-list").contains(row) ? row : null;
}
async function libIconAction(icon, id) {
  const p = libById.get(id);
  if (!p) return;
  if (icon.classList.contains("lib-add")) {
    const view = activeView();
    const occupied = cellHolders(layoutOf(view));
    // A folder's cell is not in the layout, but placing a tile onto it is refused.
    for (const f of foldersOfView(view.id)) occupied.set(cellKey(...(f.cell || [0, 0])), f.id);
    const spare = spareCell(occupied, view.cols, view.rows);
    if (!spare) { toast(t("gridFull")); return; }
    await placeTile(p.id, spare.cell[0], spare.cell[1]);
    renderLibrary({ keepPlace: true });
  } else if (icon.classList.contains("lib-fav")) {
    await toggleFavoritePrompt(p);
  } else if (icon.classList.contains("lib-edit")) {
    editPrompt(p.id);
  } else if (icon.classList.contains("lib-delete")) {
    if (!(await trashPromptWithUndo(p.id, p.name))) return;
    assignPrompts(prompts.filter((x) => x.id !== p.id));
    glideLibrary({ keepPlace: true });
    await renderGrid(); // the tile (or its folder) is gone from the grid as well
  }
}
export function bindLibraryList(list) {
  // Backs up the sentinel observer: a scroll near the end draws the next page even if the
  // observer's notification is late.
  list.addEventListener("scroll", () => {
    if ((libShown < libItems.length || libraryHitsPartial()) && list.scrollHeight - list.scrollTop - list.clientHeight < 600) appendOrFetch();
  }, { passive: true });
  // Every row gets the same actions menu a grid tile has; the image and video editors are
  // entries of it.
  list.addEventListener("contextmenu", (e) => {
    const row = libRowOf(e);
    if (!row) return;
    e.preventDefault();
    e.stopPropagation();
    openCtx(row.dataset.id, e.clientX, e.clientY);
  });
  list.addEventListener("pointerdown", (e) => {
    const row = libRowOf(e);
    if (!row) return;
    if (e.target.closest(LIB_ICON_SEL)) { e.stopPropagation(); return; }
    if (libSelectMode) return; // no drag while multi-selecting
    if (e.button !== 0) return;
    const id = row.dataset.id;
    const out = armDragOut(row, e, () => prompts.find((x) => x.id === id));
    assignDrag({ id, startX: e.clientX, startY: e.clientY, moved: false, el: row, fromLibrary: true, out });
  });
  list.addEventListener("keydown", (e) => {
    if (e.key !== "Enter" && e.key !== " ") return;
    const icon = e.target.closest?.(LIB_ICON_SEL);
    if (!icon || !libRowOf(e)) return;
    e.preventDefault();
    e.stopPropagation();
    icon.click();
  });
  list.addEventListener("click", (e) => {
    const row = libRowOf(e);
    if (!row) return;
    const icon = e.target.closest(LIB_ICON_SEL);
    if (icon) {
      e.stopPropagation();
      libIconAction(icon, row.dataset.id);
      return;
    }
    if (libSelectMode) { toggleLibSelect(row.dataset.id, e.shiftKey); return; }
    const p = libById.get(row.dataset.id);
    if (p) libraryCopy(p);
  });
}
