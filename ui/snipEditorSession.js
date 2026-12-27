// Screenshot editor: open, close, export, the resize popover and the action bar.
import { numberField } from "./floatShared.js";
import { placePopover } from "./popover.js";
import { $, closeColorPop, errToast, getCurrentWindow, ResizeDirection, failToast, t, txt, withShortcut } from "./core.js";
import { clearTip, closeLightbox, closeShortcutsModal, openShortcutsModal } from "./windowChrome.js";
import { normScreenshotFormat } from "./expertConfig.js";
import { recordToolUsage } from "./management.js";
import { insertWinButtons, wireWinButtons } from "./winButtons.js";
import { confirmDialog } from "./dialog.js";
import { blobToDataUrl, canvasToPngBlob } from "./snipImage.js";

export function initSnipSession(ctx) {
  const { SE, SNIP_EDIT_DEFAULT_TOOL, snipEdit, snipEditBaseCv, snipEditLiveCv, snipEditReleaseMarkerLayer, snipEditWrap, snipOriginalToggle, snipWheelOn, snipZoomStepFactor } = ctx;
  // ---- open / cancel / apply / export ----
  // onClose(editedPng, { writeFile }): the editor closed (Close, Esc, X); called at once, with a
  // Promise of the image: a PNG Blob once encoded, null = nothing was edited (or the encode
  // failed, already toasted). It never rejects. actions: { save, saveAs, keep, beforeKeep, retry }, the first three called with the current
  // edited image (a PNG Blob);
  // `retry` is absent for an opened file, which hides "New screenshot".
  // mode "ocr" is the crop view that comes before text recognition on an image file: only the
  // crop frame (forced active, whole image) and the hand, no save or keep buttons, and the
  // main button runs actions.ocr on the chosen area and closes. Nothing is stored or lost.
  // Counts the opens: images decode asynchronously, so a slow one finishing after a newer open
  // must not take the editor over from it.
  let snipEditOpenSeq = 0;
  // Hides what the crop view for text recognition does not use and swaps its title, apply label
  // and hint; every other open restores them all.
  function snipEditApplyMode() {
    const ocr = SE.mode === "ocr";
    for (const id of ["snip-edit-saveas", "snip-edit-keep"]) $(id).classList.toggle("hidden", ocr);
    snipEdit.querySelector(".snip-edit-view").classList.toggle("hidden", ocr); // resize and original
    $("snip-edit-retry").classList.toggle("hidden", ocr || !SE.actions.retry);
    const title = $("snip-edit-title");
    title.dataset.i18n = ocr ? "ocrCropTitle" : "snipEditTitle";
    title.textContent = t(title.dataset.i18n);
    const apply = $("snip-edit-apply");
    apply.dataset.i18n = ocr ? "ocrRecognize" : "snipEditCopyClose";
    apply.textContent = t(apply.dataset.i18n);
    // The close tooltip promises to keep a result, which is not what this button does here.
    if (ocr) {
      apply.removeAttribute("data-i18n-title");
      apply.removeAttribute("data-shortcut");
      clearTip(apply);
    } else {
      apply.dataset.i18nTitle = "snipEditCloseTip";
      apply.dataset.shortcut = "snipCancel";
      withShortcut(apply, "snipCancel");
    }
  }
  function snipEditOpen(dataUrl, { onClose, onCancel, actions, autoSaves, mode }) {
    const img = new Image();
    const seq = ++snipEditOpenSeq;
    // A capture that fails to decode (truncated data URL, broken picked file) takes the same
    // path as a user cancel, so nothing is left half-open.
    img.onerror = () => {
      if (seq !== snipEditOpenSeq) return;
      failToast(t("snipEditOpenFailed"));
      onCancel?.();
    };
    img.onload = () => {
      if (seq !== snipEditOpenSeq) return;
      snipEditDropCloseRun();
      ctx.snipEditCancelTextInput(); // an open text box belongs to the picture that leaves
      // Nothing that was up before this picture may cover it.
      closeLightbox();
      closeShortcutsModal();
      ctx.snipEditNoteDialogsBehind();
      SE.mode = mode === "ocr" ? "ocr" : "";
      if (SE.mode !== "ocr") recordToolUsage("screenshot_editor");
      ctx.snipEditCancelLiveCopy();
      ctx.snipLiveCopyFailed = false;
      SE.img = img;
      SE.w = img.naturalWidth;
      SE.h = img.naturalHeight;
      SE.ops = [];
      SE.redo = [];
      SE.floor = 0;
      SE.rev = 0;
      SE.savedRev = 0;
      SE.clipEdited = false; // the clipboard holds an annotated live copy
      SE.autoSaves = autoSaves || null;
      SE.perTool = {};
      SE.tool = SE.mode === "ocr" ? "crop" : SNIP_EDIT_DEFAULT_TOOL();
      SE.cropRect = null;
      SE.selOp = null;
      SE.lastNudged = null;
      SE.cropHintDismissed = false;
      ctx.snipEditUpdateNudgeHint();
      SE.eyedropArm = null;
      snipOriginalToggle.reset();
      SE.drag = null;
      ctx.snipEditHideMeasure(); // a new capture can replace a session in mid-drag
      ctx.closeSnipEditContext();
      SE.onClose = onClose;
      SE.onCancel = onCancel;
      SE.actions = actions || {};
      snipEditApplyMode();
      SE.active = true;
      snipEditWrap.style.cursor = ""; // clear a cursor left inline by the previous session

      snipEditBaseCv.width = SE.w;
      snipEditBaseCv.height = SE.h;
      snipEditLiveCv.width = SE.w;
      snipEditLiveCv.height = SE.h;
      SE.rawCanvas = document.createElement("canvas");
      SE.rawCanvas.width = SE.w;
      SE.rawCanvas.height = SE.h;
      SE.rawCanvas.getContext("2d").drawImage(img, 0, 0);

      ctx.snipEditBuildToolButtons();
      ctx.snipEditRenderToolButtons();
      ctx.snipEditRenderContext();
      ctx.snipEditRedrawBase();
      ctx.snipEditSyncCropFromOps(); // a default tool of crop starts with the full-image box
      ctx.snipEditUpdateUndoRedoButtons();
      snipEdit.classList.remove("hidden");
      // The window behind the editor may still hold the focus (its prompt box): that field would
      // take every key typed over the editor.
      ctx.snipEditHandKeysBack();
      snipSyncWinButtons();
      ctx.snipEditFit();
      snipEditWrap.scrollLeft = 0;
      snipEditWrap.scrollTop = 0;
    };
    img.src = dataUrl;
  }
  function snipEditClose() {
    SE.active = false;
    ctx.snipEditCancelLiveCopy();
    ctx.snipLiveCopyFailed = false;
    snipEdit.classList.add("hidden");
    SE.drag = null;
    ctx.snipEditHideMeasure();
    SE.panState = null;
    SE.spaceDown = false;
    SE.eyedropArm = null;
    snipOriginalToggle.reset();
    snipEditWrap.classList.remove("panning");
    snipEditWrap.style.cursor = "";
    ctx.snipEditCancelTextInput();
    ctx.closeSnipCtxPop();
    ctx.closeSnipEditContext();
    closeSnipScalePop(); // its Apply would scale a canvas that is gone
    closeSnipSavePop();
    ctx.closeSnipColorPop();
    closeColorPop(); // the custom picker opened from a swatch outlives the editor otherwise
    // Nothing of the session stays alive behind the hidden editor.
    SE.img = null;
    SE.rawCanvas = null;
    SE.ops = [];
    SE.redo = [];
    SE.floor = 0;
    // The three full-size canvases give their pixels back too; the next open resizes them.
    snipEditBaseCv.width = 0;
    snipEditBaseCv.height = 0;
    snipEditLiveCv.width = 0;
    snipEditLiveCv.height = 0;
    snipEditReleaseMarkerLayer();
    SE.autoSaves = null;
    ctx.snipEditSyncDirty();
  }
  function snipEditCancel() {
    const cb = SE.onCancel;
    snipEditClose();
    cb?.();
  }
  // Applies the crop (if any) only now; everything else stays undoable until export. The output
  // is never larger than the source (no upscaling) and is fixed in one synchronous pass.
  // `commitCrop` is false for the live clipboard copy, which only mirrors what is committed and
  // must not turn a box the user is still adjusting into an edit.
  function snipEditExportCanvas(commitCrop) {
    // A drawn crop rectangle reaches SE.ops only via Enter; export must not depend on that hidden
    // step or it would export uncropped or stale. Only while the crop tool is active (the same
    // guard as the Enter handler): SE.cropRect is kept in sync with SE.ops only then (see
    // snipEditSetTool), so a crop undone while parked on another tool is not resurrected.
    if (commitCrop && SE.tool === "crop") ctx.snipEditCropCommit();
    snipOriginalToggle.reset();
    const crop = SE.ops.find((o) => o.tool === "crop");
    let sx = 0, sy = 0, sw = SE.w, sh = SE.h;
    if (crop) {
      sx = ctx.snipEditClamp(Math.round(crop.rect.x), 0, SE.w - 1);
      sy = ctx.snipEditClamp(Math.round(crop.rect.y), 0, SE.h - 1);
      // The far edge is rounded on its own: rounding the size would move it by a pixel.
      sw = ctx.snipEditClamp(Math.round(crop.rect.x + crop.rect.w) - sx, 1, SE.w - sx);
      sh = ctx.snipEditClamp(Math.round(crop.rect.y + crop.rect.h) - sy, 1, SE.h - sy);
    }
    // The whole image: the base canvas itself is the export. Both encoders take their snapshot of
    // it when called, so it needs no copy of its own (a copy of a 4K image costs several ms of the
    // main thread).
    if (!crop && sw === SE.w && sh === SE.h) return snipEditBaseCv;
    const out = document.createElement("canvas");
    out.width = sw;
    out.height = sh;
    // The base canvas carries the crop dimming outside the rect; with a fractional rect the
    // rounded edge pixels would pick up a dim line, so draw it bare.
    if (crop) ctx.snipEditRedrawBase(true);
    out.getContext("2d").drawImage(snipEditBaseCv, sx, sy, sw, sh, 0, 0, sw, sh);
    if (crop) ctx.snipEditRedrawBase();
    return out;
  }
  // Always lossless png regardless of screenshotFormat: the target format is applied once in
  // Rust at the real save step (save_screenshot_now/_as re-encode from these bytes), so an
  // edited screenshot takes no lossy detour. Only taking the snapshot of the image is synchronous
  // (it commits a pending crop and fixes the image as of this moment); the encode runs off the
  // main thread (in a worker), so a large export does not stall the window or a stroke that starts
  // right after.
  function snipEditExportBlob(commitCrop = true) {
    return canvasToPngBlob(snipEditExportCanvas(commitCrop));
  }
  // Close (button, X, Esc, Enter): nothing is thrown away. The edited image goes to onClose, or null
  // when nothing was edited (the clean image when a live copy of since undone edits sits on the
  // clipboard), and `after` (keep, with the image either way) runs once the editor is
  // gone. The editor closes at once; the image was fixed before that and is encoded meanwhile.
  // `done` ({ blob, rev }) is an export the caller made a moment ago: it is used again while the
  // image has not changed since, instead of encoding the same picture a second time.
  async function snipEditApply(after, { writeFile = true, done: ready = null } = {}) {
    ctx.snipEditFinishTextIfOpen();
    if (SE.tool === "crop") ctx.snipEditCropCommit();
    const edited = SE.ops.length > 0;
    const recopy = !edited && SE.clipEdited;
    const encoding = ready && ready.rev === SE.rev ? ready.blob : edited || recopy || after ? snipEditExportBlob() : null;
    const cb = SE.onClose;
    snipEditClose();
    // A failed encode is told once here and reaches the opener as "nothing edited".
    const encoded = Promise.resolve(encoding).then((blob) => ({ blob }), (err) => { errToast(err); return null; });
    const bytes = encoded.then((r) => (r && (edited || recopy) ? r.blob : null));
    // The opener is called now, with the bytes still to come, so it can note which capture this
    // close belongs to before a newer one lands during the encode. writeFile false tells the
    // opener not to write the folder file on this close.
    const done = Promise.resolve(cb?.(bytes, { writeFile: writeFile && edited, edited }));
    const res = await encoded;
    if (!res) return done;
    after?.(res.blob);
    return done;
  }
  // A bar action that hands the current edited image to the opener without closing the editor.
  function snipEditAction(name, ...extra) {
    const fn = SE.actions?.[name];
    if (!fn) return;
    ctx.snipEditFinishTextIfOpen();
    return snipEditExportBlob().then((blob) => fn(blob, ...extra), (err) => { errToast(err); });
  }
  // Closes the editor; with edits that are not in a file it asks Save / Don't save / Cancel first
  // (also when the close would save by itself). Resolves true when the editor closed, false when
  // it stays open. `replacing`: a new capture takes the editor over, so nothing goes to the
  // clipboard.
  // A second request while one is running (a capture or a quit during the question or the save)
  // waits for that one instead of asking again. A capture joining a user-started close turns it
  // into a replacing one: the old edited image must not reach the clipboard after the new shot.
  let snipCloseRun = null;
  let snipCloseReplacing = false;
  // A new session starts clean: a run left over from the one before must not keep answering for it.
  function snipEditDropCloseRun() { snipCloseRun = null; snipCloseReplacing = false; }
  function snipEditRequestClose(opts) {
    if (snipCloseRun) {
      if (opts?.replacing) snipCloseReplacing = true;
      return snipCloseRun;
    }
    snipCloseReplacing = !!opts?.replacing;
    // Only the run that is still current may clear the state when it ends.
    // A failed encode or save is told and keeps the editor open.
    const run = snipEditRequestCloseRun(opts).catch((err) => { errToast(err); return false; }).finally(() => {
      if (snipCloseRun === run) { snipCloseRun = null; snipCloseReplacing = false; }
    });
    snipCloseRun = run;
    return run;
  }
  async function snipEditRequestCloseRun() {
    // The crop view for text recognition has nothing to save: X, Esc, a new capture or a quit
    // simply drop it.
    if (SE.mode === "ocr") { snipEditCancel(); return true; }
    ctx.snipEditFinishTextIfOpen();
    const leave = (opts) => {
      if (snipCloseReplacing) { snipEditCancel(); return Promise.resolve(); }
      return snipEditApply(undefined, opts);
    };
    if (!ctx.snipEditDirty()) { await leave(); return true; }
    const autoSave = !!SE.autoSaves?.();
    const answer = await confirmDialog({
      title: t("snipCloseAskTitle"),
      message: t("snipCloseAskMsg"),
      confirmLabel: t("snipCloseAskSave"),
      altLabel: t("snipCloseAskDiscard"),
      cancelLabel: t("cancel"),
      danger: false,
    });
    if (answer === false) return false;
    if (answer === "alt") { await leave({ writeFile: false }); return true; }
    // The dialog has just closed; the export gets a task of its own after the window has repainted.
    await new Promise((r) => setTimeout(r, 0));
    if (autoSave) {
      // Exporting commits a pending crop box, which counts as a change: read the revision after it.
      const encoding = snipEditExportBlob();
      const rev = SE.rev;
      const blob = await encoding;
      const ok = await SE.actions.saveToFolder?.(blob);
      if (!ok || snipEditChangedSince(rev)) return false;
      SE.savedRev = rev;
      ctx.snipEditSyncDirty();
      await leave({ writeFile: false, done: { blob, rev } });
      return true;
    }
    const encoding = snipEditExportBlob();
    const rev = SE.rev;
    const path = await SE.actions.saveAs?.(await encoding, snipEditDefaultFormat());
    if (!path || snipEditChangedSince(rev)) return false;
    await leave({ writeFile: false });
    return true;
  }
  // The editor stays usable while a save runs, and work done meanwhile is not in the written
  // file: the editor then stays open, with that file counted as the last save.
  function snipEditChangedSince(rev) {
    ctx.snipEditFinishTextIfOpen();
    if (SE.tool === "crop") ctx.snipEditCropCommit();
    if (SE.rev === rev && !SE.drag) return false;
    SE.savedRev = rev;
    ctx.snipEditSyncDirty();
    return true;
  }
  $("snip-edit-close").addEventListener("click", () => snipEditRequestClose());
  // The bar is the window's only title bar while the editor is open, so it carries
  // the minimize and maximize buttons too; they act on the main window.
  const snipWinButtons = insertWinButtons($("snip-edit-close"), "snip-edit");
  const snipSyncWinButtons = wireWinButtons({ win: getCurrentWindow(), ...snipWinButtons, translate: t });
  $("snip-edit-shortcuts").addEventListener("click", () => openShortcutsModal("snipEditor"));
  $("shortcuts-modal-close").addEventListener("click", closeShortcutsModal);
  $("shortcuts-modal").addEventListener("pointerdown", (e) => { if (e.target === $("shortcuts-modal")) closeShortcutsModal(); });
  $("snip-edit-apply").addEventListener("click", () => {
    if (SE.mode !== "ocr") { snipEditRequestClose(); return; }
    // The export commits the frame (the whole image when it was left alone) before the editor goes.
    snipEditAction("ocr");
    snipEditCancel();
  });
  $("snip-edit-keep").addEventListener("click", () => {
    const { keep, beforeKeep = (go) => go() } = SE.actions || {};
    const img = SE.img;
    beforeKeep(() => {
      if (SE.img !== img) return; // another capture took the editor over during the question
      // The prompt image is stored as a data URL, so only this consumer converts.
      snipEditApply((blob) => blobToDataUrl(blob).then((url) => keep?.(url)).catch((err) => errToast(err)));
    });
  });
  $("snip-edit-retry").addEventListener("click", () => SE.actions?.retry?.());
  $("snip-edit-undo").addEventListener("click", ctx.snipEditUndo);
  $("snip-edit-redo").addEventListener("click", ctx.snipEditRedo);
  $("snip-edit-zoom-in").addEventListener("click", () => ctx.snipEditZoomBy(snipZoomStepFactor));
  $("snip-edit-zoom-out").addEventListener("click", () => ctx.snipEditZoomBy(1 / snipZoomStepFactor));
  $("snip-edit-fit").addEventListener("click", ctx.snipEditFit);
  $("snip-edit-original").addEventListener("pointerdown", () => snipOriginalToggle.press());
  document.addEventListener("pointerup", () => snipOriginalToggle.release());
  document.addEventListener("pointercancel", () => snipOriginalToggle.release());

  // ---- resize (scale the image itself, not the view: see snipEditApplyScale) ----
  const snipScalePop = document.createElement("div");
  snipScalePop.className = "snip-scale-pop pop-motion hidden"; // moves from the first opening on
  document.body.appendChild(snipScalePop);
  function closeSnipScalePop() { snipScalePop.classList.add("hidden"); }
  function snipScalePopIsOpen() { return !snipScalePop.classList.contains("hidden"); }
  function openSnipScalePop(anchor) {
    const origW = SE.w, origH = SE.h;
    let lockAspect = true;
    // Each field stops at 20000 on its own; with the aspect kept, both sides have to stop together.
    const maxScale = Math.min(20000 / origW, 20000 / origH);
    const maxSide = (orig) => (lockAspect ? Math.max(1, Math.floor(orig * maxScale + 1e-6)) : 20000);
    const maxPercent = Math.min(1000, Math.floor(maxScale * 100 + 1e-6));
    snipScalePop.innerHTML = "";

    const size = document.createElement("div");
    size.className = "snip-scale-current";
    size.textContent = t("snipScaleCurrentSize").replace("{w}", () => origW).replace("{h}", () => origH);
    snipScalePop.appendChild(size);

    // Registered ahead of numberField's own listener: an emptied field goes back to the original
    // value instead of being clamped to the minimum.
    const fieldInput = (fallback) => {
      const el = document.createElement("input");
      el.addEventListener("change", () => { if (el.value === "") el.value = String(fallback); });
      return el;
    };

    const widthField = numberField({
      input: fieldInput(origW),
      wheelEnabled: snipWheelOn(),
      value: origW, min: 1, max: 20000, step: 1,
      decreaseLabel: t("numFieldDecrease"), increaseLabel: t("numFieldIncrease"),
      decreaseAriaKey: "numFieldDecrease", increaseAriaKey: "numFieldIncrease",
      onChange: (typed) => {
        const w = Math.min(typed, maxSide(origW));
        if (w !== typed) widthField.setValue(w);
        if (lockAspect) heightField.setValue(Math.max(1, Math.round((origH * w) / origW)));
        percentField.setValue(Math.round((w / origW) * 100));
      },
    });
    const heightField = numberField({
      input: fieldInput(origH),
      wheelEnabled: snipWheelOn(),
      value: origH, min: 1, max: 20000, step: 1,
      decreaseLabel: t("numFieldDecrease"), increaseLabel: t("numFieldIncrease"),
      decreaseAriaKey: "numFieldDecrease", increaseAriaKey: "numFieldIncrease",
      onChange: (typed) => {
        const h = Math.min(typed, maxSide(origH));
        if (h !== typed) heightField.setValue(h);
        if (lockAspect) widthField.setValue(Math.max(1, Math.round((origW * h) / origH)));
        percentField.setValue(Math.round((h / origH) * 100));
      },
    });
    // Presets and the percent field set both dimensions from the original size, whatever the
    // lock-aspect toggle says (a percentage keeps the aspect by nature).
    const setByPercent = (wanted) => {
      const p = Math.min(wanted, maxPercent);
      percentField.setValue(p);
      widthField.setValue(Math.max(1, Math.round((origW * p) / 100)));
      heightField.setValue(Math.max(1, Math.round((origH * p) / 100)));
    };
    const percentField = numberField({
      input: fieldInput(100),
      wheelEnabled: snipWheelOn(),
      value: 100, min: 1, max: maxPercent, step: 5,
      decreaseLabel: t("numFieldDecrease"), increaseLabel: t("numFieldIncrease"),
      decreaseAriaKey: "numFieldDecrease", increaseAriaKey: "numFieldIncrease",
      onChange: (p) => {
        widthField.setValue(Math.max(1, Math.round((origW * p) / 100)));
        heightField.setValue(Math.max(1, Math.round((origH * p) / 100)));
      },
    });

    const wRow = document.createElement("label");
    wRow.className = "snip-scale-row";
    wRow.textContent = t("snipScaleWidth");
    wRow.appendChild(widthField);
    const hRow = document.createElement("label");
    hRow.className = "snip-scale-row";
    hRow.textContent = t("snipScaleHeight");
    hRow.appendChild(heightField);
    const pRow = document.createElement("label");
    pRow.className = "snip-scale-row";
    pRow.textContent = t("snipScalePercent");
    pRow.appendChild(percentField);
    snipScalePop.append(wRow, hRow, pRow);

    const lockRow = document.createElement("label");
    lockRow.className = "snip-scale-lock";
    const lockBox = document.createElement("input");
    lockBox.type = "checkbox";
    lockBox.checked = true;
    lockBox.addEventListener("change", () => { lockAspect = lockBox.checked; });
    lockRow.append(lockBox, document.createTextNode(t("snipScaleLockAspect")));
    snipScalePop.appendChild(lockRow);

    const presets = document.createElement("div");
    presets.className = "snip-scale-presets";
    [25, 50, 200].forEach((p) => {
      const b = document.createElement("button");
      b.type = "button";
      b.textContent = `${p}%`;
      b.addEventListener("click", () => setByPercent(p));
      presets.appendChild(b);
    });
    const fitBtn = document.createElement("button");
    fitBtn.type = "button";
    fitBtn.textContent = t("snipScalePresetFit1920");
    fitBtn.addEventListener("click", () => {
      const w = Math.min(1920, Math.max(1, Math.floor(origW * maxScale + 1e-6)));
      widthField.setValue(w);
      heightField.setValue(Math.max(1, Math.round((origH * w) / origW)));
      percentField.setValue(Math.round((w / origW) * 100));
    });
    presets.appendChild(fitBtn);
    snipScalePop.appendChild(presets);

    const actions = document.createElement("div");
    actions.className = "snip-scale-actions";
    const cancelBtn = document.createElement("button");
    cancelBtn.type = "button";
    cancelBtn.className = "ghost-btn";
    cancelBtn.textContent = t("cancel");
    cancelBtn.addEventListener("click", closeSnipScalePop);
    const applyBtn = document.createElement("button");
    applyBtn.type = "button";
    applyBtn.className = "primary-btn";
    applyBtn.textContent = t("apply");
    applyBtn.addEventListener("click", () => {
      const w = Number(widthField.querySelector("input").value);
      const h = Number(heightField.querySelector("input").value);
      if (ctx.snipEditApplyScale(w, h)) closeSnipScalePop();
    });
    actions.append(cancelBtn, applyBtn);
    snipScalePop.appendChild(actions);

    snipScalePop.classList.remove("hidden");
    placePopover(snipScalePop, anchor.getBoundingClientRect(), 6);
  }
  $("snip-edit-scale").addEventListener("click", (e) => {
    if (snipScalePopIsOpen()) { closeSnipScalePop(); return; }
    openSnipScalePop(e.currentTarget);
  });
  document.addEventListener("pointerdown", (e) => {
    if (!snipScalePopIsOpen()) return;
    if (snipScalePop.contains(e.target) || e.target.closest("#snip-edit-scale")) return;
    closeSnipScalePop();
  });
  // Save as opens a small menu of formats; the one from the settings is marked and takes the
  // focus. Picking a format saves the image in it.
  const snipSavePop = document.createElement("div");
  snipSavePop.className = "ctx snip-save-pop hidden";
  snipSavePop.setAttribute("role", "menu");
  document.body.appendChild(snipSavePop);
  const snipSaveBtn = $("snip-edit-saveas");
  function snipEditDefaultFormat() { return normScreenshotFormat(txt("screenshotFormat")); }
  function snipSavePopIsOpen() { return !snipSavePop.classList.contains("hidden"); }
  function closeSnipSavePop() {
    if (!snipSavePopIsOpen()) return;
    snipSavePop.classList.add("hidden");
    snipSaveBtn.setAttribute("aria-expanded", "false");
  }
  async function snipEditSaveAs(format) {
    ctx.snipEditFinishTextIfOpen();
    if (SE.tool === "crop") ctx.snipEditCropCommit(); // a pending crop box counts as a change before the save
    const rev = SE.rev;
    const session = snipEditOpenSeq;
    const path = await snipEditAction("saveAs", format);
    // A new capture may have taken the editor over while the file dialog was open.
    if (path && SE.active && session === snipEditOpenSeq) { SE.savedRev = rev; ctx.snipEditSyncDirty(); }
  }
  function openSnipSavePop() {
    snipSavePop.innerHTML = "";
    const current = snipEditDefaultFormat();
    for (const [format, key] of [["png", "optScreenshotFormatPng"], ["jpeg", "optScreenshotFormatJpeg"], ["webp", "optScreenshotFormatWebp"], ["bmp", "optScreenshotFormatBmp"]]) {
      const item = document.createElement("button");
      item.type = "button";
      item.setAttribute("role", "menuitem");
      item.dataset.format = format;
      item.textContent = t(key);
      if (format === current) { item.classList.add("current"); item.setAttribute("aria-current", "true"); }
      item.addEventListener("click", () => { closeSnipSavePop(); snipEditSaveAs(format); });
      snipSavePop.appendChild(item);
    }
    placePopover(snipSavePop, snipSaveBtn.getBoundingClientRect(), 6);
    snipSaveBtn.setAttribute("aria-expanded", "true");
    (snipSavePop.querySelector("button.current") || snipSavePop.querySelector("button"))?.focus();
  }
  snipSaveBtn.addEventListener("click", () => {
    if (snipSavePopIsOpen()) { closeSnipSavePop(); return; }
    openSnipSavePop();
  });
  snipSavePop.addEventListener("keydown", (e) => {
    if (e.key !== "ArrowDown" && e.key !== "ArrowUp") return;
    e.preventDefault();
    const items = [...snipSavePop.querySelectorAll("button")];
    const at = items.indexOf(document.activeElement);
    const next = e.key === "ArrowDown" ? (at + 1) % items.length : (at - 1 + items.length) % items.length;
    items[next].focus();
  });
  document.addEventListener("pointerdown", (e) => {
    if (!snipSavePopIsOpen()) return;
    if (snipSavePop.contains(e.target) || snipSaveBtn.contains(e.target)) return;
    closeSnipSavePop();
  });
  // South-east resize handle. Moving the window needs no JS (data-tauri-drag-region), but
  // resizing has no HTML-attribute equivalent, so this calls the window API directly.
  $("snip-edit-resize-grip").addEventListener("pointerdown", (e) => {
    if (e.button !== 0) return;
    e.preventDefault();
    getCurrentWindow().startResizeDragging(ResizeDirection.SouthEast).catch(() => {});
  });
  // What a new capture has to know before it takes the editor over: whether a session is
  // open and whether it holds edits that would be lost (any operation drawn so far).
  function snipEditState() {
    return { active: SE.active, dirty: ctx.snipEditDirty() };
  }
  // Read by the smoke test: what the session still keeps alive, counting the resizes whose
  // earlier image is still held (also inside the history a resize carries) and the redo list.
  window.__snipEditHeld = () => {
    const seen = new Set();
    const heldResizes = (list) => {
      let n = 0;
      for (const o of list) {
        if (o.tool !== "scale" || seen.has(o)) continue;
        seen.add(o);
        if (o.prevImg) n++;
        n += heldResizes(o.prevOps || []);
      }
      return n;
    };
    return { resizes: heldResizes([...SE.ops, ...SE.redo]), ops: SE.ops.length, redo: SE.redo.length, img: !!SE.img, raw: !!SE.rawCanvas };
  };
  Object.assign(ctx, {
    snipScalePop, closeSnipScalePop, snipSavePop, closeSnipSavePop, snipSavePopIsOpen, snipEditCancel, snipEditExportBlob, snipEditOpen, snipEditRequestClose,
    snipEditState, snipScalePopIsOpen,
  });
}
