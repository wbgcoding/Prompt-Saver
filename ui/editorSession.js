// Editor session: opening, closing, saving and loading a prompt into the editor.
import { $, assignModalState, autoGrow, closeColorPop, disarmButton, errToast, flag, gridEl, inputEl, invoke, libraryEl, modal, modalState, PDF_EXT, prompts, saveBtn, failToast, t } from "./core.js";
import { motionOn } from "./motion.js";
import { growFrom, shrinkTo } from "./scenes.js";
import { hasEmptyVarToken } from "./promptVars.js";
import { normSize } from "./settingsPanel.js";
import { closeTagSuggest, commitTagInput, renderTagChips, resetTagQuickAdd } from "./tags.js";
import { HOTKEY_ERRORS, hotkeyMessage, renderPromptHotkey, setPromptHotkey, showHotkeyError } from "./hotkeys.js";
import { confirmDialog } from "./dialog.js";
import { armVaultRelock, patchPromptTile, renderGrid } from "./views.js";
import { hasMarkdownSyntax } from "./markdown.js";
import { mediaKind } from "./media.js";
import { dropLateVoice, stopVoice, voiceFinished, voiceState, voiceTargetEl } from "./dictation.js";
import { placeTile, pollMissingFiles, rotateState } from "./tiles.js";
import { refreshLastEdited, renderLibrary } from "./library.js";
import { isHistoryTabOpen, renderJournal } from "./journal.js";
import { maybeDupImportToast, maybeShowSimilarHint } from "./management.js";
import { closeColorDotPop } from "./colorDot.js";
import { modalSession, modalInitial, bumpModalSession, assignModalInitial, assignColorsExpanded, assignMdEditing, assignMdLastText, assignVarsRevealed } from "./editorKernel.js";
import { renderSwatches, updateCaptionPreview, modalSnapshot } from "./editorFields.js";
import { discardEditorDraft, armDraftAutosave, disarmDraftAutosave, saveComposerDraftNow } from "./editorDraft.js";
import { updateSecretToggleUi, ensureSecretVaultUnlocked } from "./editorVault.js";
import { setNotesOpen, focusModalText } from "./editorMd.js";
import { syncModalImageUi } from "./editorFile.js";
import { rotationActive, rotationUiOn } from "./editorRotate.js";
import { confirmDiscardLocked, editorLocked, unlockEditor, resetEditorLock, wipeConfidentialEditor } from "./editorLock.js";
import { captureSaveBase, editorTexts, editorValues, saveEdit } from "./editorSave.js";

// Whatever had keyboard focus before the editor opened, so closing returns focus there instead
// of dropping it to document.body (a keyboard user's next Tab would restart from the top).
export let modalOpener = null;
export let modalSaving = false; // re-entry guard, a double-click/double-Enter must not fire two saves
const dialogBox = () => modal.root.querySelector(":scope > .modal");

// The prompt's tile, when nothing but the editor itself lies over the grid.
function tileOnShow(id) {
  if (document.querySelector(".overlay:not(.hidden):not(#modal)")) return null;
  return gridEl.querySelector(`.cell > .tile[data-id="${CSS.escape(String(id))}"]`);
}

// The recording sweep spares the file the editor holds: until the save no prompt names it.
let reportedFile = "";
// `discarded`: the editor is done with the earlier file. A saved prompt names it by now, or its own
// stored copy; otherwise nothing keeps it past the sweep.
export function reportEditorFile(path, discarded = false) {
  if (path === reportedFile) return;
  reportedFile = path;
  invoke("set_editor_recording", { path: path || null, discarded })?.catch(() => {});
}

