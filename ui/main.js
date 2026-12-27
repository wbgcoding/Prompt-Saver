// Main-window controller. Uses Tauri's global API (withGlobalTauri).
import { primeLang } from "./i18n.js";
import EN from "./i18n/en.js";
import { FOLDER_SVG, trapTabWithin, blockNativeContextMenu } from "./floatShared.js";
import { confirmDialog, infoDialog, dismissConfirm, initDialogs } from "./dialog.js";
import { assignVarsWindowPending, varsWindowPending } from "./promptVars.js";
import { $, applyBrand, appVersion, assignAppVersion, autoGrow, closeColorPop, colorPop, ctxEl, demoActive, drag, errToast, flag, gridEl, hideRestoringFocus, ICON_WARN, inputEl, invoke, LANG, libraryEl, listen, markWindowUp, modal, prompts, setStatusText, settings, settingsEl, stateFlag, failToast, t, toast, wireColorPop, whenWindowUp } from "./core.js";
import { glide } from "./motion.js";
import { prepareRise } from "./scenes.js";
import { assignTabDragBlockClick, bindViews, closeMiniMenu, closeViewModal, miniMenu, renderGrid, seedExamplesIfNeeded, switchToView, updateExamplesBanner, viewModal, viewOrder, wireNumPop, wireViews } from "./views.js";
import { bindCopyFlow, onPromptHotkey, redrawKbFocus, wireCopyFlow } from "./copyFlow.js";
import { cancelTileDrag, applyMissingFiles, buildTile, fitAllTiles, fitCache, pollMissingFiles, wireTiles } from "./tiles.js";
import { bindWindowChrome, closeLightbox, closeShortcutsModal, hideTileTip, wireClearButtons, wireLightbox, wireTooltips, wireWindowControls } from "./windowChrome.js";
import { bindHelpView } from "./helpView.js";
import { bindLibrary, dropFromLibSelection, hideLibrary, isArchived, libSelected, markLibrarySearchStale, renderLibrary } from "./library.js";
import { closeTagManager, wireTags } from "./tags.js";
import { bindJournal } from "./journal.js";
import { applyTheme, applyTileStyle, bindTheme, dismissThemeEditor, holdThemeForEditor, wireTheme } from "./theme.js";
import { openBackups } from "./backups.js";
import { applySettingsCore, applySettingsUi, bindSettingsPanel, closeImportMenu, hideSettings, offerTakeover, runExportAll } from "./settingsPanel.js";
import { bindHotkeys, heldHotkeysChanged } from "./hotkeys.js";
import { bindAbout, whatsNewNotice } from "./about.js";
import { currentSettingsPage, showSettingsPage, bindExpertMenu, renderExpert } from "./expertMenu.js";
import { applyFlags } from "./expertMenuRegistry.js";
import { assignCurrentDataDir, assignDefaultSyncDir, assignPersistFailures, assignSettingsWriteFailed, assignStoreSealed, dataDirLockStatus, persistFailureAdd, persistFailureClear, persistFailures, refreshDataDirLock, refreshSettingsLocked, settingsWriteFailed, watchDemoLaunchNotice, storeSealed, warnDataDirSyncFolder } from "./expertMenuLive.js";
import { bindManagement, bindStats, closeCompareView, wireManagement } from "./management.js";
import { closeWhisperModels } from "./whisperModels.js";
import { bindDictation, closeLangsModal, closeVoicePop, voicePop, wireDictation } from "./dictation.js";
import { bindEditor, restoreComposerDraft, saveComposerDraftNow, saveDraftNow, draftLastSaved, closeModal, confirmDiscardIfDirty, editPrompt, openModal, promptToModal, rebaseModalOnStored, setupDragDrop, wireEditor } from "./editor.js";
import { buildFolderTile, cacheFloatingState, closeTileFolderPop, openTileFolderPop, tileFolderList, tileFolderPop, tileFolderPopId, wireGridFolders } from "./gridFolders.js";
import { bgOpsPop, closeBgOpsPop, wireBgOps } from "./bgOps.js";
import { bindTour, openTour, wireTour } from "./tour.js";
import { bindGlobalSearch, closeGlobalSearch } from "./globalSearch.js";
import { bindCaptureEntrypoints, captureUi, requestEditImage } from "./captureUi.js";
import { bindGridMenus, closeCtx, closeMovePop, closeMoveToFolderPop, closeToolbarMenu, movePop, moveToFolderPop, toolbarMenu, wireGridMenus } from "./gridMenus.js";
primeLang("en", EN);

// Surface unexpected errors as a toast instead of failing silently.
window.addEventListener("error", (e) => errToast(e.message));
window.addEventListener("unhandledrejection", (e) => errToast(e.reason));

// Right-click is disabled everywhere inside the app (tiles re-enable it).
window.addEventListener("contextmenu", blockNativeContextMenu);

applyBrand();

wireNumPop();

wireBgOps();

// ---- Custom color picker (theme-styled popup with SV field + hue bar) ----
// Shared with the video editor through colorpop.js, the one implementation
// both windows load.
wireColorPop();

wireViews();
glide($("views"));
glide($("library-tabs"));

wireTiles();
window.addEventListener("resize", () => { autoGrow(inputEl); });

wireGridFolders();

wireGridMenus();

wireEditor();

