use super::*;

// The sidecar files beside a recording, each as an extension of the video's name (`rec.mp4`
// -> `rec.keys.json`). One builder for all of them, so a Save/Copy/discard that moves or
// drops one kind handles the others the same way.
pub(crate) const KEYS_SIDECAR_EXT: &str = "keys.json";
pub(crate) const CAM_SIDECAR_EXT: &str = "cam.json";

pub(crate) fn sidecar_path(video: &Path, ext: &str) -> PathBuf {
    video.with_extension(ext)
}

#[tauri::command]
pub(crate) fn video_editor_source(pending: State<VideoEditorPending>) -> Option<VideoEditorSource> {
    // A source still offered to an open editor wins: a page that boots in the meantime never got
    // the load event and has to start on it.
    let offered = VE_PENDING_REQUEST.lock().unwrap_or_else(|e| e.into_inner()).clone();
    let (path, origin_dir, overlay_path) = offered.unwrap_or_else(|| pending.lock().clone());
    let overlay_path = if overlay_path.is_empty() { None } else { Some(overlay_path) };
    if path.is_empty() { None } else { Some(VideoEditorSource { path, origin_dir, overlay_path, request_id: None }) }
}

// ---- Open an existing file in whichever editor its content calls for ----

// Largest file, in megabytes, the editors will open.
pub(crate) const EDITOR_OPEN_MAX_MB: f64 = 2048.0;

// True once a file is past the ceiling. Pure, so the boundary (exactly at the limit still
// opens) is testable without a running app.
pub(crate) fn exceeds_open_edit_limit(bytes: u64, max_mb: f64) -> bool {
    let cap = ((max_mb.max(1.0)) as u64).saturating_mul(1024 * 1024);
    bytes > cap
}

// Content, never the extension, decides what opens: a real image (any format the `image`
// crate reads, sniffed as decode_image_file does) wins first as the cheaper check, then
// ffmpeg probes video when available. An image whose header reads but whose pixels do not
// still gets the probe in `editor_image_or_video`.
pub(crate) fn detect_media_kind(path: &Path, ffmpeg: Option<&Path>) -> Option<(&'static str, Option<image::ImageFormat>)> {
    if let Some(fmt) = image_format_from_header(path) {
        return Some(("image", Some(fmt)));
    }
    if let Some(ffmpeg) = ffmpeg {
        if probe_recording_blocking(ffmpeg, path).is_ok() {
            return Some(("video", None));
        }
    }
    None
}

// The format of a picture the image crate can read, taken from its header alone: the same sniff
// and the same size ceiling as a full decode (width and height up to MAX_DECODE_DIM, decoded size
// within the default allocation cap), without decoding a single pixel. A file whose header is
// intact but whose pixel data is damaged therefore counts as an image and opens as far as it
// reads.
fn image_format_from_header(path: &Path) -> Option<image::ImageFormat> {
    let mut reader = image::ImageReader::open(path).ok()?.with_guessed_format().ok()?;
    let fmt = reader.format()?;
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(crate::images::MAX_DECODE_DIM);
    limits.max_image_height = Some(crate::images::MAX_DECODE_DIM);
    let mut budget = limits.clone();
    reader.limits(limits);
    let decoder = reader.into_decoder().ok()?;
    budget.reserve(image::ImageDecoder::total_bytes(&decoder)).ok()?;
    Some(fmt)
}

// The data URL the editor loads. The webview decodes png, jpeg, gif, webp, bmp and ico itself,
// so those travel as the file's own bytes; any other format the image crate reads (TIFF, TGA ...)
// is re-encoded to PNG, otherwise the editor's image element fails and nothing opens.
pub(crate) fn editor_image_data_url(path: &Path, fmt: Option<image::ImageFormat>) -> Result<String, String> {
    use image::ImageFormat as F;
    if matches!(fmt, Some(F::Png | F::Jpeg | F::Gif | F::WebP | F::Bmp | F::Ico)) {
        let bytes = fs::read(path).map_err(|e| e.to_string())?;
        let mime = fmt.map(image_format_mime).unwrap_or("image/png");
        return Ok(format!("data:{};base64,{}", mime, base64_encode(&bytes)));
    }
    let img = decode_image_oriented(image::ImageReader::open(path).map_err(|e| e.to_string())?).ok_or_else(|| "not-media".to_string())?;
    let mut png = std::io::Cursor::new(Vec::new());
    img.write_to(&mut png, image::ImageFormat::Png).map_err(|e| e.to_string())?;
    Ok(format!("data:image/png;base64,{}", base64_encode(&png.into_inner())))
}

// What an image-classified file turned out to be for the editor.
pub(crate) enum ImageOrVideo {
    Image(String),
    Video,
}

// The classification reads headers only, so a TIFF or TGA with a good header can still fail the
// re-encode. As before the header check, that file then gets the video probe before it is refused:
// `is_video` is asked only when the picture could not be read, never for one that decodes.
pub(crate) fn editor_image_or_video(path: &Path, fmt: Option<image::ImageFormat>, is_video: impl FnOnce(&Path) -> bool) -> Result<ImageOrVideo, String> {
    match editor_image_data_url(path, fmt) {
        Ok(url) => Ok(ImageOrVideo::Image(url)),
        Err(e) if e == "not-media" && is_video(path) => Ok(ImageOrVideo::Video),
        Err(e) => Err(e),
    }
}

#[derive(Serialize)]
#[serde(tag = "kind")]
pub(crate) enum OpenEditResult {
    #[serde(rename = "image")]
    Image { data_url: String, origin_dir: String, name: String },
    #[serde(rename = "video")]
    Video { copied_path: String, origin_dir: String, name: String },
}

// Ceiling on the key-sidecar JSON copied along with a working copy. EVENTS_CAP bounds what
// this app's own capture produces, so a file well past it is corrupted or foreign and not
// worth reading into memory.
#[cfg(windows)]
pub(crate) const KEY_SIDECAR_MAX_COPY_BYTES: u64 = 16 * 1024 * 1024;

// Whether `path` is safe to carry along as a key-overlay sidecar: present, under the size
// ceiling, and parseable as the KeySidecar shape read_key_sidecar expects. Pure (no
// destination involved) so a test can prove an oversized or malformed file is rejected.
#[cfg(windows)]
pub(crate) fn key_sidecar_is_safe_to_copy(path: &Path) -> bool {
    let Ok(meta) = fs::metadata(path) else { return false };
    if !meta.is_file() || meta.len() > KEY_SIDECAR_MAX_COPY_BYTES {
        return false;
    }
    fs::read_to_string(path).ok().and_then(|data| parse_key_sidecar(&data)).is_some()
}

// A video opened this way is a copy (see open_file_in_editor), and has_keys_sidecar and
// read_key_sidecar only look for "<video>.keys.json" beside the path the editor was handed,
// so the original recording's sidecar is copied along. A source with no sidecar leaves the
// copy without one too.
#[cfg(windows)]
pub(crate) fn copy_keys_sidecar_alongside(src: &Path, dest: &Path) {
    let src_sidecar = sidecar_path(src, KEYS_SIDECAR_EXT);
    if key_sidecar_is_safe_to_copy(&src_sidecar) {
        let _ = fs::copy(&src_sidecar, sidecar_path(dest, KEYS_SIDECAR_EXT));
    }
}

// A dual-audio recording the editor has not muxed yet keeps its microphone track in
// "<name>.mic.wav" beside the video. The working copy needs it too, or the export drops the
// microphone. Held to the same size ceiling as the video, and a copy that fails halfway is
// not left behind.
pub(crate) fn copy_mic_sidecar_alongside(src: &Path, dest: &Path) {
    copy_mic_sidecar_capped(src, dest, EDITOR_OPEN_MAX_MB);
}

pub(crate) fn copy_mic_sidecar_capped(src: &Path, dest: &Path, max_mb: f64) {
    let src_mic = src.with_extension("mic.wav");
    let dest_mic = dest.with_extension("mic.wav");
    let Ok(meta) = fs::metadata(&src_mic) else { return };
    if !meta.is_file() || exceeds_open_edit_limit(meta.len(), max_mb) {
        return;
    }
    if fs::copy(&src_mic, &dest_mic).is_err() {
        let _ = fs::remove_file(&dest_mic);
    }
}

// Whether `path` is a file inside one of the throwaway working folders open_file_in_editor
// makes (directly under the app's temp folder). Its copy carries the opened file's name, so
// it cannot pass is_own_recording_source, yet the editor has to mux the mic track into it.
pub(crate) fn is_editor_work_copy(path: &Path) -> bool {
    is_editor_work_copy_in(&std::env::temp_dir().join(brand::TEMP_DIR), path)
}

pub(crate) fn is_editor_work_copy_in(temp_root: &Path, path: &Path) -> bool {
    if !path.is_file() {
        return false;
    }
    let Some(dir) = path.parent().and_then(|d| d.canonicalize().ok()) else { return false };
    let Ok(root) = temp_root.canonicalize() else { return false };
    dir.parent() == Some(root.as_path())
        && dir
            .file_name()
            .and_then(|n| n.to_str())
            .is_some_and(|n| n.starts_with(&format!("{}-openedit-", brand::TEMP_PREFIX)))
}

