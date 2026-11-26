// Screenshot editor entry: builds the shared ctx and wires the editor's parts together.
import { createSnipCtx } from "./snipEditorKernel.js";
import { initSnipHistory } from "./snipEditorHistory.js";
import { initSnipCrop } from "./snipEditorCrop.js";
import { initSnipText } from "./snipEditorText.js";
import { initSnipToolbar } from "./snipEditorToolbar.js";
import { initSnipPointer } from "./snipEditorPointer.js";
import { initSnipSession } from "./snipEditorSession.js";

export function initSnipEditor() {
  const ctx = createSnipCtx();
  initSnipHistory(ctx);
  initSnipCrop(ctx);
  initSnipText(ctx);
  initSnipToolbar(ctx);
  initSnipPointer(ctx);
  initSnipSession(ctx);
  const { snipEditOpen, snipEdit, snipEditState, snipEditCancel, snipEditRequestClose, snipCopyImage } = ctx;
  return { snipEditOpen, snipEdit, snipEditState, snipEditCancel, snipEditRequestClose, snipCopyImage };
}
