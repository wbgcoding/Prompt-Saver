use super::*;
use std::sync::atomic::AtomicUsize;

// ---------- ffmpeg: fetched on demand for video export/conversion ----------
//
// ffmpeg runs as a separate subprocess, never linked into this binary, so it carries its own
// licence. The pinned build (gyan.dev's "essentials" release) is GPLv3: MP4/H.264 output is a
// requirement and only the GPL build includes libx264. Shipping it as a separate subprocess
// only requires the licence text and a source pointer (see THIRD-PARTY-NOTICES.md), as OBS
// Studio does, and does not affect this app's own licensing.
pub(crate) const FFMPEG_URL: &str =
    "https://github.com/GyanD/codexffmpeg/releases/download/9.1/ffmpeg-9.1-essentials_build.zip";
pub(crate) const FFMPEG_SHA256: &str = "b9bbbb3acece000cbeec994f856649354e52c773807841e78908374b24d658fd";
// Accept existing downloads from the current release and the previous pinned build.
pub(crate) const FFMPEG_EXE_SHA256: &str = "ed8f66cb877087a96f5bbb40a2944f0e764f2ad8870d5cb647360d912e62bc07";
pub(crate) const FFMPEG_EXE_KNOWN_SHA256: [&str; 2] =
    [FFMPEG_EXE_SHA256, "72a489eccd008c2ec2c0a5856c5c75bc3d8bbfa90166c4566865c246445e6aa3"];
pub(crate) const FFMPEG_ZIP_ENTRY: &str = "ffmpeg-9.1-essentials_build/bin/ffmpeg.exe";
// The zip is ~120 MB (it also carries ffplay.exe, never extracted); the cap is generous so a
// legitimate download is never mistaken for a truncation attempt.
pub(crate) const FFMPEG_ZIP_MAX_BYTES: u64 = 160 * 1024 * 1024;

// Set by `cancel_ffmpeg_download` and polled between chunks; a cancelled or failed download
// leaves nothing behind, so no resumable retry is needed.
pub(crate) static FFMPEG_DOWNLOAD_CANCEL: AtomicBool = AtomicBool::new(false);

// Held for the whole download: a second start (another window) is refused instead of running
// a second 100 MB transfer that shares one cancel flag.
pub(crate) static FFMPEG_DOWNLOAD_RUNNING: AtomicBool = AtomicBool::new(false);

pub(crate) struct FlagClaim(&'static AtomicBool);
impl FlagClaim {
    pub(crate) fn take(flag: &'static AtomicBool) -> Option<Self> {
        flag.compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst).ok().map(|_| Self(flag))
    }
}
impl Drop for FlagClaim {
    fn drop(&mut self) {
        self.0.store(false, Ordering::SeqCst);
    }
}

