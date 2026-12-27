// Editor wiring: the modal's event handlers and the window drag and drop.
import { $, autoGrow, errToast, flag, inputEl, invoke, libraryEl, listen, modal, modalState, PDF_EXT, saveBtn, failToast, t, toast } from "./core.js";
import { enter, motionOn, unroll, unrollBox } from "./motion.js";
import { settleSize, sizeOf } from "./scenes.js";
import { folderFollows, folderLeaves, folderTakes } from "./dropFolder.js";
import { ROTATE_MAX_ENTRIES } from "./copyDefaults.js";
import { EXPERT_DROPDOWNS } from "./expertMenuRegistry.js";
import { bindHotkeyField, setPromptHotkey } from "./hotkeys.js";
import { confirmDialog } from "./dialog.js";
import { renderGrid } from "./views.js";
import { mediaKind } from "./media.js";
import { stopVoice, voiceState, voiceTargetEl } from "./dictation.js";
import { applyAutoBadge, applyRotateState, autoActiveIds, rotateReqs, rotateState } from "./tiles.js";
import { trashPromptWithUndo } from "./library.js";
import { hotkeyClearX, openAllShortcuts, openLightbox } from "./windowChrome.js";
import { attachSelectPicker } from "./selectpop.js";
import { attachColorDot } from "./colorDot.js";
import { modalSession, mdEditing, assignMdEditing, assignVarsRevealed } from "./editorKernel.js";
import { updateCaptionPreview } from "./editorFields.js";
import { openModal, closeModal, confirmDiscardIfDirty, confirmDiscardOrProceed, startCreate, confirmModal, trackFilePreview, reportEditorFile } from "./editorSession.js";
import { onModalSecretToggle } from "./editorVault.js";
import { bindEditorLock, editorLocked } from "./editorLock.js";
import { updateLenCounter, scheduleLenCounter, scheduleMdPreview, syncMdUi, syncVarsUi, setNotesOpen, fitEditorTextHeight, scheduleFitText } from "./editorMd.js";
import { loadHistory } from "./editorHistory.js";
import { syncModalImageUi, withDialog, loadFilePreview, openFileCreate } from "./editorFile.js";
import { rotationActive, rotationUiOn, renderRotateUi, renderRotateAutoBtn, renderRotateEntries, refreshRotateNext } from "./editorRotate.js";
import { saveComposerDraftSoon } from "./editorDraft.js";
import { glideLibrary } from "./libraryList.js";

// How long opening the advanced options waits for the versions, in milliseconds.
const HISTORY_WAIT = 60;

