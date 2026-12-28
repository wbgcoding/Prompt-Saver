// Screen capture, recording, OCR and the editor hand-off.
import { $, convertFileSrc, errText, errToast, flag, hideToast, invoke, LANG, listen, openVideoEditor, optFlag, settings, settingsEl, failToast, t, toast, txt, val } from "./core.js";
import { confirmDiscardOrProceed, openFileCreate, openModal, withDialog } from "./editor.js";
import { placePopover } from "./popover.js";
import { recordToolUsage } from "./management.js";
import { confirmDialog } from "./dialog.js";
import { copyTextChecked, fmtBytes, normRecFormat, parseFfmpegError, requestFfmpegDownload } from "./floatShared.js";
import { showSettingsPage } from "./expertMenu.js";
import { EXPERT_PATHS } from "./expertMenuRegistry.js";
import { bindMediaManagerEvents, openScreenshotManager, openVideoCleanup } from "./recordingTools.js";
import { flashSettingsRow } from "./settingsSearch.js";
import { initSnipEditor } from "./snipEditor.js";
import { blobToDataUrl } from "./snipImage.js";
import { invokeImage } from "./snipImageIpc.js";
import { ocrErrToast, openOcrLangsModal } from "./dictation.js";

// ---- Colour-pick history popover (right-click on #picker-btn) ----
export const pickHistoryPop = document.createElement("div");

function closePickHistoryPop() {
  if (pickHistoryPop.classList.contains("hidden")) return;
  const hadFocus = pickHistoryPop.contains(document.activeElement);
  pickHistoryPop.classList.add("hidden");
  if (hadFocus) $("picker-btn").focus();
}

