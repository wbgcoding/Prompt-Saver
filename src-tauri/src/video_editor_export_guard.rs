use super::*;
use crate::video_graph::{build_graphs, EditOp, ExportGraphs, GraphSource};

// What the export does with the finished file itself, so an editor closed meanwhile loses neither step.
#[derive(serde::Deserialize, Default, Clone, Copy)]
#[serde(default, deny_unknown_fields)]
pub(crate) struct ExportAfter {
    pub(crate) clipboard: bool,
    pub(crate) tile: bool,
}

// Stream-copy trims use input seek and output duration so the picture can keep its packets.
// FFmpeg starts copying at the preceding keyframe and the MP4 edit list hides the lead-in.
#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct ExportRequest {
    pub(crate) src_path: String,
    pub(crate) dest_path: String,
    #[serde(default)]
    pub(crate) ops: Vec<EditOp>,
    #[serde(default)]
    pub(crate) source: GraphSource,
    pub(crate) lossless_copy: bool,
    #[serde(default)]
    pub(crate) copy_audio: CopyAudio,
    // "Lossless" picked as a re-encode quality tier, distinct from lossless_copy (the
    // stream-copy fast path). True whenever the quality dropdown is on "lossless", even when
    // another op (crop, overlay, ...) still forces a real re-encode.
    pub(crate) lossless_quality: bool,
    pub(crate) format: String,
    pub(crate) video_kbps: Option<u32>,
    pub(crate) trim_start_ms: Option<u64>,
    pub(crate) trim_end_ms: Option<u64>,
    // The finished export's expected length. Only export_video's progress wrapper reads it, to
    // turn "ms encoded so far" into the percent shown in the running-jobs list.
    pub(crate) total_ms: u64,
    // Chosen by the editor and handed back with every progress tick.
    #[serde(default)]
    pub(crate) run: String,
    #[serde(default)]
    pub(crate) after: ExportAfter,
    // The edits as a draft would hold them. None for a clipboard file, which saves no edits.
    #[serde(default)]
    pub(crate) draft: Option<String>,
}

impl ExportRequest {
    pub(crate) fn media_paths(&self) -> Vec<String> {
        let mut seen = std::collections::HashSet::new();
        self.ops.iter().filter_map(EditOp::media_path)
            .filter(|path| !path.is_empty() && seen.insert(*path))
            .map(str::to_owned).collect()
    }

    // The graph reads each section file on that file's own clock, so its start is measured first.
    // A file that cannot be read keeps zero and fails in the export itself.
    pub(crate) fn measure_sections(&mut self, ffmpeg: &Path) {
        for (path, start) in self.ops.iter_mut().filter_map(EditOp::clock_start_mut) {
            *start = probe_recording_blocking(ffmpeg, Path::new(path)).map_or(0.0, |probe| probe.start_secs);
        }
        for (path, length) in self.ops.iter_mut().filter_map(EditOp::pass_length_mut) {
            *length = probe_picture_secs(ffmpeg, Path::new(path)).unwrap_or(0.0);
        }
    }

    pub(crate) fn validated_graphs(&self, src: &Path, media_paths: &[String]) -> Result<ExportGraphs, String> {
        let graphs = match copy_plan(self) {
            CopyPlan::Plain | CopyPlan::FirstAudio => ExportGraphs::default(),
            CopyPlan::VideoCopyMix => ExportGraphs::copy_mix(),
            CopyPlan::Reencode => build_graphs(&self.source, &self.ops, &self.format, &windows_fonts_dir())?,
        };
        let fragments: Vec<_> = [graphs.video.as_deref(), graphs.audio.as_deref()].into_iter().flatten().collect();
        validate_export_request_graphs(src, media_paths, &fragments)?;
        // The palette pass runs as a script of its own.
        if let Some(palette) = graphs.palette.as_deref() {
            validate_export_request_graphs(src, media_paths, &[palette])?;
        }
        Ok(graphs)
    }
}

