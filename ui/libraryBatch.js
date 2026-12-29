// Batch operations in the library and the grid: selection, tags, trash, export.
import { $, COLORS, LANG, adoptRestored, assignPrompts, assignSettings, errToast, gridEl, gridSelected, invoke, libraryEl, openColorPop, prompts, settings, t, toast, undoToast } from "./core.js";
import { allTags, tagKey, tagsOn } from "./tags.js";
import { buildSwatches } from "./editor.js";
import { confirmDialog } from "./dialog.js";
import { pruneChain } from "./chain.js";
import { fitAllTiles } from "./tiles.js";
import { isValuePopOpen } from "./selectpop.js";
import { patchPromptTile, renderGrid, renderViews, writeState } from "./views.js";
import { assignGridDirty, assignLibDisplayOrder, assignLibItems, assignLibLastId, assignLibSelectMode, assignLibShown, libDisplayOrder, libItems, libLastId, libSelected, libShown } from "./libraryKernel.js";
import { ensureArchiveTagName, invalidateLibrarySearch, libMatches, libraryHitsPartial } from "./librarySearch.js";
import { renderLibrary, updateLibraryCount, glideLibrary } from "./libraryList.js";
import { flipRows } from "./motion.js";

// ---- Batch operations ----
export function setLibSelectMode(on) {
  assignLibSelectMode(on);
  if (!on) { libSelected.clear(); assignLibLastId(null); }
  const btn = $("library-select-btn");
  btn?.classList.toggle("active", on);
  btn?.setAttribute("aria-pressed", String(on));
  $("lib-batch-bar").classList.toggle("hidden", !on);
  // Toggle the checkbox column via a class, with no list rebuild.
  $("library-list").classList.toggle("selecting", on);
  if (on) { buildBatchColors(); fillBatchViews(); }
  applyLibSelectionDom();
  updateBatchBar();
}
export function toggleLibSelect(id, shift) {
  if (shift && libLastId && libDisplayOrder.includes(libLastId) && libDisplayOrder.includes(id)) {
    const a = libDisplayOrder.indexOf(libLastId), b = libDisplayOrder.indexOf(id);
    const [lo, hi] = a < b ? [a, b] : [b, a];
    const add = !libSelected.has(id); // extend using the target's new state
    for (let i = lo; i <= hi; i++) { if (add) libSelected.add(libDisplayOrder[i]); else libSelected.delete(libDisplayOrder[i]); }
  } else {
    if (libSelected.has(id)) libSelected.delete(id); else libSelected.add(id);
  }
  assignLibLastId(id);
  applyLibSelectionDom(); // in-place class toggle: no full re-render (fast on 1000s)
  updateBatchBar();
}
// Reflect the current selection onto the visible rows without rebuilding the list.
export function applyLibSelectionDom() {
  for (const row of $("library-list").querySelectorAll(".lib-item")) {
    row.classList.toggle("lib-selected", libSelected.has(row.dataset.id));
  }
}
export function updateBatchBar() {
  const n = libSelected.size;
  // Selected prompts a search or filter took off the list. Unknown while hits are still loading.
  const listed = libraryHitsPartial() ? null : new Set(libDisplayOrder);
  const unlisted = listed ? [...libSelected].filter((id) => !listed.has(id)).length : 0;
  $("lib-batch-count").textContent = t(unlisted ? "selectedCountHidden" : "selectedCount")
    .replace("{n}", n.toLocaleString(LANG)).replace("{h}", unlisted.toLocaleString(LANG));
  const bar = $("lib-batch-bar");
  const tagsEnabled = tagsOn();
  $("lib-batch-tag-add").classList.toggle("hidden", !tagsEnabled);
  $("lib-batch-tag-remove").classList.toggle("hidden", !tagsEnabled);
  bar.querySelectorAll("button, select").forEach((el) => {
    if (["lib-batch-all", "lib-batch-none"].includes(el.id)) return; // always usable
    el.disabled = n === 0;
  });
  $("lib-batch-compare").disabled = n !== 2;
}
// A deleted prompt leaves the library selection and the chain, whichever route deleted it (the grid's own
// selection is pruned by its redraw).
export function dropFromLibSelection(ids) {
  pruneChain(ids);
  let dropped = false;
  for (const id of ids) {
    if (libSelected.delete(id)) dropped = true;
    if (id === libLastId) assignLibLastId(null);
  }
  if (dropped) updateBatchBar();
}
// Same free-color palette as the editor (buildSwatches + openColorPop). No selection is
// marked, since a batch can hold prompts of different colors.
export function buildBatchColors(wrapId = "lib-batch-colors") {
  const wrap = $(wrapId);
  const palette = COLORS.join(",");
  if (!wrap || wrap.dataset.palette === palette) return; // rebuilt only when the palette changed
  wrap.dataset.palette = palette;
  wrap.innerHTML = "";
  const grid = wrapId === "grid-batch-colors";
  const run = (color, ids) => (grid ? doGridBatch : doBatch)("color", { color }, ids);
  // The free picker's SV field fires onPick on every drag frame (cheap for the editor's local
  // preview); a batch write per frame would spam the backend and clear the selection
  // mid-drag, so settle before committing. The ids are those of the opening: the first colour
  // clears the selection, a second one still means the same prompts. One timer per bar.
  let timer = 0;
  const debouncedRun = (color, ids) => {
    if (!ids.length) return;
    clearTimeout(timer);
    timer = setTimeout(() => run(color, ids), 200);
  };
  // A preset also drops a free colour still waiting, which would write over it.
  buildSwatches(wrap, "", (color) => { clearTimeout(timer); run(color); }, (anchor, cur) => {
    const ids = [...(grid ? gridSelected : libSelected)];
    openColorPop(anchor, cur, (color) => debouncedRun(color, ids));
  });
}
export function fillBatchViews(selId = "lib-batch-view") {
  const sel = $(selId);
  if (!sel) return;
  sel.innerHTML = "";
  for (const v of settings.views || []) {
    const o = document.createElement("option");
    o.value = v.id; o.textContent = v.name;
    sel.appendChild(o);
  }
  if (settings.active_view) sel.value = settings.active_view;
}