export function openModal({ mode, id, name = "", text = "", color = "", image = "", showImage = false, copyImage = false, filePath = "", pdfPage = 0, iconPath = "", caption = "", captionSize = 0, font = "", fontSize = 0, favorite = false, tags = [], notes = "", hotkey = "", hotkeyPaste = "", variants = [], rotateMode = "", rotateAuto = false, secret = false, draftless = false, locked = false, title, targetCell, fromComposer = false }) {
  bumpModalSession();
  dropLateVoice(modal.text);
  // The new prompt takes over the field, which no longer accepts the running session's phrases.
  // A dictation into the composer whose text this dialog takes over ends here as well.
  if (voiceState !== "idle" && (voiceTargetEl === modal.text || (fromComposer && voiceTargetEl === inputEl))) stopVoice();
  modalOpener = document.activeElement;
  assignVarsRevealed(false);
  assignModalState({
    mode, id, color, image, showImage, copyImage, filePath, pdfPage, iconPath, tags: [...tags], hotkey, hotkeyPaste, targetCell,
    // Only a dialog that took its text from the composer empties the composer on save, and only
    // while the composer still holds that text: a last dictated phrase may have come in since.
    fromComposer, composerText: fromComposer ? inputEl.value : "",
    // What the editor opened with. Save compares against it and only sends an image field when the
    // picture really changed, so a save can never clear a stored image just by not having it to hand.
    imageOpened: image,
    // The text the prompt had before this dialog: save refuses to empty it. A restored draft can
    // open without text, so the stored one counts then.
    textOpened: text || (mode === "edit" && prompts.find((p) => p.id === id)?.text) || "",
    // The FULL entry list (entry 0 = what would otherwise be modal.text's value)
    // while rotation is active, empty while it is not.
    rotateEntries: variants.length ? [text, ...variants] : [],
    rotateMode,
    rotateAuto: !!rotateAuto,
    // Confidential-entry state. Toggling it is its own immediate backend action
    // (set_prompt_secret), never part of the regular save: see
    // onModalSecretToggle, which is the only place that changes this in memory.
    secret: !!secret,
    // Never autosaved as a draft (the duplicate of a confidential prompt).
    draftless: !!draftless,
    locked: !!locked,
  });
  resetEditorLock();
  reportEditorFile(filePath);
  modal.title.textContent = title;
  modal.fav.classList.toggle("active", !!favorite);
  modal.fav.setAttribute("aria-pressed", String(!!favorite));
  updateSecretToggleUi(mode, !!secret, !!copyImage, filePath);
  modal.name.value = name;
  modal.text.value = text;
  assignMdEditing(false); // every prompt opens rendered; a click on the pane starts editing
  assignMdLastText(null);
  modal.notesText.value = notes;
  setNotesOpen(!!notes.trim());
  // A note of several lines opens at its full height (a one-row field would crush it).
  requestAnimationFrame(() => autoGrow(modal.notesText));
  modal.caption.value = caption;
  modal.captionSize.value = String(normSize(captionSize) || 0);
  updateCaptionPreview();
  // Per-tile style overrides, available when creating and editing.
  modal.fontSel.value = font;
  modal.sizeSel.value = String(normSize(fontSize));
  modal.delete.classList.toggle("hidden", mode !== "edit");
  disarmButton(modal.delete, t("delete"));
  assignColorsExpanded(false);
  renderSwatches(color);
  const tagInput = $("modal-tag-input");
  if (tagInput) tagInput.value = "";
  closeTagSuggest();
  resetTagQuickAdd();
  renderTagChips();
  renderPromptHotkey();
  // Show the dialog before wiring the preview so the <video>/<img> decode and
  // lay out in a visible context (a hidden element never renders a first frame).
  const tile = mode === "edit" ? tileOnShow(id) : null;
  modal.root.classList.toggle("from-tile", !!tile && motionOn());
  modal.root.classList.remove("hidden", "under-editor");
  syncModalImageUi(mode, true);
  assignModalInitial(modalSnapshot());
  if (mode === "edit") captureSaveBase(text, variants);
  armDraftAutosave();
  if (secret) discardEditorDraft();
  if (secret || draftless) armVaultRelock();
  growFrom(tile, dialogBox());
  focusOnOpen(mode);
}

// Where the caret lands when the editor opens. A new prompt starts in the name with
// everything selected. An existing prompt with plain text opens in the text, the caret
// at its end; a Markdown prompt stays rendered, so the caret goes to the end of the name
// (nothing selected). Rotating, locked and media prompts have no text field to land in.
function focusOnOpen(mode) {
  if (mode !== "edit") {
    modal.name.focus();
    modal.name.select();
    return;
  }
  const textApplies = modal.root.classList.contains("tall") && !rotationUiOn() && !modalState.locked;
  if (textApplies && (!flag("mdPreview") || !hasMarkdownSyntax(modal.text.value))) {
    focusModalText();
    const n = modal.text.value.length;
    modal.text.setSelectionRange(n, n);
    modal.text.scrollTop = modal.text.scrollHeight;
    return;
  }
  modal.name.focus();
  const n = modal.name.value.length;
  modal.name.setSelectionRange(n, n);
}

