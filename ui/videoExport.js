// Video editor: the export run, its size estimate and the ffmpeg presence check.
import { makeEtaEstimator, formatEta, a11yProgressText, parseFfmpegError, fmtBytes, syncQualityToFormat, exportAfterMessages } from "./floatShared.js";
import { errMessageLogged } from "./errors.js";
import { exportNameIsValid, exportNameTooLong, stripFormatExt } from "./exportName.js";
import { confirmDialog } from "./dialog.js";
import { exportFormat, exportQuality, effectiveSize, scaleTarget, exportOperations, exportGraphSource, copyAudioMode, isLosslessCopy } from "./videoGraph.js";
import { $, clamp, ETA_MIN_PCT, ETA_MIN_SECS, EXPORT_KBPS, fmtTime, formatExt, invoke, LANG, showExportErrorDetails, SILENT_FORMAT_LENGTH_WARN_MS, SILENT_FORMATS, t, toast, VE } from "./videoCore.js";
import { keptSegments, totalOutMs } from "./videoTimeline.js";
import { editStateText } from "./videoLoad.js";
import { hasEdits } from "./videoOps.js";
import { updateAudioLabels } from "./videoPanels.js";

// ---------------------------------------------------------------- export

// Windows spelling for every path the editor shows or sends: one separator, the backslash.
export function winPath(p) { return String(p).replace(/\//g, "\\"); }

// The source file's own stem, with no folder and no extension: the base
// every auto-named export starts from.
function sourceStem() {
  const cut = VE.src.replace(/[/\\]+$/, "");
  const dot = cut.lastIndexOf(".");
  const slash = Math.max(cut.lastIndexOf("\\"), cut.lastIndexOf("/"));
  const stem = dot > slash ? cut.slice(0, dot) : cut;
  return stem.replace(/^.*[\\/]/, "");
}

// The file-name field's own value, or the auto "<source stem>-edit" guess
// when the user never touched it (or cleared it back to empty).
export function exportNameStem() {
  const custom = stripFormatExt(VE.exportNameOverride, formatExt(exportFormat()));
  return custom || `${sourceStem()}-edit`;
}

// Three ways to land on a destination, checked in order: a full path
// the user typed or picked via "Save as…" wins outright; otherwise a
// remembered "Export to…" folder keeps the (auto or custom) filename but
// moves it there; otherwise the original folder next to the source file.
export function destPath() {
  if (VE.destOverride) return winPath(VE.destOverride);
  const format = exportFormat();
  const name = `${exportNameStem()}.${formatExt(format)}`;
  // A file opened for editing from outside the app suggests its own folder over the standing
  // videoExportDir preference, which is about ordinary recording exports, not this one-off copy.
  const dir = VE.originDir || VE.destDir;
  if (dir) return winPath(`${dir.replace(/[\\/]+$/, "")}\\${name}`);
  const cut = VE.src.replace(/[/\\]+$/, "");
  const slash = Math.max(cut.lastIndexOf("\\"), cut.lastIndexOf("/"));
  const srcDir = slash >= 0 ? cut.slice(0, slash) : "";
  return srcDir ? winPath(`${srcDir}\\${name}`) : name;
}

// One explanatory note per format that needs one, kept as a lookup instead of
// a chain of ifs so a future format only ever needs one new entry here.
const FORMAT_NOTE_KEY = { avi: "veAviNote" };

// Builds everything the note can say without asking the backend, so the DOM update stays
// instant and synchronous. The size estimate (backend-computed) is patched in afterwards by
// refreshExportSizeNote.
function buildExportNoteBase(format) {
  const notes = [];
  if (FORMAT_NOTE_KEY[format]) notes.push(t(FORMAT_NOTE_KEY[format]));
  if (SILENT_FORMATS.has(format)) {
    notes.push(t("veNoAudioNote"));
    if (totalOutMs() > SILENT_FORMAT_LENGTH_WARN_MS) notes.push(t("veLengthWarn").replace("{n}", String(Math.round(totalOutMs() / 1000))));
  }
  const copyMode = copyAudioMode();
  if (copyMode) notes.push(t(copyMode === "mix" ? "veCopyMixNote" : "veCopyNote"));
  notes.push(t("veOutLength").replace("{d}", fmtTime(totalOutMs())));
  return notes;
}

function formatExportSizeNote(est) {
  if (!est) return "";
  if (est.low_bytes != null && est.high_bytes != null) {
    return t("veSizeRange").replace("{low}", fmtBytes(est.low_bytes, LANG)).replace("{high}", fmtBytes(est.high_bytes, LANG));
  }
  if (est.bytes != null) return t("veSizeAbout").replace("{size}", fmtBytes(est.bytes, LANG));
  return "";
}

// Monotonic guard so a slow estimate_export_size reply for a format the user
// has since clicked away from never overwrites a newer, still-current note.
let exportNoteGen = 0;

async function refreshExportSizeNote(format) {
  const myGen = ++exportNoteGen;
  const est = await invoke("estimate_export_size", {
    format,
    videoKbps: videoKbps(),
    losslessQuality: exportQuality() === "lossless",
    durationMs: Math.round(totalOutMs()),
  }).catch(() => null);
  if (myGen !== exportNoteGen) return; // superseded by a later call
  if (exportFormat() !== format || isLosslessCopy()) return; // stale by the time it landed
  const sizeText = formatExportSizeNote(est);
  if (!sizeText) return;
  const notes = buildExportNoteBase(format);
  notes.push(sizeText);
  $("ve-export-note").textContent = notes.join(" ");
}

// The "Stop export" button beside Export is there only while a run is going.
export function syncExportButton() {
  $("ve-export-cancel").classList.toggle("hidden", !VE.exporting);
}

// The one place that decides whether Export/Copy-to-clipboard may be clicked: an invalid or
// empty file name joins the "still exporting"/"ffmpeg missing" reasons, so no call site has to
// know about the others.
export function applyExportGate() {
  syncExportButton();
  const nameValue = $("ve-export-name").value;
  const charsOk = exportNameIsValid(nameValue);
  const tooLong = charsOk && exportNameTooLong(nameValue, `.${formatExt(exportFormat())}`);
  const valid = charsOk && !tooLong;
  $("ve-export-name").classList.toggle("invalid", !valid);
  $("ve-export-name-hint").classList.toggle("hidden", charsOk);
  $("ve-export-name-long").classList.toggle("hidden", !tooLong);
  const disabled = VE.exporting || !VE.ffmpeg;
  // "Copy to clipboard" writes to its own throwaway temp name (clip_export_path)
  // and never reads the file-name field at all, so a name the user has not
  // finished typing yet must not block it the way it blocks the real export.
  $("ve-export-start").disabled = disabled || !valid;
  $("ve-export-clip").disabled = disabled;
  return valid;
}

// AVI has no lossless mode: the quality list offers "Lossless" disabled for it and a selection of
// it falls back to High. True when the selection moved.
export function syncExportQuality() {
  return syncQualityToFormat($("ve-export-format"), $("ve-export-quality"));
}

export function updateExportNote() {
  syncExportQuality();
  const format = exportFormat();
  $("ve-export-note").textContent = buildExportNoteBase(format).join(" ");
  $("ve-export-ext").textContent = `.${formatExt(format)}`;
  // Never overwrite what the user is actively typing into the field itself.
  if (document.activeElement !== $("ve-export-name")) $("ve-export-name").value = exportNameStem();
  if (document.activeElement !== $("ve-export-dest")) $("ve-export-dest").value = destPath();
  $("ve-export-dest").title = destPath();
  applyExportGate();
  // None of the three silent formats read the quality/bitrate setting at all.
  $("ve-export-quality").disabled = SILENT_FORMATS.has(format);
  updateAudioLabels();
  // A stream copy has no bitrate of its own to estimate from; veCopyNote
  // above already explains why no number is shown for it.
  if (!isLosslessCopy()) refreshExportSizeNote(format);
}

const exportEta = makeEtaEstimator();

// The running export's recording generation and output length, so progress events
// scale against this export and are ignored once another recording was loaded.
export let exportRun = null;

// Whether an export that started on recording `gen` at edit revision `rev` rendered
// everything that is in the editor now: the same recording, no edit made while it ran.
function exportCoveredEdits(gen, rev) {
  return VE.loadGen === gen && VE.rev === rev;
}

// Back to the idle look after an export that never started writing: no stale
// "Exporting" line, no 0% bar.
function clearExportStatus() {
  $("ve-export-status").textContent = "";
  $("ve-export-progress-row").classList.add("hidden");
}

export function setProgress(pct) {
  const clamped = clamp(pct, 0, 100);
  const row = $("ve-export-progress-row");
  row.classList.remove("hidden");
  $("ve-export-progress").value = clamped;
  $("ve-export-pct").textContent = `${Math.round(clamped)}%`;
  exportEta.feed(clamped);
  const estimate = exportEta.estimate(ETA_MIN_PCT, ETA_MIN_SECS);
  const etaSpan = $("ve-export-eta");
  etaSpan.textContent = formatEta(estimate, t);
  $("ve-export-progress").setAttribute("aria-valuetext", a11yProgressText(t, clamped, estimate));
}

// The backend can cancel an export only once it started one (after its own checks). A Stop
// during the disk-space question, the clip temp name or the export-folder picker is therefore
// recorded here, and startExport ends the run cleanly at its next step instead of starting it.
let exportCancelRequested = false;
export function requestExportCancel() {
  if (!VE.exporting) return;
  exportCancelRequested = true;
  invoke("cancel_export").catch(() => {});
}

// toClipboard runs the same export into a throwaway temp file instead of the normal
// destination, then puts that file on the clipboard (see clip_export_path/sweep_clip_export_temp
// in the backend for where and when the temp file goes away).
export async function startExport(toClipboard) {
  if (VE.exporting) return;
  if (!VE.ffmpeg) { toast(t("recFfmpegMissingHint")); return; }
  // The backend takes whole milliseconds; a tempo such as 1.3x makes the output length fractional.
  const total = Math.round(totalOutMs());
  if (total < 1) { toast(t("veNothingToExport")); return; }
  const copyMode = copyAudioMode();
  const lossless = copyMode !== null;
  const format = exportFormat();
  // Claimed before the first await, so a double click cannot start a second export.
  VE.exporting = true;
  exportCancelRequested = false;
  let dest = toClipboard
    ? await invoke("clip_export_path", { ext: formatExt(format) }).catch((err) => { toast(errMessageLogged(err, t, "video")); return null; })
    : destPath();
  if (!dest || exportCancelRequested) { VE.exporting = false; applyExportGate(); return; }
  // Another recording can be opened while this export still runs; its result
  // must never touch that recording's state.
  const gen = VE.loadGen;
  const rev = VE.rev;
  const src = VE.src;
  // The backend drops a stored draft that holds just these edits, also when the editor is gone.
  const draft = toClipboard ? null : editStateText();
  const stillHere = () => VE.loadGen === gen;
  // Sent with the request and handed back with every progress tick of this export.
  const run = `${Date.now().toString(36)}-${Math.random().toString(36).slice(2)}`;
  exportRun = { gen, total, run };
  syncExportButton();
  $("ve-export-start").disabled = true;
  $("ve-export-clip").disabled = true;
  $("ve-still").disabled = true;
  $("ve-export-saveas").classList.add("hidden");
  $("ve-export-done-row").classList.add("hidden");
  $("ve-export-status").textContent = t("veExporting");
  showExportErrorDetails("");
  exportEta.reset();
  setProgress(0);
  // A source opened from outside the app (or a library attachment) has a destination the backend
  // never authorized through a picker or saved preference; retried at most once with a folder
  // the user just chose in the export-folder dialog. A clipboard export never lands here: its
  // destination is always the app's temp folder.
  let destRetried = false;
  // A Stop that arrived before the backend had an export to cancel: the run ends here as a
  // cancel, not as a failure.
  const stoppedBeforeStart = () => {
    if (!exportCancelRequested) return false;
    clearExportStatus();
    $("ve-export-status").textContent = t("veExportCancelled");
    return true;
  };
  try {
    const ops = lossless ? [] : exportOperations();
    const source = lossless ? undefined : exportGraphSource(ops);
    for (;;) {
      const request = {
        src_path: src,
        dest_path: dest,
        ops,
        source,
        // What a stream copy does with the audio tracks: "all" copies every stream, "first" keeps
        // the first (mic muted), "mix" mixes both into one stream.
        copy_audio: copyMode || "all",
        lossless_copy: lossless,
        // Distinct from lossless_copy: the "Lossless" quality tier forces a real re-encode (see
        // isLosslessCopy) that must stay lossless (-crf 0) instead of falling back to a bitrate target.
        lossless_quality: exportQuality() === "lossless",
        format,
        video_kbps: lossless ? null : videoKbps(),
        // Only meaningful on the stream-copy path, where there is no filter graph
        // that could carry the trim itself.
        trim_start_ms: lossless ? Math.round(keptSegments()[0].a) : null,
        trim_end_ms: lossless ? Math.round(keptSegments().slice(-1)[0].b) : null,
        total_ms: total,
        run,
        // Done by the backend once the file is in place, so closing the editor meanwhile loses neither.
        after: { clipboard: toClipboard, tile: !toClipboard && $("ve-export-tile").checked },
        draft,
      };
      // A stream copy has no bitrate-based estimate to check against (see
      // estimate_export_bytes): skipped the same way its size note above is.
      if (!lossless) {
        const diskWarn = await invoke("check_export_disk_space", {
          destPath: dest, format, videoKbps: request.video_kbps, losslessQuality: request.lossless_quality, durationMs: total,
        }).catch(() => null);
        if (diskWarn) {
          const msg = t("recDiskWarnExportMsg")
            .replace("{drive}", () => diskWarn.drive)
            .replace("{free}", fmtBytes(diskWarn.free_mb * 1024 * 1024, LANG))
            .replace("{needed}", fmtBytes(diskWarn.needed_mb * 1024 * 1024, LANG));
          const proceed = await confirmDialog({ title: t("recDiskWarnTitle"), message: msg, confirmLabel: t("recDiskWarnExportAnyway"), danger: false });
          if (!proceed) { clearExportStatus(); return; }
        }
      }
      // A Stop that found no export in the backend is kept there for the export that follows.
      // One left over from an earlier run is dropped first, in its own call that is finished
      // before the export is sent, so it can never wipe a Stop that is already on its way with
      // this run. A Stop that came in during this call is caught by the check right after.
      await invoke("clear_export_cancel").catch(() => {});
      if (stoppedBeforeStart()) return;
      try {
        // The backend lands the file on a free name when the requested one is
        // taken, so everything after success refers to the path it returns.
        const report = await invoke("export_video", { req: request });
        const outPath = report?.dest || dest;
        invoke("record_tool_usage", { tool: "video_export" }).catch(() => {});
        // Only a real export saves the edits (a clipboard file is a temp file that gets swept), and
        // only when nothing was edited while it ran: a later edit is not in the file.
        const covered = !toClipboard && exportCoveredEdits(gen, rev);
        if (covered) VE.dirty = false;
        // The picked folder is now the authorized one; a typed or saved path left on the refused
        // folder would send every later export through the picker again.
        if (destRetried && VE.destOverride && stillHere()) VE.destOverride = dest;
        // A finished export leaves nothing "unfinished": clear the remembered row so reopening this
        // recording never offers to restore work that already made it out. Later edits get a fresh row
        // from the next autosave tick.
        // A draft left in place at the restore question is not part of an export without edits.
        if (covered && VE.editStateKeepOn && src && !(VE.draftKept && !hasEdits())) {
          invoke("discard_edit_state", { kind: "video", target: src }).catch(() => {});
        }
        if (stillHere()) setProgress(100);
        if (toClipboard) {
          const clipOk = report?.clipboard === "ok";
          if (stillHere()) $("ve-export-status").textContent = clipOk ? t("veClipExportDone") : t("veExportDone").replace("{path}", () => outPath);
          toast(clipOk ? t("veClipExportDone") : t("veExportDone").replace("{path}", () => outPath));
        } else {
          if (stillHere()) {
            VE.lastExport = outPath;
            $("ve-export-status").textContent = t("veExportDone").replace("{path}", () => outPath);
            $("ve-export-saveas").classList.remove("hidden");
            $("ve-export-done-row").classList.remove("hidden");
          }
          toast(t("veExportDone").replace("{path}", () => outPath));
          for (const text of exportAfterMessages(report, t, (err) => errMessageLogged(err, t, "video"))) toast(text);
        }
        return;
      } catch (err) {
        const raw = String(err);
        if (!toClipboard && !destRetried && raw.includes("export destination not recognized")) {
          destRetried = true;
          const folder = await invoke("pick_export_folder").catch(() => null);
          // Another recording was opened while the picker was up: this export is over.
          if (!stillHere()) return;
          if (stoppedBeforeStart()) return;
          if (!folder) {
            // Nothing was chosen (cancelled, or no dialog could open): the
            // export did not happen, and the status line says why.
            clearExportStatus();
            if (stillHere()) $("ve-export-status").textContent = t("veExportDestRefused");
            return;
          }
          const base = dest.replace(/^.*[\\/]/, "");
          dest = winPath(`${folder.replace(/[\\/]+$/, "")}\\${base}`);
          // The picked folder is the authorized one now. An auto-named export would otherwise keep
          // building its path from the refused folder and ask again every time.
          if (!VE.destOverride) VE.originDir = folder;
          continue;
        }
        throw err;
      }
    }
  } catch (err) {
    noteFfmpeg(err);
    const raw = String(err);
    // Neither a cancel nor an error leaves a half-full bar behind; the message stays.
    $("ve-export-progress-row").classList.add("hidden");
    // A user cancel is not a failure and never shows the error UI; a missing ffmpeg already has its
    // banner from noteFfmpeg(). Everything else is a real ffmpeg or filesystem failure, translated
    // by the shared classifier, with the raw text only under "Technical details".
    if (!stillHere()) {
      // the editor moved on to another recording; nothing of this one to show
    } else if (raw.trim() === "cancelled") {
      $("ve-export-status").textContent = t("veExportCancelled");
    } else if (raw.includes("ffmpeg-missing")) {
      $("ve-export-status").textContent = t("recFfmpegMissingHint");
    } else if (raw.includes("export destination not recognized")) {
      $("ve-export-status").textContent = t("veExportDestRefused");
    } else {
      const { message, details } = parseFfmpegError(err, t);
      $("ve-export-status").textContent = message;
      showExportErrorDetails(details);
    }
  } finally {
    VE.exporting = false;
    exportRun = null;
    applyExportGate();
    $("ve-still").disabled = !VE.ffmpeg;
    $("ve-export-eta").textContent = "";
    // The editor moved on to another recording: its progress row is not ours to leave showing.
    if (!stillHere()) $("ve-export-progress-row").classList.add("hidden");
  }
}

export function videoKbps() {
  const base = EXPORT_KBPS[exportQuality()];
  if (base == null) return null;
  if (!VE.w || !VE.h) return base;
  // The output size is the crop, then the scale; the bitrate follows the linear size.
  const out = scaleTarget() || effectiveSize();
  const ratio = Math.sqrt((out.w * out.h) / (VE.w * VE.h));
  if (!(ratio < 1)) return base;
  // Fewer pixels need fewer bits; the floor keeps a 480p clip from going muddy.
  return Math.max(800, Math.round(base * ratio));
}

// ---------------------------------------------------------------- ffmpeg presence

export function noteFfmpeg(err) {
  if (!String(err).includes("ffmpeg-missing")) return;
  VE.ffmpeg = false;
  $("ve-ffmpeg-warn").classList.remove("hidden");
  $("ve-export-start").disabled = true;
  $("ve-export-clip").disabled = true;
  $("ve-still").disabled = true;
}