// The one favorite toggle: the library star and the tile menu entry both land here.
export async function toggleFavoritePrompt(p) {
  let favorite = p.favorite = !p.favorite;
  try {
    await writeState(() => invoke("set_favorite", { id: p.id, favorite }));
  } catch (err) {
    favorite = p.favorite = !favorite; // backend rolled back on a failed save: mirror it locally
    errToast(err);
  }
  // The list may have been fetched anew meanwhile: only the star is set on what is there now.
  const now = prompts.find((x) => x.id === p.id);
  if (now) now.favorite = favorite;
  patchPromptTile(now); // the tile's favorite badge; no tile on this grid, nothing happens
  if (!libraryEl.classList.contains("hidden")) glideLibrary({ keepPlace: true });
}

// ---- Grid bulk selection: reuses the same batch_prompts backend, its own
// selection state and toolbar (folder tiles are excluded, see gridSelected). ----
export function toggleGridSelect(id) {
  if (gridSelected.has(id)) gridSelected.delete(id); else gridSelected.add(id);
  const was = document.body.classList.contains("grid-selecting");
  const now = gridSelected.size > 0;
  document.body.classList.toggle("grid-selecting", now);
  applyGridSelectionDom();
  updateGridBatchBar();
  // The composer folds away only at the 0<->1 transition: refit tile text then, not on every
  // checkbox click.
  if (was !== now) fitAllTiles();
}
export function applyGridSelectionDom() {
  for (const tile of gridEl.querySelectorAll(".tile")) {
    tile.classList.toggle("grid-selected", gridSelected.has(tile.dataset.id));
  }
}
export function updateGridBatchBar() {
  const n = gridSelected.size;
  const bar = $("grid-batch-bar");
  const wasHidden = !bar || bar.classList.contains("hidden");
  bar?.classList.toggle("hidden", n === 0);
  const count = $("grid-batch-count");
  if (count) count.textContent = t("selectedCount").replace("{n}", n.toLocaleString(LANG));
  // Favorites and archive hide through flag classes in the stylesheet; the tag buttons follow
  // the same gate as the rest of the tag UI.
  const tagsEnabled = tagsOn();
  $("grid-batch-tag-add").classList.toggle("hidden", !tagsEnabled);
  $("grid-batch-tag-remove").classList.toggle("hidden", !tagsEnabled);
  // The palette is built once. The view list is refilled only when a selection starts (the bar
  // was hidden), so a view picked while ticking more tiles survives each click.
  if (n > 0) {
    buildBatchColors("grid-batch-colors");
    if (wasHidden) fillBatchViews("grid-batch-view");
  }
}
// True when a dialog other than `selfId` is open, so Escape belongs to the main
// dispatcher and a selection must stay alive. A library raised over the settings
// (statistics page) or the duplicate dialog is the topmost thing, so those do not count.
export function otherOverlayOpen(selfId) {
  if (isValuePopOpen()) return true; // an open value list takes Escape first
  if (!$("ctx").classList.contains("hidden")) return true; // so does an open tile menu
  const under = document.body.classList.contains("library-front") ? ["settings", "dupes-modal"] : [];
  return [...document.querySelectorAll(".overlay:not(.hidden)")].some((o) => o.id !== selfId && !under.includes(o.id));
}
export function clearGridSelection() {
  const was = document.body.classList.contains("grid-selecting");
  gridSelected.clear();
  document.body.classList.remove("grid-selecting");
  applyGridSelectionDom();
  updateGridBatchBar();
  if (was) fitAllTiles(); // composer reappeared: refit tile text to the new height
}
// A ticked tile that left the grid (hidden, moved, trashed, archived) leaves the selection too:
// a batch action only reaches what is on screen.
export function pruneGridSelection() {
  if (!gridSelected.size) return;
  const shown = new Set([...gridEl.querySelectorAll(".tile")].map((tile) => tile.dataset.id));
  const size = gridSelected.size;
  for (const id of gridSelected) if (!shown.has(id)) gridSelected.delete(id);
  if (gridSelected.size === size) return;
  document.body.classList.toggle("grid-selecting", gridSelected.size > 0);
  updateGridBatchBar();
}
// addView is all-or-nothing on the backend: a full target view rejects the whole batch with
// one error string instead of silently dropping ids.
export function batchErrorToast(e) {
  if (String(e).includes("view-full")) toast(t("gridFull")); else errToast(e);
}
// The backend call of a batch action plus the same change on the local prompt list, shared
// by the grid and the library selection. Returns whether the batch went through (same
// contract as doBatch); false means the backend refused (already toasted) and nothing
// changed locally.
async function mirrorBatch(action, ids, extra = {}) {
  const idset = new Set(ids);
  try {
    // The backend returns only settings (no prompt echo), so a batch over image-heavy prompts
    // does not re-serialise every base64 blob over IPC.
    assignSettings(await writeState(() => invoke("batch_prompts", {
      ids, action,
      color: extra.color ?? null,
      favorite: extra.favorite ?? null,
      viewId: extra.viewId ?? null,
      tag: extra.tag ?? null,
    })));
  } catch (e) { batchErrorToast(e); return false; }
  if (action === "delete") assignPrompts(prompts.filter((p) => !idset.has(p.id)));
  else if (action === "color") { for (const p of prompts) if (idset.has(p.id)) p.color = extra.color ?? ""; }
  else if (action === "favorite") { for (const p of prompts) if (idset.has(p.id)) p.favorite = extra.favorite ?? true; }
  else if (action === "tag-add") {
    const key = tagKey(extra.tag);
    for (const p of prompts) {
      if (idset.has(p.id) && !(p.tags || []).some((t) => tagKey(t) === key)) p.tags = [...(p.tags || []), extra.tag];
    }
  } else if (action === "tag-remove") {
    const key = tagKey(extra.tag);
    for (const p of prompts) if (idset.has(p.id)) p.tags = (p.tags || []).filter((t) => tagKey(t) !== key);
  }
  if (action === "tag-add" || action === "tag-remove") invalidateLibrarySearch();
  return true;
}