// Lower-case hex of a digest (the hash output types no longer format as hex themselves).
pub(crate) fn hex_lower(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

// SHA-256 of `bytes` (ring's implementation), as the raw 32 bytes.
pub(crate) fn sha256(bytes: &[u8]) -> Vec<u8> {
    ring::digest::digest(&ring::digest::SHA256, bytes).as_ref().to_vec()
}

pub(crate) fn hex_decode(s: &str) -> Option<Vec<u8>> {
    if !s.len().is_multiple_of(2) || !s.chars().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    (0..s.len()).step_by(2).map(|i| u8::from_str_radix(&s[i..i + 2], 16).ok()).collect()
}

// Both hashes are public and pinned, so this is not timing-attack relevant, but a
// constant-time compare is required, so it never short-circuits on the first differing byte.
pub(crate) fn ct_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0u8;
    for (x, y) in a.iter().zip(b.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

// A local download is shared by portable and installed runs. Never launch an executable
// from PATH, a shared data directory or an old installer. Hash once per file revision so
// listing a folder of recordings does not reread the same executable for every request.
#[derive(PartialEq, Eq)]
struct FfmpegFile {
    path: PathBuf,
    len: u64,
    created: SystemTime,
    modified: SystemTime,
}

pub(crate) fn find_ffmpeg() -> Option<PathBuf> {
    static VERIFIED: Mutex<Option<(FfmpegFile, bool)>> = Mutex::new(None);
    let path = local_app_dir()?.join("ffmpeg.exe");
    let meta = fs::symlink_metadata(&path).ok()?;
    if !meta.is_file() {
        return None;
    }
    let file = FfmpegFile { path: path.clone(), len: meta.len(), created: meta.created().ok()?, modified: meta.modified().ok()? };
    let mut cached = VERIFIED.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((previous, valid)) = cached.as_ref().filter(|(previous, _)| *previous == file) {
        return (*valid).then(|| previous.path.clone());
    }
    let hash = sha256_file_hex(&path).ok()?;
    let valid = FFMPEG_EXE_KNOWN_SHA256.contains(&hash.as_str());
    *cached = Some((file, valid));
    valid.then_some(path)
}

pub(crate) fn ffmpeg_search_path() -> Option<PathBuf> {
    find_ffmpeg()
}

// Reports where ffmpeg was found (if anywhere) so the frontend knows whether to offer the
// download; never called on app start, only when a feature that needs ffmpeg is reached.
#[tauri::command]
pub(crate) async fn ffmpeg_status() -> Option<String> {
    ffmpeg_search_path().map(|p| p.to_string_lossy().to_string())
}

#[tauri::command]
pub(crate) fn cancel_ffmpeg_download() {
    FFMPEG_DOWNLOAD_CANCEL.store(true, Ordering::SeqCst);
}

// How long an accepted download dialog stays valid for the download that follows it.
const FFMPEG_CONSENT_TTL_MS: u64 = 120_000;
// When the consent dialog was last accepted (ms since the epoch), 0 for none.
static FFMPEG_CONSENT_AT_MS: AtomicU64 = AtomicU64::new(0);

// Consumes a recorded consent: true only when one was recorded no longer than the validity
// window before `now_ms`. One-shot, so every download needs its own accepted dialog.
pub(crate) fn take_ffmpeg_consent(slot: &AtomicU64, now_ms: u64) -> bool {
    let at = slot.swap(0, Ordering::SeqCst);
    at != 0 && now_ms >= at && now_ms - at <= FFMPEG_CONSENT_TTL_MS
}

// Called by the confirm dialog's accept path (and nowhere else) right before the download
// starts. A renderer that skips the dialog has no consent for download_ffmpeg to consume.
#[tauri::command]
pub(crate) fn grant_ffmpeg_download_consent() {
    FFMPEG_CONSENT_AT_MS.store(crate::bg_ops::now_ms().max(1), Ordering::SeqCst);
}

// How a finished background job is listed: a user cancel is no failure.
pub(crate) fn bg_op_end_state<T>(result: &Result<T, String>) -> &'static str {
    match result {
        Ok(_) => "done",
        Err(e) if e == "cancelled" => "cancelled",
        Err(_) => "error",
    }
}

// Download, verify, extract and stage ffmpeg.exe. The frontend asks through `confirmDialog()`
// and records the answer with grant_ffmpeg_download_consent; the command refuses to start
// without that one-shot consent. Progress is
// reported via the "ffmpeg-download-progress" event ({downloaded, total}); a cancellation or
// failure leaves nothing behind (nothing is written until the hash is verified).
#[tauri::command]
pub(crate) async fn download_ffmpeg(app: AppHandle) -> Result<String, String> {
    let _claim = FlagClaim::take(&FFMPEG_DOWNLOAD_RUNNING).ok_or_else(|| "ffmpeg-busy".to_string())?;
    if !take_ffmpeg_consent(&FFMPEG_CONSENT_AT_MS, crate::bg_ops::now_ms()) {
        return Err("ffmpeg-consent-missing".to_string());
    }
    if let Some(path) = find_ffmpeg() {
        return Ok(path.to_string_lossy().to_string());
    }
    // Only the claim holder may clear a cancel request.
    FFMPEG_DOWNLOAD_CANCEL.store(false, Ordering::SeqCst);
    push_bg_op(&app, "ffmpeg-download", "ffmpeg-download", "indeterminate", None, None);
    let app_done = app.clone();
    let result = tauri::async_runtime::spawn_blocking(move || download_ffmpeg_blocking(&app))
        .await
        .unwrap_or_else(|e| Err(e.to_string()));
    push_bg_op(&app_done, "ffmpeg-download", "ffmpeg-download", bg_op_end_state(&result), None, None);
    result
}

// Sanity-check this is a zip (local file header "PK\x03\x04") before trusting it further (a
// format guard, not authentication), then verify the pinned SHA-256, constant-time compared.
// A mismatch (truncated body, tampered mirror, wrong asset) is rejected and nothing is
// written, mirroring the updater's fail-closed rule (install_update_blocking). Taking the
// expected hash as a parameter makes a wrong-hash rejection provable in a unit test (see
// `ffmpeg_wrong_hash_is_rejected`).
pub(crate) fn verify_ffmpeg_zip_against(bytes: &[u8], want_hex: &str) -> Result<(), String> {
    if bytes.len() < 4 || &bytes[0..2] != b"PK" {
        return Err("downloaded file is not a valid archive".to_string());
    }
    let got = sha256(bytes);
    let want = hex_decode(want_hex).ok_or_else(|| "bad pinned hash".to_string())?;
    if !ct_eq(&got, &want) {
        return Err("ffmpeg download hash mismatch, rejected".to_string());
    }
    Ok(())
}

pub(crate) fn verify_ffmpeg_zip(bytes: &[u8]) -> Result<(), String> {
    verify_ffmpeg_zip_against(bytes, FFMPEG_SHA256)
}

// The HTTP client for the large downloads (ffmpeg, the installer, the WebView2 bootstrapper).
// ureq's overall request timeout would also bound reading the body, so a slow link could never
// finish a big file; the connect and each single read are bounded instead, which still ends a
// stalled transfer. Proxy variables in the environment are ignored, as before: a stale one
// left behind by a debugging proxy would otherwise break every download without a word.
pub(crate) fn download_agent() -> ureq::Agent {
    download_agent_with(true)
}

// The TLS setup of every HTTP client: ring does the cryptography, as everywhere else in the app.
// rustls marks ring as deprecated only for its missing post-quantum key exchange. The downloads
// are public files, so the app stays with one crypto library.
#[allow(deprecated)]
pub(crate) fn http_tls() -> ureq::tls::TlsConfig {
    ureq::tls::TlsConfig::builder()
        .unversioned_rustls_crypto_provider(std::sync::Arc::new(rustls::crypto::ring::default_provider()))
        .build()
}

// Plain http only for the tests that talk to a local server; every download uses https_only.
pub(crate) fn download_agent_with(https_only: bool) -> ureq::Agent {
    ureq::Agent::config_builder()
        .proxy(None)
        .https_only(https_only)
        .tls_config(http_tls())
        .timeout_connect(Some(std::time::Duration::from_secs(30)))
        .timeout_per_read(Some(std::time::Duration::from_secs(60)))
        .build()
        .into()
}

// The client for the small requests (update check, hash and signature files, release notes),
// with the same proxy rule as download_agent.
pub(crate) fn request_agent() -> ureq::Agent {
    ureq::Agent::config_builder().proxy(None).https_only(true).tls_config(http_tls()).build().into()
}

pub(crate) fn download_ffmpeg_blocking(app: &AppHandle) -> Result<String, String> {
    let resp = download_agent().get(FFMPEG_URL)
        .header("User-Agent", brand::USER_AGENT)
        .call()
        .map_err(|e| format!("download: {}", e))?;
    let total: u64 = resp.headers().get("Content-Length")
        .and_then(|v| v.to_str().ok())
        .and_then(|s| s.parse().ok())
        .unwrap_or(0);
    // Reserve the announced size once instead of regrowing a 100 MB buffer by doubling; a lying
    // header is capped by the limit the loop enforces.
    let mut bytes = Vec::with_capacity(total.min(FFMPEG_ZIP_MAX_BYTES) as usize);
    use std::io::Read;
    let mut reader = resp.into_body().into_reader();
    let mut buf = vec![0u8; 256 * 1024];
    // Progress goes out only when the shown value changes (whole percent, or every MiB without a
    // length): every report locks the store, updates the taskbar and wakes every window, which
    // thousands of times per download slowed the transfer itself.
    let mut last_report: Option<u64> = None;
    loop {
        if FFMPEG_DOWNLOAD_CANCEL.load(Ordering::SeqCst) {
            return Err("cancelled".to_string());
        }
        let n = reader.read(&mut buf).map_err(|e| format!("read: {}", e))?;
        if n == 0 {
            break;
        }
        bytes.extend_from_slice(&buf[..n]);
        if bytes.len() as u64 > FFMPEG_ZIP_MAX_BYTES {
            return Err("download too large / truncated".to_string());
        }
        let done = bytes.len() as u64;
        let pct = (done * 100).checked_div(total).map(|v| v.min(100) as u32);
        let step = pct.map(u64::from).unwrap_or(done >> 20);
        if last_report != Some(step) {
            last_report = Some(step);
            let _ = app.emit("ffmpeg-download-progress", serde_json::json!({ "downloaded": done, "total": total }));
            push_bg_op(app, "ffmpeg-download", "ffmpeg-download", if pct.is_some() { "running" } else { "indeterminate" }, pct, None);
        }
    }
    if FFMPEG_DOWNLOAD_CANCEL.load(Ordering::SeqCst) {
        return Err("cancelled".to_string());
    }
    let _ = app.emit(
        "ffmpeg-download-progress",
        serde_json::json!({ "downloaded": bytes.len() as u64, "total": total, "stage": "extract" }),
    );
    push_bg_op(app, "ffmpeg-download", "ffmpeg-download", "indeterminate", None, None);
    verify_ffmpeg_zip(&bytes)?;
    let dir = local_app_dir().ok_or_else(|| "target dir: no per-user folder".to_string())?;
    fs::create_dir_all(&dir).map_err(|e| format!("target dir: {}", e))?;
    install_ffmpeg_from_zip(&bytes, &dir)
}

// Inflates one archive entry straight into a staged file beside its final name, so
// decompression and disk writes overlap instead of holding the whole 100 MB executable in
// memory first. The staged file is removed on any failure, including a body that is not a
// Windows executable.
fn extract_entry_to(bytes: &[u8], entry_name: &str, staged: &Path) -> Result<(), String> {
    use std::io::{Read, Write};
    let mut archive = zip::ZipArchive::new(std::io::Cursor::new(bytes)).map_err(|e| format!("zip: {}", e))?;
    let mut entry = archive.by_name(entry_name).map_err(|_| "missing".to_string())?;
    let mut head = [0u8; 2];
    entry.read_exact(&mut head).map_err(|_| "invalid-exe".to_string())?;
    if &head != b"MZ" {
        return Err("invalid-exe".to_string());
    }
    let mut write = || -> std::io::Result<()> {
        let mut out = std::io::BufWriter::with_capacity(1 << 20, fs::File::create(staged)?);
        out.write_all(&head)?;
        std::io::copy(&mut entry, &mut out)?;
        out.into_inner().map_err(|e| e.into_error())?.sync_all()
    };
    write().map_err(|e| {
        let _ = fs::remove_file(staged);
        format!("extract: {}", e)
    })
}

// A kill or a power loss while the downloaded ffmpeg is unpacked, or while an old copy is moved
// in, leaves up to about 100 MB under a name no later run uses again. Only those two names go,
// never a file someone has open or one this process is writing.
pub(crate) fn remove_cut_off_tool_files(dir: &Path) -> u32 {
    let Ok(entries) = fs::read_dir(dir) else { return 0 };
    let mut removed = 0;
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        // file_type() does not follow a link, so a link named like a copy is never followed.
        if !is_cut_off_tool_file(&name) || !entry.file_type().is_ok_and(|t| t.is_file()) {
            continue;
        }
        let path = entry.path();
        if crate::media_files::is_unused_file(&path) && fs::remove_file(&path).is_ok() {
            removed += 1;
        }
    }
    removed
}

// ".ffmpeg-<pid>-<stamp>.tmp" and ".migrate-<pid>-ffmpeg.exe.tmp".
fn is_cut_off_tool_file(name: &str) -> bool {
    let Some(stem) = name.strip_suffix(".tmp") else { return false };
    let number = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
    let other_process = |pid: &str| number(pid) && pid.parse::<u32>().ok() != Some(std::process::id());
    if let Some((pid, stamp)) = stem.strip_prefix(".ffmpeg-").and_then(|r| r.split_once('-')) {
        other_process(pid) && number(stamp)
    } else if let Some((pid, tool)) = stem.strip_prefix(".migrate-").and_then(|r| r.split_once('-')) {
        other_process(pid) && tool == "ffmpeg.exe"
    } else {
        false
    }
}

// Stage beside the destination so an interrupted write cannot leave an executable at the
// final name and a same-directory rename installs it atomically.
pub(crate) fn install_ffmpeg_from_zip(bytes: &[u8], dir: &Path) -> Result<String, String> {
    let stamp = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
    let staged = dir.join(format!(".ffmpeg-{}-{}.tmp", std::process::id(), stamp));
    extract_entry_to(bytes, FFMPEG_ZIP_ENTRY, &staged).map_err(|e| match e.as_str() {
        "missing" => "ffmpeg.exe not found inside the downloaded archive".to_string(),
        "invalid-exe" => "extracted file is not a valid executable".to_string(),
        _ => e,
    })?;
    let final_path = dir.join("ffmpeg.exe");
    fs::rename(&staged, &final_path).map_err(|e| {
        let _ = fs::remove_file(&staged);
        format!("install: {}", e)
    })?;
    Ok(final_path.to_string_lossy().to_string())
}