wireCopyFlow();

wireManagement();

wireDictation();

wireTags();

wireTheme();

// ---- Wire events ----
function bind() {
  bindEditor();
  bindCopyFlow();
  bindCaptureEntrypoints();
  const captureOpen = (id) => flag("captureTools") && !$(id).classList.contains("hidden");
  const editorPopOpen = () => flag("captureTools") && captureUi && !captureUi.openEditorPop.classList.contains("hidden");
  const pickHistoryOpen = () => flag("captureTools") && captureUi && !captureUi.pickHistoryPop.classList.contains("hidden");
  const ocrMenuOpen = () => flag("captureTools") && captureUi && !captureUi.ocrMenuPop.classList.contains("hidden");
  bindDictation();
  bindSettingsPanel();
  bindExpertMenu();
  bindViews();
  bindWindowChrome();
  bindLibrary();

  // Gone with one click: no confirm dialog, unlike a real delete
  // (these are throwaway onboarding content, not the user's own data).
  $("examples-dismiss").addEventListener("click", async () => {
    try { await invoke("dismiss_example_prompts"); } catch (err) { errToast(err); return; }
    await renderGrid();
  });

  bindManagement();
  bindJournal();
  const { closeUpdateModal } = bindAbout();
  bindTour();
  const { helpEl } = bindHelpView();
  bindGlobalSearch();
  bindGridMenus();
  bindHotkeys();
  bindStats();
  bindTheme();

  document.addEventListener("pointerdown", (e) => {
    assignTabDragBlockClick(false); // a fresh press ends the suppression a drop armed
    if (!ctxEl.classList.contains("hidden") && !ctxEl.contains(e.target)) closeCtx();
    if (!toolbarMenu.classList.contains("hidden") && !toolbarMenu.contains(e.target)) closeToolbarMenu();
    if (!miniMenu.classList.contains("hidden") && !miniMenu.contains(e.target)) closeMiniMenu();
    // The folder tile toggles its own popover, so let its press through.
    if (!tileFolderPop.classList.contains("hidden") && !tileFolderPop.contains(e.target) &&
        !e.target.closest(".folder-tile")) closeTileFolderPop();
    // Opened from the (already-closed) tile context menu, so nothing else needs excluding.
    if (!movePop.classList.contains("hidden") && !movePop.contains(e.target)) closeMovePop();
    if (!moveToFolderPop.classList.contains("hidden") && !moveToFolderPop.contains(e.target)) closeMoveToFolderPop();
    // The two composer buttons toggle it themselves (their own contextmenu handler).
    if (editorPopOpen() && !captureUi.openEditorPop.contains(e.target) &&
        !e.target.closest("#snip-btn") && !e.target.closest("#record-btn")) captureUi.closeOpenEditorPop();
    if (ocrMenuOpen() && !captureUi.ocrMenuPop.contains(e.target) && !e.target.closest("#ocr-btn")) captureUi.closeOcrMenu();
    if (!voicePop.classList.contains("hidden") && !voicePop.contains(e.target) && !e.target.closest(".select-pop") &&
        !e.target.closest("#voice-btn, #modal-voice-btn")) closeVoicePop();
  });
  // Ctrl+Tab walks the views in the order the tab bar shows them.
  document.addEventListener("keydown", (e) => {
    if (e.key !== "Tab" || !e.ctrlKey || e.altKey) return;
    if (!flag("multiView") || settings.views.length < 2) return;
    if (document.querySelector(".overlay:not(.hidden)")) return; // a dialog is open
    e.preventDefault();
    const order = viewOrder();
    const at = order.findIndex((v) => v.id === settings.active_view);
    const next = order[((at < 0 ? 0 : at) + (e.shiftKey ? -1 : 1) + order.length) % order.length];
    if (next && next.id !== settings.active_view) switchToView(next.id);
  });

  // Dialogs that live at the base z-index and later in the page than most other
  // overlays, topmost first. Promise-based ones have no close function of their
  // own: pressing their cancel/close button resolves them the way a click does.
  const STACKED_DIALOGS = ["ocr-langs-modal", "ocr-modal", "batch-export-modal", "import-folder-modal", "import-preview-modal", "error-log-modal", "whisper-models-modal"];
  const STACKED_DIALOG_CLOSE = {
    "ocr-langs-modal": closeLangsModal,
    "ocr-modal": () => $("ocr-modal-close").click(),
    "batch-export-modal": () => $("batch-export-cancel").click(),
    "import-folder-modal": () => $("import-folder-cancel").click(),
    "import-preview-modal": () => $("import-preview-cancel").click(),
    "error-log-modal": () => $("error-log-close").click(),
    "whisper-models-modal": closeWhisperModels,
  };
  const captureDialogs = new Set(["ocr-langs-modal", "ocr-modal", "batch-export-modal"]);
  const stackedOpen = (id) => captureDialogs.has(id) ? captureOpen(id) : !$(id).classList.contains("hidden");
  function closeStackedDialog() {
    const id = STACKED_DIALOGS.find(stackedOpen);
    if (!id) return false;
    STACKED_DIALOG_CLOSE[id]();
    return true;
  }

  // The screenshot editor owns Tab and Escape while it is open, except when the text recognition
  // dialogs (or the new-button dialog behind them) are up over it.
  const editorOwnsKeys = () => captureOpen("snip-edit")
    && !["ocr-modal", "ocr-langs-modal", "modal", "rec-modal", "whisper-models-modal", "compare-modal"]
      .some((id) => !$(id).classList.contains("hidden") && !$(id).classList.contains("under-editor"));

  // Keeps Tab from leaking past whichever overlay is currently topmost,
  // into the (visually dimmed) page behind it. Mirrors the Escape dispatcher's
  // own "what's on top wins" cascade below one for one, reusing the same
  // container references, so a new overlay only needs adding in one place to
  // stay consistent between the two. snipEdit and the first-run tour own their
  // own Tab handling already (trapTabWithin call sites in snipEditKeydown/
  // tourKeydown) and are skipped here to avoid trapping twice.
  document.addEventListener("keydown", (e) => {
    if (e.key !== "Tab" || e.ctrlKey) return; // Ctrl+Tab is the view-switcher above
    if (editorOwnsKeys()) return;
    // tourKeydown owns Tab while the tour is the topmost thing on screen, but it
    // bows out the moment a confirm dialog opens on top of it: and
    // that dialog's own trap below is never reached if this bails unconditionally
    // just because the tour is still open underneath. Only defer to the tour when
    // nothing is layered above it.
    if (!$("tour-modal").classList.contains("hidden") && $("confirm-modal").classList.contains("hidden")) return;
    if (!$("shortcuts-modal").classList.contains("hidden")) { trapTabWithin($("shortcuts-modal"), e); return; }
    if (!toolbarMenu.classList.contains("hidden")) { trapTabWithin(toolbarMenu, e); return; }
    if (!miniMenu.classList.contains("hidden")) { trapTabWithin(miniMenu, e); return; }
    // A member's menu sits above its open folder, so Tab stays in the menu first.
    if (!tileFolderPop.classList.contains("hidden") && !ctxEl.classList.contains("hidden")) { trapTabWithin(ctxEl, e); return; }
    if (!tileFolderPop.classList.contains("hidden")) { trapTabWithin(tileFolderPop, e); return; }
    if (!movePop.classList.contains("hidden")) { trapTabWithin(movePop, e); return; }
    if (!moveToFolderPop.classList.contains("hidden")) { trapTabWithin(moveToFolderPop, e); return; }
    const openEditorPop = captureUi?.openEditorPop;
    if (editorPopOpen()) { trapTabWithin(openEditorPop, e); return; }
    const ocrMenuPop = captureUi?.ocrMenuPop;
    if (ocrMenuOpen()) { trapTabWithin(ocrMenuPop, e); return; }
    const pickHistoryPop = captureUi?.pickHistoryPop;
    if (pickHistoryOpen()) { trapTabWithin(pickHistoryPop, e); return; }
    if (!voicePop.classList.contains("hidden")) { trapTabWithin(voicePop, e); return; }
    if (captureOpen("rec-modal-more-pop")) { trapTabWithin($("rec-modal-more-pop"), e); return; }
    if (!$("import-menu-pop").classList.contains("hidden")) { trapTabWithin($("import-menu-pop"), e); return; }
    if (!bgOpsPop.classList.contains("hidden")) { trapTabWithin(bgOpsPop, e); return; }
    if (!$("lightbox").classList.contains("hidden")) { trapTabWithin($("lightbox"), e); return; }
    if (!$("global-search").classList.contains("hidden")) { trapTabWithin($("global-search"), e); return; }
    if (!$("confirm-modal").classList.contains("hidden")) { trapTabWithin($("confirm-modal"), e); return; }
    if (!colorPop.classList.contains("hidden")) { trapTabWithin(colorPop, e); return; }
    if (!$("compare-modal").classList.contains("hidden")) { trapTabWithin($("compare-modal"), e); return; }
    if (!$("theme-modal").classList.contains("hidden")) { trapTabWithin($("theme-modal"), e); return; }
    if (!$("tag-modal").classList.contains("hidden")) { trapTabWithin($("tag-modal"), e); return; }
    if (!ctxEl.classList.contains("hidden")) { trapTabWithin(ctxEl, e); return; }
    // Promise-based dialogs and the OCR dialogs sit at the base z-index but later in the page than the
    // dialogs below, so they are the ones on top when opened from settings, the library or a capture.
    for (const id of STACKED_DIALOGS) if (stackedOpen(id)) { trapTabWithin($(id), e); return; }
    if (!$("update-modal").classList.contains("hidden")) { trapTabWithin($("update-modal"), e); return; }
    if (!$("about-modal").classList.contains("hidden")) { trapTabWithin($("about-modal"), e); return; }
    if (captureOpen("rec-modal")) { trapTabWithin($("rec-modal"), e); return; }
    if (!viewModal.root.classList.contains("hidden")) { trapTabWithin(viewModal.root, e); return; }
    if (!modal.root.classList.contains("hidden")) { trapTabWithin(modal.root, e); return; }
    if (!$("dupes-modal").classList.contains("hidden")) { trapTabWithin($("dupes-modal"), e); return; }
    if (!$("trash-modal").classList.contains("hidden")) { trapTabWithin($("trash-modal"), e); return; }
    if (document.body.classList.contains("library-front") && !libraryEl.classList.contains("hidden")) { trapTabWithin(libraryEl, e); return; }
    if (!libraryEl.classList.contains("hidden")) { trapTabWithin(libraryEl, e); return; }
    if (!helpEl.classList.contains("hidden")) { trapTabWithin(helpEl, e); return; }
    if (!settingsEl.classList.contains("hidden")) { trapTabWithin(settingsEl, e); return; }
  });
  document.addEventListener("keydown", (e) => {
    if (e.key !== "Escape") return;
    if (drag?.moved) { cancelTileDrag(); return; }
    if (editorOwnsKeys()) return; // the editor owns Escape while open
    // tourKeydown owns Escape while the tour is the topmost thing, same bow-out as the Tab trap above.
    if (!$("tour-modal").classList.contains("hidden") && $("confirm-modal").classList.contains("hidden")) return;
    if (!$("shortcuts-modal").classList.contains("hidden")) { closeShortcutsModal(); return; }
    if (!toolbarMenu.classList.contains("hidden")) { closeToolbarMenu(); return; }
    if (!miniMenu.classList.contains("hidden")) { closeMiniMenu(); return; }
    // A member's menu sits above its open folder, so it goes first.
    if (!tileFolderPop.classList.contains("hidden") && !ctxEl.classList.contains("hidden")) { closeCtx(); return; }
    if (!tileFolderPop.classList.contains("hidden")) { closeTileFolderPop(); return; }
    if (!movePop.classList.contains("hidden")) { closeMovePop(); return; }
    if (!moveToFolderPop.classList.contains("hidden")) { closeMoveToFolderPop(); return; }
    if (editorPopOpen()) { captureUi.closeOpenEditorPop(); return; }
    if (ocrMenuOpen()) { captureUi.closeOcrMenu(); return; }
    if (pickHistoryOpen()) { captureUi.closePickHistoryPop(); return; }
    if (!voicePop.classList.contains("hidden")) { closeVoicePop(); return; }
    if (captureOpen("rec-modal-more-pop")) { captureUi?.closeRecMorePop(); return; }
    if (!$("import-menu-pop").classList.contains("hidden")) { closeImportMenu(); return; }
    if (!bgOpsPop.classList.contains("hidden")) { closeBgOpsPop(); return; }
    if (!$("lightbox").classList.contains("hidden")) closeLightbox();
    else if (!$("global-search").classList.contains("hidden")) closeGlobalSearch();
    else if (dismissConfirm()) { /* the dialog closed itself */ }
    else if (!colorPop.classList.contains("hidden")) closeColorPop();
    else if (!$("compare-modal").classList.contains("hidden")) closeCompareView();
    else if (!$("theme-modal").classList.contains("hidden")) dismissThemeEditor();
    else if (!$("tag-modal").classList.contains("hidden")) closeTagManager();
    else if (!ctxEl.classList.contains("hidden")) closeCtx();
    else if (closeStackedDialog()) { /* the dialog closed itself */ }
    else if (!$("update-modal").classList.contains("hidden")) closeUpdateModal();
    else if (!$("about-modal").classList.contains("hidden")) hideRestoringFocus($("about-modal"));
    else if (captureOpen("rec-modal")) captureUi?.closeRecModal();
    else if (!viewModal.root.classList.contains("hidden")) closeViewModal();
    else if (!modal.root.classList.contains("hidden")) confirmDiscardIfDirty().then((ok) => { if (ok) closeModal(); });
    else if (!$("dupes-modal").classList.contains("hidden")) hideRestoringFocus($("dupes-modal"));
    else if (!$("trash-modal").classList.contains("hidden")) hideRestoringFocus($("trash-modal"));
    // A library raised over the backups dialog is the topmost thing: it closes first.
    else if (document.body.classList.contains("library-front") && !libraryEl.classList.contains("hidden")) hideLibrary();
    else if (!libraryEl.classList.contains("hidden")) hideLibrary();
    // Help opens over the settings panel: close it before the
    // settings underneath, same pattern as library-front/journal above.
    else if (!helpEl.classList.contains("hidden")) hideRestoringFocus(helpEl);
    // The backup and statistics pages are pages of the settings dialog: Escape steps back to its main page.
    else if (!settingsEl.classList.contains("hidden") && ["backup", "stats"].includes(currentSettingsPage())) showSettingsPage("main");
    else if (!settingsEl.classList.contains("hidden")) hideSettings();
  });

  listen("theme-changed", (e) => {
    themePushed = true;
    // The theme editor's own preview comes back here, painted already.
    if (e.payload?.preview || holdThemeForEditor(e.payload?.theme, e.payload?.vars)) return;
    applyTheme(e.payload?.theme, e.payload?.vars);
  });
  // "Edit prompt" chosen in a floating pill's right-click menu.
  listen("edit-prompt", (e) => editPrompt(String(e.payload)));
  // A prompt's global hotkey was pressed: run the same activation a tile does.
  // Whether it also pastes is the hotkey's OWN setting, falling back to the global one.
  listen("prompt-hotkey", (e) => {
    const id = String(e.payload);
    const mode = prompts.find((p) => p.id === id)?.hotkey_paste || "";
    onPromptHotkey(id, mode ? mode === "paste" : flag("promptHotkeyPaste"));
  });
  // A quick-copy entry in the tray menu: same activation, never auto-paste.
  listen("prompt-tray-copy", (e) => onPromptHotkey(String(e.payload), false));
  listen("hotkeys-held", heldHotkeysChanged);
  // The automatic backup has no frontend call site of its own to toast
  // from: the backend says so once the snapshot is really on disk.
  listen("backup-done", () => toast(t("backupDone")));
  // Same shape, the failure side: an automatic backup that silently never ran
  // again would otherwise leave the user unprotected with nothing telling them.
  listen("backup-failed", () => failToast(t("autoBackupFailed")));
  // A pill can unpin ITSELF (its own "Remove" action) without this window ever
  // being told: the tile context menu's pin/unpin label then kept reading a
  // stale settings.floating and could re-open a pill the label said to remove.
  listen("floating-pin-changed", (e) => cacheFloatingState(e.payload.id, e.payload.pinned));
  // A copy recorded from a pill, the folder window or the tray never touched
  // this window's own settings.usage/last_used mirror: "most used"/"recently
  // used" library sort silently froze at whatever it read at the last full
  // get_state. Only worth a re-render while the library is actually open.
  listen("usage-changed", (e) => {
    if (!settings.usage) settings.usage = {};
    if (!settings.last_used) settings.last_used = {};
    settings.usage[e.payload.id] = e.payload.usage;
    if (e.payload.lastUsed) settings.last_used[e.payload.id] = e.payload.lastUsed;
    else delete settings.last_used[e.payload.id];
    if (!libraryEl.classList.contains("hidden")) renderLibrary({ keepPlace: true });
  });
  // The database refused a write even after the backend retried it (disk full, a locked file,
  // permissions); the change lives in memory only. Every kind raises the persistent banner,
  // because the loss would otherwise only show at the next start. A failed SETTINGS write adds
  // the told-once dialog and the privacy-group row (a state: every setting changed for the rest
  // of this session fails the same way). Prompts and trash add a toast per failed write.
  // The prompt was saved, but with the path of the original instead of a copy of it.
  listen("attach-copy-failed", () => failToast(t("attachCopyFailed")));
  listen("persist-failed", (e) => {
    persistFailureAdd(e.payload);
    if (e.payload === "settings") {
      assignSettingsWriteFailed(true);
      warnSettingsWriteFailed();
      if (!$("settings-expert").classList.contains("hidden")) renderExpert();
    } else if (e.payload !== "database") {
      failToast(t("persistFailed"));
    }
  });
  // Every write path the backend gates on the data-folder lock (save_prompts,
  // save_prompts_and_trash, save_trash, write_settings_now) emits this same
  // event on refusal: one toast, the same wording every time, instead of
  // each action failing quietly in its own different way.
  listen("data-dir-readonly-write-blocked", (e) => {
    const [host, newerDatabase] = e.payload;
    const key = newerDatabase ? "errNewerDatabase" : "dataDirReadOnlyToast";
    failToast(t(key).replace("{host}", () => host || dataDirLockStatus.otherHost || "?"));
  });
  // This process took the data folder over from a machine that went away, and the backend
  // reloaded the library from disk: drop the read-only banner (the grid itself refetches on the
  // store-synced event sent along).
  listen("data-dir-lock-changed", () => refreshDataDirLock());
  $("prompts-locked-open").addEventListener("click", () => openBackups());
  // The disk problem went away and a later write of that kind reached the database again: the
  // banner and the settings notice come straight back down (the dialog itself still stays
  // told-once for the session).
  listen("persist-recovered", (e) => {
    persistFailureClear(e.payload);
    if (e.payload === "settings") {
      assignSettingsWriteFailed(false);
      if (!$("settings-expert").classList.contains("hidden")) renderExpert();
    }
  });
  // Sealing broke while the app was already running. The startup question is long
  // over by then, so the backend pushes it instead of this window polling for it.
  listen("store-unsealed", () => {
    assignStoreSealed(false);
    warnStoreUnsealed();
    // An expert menu that happens to be open must not keep claiming everything is
    // fine until it is reopened.
    if (!$("settings-expert").classList.contains("hidden")) renderExpert();
  });
  // Combine a burst of sync events into one fetch. Settings changes and legacy
  // events need the whole store, even when the burst also names individual prompts.
  let syncedTimer = 0;
  let syncedWork = Promise.resolve();
  let syncedFull = false;
  const syncedIds = new Set();
  const patchSyncedPrompts = async (ids) => {
    const list = prompts;
    const slots = new Map();
    for (let i = 0; i < list.length; i++) {
      if (ids.has(list[i].id)) slots.set(list[i].id, { index: i, old: list[i] });
    }
    if (slots.size !== ids.size) return false;
    let rows;
    try {
      rows = await invoke("get_prompts_by_ids", { ids: [...ids] });
    } catch {
      return false;
    }
    const byId = new Map(rows.map((p) => [p.id, p]));
    // A delete, store swap or another edit can race the fetch. Validate before
    // changing any row so a fallback never leaves the list half patched.
    if (prompts !== list || byId.size !== slots.size) return false;
    let archiveChanged = false;
    const archiveOn = flag("archiveTag");
    for (const [id, { index, old }] of slots) {
      const saved = byId.get(id);
      if (!saved || list[index] !== old) return false;
      if (archiveOn && isArchived(saved) !== isArchived(old)) archiveChanged = true;
    }
    for (const [id, { index }] of slots) list[index] = byId.get(id);
    markLibrarySearchStale();
    if (archiveChanged) {
      // Showing or hiding a tile changes the grid's overflow count too.
      await renderGrid(true);
    } else {
      const folders = new Map(tileFolderList()
        .filter((f) => f.members?.some((id) => ids.has(id)))
        .map((f) => [f.id, f]));
      let fit = false;
      for (const tile of gridEl.querySelectorAll(".tile")) {
        const saved = byId.get(tile.dataset.id);
        const folder = folders.get(tile.dataset.folderId);
        if (!saved && !folder) continue;
        if (!fit) hideTileTip();
        const next = saved ? buildTile(saved) : buildFolderTile(folder);
        tile.replaceWith(next);
        if (folder && tileFolderPopId === folder.id) {
          closeTileFolderPop();
          openTileFolderPop(folder, next);
        }
        fit = true;
      }
      if (fit) {
        fitAllTiles();
        redrawKbFocus();
      }
    }
    if ((settings.example_prompt_ids || []).some((id) => ids.has(id))) await updateExamplesBanner();
    return true;
  };
  const onStoreSynced = async (full, ids) => {
    try {
      if (full || !(await patchSyncedPrompts(ids))) await renderGrid();
    } finally {
      if (document.body.classList.contains("noflag-captureTools") === flag("captureTools")) {
        applyFlags();
        if (!$("settings-expert").classList.contains("hidden")) renderExpert();
      }
      // A prompt that a sync or the CLI deleted no longer counts as selected.
      if (libSelected.size) {
        const known = new Set(prompts.map((p) => p.id));
        dropFromLibSelection([...libSelected].filter((id) => !known.has(id)));
      }
      // A grid that throws must not leave the open library showing the old data.
      if (!libraryEl.classList.contains("hidden")) renderLibrary({ keepPlace: true });
    }
  };
  listen("store-synced", (e) => {
    const payload = e?.payload;
    if (payload?.full === false && Array.isArray(payload.ids) && payload.ids.length &&
        payload.ids.every((id) => typeof id === "string" && id.length)) {
      for (const id of payload.ids) syncedIds.add(id);
    } else {
      syncedFull = true;
    }
    clearTimeout(syncedTimer);
    syncedTimer = setTimeout(() => {
      const full = syncedFull;
      const ids = new Set(syncedIds);
      syncedFull = false;
      syncedIds.clear();
      syncedWork = syncedWork.then(() => onStoreSynced(full, ids)).catch(errToast);
    }, 120);
  });
  // Pushed by the backend every few seconds instead of this window polling
  // missing_files on its own timer.
  listen("missing-files", (e) => applyMissingFiles(e.payload || []));
  // The standalone fill-in window answered (null = cancelled or closed).
  listen("vars-filled", (e) => {
    const resolve = varsWindowPending;
    assignVarsWindowPending(null);
    resolve?.(e.payload ?? null);
  });
  // "Rename" in a pill folder's menu. The folder window hosts no themed dialog,
  // so the name is asked for here and written back from here.
  listen("folder-rename", async (e) => {
    const id = String(e.payload?.id || "");
    if (!id) return;
    const name = await confirmDialog({
      title: t("folderRenameTitle"),
      message: t("folderRenameMsg"),
      confirmLabel: t("save"),
      icon: FOLDER_SVG,
      danger: false,
      input: { type: "text", value: String(e.payload?.name || "") },
    });
    if (name === null) return;
    invoke("rename_float_folder", { id, name }).catch((err) => errToast(err));
  });
}

