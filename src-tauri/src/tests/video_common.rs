use super::*;
use crate::video_graph::{EditOp, GraphSource};

// Like make_test_mp4, but with its own (system) audio track: needed only
// for the mux test below: muxing a mic sidecar into a video-only source
// (make_test_mp4's lavfi testsrc has no audio at all) would still end up
// with just one audio stream, since "0:a?" maps nothing when there is no
// stream 0 audio to begin with.
pub(super) fn make_test_mp4_with_audio(ffmpeg: &Path, dir: &Path, name: &str, seconds: u32, size: &str) -> PathBuf {
    use std::os::windows::process::CommandExt;
    let out = dir.join(name);
    let status = std::process::Command::new(ffmpeg)
        .args(["-y", "-hide_banner", "-loglevel", "error", "-f", "lavfi", "-i"])
        .arg(format!("testsrc=duration={seconds}:size={size}:rate=15"))
        .args(["-f", "lavfi", "-i"])
        .arg(format!("sine=frequency=220:duration={seconds}"))
        .args(["-c:v", "libx264", "-pix_fmt", "yuv420p", "-c:a", "aac", "-shortest"])
        .arg(&out)
        .creation_flags(CREATE_NO_WINDOW)
        .status()
        .expect("could not run ffmpeg to build the test fixture");
    assert!(status.success(), "ffmpeg failed to build the test fixture clip");
    out
}

pub(super) fn make_test_wav(dir: &Path, name: &str, seconds: u32) -> PathBuf {
    use std::os::windows::process::CommandExt;
    let Some(ffmpeg) = test_ffmpeg() else { panic!("ffmpeg.exe required to build the wav fixture") };
    let out = dir.join(name);
    let status = std::process::Command::new(&ffmpeg)
        .args(["-y", "-hide_banner", "-loglevel", "error", "-f", "lavfi", "-i"])
        .arg(format!("sine=frequency=440:duration={seconds}"))
        .args(["-ar", "48000", "-ac", "1"])
        .arg(&out)
        .creation_flags(CREATE_NO_WINDOW)
        .status()
        .expect("could not run ffmpeg to build the wav fixture");
    assert!(status.success());
    out
}

// A 2x2 checkerboard: small enough to assert on exact bytes, varied
// enough (opaque and transparent, black and white) that a lossy encoder
// could not accidentally produce the same output as a lossless one.
pub(super) fn checkerboard_rgba() -> Vec<u8> {
    vec![
        255, 255, 255, 255, 0, 0, 0, 128, // top-left opaque white, top-right translucent black
        0, 0, 0, 255, 255, 255, 255, 0, // bottom-left opaque black, bottom-right transparent white
    ]
}

// ---- the five newer export formats, one real-ffmpeg test each ----

pub(super) fn ffmpeg_format_and_video_codec(ffmpeg: &Path, path: &Path) -> (String, String, usize) {
    use std::os::windows::process::CommandExt;
    let output = std::process::Command::new(ffmpeg)
        .args(["-hide_banner", "-nostdin", "-i"])
        .arg(path)
        .args(["-t", "0", "-c", "copy", "-f", "null", "-"])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .expect("could not run ffmpeg");
    assert!(output.status.success(), "ffmpeg failed to read {}", path.display());
    let stderr = String::from_utf8_lossy(&output.stderr);
    let input = stderr.split("Stream mapping:").next().unwrap();
    let format = input.lines().find_map(|line| line.strip_prefix("Input #0, "))
        .and_then(|line| line.split_once(", from "))
        .expect("input container").0;
    let streams: Vec<_> = input.lines().filter_map(|line| {
        line.trim_start().strip_prefix("Stream #0:")?.split_once(": ").map(|(_, kind)| kind)
    }).collect();
    let codec = streams.iter().find_map(|stream| stream.strip_prefix("Video: "))
        .and_then(|video| video.split([' ', ',']).next()).expect("video codec");
    let audio_count = streams.iter().filter(|stream| stream.starts_with("Audio: ")).count();
    (format.to_string(), codec.to_string(), audio_count)
}