// The preview of a file that was just swapped in: a save waits for it, or it would store the new
// file with the old picture.
let filePreviewPending = null;
export function trackFilePreview(work) {
  filePreviewPending = work;
  const done = () => { if (filePreviewPending === work) filePreviewPending = null; };
  work.then(done, done);
}
export function closeModal() {
  // A save in flight still reads modalState after its awaits: a close request waits for it.
  if (modalSaving) return;
  if (voiceState !== "idle" && voiceTargetEl === modal.text) stopVoice(); // its field is about to disappear
  closeColorPop();
  closeColorDotPop();
  closeTagSuggest();
  wipeConfidentialEditor();
  shrinkTo(modalState?.mode === "edit" ? tileOnShow(modalState.id) : null, dialogBox());
  modal.root.classList.add("hidden");
  bumpModalSession(); // a late reply for the closed editor must not write into it
  // Removing the attribute alone neither stops the playback nor releases the file.
  modal.video.pause();
  modal.video.removeAttribute("src");
  modal.video.load();
  // An orderly close (save or deliberate cancel/discard; every caller funnels through here)
  // drops the autosave draft at once instead of leaving it for the boot-time recovery check to
  // offer back for nothing.
  disarmDraftAutosave();
  if (modalState) discardEditorDraft();
  reportEditorFile("", true);
  assignModalState(null);
  assignModalInitial("");
  // A tile the editor was opened from can be gone by the time it closes (deleted mid-edit, or
  // its DOM node replaced); focusing a detached element is a harmless no-op.
  modalOpener?.focus?.();
  modalOpener = null;
}

// Ask before dismissing the modal via the background. A new save dialog (text,
// image, file, screenshot) always holds unsaved work; an edit only when changed.
export async function confirmDiscardIfDirty() {
  if (modalSaving) return false; // Escape, X, cancel and the backdrop are ignored while the save runs
  if (editorLocked()) return confirmDiscardLocked();
  commitTagInput();
  const isNew = modalState && modalState.mode !== "edit";
  if (!isNew && modalSnapshot() === modalInitial) {
    if (voiceState === "idle" || voiceTargetEl !== modal.text) return true;
    // A phrase still on the way is a change too.
    if (!(await finishDictation())) return false;
    if (modalSnapshot() === modalInitial) return true;
  }
  // Save is the primary answer (Enter saves), Discard the second way out, Keep editing stays.
  const answer = await confirmDialog({
    title: t("discardTitle"),
    message: t("discardMsg"),
    confirmLabel: t("save"),
    altLabel: t("discardConfirm"),
    altDanger: true,
    cancelLabel: t("keepEditing"),
    danger: false,
  });
  if (answer === "alt") return true;
  if (answer !== true) return false;
  // A save that stops short (missing name, refused hotkey, locked vault) keeps the editor open,
  // so the caller must not go on as if it had closed.
  await confirmModal();
  return !modalState;
}

// Same guard as the X button/backdrop/Escape, for an action (drag-drop) that can
// fire with no editor open at all: confirmDiscardIfDirty relies on modalState
// being set, so it is only asked when the modal is actually visible.
export function confirmDiscardOrProceed(run) {
  if (modal.root.classList.contains("hidden")) {
    run();
    return;
  }
  confirmDiscardIfDirty().then((ok) => {
    if (!ok) return;
    // Closed first, so the next dialog takes its way back from outside this one. A save above
    // has closed it already.
    if (!modal.root.classList.contains("hidden")) closeModal();
    run();
  });
}

export function startCreate(dropped) {
  // Text dropped on the window opens the dialog directly and leaves the composer's own text alone.
  const text = (typeof dropped === "string" ? dropped : inputEl.value).trim();
  if (!text) return;
  // Carry the composed text into the dialog so it can be reviewed/edited (and
  // previewed as Markdown) before saving.
  openModal({ mode: "create", text, title: t("nameModalTitle"), fromComposer: typeof dropped !== "string" });
}

// Points at an empty required field. The screenshot editor may lie above this dialog (its question
// "keep as button" saves here first): the focus stays there and a notice names what is missing.
function pointAtMissing(focusField) {
  if ($("snip-edit").classList.contains("hidden")) focusField();
  else failToast(t("saveNeedsNameText"));
}

// With several texts the single text field is hidden: the first entry takes the focus.
function focusEditorText(rotating) {
  if (rotating) modal.rotateEntries.querySelector(".rotate-entry-input")?.focus();
  else focusModalText();
}

