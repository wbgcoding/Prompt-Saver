use super::*;
use crate::video_graph::{EditOp, GraphSource};
use super::video_common::*;

// ---- probe_media_meta: duration/size/resolution stored on a media attachment ----

#[test]
fn probe_media_meta_reads_a_real_images_dimensions_and_size() {
    let dir = std::env::temp_dir().join(format!("ps-mediameta-img-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let path = dir.join("pic.png");
    let img = image::RgbImage::from_pixel(12, 8, image::Rgb([10, 20, 30]));
    image::DynamicImage::ImageRgb8(img).save_with_format(&path, image::ImageFormat::Png).unwrap();
    let expected_size = fs::metadata(&path).unwrap().len();
    let (duration_ms, width, height, size) = probe_media_meta(None, &path);
    assert_eq!(duration_ms, 0, "a still image has no duration");
    assert_eq!((width, height), (12, 8));
    assert_eq!(size, expected_size);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn probe_media_meta_reads_a_real_videos_duration_and_dimensions() {
    let Some(ffmpeg) = test_ffmpeg() else { return };
    let dir = std::env::temp_dir().join(format!("ps-mediameta-vid-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let src = make_test_mp4(&ffmpeg, &dir, "src.mp4", 2, "64x48");
    let expected_size = fs::metadata(&src).unwrap().len();
    let (duration_ms, width, height, size) = probe_media_meta(Some(&ffmpeg), &src);
    assert!((1500..=3000).contains(&duration_ms), "duration_ms was {duration_ms}");
    assert_eq!((width, height), (64, 48));
    assert_eq!(size, expected_size);
    let _ = fs::remove_dir_all(&dir);
}

// A file that is neither a real image nor a readable video must come back as
// zeros, never an error and never a panic: probe_media_meta has no Result
// to bubble one through, on purpose (a caller stores "never measured" for
// whatever field could not be read, not a whole failed attach).
#[test]
fn probe_media_meta_on_an_unreadable_file_returns_zeros_not_an_error() {
    let dir = std::env::temp_dir().join(format!("ps-mediameta-broken-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let path = dir.join("broken.mp4");
    fs::write(&path, b"not media at all").unwrap();
    let expected_size = fs::metadata(&path).unwrap().len();
    let (duration_ms, width, height, size) = probe_media_meta(None, &path);
    assert_eq!((duration_ms, width, height), (0, 0, 0));
    assert_eq!(size, expected_size, "the file's own size is filesystem metadata, not a measurement that can fail");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn probe_media_meta_on_a_missing_file_returns_all_zeros() {
    let path = std::env::temp_dir().join(format!("ps-mediameta-missing-{}.mp4", std::process::id()));
    let (duration_ms, width, height, size) = probe_media_meta(None, &path);
    assert_eq!((duration_ms, width, height, size), (0, 0, 0, 0));
}

#[test]
fn video_folder_file_durations_ms_reads_each_files_real_duration_and_zeros_a_missing_one() {
    let Some(ffmpeg) = test_ffmpeg() else { return };
    let dir = std::env::temp_dir().join(format!("ps-batch-durations-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    make_test_mp4(&ffmpeg, &dir, "rec-a.mp4", 1, "64x48");
    make_test_mp4(&ffmpeg, &dir, "rec-b.mp4", 2, "64x48");
    let names = vec!["rec-a.mp4".to_string(), "rec-b.mp4".to_string(), "rec-missing.mp4".to_string()];
    let durations = video_folder_file_durations_ms_impl(Some(&ffmpeg), &dir, &names, &dir);
    assert_eq!(durations.len(), 3);
    assert!((500..=1500).contains(&durations[0]), "a.mp4 duration was {}", durations[0]);
    assert!((1500..=2500).contains(&durations[1]), "b.mp4 duration was {}", durations[1]);
    assert_eq!(durations[2], 0, "a missing file must come back as 0, not an error");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn mux_mic_track_real_ffmpeg_produces_two_distinct_audio_streams_and_removes_the_sidecar() {
    let Some(ffmpeg) = test_ffmpeg() else { return };
    let dir = std::env::temp_dir().join(format!("ps-muxtest-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let video = make_test_mp4_with_audio(&ffmpeg, &dir, "video.mp4", 2, "64x48");
    let sidecar = make_test_wav(&dir, "video.mic.wav", 2);
    mux_mic_track_blocking(&ffmpeg, &video, &sidecar, 128).expect("mux should succeed");
    assert!(video.is_file(), "muxed output must replace the video at the same path");
    assert!(!sidecar.is_file(), "the sidecar must be removed once muxed in");
    let probe = probe_recording_blocking(&ffmpeg, &video).expect("probe of the muxed file should succeed");
    assert!(probe.has_audio);
    assert!(probe.has_mic_track, "the muxed file must report two audio streams");
    assert_eq!(probe.mic_sidecar, None);
    let _ = fs::remove_dir_all(&dir);
}

// Silence followed by a tone in one channel: ffmpeg's own choice of AAC coder never ends on it.
#[test]
fn a_mono_track_of_silence_and_a_tone_is_encoded_to_its_end() {
    use std::os::windows::process::CommandExt;
    let Some(ffmpeg) = test_ffmpeg() else { return };
    let dir = std::env::temp_dir().join(format!("ps-monotest-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let wav = dir.join("take.mic.wav");
    let take = dir.join("take.mkv");
    let picture = ["-f", "lavfi", "-i", "color=c=black:s=64x48:r=15:d=6", "-c:v", "libx264", "-c:a", "copy"];
    for (more, out) in [(&[][..], &wav), (&picture[..], &take)] {
        let done = std::process::Command::new(&ffmpeg)
            .args(["-y", "-hide_banner", "-loglevel", "error", "-f", "lavfi", "-i"])
            .arg("sine=frequency=440:sample_rate=48000:duration=3,adelay=3000:all=1")
            .args(more)
            .arg(out)
            .creation_flags(CREATE_NO_WINDOW)
            .status()
            .unwrap();
        assert!(done.success());
    }
    let video = make_test_mp4_with_audio(&ffmpeg, &dir, "video.mp4", 6, "64x48");
    mux_mic_track_blocking(&ffmpeg, &video, &wav, 192).expect("mux should succeed");
    let converted = convert_recording_blocking(&ffmpeg, &take, "mp4", false, &dir, || false, |_| {}).expect("conversion should succeed");
    for (file, stream) in [(video.as_path(), "0:a:1"), (Path::new(&converted), "0:a:0")] {
        let secs = ffmpeg_stream_duration_secs(&ffmpeg, file, stream);
        assert!((secs - 6.0).abs() < 0.1, "{}: {secs} s", file.display());
    }
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn export_video_real_ffmpeg_lossless_trim_shortens_the_clip_via_stream_copy() {
    let _gen = EXPORT_GEN_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let Some(ffmpeg) = test_ffmpeg() else { return };
    let dir = std::env::temp_dir().join(format!("ps-exporttest-trim-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let src = make_test_mp4(&ffmpeg, &dir, "src.mp4", 4, "64x48");
    let dest = dir.join("out.mp4");
    let req = ExportRequest {
        draft: None,
        src_path: src.to_string_lossy().to_string(),
        dest_path: dest.to_string_lossy().to_string(),
        ops: Vec::new(),
        source: GraphSource::default(),
        lossless_copy: true,
        copy_audio: CopyAudio::All,
        lossless_quality: false,
        format: "mp4".to_string(),
        video_kbps: None,
        trim_start_ms: Some(0),
        trim_end_ms: Some(1000),
        total_ms: 60_000,
        run: String::new(),
        after: Default::default(),
    };
    let my_gen = VIDEO_EXPORT_GEN.fetch_add(1, Ordering::SeqCst) + 1;
    let out = run_editor_export(&ffmpeg, &src, &dest, &req, my_gen, |_| {}).expect("export should succeed");
    assert_eq!(PathBuf::from(&out), dest);
    let probe = probe_recording_blocking(&ffmpeg, &dest).expect("probe of the exported file should succeed");
    assert!(probe.duration_ms <= 1500, "trimmed export should be roughly 1s, was {}ms", probe.duration_ms);
    assert!(src.is_file(), "export must never touch the source file");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn export_video_real_ffmpeg_crops_via_the_v_output_label() {
    let _gen = EXPORT_GEN_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let Some(ffmpeg) = test_ffmpeg() else { return };
    let dir = std::env::temp_dir().join(format!("ps-exporttest-crop-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let src = make_test_mp4(&ffmpeg, &dir, "src.mp4", 1, "64x48");
    let dest = dir.join("out.mp4");
    let req = ExportRequest {
        draft: None,
        src_path: src.to_string_lossy().to_string(),
        dest_path: dest.to_string_lossy().to_string(),
        ops: vec![test_edit_op(serde_json::json!({"type":"crop","rect":{"x":0,"y":0,"w":32,"h":32}}))],
        source: test_graph_source(1000, 64, 48, false),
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
    let out = run_editor_export(&ffmpeg, &src, &dest, &req, my_gen, |_| {}).expect("export should succeed");
    assert_eq!(PathBuf::from(&out), dest);
    let probe = probe_recording_blocking(&ffmpeg, &dest).expect("probe of the exported file should succeed");
    assert_eq!((probe.width, probe.height), (32, 32), "the [v]-labelled crop must actually be applied");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn export_video_real_ffmpeg_scales_to_the_requested_dimensions() {
    let _gen = EXPORT_GEN_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let Some(ffmpeg) = test_ffmpeg() else { return };
    let dir = std::env::temp_dir().join(format!("ps-exporttest-scale-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let src = make_test_mp4(&ffmpeg, &dir, "src.mp4", 1, "64x48");
    let dest = dir.join("out.mp4");
    let req = ExportRequest {
        draft: None,
        src_path: src.to_string_lossy().to_string(),
        dest_path: dest.to_string_lossy().to_string(),
        ops: vec![EditOp::Scale { w: 32, h: 24 }],
        source: test_graph_source(1000, 64, 48, false),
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
    let out = run_editor_export(&ffmpeg, &src, &dest, &req, my_gen, |_| {}).expect("export should succeed");
    assert_eq!(PathBuf::from(&out), dest);
    let probe = probe_recording_blocking(&ffmpeg, &dest).expect("probe of the exported file should succeed");
    // ui/video.js's setScaleOp() always emits an explicit W:H pair (never
    // ffmpeg's -2 auto-side), so the real output must match both exactly.
    assert_eq!((probe.width, probe.height), (32, 24), "the [v]-labelled scale must actually be applied");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn export_video_real_ffmpeg_avi_format_carries_mpeg4_video_and_its_audio() {
    let Some(ffmpeg) = test_ffmpeg() else { return };
    let dir = std::env::temp_dir().join(format!("ps-exporttest-avi-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let src = make_test_mp4_with_audio(&ffmpeg, &dir, "src.mp4", 2, "64x48");
    let dest = dir.join("out.avi");
    let out = run_format_export(&ffmpeg, &src, &dest, "avi");
    assert_eq!(PathBuf::from(&out), dest);
    let (format_name, video_codec, audio_count) = ffmpeg_format_and_video_codec(&ffmpeg, &dest);
    assert!(format_name.contains("avi"), "format_name was {format_name}");
    assert_eq!(video_codec, "mpeg4");
    assert_eq!(audio_count, 1, "avi export must keep the source's audio track");
    let _ = fs::remove_dir_all(&dir);
}