// `onIds` pins the ids a caller already captured (a delete snapshots placements first, and a tile
// ticked during that wait must not be deleted unrecorded); without it the current selection is used.
export async function doGridBatch(action, extra = {}, onIds = null) {
  const ids = onIds ? [...onIds] : [...gridSelected];
  if (!ids.length) return false;
  if (!(await mirrorBatch(action, ids, extra))) return false;
  clearGridSelection();
  await renderGrid(true);
  return true;
}
// A real move, not just "also in": drop the current view's placement, then place into the
// target, keeping the invariant that a prompt lives in exactly one view.
export async function doGridMove(targetViewId) {
  const ids = [...gridSelected];
  if (!ids.length || !targetViewId) return;
  try {
    // One moveView call changes both layouts in the same backend settings write, so a crash
    // mid-call cannot leave a tile placed in both views.
    assignSettings(await writeState(() => invoke("batch_prompts", { ids, action: "moveView", color: null, favorite: null, viewId: targetViewId, fromViewId: settings.active_view })));
  } catch (e) { batchErrorToast(e); return; }
  clearGridSelection();
  await renderGrid(true);
}

// Returns whether the batch went through, so a caller showing its own "done" toast never
// reports success over a failure batchErrorToast already surfaced.
// `onIds` pins the ids a caller already captured, as in doGridBatch.
export async function doBatch(action, extra = {}, onIds = null) {
  const ids = onIds ? [...onIds] : [...libSelected];
  if (!ids.length) return false;
  const idset = new Set(ids);
  if (!(await mirrorBatch(action, ids, extra))) return false;
  // The grid sits hidden behind the library modal; rebuilding it is deferred until the library
  // closes.
  assignGridDirty(true);
  if (action === "delete") {
    // Remove the deleted rows in place instead of rebuilding the whole list.
    // One pass over the rows, not one list scan per deleted id.
    flipRows($("library-list"), () => {
      for (const row of $("library-list").querySelectorAll(".lib-item")) {
        if (idset.has(row.dataset.id)) row.remove();
      }
    });
    assignLibDisplayOrder(libDisplayOrder.filter((x) => !idset.has(x)));
    // The rows still rendered are the survivors among the first libShown items; the paging
    // counter has to follow, or the prompts that move up never get a row.
    assignLibShown(libItems.slice(0, libShown).filter((p) => !idset.has(p.id)).length);
    assignLibItems(libItems.filter((p) => !idset.has(p.id)));
    // Only the ids that were sent: a row picked while the call was pending stays selected.
    for (const id of ids) libSelected.delete(id);
    pruneChain(ids);
    if (idset.has(libLastId)) assignLibLastId(null);
    // An emptied list needs its hint; otherwise only the counts above it are stale.
    if (!libDisplayOrder.length) renderLibrary();
    // A partly answered search knows only its loaded hits, so the index is asked for the total.
    else if (libraryHitsPartial()) renderLibrary({ keepPlace: true });
    else updateLibraryCount(prompts.filter(libMatches).length);
  } else {
    // favorite/color/view can reorder or change row content → one rebuild.
    if (action === "addView" || action === "removeView" || action === "moveView") renderViews();
    glideLibrary({ keepPlace: true });
  }
  updateBatchBar();
  return true;
}