// How long a save or close waits for the phrase still being transcribed.
const VOICE_SAVE_WAIT_MS = 20000;
// Stops the dictation into this dialog and holds it until the last phrase is in the field; the
// save button shows the wait. False when the dialog was locked or replaced meanwhile.
async function finishDictation() {
  const session = modalSession;
  const label = modal.confirm.textContent;
  modalSaving = true;
  modal.confirm.disabled = true;
  modal.confirm.textContent = t("voiceSaveWaiting");
  let complete = false;
  try {
    stopVoice();
    complete = await voiceFinished(VOICE_SAVE_WAIT_MS);
  } finally {
    modalSaving = false;
    modal.confirm.disabled = false;
    modal.confirm.textContent = label;
  }
  if (!complete) failToast(t("voiceEndMissing"));
  return !!modalState && !editorLocked() && session === modalSession;
}

export async function confirmModal() {
  if (!modalState || modalSaving || editorLocked()) return;
  // Saving ends a dictation session targeting this dialog's text field (one of the five stop
  // paths), so the recognizer never keeps listening into a field that just closed.
  if (voiceState !== "idle" && voiceTargetEl === modal.text && !(await finishDictation())) return;
  commitTagInput();
  if (!modal.name.value.trim()) { pointAtMissing(() => modal.name.focus()); return; }
  if (filePreviewPending) {
    const session = modalSession;
    await filePreviewPending.catch(() => {});
    if (!modalState || modalSaving || editorLocked() || session !== modalSession) return;
  }
  // While rotating, the real text lives in rotateEntries, not modal.text.
  const rotating = rotationUiOn();
  // A {?} with no name inside never becomes a fillable variable: warn now,
  // while it is still one click away from being fixed, instead of after it is saved.
  if (editorTexts().some(hasEmptyVarToken)) {
    const proceed = await confirmDialog({
      title: t("emptyVarTitle"),
      message: t("emptyVarBody"),
      confirmLabel: t("emptyVarSaveAnyway"),
      danger: false,
    });
    if (!proceed) { if (!rotating) focusModalText(); return; }
    if (!modalState || editorLocked()) return; // locked while asking: closed, or the fields are empty now
  }
  // NOTE: Tauri expects camelCase keys for snake_case Rust args.
  const values = editorValues();
  const { name, color, image, showImage, copyImage, filePath, pdfPage, iconPath, caption, captionSize, font, fontSize, favorite, tags, notes, hotkey, hotkeyPaste, variants, rotateMode, rotateAuto } = values;
  // Double-click on an empty cell opened this dialog for that exact spot: the
  // backend's own first-free-cell placement would otherwise ignore it.
  const targetCell = modalState.targetCell;
  let saved = null;
  // Set when the editor stays open: the question about two versions or the unlock was cancelled.
  let kept = false;
  modalSaving = true;
  modal.confirm.disabled = true;
  try {
    if (modalState.mode === "create") {
      const text = rotationActive() ? (editorTexts().map((s) => s.trim()).find(Boolean) || "") : modal.text.value.trim();
      // Nothing to save yet: keep the dialog (and everything else typed into it)
      // and point at the missing text, like a missing name does.
      if (!text) { pointAtMissing(() => focusEditorText(rotating)); return; }
      // A recreated confidential entry is sealed by the backend before its first write.
      saved = await invoke("add_prompt", { name, text, color, image, showImage, copyImage, filePath, pdfPage, iconPath, caption, captionSize, font, fontSize, favorite, tags, notes, hotkey, hotkeyPaste, variants, rotateMode, rotateAuto, secret: modalState.reSecret ? true : undefined });
      if (modalState.fromComposer && inputEl.value === modalState.composerText) {
        inputEl.value = "";
        autoGrow(inputEl);
        saveBtn.disabled = true;
        saveComposerDraftNow();
      }
    } else if (modalState.mode === "image-create" || modalState.mode === "file-create") {
      // The name doubles as the copy text when shown as text.
      saved = await invoke("add_prompt", { name, text: name, color, image, showImage, copyImage, filePath, pdfPage, iconPath, caption, captionSize, font, fontSize, favorite, tags, notes, hotkey, hotkeyPaste, variants: [], rotateMode: "", rotateAuto: false });
    } else {
      // Clearing the text is not a save; a prompt that was already empty stays editable.
      if (!values.text.trim() && !(copyImage || filePath) && (modalState.textOpened || "").trim()) {
        pointAtMissing(() => focusEditorText(rotating));
        return;
      }
      saved = await saveEdit(values);
      if (saved === undefined) { kept = true; return; }
      // Save can turn rotateAuto off (or drop it below two entries) while a session for this prompt
      // is armed: end it now instead of waiting for the next paste to notice, like the tile menu's
      // own toggle. A no-op on the backend if no session runs for this id.
      if (saved && !saved.rotate_auto) await invoke("rotation_end_auto", { id: modalState.id }).catch(() => {});
    }
  } catch (err) {
    const errStr = String(err);
    // save-failed has no hotkey involved: route it through the same message the persist-failed
    // event uses. Any other non-hotkey error goes through the shared mapper (errToast), not
    // hotkeyMessage's "hotkey failed" fallback. The modal stays open so nothing typed is lost.
    if (HOTKEY_ERRORS[errStr]) failToast(hotkeyMessage(errStr));
    else if (errStr === "save-failed") failToast(t("persistFailed"));
    else errToast(err);
    // A binding the backend refused was never stored, so the field must not keep
    // showing it: the stored one comes back (none for a new prompt) and the reason is named where
    // it was captured.
    if (HOTKEY_ERRORS[errStr] && hotkey) {
      const stored = modalState.mode === "edit" ? modalState.base : null;
      modalState.hotkeyPaste = stored?.hotkeyPaste || "";
      setPromptHotkey(stored?.hotkey && stored.hotkey !== hotkey ? stored.hotkey : "");
      showHotkeyError(hotkeyMessage(errStr));
    }
    return;
  } finally {
    modalSaving = false;
    modal.confirm.disabled = false;
    // The disabled button could not take the focus the closing question gave back.
    if (kept) (editorLocked() ? $("modal-unlock") : modal.confirm).focus();
  }
  // The entry vanished while it was open (deleted elsewhere): closing now would
  // lose everything typed, so the dialog stays and offers the text as a new one.
  if (!saved && modalState.mode === "edit") {
    const state = modalState;
    // This editor holds the only copy now: a lock covers it instead of closing it.
    state.gone = true;
    const asNew = await confirmDialog({
      title: t("editGoneTitle"),
      message: t("editGoneMsg"),
      confirmLabel: t("editGoneSaveNew"),
      danger: false,
    });
    if (!asNew || modalState !== state) return;
    // A confidential text stays confidential, which needs the vault open.
    if (editorLocked()) await unlockEditor();
    else if (state.secret && !(await ensureSecretVaultUnlocked())) return;
    if (modalState !== state || editorLocked()) return;
    modalState.reSecret = !!modalState.secret;
    modalState.mode = filePath ? "file-create" : copyImage ? "image-create" : "create";
    await confirmModal();
    return;
  }
  // The backend hands back what it really stored. An empty hotkey where one
  // was sent means the OS refused the combination between the check and the save.
  if (hotkey && saved && !saved.hotkey) failToast(t("promptHotkeyFail"));
  // The near-duplicate check the import path runs, also after creating a prompt by hand; it runs
  // before closeModal() clears modalState.
  const wasCreate = modalState.mode === "create" || modalState.mode === "image-create" || modalState.mode === "file-create";
  const wasEdit = modalState.mode === "edit";
  // An edit can change entry count/text: drop the cached rotation state so the
  // grid re-render below primes it fresh instead of keeping a stale badge/tooltip
  // (primeRotateState only ever peeks once per id otherwise).
  if (saved) rotateState.delete(saved.id);
  const before = wasEdit && saved ? prompts.find((p) => p.id === saved.id) : null;
  closeModal();
  // A plain edit redraws only its own tile (what update_prompt returned is the stored state);
  // everything else, creation included, takes the fetching full render.
  const patched = !!before && !targetCell && patchPromptTile(saved);
  if (!patched) await renderGrid();
  if (saved && targetCell) await placeTile(saved.id, targetCell[0], targetCell[1]);
  // A replaced file clears the error immediately; an edit that left both paths alone has nothing to recheck.
  if (!patched || !before || before.file_path !== saved.file_path || before.icon_path !== saved.icon_path) pollMissingFiles();
  if (!libraryEl.classList.contains("hidden")) {
    // An edit may have changed this prompt's "last edited" rank: the library stayed open
    // underneath, so the usual refresh-on-open never fired for it.
    if (wasEdit && flag("promptHistory")) await refreshLastEdited();
    renderLibrary({ keepPlace: true });
    // A history row copies the prompt it was built with, so the saved text has to reach it.
    if (isHistoryTabOpen()) renderJournal();
  }
  if (saved && wasCreate) maybeDupImportToast(1);
  // Runs for a create and an edit, unlike maybeDupImportToast above; fired after everything the
  // save needed is done and never awaited, so a slow scan can only delay the hint toast.
  if (saved) maybeShowSimilarHint(saved.id);
}