// Right-click "Open a file in the editor" (screenshot/record buttons, library attachments)
// lands here. The original is never touched: an image is read into a data URL for the same
// screenshot editor a fresh capture uses, and a video is copied once into its own throwaway
// working folder (swept by sweep_stale_temp_files), which open_video_editor is pointed at.
#[tauri::command]
pub(crate) async fn open_file_in_editor(app: AppHandle, path: String) -> Result<OpenEditResult, String> {
    crate::require_capture_tools_for(&app)?;
    // A network spelling is refused on its text, before is_file() would contact the host.
    if is_foreign_network_path(&path, &own_storage_dirs(&app, &app.state::<Db>())) {
        return Err("source-not-allowed".to_string());
    }
    let p = PathBuf::from(&path);
    if !p.is_file() {
        return Err("file-missing".to_string());
    }
    let max_mb = EDITOR_OPEN_MAX_MB;
    let len = fs::metadata(&p).map_err(|e| e.to_string())?.len();
    if exceeds_open_edit_limit(len, max_mb) {
        return Err(format!("too-large:{}", max_mb.max(1.0) as u64));
    }
    let origin_dir = p.parent().map(|d| d.to_string_lossy().to_string()).unwrap_or_default();
    let name = p.file_stem().and_then(|s| s.to_str()).unwrap_or("file").to_string();
    let ffmpeg = ffmpeg_search_path();
    let kind = tauri::async_runtime::spawn_blocking({
        let p = p.clone();
        let ffmpeg = ffmpeg.clone();
        move || detect_media_kind(&p, ffmpeg.as_deref())
    })
    .await
    .map_err(|e| e.to_string())?;
    let mut kind = kind;
    if let Some(("image", fmt)) = kind {
        // Reading (up to the size ceiling), a possible re-encode and, for a picture that cannot be
        // read, the video probe: off the async runtime.
        let shown = tauri::async_runtime::spawn_blocking({
            let p = p.clone();
            let ffmpeg = ffmpeg.clone();
            move || editor_image_or_video(&p, fmt, |f| ffmpeg.as_deref().is_some_and(|probe| probe_recording_blocking(probe, f).is_ok()))
        })
        .await
        .map_err(|e| e.to_string())??;
        match shown {
            ImageOrVideo::Image(data_url) => return Ok(OpenEditResult::Image { data_url, origin_dir, name }),
            ImageOrVideo::Video => kind = Some(("video", None)),
        }
    }
    match kind {
        Some(("video", _)) => {
            let ext = p
                .extension()
                .and_then(|e| e.to_str())
                .map(|e| e.to_lowercase())
                .filter(|e| VIDEO_FOLDER_EXTS.contains(&e.as_str()))
                .unwrap_or_else(|| "mp4".to_string());
            let base = clean_app_name(&name);
            let base = if base.is_empty() { "video".to_string() } else { base };
            let work_dir = std::env::temp_dir().join(brand::TEMP_DIR).join(openedit_dir_name(&local_stamp(), next_openedit_seq(), std::process::id()));
            fs::create_dir_all(&work_dir).map_err(|e| e.to_string())?;
            let dest = work_dir.join(format!("{base}.{ext}"));
            // A copy of up to the size ceiling plus its sidecars: off the async runtime's threads.
            let copied = tauri::async_runtime::spawn_blocking({
                let p = p.clone();
                let dest = dest.clone();
                let work_dir = work_dir.clone();
                move || copy_video_working_copy(&p, &dest, &work_dir)
            })
            .await;
            match copied {
                Ok(done) => done?,
                Err(e) => {
                    let _ = fs::remove_dir_all(&work_dir);
                    return Err(e.to_string());
                }
            }
            Ok(OpenEditResult::Video { copied_path: dest.to_string_lossy().to_string(), origin_dir, name })
        }
        None if ffmpeg.is_none() => Err("ffmpeg-missing".to_string()),
        _ => Err("not-media".to_string()),
    }
}

// Copies a video into its fresh working folder together with its key and microphone sidecars. A
// failed copy removes the folder, so a source that cannot be read (gone, locked, disk full) does
// not leave an empty or half-filled folder in the temp area until the next sweep.
pub(crate) fn copy_video_working_copy(src: &Path, dest: &Path, work_dir: &Path) -> Result<(), String> {
    if let Err(e) = fs::copy(src, dest) {
        let _ = fs::remove_dir_all(work_dir);
        return Err(e.to_string());
    }
    copy_keys_sidecar_alongside(src, dest);
    copy_mic_sidecar_alongside(src, dest);
    Ok(())
}

// A working copy folder per open call: the one-second stamp alone let two files with the same
// cleaned name, opened in the same second, share a folder and overwrite each other's copy and
// sidecars. The process id stays the last part: the temp sweeps read it from there.
pub(crate) fn openedit_dir_name(stamp: &str, seq: u64, pid: u32) -> String {
    format!("{}-openedit-{}-{}-{}", brand::TEMP_PREFIX, stamp, seq, pid)
}

pub(crate) fn next_openedit_seq() -> u64 {
    static SEQ: AtomicU64 = AtomicU64::new(0);
    SEQ.fetch_add(1, Ordering::Relaxed)
}

// Target folder for a plain "Save": a custom expert path, else <app> under Videos. Mirrors
// screenshot_dir. The raw capture stays in <data>/recordings until explicitly saved or
// copied, and the sweep stays in charge of whatever is undecided there.
pub(crate) fn recording_dir(custom: &str) -> PathBuf {
    let c = custom.trim();
    if !c.is_empty() {
        return PathBuf::from(c);
    }
    default_media_dir(MediaHome::Videos)
}

// Default recording folder path (shown greyed in the expert menu and the result window's
// folder line when no custom folder is set).
#[tauri::command]
pub(crate) fn default_recording_dir() -> String {
    recording_dir("").to_string_lossy().to_string()
}

// The recording folder's canonical form: the custom `recordingDir` setting, or the default
// `Videos\<app>`, resolved by Rust from its own settings rather than trusted from a caller's
// IPC argument. Every command that lists, cleans or deletes recordings checks its `dir`
// against this first, so a call with another folder string can only touch the one folder
// this app keeps recordings in.
pub(crate) fn configured_recording_dir(state: &State<'_, Db>) -> PathBuf {
    let custom = lock(state).settings.ui_texts.get("recordingDir").cloned().unwrap_or_default();
    recording_dir(&custom)
}

// Whether `candidate` really is `configured`: canonicalized when the folder exists (defeats a
// short-name, trailing-dot or symlink mismatch), a case-insensitive comparison when it does
// not exist yet, since there is nothing to list, clean or delete in a folder never created.
pub(crate) fn path_matches_configured_dir(candidate: &Path, configured: &Path) -> bool {
    let norm = |p: &Path| p.to_string_lossy().trim_end_matches(['\\', '/']).to_ascii_lowercase();
    // A candidate that names another machine is judged on its text alone: resolving it would
    // make Windows contact that host before the answer is known. A share the user configured
    // still matches its own spelling; any other spelling of it is refused, the safe direction.
    if crate::paths::is_network_path(&candidate.to_string_lossy()) {
        return norm(candidate) == norm(configured);
    }
    match (fs::canonicalize(candidate), fs::canonicalize(configured)) {
        (Ok(a), Ok(b)) => a == b,
        _ => norm(candidate) == norm(configured),
    }
}

// Only the extensions this app writes into the recording folder. The user can point it at
// any folder (even one full of unrelated files), so the size readout and cleanup must never
// count or delete anything this app did not create.
pub(crate) const VIDEO_FOLDER_EXTS: [&str; 8] = ["mp4", "webm", "gif", "avi", "mov", "mkv", "webp", "apng"];

// Whether the app itself gives a file this name in a recording folder: a take and its sidecars
// ("rec-"), an ffmpeg working file (".export-<pid>...") or an unfinished move (".rec-...moving").
// Cleanup of the app's own staging folder removes nothing else.
pub(crate) fn is_app_recording_name(name: &str) -> bool {
    name.starts_with("rec-")
        || name.strip_prefix(".export-").is_some_and(|r| r.starts_with(|c: char| c.is_ascii_digit()))
        || (name.starts_with(".rec-") && name.ends_with(".moving"))
}

pub(crate) fn is_video_folder_file(path: &std::path::Path) -> bool {
    // The extension alone would still let any other file with a matching extension (a real video
    // the user already had there, or one from another app) be counted and swept up by the
    // automatic cleanup. discard_recording_file_in treats the "rec-" stem as the proof a file is
    // this app's recording, and stats, cleanup and the discard trash listing require the same.
    let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
    name.starts_with("rec-")
        && path.is_file()
        && path
            .extension()
            .map(|e| VIDEO_FOLDER_EXTS.contains(&e.to_string_lossy().to_lowercase().as_str()))
            .unwrap_or(false)
}

pub(crate) fn video_folder_stats_in(dir: &std::path::Path) -> (u64, u64) {
    let Ok(entries) = fs::read_dir(dir) else { return (0, 0) };
    let mut count = 0u64;
    let mut bytes = 0u64;
    for e in entries.flatten() {
        let path = e.path();
        if !is_video_folder_file(&path) { continue; }
        if let Ok(meta) = e.metadata() {
            count += 1;
            bytes += meta.len();
        }
    }
    (count, bytes)
}

// (file count, total bytes) of every recording in the folder; a missing folder is empty, not
// an error. It includes the "verworfen" discard-trash subfolder, which sits on the same
// drive, so leaving it out would make the displayed folder size wrong after any discard.
// `configured` is Rust's resolved recording folder (see `configured_recording_dir`); `dir`
// is trusted only once proven to be that folder. Kept apart from the tauri::command wrapper
// so it is unit-testable without a running app.
pub(crate) fn video_folder_stats_impl(dir: &str, configured: &Path) -> Result<(u64, u64), String> {
    let base = std::path::Path::new(dir);
    if !path_matches_configured_dir(base, configured) {
        return Ok((0, 0));
    }
    folder_reachable(base, Path::new(&default_recording_dir()))?;
    let (c1, b1) = video_folder_stats_in(base);
    let (c2, b2) = video_folder_stats_in(&base.join(crate::stats::DISCARD_SUBDIR));
    Ok((c1 + c2, b1 + b2))
}

#[tauri::command(async)]
pub(crate) fn video_folder_stats(state: State<'_, Db>, dir: String) -> Result<(u64, u64), String> {
    video_folder_stats_impl(&dir, &configured_recording_dir(&state))
}

// A single file name of the kind this app writes into the recording folder: no path part, the
// "rec-" stem and a recording extension. IPC callers pass names, so anything path-like
// (separators, "..", a drive prefix) is out.
pub(crate) fn is_bare_recording_name(name: &str) -> bool {
    let p = Path::new(name);
    p.file_name().and_then(|n| n.to_str()) == Some(name)
        && name.starts_with("rec-")
        && p.extension().is_some_and(|e| VIDEO_FOLDER_EXTS.contains(&e.to_string_lossy().to_lowercase().as_str()))
}

// The batch-export dialog needs each selected recording's real duration for
// export_recordings_batch's per-item total_ms and the disk-space check; this reuses the
// ffmpeg path probe_media_meta uses. A file that cannot be probed (missing, corrupt) comes
// back as 0, probe_media_meta's "unknown", rather than failing the batch. `dir` must be the
// configured recording folder and every name a bare recording file name; anything else
// reads as 0 without being probed.
pub(crate) fn video_folder_file_durations_ms_impl(ffmpeg: Option<&Path>, dir: &Path, names: &[String], configured: &Path) -> Vec<u64> {
    let dir_ok = path_matches_configured_dir(dir, configured);
    // Probed in parallel (each one is a child process); collect keeps the order of `names`.
    crate::parallel::par_map(names, |name| {
        if dir_ok && is_bare_recording_name(name) {
            probe_media_meta(ffmpeg, &dir.join(name)).0
        } else {
            0
        }
    })
}

#[tauri::command]
pub(crate) async fn video_folder_file_durations_ms(app: AppHandle, dir: String, names: Vec<String>) -> Result<Vec<u64>, String> {
    let ffmpeg = ffmpeg_search_path().ok_or_else(|| "ffmpeg-missing".to_string())?;
    let configured = configured_recording_dir(&app.state::<Db>());
    // Off the async runtime: one process spawn per file would otherwise hold a worker.
    tauri::async_runtime::spawn_blocking(move || {
        video_folder_file_durations_ms_impl(Some(&ffmpeg), Path::new(&dir), &names, &configured)
    })
    .await
    .map_err(|e| e.to_string())
}

