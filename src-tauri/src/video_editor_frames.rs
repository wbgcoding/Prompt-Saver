use super::*;

// Thumbnail cache keyed by (path, mtime, requested count). count is in the key because each
// thumbnail's timestamp is a fraction of count, so reusing one count's files for another
// covered only part of the clip. Swept by age in sweep_stale_temp_files.
pub(crate) fn filmstrip_cache_dir(src: &Path, count: u32) -> Option<PathBuf> {
    let mtime = fs::metadata(src).ok()?.modified().ok()?.duration_since(UNIX_EPOCH).ok()?.as_secs();
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    use std::hash::{Hash, Hasher};
    src.to_string_lossy().hash(&mut hasher);
    mtime.hash(&mut hasher);
    count.hash(&mut hasher);
    let key = hasher.finish();
    Some(std::env::temp_dir().join(brand::TEMP_DIR).join("video-thumbs").join(format!("{key:x}")))
}

// Counts filmstrip requests and editor closings: a running thumbnail loop that sees a newer value
// has been superseded (another source was loaded, or the editor closed) and stops decoding.
pub(crate) static FILMSTRIP_GEN: AtomicU64 = AtomicU64::new(0);

// The editor already ran probe_recording before reaching the timeline, so ffmpeg is known to
// be present; it passes the duration it knows so the strip does not probe again.
#[tauri::command]
pub(crate) async fn generate_filmstrip(app: AppHandle, path: String, count: u32, duration_ms: Option<u64>) -> Result<Vec<String>, String> {
    // A network spelling is refused on its text, before is_file() would contact the host.
    if is_foreign_network_path(&path, &own_storage_dirs(&app, &app.state::<Db>())) {
        return Err("source-not-allowed".to_string());
    }
    let src = PathBuf::from(&path);
    if !src.is_file() {
        return Err("recording file not found".to_string());
    }
    let count = count.clamp(1, 300);
    let ffmpeg = ffmpeg_search_path().ok_or_else(|| "ffmpeg-missing".to_string())?;
    let my_gen = FILMSTRIP_GEN.fetch_add(1, Ordering::SeqCst) + 1;
    tauri::async_runtime::spawn_blocking(move || {
        generate_filmstrip_blocking(&ffmpeg, &src, count, duration_ms, || FILMSTRIP_GEN.load(Ordering::SeqCst) != my_gen)
    })
        .await
        .map_err(|e| e.to_string())?
}

// A slot whose seek produced no frame shows the previous slot's picture instead of failing the
// whole strip; the first slot has nothing to borrow.
pub(crate) fn reuse_previous_thumb(prev: Option<&Path>, slot: &Path) -> bool {
    prev.is_some_and(|prev| prev.is_file() && fs::copy(prev, slot).is_ok())
}

// The name ffmpeg writes a thumbnail under until it is known to be whole (a sibling of the cache
// name, still ending in .jpg so ffmpeg picks the image muxer from it). One per call: a second
// run over the same clip writes beside the first.
pub(crate) fn thumb_part_path(slot: &Path) -> PathBuf {
    crate::media_manager::video_poster_part_path(slot)
}

// Settles one grab: on a clean exit the finished part file takes the cache name (a clean exit
// without a picture leaves no part and no cache file, which the caller fills from the previous
// slot); on a failed or killed run the part file is removed, so a broken picture is never served
// from the cache.
pub(crate) fn finish_thumb(part: &Path, slot: &Path, run: Result<bool, String>) -> Result<(), String> {
    match run {
        Ok(true) => {
            if part.is_file() && fs::rename(part, slot).is_err() {
                let _ = fs::remove_file(part);
                // Another run over the same clip may have delivered the same picture.
                if !slot.is_file() {
                    return Err("thumbnail extraction failed".to_string());
                }
            }
            Ok(())
        }
        Ok(false) => {
            let _ = fs::remove_file(part);
            Err("thumbnail extraction failed".to_string())
        }
        Err(e) => {
            let _ = fs::remove_file(part);
            Err(e)
        }
    }
}

