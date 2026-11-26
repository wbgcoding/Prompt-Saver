use super::*;

#[derive(serde::Serialize)]
pub(crate) struct RecordingProbe {
    pub(crate) duration_ms: u64,
    pub(crate) width: u32,
    pub(crate) height: u32,
    pub(crate) fps: f64,
    pub(crate) has_audio: bool,
    pub(crate) has_mic_track: bool,
    pub(crate) mic_sidecar: Option<String>,
    // The lossless "-c copy" fast path only yields a valid mp4 when every mapped stream is a
    // codec mp4 can carry (a webm/VP9 source dragged in from elsewhere fails otherwise).
    pub(crate) stream_copy_safe: bool,
    // Whether the recording has a key-overlay sidecar (see keylog); the editor offers the keys
    // presets only then.
    pub(crate) has_keys_sidecar: bool,
    // Counter-clockwise quarter turns (0..3) the stored picture needs for display, the sense
    // ffmpeg's own autorotate uses. A `movie=` source in the export graph is not autorotated, so
    // the editor adds the matching transpose itself for an inserted clip or video overlay.
    pub(crate) rotation_quarters: u8,
}

// The text-overlay font list is built from SystemRoot (or windir), which Windows sets
// itself, so exports work when Windows is installed on another drive.
#[tauri::command]
pub(crate) fn windows_fonts_dir() -> String {
    let root = std::env::var("SystemRoot")
        .or_else(|_| std::env::var("windir"))
        .unwrap_or_else(|_| "C:\\Windows".to_string());
    format!("{}/Fonts", root.replace('\\', "/"))
}

#[tauri::command]
pub(crate) async fn probe_recording(app: AppHandle, path: String) -> Result<RecordingProbe, String> {
    // A network spelling is refused on its text, before is_file() would contact the host.
    if is_foreign_network_path(&path, &own_storage_dirs(&app, &app.state::<Db>())) {
        return Err("source-not-allowed".to_string());
    }
    let src = PathBuf::from(&path);
    if !src.is_file() {
        return Err("recording file not found".to_string());
    }
    let ffprobe = ffprobe_search_path(&app).ok_or_else(|| "ffmpeg-missing".to_string())?;
    tauri::async_runtime::spawn_blocking(move || probe_recording_blocking(&ffprobe, &src))
        .await
        .map_err(|e| e.to_string())?
}

// Checks one extra video source (an inserted overlay or section clip) before the user
// builds on it. A failure comes back as the same classified JSON envelope export_video
// uses, so the editor's ffErr* messages (see classify_ffmpeg_error) cover this path too.
#[tauri::command]
pub(crate) async fn probe_extra_video_source(app: AppHandle, path: String) -> Result<RecordingProbe, String> {
    // A network spelling is refused on its text, before is_file() would contact the host.
    if is_foreign_network_path(&path, &own_storage_dirs(&app, &app.state::<Db>())) {
        return Err("source-not-allowed".to_string());
    }
    let src = PathBuf::from(&path);
    if !src.is_file() {
        return Err(ffmpeg_error_json(FfmpegErrorKey::Missing, None, ""));
    }
    let ffprobe = ffprobe_search_path(&app).ok_or_else(|| "ffmpeg-missing".to_string())?;
    tauri::async_runtime::spawn_blocking(move || {
        probe_recording_blocking(&ffprobe, &src).map_err(|e| {
            if e == FFMPEG_TIMEOUT_ERR {
                e
            } else {
                ffmpeg_error_json(FfmpegErrorKey::Unreadable, None, &e)
            }
        })
    })
    .await
    .map_err(|e| e.to_string())?
}

pub(crate) fn parse_ffprobe_rate(s: &str) -> Option<f64> {
    let (num, den) = s.split_once('/')?;
    let num: f64 = num.parse().ok()?;
    let den: f64 = den.parse().ok()?;
    if den == 0.0 { None } else { Some(num / den) }
}

// Counter-clockwise quarter turns (0..3) the stored picture needs for display, read from the
// stream's display-matrix rotation (ffprobe reports it counter-clockwise, 90 = turn left) or the
// older `rotate` tag. A rotation that is not a multiple of 90 degrees is ignored, as ffmpeg does.
pub(crate) fn stream_rotation_quarters(video: &serde_json::Value) -> u8 {
    let side = video["side_data_list"]
        .as_array()
        .and_then(|l| l.iter().find_map(|d| d["rotation"].as_f64().or_else(|| d["rotation"].as_str()?.parse().ok())));
    // Only the display matrix counts: the bundled ffmpeg and the preview both ignore a bare
    // "rotate" tag, so honouring it here would turn a clip neither of them turns.
    let rot = side.unwrap_or(0.0);
    let quarter = (rot / 90.0).round() as i64;
    if (rot - quarter as f64 * 90.0).abs() < 1.0 { quarter.rem_euclid(4) as u8 } else { 0 }
}

