use super::*;

#[derive(serde::Serialize)]
pub(crate) struct RecordingProbe {
    pub(crate) duration_ms: u64,
    pub(crate) width: u32,
    pub(crate) height: u32,
    pub(crate) fps: f64,
    pub(crate) has_audio: bool,
    // Where the file's clock begins, in seconds; not every container starts at zero.
    #[serde(skip)]
    pub(crate) start_secs: f64,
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
    // the export adds the matching transpose for an inserted clip or video overlay.
    pub(crate) rotation_quarters: u8,
    // Width and height of one pixel, only when it is not square (some foreign videos).
    pub(crate) sar: Option<(u32, u32)>,
}

// The text-overlay font list is built from SystemRoot (or windir), which Windows sets
// itself, so exports work when Windows is installed on another drive.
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
    let ffmpeg = ffmpeg_search_path().ok_or_else(|| "ffmpeg-missing".to_string())?;
    tauri::async_runtime::spawn_blocking(move || probe_recording_blocking(&ffmpeg, &src))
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
    let ffmpeg = ffmpeg_search_path().ok_or_else(|| "ffmpeg-missing".to_string())?;
    tauri::async_runtime::spawn_blocking(move || {
        probe_recording_blocking(&ffmpeg, &src).map_err(|e| {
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

fn ffmpeg_duration_ms(time: &str) -> Option<u64> {
    let (hours, rest) = time.split_once(':')?;
    let (minutes, seconds) = rest.split_once(':')?;
    let hours: u64 = hours.parse().ok()?;
    let minutes: u64 = minutes.parse().ok()?;
    let seconds: f64 = seconds.parse().ok()?;
    if minutes >= 60 || !(0.0..60.0).contains(&seconds) {
        return None;
    }
    hours.checked_mul(3_600_000)?.checked_add(minutes * 60_000 + (seconds * 1000.0).round() as u64)
}

fn rotation_quarters(rot: f64) -> u8 {
    let quarter = (rot / 90.0).round() as i64;
    if (rot - quarter as f64 * 90.0).abs() < 1.0 { quarter.rem_euclid(4) as u8 } else { 0 }
}

fn ffmpeg_stream_size(field: &str) -> Option<(u32, u32)> {
    let (width, height) = field.split_whitespace().next()?.split_once('x')?;
    let (width, height) = (width.parse().ok()?, height.parse().ok()?);
    (width > 0 && height > 0).then_some((width, height))
}

// The first one names the codec's value, a later one the container's, which ffmpeg applies.
fn ffmpeg_sample_aspect(field: &str) -> Option<(u32, u32)> {
    let (num, den) = field.split_once("SAR ")?.1.split(' ').next()?.split_once(':')?;
    let (num, den) = (num.parse().ok()?, den.parse().ok()?);
    (num > 0 && den > 0).then_some((num, den))
}

// The rate the export graph forces the picture to. "fps" is the average over the whole length: a
// screen recording writes a frame only when the screen changes, so the average of a mostly still
// one would turn its moving parts into a slide show. "tbr" is the rate its frames are spaced at.
fn frame_rate(average: Option<f64>, base: Option<f64>) -> f64 {
    match (average, base.map(|rate| rate.min(60.0))) {
        (Some(average), Some(base)) => average.max(base),
        (average, base) => average.or(base).unwrap_or(30.0),
    }
}

pub(crate) fn parse_ffmpeg_probe(stderr: &str) -> Option<RecordingProbe> {
    // With no output argument, ffmpeg stops after reading the input header and reports
    // this diagnostic even on a successful read. No frames need to be decoded.
    if stderr.lines().last()? != "At least one output file must be specified" {
        return None;
    }
    let mut lines = stderr.lines();
    lines.find(|line| line.starts_with("Input #0, "))?;
    let mut probe = RecordingProbe {
        duration_ms: 0,
        width: 0,
        height: 0,
        fps: 30.0,
        has_audio: false,
        start_secs: 0.0,
        has_mic_track: false,
        mic_sidecar: None,
        stream_copy_safe: false,
        has_keys_sidecar: false,
        rotation_quarters: 0,
        sar: None,
    };
    let mut video_found = false;
    let mut first_video = false;
    let mut non_aac_audio = false;
    for line in lines {
        if let Some(time) = line.strip_prefix("  Duration: ").and_then(|s| s.split(',').next()) {
            probe.duration_ms = ffmpeg_duration_ms(time).unwrap_or(0);
            probe.start_secs = line.split_once(", start: ").and_then(|(_, rest)| rest.split(',').next()?.parse().ok()).unwrap_or(0.0);
        } else if let Some((_, stream)) = line.strip_prefix("  Stream #0:").and_then(|s| s.split_once(": ")) {
            first_video = false;
            if let Some(video) = stream.strip_prefix("Video: ").filter(|_| !video_found) {
                first_video = true;
                video_found = true;
                let fields = video.split(',').map(str::trim);
                (probe.width, probe.height) = fields.clone().find_map(ffmpeg_stream_size).unwrap_or((0, 0));
                probe.sar = fields.clone().filter_map(ffmpeg_sample_aspect).next_back().filter(|(num, den)| num != den);
                let rate = |unit: &str| {
                    fields.clone()
                        .filter_map(|field| field.strip_suffix(unit)?.parse::<f64>().ok())
                        .find(|rate| rate.is_finite() && *rate > 0.0)
                };
                probe.fps = frame_rate(rate(" fps"), rate(" tbr"));
                probe.stream_copy_safe = matches!(video.split([' ', ',']).next(), Some("h264" | "hevc"));
            } else if let Some(audio) = stream.strip_prefix("Audio: ") {
                probe.has_mic_track = probe.has_audio;
                probe.has_audio = true;
                non_aac_audio |= audio.split([' ', ',']).next() != Some("aac");
            }
        } else if first_video {
            // A bare rotate tag does not affect FFmpeg autorotation or the preview.
            let line = line.trim_ascii_start();
            let rotation = line
                .strip_prefix("Display Matrix: rotation of ")
                .or_else(|| line.strip_prefix("displaymatrix: rotation of "));
            if let Some(degrees) = rotation.and_then(|s| s.strip_suffix(" degrees")).and_then(|s| s.parse().ok()) {
                probe.rotation_quarters = rotation_quarters(degrees);
            }
        }
    }
    if probe.rotation_quarters % 2 == 1 {
        (probe.width, probe.height) = (probe.height, probe.width);
        probe.sar = probe.sar.map(|(num, den)| (den, num));
    }
    probe.stream_copy_safe &= !non_aac_audio;
    (video_found || probe.has_audio).then_some(probe)
}

pub(crate) fn probe_recording_blocking(ffmpeg: &Path, src: &Path) -> Result<RecordingProbe, String> {
    use std::os::windows::process::CommandExt;
    let mut cmd = std::process::Command::new(ffmpeg);
    cmd.args(["-hide_banner", "-nostdin", "-loglevel", "info", "-protocol_whitelist", "file", "-i"]).arg(src);
    cmd.env("AV_LOG_FORCE_NOCOLOR", "1").env_remove("AV_LOG_FORCE_COLOR").env_remove("FFREPORT");
    cmd.creation_flags(CREATE_NO_WINDOW);
    cmd.stdin(std::process::Stdio::null());
    let output = output_in_job(&mut cmd, Duration::from_secs(30)).map_err(|e| tool_run_error("ffmpeg", &e))?;
    let mut probe = parse_ffmpeg_probe(&String::from_utf8_lossy(&output.stderr))
        .ok_or_else(|| "could not read the recording".to_string())?;
    fill_missing_length(&mut probe, || probe_picture_secs(ffmpeg, src));
    let sidecar = src.with_extension("mic.wav");
    if !probe.has_mic_track && sidecar.is_file() {
        probe.mic_sidecar = Some(sidecar.to_string_lossy().to_string());
    }
    probe.has_keys_sidecar = sidecar_path(src, KEYS_SIDECAR_EXT).is_file();
    Ok(probe)
}

// A camera take is written while it runs and its head never learns the length. It is then taken from
// where the picture ends; a known length costs no second read.
pub(crate) fn fill_missing_length(probe: &mut RecordingProbe, picture_end: impl FnOnce() -> Option<f64>) {
    if probe.duration_ms > 0 || probe.width == 0 {
        return;
    }
    let secs = picture_end().map_or(0.0, |end| end - probe.start_secs);
    probe.duration_ms = (secs.max(0.0) * 1000.0).round() as u64;
}

// Where the picture of a file ends on the file's own clock, in seconds. The packets are only
// read, not decoded.
pub(crate) fn probe_picture_secs(ffmpeg: &Path, src: &Path) -> Option<f64> {
    use std::os::windows::process::CommandExt;
    let mut cmd = std::process::Command::new(ffmpeg);
    cmd.args(["-hide_banner", "-nostdin", "-loglevel", "error", "-protocol_whitelist", "file", "-i"]).arg(src);
    cmd.args(["-map", "0:v:0", "-c", "copy", "-f", "framecrc", "-"]);
    cmd.env_remove("FFREPORT");
    cmd.creation_flags(CREATE_NO_WINDOW);
    cmd.stdin(std::process::Stdio::null());
    let output = output_in_job(&mut cmd, Duration::from_secs(30)).ok().filter(|output| output.status.success())?;
    parse_picture_end(&String::from_utf8_lossy(&output.stdout))
}

// framecrc lists one packet per line (stream, dts, pts, duration, ...) under a "#tb 0: 1/90000"
// head. Packets come in decoding order, and some containers give them no duration.
fn parse_picture_end(listing: &str) -> Option<f64> {
    let (num, den) = listing.lines().find_map(|line| line.strip_prefix("#tb 0: "))?.trim().split_once('/')?;
    let tick = num.parse::<f64>().ok()? / den.parse::<f64>().ok()?;
    let mut packets: Vec<(i64, i64)> = listing.lines().filter(|line| !line.starts_with('#')).filter_map(|line| {
        let mut fields = line.split(',').skip(2).map(str::trim);
        Some((fields.next()?.parse().ok()?, fields.next()?.parse().ok()?))
    }).collect();
    packets.sort_unstable();
    let &(last, duration) = packets.last()?;
    let step = if duration > 0 { duration } else { packets.iter().rev().nth(1).map_or(0, |&(before, _)| last - before) };
    let end = (last + step) as f64 * tick;
    (end > 0.0).then_some(end)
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
// still goes through the image crate, a video through ffmpeg. Nothing returns an error: an
// unknown value is 0, which callers and the frontend treat as "show nothing".
pub(crate) fn probe_media_meta(ffmpeg: Option<&Path>, path: &Path) -> (u64, u32, u32, u64) {
    let size = fs::metadata(path).map(|m| m.len()).unwrap_or(0);
    if let Ok(img) = image::image_dimensions(path) {
        return (0, img.0, img.1, size);
    }
    if let Some(ffmpeg) = ffmpeg {
        if let Ok(p) = probe_recording_blocking(ffmpeg, path) {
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

// A video's size can already be known from saving the attachment while ffmpeg was missing.
// Check again after probing so a result only updates the attachment it measured.
pub(crate) fn media_backfill_target(p: &Prompt) -> Option<String> {
    if p.media_duration_ms != 0 || p.media_width != 0 {
        return None;
    }
    let path = if p.file_path.is_empty() { &p.icon_path } else { &p.file_path };
    (!path.is_empty() && (p.media_size_bytes == 0 || is_video_attachment(Path::new(path)))).then(|| path.clone())
}

fn is_video_attachment(path: &Path) -> bool {
    path.extension().and_then(|e| e.to_str()).is_some_and(|ext| {
        let ext = ext.to_ascii_lowercase();
        VIDEO_FOLDER_EXTS.contains(&ext.as_str()) || matches!(ext.as_str(), "m4v" | "ogv" | "ogg" | "ogm")
    })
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
    let ffmpeg = ffmpeg_search_path();
    let probed_path = media_path.clone();
    let (duration_ms, width, height, size) = tauri::async_runtime::spawn_blocking(move || {
        let path = Path::new(&probed_path);
        let meta = probe_media_meta(ffmpeg.as_deref(), path);
        if ffmpeg.is_none() && meta.1 == 0 && meta.3 > 0 && is_video_attachment(path) {
            Err("ffmpeg-missing".to_string())
        } else {
            Ok(meta)
        }
    })
    .await
    .map_err(|e| e.to_string())??;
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
    if duration_ms == 0 && width == 0 && p.media_size_bytes == size {
        return None;
    }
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

#[derive(Debug, Default, PartialEq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct OverlayImageProbe {
    pub(crate) rot_quarters: u8,
    pub(crate) animated: bool,
}

// What the export needs to know about a picture laid over the video: how a phone photo has to
// be turned and whether it moves. A file that cannot be read counts as an upright still.
pub(crate) fn read_overlay_image(path: &Path) -> OverlayImageProbe {
    overlay_image_facts(path).unwrap_or_default()
}

fn overlay_image_facts(path: &Path) -> image::ImageResult<OverlayImageProbe> {
    use image::{codecs, metadata::Orientation, AnimationDecoder, ImageDecoder, ImageFormat, ImageReader};
    let reader = ImageReader::open(path)?.with_guessed_format()?;
    let format = reader.format();
    let rot_quarters = match reader.into_decoder()?.orientation()? {
        Orientation::Rotate90 => 3,
        Orientation::Rotate180 => 2,
        Orientation::Rotate270 => 1,
        _ => 0,
    };
    let file = || std::fs::File::open(path).map(std::io::BufReader::new);
    let animated = match format {
        Some(ImageFormat::Gif) => codecs::gif::GifDecoder::new(file()?)?.into_frames().take(2).filter(Result::is_ok).count() == 2,
        Some(ImageFormat::Png) => codecs::png::PngDecoder::new(file()?)?.is_apng()?,
        _ => false,
    };
    Ok(OverlayImageProbe { rot_quarters, animated })
}

#[tauri::command]
pub(crate) async fn probe_overlay_image(app: AppHandle, path: String) -> Result<OverlayImageProbe, String> {
    // A network spelling is refused on its text, before is_file() would contact the host.
    if is_foreign_network_path(&path, &own_storage_dirs(&app, &app.state::<Db>())) {
        return Err("source-not-allowed".to_string());
    }
    let src = PathBuf::from(&path);
    if !src.is_file() {
        return Err(ffmpeg_error_json(FfmpegErrorKey::Missing, None, ""));
    }
    tauri::async_runtime::spawn_blocking(move || read_overlay_image(&src)).await.map_err(|e| e.to_string())
}