// One short seek-and-grab ffmpeg call per thumbnail rather than a single
// `-vf select` pass: a recording's variable frame rate (WGC capture never
// guarantees CFR) makes frame-index-based selection unreliable, while a
// wall-clock `-ss` seek before `-i` is exact regardless of frame timing.
// The missing thumbnails run in chunks of FILMSTRIP_PARALLEL processes. `is_stale` is polled
// before every chunk; once it answers true the call returns an empty list (the page ignores a
// result for a source it no longer shows). `duration_ms` is probed only when unknown.
pub(super) const FILMSTRIP_PARALLEL: usize = 4;

pub(crate) fn generate_filmstrip_blocking(
    ffmpeg: &Path, src: &Path, count: u32, duration_ms: Option<u64>, is_stale: impl Fn() -> bool,
) -> Result<Vec<String>, String> {
    use std::os::windows::process::CommandExt;
    let duration_ms = match duration_ms {
        Some(ms) if ms > 0 => ms,
        _ => probe_recording_blocking(ffmpeg, src)?.duration_ms,
    };
    let Some(cache_dir) = filmstrip_cache_dir(src, count) else {
        return Err("could not read the recording".to_string());
    };
    let mut out = Vec::with_capacity(count as usize);
    let mut all_cached = true;
    for i in 0..count {
        let p = cache_dir.join(format!("thumb-{i:04}.jpg"));
        if !p.is_file() {
            all_cached = false;
        }
        out.push(p);
    }
    if !all_cached {
        fs::create_dir_all(&cache_dir).map_err(|e| format!("thumbnail cache: {e}"))?;
        let dur_s = (duration_ms as f64 / 1000.0).max(0.1);
        let grab = |i: usize, p: &Path| -> Result<(), String> {
            let t = dur_s * (i as f64 + 0.5) / count as f64;
            let part = thumb_part_path(p);
            let mut cmd = std::process::Command::new(ffmpeg);
            cmd.args(["-y", "-hide_banner", "-loglevel", "error", "-ss"])
                .arg(format!("{t:.3}"))
                .arg("-i")
                .arg(src)
                .args(["-frames:v", "1", "-vf", "scale=160:-2"])
                .arg(&part);
            cmd.creation_flags(CREATE_NO_WINDOW);
            cmd.stdin(std::process::Stdio::null());
            cmd.stdout(std::process::Stdio::null());
            cmd.stderr(std::process::Stdio::null());
            let run = status_in_job(&mut cmd, Duration::from_secs(20)).map(|s| s.success()).map_err(|e| tool_run_error("ffmpeg", &e));
            finish_thumb(&part, p, run)
        };
        let missing: Vec<usize> = (0..out.len()).filter(|&i| !out[i].is_file()).collect();
        for chunk in missing.chunks(FILMSTRIP_PARALLEL) {
            if is_stale() {
                return Ok(Vec::new());
            }
            let results: Vec<Result<(), String>> = std::thread::scope(|scope| {
                let handles: Vec<_> = chunk.iter().map(|&i| {
                    let grab = &grab;
                    let p = out[i].as_path();
                    scope.spawn(move || grab(i, p))
                }).collect();
                handles.into_iter().map(|h| h.join().unwrap_or_else(|_| Err("thumbnail extraction failed".to_string()))).collect()
            });
            for r in results {
                r?;
            }
        }
        if is_stale() {
            return Ok(Vec::new());
        }
        // A clean exit without a picture: the seek landed past the last decodable frame, so the
        // slot borrows its predecessor's picture (in order, so a run of empty slots chains).
        for &i in &missing {
            if !out[i].is_file() && !reuse_previous_thumb(i.checked_sub(1).map(|j| out[j].as_path()), &out[i]) {
                return Err("thumbnail extraction failed".to_string());
            }
        }
    }
    Ok(out.into_iter().map(|p| p.to_string_lossy().to_string()).collect())
}

pub(crate) const WAVEFORM_SAMPLE_RATE: u32 = 8_000;