// The size the picture has after the container's rotation is applied. ffmpeg's export graph and
// the preview both autorotate, so a portrait phone clip stored as 1920x1080 + rotate 90 must be
// reported as 1080x1920 or crop, overlay and clip coordinates land on transposed bounds.
pub(crate) fn stream_display_size(video: &serde_json::Value) -> (u32, u32) {
    let w = video["width"].as_u64().unwrap_or(0) as u32;
    let h = video["height"].as_u64().unwrap_or(0) as u32;
    if stream_rotation_quarters(video) % 2 == 1 { (h, w) } else { (w, h) }
}

pub(crate) fn probe_recording_blocking(ffprobe: &Path, src: &Path) -> Result<RecordingProbe, String> {
    use std::os::windows::process::CommandExt;
    let mut cmd = std::process::Command::new(ffprobe);
    cmd.args(["-v", "quiet", "-print_format", "json", "-show_format", "-show_streams"]).arg(src);
    cmd.creation_flags(CREATE_NO_WINDOW);
    cmd.stdin(std::process::Stdio::null());
    let output = output_in_job(&mut cmd, Duration::from_secs(30)).map_err(|e| tool_run_error("ffprobe", &e))?;
    if !output.status.success() {
        return Err("ffprobe failed to read the recording".to_string());
    }
    let json: serde_json::Value =
        serde_json::from_slice(&output.stdout).map_err(|e| format!("ffprobe output: {e}"))?;
    let duration_ms = json["format"]["duration"]
        .as_str()
        .and_then(|s| s.parse::<f64>().ok())
        .map(|s| (s * 1000.0) as u64)
        .unwrap_or(0);
    let streams = json["streams"].as_array().cloned().unwrap_or_default();
    let video = streams.iter().find(|s| s["codec_type"] == "video");
    let (width, height) = video.map(stream_display_size).unwrap_or((0, 0));
    let rotation_quarters = video.map(stream_rotation_quarters).unwrap_or(0);
    let fps = video
        .and_then(|v| v["avg_frame_rate"].as_str())
        .and_then(parse_ffprobe_rate)
        .filter(|f| *f > 0.0)
        .unwrap_or(30.0);
    let audio_count = streams.iter().filter(|s| s["codec_type"] == "audio").count();
    let sidecar = src.with_extension("mic.wav");
    let mic_sidecar = if audio_count < 2 && sidecar.is_file() {
        Some(sidecar.to_string_lossy().to_string())
    } else {
        None
    };
    let video_codec = video.and_then(|v| v["codec_name"].as_str()).unwrap_or("");
    let non_aac_audio =
        streams.iter().any(|s| s["codec_type"] == "audio" && s["codec_name"].as_str() != Some("aac"));
    let stream_copy_safe = matches!(video_codec, "h264" | "hevc") && !non_aac_audio;
    #[cfg(windows)]
    let has_keys_sidecar = sidecar_path(src, KEYS_SIDECAR_EXT).is_file();
    Ok(RecordingProbe {
        duration_ms,
        width,
        height,
        fps,
        has_audio: audio_count >= 1,
        has_mic_track: audio_count >= 2,
        mic_sidecar,
        stream_copy_safe,
        has_keys_sidecar,
        rotation_quarters,
    })
}

// The one place a key-sidecar JSON file becomes a KeySidecar, shared by the read command and
// the copy-safety check that runs before a sidecar follows its recording into an editor
// working copy, so both accept the same shape.
#[cfg(windows)]
pub(crate) fn parse_key_sidecar(data: &str) -> Option<keylog::KeySidecar> {
    // dec_str passes an old unsealed file through unchanged.
    serde_json::from_str(&dec_str(data)).ok()
}

// Reads through the same size cap the copy check uses, so an oversized or
// replaced file is refused instead of being read into memory whole.
#[cfg(windows)]
pub(crate) fn read_key_sidecar_at(sidecar: &Path) -> Option<keylog::KeySidecar> {
    let bytes = read_file_capped(sidecar, KEY_SIDECAR_MAX_COPY_BYTES).ok()?;
    parse_key_sidecar(std::str::from_utf8(&bytes).ok()?)
}

// The key-overlay editor's data fetch: a plain read of the sidecar JSON
// keylog::write_sidecar produced, or None when the recording never captured one (setting
// off, or older). A command like every other file access, never a direct filesystem call
// from the webview.
#[cfg(windows)]
#[tauri::command]
pub(crate) async fn read_key_sidecar(app: AppHandle, path: String) -> Option<keylog::KeySidecar> {
    // A network spelling is refused on its text, before the sidecar read would contact the host.
    if is_foreign_network_path(&path, &own_storage_dirs(&app, &app.state::<Db>())) {
        return None;
    }
    tauri::async_runtime::spawn_blocking(move || read_key_sidecar_at(&sidecar_path(Path::new(&path), KEYS_SIDECAR_EXT)))
        .await
        .ok()
        .flatten()
}