// What a stream-copy export does with the recording's audio tracks. A recording with a mic has
// two audio streams, and most players only play the first one.
#[derive(serde::Deserialize, Clone, Copy, Debug, Default, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub(crate) enum CopyAudio {
    // Every audio stream is copied as it is (a source with at most one track).
    #[default]
    All,
    // Only the first stream is kept: the mic is muted, so the other track would only be dead weight.
    First,
    // Both tracks are audible and mixed into one AAC stream.
    Mix,
}

// How export_video_blocking turns a request into ffmpeg arguments. Pure so each branch has a
// unit test.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum CopyPlan {
    // Filter graph and encoder, as for every edit that touches the picture.
    Reencode,
    // Picture and every audio stream copied untouched.
    Plain,
    // Picture and the first audio stream copied untouched.
    FirstAudio,
    // Picture copied, sound mixed down and encoded to AAC.
    VideoCopyMix,
}

pub(crate) fn copy_plan(req: &ExportRequest) -> CopyPlan {
    if !req.lossless_copy || !req.ops.is_empty() || req.format != "mp4" {
        return CopyPlan::Reencode;
    }
    match req.copy_audio {
        CopyAudio::Mix => CopyPlan::VideoCopyMix,
        CopyAudio::First => CopyPlan::FirstAudio,
        CopyAudio::All => CopyPlan::Plain,
    }
}

// Each export owns the generation number it was handed at start. Batch exports can run
// several generations at once, so cancellation is a set of cancelled generations rather than
// one slot; a finished job removes its own entry so the set stays small.
pub(crate) static VIDEO_EXPORT_GEN: AtomicU64 = AtomicU64::new(0);
// Bumped by every cancel-all (quit with running jobs). A batch notes it when it starts and
// stops queuing items once it changed, so no export begins after the cancel went out.
pub(crate) static EXPORTS_CANCEL_EPOCH: AtomicU64 = AtomicU64::new(0);
// The generation of the export the video editor itself has in flight (0 = none), so its
// Cancel hits exactly that one and not a batch export's.
pub(crate) static EDITOR_EXPORT_GEN: AtomicU64 = AtomicU64::new(0);
// A Stop that reached the backend while the editor's export had not registered its generation
// yet (it is still validating its request). The export consumes it right after registering and
// ends as cancelled; the editor clears a stale one before it starts the next export.
pub(crate) static EDITOR_CANCEL_PENDING: AtomicBool = AtomicBool::new(false);

pub(crate) fn video_export_cancelled() -> &'static Mutex<std::collections::HashSet<u64>> {
    use std::sync::OnceLock;
    static SET: OnceLock<Mutex<std::collections::HashSet<u64>>> = OnceLock::new();
    SET.get_or_init(|| Mutex::new(std::collections::HashSet::new()))
}

// The one folder exports may write into this session: the directory last picked in a folder
// dialog the backend ran itself. An export command never trusts a dest_path from the IPC
// call alone, since that call could be made with any argument.
pub(crate) static LAST_EXPORT_DEST_DIR: Mutex<Option<PathBuf>> = Mutex::new(None);

pub(crate) fn remember_export_dest_dir(dir: &Path) {
    if let Ok(canon) = fs::canonicalize(dir) {
        *LAST_EXPORT_DEST_DIR.lock().unwrap_or_else(|e| e.into_inner()) = Some(canon);
    }
}

// A bounded set of files this session's export_video calls wrote: the backend's proof that
// a path is one of its own outputs, so save_recording_as can move it without widening its
// "rec-" recording-folder rule (an export can land in any folder the destination gate
// authorized). The oldest entry is dropped at the cap, like PICKER_GRANTS above.
pub(crate) const EXPORT_OUTPUT_MAX: usize = 64;
pub(crate) static EXPORT_OUTPUTS: Mutex<Vec<PathBuf>> = Mutex::new(Vec::new());

pub(crate) fn remember_export_output(path: &Path) {
    let Ok(canon) = fs::canonicalize(path) else { return };
    let mut outputs = EXPORT_OUTPUTS.lock().unwrap_or_else(|e| e.into_inner());
    if outputs.len() >= EXPORT_OUTPUT_MAX {
        outputs.remove(0);
    }
    outputs.push(canon);
}

