// What a save of the editor writes. An edit sends only what was changed here, so a change made
// elsewhere while the editor was open (another window, the command line, folder sync) stays; a
// text changed on both sides asks which one to keep.
import { errToast, flag, invoke, modal, modalState, failToast, t } from "./core.js";
import { confirmDialog } from "./dialog.js";
import { mediaKind } from "./media.js";
import { rotationActive, rotationUiOn } from "./editorRotate.js";
import { ensureSecretVaultUnlocked } from "./editorVault.js";
import { writeState } from "./views.js";

// The texts the editor holds, the first one first. While rotating they live in rotateEntries, not
// in modal.text. With the feature off but entries still stored they are kept: the first comes from
// the visible field (the one just edited), the others stay as they are.
export function editorTexts() {
  if (rotationUiOn()) return modalState.rotateEntries;
  return rotationActive() ? [modal.text.value, ...modalState.rotateEntries.slice(1)] : [modal.text.value];
}

// Every value a save writes, under the argument names of add_prompt and update_prompt.
export function editorValues() {
  const several = rotationActive();
  // Empty entries are dropped on save, the first one included: the first one left is the text.
  const filled = several ? editorTexts().map((s) => s.trim()).filter(Boolean) : [];
  const variants = filled.slice(1);
  const name = modal.name.value.trim();
  const image = modalState.image || "";
  const filePath = modalState.filePath || "";
  const iconPath = modalState.iconPath || "";
  // Path media (gif/video icon or attachment) shows without a stored image.
  const showImage = image || mediaKind(filePath) || mediaKind(iconPath) ? modalState.showImage : false;
  const copyImage = image ? modalState.copyImage : false;
  const hotkey = modalState.hotkey || "";
  return {
    name,
    // A picture or file entry copies no text of its own: the name doubles as the text.
    text: copyImage || filePath ? name : several ? (filled[0] || "") : modal.text.value,
    color: modalState.color || "",
    image, showImage, copyImage, filePath,
    pdfPage: modalState.pdfPage || 0,
    iconPath,
    caption: modal.caption.value.trim(),
    captionSize: Number(modal.captionSize.value) || 0,
    font: modal.fontSel.value,
    fontSize: Number(modal.sizeSel.value) || 0,
    favorite: modal.fav.classList.contains("active"),
    // Kept while their feature is off, so switching it off never drops stored tags or notes.
    tags: [...(modalState.tags || [])],
    notes: modal.notesText.value,
    hotkey,
    hotkeyPaste: hotkey ? (modalState.hotkeyPaste || "") : "",
    variants,
    rotateMode: variants.length && modalState.rotateMode === "random" ? "random" : "",
    rotateAuto: variants.length ? !!modalState.rotateAuto : false,
  };
}

// Text and entries are one piece of content, a shortcut and its paste action belong together,
// and a new attachment brings what describes it. The image is not part of that: one that never
// loaded must not erase the stored one.
const TOGETHER = [["text", "variants"], ["hotkey", "hotkeyPaste"]];
const WITH_FILE = ["pdfPage", "showImage", "copyImage"];

export function changedFields(base, now) {
  const changed = new Set(Object.keys(now).filter((k) => JSON.stringify(now[k]) !== JSON.stringify(base[k])));
  for (const group of TOGETHER) if (group.some((k) => changed.has(k))) group.forEach((k) => changed.add(k));
  if (changed.has("filePath")) WITH_FILE.forEach((k) => changed.add(k));
  return Object.fromEntries([...changed].map((k) => [k, now[k]]));
}

// Remember what the editor opened with: the values its fields show, and the stored content as it
// came, which the backend compares with what it holds at the time of the save.
export function captureSaveBase(text, variants) {
  modalState.base = editorValues();
  modalState.stored = { text, variants };
}

// Take `p` as the stored prompt of the open editor, for fields that show something else (a
// recovered draft) or were just rewritten in the store (a restored version).
export function rebaseSaveBase(p) {
  if (!modalState?.base) return;
  const name = p.name.trim();
  const list = p.variants?.length ? [p.text, ...p.variants].map((s) => s.trim()).filter(Boolean) : null;
  const several = !!list && list.length > 1;
  Object.assign(modalState.base, {
    name,
    text: modalState.copyImage || modalState.filePath ? name : list ? (list[0] || "") : p.text.replace(/\r\n?/g, "\n"),
    variants: list ? list.slice(1) : [],
    rotateMode: several && p.rotate_mode === "random" ? "random" : "",
    rotateAuto: several && !!p.rotate_auto,
  });
  modalState.stored = { text: p.text, variants: p.variants || [] };
}

// A save changes what the grid shows. The password question is never part of the write.
const writePrompt = (args) => writeState(() => invoke("update_prompt", args));

// Run a command that needs the vault for a confidential entry. When the key ran out while the
// dialog was open, ask for the password and run it once more; undefined when that is cancelled.
async function withVault(run) {
  try {
    return await run();
  } catch (err) {
    if (String(err) !== "secret-locked") throw err;
    if (!(await ensureSecretVaultUnlocked())) return undefined;
    return run();
  }
}

// Write the stored content back over the save that just recorded it as a version. When that
// fails the saved text stays and the error is shown.
async function putBack(id, stored, saved, derived) {
  try {
    const args = { id, text: stored.text, variants: stored.variants || [], rotateMode: stored.rotate_mode || "", rotateAuto: !!stored.rotate_auto };
    if (derived) args.name = stored.name;
    return (await writePrompt(args)) || saved;
  } catch (err) {
    if (String(err) === "save-failed") failToast(t("persistFailed"));
    else errToast(err);
    return saved;
  }
}

// Save the edit of the open prompt. Returns what is stored now, null when the prompt is gone and
// undefined when the editor stays open (the question or the unlock was cancelled).
export async function saveEdit(values) {
  const { id } = modalState;
  const args = { id, ...changedFields(modalState.base || {}, values) };
  if ("text" in args && modalState.stored) {
    args.baseText = modalState.stored.text;
    args.baseVariants = modalState.stored.variants;
  }
  const derived = !!(values.copyImage || values.filePath);
  let restore = null;
  for (;;) {
    try {
      const saved = await withVault(() => writePrompt(args));
      return saved && restore ? await putBack(id, restore, saved, derived) : saved;
    } catch (err) {
      if (String(err) !== "edit-conflict") throw err;
    }
    const stored = await withVault(() => invoke("get_prompt", { id }));
    if (!stored) return stored;
    const history = flag("promptHistory");
    const answer = await confirmDialog({
      title: t("editConflictTitle"),
      message: t(history ? "editConflictMsg" : "editConflictMsgNoHistory"),
      confirmLabel: t("editConflictMine"),
      altLabel: t("editConflictTheirs"),
      danger: false,
      focusCancel: true,
    });
    if (!answer) return undefined;
    // A further change while the question was up asks again.
    args.baseText = stored.text;
    args.baseVariants = stored.variants || [];
    restore = null;
    if (answer !== "alt") continue;
    // With a version history the edit is saved first and the stored content put back, so both
    // are kept; without one there is nothing to keep it in and the content is left alone.
    if (history) restore = stored;
    else for (const k of ["text", "variants", "rotateMode", "rotateAuto", "baseText", "baseVariants"]) delete args[k];
  }
}