// Duration, width, height and size for a media attachment (file_path or icon_path),
// measured once when the attachment is set and stored on the Prompt, never on render. A
// still goes through the image crate, a video through ffprobe. Nothing returns an error: an
// unknown value is 0, which callers and the frontend treat as "show nothing".
pub(crate) fn probe_media_meta(ffprobe: Option<&Path>, path: &Path) -> (u64, u32, u32, u64) {
    let size = fs::metadata(path).map(|m| m.len()).unwrap_or(0);
    if let Ok(img) = image::image_dimensions(path) {
        return (0, img.0, img.1, size);
    }
    if let Some(ffprobe) = ffprobe {
        if let Ok(p) = probe_recording_blocking(ffprobe, path) {
            return (p.duration_ms, p.width, p.height, size);
        }
    }
    (0, 0, 0, size)
}

// Only the four media fields: a confidential entry's stored prompt carries ciphertext, and
// the window merges this answer over its decrypted copy.
#[derive(serde::Serialize)]
pub(crate) struct MediaMeta {
    media_duration_ms: u64,
    media_width: u32,
    media_height: u32,
    media_size_bytes: u64,
}

// The attachment a backfill would measure: only an entry whose media meta is still all zero,
// and its file before its icon. Asked twice (before and after the slow probe), so a result is
// written only to the entry state it was measured for.
pub(crate) fn media_backfill_target(p: &Prompt) -> Option<String> {
    if p.media_duration_ms != 0 || p.media_width != 0 || p.media_size_bytes != 0 {
        return None;
    }
    if !p.file_path.is_empty() {
        Some(p.file_path.clone())
    } else if !p.icon_path.is_empty() {
        Some(p.icon_path.clone())
    } else {
        None
    }
}

// One-time catch-up for an entry never measured or whose first measurement failed (source
// briefly locked, network drive asleep): called the first time such a row is shown, never
// during render. A no-op (Ok(None), nothing saved) when the entry already has a
// measurement, has no video or image attachment, or is still unreadable.
#[tauri::command]
pub(crate) async fn backfill_media_meta(app: AppHandle, state: State<'_, Db>, id: String) -> Result<Option<MediaMeta>, String> {
    let media_path = media_backfill_job(&lock(&state), &id);
    let Some(media_path) = media_path else { return Ok(None) };
    // Network paths are cleared where a file from outside enters (import, sync folder); one that is
    // still here was picked by the user, so a NAS attachment gets its meta like any other.
    let ffprobe = ffprobe_search_path(&app);
    let probed_path = media_path.clone();
    let (duration_ms, width, height, size) =
        tauri::async_runtime::spawn_blocking(move || probe_media_meta(ffprobe.as_deref(), Path::new(&probed_path)))
            .await
            .map_err(|e| e.to_string())?;
    let mut store = lock(&state);
    let updated = apply_media_backfill(&mut store, &id, &media_path, (duration_ms, width, height, size));
    if updated.is_some() {
        save_prompts(&app, &store);
    }
    Ok(updated)
}

// The file one entry's backfill would measure, or None when there is nothing to do. A path an
// import named and the user has not picked since is never probed.
pub(crate) fn media_backfill_job(store: &Store, id: &str) -> Option<String> {
    store
        .prompts
        .iter()
        .find(|p| p.id == id)
        .and_then(media_backfill_target)
        .filter(|path| !crate::asset_scope::path_untrusted(&store.settings, path))
}

// Every entry a backfill would measure, as (id, file).
pub(crate) fn media_backfill_jobs(store: &Store) -> Vec<(String, String)> {
    store.prompts.iter().filter_map(|p| media_backfill_job(store, &p.id).map(|path| (p.id.clone(), path))).collect()
}

// Writes a measurement onto its entry. The probe ran without the lock: the attachment may have
// been replaced (and measured anew) meanwhile, and then this result belongs to a file that is no
// longer the entry's. A measurement of all zeros is a file still unreadable: nothing changes.
pub(crate) fn apply_media_backfill(store: &mut Store, id: &str, media_path: &str, meta: (u64, u32, u32, u64)) -> Option<MediaMeta> {
    let (duration_ms, width, height, size) = meta;
    if duration_ms == 0 && width == 0 && size == 0 {
        return None;
    }
    let p = store.prompts.iter_mut().find(|p| p.id == id && media_backfill_target(p).as_deref() == Some(media_path))?;
    p.media_duration_ms = duration_ms;
    p.media_width = width;
    p.media_height = height;
    p.media_size_bytes = size;
    Some(MediaMeta {
        media_duration_ms: p.media_duration_ms,
        media_width: p.media_width,
        media_height: p.media_height,
        media_size_bytes: p.media_size_bytes,
    })
}