// A path as plain text for comparing a share spelling with the remembered outputs without
// opening it: either separator as a backslash, the verbatim `\\?\UNC\` form (what a canonical
// share path looks like) folded back to `\\`, no trailing separator, ASCII-lowercased.
pub(crate) fn export_output_text_key(raw: &str) -> String {
    let flat = raw.trim().replace('/', "\\");
    let flat = match flat.get(..8) {
        Some(head) if head.eq_ignore_ascii_case(r"\\?\UNC\") => format!(r"\\{}", &flat[8..]),
        _ => flat,
    };
    flat.trim_end_matches('\\').to_ascii_lowercase()
}

pub(crate) fn is_known_export_output(path: &Path) -> bool {
    // A share spelling is compared by text against what was remembered: resolving it first
    // would make Windows contact the named host before the answer is known.
    if crate::paths::is_network_path(&path.to_string_lossy()) {
        let key = export_output_text_key(&path.to_string_lossy());
        return EXPORT_OUTPUTS.lock().unwrap_or_else(|e| e.into_inner()).iter().any(|p| export_output_text_key(&p.to_string_lossy()) == key);
    }
    let Ok(canon) = fs::canonicalize(path) else { return false };
    EXPORT_OUTPUTS.lock().unwrap_or_else(|e| e.into_inner()).contains(&canon)
}

// Moves a file and carries its export-output proof over to the new path (dropping the old
// entry), so the same export can be moved again from where it landed.
pub(crate) fn move_tracked_export_output(src: &Path, dst: &Path) -> std::io::Result<()> {
    let old = if is_known_export_output(src) { fs::canonicalize(src).ok() } else { None };
    move_file(src, dst)?;
    if let Some(old) = old {
        EXPORT_OUTPUTS.lock().unwrap_or_else(|e| e.into_inner()).retain(|p| p != &old);
        remember_export_output(dst);
    }
    Ok(())
}

// The one gate both post-export buttons pass: a file this session exported (or moved after
// exporting), not a foreign network spelling, and no quote that could break the Explorer
// argument (Windows file names cannot hold one).
pub(crate) fn export_output_to_open(own_dirs: &[PathBuf], path: &str) -> Result<PathBuf, String> {
    let file = PathBuf::from(path);
    if path.contains('"') || is_foreign_network_path(path, own_dirs) || !file.is_file() || !is_known_export_output(&file) {
        return Err("export-not-found".to_string());
    }
    Ok(file)
}

// The gate of the reveal button: an export this session wrote, or the recording the result
// window shows while it sits in the capture folder or the recording folder (a fresh capture and
// a saved one). Any other file, a foreign share and a quote in the name are refused as for the
// open button; the recording stays limited to the app's own "rec-" files.
pub(crate) fn export_output_to_reveal(own_dirs: &[PathBuf], recording_dirs: &[PathBuf], path: &str) -> Result<PathBuf, String> {
    let file = PathBuf::from(path);
    if !path.contains('"') && is_own_recording_source(recording_dirs, &file) {
        return Ok(file);
    }
    export_output_to_open(own_dirs, path)
}

#[tauri::command(async)]
pub(crate) fn reveal_export_output(app: AppHandle, state: State<'_, Db>, path: String) -> Result<(), String> {
    use std::os::windows::process::CommandExt;
    let file = export_output_to_reveal(&own_storage_dirs(&app, &state), &recording_source_dirs(&app, &state), &path)?;
    // Shows the exported file selected in its folder. raw_arg keeps Explorer's own quoting, which the
    // normal argument escaping breaks for a path with spaces.
    std::process::Command::new(crate::webview2::windows_dir_exe("explorer.exe"))
        .raw_arg(format!("/select,\"{}\"", file.display()))
        .spawn()
        .map(|_| ())
        .map_err(|e| e.to_string())
}

#[tauri::command(async)]
pub(crate) fn open_export_output(app: AppHandle, state: State<'_, Db>, path: String) -> Result<(), String> {
    use windows::core::{HSTRING, PCWSTR};
    use windows::Win32::UI::Shell::ShellExecuteW;
    use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
    let file = export_output_to_open(&own_storage_dirs(&app, &state), &path)?;
    let code = unsafe { ShellExecuteW(None, &HSTRING::from("open"), &HSTRING::from(file.as_os_str()), PCWSTR::null(), PCWSTR::null(), SW_SHOWNORMAL) };
    let code = code.0 as isize;
    if code <= 32 {
        return Err(format!("could not open the file (ShellExecuteW code {code})"));
    }
    Ok(())
}

// What export_video remembers once ffmpeg finishes: the path export_video_blocking returned,
// not the requested dest_path, since reserve_unique_dest_path may have renamed the file to a
// sibling when that name was taken.
pub(crate) fn export_output_to_remember(result: &Result<String, String>) -> Option<PathBuf> {
    result.as_ref().ok().map(PathBuf::from)
}

// Windows reserved device names, matched case-insensitively against the stem before its
// first dot ("CON.take2" is as reserved as "CON"). Keep in sync with ui/exportName.js.
pub(crate) const EXPORT_RESERVED_STEMS: [&str; 22] = [
    "CON", "PRN", "AUX", "NUL", "COM1", "COM2", "COM3", "COM4", "COM5", "COM6", "COM7", "COM8", "COM9", "LPT1", "LPT2", "LPT3", "LPT4",
    "LPT5", "LPT6", "LPT7", "LPT8", "LPT9",
];

// A typed "File name" must stay one path segment: none of Windows' reserved filename
// characters, no "..", and not empty or "." alone. The frontend blocks this live; the same
// rule is re-applied to whatever dest_path arrives.
pub(crate) fn export_file_name_is_valid(name: &str) -> bool {
    let trimmed = name.trim();
    if trimmed.is_empty() || trimmed == "." || trimmed == ".." {
        return false;
    }
    // A ".." inside a longer name (e.g. "v1..2") cannot climb anywhere; only the exact "." and
    // ".." names are refused above.
    if trimmed.chars().any(|c| matches!(c, '\\' | '/' | ':' | '*' | '?' | '"' | '<' | '>' | '|') || (c as u32) < 0x20) {
        return false;
    }
    // A trailing dot survives the trim above and Windows silently drops it from the real file
    // name.
    if trimmed.ends_with('.') {
        return false;
    }
    let first_segment = trimmed.split('.').next().unwrap_or("").trim_end().to_ascii_uppercase();
    !EXPORT_RESERVED_STEMS.contains(&first_segment.as_str())
}

// A suggested file name from free text (a theme name, say): characters Windows does not
// allow become "-", and a result the validator above refuses falls back to `fallback`.
pub(crate) fn export_file_name_from(name: &str, fallback: &str) -> String {
    let cleaned: String = name
        .chars()
        .map(|c| if matches!(c, '\\' | '/' | ':' | '*' | '?' | '"' | '<' | '>' | '|') || (c as u32) < 0x20 { '-' } else { c })
        .collect();
    let cleaned = cleaned.trim().trim_end_matches('.').trim_end().to_string();
    if export_file_name_is_valid(&cleaned) { cleaned } else { fallback.to_string() }
}

// The text gate for the paths of an export request other than its source: the destination and
// every media file. Decided on text alone and before any fs call, so a refused UNC spelling
// never makes this machine contact a host.
pub(crate) fn export_request_paths_refused(own_dirs: &[PathBuf], dest_path: &str, media_paths: &[String]) -> bool {
    export_request_refusal(own_dirs, dest_path, media_paths).is_some()
}

// The error text for the refused path: a destination keeps the folder-picker retry, while a
// media file on another computer says so instead of sending the user to pick a folder.
pub(crate) fn export_request_refusal(own_dirs: &[PathBuf], dest_path: &str, media_paths: &[String]) -> Option<&'static str> {
    if is_foreign_network_path(dest_path, own_dirs) {
        Some("export destination not recognized")
    } else if media_paths.iter().any(|m| is_foreign_network_path(m, own_dirs)) {
        Some("source-not-allowed")
    } else {
        None
    }
}