// Never overwrite an existing file at the target: "<stem>.<ext>", then "<stem> (2).<ext>",
// "<stem> (3).<ext>", and so on. Shared by every result-dialog button that writes into a
// folder rather than a dialog-chosen path.
// The free name is claimed when found: a plain exists() check lets a file appear at that
// name before a later fs::rename onto it, which overwrites on Windows. create_new claims the
// name atomically and moves to the next candidate on that race. The empty placeholder it
// leaves must be replaced (or removed on failure) by the caller.
pub(crate) fn reserve_unique_dest_path(dir: &std::path::Path, stem: &str, ext: &str) -> std::io::Result<PathBuf> {
    let mut n: u32 = 1;
    loop {
        let candidate = if n == 1 { dir.join(format!("{stem}.{ext}")) } else { dir.join(format!("{stem} ({n}).{ext}")) };
        match fs::OpenOptions::new().write(true).create_new(true).open(&candidate) {
            Ok(_) => return Ok(candidate),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => n += 1,
            Err(e) => return Err(e),
        }
    }
}

// ERROR_NOT_SAME_DEVICE: the one rename failure that a copy can cure.
const CROSS_DEVICE_ERROR: i32 = 17;

// fs::rename fails across drives (recordingDir can be anywhere, unlike the same-drive
// <data>/recordings), so a cross-device error falls back to copy+remove. Any other rename
// error (a file held open, no right) is returned as is: a copy would only duplicate a take
// whose source cannot be removed. A copy whose source then cannot be removed is undone, so
// the file never exists twice.
pub(crate) fn move_file(src: &std::path::Path, dst: &std::path::Path) -> std::io::Result<()> {
    let err = match fs::rename(src, dst) {
        Ok(()) => return Ok(()),
        Err(e) => e,
    };
    if err.raw_os_error() != Some(CROSS_DEVICE_ERROR) {
        return Err(err);
    }
    copy_then_remove(src, dst)
}

// move_file for a move whose caller still has something to do before the marker may go.
fn move_keeping_marker(src: &Path, dst: &Path) -> std::io::Result<()> {
    match fs::rename(src, dst) {
        Err(e) if e.raw_os_error() == Some(CROSS_DEVICE_ERROR) => copy_keeping_marker(src, dst),
        other => other,
    }
}

// The cross-device half of move_file, apart so a test can run it on one volume.
pub(crate) fn copy_then_remove(src: &std::path::Path, dst: &std::path::Path) -> std::io::Result<()> {
    copy_keeping_marker(src, dst)?;
    if is_staged_take(src) {
        drop_keep_marker(src);
    }
    Ok(())
}

// The hidden file a copy onto `dst` is written to until it is complete.
fn moving_sibling(dst: &Path) -> PathBuf {
    let mut temp_name = std::ffi::OsString::from(".");
    temp_name.push(dst.file_name().unwrap_or_default());
    temp_name.push(".moving");
    dst.with_file_name(temp_name)
}

fn copy_keeping_marker(src: &Path, dst: &Path) -> std::io::Result<()> {
    // Copied to a hidden sibling first and renamed onto dst, so a copy cut short (disk full, a
    // dropped drive) never leaves a truncated file at the final name for a scan to pick up.
    let temp = moving_sibling(dst);
    // A take leaving the capture folder keeps a marker until it has arrived: after a kill or a
    // power loss the next start finishes the move instead of sweeping the original.
    // The marker names the destination, so sidecars still to be moved can follow.
    if is_staged_take(src) {
        log_err("media_files write keep marker", fs::write(keep_marker_path(src), dst.to_string_lossy().as_bytes()));
    }
    if let Err(e) = fs::copy(src, &temp).and_then(|_| flush_to_disk(&temp)).and_then(|_| fs::rename(&temp, dst)) {
        let _ = fs::remove_file(&temp);
        return Err(e);
    }
    if let Err(e) = fs::remove_file(src) {
        let _ = fs::remove_file(dst);
        return Err(e);
    }
    Ok(())
}

// The original goes right after the copy, so the copy has to be on the drive by then, not only in
// the write-back cache. Flushing needs write access, which a read-only source's copy lacks.
#[allow(clippy::permissions_set_readonly_false)]
fn flush_to_disk(file: &Path) -> std::io::Result<()> {
    let permissions = fs::metadata(file)?.permissions();
    let readonly = permissions.readonly();
    if readonly {
        let mut writable = permissions.clone();
        writable.set_readonly(false);
        fs::set_permissions(file, writable)?;
    }
    let flushed = fs::OpenOptions::new().write(true).open(file).and_then(|f| f.sync_all());
    if readonly {
        fs::set_permissions(file, permissions)?;
    }
    flushed
}

fn sidecar_left(take: &Path) -> bool {
    ["mic.wav", KEYS_SIDECAR_EXT, CAM_SIDECAR_EXT].iter().any(|e| sidecar_path(take, e).is_file())
}

// The marker stays only while the video has left and a sidecar still has to follow it.
pub(crate) fn drop_keep_marker(take: &Path) {
    if take.is_file() || !sidecar_left(take) {
        let _ = fs::remove_file(keep_marker_path(take));
    }
}

// Moves a take and then its sidecars. A take leaving the capture folder with sidecars is marked
// first, naming the destination: after a kill in between, the next start moves the rest.
pub(crate) fn move_take_with_sidecars(
    src: &Path,
    dst: &Path,
    mover: impl FnOnce(&Path, &Path) -> std::io::Result<()>,
) -> std::io::Result<()> {
    let staged = is_staged_take(src);
    if staged && sidecar_left(src) {
        log_err("media_files write keep marker", fs::write(keep_marker_path(src), dst.to_string_lossy().as_bytes()));
    }
    mover(src, dst)?;
    move_mic_sidecar_alongside(src, dst);
    if staged {
        drop_keep_marker(src);
    }
    Ok(())
}

// A recorded video still in a capture folder, where a keep marker means something.
fn is_staged_take(path: &std::path::Path) -> bool {
    let name = path.file_name().and_then(|n| n.to_str()).unwrap_or_default();
    let video = path.extension().and_then(|e| e.to_str()).is_some_and(|e| VIDEO_FORMATS.iter().any(|x| e.eq_ignore_ascii_case(x)));
    video && name.starts_with("rec-") && path.parent().and_then(|d| d.file_name()).is_some_and(|d| d.eq_ignore_ascii_case("recordings"))
}

// Start-up: a copy to another drive that was cut short left its hidden partial file and, for a
// video, the empty file that had claimed the name. Both go; the original was never removed. A
// partial file another process still writes is left alone.
pub(crate) fn remove_cut_off_copies(dir: &Path) -> u32 {
    let Ok(entries) = fs::read_dir(dir) else { return 0 };
    let mut removed = 0;
    for entry in entries.flatten() {
        let temp = entry.path();
        let name = entry.file_name().to_string_lossy().into_owned();
        let Some(target) = name.strip_prefix('.').and_then(|n| n.strip_suffix(".moving")).filter(|n| n.starts_with("rec-")) else { continue };
        if !temp.is_file() || !is_unused_file(&temp) || fs::remove_file(&temp).is_err() {
            continue;
        }
        removed += 1;
        let target = dir.join(target);
        if fs::metadata(&target).is_ok_and(|m| m.is_file() && m.len() == 0) {
            log_err("media_files remove empty target", fs::remove_file(&target));
        }
    }
    removed
}

// Whether nobody else has the file open.
pub(crate) fn is_unused_file(path: &Path) -> bool {
    let mut options = fs::OpenOptions::new();
    options.read(true);
    #[cfg(windows)]
    std::os::windows::fs::OpenOptionsExt::share_mode(&mut options, 0);
    options.open(path).is_ok()
}

// Saves of a finished take under way (Save, Copy, Save as, the earlier parts). Across drives each
// is a full copy, so a quit asks first, the exit waits for them and no data folder move starts.
static TAKE_MOVES: AtomicUsize = AtomicUsize::new(0);

pub(crate) struct TakeMove;

impl TakeMove {
    // Refused while the data folder moves. Counted before the look at that move, which claims
    // first and counts second, so one of the two sides always sees the other.
    pub(crate) fn begin() -> Result<Self, String> {
        TAKE_MOVES.fetch_add(1, Ordering::SeqCst);
        let held = TakeMove;
        if crate::snip::DATA_MOVE_BUSY.load(Ordering::SeqCst) {
            return Err("data-move-busy".to_string());
        }
        Ok(held)
    }
}

impl Drop for TakeMove {
    fn drop(&mut self) {
        TAKE_MOVES.fetch_sub(1, Ordering::SeqCst);
    }
}

pub(crate) fn take_moves_running() -> usize {
    TAKE_MOVES.load(Ordering::SeqCst)
}

// True when no take is being moved, or the moves finished within `limit`.
pub(crate) fn wait_for_take_moves(limit: std::time::Duration) -> bool {
    let start = std::time::Instant::now();
    while take_moves_running() > 0 {
        if start.elapsed() >= limit {
            return false;
        }
        std::thread::sleep(std::time::Duration::from_millis(25));
    }
    true
}

// Save/Save As/Copy relocate the video, so its mic sidecar (a dual-audio capture not yet
// muxed by the editor) must follow, or it has no owner and is swept as an orphan, losing the
// microphone track. Best-effort: the primary move already succeeded, so a sidecar failure is
// logged, not propagated.
pub(crate) fn move_mic_sidecar_alongside(old_video: &std::path::Path, new_video: &std::path::Path) {
    let old_sidecar = old_video.with_extension("mic.wav");
    if old_sidecar.is_file() {
        let new_sidecar = new_video.with_extension("mic.wav");
        if old_sidecar != new_sidecar {
            if let Err(e) = move_file(&old_sidecar, &new_sidecar) {
                append_crash_log(&format!("failed to relocate mic sidecar: {e}"));
            }
        }
    }
    // The key-overlay sidecar (if this take wrote one) travels the same way, or it would be
    // orphaned at the old path.
    #[cfg(windows)]
    {
        let old_keys = sidecar_path(old_video, KEYS_SIDECAR_EXT);
        if old_keys.is_file() {
            let new_keys = sidecar_path(new_video, KEYS_SIDECAR_EXT);
            if old_keys != new_keys {
                if let Err(e) = move_file(&old_keys, &new_keys) {
                    append_crash_log(&format!("failed to relocate key-overlay sidecar: {e}"));
                }
            }
        }
    }
    // Same for the camera sidecar, on whichever recording (screen or camera) is being relocated.
    let old_cam = sidecar_path(old_video, CAM_SIDECAR_EXT);
    if old_cam.is_file() {
        let new_cam = sidecar_path(new_video, CAM_SIDECAR_EXT);
        if old_cam != new_cam {
            if let Err(e) = move_file(&old_cam, &new_cam) {
                append_crash_log(&format!("failed to relocate camera sidecar: {e}"));
            }
        }
    }
}