pub(crate) fn sha256_file_hex(path: &Path) -> std::io::Result<String> {
    use std::io::Read;
    let mut file = fs::File::open(path)?;
    let mut hasher = ring::digest::Context::new(&ring::digest::SHA256);
    let mut buf = vec![0u8; 1024 * 1024];
    loop {
        let n = file.read(&mut buf)?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    Ok(hex_lower(hasher.finish().as_ref()))
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum OldToolFate {
    Absent,
    Moved,
    Dropped,
    // Not the pinned build, so possibly the user's own: renamed so nothing searches it any more,
    // never deleted.
    SetAside,
    // Could not be read or moved right now (in use, disk error); tried again at the next start.
    Kept,
}

// An ffmpeg an earlier version downloaded into the data folder is no longer searched
// there (that folder can be shared, so a planted program could run as the user). A copy whose
// SHA-256 equals the pinned build moves to the per-user folder, so nobody downloads 100 MB again;
// any other file under that name might be the user's own ffmpeg, so it is only renamed out of
// the way (see set_old_tool_aside), never deleted. A copy already present at the new place wins.
// Renames `old` to "<name>.unused" (a numbered variant when that exists), in the same folder.
// The file is then no longer found under a program name, yet nothing of the user's is lost.
fn set_old_tool_aside(old: &Path) -> bool {
    let Some(name) = old.file_name().map(|n| n.to_string_lossy().to_string()) else { return false };
    let dir = old.parent().unwrap_or_else(|| Path::new("."));
    let mut target = dir.join(format!("{name}.unused"));
    let mut n = 2;
    while target.exists() {
        target = dir.join(format!("{name}.unused{n}"));
        n += 1;
    }
    fs::rename(old, &target).is_ok()
}

pub(crate) fn migrate_old_media_tool(old: &Path, new_dir: &Path, known_hex: &[&str]) -> OldToolFate {
    if !old.is_file() {
        return OldToolFate::Absent;
    }
    let Some(name) = old.file_name() else { return OldToolFate::Absent };
    let Ok(got) = sha256_file_hex(old) else { return OldToolFate::Kept };
    if !known_hex.iter().any(|want| ct_eq(got.as_bytes(), want.to_ascii_lowercase().as_bytes())) {
        return if set_old_tool_aside(old) { OldToolFate::SetAside } else { OldToolFate::Kept };
    }
    let dest = new_dir.join(name);
    if dest.is_file() {
        return if fs::remove_file(old).is_ok() { OldToolFate::Dropped } else { OldToolFate::Kept };
    }
    if fs::create_dir_all(new_dir).is_err() {
        return OldToolFate::Kept;
    }
    let staged = new_dir.join(format!(".migrate-{}-{}.tmp", std::process::id(), name.to_string_lossy()));
    let placed = fs::rename(old, &dest).is_ok()
        || (fs::copy(old, &staged).is_ok() && fs::rename(&staged, &dest).is_ok() && fs::remove_file(old).is_ok());
    if !placed {
        let _ = fs::remove_file(&staged);
        return OldToolFate::Kept;
    }
    OldToolFate::Moved
}

// A portable app's data and executable can share a folder. Leave the old executable there
// because it may have been placed there manually.
pub(crate) fn migrate_old_ffmpeg(data_dir: &Path, exe_dir: Option<&Path>, local_dir: Option<&Path>) {
    let Some(local_dir) = local_dir else { return };
    let same = |a: &Path, b: &Path| matches!((a.canonicalize(), b.canonicalize()), (Ok(x), Ok(y)) if x == y);
    if exe_dir.is_some_and(|e| same(e, data_dir)) || same(local_dir, data_dir) {
        return;
    }
    let fate = migrate_old_media_tool(&data_dir.join("ffmpeg.exe"), local_dir, &FFMPEG_EXE_KNOWN_SHA256);
    if fate != OldToolFate::Absent {
        append_crash_log(&format!("old ffmpeg.exe in the data folder: {fate:?}"));
    }
}

// ---------- Video conversion (ffmpeg) ----------
//
// MP4/H.264 is what the native recorder writes; a different target format or the lossless
// quality step is produced by this separate background pass with a cancelable progress
// indicator, never inside the recorder. The source MP4 is deleted only once the new file is
// confirmed on disk, so a failed or cancelled run leaves the original recording intact.

pub(crate) static REC_CONVERT_CANCEL: AtomicBool = AtomicBool::new(false);

// Conversions, crops, exports and mic merges in progress: each writes its result beside the
// source, so the data folder stays where it is while one runs.
static VIDEO_JOBS: AtomicUsize = AtomicUsize::new(0);

pub(crate) struct VideoJob;

impl VideoJob {
    pub(crate) fn start() -> VideoJob {
        VIDEO_JOBS.fetch_add(1, Ordering::SeqCst);
        VideoJob
    }

    // For a command: announced first, then the look for a running move. The move claims first
    // and counts second, so one of the two sides always sees the other.
    pub(crate) fn claim() -> Result<VideoJob, String> {
        let job = VideoJob::start();
        if crate::snip::DATA_MOVE_BUSY.load(Ordering::SeqCst) {
            return Err("data-move-busy".to_string());
        }
        Ok(job)
    }
}

impl Drop for VideoJob {
    fn drop(&mut self) {
        VIDEO_JOBS.fetch_sub(1, Ordering::SeqCst);
    }
}

pub(crate) fn video_jobs_running() -> usize {
    VIDEO_JOBS.load(Ordering::SeqCst)
}

#[derive(serde::Serialize, Clone)]
pub(crate) struct ConvertProgressPayload {
    pub(crate) ms: u32,
    // Set by the editor's export, absent from a recording conversion: both share one event
    // name, and a window that listens for just one of them filters on this.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) job: Option<&'static str>,
    // The id the editor gave its export request: an export left running in the background
    // reports on the same event as the next one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) run: Option<String>,
}

#[tauri::command]
pub(crate) fn cancel_recording_convert() {
    REC_CONVERT_CANCEL.store(true, Ordering::SeqCst);
}

// The crop rect a window recording's stop_recording_now just computed, waiting for the
// frontend's automatic post-capture crop step. Only one recording result flow is open at a
// time (as REC_CONVERT_CANCEL assumes). Keyed by path so a crop request for a superseded
// recording (the result modal was discarded and a new recording started) is refused.
// (recording path, crop rect as x, y, w, h)
pub(crate) type PendingRecCrop = Vec<(PathBuf, (u32, u32, u32, u32))>;
pub(crate) static PENDING_REC_CROP: Mutex<PendingRecCrop> = Mutex::new(Vec::new());
// Results wait behind an open result dialog, so several takes can owe a crop at once; a take that
// was saved or discarded without one leaves its entry behind, so only the newest are kept.
const PENDING_REC_CROPS_KEPT: usize = 32;

// Notes what the take at `path` owes, or that it owes nothing.
pub(crate) fn owe_crop(pending: &mut PendingRecCrop, path: &Path, rect: Option<(u32, u32, u32, u32)>) {
    pending.retain(|(p, _)| p != path);
    if let Some(rect) = rect {
        pending.push((path.to_path_buf(), rect));
        let old = pending.len().saturating_sub(PENDING_REC_CROPS_KEPT);
        pending.drain(..old);
    }
}
pub(crate) static REC_CROP_CANCEL: AtomicBool = AtomicBool::new(false);

// Every part a "finish and continue" chain has closed, oldest first. Read when the recording
// stops for real (stop_recording_now) to fill RecordingStoppedPayload.parts, and cleared when
// a new recording starts so a finished chain never leaks into the next result. Empty for a
// plain recording. Each entry keeps its mic sidecar path (both system and mic audio active),
// so a cancel can remove every part's leftover files, not just its video.
pub(crate) static REC_SESSION_PARTS: Mutex<Vec<RecordingPartInfo>> = Mutex::new(Vec::new());

// One entry per interim continuation-part crop running in the background. A cancel of the
// whole take signals each to stop and waits for it before deleting that part's file, so an
// ffmpeg process still reading the source cannot lose that race against the delete. Each
// thread removes its own entry when done, cancelled or not. The string is the cropped part's
// path: an earlier take's crop (its parts wait for a decision) is not the current take's.
pub(crate) type InterimCrop = (Arc<AtomicBool>, std::thread::JoinHandle<()>, String);
pub(crate) static REC_INTERIM_CROPS: Mutex<Vec<InterimCrop>> = Mutex::new(Vec::new());

#[derive(serde::Serialize, Clone)]
pub(crate) struct CropProgressPayload {
    pub(crate) ms: u32,
}

#[tauri::command]
pub(crate) fn cancel_recording_crop() {
    REC_CROP_CANCEL.store(true, Ordering::SeqCst);
}

// Trims a window recording down to the union of every position the window occupied, dropping
// the black margin its fixed multi-display canvas leaves. Reuses run_ffmpeg_to_staged so a
// cancel or failure leaves the original recording untouched; it is a quality nicety a window
// recording never fails to complete without. Progress arrives as "recording-crop-progress"
// ({ms}), shaped like convert_recording's progress event.
#[tauri::command]
pub(crate) async fn crop_recording_to_used_area(app: AppHandle, path: String) -> Result<String, String> {
    crate::require_capture_tools_for(&app)?;
    let _job = VideoJob::claim()?;
    let src = PathBuf::from(&path);
    // Keep the pending crop available for the retry after a consented download.
    let ffmpeg = ffmpeg_search_path().ok_or_else(|| "ffmpeg-missing".to_string())?;
    // Read, not taken: a crop that fails or is cancelled keeps its rect, so a retry from the
    // result dialog still has something to crop.
    let rect = {
        let pending = PENDING_REC_CROP.lock().unwrap_or_else(|e| e.into_inner());
        let parts = REC_RESULT_PARTS.lock().unwrap_or_else(|e| e.into_inner());
        pending_crop_rect(&pending, &parts, &src)
    }
    .ok_or_else(|| "nothing to crop".to_string())?;
    REC_CROP_CANCEL.store(false, Ordering::SeqCst);
    let crop_src = src.clone();
    let result = tauri::async_runtime::spawn_blocking(move || {
        crop_recording_blocking(&ffmpeg, &crop_src, rect, || REC_CROP_CANCEL.load(Ordering::SeqCst), |ms| {
            let _ = app.emit("recording-crop-progress", CropProgressPayload { ms });
        })
    })
    .await
    .map_err(|e| e.to_string())?;
    let mut pending = PENDING_REC_CROP.lock().unwrap_or_else(|e| e.into_inner());
    let mut parts = REC_RESULT_PARTS.lock().unwrap_or_else(|e| e.into_inner());
    finish_crop_slot(&mut pending, &mut parts, &src, &result);
    result
}

// The crop still owed to `src`: the take's own (keyed by its path) or an earlier part's.
#[allow(clippy::type_complexity)]
pub(crate) fn pending_crop_rect(pending: &[(PathBuf, (u32, u32, u32, u32))], parts: &[RecordingPartInfo], src: &Path) -> Option<(u32, u32, u32, u32)> {
    let own = pending.iter().find(|(p, _)| p == src).map(|(_, rect)| *rect);
    own.or_else(|| parts.iter().find(|part| Path::new(&part.path) == src).and_then(|part| part.pending_crop))
}

// A part whose crop did not run: the result dialog and a quit try it again. The part stands in the
// list of the running take, in the one of the results, or for a moment in both.
pub(crate) fn owe_part_crop(src: &Path, rect: (u32, u32, u32, u32)) {
    for list in [&REC_SESSION_PARTS, &REC_RESULT_PARTS] {
        for part in list.lock().unwrap_or_else(|e| e.into_inner()).iter_mut().filter(|part| Path::new(&part.path) == src) {
            part.pending_crop = Some(rect);
        }
    }
}

// Clears the crop owed to `src` once it ran; a failed or cancelled run leaves it in place.
pub(crate) fn finish_crop_slot(pending: &mut PendingRecCrop, parts: &mut [RecordingPartInfo], src: &Path, result: &Result<String, String>) {
    if result.is_err() {
        return;
    }
    owe_crop(pending, src, None);
    for part in parts.iter_mut().filter(|part| Path::new(&part.path) == src) {
        part.pending_crop = None;
    }
}

// crf 16 (not convert_recording's lossless crf 0): a crop-only pass has no reason to balloon
// the file for a difference nobody can see. Audio is copied untouched, since cropping never
// touches timing and re-encoding it would only risk sync drift.
pub(crate) fn crop_recording_blocking(
    ffmpeg: &Path, src: &Path, rect: (u32, u32, u32, u32), is_cancelled: impl Fn() -> bool, mut on_progress: impl FnMut(u32),
) -> Result<String, String> {
    // libx264 requires even dimensions; the offset is floored to even too so chroma stays aligned
    // on the 4:2:0 subsampling grid.
    let (x, y, w, h) = rect;
    let (x, y) = (x & !1, y & !1);
    let (w, h) = ((w & !1).max(2), (h & !1).max(2));
    let _job = VideoJob::start();
    let args = vec![
        // Every audio track stays its own track: the editor needs them apart.
        "-map".to_string(), "0:v:0".to_string(), "-map".to_string(), "0:a?".to_string(),
        "-vf".to_string(), format!("crop={w}:{h}:{x}:{y}"),
        "-c:v".to_string(), "libx264".to_string(), "-crf".to_string(), "16".to_string(), "-preset".to_string(), "veryfast".to_string(),
        "-c:a".to_string(), "copy".to_string(),
    ];
    let staged = run_ffmpeg_to_staged(ffmpeg, src, src, &[], &args, is_cancelled, &mut on_progress)?;
    rename_past_short_locks(&staged, src).map_err(|e| {
        let _ = fs::remove_file(&staged);
        io_error_json(&e)
    })?;
    Ok(src.to_string_lossy().to_string())
}

// `format`: "mp4" | "webm" | "gif". `lossless` means something only for "mp4" (a CRF-0
// re-encode of the same source, the lossless quality step); "webm"/"gif" use fixed settings.
// Progress arrives as "recording-convert-progress" ({ms}: encoded output time so far); the
// frontend knows the total duration from its capture timer and turns it into a percentage.
#[tauri::command]
pub(crate) async fn convert_recording(
    app: AppHandle,
    state: State<'_, Db>,
    src_path: String,
    format: String,
    lossless: bool,
) -> Result<String, String> {
    crate::require_capture_tools_for(&app)?;
    if !is_video_format(&format) {
        return Err("unsupported format".to_string());
    }
    let _job = VideoJob::claim()?;
    let src = PathBuf::from(&src_path);
    // ffmpeg re-encodes this file in place of the source, so an IPC caller that is not the
    // recording UI must not be able to point that at an arbitrary file by naming it in src_path.
    // Confined first: asking whether a UNC path exists would already reach out to that host.
    if !is_recording_source_location(&take_source_dirs(&app, &state), &src) {
        return Err(source_refusal_code(&own_storage_dirs(&app, &state), &src.to_string_lossy()).to_string());
    }
    if !src.is_file() {
        return Err(ffmpeg_error_json(FfmpegErrorKey::Missing, None, ""));
    }
    let ffmpeg = ffmpeg_search_path().ok_or_else(|| "ffmpeg-missing".to_string())?;
    REC_CONVERT_CANCEL.store(false, Ordering::SeqCst);
    push_bg_op(&app, "convert", "convert", "indeterminate", None, Some(src_path.clone()));
    let app_done = app.clone();
    let trash_root = configured_recording_dir(&state);
    let result = tauri::async_runtime::spawn_blocking(move || {
        convert_recording_blocking(&ffmpeg, &src, &format, lossless, &trash_root, || REC_CONVERT_CANCEL.load(Ordering::SeqCst), |ms| {
            let _ = app.emit("recording-convert-progress", ConvertProgressPayload { ms, job: None, run: None });
        })
    })
    .await
    .unwrap_or_else(|e| Err(e.to_string()));
    push_bg_op(&app_done, "convert", "convert", bg_op_end_state(&result), None, None);
    result
}

// A request to "convert" mp4 -> mp4 without the lossless step would overwrite the source with
// an identical copy, so it is rejected as a caller mistake rather than run through ffmpeg. The
// lossless step is the exception (its point is an mp4 -> mp4 re-encode), so same-extension
// alone cannot be the guard.
pub(crate) fn convert_is_noop(same_extension: bool, format: &str, lossless: bool) -> bool {
    same_extension && !(format == "mp4" && lossless)
}

// The formats a recording or an export can be written as. Each key is also the
// file extension it writes.
pub(crate) const VIDEO_FORMATS: [&str; 4] = ["mp4", "webm", "gif", "avi"];

pub(crate) fn is_video_format(format: &str) -> bool {
    VIDEO_FORMATS.contains(&format)
}

// ---------- ffmpeg errors in plain language, one classifier for every caller ----------
//
// ffmpeg's own log lines ("moov atom not found", "Invalid data found when processing input")
// diagnose for someone who knows what they mean, not a message to show a user. Every ffmpeg
// (and ffmpeg-adjacent Windows IO) failure goes through classify_ffmpeg_error() to one of
// these stable keys, translated in all UI languages; the exact wording stays reachable
// as a collapsible "technical details" line, never the headline. A user-triggered cancel is
// handled separately (see is_cancelled() below) and never reaches this classifier.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum FfmpegErrorKey {
    Truncated,
    Unreadable,
    Missing,
    Denied,
    NoSpace,
    OddSize,
    TooLarge,
    Timeout,
    Other,
}

impl FfmpegErrorKey {
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            FfmpegErrorKey::Truncated => "ffErrTruncated",
            FfmpegErrorKey::Unreadable => "ffErrUnreadable",
            FfmpegErrorKey::Missing => "ffErrMissing",
            FfmpegErrorKey::Denied => "ffErrDenied",
            FfmpegErrorKey::NoSpace => "ffErrNoSpace",
            FfmpegErrorKey::OddSize => "ffErrOddSize",
            FfmpegErrorKey::TooLarge => "ffErrTooLarge",
            FfmpegErrorKey::Timeout => "ffErrTimeout",
            FfmpegErrorKey::Other => "ffErrOther",
        }
    }
}