#[tauri::command]
pub(crate) async fn generate_waveform_peaks(app: AppHandle, path: String, track: u32, buckets: u32) -> Result<Vec<f32>, String> {
    // A network spelling is refused on its text, before is_file() would contact the host.
    if is_foreign_network_path(&path, &own_storage_dirs(&app, &app.state::<Db>())) {
        return Err("source-not-allowed".to_string());
    }
    let src = PathBuf::from(&path);
    if !src.is_file() {
        return Err("recording file not found".to_string());
    }
    let buckets = buckets.clamp(8, 4000);
    let ffmpeg = ffmpeg_search_path().ok_or_else(|| "ffmpeg-missing".to_string())?;
    tauri::async_runtime::spawn_blocking(move || generate_waveform_peaks_blocking(&ffmpeg, &src, track, buckets))
        .await
        .map_err(|e| e.to_string())?
}

pub(crate) const WAVEFORM_TIMEOUT: Duration = Duration::from_secs(120);

// Peaks built while the decoded audio streams in: one running maximum per bucket, so memory
// is the bucket count, not the recording length (8 kHz mono s16 is 57.6 MB per hour). Bucket
// edges match pcm_s16le_to_peaks for a buffer of total_samples. Samples past the announced
// total fold into the last bucket.
pub(crate) struct PeakAccumulator {
    buckets: usize,
    per_bucket: f64,
    peaks: Vec<u16>,
    bucket: usize,
    bucket_end: u64,
    index: u64,
    carry: Option<u8>,
}

impl PeakAccumulator {
    pub(crate) fn new(total_samples: u64, buckets: u32) -> Self {
        let buckets = buckets.max(1) as usize;
        let per_bucket = (total_samples as f64 / buckets as f64).max(1.0);
        let mut acc = Self { buckets, per_bucket, peaks: vec![0; buckets], bucket: 0, bucket_end: 0, index: 0, carry: None };
        acc.bucket_end = acc.end_of(0);
        acc
    }

    fn end_of(&self, bucket: usize) -> u64 {
        if bucket + 1 >= self.buckets {
            u64::MAX
        } else {
            ((bucket + 1) as f64 * self.per_bucket) as u64
        }
    }

    fn add(&mut self, sample: i16) {
        while self.index >= self.bucket_end {
            self.bucket += 1;
            self.bucket_end = self.end_of(self.bucket);
        }
        let slot = &mut self.peaks[self.bucket];
        *slot = (*slot).max(sample.unsigned_abs());
        self.index += 1;
    }

    // Feeds raw little-endian s16 bytes in any chunking; an odd trailing byte waits
    // for the next chunk.
    pub(crate) fn push(&mut self, mut bytes: &[u8]) {
        if let Some(lo) = self.carry {
            let Some((&hi, rest)) = bytes.split_first() else { return };
            self.carry = None;
            self.add(i16::from_le_bytes([lo, hi]));
            bytes = rest;
        }
        let (pairs, rest) = bytes.as_chunks::<2>();
        for p in pairs {
            self.add(i16::from_le_bytes(*p));
        }
        if let [lo] = rest {
            self.carry = Some(*lo);
        }
    }

    pub(crate) fn finish(self) -> Vec<f32> {
        if self.index == 0 {
            return vec![0.0; self.buckets];
        }
        self.peaks.iter().map(|&m| (m as f32 / 32768.0).min(1.0)).collect()
    }
}