// The microphone, key and camera files of the recording a "Save as" is about to replace, as far as
// the new take brings none of its own: by name alone they would pass for the new video's. None
// when the take is saved onto itself, or while another video of that name still owns them.
pub(crate) fn sidecars_of_replaced(src: &Path, dst: &Path) -> Vec<PathBuf> {
    if !dst.is_file() || same_file(src, dst) {
        return Vec::new();
    }
    let owned_by_another = VIDEO_FORMATS.iter().map(|ext| dst.with_extension(ext)).any(|v| v.is_file() && !same_file(&v, dst) && !same_file(&v, src));
    if owned_by_another {
        return Vec::new();
    }
    ["mic.wav", KEYS_SIDECAR_EXT, CAM_SIDECAR_EXT]
        .iter()
        .filter(|ext| !sidecar_path(src, ext).is_file())
        .map(|ext| sidecar_path(dst, ext))
        .filter(|old| old.is_file())
        .collect()
}

fn same_file(a: &Path, b: &Path) -> bool {
    matches!((fs::canonicalize(a), fs::canonicalize(b)), (Ok(a), Ok(b)) if a == b)
}

// "Save as": the take moves, then what the replaced recording left goes to the recycle bin. One
// that cannot go there stays, it is never deleted.
pub(crate) fn save_take_over(
    src: &Path,
    dst: &Path,
    mover: impl FnOnce(&Path, &Path) -> std::io::Result<()>,
    recycle: &dyn Fn(&Path) -> Result<(), String>,
) -> std::io::Result<()> {
    let left_over = sidecars_of_replaced(src, dst);
    move_take_with_sidecars(src, dst, mover)?;
    for old in left_over {
        if let Err(e) = recycle(&old) {
            append_crash_log(&format!("a file of the replaced recording could not be moved to the recycle bin, left in place: {e}"));
        }
    }
    Ok(())
}

// Shared by Save/Copy: a file already in the target folder (e.g. Copy after a Save) keeps its
// name; otherwise it moves in under a name that never overwrites anything.
pub(crate) fn place_in_dir(src: &std::path::Path, dir: &std::path::Path) -> std::io::Result<PathBuf> {
    place_in_dir_with(src, dir, move_file)
}

// place_in_dir with the move itself chosen by the caller: the session end passes a plain rename,
// which never turns into a copy across drives.
fn place_in_dir_with(
    src: &std::path::Path,
    dir: &std::path::Path,
    mover: fn(&std::path::Path, &std::path::Path) -> std::io::Result<()>,
) -> std::io::Result<PathBuf> {
    fs::create_dir_all(dir)?;
    let same_dir = src
        .parent()
        .and_then(|p| p.canonicalize().ok())
        .zip(dir.canonicalize().ok())
        .map(|(a, b)| a == b)
        .unwrap_or(false);
    if same_dir {
        return Ok(src.to_path_buf());
    }
    let ext = src.extension().and_then(|e| e.to_str()).unwrap_or("mp4");
    let stem = src.file_stem().and_then(|e| e.to_str()).unwrap_or("Recording");
    // The name is claimed up front, so a second move at the same moment takes the next free one
    // instead of replacing this file.
    let dest = reserve_unique_dest_path(dir, stem, ext)?;
    if let Err(e) = move_take_with_sidecars(src, &dest, mover) {
        let _ = fs::remove_file(&dest);
        return Err(e);
    }
    Ok(dest)
}

pub(crate) const TIME_MARKER_SUFFIX: &str = ".mtime";

pub(crate) fn time_marker_path(file: &Path) -> PathBuf {
    let mut name = file.as_os_str().to_os_string();
    name.push(TIME_MARKER_SUFFIX);
    PathBuf::from(name)
}

fn set_write_time(file: &Path, time: SystemTime) {
    if let Ok(f) = fs::OpenOptions::new().write(true).open(file) {
        let _ = f.set_modified(time);
    }
}

// The holding-area sweep ages a file by its write time, so a discard stamps the current moment,
// or time spent open before it would count against the keep window. The time the file had stays
// in a marker beside it for the restore.
pub(crate) fn stamp_discarded(held: &Path) {
    let before = fs::metadata(held).and_then(|m| m.modified()).ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok());
    if let Some(before) = before {
        log_err("media_files write time marker", fs::write(time_marker_path(held), before.as_millis().to_string()));
    }
    set_write_time(held, SystemTime::now());
}

pub(crate) fn restore_write_time(held: &Path, restored: &Path) {
    let marker = time_marker_path(held);
    if let Some(ms) = fs::read_to_string(&marker).ok().and_then(|s| s.trim().parse::<u64>().ok()) {
        set_write_time(restored, std::time::UNIX_EPOCH + std::time::Duration::from_millis(ms));
    }
    let _ = fs::remove_file(marker);
}

// Beside a take that the session end could not move into the recordings folder at once, this
// empty file says "keep it": the stale sweep leaves the take (and its sidecars) alone, and the
// next start moves it into the recordings folder (rescue_marked_takes).
const KEEP_MARKER_SUFFIX: &str = ".keep";

pub(crate) fn keep_marker_path(file: &Path) -> PathBuf {
    let mut name = file.as_os_str().to_os_string();
    name.push(KEEP_MARKER_SUFFIX);
    PathBuf::from(name)
}

// The take a marker file belongs to, or None when `path` is no marker.
pub(crate) fn keep_marker_take(path: &Path) -> Option<PathBuf> {
    let name = path.file_name()?.to_str()?.strip_suffix(KEEP_MARKER_SUFFIX)?;
    (!name.is_empty()).then(|| path.with_file_name(name))
}

// Whether the sweep must leave `path` alone because of a marker: the marker itself, a marked
// take, or a sidecar of one.
pub(crate) fn is_kept_by_marker(path: &Path) -> bool {
    if keep_marker_take(path).is_some() || keep_marker_path(path).is_file() {
        return true;
    }
    // A sidecar is matched by name, not by its video on disk: that may have moved already.
    let name = path.file_name().and_then(|n| n.to_str()).unwrap_or_default();
    ["mic.wav", KEYS_SIDECAR_EXT, CAM_SIDECAR_EXT].iter().any(|ext| {
        name.strip_suffix(ext).and_then(|s| s.strip_suffix('.')).is_some_and(|stem| {
            VIDEO_FORMATS.iter().any(|v| keep_marker_path(&path.with_file_name(format!("{stem}.{v}"))).is_file())
        })
    })
}

// Post-capture "Save as..." for a recording already in the recordings folder (raw or
// converted): moves it where the user picks, like save_screenshot_as but from a real file.
// It moves rather than copies so the raw capture does not linger in <data>/recordings; the
// frontend updates its pending path afterwards so a later Attach/Copy still finds the file.
#[tauri::command]
pub(crate) async fn save_recording_as(app: AppHandle, state: State<'_, Db>, win: tauri::Window, src_path: String) -> Result<Option<String>, String> {
    // A network spelling is refused on its text, before is_file() would contact the host.
    let again = is_saved_as_take(Path::new(&src_path));
    if !again && is_foreign_network_path(&src_path, &own_storage_dirs(&app, &state)) {
        return Err("source-not-allowed".to_string());
    }
    let src = PathBuf::from(&src_path);
    if !src.is_file() {
        return Err("recording file not found".to_string());
    }
    // move_file relocates this file wherever the save dialog points, so refuse anything not
    // proven to be this app's own recording in a recording folder, or a file this session's
    // export_video wrote. An export can land outside any recording folder once
    // export_dest_dir_is_authorized cleared it, so the folder rule alone would refuse "Save as"
    // right after a legitimate export.
    if !again && !is_own_recording_source(&take_source_dirs(&app, &state), &src) && !is_known_export_output(&src) {
        return Err("source-not-picked".to_string());
    }
    let ext = src.extension().and_then(|e| e.to_str()).unwrap_or("mp4").to_string();
    let name = src.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_else(|| format!("Recording.{ext}"));
    // The dialog is modal: it waits on a blocking thread, not on an async worker.
    let dialog_app = app.clone();
    let dialog_label = win.label().to_string();
    let result = tauri::async_runtime::spawn_blocking(move || {
        crate::floating::on_dialog_thread(move || {
        file_dialog_for(&dialog_app, &dialog_label).add_filter(ext.to_uppercase(), &[ext.as_str()]).set_file_name(&name).save_file()
        })
        .flatten()
    })
    .await
    .map_err(|e| e.to_string())?;
    let _ = win.set_focus();
    match result {
        Some(p) => {
            // A cross-drive move is a full copy of a possibly multi-GB file: off the async runtime.
            let (move_src, move_dest) = (src.clone(), p.clone());
            let held = TakeMove::begin()?;
            tauri::async_runtime::spawn_blocking(move || {
                let _held = held;
                save_take_over(&move_src, &move_dest, move_tracked_export_output, &crate::recycle::recycle_file).map_err(|e| e.to_string())?;
                Ok::<(), String>(())
            })
            .await
            .map_err(|e| e.to_string())??;
            crate::asset_scope::allow_file(&app, &p.to_string_lossy());
            *LAST_SAVE_AS_DIR.lock().unwrap_or_else(|e| e.into_inner()) = p.parent().map(Path::to_path_buf);
            remember_saved_as_take(&p);
            Ok(Some(p.to_string_lossy().to_string()))
        }
        None => Ok(None),
    }
}

// Folder of the latest "Save as" the user picked, so the earlier parts of the same take can
// follow the last file there without the renderer naming a destination.
pub(crate) static LAST_SAVE_AS_DIR: Mutex<Option<PathBuf>> = Mutex::new(None);

// The file that "Save as" wrote. It may lie outside every recording folder under any name, and
// the result dialog still offers Copy and another Save as for it.
static LAST_SAVE_AS_FILE: Mutex<Option<PathBuf>> = Mutex::new(None);

pub(crate) fn remember_saved_as_take(file: &Path) {
    *LAST_SAVE_AS_FILE.lock().unwrap_or_else(|e| e.into_inner()) = Some(file.to_path_buf());
}

// Judged on the text alone, so it can run ahead of the network-path gate.
pub(crate) fn is_saved_as_take(file: &Path) -> bool {
    LAST_SAVE_AS_FILE.lock().unwrap_or_else(|e| e.into_inner()).as_deref() == Some(file)
}

// Where Save or Copy last put a take. The user may change the recording folder while the result
// dialog still shows that take, so its folder stays one the dialog's commands accept.
static TAKE_PLACED: Mutex<Option<PathBuf>> = Mutex::new(None);

fn remember_placed_take(file: &Path) {
    *TAKE_PLACED.lock().unwrap_or_else(|e| e.into_inner()) = Some(file.to_path_buf());
}

fn placed_take_dir() -> Option<PathBuf> {
    TAKE_PLACED.lock().unwrap_or_else(|e| e.into_inner()).as_deref().and_then(Path::parent).map(Path::to_path_buf)
}