// The file the export writes is named by the destination alone, while ffmpeg encodes to the
// requested format. A destination ending in another extension (or none) would hold a file whose
// content does not match its name, so the extension must equal the format. The editor always
// sends it that way.
pub(crate) fn export_dest_ext_matches_format(dest: &Path, format: &str) -> bool {
    dest.extension().and_then(|e| e.to_str()).is_some_and(|e| e.eq_ignore_ascii_case(format))
}

// Exporting a file over itself would have ffmpeg read and overwrite one file, so it is
// refused rather than left to reserve_unique_dest_path. dest need not exist, so only its
// parent is canonicalized; names compare case-insensitively, as Windows does.
pub(crate) fn export_dest_is_same_as_src(dest: &Path, src: &Path) -> bool {
    let Ok(src_canon) = fs::canonicalize(src) else { return false };
    let dest_parent = dest.parent().unwrap_or_else(|| Path::new("."));
    let Ok(dest_parent_canon) = fs::canonicalize(dest_parent) else { return false };
    let Some(dest_name) = dest.file_name() else { return false };
    let combined = dest_parent_canon.join(dest_name);
    combined.to_string_lossy().eq_ignore_ascii_case(&src_canon.to_string_lossy())
}

// The destination checks the single export applies, for one batch item: a valid file name
// and a target that is not the source itself (ffmpeg would overwrite the file it reads).
pub(crate) fn export_dest_is_usable(dest: &Path, src: &Path) -> bool {
    dest.file_name().and_then(|n| n.to_str()).is_some_and(export_file_name_is_valid) && !export_dest_is_same_as_src(dest, src)
}

