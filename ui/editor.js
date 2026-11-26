// The prompt editor modal: drafts, variable helpers, diff and history, file preview and dialogs. The parts live in
// the editor<Part> modules; this entry re-exports them so importers keep one path.
export * from "./editorKernel.js";
export * from "./editorFields.js";
export * from "./editorDraft.js";
export * from "./editorSession.js";
export * from "./editorVault.js";
export * from "./editorMd.js";
export * from "./editorHistory.js";
export * from "./editorFile.js";
export * from "./editorRotate.js";
export * from "./editorBind.js";
import { $ } from "./core.js";
import { insertHelperVar } from "./editorFields.js";

export function wireEditor() {
  $("modal-var-add").addEventListener("click", insertHelperVar);
  for (const id of ["modal-var-name", "modal-var-opts"]) {
    $(id).addEventListener("keydown", (e) => {
      if (e.key !== "Enter" || e.isComposing) return;
      e.preventDefault(); // Enter here inserts, it must not submit the editor
      insertHelperVar();
    });
  }
}