export function bindCapture() {
  const controls = {};
  const events = {};
  const onControl = (id, type, handler) => { controls[`${id}:${type}`] = handler; };
  const onCapture = (name, handler) => { events[name] = handler; };
  // The left click and the first entry of the right-click menu run the same function.
  const takeScreenshot = () => invoke("open_snip").catch((err) => errToast(err));
  onControl("snip-btn", "click", takeScreenshot);

  // Pipette: the same frozen-desktop overlay in colour-pick mode. The result is a clipboard
  // value only; no prompt is created and nothing enters the history.
  onControl("picker-btn", "click", () => {
    invoke("open_picker").catch((err) => errToast(err));
  });

  // Screen recording: the same overlay in record-target mode. The backend resolves the pick
  // into a window, monitor or region and notifies us with "recorder-target-picked"; a short
  // countdown (0 = none) then precedes the capture.
  const recordBtnActive = () => $("record-btn").classList.contains("is-recording") || $("record-btn").classList.contains("is-paused");
  let recStopping = false; // the second click of a double click must not start something new
  const startOrStopRecording = async () => {
    if (recStopping) return;
    // A glowing button stops the running recording instead of trying to start a second one.
    // recording_status confirms a session is still live first, so a stale glow (a missed event)
    // falls through to open_recorder like normal.
    if (recordBtnActive()) {
      recStopping = true;
      try {
        const status = await invoke("recording_status").catch(() => null);
        if (status) {
          // The control bar's own poll notices the session is gone and hides itself; nothing here has
          // to close it.
          try { await invoke("stop_recording"); } catch (err) { errToast(err); }
          return;
        }
        setRecordBtnState("idle");
      } finally {
        recStopping = false;
      }
    }
    if (recCountdownTimer) {
      cancelRecCountdown(); // it belongs to the target being replaced
      hideToast();
    }
    invoke("open_recorder").catch((err) => errToast(err));
  };
  onControl("record-btn", "click", startOrStopRecording);

  // A right-click on either composer button opens a small menu: edit an existing file, and on
  // the record button also the camera and the recordings manager, on the screenshot button the
  // screenshots manager. Which editor opens is
  // decided by the file's content (open_file_in_editor), not by the button.
  const openEditorPop = document.createElement("div");
  openEditorPop.className = "ctx open-editor-pop hidden";
  openEditorPop.setAttribute("role", "menu");
  openEditorPop.innerHTML =
    // Screenshot and record menus only: does what a left click on the button does.
    '<button type="button" role="menuitem" id="capture-now-item" class="hidden"></button>' +
    '<div class="ctx-sep hidden" id="capture-now-sep" role="separator"></div>' +
    '<button type="button" role="menuitem" id="open-editor-pop-item"></button>' +
    // A camera-only entry on the same popover, shown only when cameraRecord is on.
    '<button type="button" role="menuitem" id="camera-menu-item" class="hidden"></button>' +
    // Record button only: opens the media manager window on the recordings.
    '<button type="button" role="menuitem" id="manage-recordings-item" class="hidden"></button>' +
    // Screenshot button only: opens the media manager window on the screenshots.
    '<button type="button" role="menuitem" id="manage-screenshots-item" class="hidden"></button>';
  document.body.appendChild(openEditorPop);
  function closeOpenEditorPop() {
    openEditorPop.classList.add("hidden");
  }
  // path is set only when the menu is opened for a known attachment (the library's
  // right-click); left empty it lets the user pick a file.
  let openEditorPopPath = "";
  // The capture action the first entry runs while the menu is open ("shot" or "record").
  let openEditorPopCapture = "";
  function openOpenEditorPopAt(anchorEl, path, { capture = "", showCamera = false, showManage = false, showManageShots = false } = {}) {
    openEditorPopPath = path || "";
    openEditorPopCapture = capture;
    const nowItem = openEditorPop.querySelector("#capture-now-item");
    nowItem.classList.toggle("hidden", !capture);
    openEditorPop.querySelector("#capture-now-sep").classList.toggle("hidden", !capture);
    if (capture) nowItem.textContent = t(capture === "shot" ? "captureShotNow" : recordBtnActive() ? "captureRecStop" : "captureRecStart");
    openEditorPop.querySelector("#open-editor-pop-item").textContent = t("openFileInEditor");
    const camItem = openEditorPop.querySelector("#camera-menu-item");
    camItem.classList.toggle("hidden", !showCamera);
    if (showCamera) camItem.textContent = t("cameraMenuItem");
    const manageItem = openEditorPop.querySelector("#manage-recordings-item");
    manageItem.classList.toggle("hidden", !showManage);
    if (showManage) manageItem.textContent = t("manageRecordingsItem");
    const shotsItem = openEditorPop.querySelector("#manage-screenshots-item");
    shotsItem.classList.toggle("hidden", !showManageShots);
    if (showManageShots) shotsItem.textContent = t("manageScreenshotsItem");
    closeOcrMenu();
    placePopover(openEditorPop, anchorEl.getBoundingClientRect());
    focusOpenEditorPop();
  }
  // Arrow keys, Home and End walk the visible entries of a menu; the first entry has focus on open.
  function bindMenuArrows(pop) {
    const entries = () => [...pop.querySelectorAll('button[role="menuitem"]:not(.hidden):not(:disabled)')];
    pop.addEventListener("keydown", (e) => {
      if (!["ArrowDown", "ArrowUp", "Home", "End"].includes(e.key)) return;
      const items = entries();
      if (!items.length) return;
      e.preventDefault();
      const at = items.indexOf(document.activeElement);
      const next = e.key === "Home" ? 0 : e.key === "End" ? items.length - 1
        : e.key === "ArrowDown" ? (at < 0 ? 0 : (at + 1) % items.length)
        : (at < 0 ? items.length - 1 : (at - 1 + items.length) % items.length);
      items[next].focus();
    });
    return () => entries()[0]?.focus({ preventScroll: true });
  }
  const focusOpenEditorPop = bindMenuArrows(openEditorPop);
  openEditorPop.querySelector("#capture-now-item").addEventListener("click", () => {
    const kind = openEditorPopCapture;
    closeOpenEditorPop();
    if (kind === "shot") takeScreenshot();
    else if (kind === "record") startOrStopRecording();
  });
  openEditorPop.querySelector("#open-editor-pop-item").addEventListener("click", () => {
    const path = openEditorPopPath;
    closeOpenEditorPop();
    openExternalFileInEditor(path || undefined);
  });
  openEditorPop.querySelector("#camera-menu-item").addEventListener("click", () => {
    closeOpenEditorPop();
    invoke("open_camera_window").catch((e) => errToast(e));
  });
  openEditorPop.querySelector("#manage-recordings-item").addEventListener("click", () => {
    closeOpenEditorPop();
    openVideoCleanup();
  });
  openEditorPop.querySelector("#manage-screenshots-item").addEventListener("click", () => {
    closeOpenEditorPop();
    openScreenshotManager();
  });
  onControl("snip-btn", "contextmenu", (e) => {
    e.preventDefault();
    openOpenEditorPopAt($("snip-btn"), undefined, { capture: "shot", showManageShots: true });
  });
  onControl("record-btn", "contextmenu", (e) => {
    e.preventDefault();
    openOpenEditorPopAt($("record-btn"), undefined, { capture: "record", showCamera: optFlag("cameraRecord"), showManage: true });
  });
  // The answers open_file_in_editor gives for a file the editors cannot take.
  function openFileErrToast(err) {
    const msg = String(err);
    if (msg === "not-media") failToast(t("openFileNotMedia"));
    else if (msg.startsWith("too-large:")) failToast(t("openFileTooBig").replace("{mb}", () => msg.split(":")[1] || ""));
    else errToast(err);
  }
  // Shared by the composer menu and the library's "Open in editor" on an image/video
  // attachment; existingPath hands over a path the caller already knows.
  async function openExternalFileInEditor(existingPath) {
    if (!flag("captureTools")) return;
    const path = existingPath || (await invoke("pick_media_file_path", { filterLabel: t("pickFilterMedia") }).catch(() => null));
    if (!path) return;
    let res;
    try {
      try {
        res = await invoke("open_file_in_editor", { path });
      } catch (err) {
        if (String(err) !== "ffmpeg-missing") throw err;
        if (!await requestFfmpegDownload(t, errToast)) return;
        res = await invoke("open_file_in_editor", { path });
      }
    } catch (err) {
      openFileErrToast(err);
      return;
    }
    if (res.kind === "image") {
      openImageFileInEditor(res);
    } else if (res.kind === "video") {
      toast(t("openedCopyNote"));
      await openVideoEditor({ srcPath: res.copied_path, originDir: res.origin_dir })
        .then(() => recordToolUsage("video_editor"))
        .catch((e) => errToast(e));
    }
  }
  // A CLI handoff follows the same unsaved-edit check as a new capture.
  async function openRequestedEditImage(path) {
    if (snipEditState().active && !(await snipEditRequestClose({ replacing: true }))) return;
    await openExternalFileInEditor(path);
  }
  // The media manager window hands a file over to the editors, which live in this window. The
  // event is only a signal: the path is pulled from the backend, which stored the one it
  // resolved, never read from an event payload any window could emit.
  onCapture("manager-open-file", async () => {
    const path = await invoke("take_manager_open_file").catch(() => null);
    if (!path) return;
    if (snipEditState().active && !(await snipEditRequestClose({ replacing: true }))) return;
    await openExternalFileInEditor(path);
  });
  bindMediaManagerEvents({ onCapture, recordingDir: () => EXPERT_PATHS.recordingDir.get() });
  // The manager's empty state points at a setting: open the expert page and flash its row.
  onCapture("manager-open-setting", (e) => {
    const key = String(e.payload || "");
    if (!key) return;
    settingsEl.classList.remove("hidden");
    showSettingsPage("expert");
    flashSettingsRow(document.querySelector(`#settings-expert [data-setting-row="${key}"]`));
  });
  // Driven by the recording state, not the click: the backend announces every change with
  // "recording-state", and showing the window again re-syncs it in case one was missed.
  function setRecordBtnState(state) {
    const btn = $("record-btn");
    btn.classList.toggle("is-recording", state === "recording");
    btn.classList.toggle("is-paused", state === "paused");
    // Idle keeps its own data-i18n-title tooltip (with the right-click hint) and the plain name
    // as accessible name; while recording, a click stops it, so the tooltip says that.
    const idle = state === "idle";
    btn.title = idle ? t(btn.dataset.i18nTitle) : t("recBtnStopTip");
    btn.setAttribute("aria-label", idle ? t(btn.dataset.i18nAria) : t("recBtnStopTip"));
  }
  async function syncRecordBtnFromStatus() {
    // Skipped while the window is hidden (minimized to tray): the button is not visible, and
    // showing the window re-applies the real state.
    if (document.hidden) return;
    const status = await invoke("recording_status").catch(() => null);
    setRecordBtnState(!status ? "idle" : status.paused ? "paused" : "recording");
  }
  onCapture("recording-state", (e) => setRecordBtnState(e.payload));
  // Catches up when the window is shown again.
  document.addEventListener("visibilitychange", () => {
    if (flag("captureTools") && !document.hidden) syncRecordBtnFromStatus();
  });
  onCapture("recording-cancelled", () => setRecordBtnState("idle"));
  let recCountdownTimer = 0;
  function cancelRecCountdown() {
    clearTimeout(recCountdownTimer);
    recCountdownTimer = 0;
  }
  // Escape stops a running start countdown (the toast's Cancel button does the same); outside
  // a countdown the key is left alone.
  function recCountdownEscape(e) {
    if (e.key !== "Escape" || !recCountdownTimer) return;
    e.preventDefault();
    cancelRecCountdown();
    hideToast();
  }
  document.addEventListener("keydown", recCountdownEscape);
  onCapture("recorder-target-picked", async (e) => {
    const p = e.payload || {};
    // A pick made from the running recording's own bar switches its target; recbar.js handles
    // that, so this window must not start a second recording from it.
    if (p.forSwitch) return;
    const kind = p.kind;
    let targetId = 0, regionX = 0, regionY = 0, regionW = 0, regionH = 0;
    if (kind === "window") targetId = p.id;
    else if (kind === "monitor") targetId = p.monitor;
    else if (kind === "region") {
      targetId = p.monitor;
      regionX = p.x; regionY = p.y; regionW = p.width; regionH = p.height;
    } else return;

    const startNow = async () => {
      try {
        await invoke("start_recording", { targetKind: kind, targetId, regionX, regionY, regionW, regionH });
        recordToolUsage("recording_start");
        setRecordBtnState("recording");
      } catch (err) {
        // A refused start leaves no recording: close any bar and reset the record button before the
        // single error toast. "recording-busy" means one is still running (a continue is switching
        // its file), so its bar and button stay.
        if (!String(err).includes("recording-busy")) {
          invoke("hide_rec_bar").catch(() => {});
          setRecordBtnState("idle");
        }
        errToast(err);
        return;
      }
      // The recording runs from here on. A bar that fails to open only costs the
      // controls, so the state stays and the person is told.
      try {
        await invoke("show_rec_bar", { targetKind: kind, id: targetId });
      } catch (err) {
        errToast(err);
      }
    };
    // Checked before the countdown, so a low-disk "no" does not come after a 3-2-1 count.
    const diskWarn = await invoke("check_recording_disk_space").catch(() => null);
    if (diskWarn) {
      const minutes = Math.max(1, Math.round(diskWarn.est_seconds / 60));
      const proceed = await confirmDialog({
        title: t("recDiskWarnTitle"),
        message: t("recDiskWarnMsg")
          .replace("{drive}", () => diskWarn.drive)
          .replace("{free}", fmtBytes(diskWarn.free_mb * 1024 * 1024, LANG))
          .replace("{minutes}", String(minutes)),
        confirmLabel: t("recDiskWarnRecordAnyway"),
      });
      if (!proceed) return;
    }
    cancelRecCountdown();
    if (!flag("captureTools")) return;
    let n = Math.round(val("recCountdownS"));
    if (n <= 0) { await startNow(); return; }
    const tick = () => {
      // The notice is gone before the capture starts, or the recording opens with it.
      if (n <= 0) { recCountdownTimer = 0; hideToast(); startNow(); return; }
      toast(t("recCountdownToast").replace("{n}", () => n), { label: t("cancel"), onClick: cancelRecCountdown });
      n -= 1;
      recCountdownTimer = setTimeout(tick, 1000);
    };
    tick();
  });

  // ---- Recording result: copy, save, keep as a button, plus an optional conversion step
  // (recFormat/recQuality other than the raw mp4 capture). "recording-captured" is emitted by
  // stop_recording (and the auto-stop path when the recorded window closes); the rec-bar is its
  // own window, so this is how the main window learns a file is ready.
  const recModal = $("rec-modal");
  const recPreview = $("rec-preview");
  const recStatus = $("rec-modal-status");
  const recCancelBtn = $("rec-modal-cancel");
  // The Cancel button beside a running crop or conversion; null takes it away again.
  function offerRecCancel(run) {
    const hadFocus = document.activeElement === recCancelBtn;
    recCancelBtn.classList.toggle("hidden", !run);
    recCancelBtn.onclick = run;
    if (hadFocus && !run) recMoreBtn.focus();
  }
  // The line of a running crop or conversion. The seconds sit in a part screen readers skip, so the
  // line is read once and not every second.
  function recProgress(key) {
    const [lead, unit = ""] = t(key).split("{s}");
    const clock = document.createElement("span");
    clock.setAttribute("aria-hidden", "true");
    recStatus.replaceChildren(lead, clock);
    return (secs) => { clock.textContent = secs + unit; };
  }
  const recFolderOut = $("rec-modal-folder");
  const recFolderChangeBtn = $("rec-modal-folder-change");
  const recMoreBtn = $("rec-modal-more");
  const recMorePop = $("rec-modal-more-pop");
  // The menu behind "More...": keeping the recording as a tile, Save as, Copy and the save folder.
  function closeRecMorePop() {
    if (recMorePop.classList.contains("hidden")) return;
    const hadFocus = recMorePop.contains(document.activeElement);
    recMorePop.classList.add("hidden");
    recMoreBtn.setAttribute("aria-expanded", "false");
    if (hadFocus) recMoreBtn.focus();
  }
  let pendingRecPath = "";
  // The backend sweep spares the file this dialog shows; every change of the
  // path is reported, and the unload clears it.
  function setPendingRec(path) {
    pendingRecPath = path;
    invoke("set_pending_recording", { path: path || null }).catch(() => {});
    renderRecFolder();
  }
  window.addEventListener("pagehide", () => { invoke("set_pending_recording", { path: null }).catch(() => {}); });
  // The running crop/conversion of the open dialog and the converted file a closed dialog's
  // conversion finished anyway, so a close can wait for ffmpeg to release the take before
  // moving it away.
  let recWork = Promise.resolve();
  let recLateOutput = "";
  let recGen = 0; // invalidated on every close/discard so a late progress tick or a
                   // finished conversion from a superseded recording is ignored
  let recProgressOff = null;
  // Same "closed by default, raw text only under Technical details" treatment as the video
  // editor's export error row.
  function showRecErrorDetails(raw) {
    const box = $("rec-modal-error-details");
    box.classList.toggle("hidden", !raw);
    box.open = false;
    $("rec-modal-error-raw").textContent = raw || "";
  }
  $("rec-modal-error-copy").addEventListener("click", () => {
    copyTextChecked(invoke, $("rec-modal-error-raw").textContent).then(() => toast(t("copied"))).catch((err) => errToast(err));
  });
  // Closing the result window without Save/Save as/Attach deletes the recording; Discard, the X
  // button, the backdrop and Escape all end up in closeRecModal(). Copy alone does not count as
  // saving (it only relocates the file so the clipboard reference survives), so a copy-then-close
  // still removes the working file; recCopiedNotSaved gates the confirm-before-delete for that.
  let recSavedOrAttached = false;
  let recCopiedNotSaved = false;
  // The result the open dialog shows, as the stop reported it. The backend keeps the earlier
  // parts of every take still waiting under this key, so a new result arriving before the
  // dialog decided cannot swap the parts of the take being saved.
  let recTakeKey = "";
  // The earlier parts of a "finish and continue" take go where the last file
  // went; the toast names only what really got saved.
  async function keepRecParts(besideSaveAs, take = recTakeKey) {
    try {
      const [saved, failed] = await invoke("save_recording_parts", { besideSaveAs, take });
      if (saved > 0) toast(t("recContinuePartsSaved").replace("{n}", String(saved)));
      if (failed > 0) failToast(t("recPartsNotSaved").replace("{n}", String(failed)));
    } catch (err) {
      errToast(err);
    }
  }
  // The link reveals the file the dialog holds; its tooltip shows that path in Windows form.
  function renderRecFolder() {
    const path = pendingRecPath || EXPERT_PATHS.recordingDir.get();
    recFolderOut.title = String(path || "").replace(/\//g, "\\");
    recFolderOut.disabled = !pendingRecPath;
  }
  // Once saved or attached, nothing reaching this function may delete the file. A real Discard
  // click and an implicit close (X, backdrop, Escape) before any Save/Attach/Edit both mean
  // "throw this away", so they share one path.
  let recCloseAsking = -1; // the dialog (recGen) whose discard question is open
  // A number means the file moved to "verworfen" (see discard_recording_file) and null that it was
  // already gone; an error means it could not be moved and is still there.
  async function discardRecFile(file) {
    try {
      return await invoke("discard_recording_file", { path: file });
    } catch {
      failToast(t("recDiscardFailed").replace("{path}", () => file.replace(/\//g, "\\")));
      return null;
    }
  }
  async function closeRecModal() {
    // A Save, Save as, Copy or Edit still running owns the file: discarding now would pull it
    // away from under the copy or the editor.
    const openGen = recGen;
    let failed = false;
    while (recActionBusy()) failed = (await Promise.all([...recActions])).includes(false) || failed;
    // A Save, Save as, Copy or Edit the close waited for failed: the dialog stays, with the take.
    if (failed || openGen !== recGen || recCloseAsking === openGen) return;
    const path = pendingRecPath;
    const askedTake = recTakeKey;
    const shouldDelete = !recSavedOrAttached;
    // Copy alone does not count as saving, but it moved the file to where the clipboard reference
    // points; closing unconfirmed would delete that file under the live reference. Ask before
    // anything else changes, so declining leaves the modal untouched.
    if (shouldDelete && path && recCopiedNotSaved) {
      recCloseAsking = openGen;
      const ok = await confirmDialog({
        title: t("recDiscard"),
        message: t("recClosedAfterCopy"),
        confirmLabel: t("recDiscard"),
        cancelLabel: t("cancel"),
      }).finally(() => { recCloseAsking = -1; });
      // A new recording that arrived meanwhile saves this take itself: nothing is left to discard.
      if (!ok || recSaveBusy || recSavedOrAttached) return;
      // A new recording that arrived while the question was open already kept this take and now
      // owns the dialog: the answer was about the old take, so the new one is left alone.
      if (pendingRecPath !== path || recTakeKey !== askedTake) return;
    }
    recGen += 1;
    recLateOutput = "";
    const work = recWork;
    const take = recTakeKey;
    // At once: a kill from here on must not bring the discarded take back.
    if (shouldDelete) invoke("release_recording_take", { path, take }).catch(() => {});
    invoke("cancel_recording_convert").catch(() => {});
    invoke("cancel_recording_crop").catch(() => {});
    if (recProgressOff) { recProgressOff(); recProgressOff = null; }
    closeRecMorePop();
    recModal.classList.add("hidden");
    recPreview.classList.add("hidden");
    recPreview.pause();
    recPreview.removeAttribute("src");
    recPreview.load(); // removing the attribute alone neither stops playback nor frees the file
    offerRecCancel(null);
    setPendingRec("");
    recSavedOrAttached = false;
    recCopiedNotSaved = false;
    if (shouldDelete) await work.catch(() => {});
    if (shouldDelete && path) {
      const keepH = await discardRecFile(path);
      if (keepH != null) toast(t("recDiscardedToast").replace("{hours}", String(Math.round(keepH))));
    }
    // A conversion that finished before the cancel took hold left its output behind.
    const late = recLateOutput;
    recLateOutput = "";
    if (shouldDelete && late && late !== path) discardRecFile(late);
    if (shouldDelete) invoke("discard_recording_parts", { take }).catch(() => {});
  }
  // needsCrop: the window recording's canvas was bigger than the window ever was (a
  // multi-display canvas). Trim the black margin first, with a visible, cancellable status line
  // like the format conversion, before the raw preview or the conversion. A cancel or failure
  // keeps the untouched, letterboxed recording without an error toast.
  async function runRecCrop(rawPath, gen, offerTools) {
    const showCropping = recProgress("recCropping");
    showCropping(0);
    offerRecCancel(() => { if (gen === recGen) invoke("cancel_recording_crop").catch(() => {}); });
    recProgressOff = await listen("recording-crop-progress", (e) => {
      if (gen !== recGen) return;
      showCropping(Math.floor((e.payload?.ms || 0) / 1000));
    });
    const myOff = recProgressOff;
    if (gen === recGen) {
      try {
        await withRecordingFfmpeg(() => invoke("crop_recording_to_used_area", { path: rawPath }), gen, offerTools);
      } catch (e) {
        if (gen === recGen && e === "ffmpeg-missing") toast(t("recCropSkippedNoTools"));
      }
    }
    myOff();
    if (recProgressOff === myOff) recProgressOff = null;
    if (gen !== recGen) return;
    offerRecCancel(null);
    recStatus.textContent = "";
  }
  // Save, Save as, Copy, Attach and the video editor all act on pendingRecPath. While the crop
  // or conversion still rewrites that file they must not run, or one would adopt another path
  // just before the conversion answers and overwrites it.
  const REC_ACTION_IDS = ["rec-modal-save", "rec-modal-saveas", "rec-modal-copy", "rec-modal-yes", "rec-modal-edit"];
  function setRecActionsBusy(busy) {
    // A saved take has nothing left to save.
    for (const id of REC_ACTION_IDS) $(id).disabled = busy || (id === "rec-modal-save" && recSavedOrAttached);
  }
  // One action at a time owns the file: each of them moves it or hands it over.
  function recActionBusy() {
    return recSaveBusy || recSaveAsBusy || recCopyBusy || recEditBusy;
  }
  async function withRecordingFfmpeg(run, gen, offerTools) {
    try {
      return await run();
    } catch (err) {
      if (String(err) !== "ffmpeg-missing" || gen !== recGen) throw err;
      if (!await offerTools() || gen !== recGen) throw err;
      return run();
    }
  }
  async function openRecModal(rawPath, needsCrop, parts = []) {
    setPendingRec(rawPath);
    // The preview of the take before would play on unseen while this one is cropped or converted.
    recPreview.pause();
    recPreview.removeAttribute("src");
    recPreview.load();
    recLateOutput = "";
    recSavedOrAttached = false;
    recCopiedNotSaved = false;
    recGen += 1;
    const gen = recGen;
    // Crop and conversion share one answer for the same recording.
    let tools;
    const offerTools = () => (tools ??= requestFfmpegDownload(t, errToast));
    setRecActionsBusy(false);
    renderRecFolder();
    $("rec-modal-edit").classList.toggle("hidden", !flag("videoEditor"));
    recModal.classList.remove("hidden", "under-editor");
    // recAutoCrop off means the user chose to keep the border: skip the cropping step and its
    // status line.
    const outputChoice = () => {
      const format = normRecFormat(settings.ui_texts?.recFormat);
      const lossless = (settings.ui_texts?.recQuality || "high") === "lossless";
      return { format, lossless, converting: !(format === "mp4" && !lossless) };
    };
    const crops = [];
    if (flag("recAutoCrop")) {
      for (const part of parts) if (part.pending_crop) crops.push(part.path);
      if (needsCrop) crops.push(rawPath);
    }
    if (crops.length || outputChoice().converting) setRecActionsBusy(true);
    try {
      if (crops.length) {
        recPreview.classList.add("hidden");
        showRecErrorDetails("");
        for (const path of crops) {
          await runRecCrop(path, gen, offerTools);
          if (gen !== recGen) return;
        }
      }
      // Read after the crop: the choice may have changed while it ran.
      const { format, lossless, converting } = outputChoice();
      await convertRecording(rawPath, gen, format, lossless, converting, offerTools);
    } finally {
      // Only the dialog still on screen is unlocked: a superseded call must not
      // undo the lock of the newer one.
      if (gen === recGen) setRecActionsBusy(false);
    }
  }
  // A new result arriving while the dialog still shows an undecided take would overwrite that
  // take's path and orphan the file. The old take is saved like a plain Save instead (no
  // attach), after its running crop or conversion finished for that very file.
  let recHandoff = Promise.resolve();
  // Save, Save as, Copy and Edit of the open dialog while they run: a new result waits for them
  // instead of seeing a half-moved take.
  const recActions = new Set();
  // An action that failed resolves to false, which keeps a waiting close from discarding the take.
  function trackRecAction(work) {
    const p = work.catch(() => false);
    recActions.add(p);
    p.then(() => recActions.delete(p));
    return p;
  }
  // Why the newest take was cut short, "" otherwise. Only one toast is on screen, so a note about
  // an earlier take that arrives later carries the reason along.
  let recStopNote = "";
  function besideStopNote(msg) {
    return [recStopNote, msg].filter(Boolean).join(" ");
  }
  async function keepUndecidedRecording() {
    const undecided = () => !recModal.classList.contains("hidden") && pendingRecPath && !recSavedOrAttached;
    if (!undecided()) return;
    const gen = recGen;
    await recWork.catch(() => {});
    // A Save, Save as, Copy or Edit still running owns the file until it ends; its outcome
    // (saved, picker cancelled, failed) decides whether the take is still undecided.
    while (recActions.size) await Promise.all([...recActions]);
    // The user may have decided meanwhile (closed, saved, attached): then that decision owns it.
    if (gen !== recGen || !undecided()) return;
    // Closing the dialog now has to wait for this save like for one the user started.
    recSaveBusy = true;
    await trackRecAction((async () => {
      try {
        await invoke("save_recording_now", { srcPath: pendingRecPath });
        recSavedOrAttached = true;
        // The take's extra parts go with it, before the next dialog changes the key.
        await keepRecParts(false);
        toast(besideStopNote(t("recPrevSaved")));
      } catch (err) {
        errToast(err);
        return false;
      } finally {
        recSaveBusy = false;
      }
    })());
  }
  async function convertRecording(rawPath, gen, format, lossless, converting, offerTools) {
    showRecErrorDetails("");
    if (!converting) {
      recPreview.classList.remove("hidden");
      recPreview.src = convertFileSrc(rawPath);
      recStatus.textContent = "";
      return;
    }
    recPreview.classList.add("hidden");
    const showConverting = recProgress("recConverting");
    showConverting(0);
    offerRecCancel(() => { if (gen === recGen) invoke("cancel_recording_convert").catch(() => {}); });
    recProgressOff = await listen("recording-convert-progress", (e) => {
      if (gen !== recGen) return;
      // The video editor's own exports tag their ticks with a job; only this conversion's
      // untagged ticks belong here.
      if (e.payload?.job) return;
      showConverting(Math.floor((e.payload?.ms || 0) / 1000));
    });
    const myOff = recProgressOff;
    if (gen !== recGen) {
      // The modal was closed, discarded or attached while this await was in flight: do not start a
      // conversion nobody will see, and do not race what that close did with the file.
      myOff();
      if (recProgressOff === myOff) recProgressOff = null;
      return;
    }
    try {
      const outPath = await withRecordingFfmpeg(() => invoke("convert_recording", { srcPath: rawPath, format, lossless }), gen, offerTools);
      if (gen !== recGen) { recLateOutput = outPath; return; }
      offerRecCancel(null);
      recStatus.textContent = "";
      // Another action already moved the working file elsewhere: its path stands, the
      // converted copy must not overwrite it.
      if (pendingRecPath !== rawPath) return;
      setPendingRec(outPath);
      recPreview.classList.remove("hidden");
      recPreview.src = convertFileSrc(outPath);
    } catch (err) {
      if (gen !== recGen) return;
      offerRecCancel(null);
      // Cancelled by the user, ffmpeg missing, or a real failure: the untouched raw recording is
      // still there to fall back to, and only a real failure gets the "Technical details" row.
      const raw = String(err);
      if (raw.trim() === "cancelled") {
        recStatus.textContent = t("recConvertCancelled");
      } else if (raw.includes("ffmpeg-missing")) {
        recStatus.textContent = `${t("recFfmpegMissingHint")} ${t("recConvertFailedKeepRaw")}`;
      } else {
        const { message, details } = parseFfmpegError(err, t, "main");
        recStatus.textContent = `${message} ${t("recConvertFailedKeepRaw")}`;
        showRecErrorDetails(details);
      }
      recPreview.classList.remove("hidden");
      recPreview.src = convertFileSrc(rawPath);
    } finally {
      // Unlisten this call's own listener, never whatever the global points at, so a superseded
      // call's finally cannot tear down a newer call's listener.
      myOff();
      if (recProgressOff === myOff) recProgressOff = null;
    }
  }
  // The periodic sweep and "once a recording ends" both fire this live; a toast only when it
  // removed something.
  onCapture("recording-target-switch-failed", (e) => errToast(e.payload));
  onCapture("recording-captured", async (e) => {
    setRecordBtnState("idle"); // covers both a normal stop and the auto-stop path
    const path = e.payload?.path || "";
    // An encoder write failure (disk full, etc.) already stopped the feeder before this event;
    // whatever was captured is a valid, playable file, just cut short. "low-disk-space" has its
    // own message: the disk-space watch stopped the recording before the encoder hit the wall.
    const stopReason = e.payload?.encode_error;
    const stopKeys = { "low-disk-space": "recDiskStoppedMsg", "max-limit-reached": "recStoppedByLimit", "capture-source-lost": "recSourceLost" };
    recStopNote = stopReason ? t(stopKeys[stopReason] || "recEncodeError") : "";
    if (recStopNote) (stopReason === "max-limit-reached" ? toast : failToast)(recStopNote);
    // A window recording whose canvas fell back below the "every display" default (too large for
    // the encoder, or a smaller mode picked) says so once; the default case stays silent. Only one
    // toast is on screen, so why a take was cut short must not be replaced by either canvas notice.
    if (!stopReason && e.payload?.canvas_note === "monitor") toast(t("recCanvasFallbackMonitor"));
    else if (!stopReason && e.payload?.canvas_note === "window") toast(t("recCanvasFallbackWindow"));
    // "Finish and continue" split this recording into several files. The
    // dialog opens the LAST one; the backend keeps the earlier parts and they
    // follow it on Save, Attach or Edit and go to the discard folder with it.
    if (path) {
      // Strictly one result at a time: a take still waiting for a decision is kept as a normal
      // save first, and a third result queues behind the second instead of racing it.
      const mine = recHandoff.catch(() => {}).then(async () => {
        await keepUndecidedRecording();
        recTakeKey = path;
        recWork = openRecModal(path, !!e.payload?.needs_crop, e.payload?.parts || []);
      });
      recHandoff = mine;
      await mine.catch(() => {});
    }
    // The "window size" canvas default scaled the picture down because the window grew
    // mid-recording: offer, once per occurrence and only while the notice is on, to switch the
    // canvas to every display. Shown one frame after the result menu is visible (it opens at
    // once and converts afterwards), so the notice lands on top of it, never instead of it.
    const cropMs = e.payload?.resize_crop_at_ms;
    if (cropMs != null && !stopReason && flag("recCropNotice")) {
      const secs = Math.floor(cropMs / 1000);
      let shown = false;
      const showNotice = () => {
        if (shown) return;
        shown = true;
        toast(t("recCropNoticeMsg").replace("{s}", String(secs)), {
          label: t("recCropNoticeSwitch"),
          onClick: () => {
            settings.ui_texts = { ...(settings.ui_texts || {}), recCanvasMode: "all" };
            invoke("set_ui_text", { key: "recCanvasMode", value: "all" }).catch(() => {});
          },
        });
      };
      // A hidden or minimized window paints no frames, so a timer backs the frame up.
      requestAnimationFrame(showNotice);
      setTimeout(showNotice, 120);
    }
  });
  $("rec-modal-close").addEventListener("click", () => closeRecModal());
  recModal.addEventListener("pointerdown", (e) => {
    if (e.target === recModal) closeRecModal();
  });
  $("rec-modal-discard").addEventListener("click", () => closeRecModal());
  const focusRecMore = bindMenuArrows(recMorePop);
  recMoreBtn.addEventListener("click", () => {
    if (!recMorePop.classList.contains("hidden")) { closeRecMorePop(); return; }
    placePopover(recMorePop, recMoreBtn.getBoundingClientRect());
    recMoreBtn.setAttribute("aria-expanded", "true");
    focusRecMore();
  });
  // Capture phase: any menu item closes the menu first, then runs its own listener.
  recMorePop.addEventListener("click", (e) => { if (e.target.closest("button")) closeRecMorePop(); }, true);
  document.addEventListener("pointerdown", (e) => {
    if (recMorePop.classList.contains("hidden")) return;
    if (recMorePop.contains(e.target) || recMoreBtn.contains(e.target)) return;
    closeRecMorePop();
  });
  // Opening the editor hands the raw file to another window that owns it from then on. Treat
  // this like Save/Attach so closing the modal never deletes a file the editor is reading, and
  // close it at once so no Save/Save as/Copy here can move the file out from under the editor.
  // The open editor may ask about its unsaved work first: until it answers, nothing here moves the file.
  let recEditBusy = false;
  async function editRecTake() {
    if (!pendingRecPath || recActionBusy()) return;
    const gen = recGen, take = recTakeKey;
    recEditBusy = true;
    setRecActionsBusy(true);
    try {
      const taken = await openVideoEditor({ srcPath: pendingRecPath });
      // The open editor kept its unsaved work: this take stays here to decide on.
      if (taken === false) return;
      recordToolUsage("video_editor");
      // A newer take owns the dialog now: only the edited take's own parts are finished.
      if (gen !== recGen) { await keepRecParts(false, take); return; }
      recSavedOrAttached = true;
      keepRecParts(false);
      recEditBusy = false;
      closeRecModal();
    } catch (err) {
      errToast(err);
      return false;
    } finally {
      recEditBusy = false;
      if (gen === recGen) setRecActionsBusy(false);
    }
  }
  $("rec-modal-edit").addEventListener("click", () => trackRecAction(editRecTake()));
  recFolderChangeBtn.addEventListener("click", async () => {
    await EXPERT_PATHS.recordingDir.change();
    renderRecFolder();
  });
  recFolderOut.addEventListener("click", () => {
    if (!pendingRecPath) return;
    invoke("reveal_export_output", { path: pendingRecPath }).catch((err) => {
      if (String(err).includes("export-not-found")) failToast(t("errRecordingFileNotFound"));
      else errToast(err);
    });
  });
  // Update the preview and pending path to a command's returned location. Save, Save as and
  // Copy move the file, so a later action in the same open window must act on where it ended
  // up, not on the stale original path.
  function adoptRecPath(newPath) {
    if (!newPath || newPath === pendingRecPath) return;
    setPendingRec(newPath);
    if (!recPreview.classList.contains("hidden")) recPreview.src = convertFileSrc(newPath);
  }
  let recSaveBusy = false;
  // Save, Save as and Copy read the dialog's take before awaiting; a new take opening meanwhile
  // owns the dialog afterwards, so the late result finishes only the take it started with.
  async function saveRecNow() {
    if (!pendingRecPath || recActionBusy()) return;
    recSaveBusy = true;
    const gen = recGen, take = recTakeKey;
    setRecActionsBusy(true);
    try {
      const newPath = await invoke("save_recording_now", { srcPath: pendingRecPath });
      if (gen !== recGen) {
        await keepRecParts(false, take);
        toast(besideStopNote(t("recSaved")));
        return;
      }
      adoptRecPath(newPath);
      recSavedOrAttached = true;
      toast(t("recSaved"));
      await keepRecParts(false);
    } catch (err) {
      errToast(err);
      return false;
    } finally {
      recSaveBusy = false;
      if (gen === recGen) setRecActionsBusy(false);
    }
  }
  $("rec-modal-save").addEventListener("click", () => trackRecAction(saveRecNow()));
  let recSaveAsBusy = false;
  async function saveRecAs() {
    if (!pendingRecPath || recActionBusy()) return;
    recSaveAsBusy = true;
    const gen = recGen, take = recTakeKey;
    // Save as and Copy move the file: no other action may start on the path it is leaving.
    setRecActionsBusy(true);
    try {
      let ok = true;
      const newPath = await invoke("save_recording_as", { srcPath: pendingRecPath }).catch((err) => { errToast(err); ok = false; return null; });
      if (newPath && gen !== recGen) {
        await keepRecParts(true, take);
      } else if (newPath) {
        adoptRecPath(newPath);
        recSavedOrAttached = true;
        await keepRecParts(true);
      }
      return ok;
    } finally {
      recSaveAsBusy = false;
      if (gen === recGen) setRecActionsBusy(false);
    }
  }
  $("rec-modal-saveas").addEventListener("click", () => trackRecAction(saveRecAs()));
  let recCopyBusy = false;
  async function copyRecToClipboard() {
    if (!pendingRecPath || recActionBusy()) return;
    recCopyBusy = true;
    const gen = recGen;
    setRecActionsBusy(true);
    try {
      // The file is relocated before the backend attempts the clipboard write, so the new path is
      // adopted whether or not the write succeeded; otherwise this window would point at a path
      // that no longer exists.
      const [newPath, clipOk] = await invoke("copy_recording_to_clipboard", { srcPath: pendingRecPath });
      // A newer take owns the dialog: the copied file is not its path and not its state.
      if (gen !== recGen) return;
      adoptRecPath(newPath);
      if (clipOk) {
        recCopiedNotSaved = !recSavedOrAttached;
        toast(t("copied"));
      } else {
        errToast("clipboard write failed");
        return false;
      }
    } catch (err) {
      errToast(err);
      return false;
    } finally {
      recCopyBusy = false;
      if (gen === recGen) setRecActionsBusy(false);
    }
  }
  $("rec-modal-copy").addEventListener("click", () => trackRecAction(copyRecToClipboard()));
  $("rec-modal-yes").addEventListener("click", () => {
    if (recActionBusy()) return; // the file is still moving
    const path = pendingRecPath;
    const take = recTakeKey;
    const settled = recSavedOrAttached;
    confirmDiscardOrProceed(() => {
      // By the time the question is answered a newer take may own the dialog, or a save that was
      // started before it may have moved the file.
      if (recActionBusy() || recSavedOrAttached !== settled || pendingRecPath !== path || recTakeKey !== take) return;
      // Reuses the path a picked or dropped video already takes. Attaching counts as saving: mark
      // it before closeRecModal() so the close does not delete the file under the new editor.
      recSavedOrAttached = true;
      // Only the shown file: the parts keep their markers until the save has moved them.
      invoke("release_recording_take", { path, take: null }).catch(() => {});
      keepRecParts(false);
      closeRecModal();
      if (path) openFileCreate(path);
    });
  });

  // Right-click reaches the picker's history without opening the overlay; it lives in the
  // backend (survives a restart) and this popover just displays it.
  function renderPickHistoryPop(hex) {
    pickHistoryPop.innerHTML = "";
    if (!hex.length) {
      const empty = document.createElement("div");
      empty.className = "pick-history-empty";
      empty.textContent = t("pickHistoryEmpty");
      pickHistoryPop.appendChild(empty);
    } else {
      for (const h of hex) {
        const row = document.createElement("button");
        row.type = "button";
        row.setAttribute("role", "menuitem");
        row.className = "pick-history-row";
        const sw = document.createElement("span");
        sw.className = "pick-history-swatch";
        sw.style.background = h;
        const label = document.createElement("span");
        label.className = "pick-history-hex";
        label.textContent = h;
        row.append(sw, label);
        row.addEventListener("click", async () => {
          closePickHistoryPop();
          try {
            const text = await invoke("copy_pick_history_entry", { hex: h });
            toast(t("colorCopied"), null, text);
          } catch (err) { errToast(err); }
        });
        pickHistoryPop.appendChild(row);
      }
    }
  }
  const focusPickHistory = bindMenuArrows(pickHistoryPop);
  onControl("picker-btn", "contextmenu", async (e) => {
    e.preventDefault();
    let hex = [];
    try { hex = (await invoke("pick_history")) || []; } catch { /* history stays empty */ }
    renderPickHistoryPop(hex);
    placePopover(pickHistoryPop, $("picker-btn").getBoundingClientRect());
    focusPickHistory();
  });
  onCapture("color-picked", async (e) => {
    const value = e.payload?.text || "";
    if (!value) return;
    // The picked notation is already on the clipboard; these chips re-copy the other notations.
    const chips = ["hex", "rgb", "hsl"]
      .map((k) => e.payload?.[k])
      .filter(Boolean)
      .map((v) => ({
        label: v,
        // The notation already on the clipboard is marked instead of repeated in the message, which
        // would push the row onto a second line.
        current: v === value,
        onClick: () => copyTextChecked(invoke, v).catch((err) => errToast(err)),
      }));
    toast(t("colorCopied"), null, e.payload?.hex || "", chips);
    // Live-update the recent-colours popover if it was left open across a pick.
    if (!pickHistoryPop.classList.contains("hidden")) {
      try { renderPickHistoryPop((await invoke("pick_history")) || []); } catch { /* leave it as-is on a read hiccup */ }
    }
  });

  // Switching to another program never touches a chain, locked or not: it ends only through
  // the chain button or Ctrl+V pressed inside this window.
  const { snipEditOpen, snipEdit, snipEditState, snipEditRequestClose, snipCopyImage } = initSnipEditor();

  let pendingSnipPath = ""; // disk path if this shot was saved to the folder
  // Bumped by every new capture: an async save finishing after a newer shot arrived must not
  // touch that shot's state or files.
  let snipCaptureGen = 0;
  let pendingSnipName = ""; // backend-suggested "Screenshot <app?> <timestamp>"
  let pendingSnipStem = ""; // its file stem "Screenshot-<app?>-<timestamp>", empty for an opened file
  // Set only for a file opened for editing from outside the app: the folder "Save as..."
  // defaults into, since the original is never touched. Empty for an ordinary capture.
  let pendingSnipOriginDir = "";
  // Writes the edited shot into the screenshot folder and drops the unedited file the capture
  // saved: the edited copy goes first, so a failed save (unwritable folder, full disk, too large)
  // never leaves neither on disk. Returns false when the save failed or a newer capture took over.
  // `shot` is the capture's { oldPath, stem, gen } as noted when the close began; without it the
  // current capture is meant.
  async function saveSnipToFolder(image, shot = { oldPath: pendingSnipPath, stem: pendingSnipStem, gen: snipCaptureGen }) {
    const { oldPath, stem, gen } = shot;
    const saved = (await invokeImage("save_screenshot_now", image, { stem, replace: oldPath }).catch(() => "")) || "";
    if (saved) {
      // The edited copy replaces the old file under its own name; then the old path is the new one
      // and must stay. Only a refused replace (or another format's extension) leaves a different path.
      if (oldPath && oldPath !== saved) await invoke("delete_screenshot_file", { path: oldPath }).catch(() => {});
      if (gen === snipCaptureGen) pendingSnipPath = saved;
      return saved;
    }
    if (gen === snipCaptureGen) failToast(t("snipSaveFailed"));
    return "";
  }
  // The actions of the editor's bottom bar. Each gets the image as edited so far.
  const snipEditActions = {
    saveAs: async (image, format) => {
      try {
        const path = await invokeImage("save_screenshot_as", image, {
          format,
          defaultDir: pendingSnipOriginDir,
          defaultName: pendingSnipOriginDir ? pendingSnipName : pendingSnipStem,
        });
        if (path) toast(t("snipEditSavedTo").replace("{path}", () => path));
        return path || "";
      } catch (err) { errToast(err); return ""; }
    },
    // The automatic-save write into the screenshot folder, used by the close question's Save.
    saveToFolder: (image) => saveSnipToFolder(image),
    // Keeping replaces what the prompt editor holds, so it asks while this editor is still open:
    // Cancel then leaves the picture and its drawings where they are.
    beforeKeep: (go) => confirmDiscardOrProceed(go),
    // The screenshot becomes a button that copies the image on click. The editor has closed by now.
    keep: (dataUrl) => {
      const name = pendingSnipName || t("snipTitle"); // read now: a later capture renames it
      openModal({
        mode: "image-create",
        title: t("imageModalTitle"),
        name,
        image: dataUrl,
        showImage: true,
        copyImage: true,
      });
    },
    // A new capture arrives through "snip-captured", which asks before it replaces an editor that
    // holds unsaved edits; Cancel there leaves this editor as it is.
    retry: () => { invoke("open_snip").catch((err) => errToast(err)); },
  };
  // The editor of a capture closed; `editedBytes` is a Promise of the edited PNG (null = nothing
  // edited). Called while the edit is still being encoded: what names this shot (its file, stem
  // and generation) is read before the wait, so a capture landing meanwhile cannot redirect this
  // edit onto its own file or clipboard.
  async function onSnipShotClose(editedBytes, { writeFile = true } = {}) {
    const shot = { oldPath: pendingSnipPath, stem: pendingSnipStem, gen: snipCaptureGen };
    const editedImage = await editedBytes;
    if (!editedImage) return;
    if (shot.gen === snipCaptureGen) snipCopyImage(editedImage, false).catch((err) => errToast(err));
    if (writeFile && optFlag("screenshotSave")) await saveSnipToFolder(editedImage, shot);
  }
  // The capture goes on, but the user must know when the copy or the folder file did not happen.
  function tellLostShot(payload) {
    const lost = [];
    if (payload?.clipboard_failed) lost.push(errText("clipboard write failed"));
    if (payload?.save_failed) lost.push(t("snipSaveFailed"));
    if (lost.length) failToast(lost.join(". "));
  }
  onCapture("snip-captured", async (e) => {
    const shot = e.payload?.data_url || "";
    // A shot arriving over an open editor must not wipe the open session's state before the user
    // agrees: the editor asks first when it holds unsaved edits, then closes without a clipboard copy.
    if (shot && snipEditState().active) {
      // Declined: the new shot stays as every capture does (clipboard, folder).
      if (!(await snipEditRequestClose({ replacing: true }))) { tellLostShot(e.payload); return; }
    }
    if (!shot) return;
    snipCaptureGen++;
    recordToolUsage("screenshot");
    tellLostShot(e.payload);
    pendingSnipPath = e.payload?.path || "";
    // The backend names the shot in English; the leading word becomes the UI language's own.
    pendingSnipName = (e.payload?.name || "").replace(/^Screenshot/, () => t("snipTitle"));
    pendingSnipStem = e.payload?.stem || "";
    pendingSnipOriginDir = "";
    snipEditOpen(shot, {
      // finalize_capture already put the unedited image on the clipboard (and optionally on disk).
      // Closing an edited shot redoes both side effects on the edited result; an untouched one
      // leaves them as they are.
      onClose: onSnipShotClose,
      autoSaves: () => optFlag("screenshotSave"),
      onCancel: () => {
        pendingSnipPath = "";
        pendingSnipName = "";
        pendingSnipStem = "";
      },
      actions: snipEditActions,
    });
  });
  // An existing image opened from the composer buttons' right-click menu or the library. Uses
  // the same editor as a capture, but the source file is a copy: no auto-save, "Save as..." starts
  // in the origin file's folder under its name, and there is no "New screenshot".
  async function openImageFileInEditor(res) {
    // A screenshot may have opened the editor while the file was read.
    if (snipEditState().active && !(await snipEditRequestClose({ replacing: true }))) return;
    snipCaptureGen++;
    pendingSnipPath = "";
    pendingSnipName = res.name || "";
    pendingSnipStem = "";
    pendingSnipOriginDir = res.origin_dir || "";
    const { retry, saveToFolder, ...fileActions } = snipEditActions;
    snipEditOpen(res.data_url, {
      onClose: async (editedBytes, { edited }) => {
        const gen = snipCaptureGen;
        const editedImage = await editedBytes;
        // A newer capture owns the clipboard now.
        if (!editedImage || gen !== snipCaptureGen) return;
        snipCopyImage(editedImage, false).catch((err) => errToast(err));
        if (edited) toast(t("openedCopyNote"));
      },
      onCancel: () => {},
      actions: fileActions,
    });
  }

  // A quit (tray, Alt+F4) waits for the editor: close it through the same question, then tell the
  // backend whether the quit may go on.
  onCapture("snip-edit-close-requested", async () => {
    const ok = snipEditState().active ? await snipEditRequestClose() : true;
    invoke("snip_edit_close_ack", { state: ok ? "allow" : "cancel" }).catch(() => {});
  });

  // ---- OCR (text recognition, on by default: flag "ocr") ----
  const ocrModal = $("ocr-modal");
  const ocrSettings = () => ({
    upscaleUnderPx: 300, // crops under this size are upscaled before recognition
    joinLines: flag("ocrJoinLines"),
    lang: txt("ocrLang") || "auto",
    autoPickLang: true,
  });
  const closeOcrModal = () => ocrModal.classList.add("hidden");
  // Shared by all entry points (screenshot editor, composer screenshot, composer file) and the
  // ocr-captured event: one place decides "empty -> toast only" and "auto-copy -> copy now +
  // footer note".
  let lastOcrText = "";
  let ocrEdited = false; // the open box holds the user's own changes
  function showOcrResult(result) {
    const text = (result?.text || "").trim();
    if (!text) {
      toast(t("ocrNoTextFound"), { label: t("ocrLangsManage"), onClick: openOcrLangsModal });
      return;
    }
    const autoCopy = flag("ocrAutoCopy");
    const box = $("ocr-result-text");
    // A result the user is still editing stays: the new text goes below it instead of over it.
    const edited = !ocrModal.classList.contains("hidden") && !!box.value.trim() && (ocrEdited || box.value !== lastOcrText);
    ocrEdited = edited;
    box.value = edited ? `${box.value.trimEnd()}\n\n${text}` : text;
    lastOcrText = box.value;
    $("ocr-result-meta").textContent = `${result.lang || ""} · ${text.length}`;
    // The "already copied" note shows only once the copy really happened.
    $("ocr-autocopy-note").classList.add("hidden");
    if (autoCopy) {
      copyTextChecked(invoke, text)
        .then(() => { if ($("ocr-result-text").value === text) $("ocr-autocopy-note").classList.remove("hidden"); })
        .catch((err) => errToast(err));
    }
    ocrModal.classList.remove("hidden", "under-editor");
  }
  // (b) standalone composer button: a click recognizes text in a screenshot taken right now, a
  // right-click in an image file picked from disk.
  // The left click and the first entry of the right-click menu run the same function.
  const ocrFromScreenshot = async () => {
    // Arms the next capture for OCR instead of a normal save; the backend resets this when the
    // session ends (capture or cancel).
    await invoke("set_snip_mode", { mode: "ocr" }).catch(() => {});
    invoke("open_snip").catch((err) => errToast(err));
  };
  onControl("ocr-btn", "click", ocrFromScreenshot);
  async function ocrFromFile() {
    const path = await withDialog(() => invoke("pick_file_path", { imagesOnly: true, filterLabel: t("pickFilterImages") }));
    if (!path) return;
    // With the crop step on, the picture opens in the crop view first and only the chosen area is
    // read; off, the whole file is read straight away.
    if (flag("ocrCropFirst")) { await openOcrCropView(path); return; }
    try {
      showOcrResult(await invoke("ocr_image", { path, ...ocrSettings() }));
      recordToolUsage("ocr");
    } catch (err) { ocrErrToast(err); }
  }
  async function ocrFromClipboardImage(dataUrl) {
    if (flag("ocrCropFirst")) { await openOcrCropOnDataUrl(dataUrl); return; }
    try {
      showOcrResult(await invoke("ocr_image_data", { dataUrl, ...ocrSettings() }));
      recordToolUsage("ocr");
    } catch (err) { ocrErrToast(err); }
  }
  // Right-click on the OCR button: read a screenshot, an image file or, when the clipboard holds
  // a picture, that picture. Built like the open-in-editor menu.
  const ocrMenuPop = document.createElement("div");
  ocrMenuPop.className = "ctx ocr-menu-pop hidden";
  ocrMenuPop.setAttribute("role", "menu");
  ocrMenuPop.innerHTML =
    '<button type="button" role="menuitem" id="ocr-menu-shot"></button>' +
    '<button type="button" role="menuitem" id="ocr-menu-file"></button>' +
    '<button type="button" role="menuitem" id="ocr-menu-clip" class="hidden"></button>';
  document.body.appendChild(ocrMenuPop);
  function closeOcrMenu() { ocrMenuPop.classList.add("hidden"); }
  const focusOcrMenu = bindMenuArrows(ocrMenuPop);
  // Whether the clipboard held a picture when the menu opened; only a format check, the picture
  // itself is read at full size when the entry is clicked.
  let ocrMenuClipImage = false;
  ocrMenuPop.querySelector("#ocr-menu-shot").addEventListener("click", () => { closeOcrMenu(); ocrFromScreenshot(); });
  ocrMenuPop.querySelector("#ocr-menu-file").addEventListener("click", () => { closeOcrMenu(); ocrFromFile(); });
  ocrMenuPop.querySelector("#ocr-menu-clip").addEventListener("click", async () => {
    closeOcrMenu();
    if (!ocrMenuClipImage) return;
    let dataUrl;
    try {
      dataUrl = await invoke("ocr_clipboard_image");
    } catch (err) { ocrErrToast(err); return; }
    if (typeof dataUrl === "string" && dataUrl) ocrFromClipboardImage(dataUrl);
  });
  onControl("ocr-btn", "contextmenu", async (e) => {
    e.preventDefault();
    ocrMenuClipImage = (await invoke("clipboard_has_image").catch(() => false)) === true;
    ocrMenuPop.querySelector("#ocr-menu-shot").textContent = t("ocrMenuShot");
    ocrMenuPop.querySelector("#ocr-menu-file").textContent = t("ocrMenuFile");
    const clipItem = ocrMenuPop.querySelector("#ocr-menu-clip");
    clipItem.classList.toggle("hidden", !ocrMenuClipImage);
    if (ocrMenuClipImage) clipItem.textContent = t("ocrMenuClip");
    closeOpenEditorPop();
    placePopover(ocrMenuPop, $("ocr-btn").getBoundingClientRect());
    focusOcrMenu();
  });
  async function openOcrCropView(path) {
    let res;
    try {
      res = await invoke("open_file_in_editor", { path });
    } catch (err) {
      openFileErrToast(err);
      return;
    }
    if (res.kind !== "image") { failToast(t("openFileNotMedia")); return; }
    await openOcrCropOnDataUrl(res.data_url);
  }
  // The crop view for text recognition: only the chosen area of the picture is read.
  async function openOcrCropOnDataUrl(dataUrl) {
    // A new session replaces an open editor like any other new image does (asking about edits).
    if (snipEditState().active && !(await snipEditRequestClose({ replacing: true }))) return;
    snipEditOpen(dataUrl, {
      mode: "ocr",
      actions: {
        ocr: (image) => blobToDataUrl(image)
          .then((url) => invoke("ocr_image_data", { dataUrl: url, ...ocrSettings() }))
          .then((r) => { recordToolUsage("ocr"); showOcrResult(r); })
          .catch(ocrErrToast),
      },
    });
  }
  // Screenshot-into-OCR result, emitted by capture_region's OCR branch; a separate event from
  // "snip-captured" so the normal flow is unaffected.
  onCapture("ocr-captured", (e) => { recordToolUsage("ocr"); showOcrResult(e.payload); });
  $("ocr-modal-copy").addEventListener("click", () => {
    const text = $("ocr-result-text").value;
    copyTextChecked(invoke, text).then(() => toast(t("copied"))).catch((err) => errToast(err));
  });
  $("ocr-modal-create").addEventListener("click", () => {
    const text = $("ocr-result-text").value;
    confirmDiscardOrProceed(() => {
      closeOcrModal();
      openModal({ mode: "create", text, title: t("nameModalTitle") });
    });
  });
  $("ocr-modal-close").addEventListener("click", closeOcrModal);
  $("ocr-modal-close-x").addEventListener("click", closeOcrModal);
  ocrModal.addEventListener("pointerdown", (e) => {
    if (e.target === ocrModal) closeOcrModal();
  });

  function suspend() {
    if (recCountdownTimer) cancelRecCountdown();
    closeOpenEditorPop();
    closeOcrMenu();
    closePickHistoryPop();
    closeRecMorePop();
    closeOcrModal();
    if (!$("batch-export-modal").classList.contains("hidden")) $("batch-export-cancel").click();
  }
  return {
    controls, events, openEditorPop, closeOpenEditorPop, ocrMenuPop, closeOcrMenu, pickHistoryPop, closePickHistoryPop, openExternalFileInEditor,
    openRequestedEditImage, closeRecMorePop, closeRecModal, suspend, syncRecordBtnFromStatus,
    openScreenshotManager, openVideoCleanup, openVideoEditor,
  };
}

export function wireCapture() {
  pickHistoryPop.id = "pick-history-pop";
  pickHistoryPop.className = "pick-history-pop hidden";
  pickHistoryPop.setAttribute("role", "menu");
  document.body.appendChild(pickHistoryPop);
  document.addEventListener("pointerdown", (e) => {
    if (pickHistoryPop.classList.contains("hidden")) return;
    if (!pickHistoryPop.contains(e.target) && !e.target.closest("#picker-btn")) {
      closePickHistoryPop();
    }
  });
}
