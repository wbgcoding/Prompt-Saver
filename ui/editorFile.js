// Editor attachments: image and file controls, previews and the native dialog guard.
import { $, convertFileSrc, flag, ICON_FILE, ICON_PDF, invoke, modal, modalState, optFlag, PDF_EXT, t } from "./core.js";
import { ATTACH_PREVIEW_KB } from "./expertConfig.js";
import { EXPERT_DROPDOWNS } from "./expertMenuRegistry.js";
import { promptHotkeysOn, showHotkeyError } from "./hotkeys.js";
import { IMAGE_EXT, mediaKind } from "./media.js";
import { modalSession } from "./editorKernel.js";
import { openModal } from "./editorSession.js";
import { updateLenCounter, syncMdUi, syncVarsUi, scheduleFitText } from "./editorMd.js";
import { rotationUiOn, renderRotateUi } from "./editorRotate.js";

// Keep all image/file modal controls consistent with modalState.
// `opening`: the editor was just filled for a prompt, so its collapsible sections start closed.
// Every later call leaves them the way the user has them.
export function syncModalImageUi(mode, opening = false) {
  const { image, showImage, copyImage, filePath, iconPath } = modalState;
  const kind = filePath ? mediaKind(filePath) : "";
  const iconKind = !image && iconPath ? mediaKind(iconPath) : "";
  // Any media file previews straight from its path (image/gif/video): so an
  // image still shows even when the backend preview re-encode returned nothing.
  const fileMedia = !image && !iconKind && !!kind;
  const hasPreview = !!image || !!iconKind || fileMedia;
  // Image and file prompts have no text field: the name doubles as the copy text.
  // Plain text prompts expose it on create (review before saving) and edit.
  const textVisible = (mode === "edit" || mode === "create") && !copyImage && !filePath;
  // Full-height dialog only when editing a text prompt (max textarea space).
  modal.root.classList.toggle("tall", textVisible);
  // Only a text prompt, and only while the feature is on, ever offers rotation.
  modal.rotateToggleRow.classList.toggle("hidden", !textVisible || !flag("rotatingPrompts"));
  renderRotateUi();
  // rotationUiOn(), not rotationActive(): with the feature off but the prompt still holding
  // stored entries, the plain textarea (entry 0, editable) must show, or the editor is stuck on
  // a list with no way back (its toggle row is hidden too).
  const rotating = textVisible && rotationUiOn();
  modal.text.classList.toggle("hidden", !textVisible || rotating);
  modal.voiceRow.classList.toggle("hidden", !textVisible || rotating);
  $("modal-text-label").classList.toggle("hidden", !textVisible || rotating);
  syncVarsUi(textVisible, rotating); // placeholder bar, or the link that reveals it
  syncMdUi(textVisible, rotating); // preview toolbar + rendered pane
  updateLenCounter();
  // Tags/hotkey/history share one "Advanced options" collapsible, which always reopens
  // collapsed. The hotkey row exists for every prompt kind (a hotkey copies whatever the prompt
  // holds). Version history is offered for every existing prompt kind: a snapshot also captures
  // name-only changes on an image/file/colour prompt. The outer section never hides.
  modal.hotkey.classList.toggle("hidden", !promptHotkeysOn());
  showHotkeyError("");
  const histOn = mode === "edit" && flag("promptHistory");
  $("modal-history").classList.toggle("hidden", !histOn);
  // Font and tile text size always live in here, so the head never hides.
  modal.advanced.classList.remove("hidden");
  if (opening) {
    if (histOn) $("modal-history-body").innerHTML = "";
    modal.advancedBody.classList.add("hidden");
    modal.advancedHead.setAttribute("aria-expanded", "false");
    modal.advanced.classList.remove("open");
    modal.root.classList.remove("history-open");
    // The variable helper is a reference, so it reopens collapsed too.
    modal.varsBody.classList.add("hidden");
    modal.varsHead.setAttribute("aria-expanded", "false");
    modal.textBar.classList.remove("open");
  }
  modal.name.placeholder = filePath
    ? t(kind === "video" ? "videoNamePh" : kind ? "imageNamePh" : "fileNamePh")
    : copyImage ? t("imageNamePh") : t("namePh");
  modal.imgWrap.classList.toggle("hidden", !hasPreview);
  modal.addIcon.classList.toggle("hidden", hasPreview);
  // "Replace media" always available next to "Remove media"; only the image
  // of a clipboard-image prompt cannot be removed (it IS the prompt).
  modal.removeImg.classList.toggle("hidden", copyImage);
  if (hasPreview) {
    const previewPath = iconKind ? iconPath : filePath;
    const isVideo = !image && mediaKind(previewPath) === "video";
    modal.img.classList.toggle("hidden", isVideo);
    modal.video.classList.toggle("hidden", !isVideo);
    if (isVideo) {
      modal.video.src = convertFileSrc(previewPath);
      modal.video.load();
      modal.video.play().catch(() => {}); // show a frame even if autoplay is held
    } else {
      // Prefer the re-encoded preview; fall back to the raw file, and if even
      // that fails to decode, ask the backend for a data URL once.
      const session = modalSession;
      modal.img.onerror = () => {
        modal.img.onerror = null;
        loadFilePreview(previewPath, modalState?.pdfPage || 0).then((d) => {
          if (d && session === modalSession) modal.img.src = d;
        });
      };
      modal.img.src = image || convertFileSrc(previewPath);
      modal.video.pause();
      modal.video.removeAttribute("src");
      modal.video.load();
    }
    modal.showImage.classList.toggle("active", showImage);
    modal.showText.classList.toggle("active", !showImage);
  } else {
    modal.video.pause();
    modal.video.removeAttribute("src");
    modal.video.load();
  }
  modal.fileWrap.classList.toggle("hidden", !filePath);
  const fileHint = $("modal-file-hint");
  fileHint.classList.toggle("hidden", !filePath);
  fileHint.textContent = t(optFlag("storeFiles") ? "fileHintStored" : "fileHint");
  // The two only actually need telling apart when both a stored preview and a
  // real attachment exist side by side: otherwise there is nothing to confuse.
  const previewAttachHint = $("modal-preview-attach-hint");
  previewAttachHint.classList.toggle("hidden", !(hasPreview && filePath));
  const fileIconEl = $("modal-file-icon");
  fileIconEl.title = t("previewAttachHint");
  if (filePath) {
    const isPdf = PDF_EXT.test(filePath);
    $("modal-file-icon").innerHTML = isPdf ? ICON_PDF : ICON_FILE;
    modal.fileName.textContent = filePath.split(/[\\/]/).pop();
    modal.fileName.title = filePath;
    // Shown 1-based (page 1, 2, ...): pdfPage itself stays the 0-based index
    // pdf_preview expects, so the two never need converting anywhere else.
    modal.pdfPage.classList.toggle("hidden", !isPdf);
    if (isPdf) modal.pdfPage.value = String((modalState?.pdfPage || 0) + 1);
  } else {
    modal.pdfPage.classList.add("hidden");
  }
  renderAttachTextPreview(filePath);
  scheduleFitText();
}