// Whether dest's folder is one this session may export into: the folder from the last save
// dialog the backend ran, the standing videoExportDir preference, or the source file's own
// folder, but only when that source already lives in a folder the app controls (recording
// folder or configured export folder). Without that restriction an IPC-supplied src_path
// naming any file would authorize its parent as a destination. Everything is compared
// canonicalized so relative segments or letter case cannot step outside the picked folder.
// Split from export_dest_dir_is_authorized so the decision is a plain function of paths and
// testable without a running app.
pub(crate) fn export_dest_dir_is_authorized_against(
    dest: &Path,
    src: &Path,
    last_picked: Option<&Path>,
    configured_dir: Option<&str>,
    trusted_src_dirs: &[PathBuf],
    own_temp_dir: Option<&Path>,
) -> bool {
    let Some(dest_dir) = dest.parent() else { return false };
    let Ok(canon_dest_dir) = fs::canonicalize(dest_dir) else { return false };
    // The app's own temp folder, where clip_export_path writes the file a "copy to clipboard"
    // export produces.
    if own_temp_dir.is_some_and(|t| fs::canonicalize(t).is_ok_and(|c| c == canon_dest_dir)) {
        return true;
    }
    if let Some(picked) = last_picked {
        if fs::canonicalize(picked).is_ok_and(|c| c == canon_dest_dir) {
            return true;
        }
    }
    let canon_export_dir = configured_dir.filter(|c| !c.is_empty()).and_then(|c| fs::canonicalize(c).ok());
    if let Some(cfg) = &canon_export_dir {
        if *cfg == canon_dest_dir {
            return true;
        }
    }
    if let Some(src_dir) = src.parent() {
        if let Ok(canon_src_dir) = fs::canonicalize(src_dir) {
            if canon_src_dir == canon_dest_dir {
                let src_is_trusted = trusted_src_dirs.iter().any(|d| fs::canonicalize(d).is_ok_and(|c| c == canon_src_dir))
                    || canon_export_dir.is_some_and(|c| c == canon_src_dir);
                if src_is_trusted {
                    return true;
                }
            }
        }
    }
    false
}

pub(crate) fn export_dest_dir_is_authorized(app: &AppHandle, state: &State<'_, Db>, dest: &Path, src: &Path) -> bool {
    export_dest_rules(app, state).allows(dest, src)
}

// What the folder decision rests on, read at one moment.
pub(crate) struct ExportDestRules {
    pub(crate) last_picked: Option<PathBuf>,
    pub(crate) configured: Option<String>,
    pub(crate) trusted_src_dirs: Vec<PathBuf>,
    pub(crate) own_temp_dir: PathBuf,
}