pub(crate) fn generate_waveform_peaks_blocking(ffmpeg: &Path, src: &Path, track: u32, buckets: u32) -> Result<Vec<f32>, String> {
    use std::io::Read;
    use std::os::windows::process::CommandExt;
    let map = format!("0:a:{track}");
    let mut cmd = std::process::Command::new(ffmpeg);
    cmd.args(["-y", "-hide_banner", "-loglevel", "error", "-i"])
        .arg(src)
        .args(["-map", &map, "-f", "s16le", "-ac", "1", "-ar"])
        .arg(WAVEFORM_SAMPLE_RATE.to_string())
        .arg("pipe:1");
    cmd.creation_flags(CREATE_NO_WINDOW);
    cmd.stdin(std::process::Stdio::null());
    cmd.stdout(std::process::Stdio::piped());
    cmd.stderr(std::process::Stdio::null());
    // Without a duration to set the bucket edges, collect the audio before reducing it.
    let total_samples = probe_recording_blocking(ffmpeg, src)
        .ok()
        .map(|p| p.duration_ms * WAVEFORM_SAMPLE_RATE as u64 / 1000)
        .unwrap_or(0);
    if total_samples == 0 {
        let output = output_in_job(&mut cmd, WAVEFORM_TIMEOUT).map_err(|e| tool_run_error("ffmpeg", &e))?;
        if !output.status.success() {
            return Err(format!("no audio on track {track}"));
        }
        return Ok(pcm_s16le_to_peaks(&output.stdout, buckets));
    }
    let mut child = spawn_in_job(&mut cmd, app_job()).map_err(|e| tool_run_error("ffmpeg", &e))?;
    let mut stdout = child.stdout.take().ok_or_else(|| "could not read the recording".to_string())?;
    let mut acc = PeakAccumulator::new(total_samples, buckets);
    let reader = std::thread::spawn(move || {
        let mut chunk = vec![0u8; 64 * 1024];
        loop {
            match stdout.read(&mut chunk) {
                Ok(0) | Err(_) => break,
                Ok(n) => acc.push(&chunk[..n]),
            }
        }
        acc
    });
    let status = wait_with_deadline(&mut child, WAVEFORM_TIMEOUT).map_err(|e| tool_run_error("ffmpeg", &e))?;
    let acc = reader.join().map_err(|_| format!("no audio on track {track}"))?;
    if !status.success() {
        return Err(format!("no audio on track {track}"));
    }
    Ok(acc.finish())
}

// The running max is a u16: i16::MIN.unsigned_abs() is 32768, one past i16::MAX, so a signed
// max would wrap on exactly that sample. Normalized by dividing by 32768.0.
pub(crate) fn pcm_s16le_to_peaks(pcm: &[u8], buckets: u32) -> Vec<f32> {
    let sample_count = pcm.len() / 2;
    if sample_count == 0 || buckets == 0 {
        return vec![0.0; buckets.max(1) as usize];
    }
    let mut peaks = vec![0.0f32; buckets as usize];
    let per_bucket = (sample_count as f64 / buckets as f64).max(1.0);
    for (i, peak) in peaks.iter_mut().enumerate() {
        let start = (i as f64 * per_bucket) as usize;
        let end = (((i + 1) as f64 * per_bucket) as usize).min(sample_count);
        let mut m: u16 = 0;
        for s in start..end {
            let v = i16::from_le_bytes([pcm[s * 2], pcm[s * 2 + 1]]);
            m = m.max(v.unsigned_abs());
        }
        *peak = (m as f32 / 32768.0).min(1.0);
    }
    peaks
}

#[tauri::command]
pub(crate) async fn extract_still_frame(app: AppHandle, state: State<'_, Db>, path: String, at_ms: u64) -> Result<Option<String>, String> {
    crate::require_capture_tools(&lock(&state).settings.ui_flags)?;
    // A network spelling is refused on its text, before is_file() would contact the host.
    if is_foreign_network_path(&path, &own_storage_dirs(&app, &state)) {
        return Err("source-not-allowed".to_string());
    }
    let src = PathBuf::from(&path);
    if !src.is_file() {
        return Err("recording file not found".to_string());
    }
    let ffmpeg = ffmpeg_search_path().ok_or_else(|| "ffmpeg-missing".to_string())?;
    let (custom, format) = {
        let g = lock(&state);
        (
            g.settings.ui_texts.get("screenshotDir").cloned().unwrap_or_default(),
            g.settings.ui_texts.get("screenshotFormat").cloned().unwrap_or_else(|| "png".to_string()),
        )
    };
    let format_for_ffmpeg = format.clone();
    let bytes = tauri::async_runtime::spawn_blocking(move || extract_still_frame_blocking(&ffmpeg, &src, at_ms, &format_for_ffmpeg))
        .await
        .map_err(|e| e.to_string())??;
    let saved = save_screenshot(&bytes, &screenshot_dir(&custom), &format!("Screenshot-{}", local_stamp()), screenshot_format_ext(&format));
    Ok(if saved.is_empty() { None } else { Some(saved) })
}