// One native dialog at a time: ignore further requests until it is closed
// (the dialog is also window-modal on the backend side).
export let dialogBusy = false;
export async function withDialog(fn) {
  if (dialogBusy) return null;
  dialogBusy = true;
  try {
    return await fn();
  } finally {
    dialogBusy = false;
  }
}

// Page defaults to the first (0). The backend clamps against the real page
// count, so a stale number from a previously longer PDF at the same path still
// renders something instead of nothing.
export async function loadFilePreview(path, page = 0) {
  if (PDF_EXT.test(path)) {
    return (await invoke("pdf_preview", { path, page }).catch(() => "")) || "";
  }
  if (!IMAGE_EXT.test(path)) return "";
  return (await invoke("load_image_file", { path }).catch(() => "")) || "";
}

// The four text attachment kinds a plain-text preview is offered for, alongside the image/PDF
// preview. Matches TEXT_PREVIEW_EXT in images.rs; the two lists cannot share a source at build
// time, so keep them in agreement by hand.
export const TEXT_PREVIEW_EXT = /\.(txt|md|json|csv)$/i;

// Fills the attachment's plain-text preview box, or hides it. `textContent` only, never
// innerHTML: txt/md/json/csv are shown as literal text, even a .md file with Markdown syntax.
export async function renderAttachTextPreview(path) {
  const box = modal.textAttachPreview;
  if (!box) return;
  const eligible = !!path && flag("attachTextPreview") && TEXT_PREVIEW_EXT.test(path);
  box.classList.toggle("hidden", !eligible);
  if (!eligible) return;
  const session = modalSession;
  modal.textAttachContent.textContent = "";
  modal.textAttachTruncated.classList.add("hidden");
  modal.textAttachUnreadable.classList.add("hidden");
  let result;
  try {
    result = await invoke("attachment_text_preview", { path, maxKb: ATTACH_PREVIEW_KB[EXPERT_DROPDOWNS.attachPreviewSize.get()] });
  } catch (_) {
    // Not a text-preview extension after all, or the file vanished mid-read: say so, never a blank frame.
    if (session === modalSession && modalState?.filePath === path) modal.textAttachUnreadable.classList.remove("hidden");
    return;
  }
  if (session !== modalSession || modalState?.filePath !== path) return; // a later modal already took over
  if (!result || !result.readable) {
    modal.textAttachUnreadable.classList.remove("hidden");
    return;
  }
  modal.textAttachContent.textContent = result.text;
  modal.textAttachTruncated.classList.toggle("hidden", !result.truncated);
}

