use super::*;
use crate::video_graph::ExportGraphs;

#[derive(serde::Serialize)]
pub(crate) struct ExportSizeEstimate {
    // A plain bitrate-based format gets a single number; gif gets a low/high bracket, since its
    // size depends on motion and colour count more than on a bitrate. Exactly one of the two
    // shapes is filled in.
    pub(crate) bytes: Option<u64>,
    pub(crate) low_bytes: Option<u64>,
    pub(crate) high_bytes: Option<u64>,
}

// Mirrors export_video_blocking's per-format "-b:a" settings so the estimate cannot drift
// from what the encoder writes. gif is silent (-an) and never reaches this function.
pub(crate) fn export_audio_kbps(format: &str, lossless_quality: bool) -> u32 {
    match format {
        "mp4" if lossless_quality => 320,
        "mp4" | "avi" => 192,
        "webm" => 128, // libopus with no explicit -b:a: ffmpeg's own default range
        _ => 0,
    }
}

// Pure and window-free so the formula has a unit test. A plain stream-copy export has no
// bitrate to estimate from; the frontend never calls this for it (see isLosslessCopy() in
// video.js).
pub(crate) fn estimate_export_bytes(format: &str, video_kbps: Option<u32>, lossless_quality: bool, duration_ms: u64) -> ExportSizeEstimate {
    let secs = duration_ms as f64 / 1000.0;
    match format {
        "gif" => {
            // A static, few-colour clip can run under 5 KB/s; fast full-frame motion exceeds 300 kbps
            // once palette dithering kicks in.
            let low = (secs * 30_000.0 / 8.0).round() as u64;
            let high = (secs * 300_000.0 / 8.0).round() as u64;
            ExportSizeEstimate { bytes: None, low_bytes: Some(low), high_bytes: Some(high) }
        }
        _ => {
            let kbps = video_kbps.unwrap_or(8000) as f64 + export_audio_kbps(format, lossless_quality) as f64;
            let bytes = (kbps * 1000.0 / 8.0 * secs).round() as u64;
            ExportSizeEstimate { bytes: Some(bytes), low_bytes: None, high_bytes: None }
        }
    }
}

// What the export dialog's size note shows. Lossless quality has no bitrate to estimate from (the
// encoder runs at constant quality), so like a stream copy it gets no figure; the disk-space guard
// keeps using estimate_export_bytes so it still reserves room for it.
pub(crate) fn export_size_note_estimate(format: &str, video_kbps: Option<u32>, lossless_quality: bool, duration_ms: u64) -> ExportSizeEstimate {
    if lossless_quality && format != "gif" {
        return ExportSizeEstimate { bytes: None, low_bytes: None, high_bytes: None };
    }
    estimate_export_bytes(format, video_kbps, lossless_quality, duration_ms)
}

#[tauri::command]
pub(crate) fn estimate_export_size(format: String, video_kbps: Option<u32>, lossless_quality: bool, duration_ms: u64) -> ExportSizeEstimate {
    export_size_note_estimate(&format, video_kbps, lossless_quality, duration_ms)
}

// The "-t" length for a trim: from the start (0 when only an end is given) to the
// end; None when there is no end or nothing is left.
pub(crate) fn trim_duration_secs(start_ms: Option<u64>, end_ms: Option<u64>) -> Option<f64> {
    let end = end_ms?;
    let dur = end.saturating_sub(start_ms.unwrap_or(0)) as f64 / 1000.0;
    (dur > 0.0).then_some(dur)
}

