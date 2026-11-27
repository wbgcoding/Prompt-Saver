import { $, errToast, flag, invoke, listen } from "./core.js";
import { startFileCreate, startFileFromClipboard } from "./editor.js";

export let captureUi;
let captureUiLoad;

export async function ensureCaptureUi() {
  if (!flag("captureTools")) return;
  if (!captureUi) {
    captureUiLoad ??= (async () => {
      const capture = await import("./capture.js");
      if (!flag("captureTools")) return;
      capture.wireCapture();
      captureUi = capture.bindCapture();
    })().finally(() => { captureUiLoad = null; });
    await captureUiLoad;
  }
  if (flag("captureTools")) return captureUi;
}

export async function openCaptureFileInEditor(path) {
  return (await ensureCaptureUi())?.openExternalFileInEditor(path);
}

export async function openCaptureVideoEditor(options) {
  return (await ensureCaptureUi())?.openVideoEditor(options);
}

export async function openCaptureManager(kind) {
  const ui = await ensureCaptureUi();
  return kind === "screenshots" ? ui?.openScreenshotManager() : ui?.openVideoCleanup();
}

// Read the pending handoff before importing so an ordinary startup stays lazy.
export async function requestEditImage() {
  if (!flag("captureTools")) return;
  const path = await invoke("take_pending_edit_image").catch(() => null);
  if (path) await (await ensureCaptureUi())?.openRequestedEditImage(path);
}

export function bindCaptureEntrypoints() {
  $("file-btn").addEventListener("click", startFileCreate);
  $("file-btn").addEventListener("contextmenu", (e) => {
    e.preventDefault();
    startFileFromClipboard();
  });

  for (const id of ["snip-btn", "record-btn", "picker-btn", "ocr-btn"]) {
    for (const type of ["click", "contextmenu"]) {
      $(id).addEventListener(type, (e) => {
        if (!flag("captureTools")) return;
        if (type === "contextmenu") e.preventDefault();
        ensureCaptureUi().then((ui) => ui?.controls[`${id}:${type}`]?.(e)).catch(errToast);
      });
    }
  }
  listen("edit-image-request", () => requestEditImage().catch(errToast));

  // Results can come from another window or a shortcut before the toolbar has been used.
  for (const name of ["snip-captured", "color-picked", "ocr-captured", "recorder-target-picked",
    "recording-captured", "manager-open-file", "manager-open-setting", "manager-export"]) {
    listen(name, (e) => ensureCaptureUi().then((ui) => ui?.events[name](e)).catch(errToast));
  }
  // Passive notifications must not pull in the capture editor during startup.
  for (const name of ["recording-state", "recording-cancelled",
    "recording-target-switch-failed", "snip-edit-close-requested", "manager-changed"]) {
    listen(name, (e) => {
      if (captureUi && (flag("captureTools") || name === "snip-edit-close-requested")) {
        return captureUi.events[name](e);
      }
    });
  }
}