// Same screenshotFormat setting as the snip tool. ffmpeg encodes the still directly: the
// extension picks the encoder, -q:v is JPEG's quality knob (unset for lossless targets), and
// -lossless 1 keeps WebP lossless like encode_screenshot's WebP.
pub(crate) fn extract_still_frame_blocking(ffmpeg: &Path, src: &Path, at_ms: u64, format: &str) -> Result<Vec<u8>, String> {
    let stamp = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
    let tmp_dir = std::env::temp_dir().join(brand::TEMP_DIR);
    fs::create_dir_all(&tmp_dir).map_err(|e| e.to_string())?;
    let tmp = tmp_dir.join(format!("{}-still-{}-{}.{}", brand::TEMP_PREFIX, std::process::id(), stamp, screenshot_format_ext(format)));
    // The player shows the last frame at or before the position, while a plain seek delivers the
    // first one after it. So decode from a little before and keep the last frame up to there. The
    // longer leads cover clips with very few frames and a position behind the last one.
    let at = at_ms as f64 / 1000.0;
    for lead in [1.0, 30.0, at] {
        let from = (at - lead).max(0.0);
        let seek = ["-ss".to_string(), format!("{from:.3}")];
        let length = format!("{:.4}", at - from + 0.0005);
        let found = run_still_ffmpeg(ffmpeg, src, &seek, &["-t", &length], format, &tmp);
        if found.is_ok() {
            return found;
        }
        if from == 0.0 {
            break;
        }
    }
    // A picture track that starts late has nothing that early: its first frame is on screen.
    run_still_ffmpeg(ffmpeg, src, &[], &["-frames:v", "1"], format, &tmp)
}

pub(super) fn run_still_ffmpeg(ffmpeg: &Path, src: &Path, seek: &[String], pick: &[&str], format: &str, tmp: &Path) -> Result<Vec<u8>, String> {
    use std::os::windows::process::CommandExt;
    let mut cmd = std::process::Command::new(ffmpeg);
    cmd.args(["-y", "-hide_banner", "-loglevel", "error"])
        .args(seek)
        .arg("-i")
        .arg(src)
        .args(pick);
    match format {
        "jpeg" => { cmd.args(["-q:v", "2"]); }
        "webp" => { cmd.args(["-c:v", "libwebp", "-lossless", "1"]); }
        _ => {}
    }
    // One file, each frame over the last; the muxer by name, or .webp would collect an animation.
    cmd.args(["-f", "image2", "-update", "1"]).arg(tmp);
    cmd.creation_flags(CREATE_NO_WINDOW);
    cmd.stdin(std::process::Stdio::null());
    cmd.stdout(std::process::Stdio::null());
    cmd.stderr(std::process::Stdio::null());
    let status = match status_in_job(&mut cmd, Duration::from_secs(60)) {
        Ok(s) => s,
        Err(e) => {
            let _ = take_still_output(tmp, false);
            return Err(tool_run_error("ffmpeg", &e));
        }
    };
    take_still_output(tmp, status.success())
}

// Reads the extracted frame and removes it; on a failed run the file is removed
// too, since ffmpeg can leave a partial one behind.
pub(crate) fn take_still_output(tmp: &Path, succeeded: bool) -> Result<Vec<u8>, String> {
    let bytes = if succeeded && tmp.is_file() {
        fs::read(tmp).map_err(|e| e.to_string())
    } else {
        Err("still-frame extraction failed".to_string())
    };
    let _ = fs::remove_file(tmp);
    bytes
}
