// The editor and the compare view under the vault: once it locks, their confidential text leaves
// the page, and a copy taken from them reaches the clipboard only as a private one.
import { $, closeColorPop, errToast, invoke, modal, modalState, prompts, t } from "./core.js";
import { confirmDialog } from "./dialog.js";
import { copyTextChecked } from "./floatShared.js";
import { stopVoice, voiceState, voiceTargetEl } from "./dictation.js";
import { closeColorDotPop } from "./colorDot.js";
import { closeTagSuggest, commitTagInput } from "./tags.js";
import { armVaultRelock } from "./views.js";
import { closeCompareView, compareState } from "./management.js";
import { assignMdLastText, modalInitial, modalSession } from "./editorKernel.js";
import { modalSnapshot, updateCaptionPreview } from "./editorFields.js";
import { closeModal, modalSaving } from "./editorSession.js";
import { ensureSecretVaultUnlocked } from "./editorVault.js";
import { focusModalText, updateLenCounter } from "./editorMd.js";
import { syncModalImageUi } from "./editorFile.js";
import { renderRotateUi } from "./editorRotate.js";
import { clearHistory, loadHistory } from "./editorHistory.js";
import { closeTileFolderPop, folderById, folderMembers, tileFolderPopId } from "./gridFolders.js";
import { closeCtx } from "./gridMenus.js";
import { hasImage } from "./tiles.js";
import { closeLightbox } from "./windowChrome.js";

// The duplicate of a confidential prompt (draftless) shows the revealed text as well.
const editorConfidential = () => !!modalState && !!(modalState.secret || modalState.draftless);
const compareConfidential = () => !!compareState?.prompts.some((p) => p.secret);
export const editorLocked = () => !!modalState?.covered;

// Whether confidential text is readable in one of the two right now.
export const confidentialOnShow = () => (editorConfidential() && !editorLocked()) || compareConfidential();

// Pictures of confidential prompts outside the editor: an open grid folder with its member menu,
// and the lightbox over any of them.
function closeConfidentialPictures() {
  const folder = tileFolderPopId && folderById(tileFolderPopId);
  if (folder && folderMembers(folder).some((p) => p.secret)) {
    closeCtx();
    closeTileFolderPop();
  }
  if (prompts.some((p) => p.secret && (hasImage(p) || p.icon_path))) closeLightbox();
}

// The vault locked: the compare view closes, and so does an unchanged editor. One with unsaved
// edits keeps them in memory behind a lock face.
export function lockOpenViews() {
  closeConfidentialPictures();
  if (compareConfidential()) closeCompareView();
  if (!editorConfidential() || editorLocked()) return;
  commitTagInput(); // a tag still in the input counts as an edit
  // A dictation still running has a phrase to come, which only a covered editor can keep.
  const dictating = voiceState !== "idle" && voiceTargetEl === modal.text;
  if (modalState.mode === "edit" && !modalState.gone && !modalSaving && !dictating && modalSnapshot() === modalInitial) { closeModal(); return; }
  coverEditor();
}

function setFace(covered) {
  modal.root.querySelector(":scope > .modal").classList.toggle("covered", covered);
  $("modal-lock").classList.toggle("hidden", !covered);
}

// A newly opened editor never starts behind the face of the one before.
export const resetEditorLock = () => setFace(false);

// Takes the text and everything drawn from it off the page.
function wipeEditorText() {
  modal.text.value = modal.notesText.value = modal.caption.value = "";
  modal.rotateEntries.replaceChildren();
  modal.rotateNext.textContent = "";
  modal.mdPreview.replaceChildren();
  // Unlocking draws the picture again from the editor's state.
  modal.img.onerror = null;
  modal.img.removeAttribute("src");
  assignMdLastText(null);
  updateCaptionPreview();
  updateLenCounter();
  clearHistory();
}

// A closed editor stays in the page, hidden.
export function wipeConfidentialEditor() {
  if (editorConfidential()) wipeEditorText();
}

function coverEditor() {
  if (voiceState !== "idle" && modal.root.contains(voiceTargetEl)) stopVoice();
  closeColorPop();
  closeColorDotPop();
  closeTagSuggest();
  modalState.covered = {
    text: modal.text.value, notes: modal.notesText.value, caption: modal.caption.value,
    entries: modalState.rotateEntries, caret: modal.text.selectionStart,
  };
  modalState.rotateEntries = [];
  wipeEditorText();
  setFace(true);
  // A dialog on top (password, discard, conflict) keeps its focus.
  const at = document.activeElement;
  if (!at || at === document.body || modal.root.contains(at)) $("modal-unlock").focus();
}

export async function unlockEditor() {
  const session = modalSession;
  if (!(await ensureSecretVaultUnlocked())) return;
  const held = modalState?.covered;
  if (!held || session !== modalSession) return;
  delete modalState.covered;
  modal.text.value = held.text;
  modal.notesText.value = held.notes;
  modal.caption.value = held.caption;
  modalState.rotateEntries = held.entries;
  setFace(false);
  updateCaptionPreview();
  syncModalImageUi(modalState.mode);
  renderRotateUi();
  if (modalState.mode === "edit" && !$("modal-history").classList.contains("hidden")) loadHistory(modalState.id);
  if (modal.rotateList.classList.contains("hidden")) focusModalText();
  else modal.name.focus();
  armVaultRelock();
}

// The question before a locked editor closes. Saving is not offered: what it would save is
// not on screen.
export const confirmDiscardLocked = () => confirmDialog({
  title: t("discardTitle"),
  message: t("discardMsg"),
  confirmLabel: t("discardConfirm"),
  cancelLabel: t("keepEditing"),
  danger: true,
});

// The browser's own copy would land in the clipboard history and the clipboard inbox.
function privateCopy(e) {
  const touches = (root) => !root.classList.contains("hidden")
    && (root.contains(e.target) || !!window.getSelection()?.containsNode(root, true));
  if (!(editorConfidential() && touches(modal.root)) && !(compareConfidential() && touches($("compare-modal")))) return;
  const field = typeof e.target?.selectionStart === "number" ? e.target : null;
  const text = field ? field.value.slice(field.selectionStart, field.selectionEnd) : String(window.getSelection() || "");
  if (!text) return;
  e.preventDefault();
  const cut = e.type === "cut" && field && !field.readOnly;
  const from = field?.selectionStart, to = field?.selectionEnd;
  copyTextChecked(invoke, text, { secret: true }).then(() => {
    // Only what reached the clipboard goes, and only while it is still the selection. The
    // editing command keeps Ctrl+Z working.
    if (cut && document.activeElement === field && field.selectionStart === from && field.selectionEnd === to
      && field.value.slice(from, to) === text) document.execCommand("delete");
  }).catch((err) => errToast(err));
}

export function bindEditorLock() {
  document.addEventListener("copy", privateCopy);
  document.addEventListener("cut", privateCopy);
  $("modal-unlock").addEventListener("click", unlockEditor);
}