// The recording folders plus the one `placed` lies in.
pub(crate) fn take_dirs_with(dirs: [PathBuf; 2], placed: Option<PathBuf>) -> Vec<PathBuf> {
    let mut out = dirs.to_vec();
    out.extend(placed);
    out
}

pub(crate) fn take_source_dirs(app: &AppHandle, state: &State<'_, Db>) -> Vec<PathBuf> {
    take_dirs_with(recording_source_dirs(app, state), placed_take_dir())
}

// Moves each part into `dest_dir` (name kept, so the part suffix stays) with its
// sidecars. A part that was saved leaves the list; one that could not be moved
// stays for another try. Returns (saved, failed).
pub(crate) fn place_recording_parts(parts: &mut Vec<RecordingPartInfo>, allowed: &[PathBuf], dest_dir: &Path) -> (u32, u32) {
    let (mut saved, mut failed) = (0u32, 0u32);
    parts.retain(|part| {
        let src = Path::new(&part.path);
        if !is_own_recording_source(allowed, src) {
            failed += 1;
            return true;
        }
        match place_in_dir(src, dest_dir) {
            Ok(_) => {
                saved += 1;
                false
            }
            Err(_) => {
                failed += 1;
                true
            }
        }
    });
    (saved, failed)
}

// Quit during a recording: the take is stopped first and no result dialog will ask what to
// do with it, so it is saved as the dialog's Save would (last file and earlier parts into
// the recordings folder) rather than left in staging, where the stale sweep deletes it.
pub(crate) fn save_take_on_quit(app: &AppHandle, take: &RecordingStoppedPayload, session_end: bool) -> Option<PathBuf> {
    let state = app.state::<Db>();
    let allowed = recording_source_dirs(app, &state);
    let custom = lock(&state).settings.ui_texts.get("recordingDir").cloned().unwrap_or_default();
    let dest = recording_dir(&custom);
    if session_end {
        return save_take_at_session_end(take, &allowed, &dest);
    }
    // A Save from the result dialog may still be copying earlier parts: let it finish first, or
    // the exit would kill the copy and leave the parts in staging for the sweep.
    let saves_done = wait_for_part_saves(REC_PARTS_QUIT_WAIT);
    if !saves_done {
        append_crash_log("quit: a recording part save was still running");
    }
    // The result dialog's crop step never runs on a quit, so a window recording trimmed to the
    // used area is cropped here, within a time budget, before it is saved.
    let crop_deadline = std::time::Instant::now() + QUIT_CROP_BUDGET;
    let (take_crop, part_crops) = pending_quit_crops(take);
    let src = Path::new(&take.path);
    if src.is_file() && is_own_recording_source(&allowed, src) {
        crop_for_quit(take_crop.as_slice(), crop_deadline);
        if let Err(e) = place_in_dir(src, &dest) {
            append_crash_log(&format!("quit: recording not saved: {e}"));
        }
    }
    if !wait_for_interim_crops(&REC_INTERIM_CROPS, REC_PARTS_QUIT_WAIT) {
        append_crash_log("quit: a part crop was still running");
    }
    // A save that is still running owns the parts, and waiting on it again would hang the exit.
    if !saves_done {
        return None;
    }
    crop_for_quit(&part_crops, crop_deadline);
    // Taken out of the shared list for the copy, like the dialog's Save, so the list lock is not
    // held while a part crosses drives.
    let failed = with_parts_outside_lock(&REC_RESULT_PARTS, |parts| place_recording_parts(parts, &allowed, &dest).1);
    if failed > 0 {
        append_crash_log(&format!("quit: {failed} recording part(s) not saved"));
    }
    None
}

// How long a quit may spend cropping the take and its parts to the used area. A crop that is
// not done by then is cancelled (the original stays untouched) and the file is saved uncropped.
const QUIT_CROP_BUDGET: Duration = Duration::from_secs(30);

type CropJob = (PathBuf, (u32, u32, u32, u32));

// The crops a quit still owes: the take's own (when it needs one and its rect is still pending)
// and, apart, every earlier part of that take that kept a pending crop.
pub(crate) fn quit_crop_jobs(take: &RecordingStoppedPayload, pending: &[CropJob], parts: &[RecordingPartInfo]) -> (Option<CropJob>, Vec<CropJob>) {
    let take_path = Path::new(&take.path);
    let own = take.needs_crop.then(|| pending_crop_rect(pending, &[], take_path)).flatten().map(|rect| (take_path.to_path_buf(), rect));
    let earlier = parts.iter().filter(|p| p.take == take.path).filter_map(|p| p.pending_crop.map(|rect| (PathBuf::from(&p.path), rect))).collect();
    (own, earlier)
}

// Runs the quit's crops one after the other until `deadline`; a crop that fails, or is cut off by
// the deadline, leaves the file uncropped and says why in the log.
fn crop_for_quit(jobs: &[CropJob], deadline: std::time::Instant) {
    if jobs.is_empty() {
        return;
    }
    let Some(ffmpeg) = ffmpeg_search_path() else {
        append_crash_log("recording saved on quit without crop: ffmpeg is not available");
        return;
    };
    for (path, rect) in jobs {
        if !path.is_file() {
            continue;
        }
        let result = crop_recording_blocking(&ffmpeg, path, *rect, || std::time::Instant::now() >= deadline, |_| {});
        if let Err(e) = &result {
            append_crash_log(&format!("recording saved on quit without crop: {}", ffmpeg_error_log_text(e)));
        }
        let mut pending = PENDING_REC_CROP.lock().unwrap_or_else(|e| e.into_inner());
        let mut parts = REC_RESULT_PARTS.lock().unwrap_or_else(|e| e.into_inner());
        finish_crop_slot(&mut pending, &mut parts, path, &result);
    }
}

// The crops a quit owes, read from the shared lists in one short look (no disk call under either lock).
fn pending_quit_crops(take: &RecordingStoppedPayload) -> (Option<CropJob>, Vec<CropJob>) {
    let pending = PENDING_REC_CROP.lock().unwrap_or_else(|e| e.into_inner());
    let parts = REC_RESULT_PARTS.lock().unwrap_or_else(|e| e.into_inner());
    quit_crop_jobs(take, &pending, &parts)
}

// A Windows session end gives the process a few seconds in all, so nothing here waits (not for a
// parts save, not for a part crop) and nothing copies across drives: a file goes into the
// recordings folder by a rename on the same volume, or it stays in staging with a keep marker
// that the next start acts on, instead of being cut short and swept as an undecided leftover.
//
// The markers were already written before the encoder was closed (mark_takes_for_keep), so a
// process ended mid-flush or before this runs still leaves the take for the next start. A file
// that did move needs its marker no more. Returns where the take itself ended up: its new place,
// or the staging path when it stayed.
pub(crate) fn save_take_at_session_end(take: &RecordingStoppedPayload, allowed: &[PathBuf], dest: &Path) -> Option<PathBuf> {
    let mut take_at = None;
    let files = std::iter::once(take.path.as_str()).chain(take.parts.iter().map(|p| p.path.as_str()));
    for (i, file) in files.enumerate() {
        let src = Path::new(file);
        if !src.is_file() || !is_own_recording_source(allowed, src) {
            drop_keep_marker(src);
            continue;
        }
        let placed = match place_in_dir_with(src, dest, |from, to| fs::rename(from, to)) {
            Ok(placed) => {
                drop_keep_marker(src);
                placed
            }
            Err(e) => {
                append_crash_log(&format!("session end: recording kept in staging for the next start: {e}"));
                if let Err(e) = fs::write(keep_marker_path(src), b"") {
                    append_crash_log(&format!("session end: keep marker not written: {e}"));
                }
                src.to_path_buf()
            }
        };
        if i == 0 {
            take_at = Some(placed);
        }
    }
    take_at
}

// The files a session end must not lose: the take and every earlier part of its chain.
pub(crate) fn session_end_keep_paths(take: &Path, parts: &[RecordingPartInfo]) -> Vec<PathBuf> {
    std::iter::once(take.to_path_buf()).chain(parts.iter().map(|p| PathBuf::from(&p.path))).collect()
}

// Writes the keep marker beside each file, before the encoder is closed: the flush and the key
// overlay's stop can outlast the time Windows gives the process, and a take that is merely
// sitting in staging unmarked is swept as an undecided leftover at the next start. A marked
// file is saved by the session-end save, or moved into the recordings folder at the next start
// (rescue_marked_takes). Returns how many markers were written.
pub(crate) fn mark_takes_for_keep(files: &[PathBuf]) -> usize {
    let mut written = 0;
    for file in files {
        // An existing marker may name where a move is taking the file.
        if keep_marker_path(file).is_file() {
            written += 1;
            continue;
        }
        match fs::write(keep_marker_path(file), b"") {
            Ok(()) => written += 1,
            Err(e) => append_crash_log(&format!("session end: keep marker not written: {e}")),
        }
    }
    written
}

// A marked take that a prompt has meanwhile attached stays where that prompt looks for it.
pub(crate) fn unmark_attached_takes(staging: &Path, attached: &std::collections::HashSet<String>) {
    let Ok(entries) = fs::read_dir(staging) else { return };
    for entry in entries.flatten() {
        let marker = entry.path();
        if keep_marker_take(&marker).is_some_and(|take| take.is_file() && attached.contains(&pending_key(&take.to_string_lossy()))) {
            log_err("media_files remove keep marker", fs::remove_file(&marker));
        }
    }
}

// The start-up pass over the marked takes. While a prompt cannot be read, its file is unknown:
// every marker waits, so no take moves away from the prompt that names it.
pub(crate) fn settle_marked_takes(staging: &Path, dest: &Path, attached: &std::collections::HashSet<String>, prompts_unreadable: bool, follow: Follow) -> u32 {
    if prompts_unreadable {
        return 0;
    }
    // While the data folder moves, every marker waits for the next start.
    let Ok(_held) = TakeMove::begin() else { return 0 };
    unmark_attached_takes(staging, attached);
    rescue_marked_takes_following(staging, dest, follow)
}

// What has to follow a take to its new place (old path, new path). An error keeps the marker, so
// the next start runs it again.
pub(crate) type Follow<'a> = &'a mut dyn FnMut(&Path, &Path) -> Result<(), String>;

#[cfg(test)]
pub(crate) fn rescue_marked_takes(staging: &Path, dest: &Path) -> u32 {
    rescue_marked_takes_following(staging, dest, &mut |_, _| Ok(()))
}

// The video has arrived at `target`: the follow-up, then the sidecars, then the marker.
fn finish_rescue(take: &Path, target: &Path, follow: Follow) {
    let followed = follow(take, target);
    move_mic_sidecar_alongside(take, target);
    match followed {
        Ok(()) => drop_keep_marker(take),
        Err(e) => append_crash_log(&format!("start-up: saved editor work not moved with a recording: {e}")),
    }
}