export function bindEditor() {
  bindEditorLock();
  // A reload drops the editor without closing it.
  window.addEventListener("pagehide", () => reportEditorFile(""));
  inputEl.addEventListener("input", () => {
    autoGrow(inputEl);
    saveBtn.disabled = !inputEl.value.trim();
    saveComposerDraftSoon();
  });
  inputEl.addEventListener("keydown", (e) => {
    if (e.ctrlKey && e.key === "Enter" && !e.isComposing) { e.preventDefault(); startCreate(); }
    // Escape ends a dictation session targeting this field, instead of
    // falling through to whatever the global Escape handler would otherwise do.
    if (e.key === "Escape" && voiceState !== "idle" && voiceTargetEl === inputEl) {
      e.stopPropagation();
      stopVoice();
    }
  });
  // Paste an image or file (Ctrl+V) to save it as a button; plain text pastes
  // normally. A broken/unreadable image is reported, never saved.
  inputEl.addEventListener("paste", async (e) => {
    const dt = e.clipboardData;
    if (!dt) return;
    // Only intercept when the clipboard carries a file/image payload; plain text
    // keeps pasting normally.
    const hasPayload = dt.files?.length > 0 || [...(dt.items || [])].some((it) => it.kind === "file");
    if (!hasPayload) return;
    // Office programs add a picture of the copied text: text on the clipboard pastes as text.
    if (dt.getData("text/plain")) return;
    e.preventDefault();
    await withDialog(async () => {
      // Pasted bitmaps (screenshots) arrive as a file item with an empty type,
      // so try the image clipboard first, then fall back to a real file path.
      const session = modalSession;
      const img = await invoke("get_clipboard_image").catch(() => "");
      // A dialog opened while the clipboard was read must not be replaced.
      if (session !== modalSession) return;
      if (img) {
        openModal({ mode: "image-create", title: t("imageModalTitle"), name: t("filterImage"), image: img, showImage: true, copyImage: true });
        return;
      }
      const path = await invoke("get_clipboard_file_path").catch(() => "");
      if (session !== modalSession) return;
      if (path) await openFileCreate(path);
      else failToast(t("imagePasteFailed"));
    });
  });
  saveBtn.addEventListener("click", startCreate);

  modal.confirm.addEventListener("click", confirmModal);
  // "Save" in the question has already closed the editor by the time it answers.
  const leave = () => confirmDiscardIfDirty().then((ok) => { if (ok && modalState) closeModal(); });
  modal.closeX.addEventListener("click", leave);
  modal.cancel.addEventListener("click", leave);
  modal.fav.addEventListener("click", () => {
    const on = modal.fav.classList.toggle("active");
    modal.fav.setAttribute("aria-pressed", String(on));
  });
  modal.secret.addEventListener("click", onModalSecretToggle);
  // Rotating prompts.
  modal.rotateSwitch.addEventListener("change", async () => {
    if (modal.rotateSwitch.checked) {
      // The field is about to hide: a dictation into it ends first.
      if (voiceState !== "idle" && voiceTargetEl === modal.text) stopVoice();
      modalState.rotateEntries = [modal.text.value];
      // Only a prompt that never rotated before takes the shipped/expert default:
      // re-checking the box mid-edit must not clobber a mode already chosen.
      if (!modalState.rotateMode) {
        modalState.rotateMode = EXPERT_DROPDOWNS.rotateDefaultMode.get() === "random" ? "random" : "";
      }
    } else {
      const hasExtra = (modalState.rotateEntries || []).length > 1;
      if (hasExtra) {
        const session = modalSession;
        const ok = await confirmDialog({
          title: t("rotateToggle"),
          message: t("rotateDiscardConfirm"),
          confirmLabel: t("discardConfirm"),
          danger: true,
        });
        // Closed or covered by the vault lock while asking: nothing left to change here.
        if (!modalState || session !== modalSession || editorLocked()) return;
        if (!ok) { modal.rotateSwitch.checked = true; return; }
      }
      modal.text.value = (modalState.rotateEntries || [])[0] ?? modal.text.value;
      modalState.rotateEntries = [];
    }
    const dialog = modal.root.querySelector(".modal");
    const was = sizeOf(dialog);
    renderRotateUi();
    // The switch row only exists for a text prompt, so textVisible is true here. Flipping it has
    // to move the same three surfaces syncModalImageUi does: hiding only the textarea left the
    // clear-X wrapper (an empty 120px box) and the rendered pane showing entry 1 above the colours.
    const rotating = rotationActive();
    modal.text.classList.toggle("hidden", rotating);
    modal.voiceRow.classList.toggle("hidden", rotating);
    $("modal-text-label").classList.toggle("hidden", rotating);
    syncVarsUi(true, rotating);
    syncMdUi(true, rotating);
    // The dialog travels to its new width and height, and what takes the place fades in meanwhile.
    enter(rotating ? modal.rotateList : modal.text);
    fitEditorTextHeight(); // the text needs its height before the way is measured
    settleSize(dialog, was);
    if (!modal.rotateSwitch.checked) modal.text.focus();
    // Must hide/show the readout on the same tick as the toggle: a rAF-deferred
    // scheduleLenCounter() left it visible for one frame.
    updateLenCounter();
  });
  modal.rotateAdd.addEventListener("click", () => {
    const max = ROTATE_MAX_ENTRIES;
    if ((modalState.rotateEntries || []).length >= max) return;
    modalState.rotateEntries.push("");
    renderRotateEntries();
    renderRotateAutoBtn();
    const rows = modal.rotateEntries.querySelectorAll(".rotate-entry-input");
    rows[rows.length - 1]?.focus();
  });
  modal.rotateMode.addEventListener("change", () => {
    if (!modalState) return;
    modalState.rotateMode = modal.rotateMode.value === "random" ? "random" : "";
  });
  modal.rotateAuto.addEventListener("click", () => {
    if (modal.rotateAuto.disabled) return;
    modalState.rotateAuto = !modalState.rotateAuto;
    renderRotateAutoBtn();
  });
  modal.rotateReset.addEventListener("click", async () => {
    if (!modalState?.id) return;
    try {
      await invoke("rotation_reset", { id: modalState.id });
    } catch (err) {
      errToast(err);
      return;
    }
    toast(t("rotateResetDone"));
    refreshRotateNext();
  });
  modal.img.addEventListener("click", () => { if (modal.img.src) openLightbox(modal.img.src, false); });
  modal.video.addEventListener("click", () => { if (modal.video.src) openLightbox(modal.video.src, true); });
  modal.name.addEventListener("keydown", (e) => { if (e.key === "Enter" && !e.isComposing) confirmModal(); });
  modal.text.addEventListener("keydown", (e) => {
    if (e.key === "Escape" && voiceState !== "idle" && voiceTargetEl === modal.text) {
      e.stopPropagation();
      stopVoice();
    }
  });
  modal.notesText.addEventListener("input", () => autoGrow(modal.notesText));
  modal.notesAdd.addEventListener("click", () => {
    unrollBox(modal.notesRow, () => setNotesOpen(true));
    modal.notesText.focus();
  });
  attachColorDot(modal.colorDot, modal.colorPopEl);
  modal.text.addEventListener("input", scheduleLenCounter); // live length readout
  modal.text.addEventListener("input", scheduleMdPreview);  // live preview (short timer, see scheduleMdPreview)
  modal.text.addEventListener("input", scheduleFitText);    // the field follows its content
  // Same 60 ms settle as the preview: a long prompt is not rescanned for placeholders per key.
  let varsTimer = 0;
  modal.text.addEventListener("input", () => {
    clearTimeout(varsTimer);
    varsTimer = setTimeout(() => syncVarsUi(modal.root.classList.contains("tall"), rotationUiOn(), true), 60);
  });
  $("modal-vars-link").addEventListener("click", () => {
    assignVarsRevealed(true);
    syncVarsUi(true, false);
    unroll(modal.varsBody, true);
    modal.varsHead.setAttribute("aria-expanded", "true");
    modal.textBar.classList.add("open");
    $("modal-var-name").focus();
  });
  window.addEventListener("resize", scheduleFitText);
  // Replace layout: the rendered pane IS the resting state, so it has to hand the
  // textarea over on a click and take back over once the user is done typing.
  const mdSwap = (editing) => {
    const from = editing ? modal.mdPreview : modal.text;
    const span = from.scrollHeight - from.clientHeight;
    const ratio = span > 0 ? from.scrollTop / span : 0;
    assignMdEditing(editing);
    syncMdUi(true);
    scheduleFitText();
    const to = editing ? modal.text : modal.mdPreview;
    if (editing) to.focus(); // never behind a frame callback: see scheduleMdPreview
    // Only the scroll position waits for layout; losing it costs nothing.
    requestAnimationFrame(() => {
      fitEditorTextHeight();
      const s = to.scrollHeight - to.clientHeight;
      to.scrollTop = s > 0 ? Math.round(ratio * s) : 0;
    });
  };
  modal.mdPreview.addEventListener("click", () => { if (flag("mdPreview")) mdSwap(true); });
  modal.mdPreview.addEventListener("focus", () => { if (flag("mdPreview")) mdSwap(true); });
  // Swapping back changes the height of the block, so doing it on the blur that a
  // mousedown produces moves whatever the user is halfway through clicking: the
  // click then lands somewhere else, or nowhere. Wait for the pointer to come up.
  let swapAfterClick = false;
  let pointerIsDown = false;
  // A dictation into the field keeps it on screen: the preview hides the textarea, and a hidden
  // target takes no more recognized text, so leaving the window would end the dictation.
  const dictatingHere = () => voiceState !== "idle" && voiceTargetEl === modal.text;
  window.addEventListener("pointerdown", () => { pointerIsDown = true; }, true);
  window.addEventListener("pointerup", () => {
    pointerIsDown = false;
    if (!swapAfterClick) return;
    swapAfterClick = false;
    if (mdEditing && document.activeElement !== modal.text && !dictatingHere()) mdSwap(false);
  }, true);
  modal.text.addEventListener("blur", () => {
    if (!mdEditing || dictatingHere()) return;
    if (pointerIsDown) { swapAfterClick = true; return; }
    mdSwap(false);
  });
  // Variable helper collapsible (same convention as the notes row).
  modal.varsHead.addEventListener("click", () => {
    const open = modal.varsBody.classList.contains("hidden");
    unroll(modal.varsBody, open);
    modal.varsHead.setAttribute("aria-expanded", String(open));
    modal.textBar.classList.toggle("open", open);
  });
  // Capture: the field is read-only, the key press itself is the input.
  bindHotkeyField(modal.hotkeyInput, {
    id: () => modalState?.id || null,
    errEl: modal.hotkeyErr,
    showAllEl: $("modal-hotkey-showall"),
    current: () => modalState?.hotkey || "",
    onCommit: async (accel) => {
      const before = modalState?.id;
      try {
        await invoke("check_hotkey", { hotkey: accel, id: modalState?.id || null });
      } catch (err) {
        if (modalState?.id !== before) return null; // moved on: nothing to show for it
        throw err;
      }
      if (modalState?.id !== before) return null; // moved on between the check and here
      setPromptHotkey(accel);
      return accel;
    },
  });
  hotkeyClearX($("modal-hotkey-input"), () => setPromptHotkey(""), "modal-hotkey-clear");
  $("modal-hotkey-showall").addEventListener("click", () => openAllShortcuts());
  modal.hotkeyAction.addEventListener("change", () => {
    if (modalState) modalState.hotkeyPaste = modal.hotkeyAction.value;
  });
  // Tags/hotkey/history collapsible, combined into one "Advanced options".
  let coming = null; // the opening that waits for its versions
  modal.advancedHead.addEventListener("click", async () => {
    if (coming) { coming = null; return; } // pressed again before it opened
    const open = modal.advancedBody.classList.contains("hidden");
    const histApplies = !$("modal-history").classList.contains("hidden");
    const id = modalState?.id;
    const rows = open && histApplies ? loadHistory(id) : null;
    let late = !!rows;
    if (rows && motionOn()) {
      // The versions are there within a few milliseconds: with them the section opens in one go.
      const mine = coming = {};
      await Promise.race([rows.then(() => { late = false; }), new Promise((r) => setTimeout(r, HISTORY_WAIT))]);
      if (coming !== mine) return;
      coming = null;
      if (modalState?.id !== id) return;
    }
    const scroller = modal.advanced.closest(".modal");
    unroll(modal.advancedBody, open, [modal.text.closest(".clear-wrap-ta") || modal.text, modal.mdWrap]);
    modal.advancedHead.setAttribute("aria-expanded", String(open));
    modal.advanced.classList.toggle("open", open);
    // In tall (text-edit) mode the textarea flex-grows and eats the height the open
    // history needs; history-open caps it (CSS) so the list + Save row stay reachable.
    // Only relevant when history itself applies to this prompt (mode/type/flag).
    modal.root.classList.toggle("history-open", open && histApplies);
    fitEditorTextHeight(); // now, so that the run starts out from the final sizes
    if (!open) return;
    // To the bottom of the dialog, so the opened section and the Save row are in view on small
    // windows. Set at once: the run covers the way.
    const toEnd = () => { scroller.scrollTop = scroller.scrollHeight; };
    toEnd();
    if (late) rows.then(() => { if (modalState?.id === id && !modal.advancedBody.classList.contains("hidden")) toEnd(); });
  });

  // Image / Text display toggle (text mode shows the name on the tile).
  modal.showImage.addEventListener("click", () => {
    if (!modalState) return;
    modalState.showImage = true;
    syncModalImageUi(modalState.mode);
  });
  modal.showText.addEventListener("click", () => {
    if (!modalState) return;
    modalState.showImage = false;
    syncModalImageUi(modalState.mode);
  });
  // Shared media pick: image, gif or video. Stills are stored as a preview,
  // gif/video become the icon path (shown, never copied). An image keeps the
  // prompt's copy behaviour; a gif/video icon switches copying back to text.
  // Numbers the preview requests of a picture pick, a file change and a page change together: only
  // the reply to the newest one is shown, a slower older reply never overwrites it.
  let previewReq = 0;

  async function pickReplacementMedia() {
    const session = modalSession;
    const path = await withDialog(() => invoke("pick_file_path"));
    if (!path || !modalState || session !== modalSession) return false;
    const kind = mediaKind(path);
    if (!kind) {
      failToast(t("unsupportedFile"));
      return false;
    }
    const req = ++previewReq;
    if (kind === "image") {
      let shown = false;
      const work = loadFilePreview(path).then((data) => {
        if (req !== previewReq || !modalState || session !== modalSession) return;
        if (!data) { failToast(t("unsupportedFile")); return; }
        modalState.image = data;
        modalState.iconPath = "";
        modalState.showImage = true;
        shown = true;
      });
      trackFilePreview(work); // a save right after the pick waits for the picture
      await work;
      return shown;
    } else {
      modalState.image = "";
      modalState.iconPath = path;
      modalState.copyImage = false;
    }
    modalState.showImage = true;
    return true;
  }
  // "Replace media" (preview exists) and "Choose a tile picture" (no media yet).
  modal.replaceImg.addEventListener("click", async () => {
    if (modalState && (await pickReplacementMedia())) syncModalImageUi(modalState.mode);
  });
  modal.addIcon.addEventListener("click", async () => {
    if (modalState && (await pickReplacementMedia())) syncModalImageUi(modalState.mode);
  });
  modal.removeImg.addEventListener("click", () => {
    if (!modalState) return;
    previewReq++; // a picture still loading must not come back
    modalState.image = "";
    modalState.iconPath = "";
    modalState.showImage = false;
    syncModalImageUi(modalState.mode);
  });

  // Replacing the attached file re-classifies the prompt by file type:
  // stills/gifs/videos switch to the media layout, anything else to plain file.
  let replacing = null; // the replacement whose preview is still loading
  modal.replaceFile.addEventListener("click", async () => {
    if (!modalState) return;
    const session = modalSession;
    const path = await withDialog(() => invoke("pick_file_path"));
    if (!path || !modalState || session !== modalSession) return;
    modalState.filePath = path;
    reportEditorFile(path, true);
    modalState.pdfPage = 0; // a different file starts back at its own first page
    modalState.pdfPageShown = 0;
    const kind = mediaKind(path);
    const req = ++previewReq;
    const show = async () => {
      const data = await loadFilePreview(path);
      if (req !== previewReq || !modalState || session !== modalSession) return;
      modalState.image = data;
      modalState.copyImage = false; // the file itself is what gets copied
      modalState.showImage = !!kind || (PDF_EXT.test(path) && !!data); // same rule as openFileCreate
      syncModalImageUi(modalState.mode);
    };
    const work = show();
    replacing = work;
    work.catch(() => {}).then(() => { if (replacing === work) replacing = null; });
    trackFilePreview(work);
    await work;
  });

  // Re-requests the preview at the chosen page and saves it into pdf_page (the field only shows
  // for a PDF attachment, see syncModalImageUi).
  modal.pdfPage.addEventListener("change", async () => {
    if (!modalState) return;
    const session = modalSession;
    const page = Math.max(0, (Number(modal.pdfPage.value) || 1) - 1);
    const show = async () => {
      // A file just replaced settles its type and layout first; it may not be a PDF any more.
      if (replacing) {
        await replacing.catch(() => {});
        if (!modalState || session !== modalSession || !PDF_EXT.test(modalState.filePath)) return;
      }
      // The page whose picture is on show: an earlier request may still be running.
      const shown = modalState.pdfPageShown ??= modalState.pdfPage || 0;
      modalState.pdfPage = page;
      const req = ++previewReq;
      const data = await loadFilePreview(modalState.filePath, page);
      if (req !== previewReq || !modalState || session !== modalSession) return;
      if (data) { modalState.image = data; modalState.pdfPageShown = page; modal.img.src = data; return; }
      // No such page, or it cannot be drawn: page and picture stay a pair.
      modalState.pdfPage = shown;
      modal.pdfPage.value = String(shown + 1);
      failToast(t("errThumbFailed"));
    };
    const work = show();
    trackFilePreview(work); // a save right after the page change waits for its picture
    await work;
  });

  // Delete from the edit dialog: goes to the trash at once, Undo brings it back.
  modal.delete.addEventListener("click", async () => {
    if (!modalState || modalState.mode !== "edit") return;
    const id = modalState.id;
    const typedName = modal.name ? modal.name.value : "";
    // false = the delete failed: keep the editor open so the user can retry ("gone" closes like a success)
    if (!(await trashPromptWithUndo(id, typedName))) return;
    closeModal();
    await renderGrid();
    if (!libraryEl.classList.contains("hidden")) glideLibrary({ keepPlace: true });
  });
  modal.root.addEventListener("pointerdown", async (e) => {
    if (e.target !== modal.root) return;
    if (await confirmDiscardIfDirty()) closeModal();
  });

  // Any window's copy of a rotating prompt lands here: refresh every tile of
  // that id (usually one, but "prompt in multiple views" can place several).
  listen("rotation-changed", (e) => {
    const { id, index, pos, total, text } = e.payload || {};
    if (!id) return;
    // Invalidates any in-flight primeRotateState peek for this id, so its reply
    // can no longer overwrite the fresher position this push just delivered.
    const req = (rotateReqs.get(id) || 0) + 1;
    rotateReqs.set(id, req);
    const show = (state) => {
      rotateState.set(id, state);
      document.querySelectorAll(`.tile[data-id="${CSS.escape(id)}"]`).forEach((tile) => applyRotateState(tile, id));
    };
    show({ index, pos, total, text });
    // The event goes to every window, so it carries no confidential text.
    if (!text) invoke("rotation_peek", { id }).then((r) => { if (r && rotateReqs.get(id) === req) show(r); }).catch(() => {});
  });
  // Auto-advance session start/end: drives the badge's is-auto accent and,
  // on start only, a toast (no toast on end: that would just be noise).
  listen("rotation-auto", (e) => {
    const { id, active } = e.payload || {};
    if (!id) return;
    if (active) autoActiveIds.add(id); else autoActiveIds.delete(id);
    document.querySelectorAll(`.tile[data-id="${CSS.escape(id)}"]`).forEach((tile) => applyAutoBadge(tile, id));
    if (active) toast(t("rotateAutoStarted"));
  });
  listen("rotation-auto-blocked", () => {
    toast(t("rotateAutoBlocked"));
  });
  // A rotating copy is written after the copy was reported: a refused write is told here.
  listen("clipboard-write-failed", () => failToast(t("errClipboardFailed")));

  attachSelectPicker(modal.sizeSel);
  attachSelectPicker(modal.captionSize);
  attachSelectPicker(modal.hotkeyAction);
  attachSelectPicker(modal.rotateMode);
  modal.caption.addEventListener("input", updateCaptionPreview);
  modal.captionSize.addEventListener("change", updateCaptionPreview);

  attachSelectPicker(modal.fontSel);
}