// Ordered by specificity: a truncated file's log also contains generic "Invalid data" noise
// further down, so the more precise match is tried first. Covers ffmpeg's own AVERROR text
// (fixed English POSIX-style strings on every platform); a std::io::Error carries the system's
// language and goes through classify_io_error() instead.
pub(crate) fn classify_ffmpeg_error(text: &str) -> FfmpegErrorKey {
    if text.contains("moov atom not found") {
        FfmpegErrorKey::Truncated
    } else if text.contains("No such file or directory")
        || text.contains("cannot find the file")
        || text.contains("cannot find the path")
    {
        FfmpegErrorKey::Missing
    } else if text.contains("Permission denied") || text.contains("Access is denied") {
        FfmpegErrorKey::Denied
    } else if text.contains("No space left on device") || text.contains("There is not enough space") {
        FfmpegErrorKey::NoSpace
    } else if text.contains("Unknown encoder") || text.contains("Encoder not found") {
        FfmpegErrorKey::Other
    } else if text.contains("not divisible by 2") || text.contains("dimensions not divisible") {
        FfmpegErrorKey::OddSize
    } else if text.contains("Cannot allocate memory") || text.contains("dimensions too large") {
        FfmpegErrorKey::TooLarge
    } else if text.contains("Invalid data found when processing input") {
        FfmpegErrorKey::Unreadable
    } else {
        FfmpegErrorKey::Other
    }
}