wireTour();

// A start into the tray shows no window: the tiles stand in their places at once and rise when
// the window is first brought up. The page of a hidden window counts as visible, so the app says
// when it shows; the focus covers every other way it comes up.
function startRise(rise, shown) {
  if (shown) markWindowUp();
  if (shown && !document.hidden) { rise(); return; }
  rise(false);
  let done = false;
  const first = () => {
    if (done) return;
    done = true;
    window.removeEventListener("focus", first);
    markWindowUp();
    prepareRise(gridEl)();
  };
  window.addEventListener("focus", first);
  listen("main-showing", first);
}

// The store stopped being sealed: told once per session, because it is a state,
// not an event stream: every following save fails the same way and a second dialog
// would only be in the way. The permanent record lives in the settings dialog's
// privacy group, which keeps saying so for as long as it is true; that is why this
// one has nothing to dismiss forever and no switch to silence it.
let storeUnsealedTold = false;
async function warnStoreUnsealed() {
  if (storeSealed || storeUnsealedTold) return false;
  storeUnsealedTold = true;
  // The manual export (export_all, the .psb file) is encrypted with its own key,
  // never DPAPI, so it is the one way out that still works right now: offer it
  // instead of only explaining the problem.
  const choice = await confirmDialog({
    title: t("storeUnsealedTitle"),
    message: `${t("storeUnsealedMsg")}\n\n${t("storeUnsealedFix")}`,
    confirmLabel: t("close"),
    altLabel: t("backupSave"),
    icon: ICON_WARN,
    danger: false,
    oneButton: true,
  });
  if (choice === "alt") await runExportAll();
  return true;
}