// Build a file-attach prompt from a path. Image, gif, video and PDF
// attachments behave like media prompts; a PDF shows its rendered first page
// but still copies the file on click.
let fileCreateSeq = 0;
export async function openFileCreate(path) {
  const kind = mediaKind(path);
  const isPdf = PDF_EXT.test(path);
  const seq = ++fileCreateSeq;
  const session = modalSession;
  const image = await loadFilePreview(path);
  // A slower preview must not open over a newer file, or over a dialog opened meanwhile.
  if (seq !== fileCreateSeq || session !== modalSession) return;
  openModal({
    mode: "file-create",
    title: t(kind === "video" ? "videoModalTitle" : kind || isPdf ? "imageModalTitle" : "fileModalTitle"),
    name: path.split(/[\\/]/).pop(),
    filePath: path,
    image,
    showImage: !!kind || (isPdf && !!image),
  });
}

// Left click: open the file dialog directly.
export async function startFileCreate() {
  await withDialog(async () => {
    const path = await invoke("pick_file_path");
    if (path) await openFileCreate(path);
  });
}

// Right click: take a file from the clipboard (not text); a copied file, or a
// copied image (screenshot) kept as a new file. With neither on the clipboard the
// file dialog opens, as on a left click. The dialog runs after the clipboard step
// has released the dialog guard, so two dialogs never nest.
export async function startFileFromClipboard() {
  const used = await withDialog(async () => {
    const session = modalSession;
    const path = await invoke("get_clipboard_file_path").catch(() => "");
    // A dialog opened while the clipboard was read must not be replaced.
    if (session !== modalSession) return true;
    if (path) { await openFileCreate(path); return true; }
    const clipImg = await invoke("get_clipboard_image").catch(() => "");
    if (session !== modalSession) return true;
    if (clipImg) {
      openModal({ mode: "image-create", title: t("imageModalTitle"), name: t("filterImage"), image: clipImg, showImage: true, copyImage: true });
      return true;
    }
    return false;
  });
  if (used === false) await startFileCreate();
}
