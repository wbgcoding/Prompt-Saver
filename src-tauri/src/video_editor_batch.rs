use super::*;
use crate::video_graph::{path_arg, ExportGraphs};

#[derive(serde::Deserialize)]
pub(crate) struct BatchExportItem {
    pub(crate) src_path: String,
    pub(crate) dest_path: String,
    pub(crate) total_ms: u64,
}

#[derive(serde::Serialize)]
pub(crate) struct BatchExportResult {
    pub(crate) ok: usize,
    pub(crate) failed: usize,
}

// One batch item's outcome: a missing source is rejected as export_video rejects it,
// otherwise it runs through export_video_blocking. AppHandle-free so a test can prove three
// sources give three files and one broken source does not stop the others. my_gen is
// reserved by the caller so its bg-ops row can be registered before the job starts.
#[allow(clippy::too_many_arguments)]
pub(crate) fn run_batch_job_blocking(
    ffmpeg: &Path, src_path: &str, dest_path: &str, total_ms: u64, format: &str, lossless_quality: bool, video_kbps: Option<u32>, my_gen: u64,
    on_progress: impl FnMut(u32),
) -> Result<String, String> {
    let src = PathBuf::from(src_path);
    if !src.is_file() {
        return Err(ffmpeg_error_json(FfmpegErrorKey::Missing, None, ""));
    }
    let dst = PathBuf::from(dest_path);
    // A whole-recording export still carries the microphone, mixed into one stream as the
    // editor's own copy does, because most players only play the first audio track.
    // A GIF has no sound; its picture takes the editor's size and rate limits and its own palette.
    let graphs = if format == "gif" {
        crate::video_graph::plain_gif_graphs()
    } else {
        ExportGraphs { audio: batch_mic_graph(count_audio_streams(ffmpeg, &src)?, &src), ..Default::default() }
    };
    let req = ExportRequest {
        draft: None,
        src_path: src_path.to_string(),
        dest_path: dest_path.to_string(),
        ops: Vec::new(),
        source: Default::default(),
        lossless_copy: false,
        copy_audio: CopyAudio::All,
        lossless_quality,
        format: format.to_string(),
        video_kbps,
        trim_start_ms: None,
        trim_end_ms: None,
        total_ms: total_ms.max(1),
        run: String::new(),
        after: Default::default(),
    };
    let result = export_video_blocking(ffmpeg, &src, &dst, &req, &graphs, my_gen, on_progress);
    video_export_cancelled().lock().unwrap_or_else(|e| e.into_inner()).remove(&my_gen);
    result
}

// Counts the audio streams of a file from ffmpeg's own stream listing, so the batch needs no
// ffprobe. A listing that cannot be run or read in time is an error, never "no audio track".
// The exit code says nothing: ffmpeg without an output always fails.
pub(crate) fn count_audio_streams(ffmpeg: &Path, src: &Path) -> Result<usize, String> {
    use std::os::windows::process::CommandExt;
    let mut cmd = std::process::Command::new(ffmpeg);
    cmd.args(["-hide_banner", "-i"]).arg(src);
    cmd.creation_flags(CREATE_NO_WINDOW);
    cmd.stdin(std::process::Stdio::null());
    cmd.stdout(std::process::Stdio::null());
    cmd.stderr(std::process::Stdio::piped());
    let output = output_in_job(&mut cmd, Duration::from_secs(30)).map_err(|e| tool_run_error("ffmpeg", &e))?;
    Ok(count_audio_lines(&String::from_utf8_lossy(&output.stderr)))
}

pub(crate) fn count_audio_lines(listing: &str) -> usize {
    listing.lines().filter(|l| l.trim_start().starts_with("Stream #") && l.contains(": Audio:")).count()
}

// The audio graph of a batch item: the video's two tracks, or its one track plus the mic that
// still sits in the recording's sidecar, mixed into [aout]. None leaves the audio as it is (no
// mic anywhere). Only this recording's own sidecar is taken.
pub(crate) fn batch_mic_graph(audio_streams: usize, src: &Path) -> Option<String> {
    if audio_streams >= 2 {
        return ExportGraphs::copy_mix().audio;
    }
    let sidecar = src.with_extension("mic.wav");
    if !sidecar.is_file() || !is_own_mic_sidecar(src, &sidecar) {
        return None;
    }
    let path = path_arg(&sidecar.to_string_lossy());
    Some(match audio_streams {
        0 => format!("amovie='{path}'[bmic];[bmic]anull[aout]"),
        _ => format!("amovie='{path}'[bmic];[0:a:0][bmic]amix=inputs=2:normalize=0[aout]"),
    })
}

pub(crate) type ExportJoinHandle =tauri::async_runtime::JoinHandle<Result<String, String>>;