// Same "told once, state lives on in the privacy group" shape as
// warnStoreUnsealed above: a stuck disk fails the same way on every
// following write, so a second dialog would only be in the way.
let settingsWriteFailedTold = false;
async function warnSettingsWriteFailed() {
  if (!settingsWriteFailed || settingsWriteFailedTold) return false;
  settingsWriteFailedTold = true;
  await infoDialog(t("settingsWriteFailedTitle"), t("settingsWriteFailedMsg"), ICON_WARN);
  return true;
}

// Called once, right after seedExamplesIfNeeded(), from init()'s reveal(). Runs
// AFTER offerTakeover() (the portable/installed data-folder adoption offer) so the
// takeover question is always seen first, but is not suppressed by it any more: an
// adopted store brings its own tourSeen along (settings.json is part of the copied
// files), so a returning user still gets no tour, while a declined offer means a
// genuinely new user, who should. The only dialog that still suppresses the tour
// outright is the unencrypted-store warning (sealWarned): more urgent, and safe to
// retry next launch since tourSeen is only ever written by the tour itself. A
// missing-WebView2 message cannot race this at all: that one is native and shown,
// if ever, before the WebView2 runtime (and therefore this whole JS module)
// exists (see ensure_webview2 in webview2.rs, the one allowed exception to routing every
// user-facing dialog through the themed confirmDialog()), so there is nothing left
// to check for it here by the time init() runs.
async function maybeOpenFirstRunTour(sealWarned) {
  if (sealWarned) return; // retried next launch: tourSeen was never written
  if (stateFlag("tourSeen")) return;
  if (!flag("firstRunTour")) return;
  await openTour();
}