pub(crate) fn export_video_blocking(
    ffmpeg: &Path, src: &Path, dst: &Path, req: &ExportRequest, graphs: &ExportGraphs, my_gen: u64, mut on_progress: impl FnMut(u32),
) -> Result<String, String> {
    let plan = copy_plan(req);
    let mut input_args: Vec<String> = Vec::new();
    if plan == CopyPlan::VideoCopyMix {
        // The sound is decoded here while the picture is copied from the keyframe before the start
        // point. Without this the sound would start exactly at the start point and run ahead of the
        // picture; with it both begin at that same keyframe.
        input_args.push("-noaccurate_seek".to_string());
    }
    if let Some(start) = req.trim_start_ms {
        if start > 0 {
            input_args.push("-ss".to_string());
            input_args.push(format!("{:.3}", start as f64 / 1000.0));
        }
    }
    let mut output_args: Vec<String> = Vec::new();
    if let Some(dur) = trim_duration_secs(req.trim_start_ms, req.trim_end_ms) {
        output_args.push("-t".to_string());
        output_args.push(format!("{dur:.3}"));
    }
    let is_cancelled = || video_export_cancelled().lock().unwrap_or_else(|e| e.into_inner()).contains(&my_gen);
    if let (Some(palette), Some(video)) = (&graphs.palette, &graphs.video) {
        let staged = export_gif_to_staged(ffmpeg, src, dst, &input_args, &output_args, palette, video, is_cancelled, on_progress)?;
        return place_staged_export(&staged, dst);
    }
    let mut filter_script: Option<PathBuf> = None;
    if plan == CopyPlan::Plain {
        // Without an explicit -map, ffmpeg keeps only its single "best" audio stream, and a muxed-in
        // mic track (the second audio stream) would vanish on a lossless trim-only export.
        output_args.extend(["-map", "0:v", "-map", "0:a?", "-c", "copy"].map(String::from));
    } else if plan == CopyPlan::FirstAudio {
        output_args.extend(["-map", "0:v", "-map", "0:a:0?", "-c", "copy"].map(String::from));
    } else if plan == CopyPlan::VideoCopyMix {
        let graph = graphs.audio.as_deref().expect("mixed copy has an audio graph");
        let script = write_filter_script(dst, graph)?;
        output_args.extend(["-/filter_complex".to_string(), script.to_string_lossy().to_string()]);
        filter_script = Some(script);
        output_args.extend(["-map", "0:v", "-map", "[aout]", "-c:v", "copy"].map(String::from));
        output_args.extend(AAC_ENCODER.iter().chain(&["-b:a", "192k"]).map(|a| a.to_string()));
    } else {
        // GIF carries no audio streams.
        let is_silent = req.format == "gif";
        // libx264 and mpeg4 refuse an odd width or height, and only a crop or scale op evens the
        // size, so an odd source with any other edit would fail every retry.
        let needs_even = matches!(req.format.as_str(), "mp4" | "avi");
        let mut fragments = Vec::new();
        if let Some(v) = &graphs.video {
            fragments.push(if needs_even { even_final_size(v) } else { v.clone() });
        }
        if !is_silent {
            if let Some(a) = &graphs.audio {
                fragments.push(a.clone());
            }
        }
        if !fragments.is_empty() {
            let script = write_filter_script(dst, &fragments.join(";"))?;
            // "-/filter_complex <file>" reads the graph from the file; the older -filter_complex_script is gone from the pinned ffmpeg.
            output_args.push("-/filter_complex".to_string());
            output_args.push(script.to_string_lossy().to_string());
            filter_script = Some(script);
        }
        output_args.push("-map".to_string());
        output_args.push(if graphs.video.is_some() { "[vout]".to_string() } else { "0:v".to_string() });
        if needs_even && graphs.video.is_none() {
            output_args.extend(["-vf".to_string(), EVEN_SIZE_FILTER.to_string()]);
        }
        if !is_silent {
            output_args.push("-map".to_string());
            output_args.push(if graphs.audio.is_some() { "[aout]".to_string() } else { "0:a?".to_string() });
        }
        // A 10-bit or 4:4:4 source would otherwise keep its format, which common players cannot show.
        if !is_silent {
            output_args.extend(["-pix_fmt", "yuv420p"].map(String::from));
        }
        match req.format.as_str() {
            // "Lossless" has no bitrate of its own; the bitrate branch below would produce an ordinary
            // 8000kbps re-encode that still calls itself lossless. A lossless re-encode uses -crf 0, as
            // the recording-conversion path does for mp4.
            "mp4" if req.lossless_quality => {
                output_args.extend(["-c:v", "libx264", "-crf", "0", "-preset", "veryfast"].map(String::from));
                output_args.extend(AAC_ENCODER.iter().chain(&["-b:a", "320k"]).map(|a| a.to_string()));
            }
            "mp4" => {
                output_args.extend(["-c:v", "libx264"].map(String::from));
                let kbps = req.video_kbps.unwrap_or(8000).clamp(500, 50000);
                output_args.extend(["-b:v".to_string(), format!("{kbps}k"), "-preset".to_string(), "medium".to_string()]);
                output_args.extend(AAC_ENCODER.iter().chain(&["-b:a", "192k"]).map(|a| a.to_string()));
            }
            "webm" if req.lossless_quality => {
                output_args.extend(["-c:v", "libvpx-vp9", "-lossless", "1"].map(String::from));
                output_args.extend(["-c:a", "libopus"].map(String::from));
            }
            "webm" => {
                output_args.extend(["-c:v", "libvpx-vp9"].map(String::from));
                let kbps = req.video_kbps.unwrap_or(4000).clamp(300, 50000);
                output_args.extend(["-b:v".to_string(), format!("{kbps}k")]);
                output_args.extend(["-c:a", "libopus"].map(String::from));
            }
            "gif" => {
                output_args.push("-an".to_string());
            }
            // avi: the mp4 codec family in a container older programs handle better.
            "avi" => {
                output_args.extend(["-c:v", "mpeg4"].map(String::from));
                let kbps = req.video_kbps.unwrap_or(8000).clamp(500, 50000);
                output_args.extend(["-b:v".to_string(), format!("{kbps}k")]);
                output_args.extend(["-c:a", "libmp3lame", "-b:a", "192k"].map(String::from));
            }
            _ => unreachable!(),
        }
    }
    let staged = run_ffmpeg_to_staged(ffmpeg, src, dst, &input_args, &output_args, is_cancelled, &mut on_progress);
    if let Some(script) = &filter_script {
        remove_filter_script(script);
    }
    let staged = staged?;
    place_staged_export(&staged, dst)
}