// Awaits one in-flight export and records its outcome in the bg-ops registry; shared by the
// concurrency loop and the final drain. Some(true) finished, Some(false) failed, None was
// cancelled by the user (neither a success nor a failure, as in export_video).
pub(crate) async fn await_batch_export(handle: ExportJoinHandle, id: String, generation: u64, app: AppHandle) -> Result<Option<bool>, String> {
    // A panicked export task fails that one item like any encode error does; the
    // rest of the batch still runs and the item's row does not stay "running".
    let res = handle.await.unwrap_or_else(|e| Err(e.to_string()));
    let ok = match &res {
        Ok(path) => {
            crate::prompts::mark_saved_export(&data_dir(&app), Path::new(path));
            push_bg_op(&app, &id, "export", "done", None, None);
            Some(true)
        }
        Err(e) if e == "cancelled" => {
            push_bg_op(&app, &id, "export", "cancelled", None, None);
            None
        }
        Err(_) => {
            push_bg_op(&app, &id, "export", "error", None, None);
            Some(false)
        }
    };
    video_export_cancelled().lock().unwrap_or_else(|e| e.into_inner()).remove(&generation);
    Ok(ok)
}

// How many recordings a batch export encodes at once.
pub(crate) const EXPORT_PARALLEL: usize = 1;

// One format/quality/target choice from the batch dialog, applied to every selected
// recording with a concurrency window of EXPORT_PARALLEL. ffmpeg decoding is heavy enough
// that four parallel encodes make a normal machine unpleasant. A source that fails to open
// or an encode that fails only counts against that file; the rest of the batch still runs.
#[tauri::command]
pub(crate) async fn export_recordings_batch(
    app: AppHandle,
    state: State<'_, Db>,
    items: Vec<BatchExportItem>,
    format: String,
    lossless_quality: bool,
    video_kbps: Option<u32>,
) -> Result<BatchExportResult, String> {
    crate::require_capture_tools_for(&app)?;
    if !is_video_format(&format) {
        return Err("unsupported format".to_string());
    }
    let _job = VideoJob::claim()?;
    let ffmpeg = ffmpeg_search_path().ok_or_else(|| "ffmpeg-missing".to_string())?;
    let parallel = EXPORT_PARALLEL;

    let mut ok = 0usize;
    let mut failed = 0usize;
    let mut in_flight: std::collections::VecDeque<(ExportJoinHandle, String, u64, AppHandle)> = std::collections::VecDeque::new();
    // The batch dialog lists only this app's own recordings, so nothing else may
    // be handed to ffmpeg through it.
    let allowed_sources = recording_source_dirs(&app, &state);
    let own_dirs = own_storage_dirs(&app, &state);
    let cancel_epoch = EXPORTS_CANCEL_EPOCH.load(Ordering::SeqCst);
    // Taken once: a folder picked elsewhere while the batch runs must not refuse the later items.
    let dest_rules = export_dest_rules(&app, &state);

    for item in items {
        if in_flight.len() >= parallel {
            let (handle, id, generation, job_app) = in_flight.pop_front().unwrap();
            match await_batch_export(handle, id, generation, job_app).await? {
                Some(true) => ok += 1,
                Some(false) => failed += 1,
                None => {}
            }
        }
        // A quit that cancelled the running jobs must not see the next item start.
        if EXPORTS_CANCEL_EPOCH.load(Ordering::SeqCst) != cancel_epoch {
            break;
        }
        let item_src = PathBuf::from(&item.src_path);
        // is_own_recording_source decides on the text before it touches the file system.
        if !is_own_recording_source(&allowed_sources, &item_src) || export_request_paths_refused(&own_dirs, &item.dest_path, &[]) {
            failed += 1;
            continue;
        }
        if !export_dest_is_usable(&PathBuf::from(&item.dest_path), &item_src) || !export_dest_ext_matches_format(Path::new(&item.dest_path), &format) {
            failed += 1;
            continue;
        }
        if !dest_rules.allows(&PathBuf::from(&item.dest_path), &item_src) {
            failed += 1;
            continue;
        }
        // Reserved up front so the bg-ops "running" row appears the instant the job is queued,
        // before its spawn_blocking thread is scheduled.
        let my_gen = VIDEO_EXPORT_GEN.fetch_add(1, Ordering::SeqCst) + 1;
        let id = format!("export-{my_gen}");
        let target = item.dest_path.clone();
        let total_ms = item.total_ms.max(1);
        let ffmpeg_job = ffmpeg.clone();
        let src_path = item.src_path.clone();
        let dest_path = item.dest_path.clone();
        let format_job = format.clone();
        let progress_app = app.clone();
        let progress_target = target.clone();
        let progress_id = id.clone();
        push_bg_op(&app, &id, "export", "running", Some(0), Some(target));
        let handle = tauri::async_runtime::spawn_blocking(move || {
            run_batch_job_blocking(&ffmpeg_job, &src_path, &dest_path, total_ms, &format_job, lossless_quality, video_kbps, my_gen, move |ms| {
                let pct = ((ms as u64 * 100) / total_ms).min(100) as u32;
                push_bg_op(&progress_app, &progress_id, "export", "running", Some(pct), Some(progress_target.clone()));
            })
        });
        in_flight.push_back((handle, id, my_gen, app.clone()));
    }
    while let Some((handle, id, generation, job_app)) = in_flight.pop_front() {
        match await_batch_export(handle, id, generation, job_app).await? {
            Some(true) => ok += 1,
            Some(false) => failed += 1,
            None => {}
        }
    }
    Ok(BatchExportResult { ok, failed })
}

// ---------- Export size estimate: "roughly this big" in the format's own hint ----------