// A stored prompt as the editor's fields. Both "edit" and "duplicate" go through here, so a
// newly added prompt field cannot reach one and be forgotten in the other; each caller
// overrides only what differs between them.
export function promptToModal(p) {
  const kind = p.file_path ? mediaKind(p.file_path) : "";
  return {
    name: p.name,
    text: p.text,
    color: p.color || "",
    image: p.image || "",
    showImage: p.show_image || false,
    copyImage: p.copy_image || false,
    filePath: p.file_path || "",
    pdfPage: p.pdf_page || 0,
    iconPath: p.icon_path || "",
    caption: p.caption || "",
    captionSize: p.caption_size || 0,
    font: p.font || "",
    fontSize: p.font_size || 0,
    favorite: p.favorite || false,
    tags: p.tags || [],
    notes: p.notes || "",
    hotkey: p.hotkey || "",
    hotkeyPaste: p.hotkey_paste || "",
    variants: p.variants || [],
    rotateMode: p.rotate_mode || "",
    rotateAuto: p.rotate_auto || false,
    // get_prompt refuses a locked confidential entry outright, so `secret` (if true) always means
    // decrypted, editable text below, never leftover ciphertext.
    secret: p.secret || false,
    title: p.file_path
      ? t(kind === "video" ? "videoEditTitle" : kind ? "imageEditTitle" : "fileEditTitle")
      : p.copy_image ? t("imageEditTitle") : t("editModalTitle"),
  };
}