// The two passes of an edited GIF, each with its graph in a script file of its own.
#[allow(clippy::too_many_arguments)]
fn export_gif_to_staged(
    ffmpeg: &Path, src: &Path, dst: &Path, input_args: &[String], limit_args: &[String], palette: &str, video: &str,
    is_cancelled: impl Fn() -> bool, on_progress: impl FnMut(u32),
) -> Result<PathBuf, String> {
    let from_file = |script: &Path| ["-/filter_complex".to_string(), script.to_string_lossy().to_string()];
    let palette_script = write_filter_script(dst, palette)?;
    let staged = write_filter_script(dst, video).and_then(|video_script| {
        let staged = run_gif_to_staged(
            ffmpeg, src, dst, input_args, limit_args, &from_file(&palette_script), &from_file(&video_script),
            is_cancelled, on_progress,
        );
        remove_filter_script(&video_script);
        staged
    });
    remove_filter_script(&palette_script);
    staged
}

pub(crate) const EVEN_SIZE_FILTER: &str = "scale=trunc(iw/2)*2:trunc(ih/2)*2";

// Appends an even-size step after the graph's final [vout] label; a size that is already even
// passes through untouched. A graph that does not end in [vout] is returned as it is.
pub(crate) fn even_final_size(graph: &str) -> String {
    let t = graph.trim_end().trim_end_matches(';');
    match t.rfind("[vout]") {
        Some(i) if i + "[vout]".len() == t.len() => format!("{}[vevenin];[vevenin]{EVEN_SIZE_FILTER}[vout]", &t[..i]),
        _ => graph.to_string(),
    }
}

// Moves a finished staged export to its final name. dest_path is the frontend's "<stem>.<ext>"
// guess: two batch items with the same stem (rec.mp4 and rec.mkv both to mp4), a file already in
// the folder, or the same source exported twice must never replace an earlier result.
// reserve_unique_dest_path claims the final name atomically ("<stem>", then "<stem> (2)", ...),
// unlike unique_dest_path, so a file appearing at the winning name before the rename below
// cannot be overwritten.
pub(crate) fn place_staged_export(staged: &Path, dst: &Path) -> Result<String, String> {
    let dir = dst.parent().unwrap_or_else(|| Path::new("."));
    let ext = dst.extension().and_then(|e| e.to_str()).unwrap_or("mp4");
    let stem = dst.file_stem().and_then(|e| e.to_str()).unwrap_or("export");
    // A finished export is never deleted here: it may have taken hours. It has left the export
    // journal, so no sweep takes it either, and the error names where it lies.
    let kept = |e: std::io::Error| {
        ffmpeg_error_json(classify_io_error(&e), None, &format!("{e}: {}", staged.display()))
    };
    let final_dst = reserve_unique_dest_path(dir, stem, ext).map_err(kept)?;
    if let Err(e) = rename_past_short_locks(staged, &final_dst) {
        // Remove our own empty placeholder; reserve_unique_dest_path guarantees final_dst is still
        // ours, never a file another writer claimed.
        let _ = fs::remove_file(&final_dst);
        return Err(kept(e));
    }
    Ok(final_dst.to_string_lossy().to_string())
}