// Moves a marked take into `dir`. The marker names the target before the video leaves and stays
// until the follow-up is done, so a start cut off in between finishes the job.
fn rescue_take(take: &Path, dir: &Path, follow: Follow) -> std::io::Result<()> {
    fs::create_dir_all(dir)?;
    if take.parent().and_then(|p| p.canonicalize().ok()).zip(dir.canonicalize().ok()).is_some_and(|(a, b)| a == b) {
        drop_keep_marker(take);
        return Ok(());
    }
    let ext = take.extension().and_then(|e| e.to_str()).unwrap_or("mp4");
    let stem = take.file_stem().and_then(|e| e.to_str()).unwrap_or("Recording");
    let target = reserve_unique_dest_path(dir, stem, ext)?;
    if let Err(e) = fs::write(keep_marker_path(take), target.to_string_lossy().as_bytes()).and_then(|_| move_keeping_marker(take, &target)) {
        let _ = fs::remove_file(&target);
        return Err(e);
    }
    finish_rescue(take, &target, follow);
    Ok(())
}

// Start-up counterpart: every marked take moves into the recordings folder now, and the sidecars
// of a take whose video already arrived follow it. A take the open window holds is left alone, one
// that was on its way into the discard folder is not brought back. Returns how many takes moved.
pub(crate) fn rescue_marked_takes_following(staging: &Path, dest: &Path, follow: Follow) -> u32 {
    let Ok(entries) = fs::read_dir(staging) else { return 0 };
    let mut moved = 0;
    let held = protected_take_paths();
    for entry in entries.flatten() {
        let marker = entry.path();
        let Some(take) = keep_marker_take(&marker) else { continue };
        if held.contains(&take) {
            continue;
        }
        let noted = fs::read_to_string(&marker).ok().filter(|s| !s.is_empty()).map(PathBuf::from);
        let noted_len = noted.as_ref().and_then(|d| fs::metadata(d).ok()).filter(|m| m.is_file()).map(|m| m.len());
        if !take.is_file() {
            if let Some(target) = &noted {
                if noted_len.is_some_and(|len| len > 0) {
                    finish_rescue(&take, target, &mut *follow);
                    continue;
                }
                // The drive is not there right now: try again at a later start.
                if !target.parent().is_some_and(Path::is_dir) && sidecar_left(&take) {
                    continue;
                }
            }
            let _ = fs::remove_file(&marker);
            continue;
        }
        if let Some(target) = &noted {
            if target.parent().and_then(Path::file_name) == Some(std::ffi::OsStr::new(crate::stats::DISCARD_SUBDIR)) {
                let _ = fs::remove_file(&marker);
                continue;
            }
            // A copy to the noted place that was cut short, under any name the user gave it.
            let partial = moving_sibling(target);
            if partial.is_file() && is_unused_file(&partial) {
                log_err("media_files remove partial copy", fs::remove_file(&partial));
            }
            // The empty file that had claimed the name for a move that never happened.
            let claim = target.file_name().and_then(|n| n.to_str()).is_some_and(|n| n.starts_with("rec-"));
            if claim && noted_len == Some(0) {
                let _ = fs::remove_file(target);
            }
            // The copy arrived and only the delete is missing: no second copy. The noted target
            // can also be the take itself, after a save onto its own place.
            let elsewhere = target.canonicalize().ok().zip(take.canonicalize().ok()).is_some_and(|(a, b)| a != b);
            if elsewhere && noted_len.is_some_and(|len| len > 0) && crate::snip::same_content(&take, target).unwrap_or(false) {
                match fs::remove_file(&take) {
                    Ok(()) => {
                        finish_rescue(&take, target, &mut *follow);
                        moved += 1;
                    }
                    Err(e) => append_crash_log(&format!("start-up: a copied recording could not be removed: {e}")),
                }
                continue;
            }
        }
        match rescue_take(&take, dest, &mut *follow) {
            Ok(()) => moved += 1,
            Err(e) => append_crash_log(&format!("start-up: a kept recording could not be moved: {e}")),
        }
    }
    moved
}

// Save/Attach/Edit/Save as in the result dialog: the earlier parts of a "finish and continue"
// take (`take` = that take's last file as the stop reported it) go where the last file went;
// a second take waiting in the list keeps its own parts. `beside_save_as` picks the folder of
// the latest Save as instead of the recordings folder.
#[tauri::command]
pub(crate) async fn save_recording_parts(app: AppHandle, state: State<'_, Db>, beside_save_as: bool, take: String) -> Result<(u32, u32), String> {
    let allowed = recording_source_dirs(&app, &state);
    let custom = lock(&state).settings.ui_texts.get("recordingDir").cloned().unwrap_or_default();
    let dest = if beside_save_as {
        LAST_SAVE_AS_DIR.lock().unwrap_or_else(|e| e.into_inner()).clone().unwrap_or_else(|| recording_dir(&custom))
    } else {
        recording_dir(&custom)
    };
    let held = TakeMove::begin()?;
    // A part can be many gigabytes and the move copies across drives: the list is taken out so
    // the lock is not held for that, and the worker thread does the copying.
    tauri::async_runtime::spawn_blocking(move || {
        let _held = held;
        // A part still being cropped in the background is only moved once that crop ended.
        wait_for_interim_crops(&REC_INTERIM_CROPS, REC_INTERIM_CROP_WAIT);
        with_parts_outside_lock_for(&REC_RESULT_PARTS, Some(&take), |parts| place_recording_parts(parts, &allowed, &dest))
    })
    .await
    .map_err(|e| e.to_string())
}

// How long a quit waits for a running parts save before it goes on.
pub(crate) const REC_PARTS_QUIT_WAIT: std::time::Duration = std::time::Duration::from_secs(30);

// How long a save, discard or quit waits for a part's background crop before it goes on.
pub(crate) const REC_INTERIM_CROP_WAIT: std::time::Duration = std::time::Duration::from_secs(120);

// Held for as long as a parts save runs: a second Save waits for the first instead of finding an
// empty list, and the quit path waits on it too.
static REC_PARTS_GATE: Mutex<()> = Mutex::new(());

// True when no parts save is running, or the one that was finished within `limit`.
pub(crate) fn wait_for_part_saves(limit: std::time::Duration) -> bool {
    let start = std::time::Instant::now();
    loop {
        match REC_PARTS_GATE.try_lock() {
            Err(std::sync::TryLockError::WouldBlock) => {}
            _ => return true,
        }
        if start.elapsed() >= limit {
            return false;
        }
        std::thread::sleep(std::time::Duration::from_millis(25));
    }
}

// Keeps the taken parts visible to the stale sweep while they are copied.
struct PartsInFlight;
impl Drop for PartsInFlight {
    fn drop(&mut self) {
        REC_PARTS_SAVING.lock().unwrap_or_else(|e| e.into_inner()).clear();
    }
}

// Runs `work` on the shared list's current contents without keeping the lock: the entries are
// taken out first, and whatever `work` leaves in the list (parts that could not be moved) is
// put back in front of anything added meanwhile. The taken parts stay listed as in flight (so
// the stale sweep leaves them alone) and a gate lets the quit path wait for the save.
pub(crate) fn with_parts_outside_lock<R>(
    shared: &Mutex<Vec<RecordingPartInfo>>,
    work: impl FnOnce(&mut Vec<RecordingPartInfo>) -> R,
) -> R {
    with_parts_outside_lock_for(shared, None, work)
}

// Adds a stopped take's earlier parts to the result list, tagged with the take's last file. A
// take still waiting there keeps its parts: a new result may arrive before the dialog decided.
pub(crate) fn register_result_parts(shared: &Mutex<Vec<RecordingPartInfo>>, take: &str, parts: &[RecordingPartInfo]) {
    let mut list = shared.lock().unwrap_or_else(|e| e.into_inner());
    list.extend(parts.iter().map(|p| RecordingPartInfo { take: take.to_string(), ..p.clone() }));
}

// Moves the parts of one take (`Some`) or of every take (`None`) out of `list`.
pub(crate) fn split_take_parts(list: &mut Vec<RecordingPartInfo>, take: Option<&str>) -> Vec<RecordingPartInfo> {
    match take {
        None => std::mem::take(list),
        Some(t) => {
            let (mine, rest): (Vec<_>, Vec<_>) = std::mem::take(list).into_iter().partition(|p| p.take == t);
            *list = rest;
            mine
        }
    }
}

// Same as `with_parts_outside_lock`, limited to one take's parts when `take` is given.
pub(crate) fn with_parts_outside_lock_for<R>(
    shared: &Mutex<Vec<RecordingPartInfo>>,
    take: Option<&str>,
    work: impl FnOnce(&mut Vec<RecordingPartInfo>) -> R,
) -> R {
    let _gate = REC_PARTS_GATE.lock().unwrap_or_else(|e| e.into_inner());
    // The shared list stays locked until the taken parts are listed as in flight, so the sweep
    // finds them in one of the two at any moment. Lock order as in protected_take_paths.
    let mut list = shared.lock().unwrap_or_else(|e| e.into_inner());
    let mut mine = split_take_parts(&mut list, take);
    *REC_PARTS_SAVING.lock().unwrap_or_else(|e| e.into_inner()) = mine.clone();
    drop(list);
    let _mark = PartsInFlight;
    let result = work(&mut mine);
    if !mine.is_empty() {
        let mut guard = shared.lock().unwrap_or_else(|e| e.into_inner());
        mine.append(&mut guard);
        *guard = mine;
    }
    result
}

// Discard in the result dialog: the earlier parts go to the discard folder like the last
// file. Returns how many were moved.
pub(crate) fn discard_recording_parts_in(parts: &mut Vec<RecordingPartInfo>, allowed: &[PathBuf], recording_root: &Path) -> u32 {
    let mut moved = 0u32;
    parts.retain(|part| {
        let ok = discard_recording_file_in(allowed, recording_root, Path::new(&part.path)).is_some();
        if ok {
            moved += 1;
        }
        !ok
    });
    moved
}

// Runs on the command pool, not the main thread: it may wait for a part's background crop.
#[tauri::command(async)]
pub(crate) fn discard_recording_parts(app: AppHandle, state: State<'_, Db>, take: String) -> u32 {
    let allowed = recording_source_dirs(&app, &state);
    wait_for_interim_crops(&REC_INTERIM_CROPS, REC_INTERIM_CROP_WAIT);
    let Ok(_held) = TakeMove::begin() else { return 0 };
    discard_take_parts(&REC_RESULT_PARTS, &take, &allowed, &allowed[1])
}

// Only this take's parts go; a failed one stays listed, ahead of the other take's. The list is
// not locked while the files move (a move across drives is a full copy), so a new stop can
// register its parts and the stale sweep can read the list meanwhile.
pub(crate) fn discard_take_parts(shared: &Mutex<Vec<RecordingPartInfo>>, take: &str, allowed: &[PathBuf], recording_root: &Path) -> u32 {
    with_parts_outside_lock_for(shared, Some(take), |mine| discard_recording_parts_in(mine, allowed, recording_root))
}