export async function duplicatePrompt(id) {
  const session = modalSession;
  let p;
  try {
    p = await invoke("get_prompt", { id });
  } catch (err) {
    if (String(err) === "secret-locked" && (await ensureSecretVaultUnlocked())) {
      p = await invoke("get_prompt", { id }).catch((e2) => { errToast(e2); return null; });
    } else {
      if (String(err) !== "secret-locked") errToast(err);
      return;
    }
  }
  // A dialog opened while the prompt was fetched must not be replaced.
  if (!p || session !== modalSession) return;
  // A duplicate carries everything except what identifies the prompt and its hotkey (one
  // accelerator, one prompt): it opens the create dialog prefilled, so the user can review or
  // cancel before anything is saved. The copy starts unstarred, unbound and not confidential.
  // An image or file entry takes its copy text from the new name (no text field), so it opens
  // in the matching create mode; the heading is the one a fresh entry of that kind gets.
  const mode = p.file_path ? "file-create" : p.copy_image ? "image-create" : "create";
  const kind = p.file_path ? mediaKind(p.file_path) : "";
  const title = p.file_path
    ? t(kind === "video" ? "videoModalTitle" : kind || PDF_EXT.test(p.file_path) ? "imageModalTitle" : "fileModalTitle")
    : p.copy_image ? t("imageModalTitle") : t("nameModalTitle");
  openModal({
    ...promptToModal(p),
    mode,
    title,
    name: `${p.name} (${t("duplicateSuffix")})`,
    favorite: false,
    secret: false,
    // The copy is not confidential, but it opens with the revealed text of one that is.
    draftless: !!p.secret,
    hotkey: "",
    hotkeyPaste: "",
  });
}

export async function editPrompt(id) {
  // A request from outside (the tray, a pill menu) can arrive while the editor holds
  // unsaved work: ask first, and close the open session the way Cancel does.
  if (modalState) {
    if (!(await confirmDiscardIfDirty())) return;
    closeModal();
  }
  const session = modalSession;
  let p;
  try {
    p = await invoke("get_prompt", { id });
  } catch (err) {
    // A confidential entry the vault has no key for: ask for it, as a copy would at its first
    // access, then retry the fetch once instead of refusing.
    if (String(err) === "secret-locked" && (await ensureSecretVaultUnlocked())) {
      p = await invoke("get_prompt", { id }).catch((e2) => { errToast(e2); return null; });
    } else {
      if (String(err) !== "secret-locked") errToast(err);
      return;
    }
  }
  // Another editor session opened while the fetch or the unlock dialog was pending: keep it.
  if (p && session === modalSession) {
    openModal({ ...promptToModal(p), mode: "edit", id });
  }
}