// A failed spawn, write or rename: decided by the Windows code, since the message is written in
// the system's language.
pub(crate) fn classify_io_error(e: &std::io::Error) -> FfmpegErrorKey {
    match e.raw_os_error() {
        Some(5 | 32 | 33) => FfmpegErrorKey::Denied,
        Some(2 | 3) => FfmpegErrorKey::Missing,
        Some(39 | 112) => FfmpegErrorKey::NoSpace,
        _ => classify_ffmpeg_error(&e.to_string()),
    }
}

pub(crate) fn io_error_json(e: &std::io::Error) -> String {
    ffmpeg_error_json(classify_io_error(e), None, &e.to_string())
}

// A virus scanner, indexer or sync client may hold a just written file for a moment. Access
// denied, in use and locked are tried again for about five seconds; anything else is final.
pub(crate) fn rename_past_short_locks(from: &Path, to: &Path) -> std::io::Result<()> {
    let mut tries = 0;
    loop {
        match fs::rename(from, to) {
            Err(e) if tries < 20 && matches!(e.raw_os_error(), Some(5 | 32 | 33)) => {
                tries += 1;
                std::thread::sleep(std::time::Duration::from_millis(250));
            }
            done => return done,
        }
    }
}

// Capped in lines rather than characters, so a run with many short diagnostic lines is not
// cut off mid-sentence; a sane bound on the collapsible "technical details" text, not a
// user-facing setting.
pub(crate) const FFMPEG_ERROR_TAIL_LINES: usize = 20;

// How much of ffmpeg's stderr a run keeps: far more than the error tail needs, far less than a
// noisy export can print.
pub(crate) const FFMPEG_STDERR_KEEP_BYTES: usize = 64 * 1024;

// Appends `chunk` and drops the oldest bytes beyond `cap`, so `buf` always holds the newest ones.
pub(crate) fn push_bounded_tail(buf: &mut Vec<u8>, chunk: &[u8], cap: usize) {
    buf.extend_from_slice(chunk);
    if buf.len() > cap {
        buf.drain(..buf.len() - cap);
    }
}

pub(crate) fn tail_lines(text: &str, n: usize) -> String {
    let lines: Vec<&str> = text.lines().collect();
    let start = lines.len().saturating_sub(n);
    lines[start..].join("\n")
}

#[derive(serde::Serialize)]
pub(crate) struct FfmpegErrorPayload {
    pub(crate) key: &'static str,
    pub(crate) code: Option<i32>,
    pub(crate) raw: String,
}

// The one place an ffmpeg failure becomes the string a Tauri command returns: a small JSON
// envelope the frontend's shared parseFfmpegError() unwraps, instead of a copy of this
// classify-and-format logic per call site.
pub(crate) fn ffmpeg_error_json(key: FfmpegErrorKey, code: Option<i32>, raw_text: &str) -> String {
    let payload = FfmpegErrorPayload { key: key.as_str(), code, raw: tail_lines(raw_text, FFMPEG_ERROR_TAIL_LINES) };
    serde_json::to_string(&payload).unwrap_or_else(|_| key.as_str().to_string())
}

// The crash-log form of an ffmpeg error string: the envelope's raw lines joined with ` | `
// instead of the JSON text, so no escaped line break reaches the path scrubber. Anything that
// is not the envelope is returned unchanged.
pub(crate) fn ffmpeg_error_log_text(err: &str) -> String {
    #[derive(serde::Deserialize)]
    struct Envelope {
        key: String,
        #[serde(default)]
        raw: String,
    }
    match serde_json::from_str::<Envelope>(err) {
        Ok(env) => {
            let lines: Vec<&str> = env.raw.lines().map(str::trim).filter(|l| !l.is_empty()).collect();
            format!("{}: {}", env.key, lines.join(" | "))
        }
        Err(_) => err.to_string(),
    }
}

// A Windows job object that kills everything assigned to it when its last handle closes,
// which includes this process ending for any reason. Without it a quit or crash during an
// export leaves ffmpeg alive and still writing its staged file into the user's folder.
pub(crate) struct KillOnCloseJob(pub(crate) windows::Win32::Foundation::HANDLE);

// A job handle is a plain kernel object handle, usable from any thread.
unsafe impl Send for KillOnCloseJob {}
unsafe impl Sync for KillOnCloseJob {}

impl KillOnCloseJob {
    pub(crate) fn new() -> Option<Self> {
        use windows::Win32::System::JobObjects::{
            CreateJobObjectW, JobObjectExtendedLimitInformation, SetInformationJobObject,
            JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
        };
        unsafe {
            let handle = CreateJobObjectW(None, None).ok()?;
            let mut info: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = std::mem::zeroed();
            info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
            let set = SetInformationJobObject(
                handle,
                JobObjectExtendedLimitInformation,
                &info as *const _ as *const std::ffi::c_void,
                std::mem::size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
            );
            if set.is_err() {
                let _ = windows::Win32::Foundation::CloseHandle(handle);
                return None;
            }
            Some(KillOnCloseJob(handle))
        }
    }

    pub(crate) fn assign(&self, child: &std::process::Child) -> bool {
        use std::os::windows::io::AsRawHandle;
        use windows::Win32::System::JobObjects::AssignProcessToJobObject;
        let process = windows::Win32::Foundation::HANDLE(child.as_raw_handle());
        unsafe { AssignProcessToJobObject(self.0, process).is_ok() }
    }
}

impl Drop for KillOnCloseJob {
    fn drop(&mut self) {
        unsafe {
            let _ = windows::Win32::Foundation::CloseHandle(self.0);
        }
    }
}

// The app's own job, created on first use and never closed before the process ends. None when
// the OS refused: children then run unsupervised.
pub(crate) fn app_job() -> Option<&'static KillOnCloseJob> {
    static JOB: std::sync::OnceLock<Option<KillOnCloseJob>> = std::sync::OnceLock::new();
    JOB.get_or_init(KillOnCloseJob::new).as_ref()
}

// Spawns `cmd` and puts the child into `job`. A failed assignment is not an error:
// the child still runs, it just is not covered.
pub(crate) fn spawn_in_job(cmd: &mut std::process::Command, job: Option<&KillOnCloseJob>) -> std::io::Result<std::process::Child> {
    let child = cmd.spawn()?;
    if let Some(job) = job {
        if !job.assign(&child) {
            append_crash_log("could not put a helper process into the app job object");
        }
    }
    Ok(child)
}

// The error text a helper that ran out of time hands to the window (mapped in its error
// table); the io error itself carries `ErrorKind::TimedOut`.
pub(crate) const FFMPEG_TIMEOUT_ERR: &str = "ffmpeg-timeout";