// The folder picker for the video editor's "choose folder" export target and the batch-export
// dialog. A wrapper around the picker `pick_folder` uses that also remembers the folder as an
// authorized export destination; `pick_folder` stays untouched since other picks
// (attachments, imports, the recordings folder setting) must not widen what an export
// accepts.
#[tauri::command]
pub(crate) async fn pick_export_folder(app: AppHandle, win: tauri::Window) -> Option<String> {
    let label = win.label().to_string();
    let result = tauri::async_runtime::spawn_blocking(move || crate::floating::on_dialog_thread(move || file_dialog_for(&app, &label).pick_folder()).flatten()).await.ok().flatten();
    let _ = win.set_focus();
    if let Some(dir) = &result {
        // remember_export_dest_dir authorizes exporting into this folder right away
        // (export_dest_dir_is_authorized checks it directly); the grant below is the separate
        // one-time authority set_dir needs if the caller saves this folder as the
        // standing preference.
        remember_export_dest_dir(dir);
        grant_picked_dir(dir, "videoExport");
    }
    result.map(|p| p.to_string_lossy().to_string())
}

// Plain "Save": writes straight into recordingDir without a dialog (the common case);
// save_recording_as keeps the free dialog for everything else.
#[tauri::command]
pub(crate) async fn save_recording_now(app: AppHandle, state: State<'_, Db>, src_path: String) -> Result<String, String> {
    // A network spelling is refused on its text, before is_file() would contact the host.
    if is_foreign_network_path(&src_path, &own_storage_dirs(&app, &state)) {
        return Err("source-not-allowed".to_string());
    }
    let src = PathBuf::from(&src_path);
    if !src.is_file() {
        return Err("recording file not found".to_string());
    }
    // place_in_dir moves the file, so refuse anything not proven to be this app's own recording
    // where its capture or an earlier Save/Copy left it.
    if !is_own_recording_source(&take_source_dirs(&app, &state), &src) {
        return Err("source-not-picked".to_string());
    }
    let custom = lock(&state).settings.ui_texts.get("recordingDir").cloned().unwrap_or_default();
    // A cross-drive move is a full copy of a possibly multi-GB file: off the async runtime.
    let held = TakeMove::begin()?;
    let dest = tauri::async_runtime::spawn_blocking(move || {
        let _held = held;
        place_in_dir(&src, &recording_dir(&custom)).map_err(|e| e.to_string())
    })
        .await
        .map_err(|e| e.to_string())??;
    remember_placed_take(&dest);
    Ok(dest.to_string_lossy().to_string())
}

// "Copy", the video counterpart of the screenshot dialog's clipboard copy. A video cannot be
// a bitmap, so the file itself is the clipboard payload (the CF_HDROP path copy_prompt uses
// for any file-attached prompt). It is moved into recordingDir first so the pasted reference
// still resolves after the window closes (see discard_recording_file and closeRecModal on
// the frontend: a copy alone does not count as "saving", so closing without Save, Save
// as... or Attach still deletes it).
//
// The move happens before the clipboard write and is not undone if that write fails, so the
// new location is always returned with a success flag instead of folded into the Err case.
// Otherwise the frontend would keep pointing at the vanished original path and every later
// action would fail with "file not found" although the recording still exists at `dest`.
#[tauri::command]
pub(crate) async fn copy_recording_to_clipboard(app: AppHandle, state: State<'_, Db>, src_path: String) -> Result<(String, bool), String> {
    // What "Save as" wrote stays where the user put it: only its path goes on the clipboard.
    if is_saved_as_take(Path::new(&src_path)) {
        let src = Path::new(&src_path);
        if !src.is_file() {
            return Err("recording file not found".to_string());
        }
        let picked: Vec<PathBuf> = src.parent().map(Path::to_path_buf).into_iter().collect();
        let clip_ok = set_clipboard_file(&src_path, &picked);
        return Ok((src_path, clip_ok));
    }
    // A network spelling is refused on its text, before is_file() would contact the host.
    if is_foreign_network_path(&src_path, &own_storage_dirs(&app, &state)) {
        return Err("source-not-allowed".to_string());
    }
    let src = PathBuf::from(&src_path);
    if !src.is_file() {
        return Err("recording file not found".to_string());
    }
    // Same as save_recording_now: the source must be proven this app's own recording before
    // place_in_dir relocates it.
    if !is_own_recording_source(&take_source_dirs(&app, &state), &src) {
        return Err("source-not-picked".to_string());
    }
    let custom = lock(&state).settings.ui_texts.get("recordingDir").cloned().unwrap_or_default();
    // A cross-drive move is a full copy of a possibly multi-GB file: off the async runtime.
    let held = TakeMove::begin()?;
    let dest = tauri::async_runtime::spawn_blocking(move || {
        let _held = held;
        place_in_dir(&src, &recording_dir(&custom)).map_err(|e| e.to_string())
    })
        .await
        .map_err(|e| e.to_string())??;
    remember_placed_take(&dest);
    let dest_str = dest.to_string_lossy().to_string();
    let clip_ok = set_clipboard_file(&dest_str, &own_storage_dirs(&app, &state));
    Ok((dest_str, clip_ok))
}

// The video editor's "Copy to clipboard" export target: a throwaway file in the app's temp
// folder rather than anywhere the user chose, so it can be swept automatically (see
// sweep_clip_export_temp) without touching a real save.
pub(crate) fn clip_export_path_impl(ext: &str) -> Result<String, String> {
    let dir = std::env::temp_dir().join(brand::TEMP_DIR);
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let safe_ext = if !ext.is_empty() && ext.chars().all(|c| c.is_ascii_alphanumeric()) { ext } else { "mp4" };
    let name = format!("{}-clipexport-{}.{safe_ext}", brand::TEMP_PREFIX, gen_id());
    Ok(dir.join(name).to_string_lossy().to_string())
}

#[tauri::command]
pub(crate) async fn clip_export_path(ext: String) -> Result<String, String> {
    clip_export_path_impl(&ext)
}

// FFmpeg and speech recognition models live in the per-user app folder. The folder is
// independent of the chosen data folder and is unavailable when the profile path is unset.
pub(crate) fn local_app_dir() -> Option<PathBuf> {
    local_app_dir_in(std::env::var_os("LOCALAPPDATA"))
}

pub(crate) fn local_app_dir_in(base: Option<std::ffi::OsString>) -> Option<PathBuf> {
    let base = base.filter(|b| !b.is_empty())?;
    Some(PathBuf::from(base).join(brand::DATA_FOLDER))
}

// recDiscardKeepH has no expert-menu row yet (like recCanvasMode above); 0 disables the
// whole discard-trash cleanup, keeping everything in "verworfen" forever.
pub(crate) fn discard_keep_hours(state: &State<'_, Db>) -> f64 {
    ui_value(&lock(state).settings, "recDiscardKeepH")
}

// The two folders a genuine recording can sit in while a recording command may act on it by
// an IPC path: the capture staging folder (<data>/recordings, where a fresh recording first
// lands) and the configured recordingDir (where Save/Copy leave it before the result window
// closes). Shared by discard/convert/save/copy so they draw the line in one place.
pub(crate) fn recording_source_dirs(app: &AppHandle, state: &State<'_, Db>) -> [PathBuf; 2] {
    let custom = lock(state).settings.ui_texts.get("recordingDir").cloned().unwrap_or_default();
    [data_dir(app).join("recordings"), recording_dir(&custom)]
}

// The folders the user chose to keep the app's files in: the data folder (attachment copies,
// capture staging) and the recording folder. A path inside one is never a foreign network
// path, even when that folder is a share (see is_foreign_network_path).
pub(crate) fn own_storage_dirs(app: &AppHandle, state: &State<'_, Db>) -> Vec<PathBuf> {
    let custom = lock(state).settings.ui_texts.get("recordingDir").cloned().unwrap_or_default();
    let mut dirs = vec![data_dir(app), recording_dir(&custom)];
    dirs.extend(placed_take_dir());
    dirs
}

// Whether `path` is a recording this app produced, in one of `allowed`'s folders, rather than
// an arbitrary file named in a recording command's IPC argument. It is the same "rec-" stem
// plus allowed-parent proof discard_recording_file_in requires, so convert_recording,
// save_recording_now and copy_recording_to_clipboard cannot be made to move, replace or feed
// ffmpeg an unrelated file by a subverted renderer.
pub(crate) fn is_own_recording_source(allowed: &[PathBuf], path: &Path) -> bool {
    is_recording_source_location(allowed, path) && path.is_file()
}

// The location half of is_own_recording_source: the "rec-" stem and an allowed parent, decided
// without ever asking the file system about the file itself. A network path (any UNC spelling,
// through the one shared gate) is refused on its text alone unless it lies inside one of the
// allowed folders themselves, so a refused caller path never makes this machine contact a
// remote host while a recording folder on a share keeps working.
pub(crate) fn is_recording_source_location(allowed: &[PathBuf], path: &Path) -> bool {
    let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
    let raw = path.to_string_lossy();
    if !name.starts_with("rec-") || is_foreign_network_path(&raw, allowed) {
        return false;
    }
    let Some(parent) = path.parent().and_then(|d| d.canonicalize().ok()) else { return false };
    allowed.iter().any(|d| d.canonicalize().map(|c| c == parent).unwrap_or(false))
}

// Whether `sidecar` is exactly the mic capture belonging to `video`, the only sidecar
// mux_mic_track may consume and delete. Checked apart from is_own_recording_source (which
// proves only `video`) so an unrelated path in an allowed folder cannot ride along.
pub(crate) fn is_own_mic_sidecar(video: &Path, sidecar: &Path) -> bool {
    sidecar == video.with_extension("mic.wav")
}

// The one discard trash: "verworfen" inside the configured recording folder, whichever folder
// the discarded take sat in.
pub(crate) fn discard_trash_dir(recording_root: &Path) -> PathBuf {
    recording_root.join(crate::stats::DISCARD_SUBDIR)
}