pub(super) fn run_format_export(ffmpeg: &Path, src: &Path, dest: &Path, format: &str) -> String {
    let _gen = EXPORT_GEN_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let req = ExportRequest {
        draft: None,
        src_path: src.to_string_lossy().to_string(),
        dest_path: dest.to_string_lossy().to_string(),
        ops: Vec::new(),
        source: test_graph_source(2000, 64, 48, true),
        lossless_copy: false,
        copy_audio: CopyAudio::All,
        lossless_quality: false,
        format: format.to_string(),
        video_kbps: Some(2000),
        trim_start_ms: None,
        trim_end_ms: None,
        total_ms: 60_000,
        run: String::new(),
        after: Default::default(),
    };
    let my_gen = VIDEO_EXPORT_GEN.fetch_add(1, Ordering::SeqCst) + 1;
    run_editor_export(ffmpeg, src, dest, &req, my_gen, |_| {})
        .unwrap_or_else(|e| panic!("{format} export should succeed, got: {e}"))
}

// ---- overlay export, one real-ffmpeg test per overlay kind ----
// Pixel samples prove that the export actually changed the frames.

pub(super) fn sample_pixel_rgb24(ffmpeg: &Path, path: &Path, x: u32, y: u32) -> [u8; 3] {
    use std::os::windows::process::CommandExt;
    // A 1x1 crop is rejected by this ffmpeg build for a yuv420p source
    // (chroma subsampling needs even dimensions): 2x2 is the smallest
    // window that reliably decodes, so every caller reads its top-left texel.
    let out = std::process::Command::new(ffmpeg)
        .args(["-y", "-hide_banner", "-loglevel", "error", "-i"])
        .arg(path)
        .arg("-vf")
        .arg(format!("crop=2:2:{x}:{y}"))
        .args(["-f", "rawvideo", "-pix_fmt", "rgb24", "-frames:v", "1", "-"])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .expect("could not run ffmpeg to sample a pixel");
    assert!(out.status.success(), "pixel sample failed: {}", String::from_utf8_lossy(&out.stderr));
    [out.stdout[0], out.stdout[1], out.stdout[2]]
}

// The overlay colour comes back through a lossy H.264 encode and a yuv420p -> rgb24 conversion
// whose rounding differs between ffmpeg releases by a step or two per channel (9.0.1 read the
// white border as 255, 9.1 as 253). A few steps of slack still tells the overlay apart from the
// test pattern under it, which is what these tests prove.
pub(super) const PIXEL_SLACK: u8 = 4;

pub(super) fn assert_rgb_near(got: [u8; 3], want: [u8; 3], what: &str) {
    assert!(
        got.iter().zip(want).all(|(g, w)| g.abs_diff(w) <= PIXEL_SLACK),
        "{what}: got {got:?}, want {want:?} (within {PIXEL_SLACK} per channel)"
    );
}

pub(super) fn test_graph_source(duration_ms: u64, width: u32, height: u32, has_audio: bool) -> GraphSource {
    let sys = has_audio.then(|| serde_json::json!({"mute": false, "vol": 100}));
    serde_json::from_value(serde_json::json!({
        "durationMs": duration_ms, "width": width, "height": height, "fps": 15, "sys": sys,
    })).unwrap()
}

pub(super) fn test_edit_op(value: serde_json::Value) -> EditOp {
    serde_json::from_value(value).unwrap()
}

pub(super) fn run_editor_export(
    ffmpeg: &Path, src: &Path, dest: &Path, req: &ExportRequest, my_gen: u64, on_progress: impl FnMut(u32),
) -> Result<String, String> {
    let graphs = req.validated_graphs(src, &req.media_paths())?;
    export_video_blocking(ffmpeg, src, dest, req, &graphs, my_gen, on_progress)
}

pub(super) fn run_overlay_export(ffmpeg: &Path, src: &Path, dest: &Path, source: GraphSource, edit: EditOp) {
    let _gen = EXPORT_GEN_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let req = ExportRequest {
        draft: None,
        src_path: src.to_string_lossy().to_string(),
        dest_path: dest.to_string_lossy().to_string(),
        ops: vec![edit],
        source,
        lossless_copy: false,
        copy_audio: CopyAudio::All,
        lossless_quality: false,
        format: "mp4".to_string(),
        video_kbps: Some(1000),
        trim_start_ms: None,
        trim_end_ms: None,
        total_ms: 60_000,
        run: String::new(),
        after: Default::default(),
    };
    let my_gen = VIDEO_EXPORT_GEN.fetch_add(1, Ordering::SeqCst) + 1;
    run_editor_export(ffmpeg, src, dest, &req, my_gen, |_| {}).expect("overlay export should succeed");
}

