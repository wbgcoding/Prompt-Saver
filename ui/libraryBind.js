// Library window wiring: header controls, list events, open and close.
import { $, debounced, errToast, flag, gridEl, gridSelected, invoke, libraryEl, libraryTab, prompts, settings, t, undoToast, val } from "./core.js";
import { attachSelectPicker } from "./selectpop.js";
import { fillVideoFormatSelect } from "./floatShared.js";
import { keepHeight } from "./motion.js";
import { openCompareView } from "./management.js";
import { refreshClipInbox, setLibraryTab } from "./journal.js";
import { tagKey } from "./tags.js";
import { wireSearchSuggest } from "./windowChrome.js";
import { assignLibFav, assignLibLastId, assignLibQuery, assignLibSelectMode, assignLibShowArchive, libDisplayOrder, libFav, libPresetQuery, libSelectMode, libSelected, libTypes, presetLibQuery } from "./libraryKernel.js";
import { applyGridSelectionDom, applyLibSelectionDom, batchArchive, batchExport, batchTagAdd, batchTagRemove, clearGridSelection, doBatch, doGridBatch, doGridMove, otherOverlayOpen, restoreBatchDelete, restoreBatchTag, setLibSelectMode, updateBatchBar, updateGridBatchBar } from "./libraryBatch.js";
import { applyPinnedSearch, archiveTagName, libraryHitsPartial, loadMoreSearchHits, pinCurrentSearch } from "./librarySearch.js";
import { bindLibraryList, hideLibrary, refreshLastEdited, renderLibrary, glideLibrary } from "./libraryList.js";
import { fillLibraryType, storeTypeFilter, typeFilterOf } from "./libraryFilters.js";

// Reflect the close-after-copy flag on the library header checkbox.
export function syncLibraryToggle() {
  $("library-close-toggle").checked = flag("closeAfterCopy");
}

// Library list columns: the expert value is the one place that decides it.
export const libCols = () => Math.round(val("libraryCols"));
export function syncLibraryCols() {
  $("library-list").style.setProperty("--lib-cols", libCols());
}