impl ExportDestRules {
    pub(crate) fn allows(&self, dest: &Path, src: &Path) -> bool {
        export_dest_dir_is_authorized_against(
            dest,
            src,
            self.last_picked.as_deref(),
            self.configured.as_deref(),
            &self.trusted_src_dirs,
            Some(&self.own_temp_dir),
        )
    }
}

pub(crate) fn export_dest_rules(app: &AppHandle, state: &State<'_, Db>) -> ExportDestRules {
    let last_picked = LAST_EXPORT_DEST_DIR.lock().unwrap_or_else(|e| e.into_inner()).clone();
    let configured = lock(state).settings.ui_texts.get("videoExportDir").cloned();
    // A fresh capture still sits in <data>/recordings when the editor opens it, so that folder
    // counts as a recording folder here.
    let trusted_src_dirs = recording_source_dirs(app, state);
    let own_temp_dir = std::env::temp_dir().join(brand::TEMP_DIR);
    ExportDestRules { last_picked, configured, trusted_src_dirs, own_temp_dir }
}

// The editor's Cancel: cancels the export the editor itself started, never a batch job that
// reserved a later generation. With no export registered yet the Stop is kept as pending, so an
// export that is still starting up ends as soon as it registers. The pending mark is set before
// the generation is read: a start-up that registers in between consumes it, one that registered
// before is cancelled directly.
pub(crate) fn cancel_editor_export_in(editor_gen: &AtomicU64, pending: &AtomicBool) {
    pending.store(true, Ordering::SeqCst);
    let gen = editor_gen.load(Ordering::SeqCst);
    if gen != 0 {
        video_export_cancelled().lock().unwrap_or_else(|e| e.into_inner()).insert(gen);
        pending.store(false, Ordering::SeqCst);
    }
}

// The editor's export registers its generation here; a Stop that arrived earlier cancels it.
pub(crate) fn register_editor_export_in(editor_gen: &AtomicU64, pending: &AtomicBool, my_gen: u64) {
    editor_gen.store(my_gen, Ordering::SeqCst);
    if pending.swap(false, Ordering::SeqCst) {
        video_export_cancelled().lock().unwrap_or_else(|e| e.into_inner()).insert(my_gen);
    }
}

#[tauri::command]
pub(crate) fn cancel_export() {
    cancel_editor_export_in(&EDITOR_EXPORT_GEN, &EDITOR_CANCEL_PENDING);
}

// Drops a Stop left over from an earlier run (one that found nothing to cancel). The editor
// awaits this before it sends the export, so it never clears a Stop already in flight with it.
pub(crate) fn clear_editor_cancel_in(pending: &AtomicBool) {
    pending.store(false, Ordering::SeqCst);
}

#[tauri::command]
pub(crate) fn clear_export_cancel() {
    clear_editor_cancel_in(&EDITOR_CANCEL_PENDING);
}

// Per-row cancel of the batch list: targets one job by the generation in its bg-ops id
// ("export-<gen>") and leaves the rest running.
#[tauri::command]
pub(crate) fn cancel_export_job(generation: u64) {
    video_export_cancelled().lock().unwrap_or_else(|e| e.into_inner()).insert(generation);
}

// Global cancel (app quit, cancel_all_bg_ops) stops every export in flight, not just the
// current one: a batch can have several generations running, found by scanning the bg-ops
// registry for running "export" rows. The current generation is added directly in case its
// row is not written yet.
pub(crate) fn cancel_all_exports() {
    EXPORTS_CANCEL_EPOCH.fetch_add(1, Ordering::SeqCst);
    let running_gens: Vec<u64> = bg_ops()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .iter()
        .filter(|(_, op)| op.kind == "export" && matches!(op.phase, OpPhase::Running(_) | OpPhase::Indeterminate))
        .filter_map(|(id, _)| id.strip_prefix("export-").and_then(|s| s.parse::<u64>().ok()))
        .collect();
    let mut cancelled = video_export_cancelled().lock().unwrap_or_else(|e| e.into_inner());
    cancelled.insert(VIDEO_EXPORT_GEN.load(Ordering::SeqCst));
    for gen in running_gens {
        cancelled.insert(gen);
    }
}