// ---- extra video sources: overlay + section clip, one real-ffmpeg test each ----

pub(super) fn ff_path_for_test(path: &Path) -> String {
    path.to_string_lossy().replace('\\', "/").replace(':', "\\:")
}

pub(super) fn ffmpeg_stream_duration_secs(ffmpeg: &Path, path: &Path, stream: &str) -> f64 {
    use std::os::windows::process::CommandExt;
    let output = std::process::Command::new(ffmpeg)
        .args(["-hide_banner", "-nostdin", "-loglevel", "error", "-progress", "pipe:1", "-i"])
        .arg(path)
        .args(["-map", stream, "-f", "null", "-"])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .expect("could not run ffmpeg");
    assert!(output.status.success(), "ffmpeg failed to decode {stream}");
    String::from_utf8_lossy(&output.stdout).lines().rev()
        .find_map(|line| line.strip_prefix("out_time_us=")?.parse::<f64>().ok())
        .expect("stream duration in microseconds") / 1_000_000.0
}

pub(super) fn sample_pixel_rgb24_at(ffmpeg: &Path, path: &Path, seconds: f64, x: u32, y: u32) -> [u8; 3] {
    use std::os::windows::process::CommandExt;
    let out = std::process::Command::new(ffmpeg)
        .args(["-y", "-hide_banner", "-loglevel", "error", "-ss", &format!("{seconds:.3}"), "-i"])
        .arg(path)
        .arg("-vf")
        .arg(format!("crop=2:2:{x}:{y}"))
        .args(["-f", "rawvideo", "-pix_fmt", "rgb24", "-frames:v", "1", "-"])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .expect("could not run ffmpeg to sample a pixel");
    assert!(out.status.success(), "pixel sample failed: {}", String::from_utf8_lossy(&out.stderr));
    [out.stdout[0], out.stdout[1], out.stdout[2]]
}

// Reference turn for comparing directly with FFmpeg autorotation.
pub(super) fn rotation_filter_for_test(quarters: u8) -> &'static str {
    match quarters {
        1 => "transpose=cclock",
        2 => "hflip,vflip",
        3 => "transpose=clock",
        _ => "null",
    }
}

// Re-labels an already encoded clip with a display-matrix rotation without touching its pixels,
// the way a phone stores a portrait take.
pub(super) fn remux_with_display_rotation(ffmpeg: &Path, src: &Path, dest: &Path, degrees: i32) {
    use std::os::windows::process::CommandExt;
    let status = std::process::Command::new(ffmpeg)
        .args(["-y", "-hide_banner", "-loglevel", "error", "-display_rotation:v", &degrees.to_string(), "-i"])
        .arg(src)
        .args(["-c", "copy"])
        .arg(dest)
        .creation_flags(CREATE_NO_WINDOW)
        .status()
        .expect("could not run ffmpeg to rotate the fixture");
    assert!(status.success());
}

// One lossless frame (rgb24 bytes) of `-filter_complex` output; no encoder in between, so two
// frames can be compared byte for byte.
pub(super) fn raw_frame_of_graph(ffmpeg: &Path, src: &Path, graph: &str) -> Vec<u8> {
    use std::os::windows::process::CommandExt;
    let out = std::process::Command::new(ffmpeg)
        .args(["-y", "-hide_banner", "-loglevel", "error", "-f", "lavfi", "-i", "color=black:s=8x8:d=1"])
        .arg("-i")
        .arg(src)
        .arg("-filter_complex")
        .arg(graph)
        .args(["-map", "[o]", "-frames:v", "1", "-pix_fmt", "rgb24", "-f", "rawvideo", "-"])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .expect("could not run ffmpeg");
    assert!(out.status.success(), "graph failed: {}", String::from_utf8_lossy(&out.stderr));
    out.stdout
}

pub(super) fn copy_request(copy_audio: CopyAudio, ops: Vec<EditOp>, lossless_copy: bool) -> ExportRequest {
    ExportRequest {
        draft: None,
        src_path: String::new(),
        dest_path: String::new(),
        ops,
        source: GraphSource::default(),
        lossless_copy,
        copy_audio,
        lossless_quality: false,
        format: "mp4".to_string(),
        video_kbps: None,
        trim_start_ms: Some(0),
        trim_end_ms: Some(1000),
        total_ms: 1000,
        run: String::new(),
        after: Default::default(),
    }
}