// The update check never goes online before the user said yes. Asked once per
// launch until answered: Cancel, Escape and a click outside leave the question
// open for the next start. The unencrypted-store warning goes first, same as for
// the tour, and demo mode never asks (it has no real settings to keep).
async function maybeAskUpdateConsent(sealWarned) {
  if (sealWarned || demoActive()) return;
  if (settings.update_consent !== "unasked") return;
  const r = await confirmDialog({
    title: t("updConsentTitle"),
    message: t("updConsentMsg"),
    confirmLabel: t("updConsentYes"),
    altLabel: t("updConsentNo"),
    danger: false,
  });
  if (r !== true && r !== "alt") return;
  const enabled = r === true;
  // A refused write (locked settings, read-only data folder) keeps the question open for the next start.
  try { await invoke("set_update_consent", { enabled }); } catch (err) { errToast(err); return; }
  settings.update_consent = enabled ? "yes" : "no";
  settings.auto_update = enabled;
  // A yes starts the first check now, not at the next launch.
  if (enabled) invoke("run_update_check").catch(() => {});
}

// A crash draft from a previous session, asked about exactly once at the next
// start (never again on later editor opens this same session). Only the explicit
// Discard removes it; a dismiss (Escape, backdrop, Cancel) keeps it for the next launch, parked
// beside the row the next editor writes and drops.
async function maybeOfferEditorDraftRecovery() {
  let draft = null;
  try { draft = await invoke("load_editor_draft"); } catch (_) { return; }
  if (!draft) return;
  const when = new Date(draft.updatedAt * 1000).toLocaleString(LANG);
  // Cut by code point: a UTF-16 cut at the limit could leave half of an emoji.
  const preview = Array.from((draft.name || draft.text || "").split("\n").slice(0, 2).join(" ").trim()).slice(0, 140).join("");
  const restore = await confirmDialog({
    title: t("draftRecoverTitle"),
    message: t("draftRecoverBody").replace("{time}", () => when).replace("{preview}", () => preview),
    confirmLabel: t("draftRecoverRestore"),
    altLabel: t("draftRecoverDiscard"),
    danger: false,
  });
  const drop = () => invoke("discard_editor_draft", { id: draft.id }).catch(() => {});
  if (restore === "alt") await drop();
  if (restore !== true) return;
  // The draft always stores its entries list, so "[]" means the user removed every extra entry;
  // only a legacy row with no list at all (null) falls back to the saved prompt's entries.
  let variants = null;
  try {
    const parsed = draft.variants ? JSON.parse(draft.variants) : null;
    if (Array.isArray(parsed)) variants = parsed;
  } catch (_) { variants = null; }
  let p = null;
  if (draft.promptId && draft.promptId !== "neu") {
    try { p = await invoke("get_prompt", { id: draft.promptId }); } catch (_) { p = null; }
  }
  if (p) {
    openModal({ ...promptToModal(p), mode: "edit", id: draft.promptId, name: draft.name, text: draft.text, variants: variants ?? (p.variants || []) });
    // The recovered edits are unsaved: the stored prompt is the baseline, so a dismiss asks first.
    rebaseModalOnStored(p);
  } else {
    openModal({ mode: "create", name: draft.name, text: draft.text, variants: variants || [], title: t("nameModalTitle") });
  }
  // The open editor writes its own draft first, so a crash in between loses nothing.
  await saveDraftNow();
  if (draftLastSaved) await drop();
}