// Split out so the move logic has a unit test against a plain tempdir, no AppHandle/Db
// needed. Returns the file's new path in the trash of `recording_root` on success.
pub(crate) fn discard_recording_file_in(allowed: &[PathBuf], recording_root: &Path, path: &std::path::Path) -> Option<PathBuf> {
    // The directory check alone would let this touch any file directly inside recordingDir, often
    // the user's normal Videos folder, shared with files this app never made. Every real
    // recording (raw, saved, converted, or moved by Copy) keeps the "rec-" stem that
    // rec_filename/place_in_dir give it; only Save As lets the user pick another name, and that
    // sets recSavedOrAttached first, taking the file out of discard's reach.
    let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
    if !name.starts_with("rec-") {
        return None;
    }
    // A network spelling is refused on its text, before canonicalize() would contact the host;
    // a recording folder that is itself a share keeps working.
    if is_foreign_network_path(&path.to_string_lossy(), allowed) {
        return None;
    }
    let parent = path.parent().and_then(|d| d.canonicalize().ok())?;
    let in_allowed = allowed.iter().any(|d| d.canonicalize().map(|c| c == parent).unwrap_or(false));
    if !in_allowed || !path.is_file() {
        return None;
    }
    // A discarded take must not come back at the next start.
    let _ = fs::remove_file(keep_marker_path(path));
    let trash = discard_trash_dir(recording_root);
    fs::create_dir_all(&trash).ok()?;
    // The trash is shared by every folder a take can come from, so a name already in it is
    // never overwritten.
    let stem = path.file_stem().and_then(|e| e.to_str()).unwrap_or("rec");
    let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("mp4");
    let dest = reserve_unique_dest_path(&trash, stem, ext).ok()?;
    if move_file(path, &dest).is_err() {
        let _ = fs::remove_file(&dest);
        let _ = fs::remove_file(keep_marker_path(path));
        return None;
    }
    stamp_discarded(&dest);
    // A discarded recording takes its mic and key-overlay sidecars (if any) with it, best-effort
    // since most recordings have neither. Both are written next to an mp4 and stay beside the
    // take when it is converted to webm or avi, so every video container takes them along.
    if let Some(ext) = path.extension().and_then(|e| e.to_str()) {
        if ["mp4", "webm", "avi"].iter().any(|v| ext.eq_ignore_ascii_case(v)) {
            let sidecar = path.with_extension("mic.wav");
            if sidecar.is_file() {
                let _ = move_file(&sidecar, &dest.with_extension("mic.wav"));
            }
            #[cfg(windows)]
            {
                let keys = sidecar_path(path, KEYS_SIDECAR_EXT);
                if keys.is_file() {
                    let _ = move_file(&keys, &sidecar_path(&dest, KEYS_SIDECAR_EXT));
                }
            }
        }
    }
    // The camera sidecar takes the same trip regardless of container (camera recordings are webm),
    // so it cannot sit inside the ext-gated block above.
    let cam_sidecar = sidecar_path(path, CAM_SIDECAR_EXT);
    if cam_sidecar.is_file() {
        let _ = move_file(&cam_sidecar, &sidecar_path(&dest, CAM_SIDECAR_EXT));
    }
    let _ = fs::remove_file(keep_marker_path(path));
    Some(dest)
}

// A cancelled take goes to the discard trash like a discarded one, so a mistaken
// Cancel can be undone. A file that cannot be moved there is removed with every sidecar.
pub(crate) fn discard_or_remove_take(path: &std::path::Path, recording_root: &Path) {
    let moved = path.parent().and_then(|dir| discard_recording_file_in(&[dir.to_path_buf()], recording_root, path)).is_some();
    if !moved {
        let _ = fs::remove_file(keep_marker_path(path));
        let _ = fs::remove_file(path);
        // A video that could not be removed stays a take: its sidecars stay with it.
        if !path.exists() {
            for ext in ["mic.wav", KEYS_SIDECAR_EXT, CAM_SIDECAR_EXT] {
                let _ = fs::remove_file(sidecar_path(path, ext));
            }
        }
    }
}

// Discard a not-yet-saved recording. Scoped to the app's recordings folder or the current
// recordingDir (Copy/Save move the working file there before the window closes), never an
// arbitrary webview-supplied path (defense in depth, as delete_screenshot_file). It moves
// into the recording folder's "verworfen" subfolder rather than deleting, so a wrong click
// can be undone (see restore_discarded_recording_impl; the sweep in sweep_recordings_now_result
// eventually clears the subfolder).
#[tauri::command(async)]
pub(crate) fn discard_recording_file(app: AppHandle, state: State<'_, Db>, path: String) -> Result<Option<f64>, String> {
    let custom = lock(&state).settings.ui_texts.get("recordingDir").cloned().unwrap_or_default();
    let allowed = take_source_dirs(&app, &state);
    // The discard folder can lie on another drive, which makes this a copy out of the data folder.
    let _held = TakeMove::begin()?;
    if discard_recording_file_in(&allowed, &recording_dir(&custom), Path::new(&path)).is_some() {
        return Ok(Some(discard_keep_hours(&state)));
    }
    discard_miss(&allowed, &path).map(|()| None)
}

// Why nothing moved: a file that is already gone is nothing to tell, one still there is.
pub(crate) fn discard_miss(allowed: &[PathBuf], path: &str) -> Result<(), String> {
    // A network spelling is refused on its text, before is_file() would contact the host.
    if is_foreign_network_path(path, allowed) || Path::new(path).is_file() {
        return Err("recording-not-discarded".to_string());
    }
    Ok(())
}

// Bare filename only, never a path. Callers reach into a folder's "verworfen" subfolder with a
// name from that folder's own listing; this stops a hand-crafted "../x" from escaping it.
pub(crate) fn is_bare_filename(name: &str) -> bool {
    !name.is_empty() && std::path::Path::new(name).file_name().is_some_and(|f| f == std::ffi::OsStr::new(name))
}

// One entry of the "Recently discarded" list.
#[derive(Serialize, Debug)]
pub(crate) struct DiscardedRecording {
    pub(crate) name: String,
    pub(crate) size: u64,
}

#[cfg(test)]
pub(crate) fn restore_discarded_recording_impl(dir: &str, name: &str, configured: &Path) -> bool {
    restore_discarded_recording_as(dir, name, name, configured)
}

// `held` is the name in the holding folder, which can carry a number the file did not have.
pub(crate) fn restore_discarded_recording_as(dir: &str, held: &str, name: &str, configured: &Path) -> bool {
    if !is_bare_filename(held) || !is_bare_filename(name) {
        return false;
    }
    if !path_matches_configured_dir(std::path::Path::new(dir), configured) {
        return false;
    }
    let trash = discard_trash_dir(std::path::Path::new(dir));
    let src = trash.join(held);
    let dst = std::path::Path::new(dir).join(name);
    // Never overwrites a same-named file that appeared at the old spot since the discard:
    // restoring on top of someone else's recording would be worse than the restore failing.
    if !src.is_file() || dst.exists() || move_file(&src, &dst).is_err() {
        return false;
    }
    restore_write_time(&src, &dst);
    let sidecar_src = src.with_extension("mic.wav");
    if sidecar_src.is_file() {
        let _ = move_file(&sidecar_src, &dst.with_extension("mic.wav"));
    }
    // The key-overlay sidecar leaves the trash with its video instead of staying orphaned.
    let keys_src = sidecar_path(&src, KEYS_SIDECAR_EXT);
    if keys_src.is_file() {
        let _ = move_file(&keys_src, &sidecar_path(&dst, KEYS_SIDECAR_EXT));
    }
    let cam_sidecar_src = sidecar_path(&src, CAM_SIDECAR_EXT);
    if cam_sidecar_src.is_file() {
        let _ = move_file(&cam_sidecar_src, &sidecar_path(&dst, CAM_SIDECAR_EXT));
    }
    true
}

pub(crate) fn delete_discarded_recording_now_impl(dir: &str, name: &str, configured: &Path) -> bool {
    if !is_bare_filename(name) {
        return false;
    }
    if !path_matches_configured_dir(std::path::Path::new(dir), configured) {
        return false;
    }
    let path = discard_trash_dir(std::path::Path::new(dir)).join(name);
    if !path.is_file() {
        return false;
    }
    // The video first: one still held open stays, and must keep its sidecars.
    if fs::remove_file(&path).is_err() {
        return false;
    }
    let _ = fs::remove_file(time_marker_path(&path));
    let _ = fs::remove_file(path.with_extension("mic.wav"));
    // "Delete for good" removes the key-overlay sidecar with its video.
    let _ = fs::remove_file(sidecar_path(&path, KEYS_SIDECAR_EXT));
    let _ = fs::remove_file(sidecar_path(&path, CAM_SIDECAR_EXT));
    true
}

// Older builds also kept a trash inside the capture staging folder (<data>/recordings). At
// startup what is still there joins the one trash of the recording folder, keeping each
// file's discard time and never replacing a name already in it; the emptied folder goes.
// Returns how many videos moved.
pub(crate) fn migrate_staging_discards(staging: &Path, recording_root: &Path) -> u32 {
    let old = discard_trash_dir(staging);
    let target = discard_trash_dir(recording_root);
    if path_matches_configured_dir(&old, &target) || !old.is_dir() {
        return 0;
    }
    let Ok(entries) = fs::read_dir(&old) else { return 0 };
    let mut moved = 0u32;
    for e in entries.flatten() {
        let path = e.path();
        if !is_video_folder_file(&path) { continue; }
        if fs::create_dir_all(&target).is_err() { break; }
        let when = e.metadata().and_then(|m| m.modified()).ok();
        let stem = path.file_stem().and_then(|s| s.to_str()).unwrap_or("rec");
        let ext = path.extension().and_then(|s| s.to_str()).unwrap_or("mp4");
        let Ok(dest) = reserve_unique_dest_path(&target, stem, ext) else { continue };
        if move_file(&path, &dest).is_err() {
            let _ = fs::remove_file(&dest);
            continue;
        }
        if let Some(t) = when {
            if let Ok(f) = fs::OpenOptions::new().write(true).open(&dest) {
                let _ = f.set_modified(t);
            }
        }
        move_mic_sidecar_alongside(&path, &dest);
        let marker = time_marker_path(&path);
        if marker.is_file() {
            log_err("media_files move time marker", move_file(&marker, &time_marker_path(&dest)));
        }
        moved += 1;
    }
    let _ = fs::remove_dir(&old);
    moved
}

// Called by the frontend once the first render + text fit is complete. False = this start stays in
// the tray.
#[tauri::command]
pub(crate) fn show_main_window(app: AppHandle) -> bool {
    if crate::cli::launch_stays_in_tray() {
        return false;
    }
    if let Some(w) = app.get_webview_window("main") {
        if !w.is_visible().unwrap_or(false) {
            // Maximized when last closed: applied only after the show, since maximizing the hidden
            // window during setup does not survive it. Read before the show, whose own resize
            // event already reports the window as not maximized.
            let maximized = app
                .try_state::<Db>()
                .and_then(|s| try_lock_ignoring_poison(&s).map(|store| store.settings.window.is_some_and(|g| g.maximized)))
                .unwrap_or(false);
            let _ = w.show();
            if maximized {
                let _ = w.maximize();
            }
            let _ = w.set_focus();
        }
    }
    true
}

// "Edit prompt" from a pill: bring up the main window and open its edit modal.
#[tauri::command]
pub(crate) async fn edit_prompt_request(app: AppHandle, id: String) -> Result<(), String> {
    show_main(&app);
    let _ = app.emit("edit-prompt", id);
    Ok(())
}