// Waits for `child` for at most `timeout`, polling every 50 ms. Past the limit the child is
// killed and reaped and the result is a `TimedOut` error: a stalled network file or a hung
// drive must not leave a command pending for good.
pub(crate) fn wait_with_deadline(child: &mut std::process::Child, timeout: Duration) -> std::io::Result<std::process::ExitStatus> {
    let deadline = std::time::Instant::now() + timeout;
    loop {
        if let Some(status) = child.try_wait()? {
            return Ok(status);
        }
        if std::time::Instant::now() >= deadline {
            let _ = child.kill();
            let _ = child.wait();
            return Err(std::io::Error::new(std::io::ErrorKind::TimedOut, FFMPEG_TIMEOUT_ERR));
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}

// What a failed helper run says: the timeout sentinel as is, anything else as the
// "could not start" text the window already knows.
pub(crate) fn tool_run_error(tool: &str, e: &std::io::Error) -> String {
    if e.kind() == std::io::ErrorKind::TimedOut {
        FFMPEG_TIMEOUT_ERR.to_string()
    } else {
        format!("could not start {tool}: {e}")
    }
}

// `Command::status()` for a helper that should die with the app, with a time limit.
pub(crate) fn status_in_job(cmd: &mut std::process::Command, timeout: Duration) -> std::io::Result<std::process::ExitStatus> {
    let mut child = spawn_in_job(cmd, app_job())?;
    wait_with_deadline(&mut child, timeout)
}

// `Command::output()` for a helper that should die with the app, with a time limit. Both
// pipes are drained on their own threads while the child runs (a full pipe would stall it);
// after a timeout those threads end when the killed child's pipes close.
pub(crate) fn output_in_job(cmd: &mut std::process::Command, timeout: Duration) -> std::io::Result<std::process::Output> {
    use std::io::Read;
    cmd.stdout(std::process::Stdio::piped());
    cmd.stderr(std::process::Stdio::piped());
    let mut child = spawn_in_job(cmd, app_job())?;
    let drain = |pipe: Option<Box<dyn Read + Send>>| {
        pipe.map(|mut p| {
            std::thread::spawn(move || {
                let mut buf = Vec::new();
                let _ = p.read_to_end(&mut buf);
                buf
            })
        })
    };
    let out_reader = drain(child.stdout.take().map(|p| Box::new(p) as Box<dyn Read + Send>));
    let err_reader = drain(child.stderr.take().map(|p| Box::new(p) as Box<dyn Read + Send>));
    let status = wait_with_deadline(&mut child, timeout)?;
    let collect = |h: Option<std::thread::JoinHandle<Vec<u8>>>| h.map(|h| h.join().unwrap_or_default()).unwrap_or_default();
    Ok(std::process::Output { status, stdout: collect(out_reader), stderr: collect(err_reader) })
}

// Where run_ffmpeg_to_staged notes the staged files it has in flight, one path per line, so a
// start after a killed run can remove what the dead process left in the user's folders. Set
// once at start-up; without it nothing is recorded.
pub(crate) static EXPORT_JOURNAL: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();
pub(crate) static EXPORT_JOURNAL_LOCK: Mutex<()> = Mutex::new(());

// One line per staged file: `host<TAB>pid<TAB>path`. The data folder may be shared between
// machines, so a line is only acted on by the host that wrote it.
pub(crate) fn journal_lines(journal: &Path) -> Vec<String> {
    fs::read_to_string(journal)
        .map(|t| t.lines().filter(|l| !l.is_empty()).map(String::from).collect())
        .unwrap_or_default()
}

pub(crate) fn journal_line(host: &str, pid: u32, staged: &Path) -> String {
    format!("{}\t{}\t{}", host.replace(['\t', '\r', '\n'], " "), pid, staged.to_string_lossy())
}

pub(crate) fn parse_journal_line(line: &str) -> Option<(&str, u32, &str)> {
    let mut it = line.splitn(3, '\t');
    let host = it.next()?;
    let pid = it.next()?.parse().ok()?;
    let path = it.next()?;
    Some((host, pid, path))
}

// Atomic replace: a reader never sees a half-written list.
pub(crate) fn journal_write(journal: &Path, lines: &[String]) {
    if lines.is_empty() {
        let _ = fs::remove_file(journal);
    } else {
        let tmp = journal.with_extension(format!("tmp{}", std::process::id()));
        if fs::write(&tmp, lines.join("\n") + "\n").is_ok() && fs::rename(&tmp, journal).is_err() {
            let _ = fs::remove_file(&tmp);
        }
    }
}

// Clears a journal lock older than ten seconds, true when it did. The lock is first renamed to
// a name of its own, so of two processes that both judged it stale only one can win the rename,
// and the loser can no longer delete the fresh lock the winner creates next. A lock that turns
// out fresh after all (it was replaced between the check and the rename) is linked back.
pub(crate) fn take_over_stale_lock(lock: &Path) -> bool {
    let age_of = |p: &Path| fs::metadata(p).and_then(|m| m.modified()).ok().and_then(|t| t.elapsed().ok());
    let stale = |p: &Path| age_of(p).is_some_and(|age| age > Duration::from_secs(10));
    if !stale(lock) {
        return false;
    }
    let mut name = lock.file_name().unwrap_or_default().to_os_string();
    name.push(format!(".stale-{}", std::process::id()));
    let taken = lock.with_file_name(name);
    if fs::rename(lock, &taken).is_err() {
        return false;
    }
    if stale(&taken) {
        let _ = fs::remove_file(&taken);
        return true;
    }
    let _ = fs::hard_link(&taken, lock);
    let _ = fs::remove_file(&taken);
    false
}

// Read-modify-write across processes: the in-process mutex covers threads, a create-new lock
// file covers a second local instance. A lock older than ten seconds belongs to a dead run
// and is taken over; if it cannot be had within a second the change runs unlocked rather than
// blocking an export.
pub(crate) fn with_journal_lock<R>(journal: &Path, f: impl FnOnce() -> R) -> R {
    let _guard = EXPORT_JOURNAL_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let lock = journal.with_extension("lock");
    let mut held = false;
    for _ in 0..20 {
        if fs::OpenOptions::new().write(true).create_new(true).open(&lock).is_ok() {
            held = true;
            break;
        }
        if !take_over_stale_lock(&lock) {
            std::thread::sleep(Duration::from_millis(50));
        }
    }
    let out = f();
    if held {
        let _ = fs::remove_file(&lock);
    }
    out
}

pub(crate) fn export_journal_add(journal: &Path, staged: &Path) {
    with_journal_lock(journal, || {
        let mut lines = journal_lines(journal);
        lines.push(journal_line(&local_host_name(), std::process::id(), staged));
        journal_write(journal, &lines);
    });
}

pub(crate) fn export_journal_remove(journal: &Path, staged: &Path) {
    with_journal_lock(journal, || {
        let mine = journal_line(&local_host_name(), std::process::id(), staged);
        let lines: Vec<String> = journal_lines(journal).into_iter().filter(|l| *l != mine).collect();
        journal_write(journal, &lines);
    });
}

// The process id in a `.export-<pid>-<stamp>.<ext>` staged name, and only for a name of
// exactly that shape: the journal is never trusted to name other files.
pub(crate) fn staged_export_pid(path: &Path) -> Option<u32> {
    let name = path.file_name()?.to_str()?;
    let rest = name.strip_prefix(".export-")?;
    let (pid, tail) = rest.split_once('-')?;
    let (stamp, ext) = tail.split_once('.')?;
    if stamp.is_empty() || !stamp.bytes().all(|b| b.is_ascii_digit()) || ext.is_empty() {
        return None;
    }
    pid.parse().ok()
}

// Only a local absolute path may be deleted from a journal line: a UNC, other network or
// relative path would make every start talk to a host the journal's writer picked.
pub(crate) fn is_local_absolute_path(raw: &str) -> bool {
    if raw.starts_with("\\\\") || raw.starts_with("//") {
        return false;
    }
    let b = raw.as_bytes();
    if b.len() < 3 || !b[0].is_ascii_alphabetic() || b[1] != b':' || (b[2] != b'\\' && b[2] != b'/') {
        return false;
    }
    let root: Vec<u16> = crate::win_windows::to_wide_nul(&format!("{}:\\", b[0] as char));
    const DRIVE_REMOTE: u32 = 4;
    unsafe { windows::Win32::Storage::FileSystem::GetDriveTypeW(windows::core::PCWSTR(root.as_ptr())) != DRIVE_REMOTE }
}

// Removes the staged files of runs on this host whose process is gone and forgets them. Lines
// of other hosts are kept verbatim (a pid means nothing there); a file whose process is still
// alive stays listed. Callers skip this in a read-only instance.
pub(crate) fn sweep_stale_exports(journal: &Path, host: &str, is_alive: impl Fn(u32) -> bool) {
    with_journal_lock(journal, || {
        let mut keep: Vec<String> = Vec::new();
        for line in journal_lines(journal) {
            let Some((line_host, pid, raw)) = parse_journal_line(&line) else {
                continue; // not a line this version wrote: forgotten, never deleted
            };
            if line_host != host {
                keep.push(line);
                continue;
            }
            if !is_local_absolute_path(raw) {
                continue; // network or relative: forgotten, never deleted
            }
            let path = PathBuf::from(raw);
            match staged_export_pid(&path) {
                Some(name_pid) if name_pid == pid && (pid == std::process::id() || is_alive(pid)) => keep.push(line),
                Some(name_pid) if name_pid == pid => {
                    let _ = fs::remove_file(&path);
                }
                _ => {} // not one of ours: dropped from the list, never deleted
            }
        }
        journal_write(journal, &keep);
    });
}

// A last-resort net against a hung ffmpeg process. It measures silence, not total run time: a
// long recording legitimately encodes for hours, and every progress tick restarts the clock,
// so only a process that has stopped reporting progress for this long is killed.
pub(crate) const FFMPEG_STALL_SECS: u64 = 5 * 60;

// The AAC encoder of ffmpeg 9.1 has three coders. The one it picks by itself and the older
// "twoloop" both loop forever on some mono sounds, for example silence followed by a tone, and the
// export never ends. "fast" always comes to an end and sounds no worse at the bitrates used here.
pub(crate) const AAC_ENCODER: [&str; 4] = ["-c:a", "aac", "-aac_coder", "fast"];

pub(crate) fn ffmpeg_stalled(secs_since_progress: u64) -> bool {
    secs_since_progress > FFMPEG_STALL_SECS
}

// What one line of `-progress pipe:1` says about the run. A numeric time is a position; the
// block's own `progress=` line (and an `out_time_ms=N/A`, which a GIF palette pass prints until
// it has read the whole input) only proves ffmpeg is still reporting, so it restarts the stall
// clock without moving the bar.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum ProgressTick {
    Time(u32),
    Alive,
    None,
}

pub(crate) fn progress_tick(line: &str) -> ProgressTick {
    if let Some(v) = line.strip_prefix("out_time_ms=") {
        return match v.trim().parse::<i64>() {
            Ok(us) => ProgressTick::Time((us / 1000).max(0) as u32),
            Err(_) => ProgressTick::Alive,
        };
    }
    if line.starts_with("progress=") {
        return ProgressTick::Alive;
    }
    ProgressTick::None
}

// A long filter graph (one overlay term per key press, say) can pass the 32767-character
// command-line limit, so the editor hands it to ffmpeg as a file. The file sits beside the
// output under a `.export-<pid>-<stamp>` name and in the same journal as the staged output, so
// a killed run's leftover is swept on the next start like any other export temp.
pub(crate) fn filter_script_path(dst: &Path) -> PathBuf {
    let stamp = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
    dst.with_file_name(format!(".export-{}-{}.ffgraph", std::process::id(), stamp))
}

pub(crate) fn write_filter_script(dst: &Path, graph: &str) -> Result<PathBuf, String> {
    let path = filter_script_path(dst);
    if let Some(journal) = EXPORT_JOURNAL.get() {
        export_journal_add(journal, &path);
    }
    if let Err(e) = fs::write(&path, graph) {
        remove_filter_script(&path);
        return Err(io_error_json(&e));
    }
    Ok(path)
}

pub(crate) fn remove_filter_script(path: &Path) {
    let _ = fs::remove_file(path);
    if let Some(journal) = EXPORT_JOURNAL.get() {
        export_journal_remove(journal, path);
    }
}

// Shared by convert_recording and the video editor's export (one export path): spawns ffmpeg
// with the given output-side arguments, streams `-progress pipe:1` into `on_progress`, tails
// stderr for the error message on failure, and stages the result under a unique temp name in
// `dst`'s own directory. The caller renames it into place only once it is confirmed complete,
// so a failed or cancelled run never leaves a half-written file at any real name. Neither
// caller talks to the ffmpeg process directly.
pub(crate) fn run_ffmpeg_to_staged(
    ffmpeg: &Path,
    src: &Path,
    dst: &Path,
    input_args: &[String],
    output_args: &[String],
    is_cancelled: impl Fn() -> bool,
    mut on_progress: impl FnMut(u32),
) -> Result<PathBuf, String> {
    use std::os::windows::process::CommandExt;
    let ext = dst.extension().and_then(|e| e.to_str()).unwrap_or("mp4");
    let stamp = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
    let staged = dst.with_file_name(format!(".export-{}-{}.{}", std::process::id(), stamp, ext));
    let mut cmd = std::process::Command::new(ffmpeg);
    cmd.args(["-y", "-hide_banner"]);
    cmd.args(input_args);
    cmd.arg("-i").arg(src).args(["-progress", "pipe:1", "-nostats"]);
    cmd.args(output_args);
    cmd.arg(&staged);
    cmd.creation_flags(CREATE_NO_WINDOW);
    cmd.stdin(std::process::Stdio::null());
    cmd.stdout(std::process::Stdio::piped());
    cmd.stderr(std::process::Stdio::piped());
    let journal = EXPORT_JOURNAL.get();
    if let Some(journal) = journal {
        export_journal_add(journal, &staged);
    }
    let forget_staged = || {
        if let Some(journal) = journal {
            export_journal_remove(journal, &staged);
        }
    };
    let mut child = match spawn_in_job(&mut cmd, app_job()) {
        Ok(c) => c,
        Err(e) => {
            forget_staged();
            return Err(io_error_json(&e));
        }
    };

    // ffmpeg's normal log on stderr is drained on its own thread so a full OS pipe buffer can
    // never block the stdout progress reader below; only its text is kept (tailed below) for the
    // error message on a failure.
    let stderr_thread = child.stderr.take().map(|mut pipe| {
        std::thread::spawn(move || {
            use std::io::Read;
            let mut tail = Vec::new();
            let mut chunk = [0u8; 8192];
            // Read to the end so the pipe never fills up, but keep only the last bytes: a damaged
            // input can make ffmpeg warn on every frame for the whole export.
            while let Ok(n) = pipe.read(&mut chunk) {
                if n == 0 {
                    break;
                }
                push_bounded_tail(&mut tail, &chunk[..n], FFMPEG_STDERR_KEEP_BYTES);
            }
            String::from_utf8_lossy(&tail).into_owned()
        })
    });

    // stdout carries `-progress pipe:1`'s machine-readable "key=value" lines, one flush per line,
    // unlike the carriage-return-redrawn stats ffmpeg prints to stderr. `out_time_ms` is ffmpeg's
    // name for a value that is actually in microseconds, hence the /1000 below. A thread reads the
    // lines and hands the parsed values over a channel, so this loop wakes every 200 ms whether or
    // not ffmpeg printed anything: a cancel or the stall limit takes effect even
    // while ffmpeg is silent (probing a huge input, a stalled source), not only at its next
    // progress line.
    let mut last_progress = std::time::Instant::now();
    let mut timed_out = false;
    if let Some(stdout) = child.stdout.take() {
        let (tx, rx) = std::sync::mpsc::channel::<Option<u32>>();
        std::thread::spawn(move || {
            use std::io::BufRead;
            for line in std::io::BufReader::new(stdout).lines() {
                let Ok(line) = line else { break };
                let tick = match progress_tick(&line) {
                    ProgressTick::Time(ms) => Some(Some(ms)),
                    ProgressTick::Alive => Some(None),
                    ProgressTick::None => None,
                };
                if let Some(tick) = tick {
                    if tx.send(tick).is_err() {
                        break;
                    }
                }
            }
        });
        loop {
            match rx.recv_timeout(std::time::Duration::from_millis(200)) {
                Ok(tick) => {
                    last_progress = std::time::Instant::now();
                    if let Some(ms) = tick {
                        on_progress(ms);
                    }
                }
                Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {}
                Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => break,
            }
            if is_cancelled() {
                let _ = child.kill();
                break;
            }
            if ffmpeg_stalled(last_progress.elapsed().as_secs()) {
                timed_out = true;
                let _ = child.kill();
                break;
            }
        }
    }

    let status = match child.wait() {
        Ok(s) => s,
        Err(e) => {
            // Forgotten from the journal, so the startup sweep would never find it: remove it here.
            forget_staged();
            let _ = fs::remove_file(&staged);
            return Err(io_error_json(&e));
        }
    };
    let stderr_text = stderr_thread.and_then(|t| t.join().ok()).unwrap_or_default();
    // ffmpeg is gone: from here the staged file is either handed back or removed by this function.
    forget_staged();

    if is_cancelled() {
        let _ = fs::remove_file(&staged);
        return Err("cancelled".to_string());
    }
    if timed_out {
        let _ = fs::remove_file(&staged);
        return Err(ffmpeg_error_json(FfmpegErrorKey::Timeout, status.code(), &stderr_text));
    }
    if !status.success() {
        let _ = fs::remove_file(&staged);
        let key = classify_ffmpeg_error(&stderr_text);
        return Err(ffmpeg_error_json(key, status.code(), &stderr_text));
    }
    if !staged.is_file() {
        return Err(ffmpeg_error_json(FfmpegErrorKey::Other, None, "ffmpeg reported success but wrote no output"));
    }
    Ok(staged)
}

// A GIF's palette is known only after the last frame. Made and applied in one graph, every decoded
// frame waits in memory for it, so a first pass writes the palette to a picture and a second one
// applies it. The palette graph ends in [vout] and [vtick]; the second goes nowhere and is there
// because ffmpeg reports no position while it writes a single picture. The GIF graph takes the
// palette as input 1 and ends in [vout]. Each pass fills half of the reported time.
#[allow(clippy::too_many_arguments)]
pub(crate) fn run_gif_to_staged(
    ffmpeg: &Path,
    src: &Path,
    dst: &Path,
    input_args: &[String],
    limit_args: &[String],
    palette_graph: &[String],
    gif_graph: &[String],
    is_cancelled: impl Fn() -> bool,
    mut on_progress: impl FnMut(u32),
) -> Result<PathBuf, String> {
    let mut args = palette_graph.to_vec();
    args.extend_from_slice(limit_args);
    args.extend(["-map", "[vtick]", "-f", "null", "-"].map(String::from));
    args.extend_from_slice(limit_args);
    args.extend(["-map", "[vout]", "-frames:v", "1", "-update", "1"].map(String::from));
    let mut half = 0;
    let palette = run_ffmpeg_to_staged(ffmpeg, src, &dst.with_extension("png"), input_args, &args, &is_cancelled, |ms| {
        half = half.max(ms / 2);
        on_progress(half);
    })?;
    // The first run dropped the picture from the journal; it is still a leftover until the GIF is done.
    if let Some(journal) = EXPORT_JOURNAL.get() {
        export_journal_add(journal, &palette);
    }
    // png_pipe reads the one file as named: a "%" in a folder name is not taken for a number pattern.
    let mut args: Vec<String> = ["-f", "png_pipe", "-i"].map(String::from).to_vec();
    args.push(palette.to_string_lossy().to_string());
    args.extend_from_slice(gif_graph);
    args.extend_from_slice(limit_args);
    args.extend(["-map", "[vout]"].map(String::from));
    let staged = run_ffmpeg_to_staged(ffmpeg, src, dst, input_args, &args, &is_cancelled, |ms| on_progress(half.saturating_add(ms / 2)));
    remove_filter_script(&palette);
    staged
}

// The name a conversion writes to. A different file already holding `dst` (an earlier rec.webm
// beside rec.mp4) is never replaced: the result gets `<stem>-1.<ext>`, `-2` and so on. The
// source's own path stays as it is, since the lossless mp4 pass replaces it in place.
pub(crate) fn free_convert_target(dst: &Path, src: &Path) -> PathBuf {
    if dst.as_os_str().eq_ignore_ascii_case(src.as_os_str()) {
        return src.to_path_buf();
    }
    if !dst.exists() {
        return dst.to_path_buf();
    }
    let stem = dst.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    let ext = dst.extension().map(|e| e.to_string_lossy().into_owned()).unwrap_or_default();
    (1u32..)
        .map(|n| dst.with_file_name(format!("{stem}-{n}.{ext}")))
        .find(|candidate| !candidate.exists())
        .unwrap_or_else(|| dst.to_path_buf())
}

// `is_cancelled` and `on_progress` are plain closures rather than the process-global flag and
// an `AppHandle`, since this function only polls and reports with them. That keeps it free of
// Tauri's runtime and REC_CONVERT_CANCEL and testable against a real ffmpeg binary with its
// own local cancel flag.
pub(crate) fn convert_recording_blocking(
    ffmpeg: &Path, src: &Path, format: &str, lossless: bool, trash_root: &Path, is_cancelled: impl Fn() -> bool, mut on_progress: impl FnMut(u32),
) -> Result<String, String> {
    let same_extension = src.extension().is_some_and(|e| e.eq_ignore_ascii_case(format));
    if convert_is_noop(same_extension, format, lossless) {
        return Err("nothing to convert".to_string());
    }
    // The real, final name; for mp4 + lossless this is the same path as `src` (that step replaces
    // it in place). ffmpeg is never pointed at it directly: run_ffmpeg_to_staged writes a
    // uniquely-named staged file in the same directory first, so a source that is also the
    // destination is never read and written by one process at once, and a failed or cancelled
    // conversion never leaves a half-written file at either name.
    let dst = free_convert_target(&src.with_extension(format), src);
    let mut args: Vec<String> = Vec::new();
    // Every audio track stays its own track (the editor needs them apart); gif has none.
    if format != "gif" {
        args.extend(["-map", "0:v:0", "-map", "0:a?"].map(String::from));
    }
    match format {
        "mp4" => {
            // 8-bit 4:2:0 plays everywhere; libx264 takes it for even sizes only.
            args.extend(["-c:v", "libx264", "-pix_fmt", "yuv420p", "-vf", EVEN_SIZE_FILTER].map(String::from));
            if lossless {
                args.extend(["-crf", "0", "-preset", "veryfast"].map(String::from));
            } else {
                args.extend(["-crf", "18", "-preset", "medium"].map(String::from));
            }
            args.extend(AAC_ENCODER.iter().chain(&["-b:a", "192k"]).map(|a| a.to_string()));
        }
        "webm" => {
            args.extend(["-c:v", "libvpx-vp9", "-pix_fmt", "yuv420p", "-crf", "30", "-b:v", "0", "-c:a", "libopus"].map(String::from));
        }
        // Its two passes bring their own arguments.
        "gif" => {}
        // avi: the mp4 codec family in a container older programs handle better.
        "avi" => {
            args.extend(["-c:v", "mpeg4", "-q:v", "5", "-c:a", "libmp3lame", "-b:a", "192k"].map(String::from));
        }
        _ => unreachable!(),
    }
    let result = if format == "gif" {
        // Capped at 30s, palette-quantised, no audio: a straight per-frame GIF encode is huge and
        // visibly banded.
        let cap = ["-t", "30"].map(String::from);
        let picture = "[0:v:0]fps=15,scale=iw:-1:flags=lanczos";
        let graph = |rest: String| ["-filter_complex".to_string(), format!("{picture}{rest}")];
        let palette = graph(",split[a][b];[a]palettegen=stats_mode=diff[vout];[b]null[vtick]".to_string());
        let gif = graph("[v];[v][1:v]paletteuse=dither=bayer[vout]".to_string());
        // An input option: as an output option the palette pass would read the whole recording,
        // since the palette leaves only at the end of the input.
        run_gif_to_staged(ffmpeg, src, &dst, &cap, &[], &palette, &gif, is_cancelled, &mut on_progress)
    } else {
        run_ffmpeg_to_staged(ffmpeg, src, &dst, &[], &args, is_cancelled, &mut on_progress)
    };
    let staged = match result {
        Ok(p) => p,
        Err(e) => {
            append_crash_log(&format!("recording convert failed ({format}): {}", ffmpeg_error_log_text(&e)));
            return Err(e);
        }
    };
    // The name is chosen again: a file may have arrived under it while the encode ran.
    let dst = if dst == src { dst } else { free_convert_target(&src.with_extension(format), src) };
    // Only now, with the converted file confirmed on disk, does the real name get touched: rename
    // the staged file into place (which also replaces `src` for the mp4 + lossless case, since
    // `dst == src`), then remove the old source if it is a different file from what sits at `dst`.
    rename_past_short_locks(&staged, &dst).map_err(|e| {
        let _ = fs::remove_file(&staged);
        io_error_json(&e)
    })?;
    if dst != src {
        // The keep marker follows the result before the source goes.
        if crate::media_files::keep_marker_path(src).is_file() {
            let _ = fs::write(crate::media_files::keep_marker_path(&dst), b"");
        }
        if format == "gif" {
            // A GIF is capped at 30 s and has no audio, so the full-length source holds footage the
            // result lacks: it goes to the discard folder (where it can be restored until the
            // keep window ends) and stays put if it cannot be moved there.
            if let Some(dir) = src.parent() {
                let _ = crate::media_files::discard_recording_file_in(&[dir.to_path_buf()], trash_root, src);
            }
        } else {
            // Microphone, key and camera files follow a result that got another name.
            crate::media_files::move_mic_sidecar_alongside(src, &dst);
            if fs::remove_file(src).is_ok() {
                let _ = fs::remove_file(crate::media_files::keep_marker_path(src));
            }
        }
    }
    Ok(dst.to_string_lossy().to_string())
}