// Drag & drop onto the window: a dropped file/image/PDF becomes a button right
// away (same dialog as the paperclip); dropped text fills the composer and opens
// the save dialog. Extends the existing clipboard/screenshot paths.
// A text drag that ends inside a field (the editor textarea, the library search) belongs
// to that field: the window must not swallow it and offer to discard the editor.
function dropTargetsField(e) {
  return !!e.target?.closest?.("input, textarea, [contenteditable]");
}
// A dialog layered above the editor would hide it: a drop then opens nothing.
function editorWouldBeCovered() {
  const own = $("modal");
  const layer = (el) => Number(getComputedStyle(el).zIndex) || 0;
  return [...document.querySelectorAll(".overlay:not(.hidden)")].some((el) => el !== own && layer(el) > layer(own));
}
export function setupDragDrop() {
  let bringsFile = false;
  const wv = window.__TAURI__?.webview?.getCurrentWebview?.();
  wv?.onDragDropEvent?.((e) => {
    const kind = e.payload?.type;
    document.body.classList.toggle("drag-over", kind === "enter" || kind === "over");
    // The place comes in screen pixels, the page counts in its own.
    const at = e.payload?.position;
    const x = (at?.x || 0) / window.devicePixelRatio;
    const y = (at?.y || 0) / window.devicePixelRatio;
    if (kind === "enter") bringsFile = !!e.payload?.paths?.length;
    if (kind === "leave") folderLeaves();
    else if (kind === "drop" && e.payload?.paths?.length) folderTakes(x, y);
    else if (bringsFile && at && kind !== "drop") folderFollows(x, y);
    if (kind === "drop") {
      document.body.classList.remove("drag-over");
      const path = e.payload?.paths?.[0];
      if (!path || editorWouldBeCovered()) return;
      // A drop replaces whatever the editor is showing with a new create dialog; if it is open with
      // unsaved changes, ask first, like the X button/backdrop/Escape.
      confirmDiscardOrProceed(() => openFileCreate(path).catch((err) => errToast(err)));
    }
  }).catch?.(() => {});
  // Text dropped from another app (no file paths): native handler ignores it.
  window.addEventListener("dragover", (e) => e.preventDefault());
  window.addEventListener("drop", (e) => {
    if (dropTargetsField(e)) return;
    const text = e.dataTransfer?.getData("text");
    if (text && !(e.dataTransfer.files && e.dataTransfer.files.length)) {
      e.preventDefault();
      if (editorWouldBeCovered()) return;
      confirmDiscardOrProceed(() => startCreate(text));
    }
  });
}