// Each launch-time step runs on its own: one that fails must not skip the rest
// (the tour, the crash-draft recovery).
async function runGuarded(step) {
  try { return await step(); } catch (err) { errToast(err); return undefined; }
}

// Set by the first pushed theme, so the boot's second read never paints over it.
let themePushed = false;

async function init() {
  initDialogs({ t, toast });
  try {
    await applySettingsCore();
    bind();
    // The theme may have changed between the read above and the listener bind() just added.
    invoke("current_theme").then((theme) => { if (!themePushed) applyTheme(theme); }).catch(() => {});
    wireTooltips();
    wireWindowControls();
    wireClearButtons();
    wireLightbox();
    setupDragDrop();
    await applySettingsUi();
    heldHotkeysChanged(); // the start may have found some taken before this window listened
    invoke("app_version").then((v) => {
      assignAppVersion(v);
      setStatusText($("update-version"), "versionInstalled", "v", v);
      setStatusText($("about-version"), "versionInstalled", "v", appVersion);
    }).catch(() => {});
    invoke("current_data_dir").then((d) => { assignCurrentDataDir(d || ""); }).catch(() => {});
    // Awaited, unlike the informational calls around it: the reveal below asks the
    // user about it straight away, so it has to be known before the window appears.
    assignStoreSealed((await invoke("store_sealed").catch(() => true)) !== false);
    refreshSettingsLocked();
    refreshDataDirLock();
    watchDemoLaunchNotice();
    // Not awaited: only a write that failed before this window was even listening
    // (an early migration write, or a database that could not be opened) could already be
    // listed here: everything after boot arrives live through the "persist-failed" event
    // instead. The settings dialog itself is NOT opened from here: it has to wait its turn in
    // reveal()'s chain below, same as warnStoreUnsealed, or it races the takeover offer for
    // the shared confirm-modal element.
    invoke("persist_failures").then((kinds) => {
      assignPersistFailures(kinds);
      assignSettingsWriteFailed(persistFailures.includes("settings"));
      if (!$("settings-expert").classList.contains("hidden")) renderExpert();
    }).catch(() => {});
    invoke("default_sync_dir").then((d) => { assignDefaultSyncDir(d || ""); }).catch(() => {});
    // Mic devices, the whisper catalog, the dictation languages and voice_support are not asked
    // here: expertMenuLive.js fetches them on first use (see ensureVoiceInfo).
    applyTileStyle();
    await runGuarded(restoreComposerDraft);
    // A hiding or closing window writes a pending composer or editor edit at once instead of
    // after the delay.
    const flushDrafts = () => { saveComposerDraftNow(); saveDraftNow(); };
    window.addEventListener("pagehide", flushDrafts);
    document.addEventListener("visibilitychange", () => { if (document.hidden) flushDrafts(); });
    autoGrow(inputEl);
    inputEl.focus();
    pollMissingFiles(); // this window's own first check - the ambient refresh below is a pushed event, not a timer
  } catch (e) {
    // Never strand the user with an invisible app: log, surface a toast if the
    // UI got far enough to have one, and still reveal the window below.
    console.error(e);
    try { errToast(e); } catch (_) {}
  } finally {
    // Reveal only after the first fitted paint: the user never sees text sizing.
    // A hidden WebView2 window can stop producing frames, so a timer backs the
    // rAF chain up: showing late beats never showing at all. Whichever wins, the
    // reveal runs exactly once.
    let revealed = false;
    const reveal = () => {
      if (revealed) return;
      revealed = true;
      // The loaded prompts rise into place once per start, as soon as the window can be seen.
      const rise = prepareRise(gridEl);
      // Ask about adopting an installed store only once the themed window is up.
      // The first-run tour comes right after, but only if that offer (the one
      // other dialog that can fire this early) did not itself appear this launch.
      invoke("show_main_window").catch(() => {}).then(async (shown) => {
        startRise(rise, shown !== false);
        // An image a cold `edit-image` start left for this window (not awaited: it is a dialog of its own).
        requestEditImage();
        await runGuarded(offerTakeover);
        // Seeded AFTER the takeover offer, not before: seeding earlier (e.g. from
        // applySettingsUi()) would make the library non-empty and takeover_offer()
        // would then never fire, hiding the adoption question behind the tour. Only
        // re-render if something actually landed: the common case (a library that
        // already has content) must not repaint the grid a second time on every
        // launch, which would invalidate tile references a user could already be
        // interacting with.
        const seeded = await runGuarded(seedExamplesIfNeeded);
        if (seeded && seeded.length) {
          await runGuarded(() => renderGrid());
          // In the tray the rise is already waiting for the first show.
          if (shown !== false && !document.hidden) prepareRise(gridEl)();
        }
        // Ahead of the tour: an unencrypted store is the more urgent of the two,
        // and the tour is retried next launch (tourSeen is only written by it).
        const sealWarned = await runGuarded(warnStoreUnsealed);
        await runGuarded(warnSettingsWriteFailed);
        await runGuarded(warnDataDirSyncFolder);
        await runGuarded(() => maybeAskUpdateConsent(sealWarned));
        await runGuarded(() => maybeOpenFirstRunTour(sealWarned));
        await runGuarded(maybeOfferEditorDraftRecovery);
        await whenWindowUp();
        await runGuarded(whatsNewNotice);
      });
    };
    setTimeout(reveal, 1500);
    requestAnimationFrame(() => {
      try { fitCache.clear(); fitAllTiles(); } catch (_) {}
      requestAnimationFrame(reveal);
    });
  }
}

init();
