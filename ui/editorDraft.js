// Editor draft: the crash-recovery autosave of the open editor's text side.
import { invoke, modal, modalState, inputEl, saveBtn, autoGrow } from "./core.js";
import { EDITOR_DRAFT_SECS } from "./copyDefaults.js";
import { rotationActive, rotationUiOn } from "./editorRotate.js";

export let draftTimer = null; // editor-draft autosave tick, armed by openModal, disarmed by closeModal
export let draftLastSaved = null; // fingerprint of the last written draft, so an unchanged tick skips the write
// Only the text side (name/text/variants) is drafted; an attached image stays with the prompt
// itself. One row on the backend (id "current"), since only one editor is open at a time; the
// fingerprint check keeps an unchanged tick from rewriting that row while the user reads.
export function draftEditorFields() {
  if (!modalState) return null;
  // A confidential entry is never drafted: the draft row would hold its revealed text. The same
  // goes for the duplicate of one (draftless): its copy is a plain prompt but starts as that text.
  if (modalState.secret || modalState.draftless) return null;
  const rotating = rotationUiOn();
  const hasVariants = rotationActive();
  const entries = rotating
    ? modalState.rotateEntries
    : hasVariants
      ? [modal.text.value, ...modalState.rotateEntries.slice(1)]
      : [modal.text.value];
  const promptId = modalState.mode === "edit" ? modalState.id : "neu";
  return { promptId, name: modal.name.value, text: entries[0] || "", variants: JSON.stringify(entries.slice(1)) };
}

let draftWrite = null; // the draft write still in flight, so a discard can queue behind it

export async function saveDraftNow() {
  const fields = draftEditorFields();
  if (!fields) return;
  const fp = JSON.stringify(fields);
  if (fp === draftLastSaved) return; // nothing changed since the last write
  draftLastSaved = fp;
  const write = invoke("save_editor_draft", fields);
  draftWrite = write;
  try {
    await write;
  } catch (_) {
    draftLastSaved = null; // let the next tick retry a failed write
  } finally {
    if (draftWrite === write) draftWrite = null;
  }
}

// The discard goes out only after a tick's write has landed, or that write could arrive second
// and leave a stale draft behind for the boot recovery to offer.
export async function discardEditorDraft() {
  if (draftWrite) await draftWrite.catch(() => {});
  try { await invoke("discard_editor_draft"); } catch (_) { /* nothing to drop */ }
}

export function armDraftAutosave() {
  if (draftTimer) { clearInterval(draftTimer); draftTimer = null; }
  draftLastSaved = null;
  draftTimer = setInterval(saveDraftNow, EDITOR_DRAFT_SECS * 1000);
}

export function disarmDraftAutosave() {
  if (draftTimer) { clearInterval(draftTimer); draftTimer = null; }
  draftLastSaved = null;
}

// Composer draft: the text in the bottom input survives a crash or power loss. Every edit is
// written shortly after typing stops (and at once when the window hides); the row is removed
// when the field is emptied, by the user or by a successful save of the prompt it became.
const COMPOSER_DRAFT_DELAY_MS = 300;
let composerTimer = null;
let composerLastSaved = null;

export function saveComposerDraftNow() {
  if (composerTimer) { clearTimeout(composerTimer); composerTimer = null; }
  const text = inputEl.value.trim() ? inputEl.value : "";
  if (text === composerLastSaved) return Promise.resolve();
  composerLastSaved = text;
  return invoke("save_composer_draft", { text }).catch(() => { composerLastSaved = null; });
}

export function saveComposerDraftSoon() {
  if (composerTimer) clearTimeout(composerTimer);
  composerTimer = setTimeout(saveComposerDraftNow, COMPOSER_DRAFT_DELAY_MS);
}

// Boot: put a kept composer text back, unless something (a CLI hand-off) already filled the field.
export async function restoreComposerDraft() {
  const text = await invoke("load_composer_draft").catch(() => null);
  composerLastSaved = text || "";
  if (!text || inputEl.value) return;
  inputEl.value = text;
  autoGrow(inputEl);
  saveBtn.disabled = !text.trim();
}