// Undo for a batch tag add/remove: only the ids the original action touched, inverted, so a
// prompt that already carried the tag before the batch is left alone by the undo too.
export async function restoreBatchTag(inverseAction, ids, tag) {
  if (!ids.length) return;
  try {
    assignSettings(await writeState(() => invoke("batch_prompts", { ids, action: inverseAction, color: null, favorite: null, viewId: null, tag })));
  } catch (err) { errToast(err); return; }
  const key = tagKey(tag);
  const idset = new Set(ids);
  for (const p of prompts) {
    if (!idset.has(p.id)) continue;
    if (inverseAction === "tag-add" && !(p.tags || []).some((x) => tagKey(x) === key)) p.tags = [...(p.tags || []), tag];
    else if (inverseAction === "tag-remove") p.tags = (p.tags || []).filter((x) => tagKey(x) !== key);
  }
  invalidateLibrarySearch();
  if (libraryEl.classList.contains("hidden")) {
    assignGridDirty(false);
    await renderGrid(true); // the undo came from the grid's own selection bar
  } else {
    assignGridDirty(true);
    glideLibrary({ keepPlace: true });
  }
}

// Deletes one prompt (it goes to the trash) and offers Undo, which puts it back where
// it was. Returns true on success; "gone" when the prompt was already deleted (a second click or
// another window got there first: nothing to undo, the caller still closes and refreshes like after
// a success); false when the delete failed (message shown) or one is already running for this id.
const trashing = new Set(); // ids with a trash call in flight: a double click must not trash twice
export async function trashPromptWithUndo(id, name) {
  if (trashing.has(id)) return false;
  trashing.add(id);
  try {
    const found = prompts.find((x) => x.id === id);
    const label = String(name || "").trim() || Array.from(String(found?.text || "").trim()).slice(0, 40).join("");
    const placements = await invoke("placement_snapshot", { ids: [id] }).catch(() => null);
    let removed;
    try {
      removed = await writeState(() => invoke("delete_prompt", { id }));
    } catch (err) {
      errToast(err);
      return false;
    }
    dropFromLibSelection([id]);
    if (removed === false) return "gone"; // already in the trash: no second undo toast
    undoToast(t("promptTrashedToast").replace("{name}", () => label), () => restoreBatchDelete([id], placements));
    return true;
  } finally {
    trashing.delete(id);
  }
}

// Undo for a batch delete: every deleted prompt went to the trash, not gone for good.
// The caller hands in the placement snapshot it took before deleting.
export async function restoreBatchDelete(ids, placements) {
  // With the placement snapshot taken before the delete, one command puts every prompt back
  // where it was (views, cells, pill, folders); without it (the snapshot call failed) each one
  // falls back to a fresh cell in the active view.
  if (placements && placements.length) {
    try {
      const st = await writeState(() => invoke("restore_prompts_batch", { placements }));
      assignPrompts(st.prompts);
      assignSettings(st.settings);
      assignGridDirty(true);
      await renderGrid(true);
      if (!libraryEl.classList.contains("hidden")) glideLibrary({ keepPlace: true });
      return;
    } catch (err) { errToast(err); }
  }
  for (const id of ids) {
    try {
      adoptRestored(await writeState(() => invoke("restore_prompt", { id })));
    } catch (err) { errToast(err); }
  }
  assignGridDirty(true);
  await renderGrid(true);
  if (!libraryEl.classList.contains("hidden")) glideLibrary({ keepPlace: true });
}