export function bindLibrary() {
  keepHeight(document.querySelector("#library > .modal"), "var(--full-modal-h)");
  bindLibraryList($("library-list"));
  $("library-btn").addEventListener("click", async () => {
    const preset = libPresetQuery ?? "";
    presetLibQuery(null);
    // Two independent reads: the panel waits for the slower one, not for their sum.
    await Promise.all([refreshLastEdited(), refreshClipInbox()]);
    assignLibQuery(preset);
    $("library-q").value = preset;
    // The type pick is remembered per window; search, colour and favourites are not.
    // A pick stored by an older version may hold several types: the first one stays.
    libTypes.clear();
    for (const type of typeFilterOf("libTypeFilter")) { libTypes.add(type); break; }
    fillLibraryType();
    assignLibFav(false);
    $("library-fav").classList.remove("active");
    assignLibShowArchive(false);
    $("library-archive").checked = false;
    assignLibSelectMode(false); libSelected.clear(); assignLibLastId(null);
    $("library-select-btn").classList.remove("active");
    $("library-select-btn").setAttribute("aria-pressed", "false");
    $("lib-batch-bar").classList.add("hidden");
    syncLibraryToggle();
    libraryEl.classList.remove("hidden");
    setLibraryTab(libraryTab);
    if (libraryTab === "prompts" && flag("searchAutofocus")) $("library-q").focus();
  });
  $("library-tab-prompts").addEventListener("click", () => setLibraryTab("prompts"));
  $("library-tab-history").addEventListener("click", () => setLibraryTab("history"));
  // "Close after copy" checkbox in the library header (mirrors the expert flag).
  $("library-close-toggle").addEventListener("change", async (e) => {
    const enabled = e.target.checked;
    settings.ui_flags = { ...(settings.ui_flags || {}), closeAfterCopy: enabled };
    try { await invoke("set_ui_flag", { key: "closeAfterCopy", enabled }); } catch (err) { settings.ui_flags = { ...(settings.ui_flags || {}), closeAfterCopy: !enabled }; errToast(err); }
    syncLibraryToggle();
  });
  const renderLibraryDebounced = debounced(renderLibrary);
  $("library-q").addEventListener("input", (e) => {
    assignLibQuery(e.target.value);
    // The search and the picture text lookup render once their answers are in.
    renderLibraryDebounced();
  });
  wireSearchSuggest($("library-q"), { onPickPinned: applyPinnedSearch });
  $("library-search-pin").addEventListener("click", () => pinCurrentSearch());
  $("library-sort").addEventListener("change", (e) => {
    settings.ui_texts = { ...(settings.ui_texts || {}), librarySort: e.target.value };
    invoke("set_ui_text", { key: "librarySort", value: e.target.value }).catch((err) => errToast(err));
    glideLibrary();
  });
  $("library-type").addEventListener("change", (e) => {
    libTypes.clear();
    if (e.target.value !== "all") libTypes.add(e.target.value);
    storeTypeFilter(libTypes, "libTypeFilter");
    glideLibrary();
  });
  $("library-fav").addEventListener("click", () => {
    assignLibFav(!libFav);
    $("library-fav").classList.toggle("active", libFav);
    glideLibrary();
  });
  $("library-archive").addEventListener("change", (e) => {
    assignLibShowArchive(e.target.checked);
    glideLibrary();
  });
  $("library-select-btn").addEventListener("click", () => setLibSelectMode(!libSelectMode));
  $("lib-batch-all").addEventListener("click", async () => {
    // A search answered with its best hits only: select-all means every match, so fetch the rest.
    if (libraryHitsPartial()) {
      if (await loadMoreSearchHits(true)) renderLibrary({ keepPlace: true });
      // The rest did not arrive: selecting only the loaded hits would let a batch act on a subset
      // of the count shown, so nothing is selected.
      if (libraryHitsPartial()) { errToast("search-hits-incomplete"); return; }
    }
    for (const id of libDisplayOrder) libSelected.add(id);
    applyLibSelectionDom();
    updateBatchBar();
  });
  $("lib-batch-none").addEventListener("click", () => { libSelected.clear(); assignLibLastId(null); applyLibSelectionDom(); updateBatchBar(); });
  $("lib-batch-fav").addEventListener("click", () => doBatch("favorite", { favorite: true }));
  $("lib-batch-unfav").addEventListener("click", () => doBatch("favorite", { favorite: false }));
  $("lib-batch-addview").addEventListener("click", () => doBatch("addView", { viewId: $("lib-batch-view").value }));
  $("lib-batch-removeview").addEventListener("click", () => doBatch("removeView", { viewId: $("lib-batch-view").value }));
  $("lib-batch-tag-add").addEventListener("click", () => batchTagAdd([...libSelected], doBatch));
  $("lib-batch-tag-remove").addEventListener("click", () => batchTagRemove([...libSelected], doBatch));
  $("lib-batch-archive").addEventListener("click", () => batchArchive([...libSelected], doBatch));
  $("lib-batch-unarchive").addEventListener("click", async () => {
    if (!libSelected.size) return;
    const tag = archiveTagName();
    const key = tagKey(tag);
    const changedIds = prompts.filter((p) => libSelected.has(p.id) && (p.tags || []).some((x) => tagKey(x) === key)).map((p) => p.id);
    if (await doBatch("tag-remove", { tag })) {
      undoToast(t("batchUnarchiveDone").replace("{n}", String(changedIds.length)), () => restoreBatchTag("tag-add", changedIds, tag));
    }
  });
  // Only meaningful at exactly two selected (updateBatchBar disables it otherwise); opens the
  // same compare view as a tile's context menu.
  $("lib-batch-compare").addEventListener("click", () => {
    if (libSelected.size !== 2) return;
    openCompareView([...libSelected]);
  });
  $("lib-batch-export").addEventListener("click", () => batchExport($("lib-batch-format").value, [...libSelected]));
  $("lib-batch-delete").addEventListener("click", async (e) => {
    const btn = e.currentTarget;
    const ids = [...libSelected];
    const n = ids.length;
    // A second click while the first delete is still running would delete the same ids again.
    if (!n || btn.disabled) return;
    btn.disabled = true;
    try {
      const placements = await invoke("placement_snapshot", { ids }).catch(() => null);
      if (await doBatch("delete", {}, ids)) {
        undoToast(t("batchDeleteDone").replace("{n}", String(n)), () => restoreBatchDelete(ids, placements));
      }
    } finally {
      // The delete emptied the selection: the bar decides which buttons are usable now.
      updateBatchBar();
    }
  });
  // Esc leaves selection mode before it closes the library (capture beats the overlay).
  document.addEventListener("keydown", (e) => {
    if (e.key === "Escape" && libSelectMode && !libraryEl.classList.contains("hidden") && !otherOverlayOpen("library")) {
      e.stopPropagation();
      setLibSelectMode(false);
    }
  }, true);
  // Grid batch toolbar wiring, same shape as the library's with its own state. "All" means
  // every prompt tile on screen; folder tiles carry no select button and stay out.
  $("grid-batch-all").addEventListener("click", () => {
    for (const tile of gridEl.querySelectorAll(".tile")) {
      if (tile.dataset.id && tile.querySelector(":scope > .tile-select")) gridSelected.add(tile.dataset.id);
    }
    document.body.classList.toggle("grid-selecting", gridSelected.size > 0);
    applyGridSelectionDom();
    updateGridBatchBar();
  });
  $("grid-batch-none").addEventListener("click", clearGridSelection);
  $("grid-batch-fav").addEventListener("click", () => doGridBatch("favorite", { favorite: true }));
  $("grid-batch-unfav").addEventListener("click", () => doGridBatch("favorite", { favorite: false }));
  $("grid-batch-tag-add").addEventListener("click", () => batchTagAdd([...gridSelected], doGridBatch));
  $("grid-batch-tag-remove").addEventListener("click", () => batchTagRemove([...gridSelected], doGridBatch));
  $("grid-batch-archive").addEventListener("click", () => batchArchive([...gridSelected], doGridBatch));
  $("grid-batch-move").addEventListener("click", () => doGridMove($("grid-batch-view").value));
  $("grid-batch-export").addEventListener("click", () => batchExport($("grid-batch-format").value, [...gridSelected]));
  $("grid-batch-delete").addEventListener("click", async (e) => {
    const btn = e.currentTarget;
    const ids = [...gridSelected];
    const n = ids.length;
    // A second click while the first delete is still running would delete the same ids again.
    if (!n || btn.disabled) return;
    btn.disabled = true;
    try {
      const placements = await invoke("placement_snapshot", { ids }).catch(() => null);
      if (await doGridBatch("delete", {}, ids)) {
        undoToast(t("batchDeleteDone").replace("{n}", String(n)), () => restoreBatchDelete(ids, placements));
      }
    } finally {
      btn.disabled = false; // the bar hides for an empty selection, so it is ready for the next one
      updateGridBatchBar();
    }
  });
  document.addEventListener("keydown", (e) => {
    if (e.key === "Escape" && gridSelected.size && !otherOverlayOpen("")) {
      e.stopPropagation();
      clearGridSelection();
    }
  }, true);

  $("library-close").addEventListener("click", hideLibrary);
  libraryEl.addEventListener("pointerdown", (e) => {
    if (e.target === libraryEl) hideLibrary();
  });

  attachSelectPicker($("grid-batch-view")); // themed popup, options refreshed by fillBatchViews()
  attachSelectPicker($("lib-batch-view"));
  attachSelectPicker($("lib-batch-format"));
  attachSelectPicker($("grid-batch-format"));

  attachSelectPicker($("library-sort"));
  attachSelectPicker($("library-type"));
  fillVideoFormatSelect($("batch-export-format"));
  attachSelectPicker($("batch-export-format"));
  attachSelectPicker($("batch-export-quality"));
}
