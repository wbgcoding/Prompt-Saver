use super::*;

// Consolidates a recording's mic sidecar (see mic_sidecar_video_path and the recording
// engine's mic_wav_writer_loop) into a second AAC track, once, the first time the editor
// opens a recording that still has one. Non-fatal: on failure the video plays
// system-audio-only and the sidecar stays for a retry.
#[tauri::command]
pub(crate) async fn mux_mic_track(app: AppHandle, state: State<'_, Db>, video_path: String, sidecar_path: String) -> Result<(), String> {
    crate::require_capture_tools(&lock(&state).settings.ui_flags)?;
    let _job = VideoJob::claim()?;
    let video = PathBuf::from(&video_path);
    let sidecar = PathBuf::from(&sidecar_path);
    // Both paths are judged on their text first, so a share is never opened to find out whether
    // the file exists: a network spelling, then the sidecar being exactly this video's own.
    let own_dirs = own_storage_dirs(&app, &state);
    if is_foreign_network_path(&video_path, &own_dirs)
        || is_foreign_network_path(&sidecar_path, &own_dirs)
    {
        return Err("source-not-allowed".to_string());
    }
    if !is_own_mic_sidecar(&video, &sidecar) {
        return Err("source-not-picked".to_string());
    }
    // mux_mic_track_blocking replaces video in place and deletes sidecar on success, so both
    // must be proven to belong to this app first: the video one of our recordings, the sidecar
    // exactly that video's own mic capture. The editor's working copy of an opened file counts
    // too (its mic track is what that copy's sidecar is for).
    if !is_own_recording_source(&recording_source_dirs(&app, &state), &video) && !is_editor_work_copy(&video) {
        return Err("source-not-picked".to_string());
    }
    if !video.is_file() || !sidecar.is_file() {
        return Err("recording or mic sidecar not found".to_string());
    }
    let ffmpeg = ffmpeg_search_path().ok_or_else(|| "ffmpeg-missing".to_string())?;
    let audio_kbps = crate::rec_cmds::REC_AUDIO_KBPS;
    tauri::async_runtime::spawn_blocking(move || mux_mic_track_blocking(&ffmpeg, &video, &sidecar, audio_kbps))
        .await
        .map_err(|e| e.to_string())?
}

// How long the mic mux may run: ten minutes plus two minutes per GiB it has to copy, so a long
// recording on a slow disk is not killed halfway.
pub(crate) fn mux_timeout(total_bytes: u64) -> Duration {
    Duration::from_secs(600 + 120 * (total_bytes >> 30))
}

// The staged mux output wears the `.export-<pid>-<stamp>` shape, so the start-up sweep of the
// export journal (sweep_stale_exports) also removes it when the run died half way. It keeps the
// video's own extension: ffmpeg picks the container by it, and the staged file replaces the
// video under its name, so a converted webm or avi take must stay that container.
pub(crate) fn mux_staged_path(video: &Path, stamp: u128) -> PathBuf {
    let ext = video.extension().map(|e| e.to_string_lossy().to_ascii_lowercase()).unwrap_or_else(|| "mp4".to_string());
    video.with_file_name(format!(".export-{}-{}.{}", std::process::id(), stamp, ext))
}

// The codec of the added mic track, one the video's container can hold (the same pairs the
// conversion uses: opus for webm, mp3 for avi, aac otherwise).
pub(crate) fn mic_track_codec(video: &Path) -> &'static str {
    match video.extension().map(|e| e.to_string_lossy().to_ascii_lowercase()).as_deref() {
        Some("webm") => "libopus",
        Some("avi") => "libmp3lame",
        _ => "aac",
    }
}

pub(crate) fn mux_mic_track_blocking(ffmpeg: &Path, video: &Path, sidecar: &Path, audio_kbps: u32) -> Result<(), String> {
    use std::os::windows::process::CommandExt;
    let stamp = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
    let staged = mux_staged_path(video, stamp);
    let codec = mic_track_codec(video);
    let mut cmd = std::process::Command::new(ffmpeg);
    cmd.args(["-y", "-hide_banner", "-loglevel", "error", "-i"])
        .arg(video)
        .arg("-i")
        .arg(sidecar)
        .args(["-map", "0:v", "-map", "0:a?", "-map", "1:a", "-c:v", "copy", "-c:a:0", "copy", "-c:a:1", codec, "-b:a:1"])
        .arg(format!("{audio_kbps}k"))
        // The other codecs do not know the coder option.
        .args(if codec == "aac" { &crate::ffmpeg::AAC_ENCODER[2..] } else { &[] })
        // No -shortest: the mic writer can stop slightly before the video, and -shortest would
        // permanently truncate the video's tail to match. Without it the mic track just ends a
        // little early inside a video-length file.
        .arg(&staged);
    cmd.creation_flags(CREATE_NO_WINDOW);
    cmd.stdin(std::process::Stdio::null());
    cmd.stdout(std::process::Stdio::null());
    cmd.stderr(std::process::Stdio::piped());
    let timeout = mux_timeout(fs::metadata(video).map(|m| m.len()).unwrap_or(0) + fs::metadata(sidecar).map(|m| m.len()).unwrap_or(0));
    // Journaled like an export's staged file: a quit or crash during the mux leaves a
    // recording-sized hidden file that the next start removes.
    let journal = crate::ffmpeg::EXPORT_JOURNAL.get();
    if let Some(journal) = journal {
        crate::ffmpeg::export_journal_add(journal, &staged);
    }
    let forget_staged = || {
        if let Some(journal) = journal {
            crate::ffmpeg::export_journal_remove(journal, &staged);
        }
    };
    // A spawn error or the timeout leaves the partly written staged file behind.
    let output = output_in_job(&mut cmd, timeout).map_err(|e| {
        let _ = fs::remove_file(&staged);
        forget_staged();
        tool_run_error("ffmpeg", &e)
    })?;
    if !output.status.success() || !staged.is_file() {
        let _ = fs::remove_file(&staged);
        forget_staged();
        let tail: String =
            String::from_utf8_lossy(&output.stderr).chars().rev().take(800).collect::<Vec<_>>().into_iter().rev().collect();
        return Err(format!("mic track mux failed: {}", tail.trim()));
    }
    let renamed = fs::rename(&staged, video).map_err(|e| {
        let _ = fs::remove_file(&staged);
        format!("could not finalize the muxed file: {e}")
    });
    forget_staged();
    renamed?;
    let _ = fs::remove_file(sidecar);
    Ok(())
}