// A typed name in the spelling the library already has; a new name stays as typed.
function knownTag(raw) {
  const tag = (raw || "").trim();
  const key = tagKey(tag);
  return allTags().find((name) => tagKey(name) === key) || tag;
}

// The batch tag and archive actions, shared by the library bar and the grid bar: `ids` is the
// selection of whichever window asked, `run(action, extra)` its own runner (doBatch or
// doGridBatch), returning whether the batch went through.
export async function batchTagAdd(ids, run) {
  if (!ids.length) return;
  const raw = await confirmDialog({
    title: t("batchTagAdd"),
    message: t("batchTagAddMsg").replace("{n}", String(ids.length)),
    confirmLabel: t("batchTagAdd"),
    input: { type: "text", placeholder: t("tagsPh"), datalist: allTags() },
    danger: false,
  });
  const tag = knownTag(raw);
  if (!tag) return;
  const key = tagKey(tag);
  const idset = new Set(ids);
  const changedIds = prompts.filter((p) => idset.has(p.id) && !(p.tags || []).some((x) => tagKey(x) === key)).map((p) => p.id);
  if (await run("tag-add", { tag })) {
    undoToast(t("batchTagAddDone").replace("{n}", String(changedIds.length)), () => restoreBatchTag("tag-remove", changedIds, tag));
  }
}
export async function batchTagRemove(ids, run) {
  if (!ids.length) return;
  const raw = await confirmDialog({
    title: t("batchTagRemove"),
    message: t("batchTagRemoveMsg").replace("{n}", String(ids.length)),
    confirmLabel: t("batchTagRemove"),
    input: { type: "text", placeholder: t("tagsPh"), datalist: allTags() },
    danger: false,
  });
  const tag = knownTag(raw);
  if (!tag) return;
  const key = tagKey(tag);
  const idset = new Set(ids);
  const changedIds = prompts.filter((p) => idset.has(p.id) && (p.tags || []).some((x) => tagKey(x) === key)).map((p) => p.id);
  if (await run("tag-remove", { tag })) {
    undoToast(t("batchTagRemoveDone").replace("{n}", String(changedIds.length)), () => restoreBatchTag("tag-add", changedIds, tag));
  }
}
export async function batchArchive(ids, run) {
  if (!ids.length) return;
  const tag = await ensureArchiveTagName();
  const key = tagKey(tag);
  const idset = new Set(ids);
  const changedIds = prompts.filter((p) => idset.has(p.id) && !(p.tags || []).some((x) => tagKey(x) === key)).map((p) => p.id);
  if (await run("tag-add", { tag })) {
    undoToast(t("batchArchiveDone").replace("{n}", String(changedIds.length)), () => restoreBatchTag("tag-remove", changedIds, tag));
  }
}

// Asked only when the export set holds a confidential entry. `null` means the whole export
// was cancelled here; otherwise a boolean, default false matching the OK button/Enter key.
export async function confirmSecretExport(idFilter, format) {
  const n = prompts.filter((p) => p.secret && (!idFilter || idFilter.has(p.id))).length;
  if (!n) return false;
  // Only the JSON file carries the confidential flag; other formats can only leave these
  // entries out.
  if (format !== "json") {
    const go = await confirmDialog({
      title: t("secretExportTitle"),
      message: t("secretExportSkipMsg").replace("{n}", String(n)),
      confirmLabel: t("secretExportExclude"),
      danger: false,
    });
    return go ? false : null;
  }
  const choice = await confirmDialog({
    title: t("secretExportTitle"),
    message: t("secretExportMsg").replace("{n}", String(n)),
    confirmLabel: t("secretExportExclude"),
    altLabel: t("secretExportInclude"),
    danger: false,
  });
  if (choice === false) return null; // Cancel: abort the export entirely
  return choice === "alt";
}

export async function batchExport(format, ids) {
  if (!ids.length) return;
  const includeSecrets = await confirmSecretExport(new Set(ids), format);
  if (includeSecrets === null) return;
  try {
    const n = await invoke("export_prompts", { format, ids, includeSecrets });
    toast(t("exportDone").replace("{n}", String(n)));
  } catch (e) {
    if (String(e) !== "canceled") errToast(e);
  }
}
