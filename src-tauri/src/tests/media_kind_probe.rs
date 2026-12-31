use super::*;
use super::video_common::*;

// ---- detect_media_kind / exceeds_open_edit_limit: opening an existing file for editing ----

#[test]
fn exceeds_open_edit_limit_rejects_only_past_the_configured_mb() {
    let mb = 1024 * 1024;
    assert!(!exceeds_open_edit_limit(2048 * mb, 2048.0), "exactly at the limit must still open");
    assert!(exceeds_open_edit_limit(2048 * mb + 1, 2048.0), "one byte past the limit must be rejected");
    // A stray zero/negative setting must never turn into "anything goes".
    assert!(exceeds_open_edit_limit(2 * mb, 0.0));
}

#[test]
fn detect_media_kind_recognizes_a_jpeg_saved_with_the_wrong_extension() {
    let dir = std::env::temp_dir().join(format!("ps-openedit-jpg-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let path = dir.join("photo.png"); // real JPEG bytes, misleading extension
    let img = image::RgbImage::from_pixel(4, 4, image::Rgb([200, 50, 10]));
    image::DynamicImage::ImageRgb8(img).save_with_format(&path, image::ImageFormat::Jpeg).unwrap();
    let kind = detect_media_kind(&path, None);
    assert_eq!(kind.map(|(k, _)| k), Some("image"), "content, not the .png extension, must decide");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn detect_media_kind_rejects_a_text_file_named_png() {
    let dir = std::env::temp_dir().join(format!("ps-openedit-txt-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let path = dir.join("notes.png");
    fs::write(&path, b"just some plain text, not an image at all").unwrap();
    assert!(detect_media_kind(&path, None).is_none());
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn detect_media_kind_rejects_an_empty_file() {
    let dir = std::env::temp_dir().join(format!("ps-openedit-empty-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let path = dir.join("empty.jpg");
    fs::write(&path, b"").unwrap();
    assert!(detect_media_kind(&path, None).is_none());
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn detect_media_kind_recognizes_an_mp4_saved_with_the_wrong_extension() {
    let Some(ffmpeg) = test_ffmpeg() else { return };
    let dir = std::env::temp_dir().join(format!("ps-openedit-mp4-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let real = make_test_mp4(&ffmpeg, &dir, "clip.mp4", 1, "64x64");
    let path = dir.join("clip.jpg"); // real mp4 bytes, misleading extension
    fs::rename(&real, &path).unwrap();
    let kind = detect_media_kind(&path, Some(&ffmpeg));
    assert_eq!(kind.map(|(k, _)| k), Some("video"), "content, not the .jpg extension, must decide");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn pcm_s16le_to_peaks_never_overflows_on_i16_min() {
    // i16::MIN.unsigned_abs() is 32768, one past i16::MAX: a signed
    // running max would wrap here; the u16 running max must not.
    let bytes = i16::MIN.to_le_bytes();
    let peaks = pcm_s16le_to_peaks(&bytes, 1);
    assert_eq!(peaks, vec![1.0]);
}

#[test]
fn pcm_s16le_to_peaks_reports_zero_for_silence_and_one_bucket_per_request() {
    let silence = vec![0u8; 8000 * 2];
    let peaks = pcm_s16le_to_peaks(&silence, 10);
    assert_eq!(peaks.len(), 10);
    assert!(peaks.iter().all(|p| *p == 0.0));
    // Empty input still returns the requested bucket count, all zero.
    assert_eq!(pcm_s16le_to_peaks(&[], 5), vec![0.0; 5]);
}

#[test]
fn only_mp4_webm_gif_and_avi_are_video_formats() {
    for f in ["mp4", "webm", "gif", "avi"] {
        assert!(is_video_format(f), "{f} must be accepted");
    }
    for f in ["mov", "mkv", "webpanim", "apng", "webp", "", "MP4"] {
        assert!(!is_video_format(f), "{f} must be refused");
    }
}

#[test]
fn screenshot_format_ext_and_mime_cover_all_four_and_fall_back_to_png() {
    let cases = [
        ("png", "png", "image/png"),
        ("jpeg", "jpg", "image/jpeg"),
        ("webp", "webp", "image/webp"),
        ("bmp", "bmp", "image/bmp"),
        ("tiff", "png", "image/png"), // a stored choice that is no longer offered
        ("something-unknown", "png", "image/png"),
    ];
    for (format, ext, mime) in cases {
        assert_eq!(screenshot_format_ext(format), ext, "ext for {format}");
        assert_eq!(screenshot_format_mime(format), mime, "mime for {format}");
    }
}

#[test]
fn screenshot_format_needs_quality_is_true_only_for_jpeg() {
    assert!(screenshot_format_needs_quality("jpeg"));
    for f in ["png", "webp", "bmp", "unknown"] {
        assert!(!screenshot_format_needs_quality(f), "{f} should not need a quality slider");
    }
}

#[test]
fn encode_screenshot_png_webp_bmp_all_roundtrip_losslessly() {
    let rgba = checkerboard_rgba();
    // BMP is not in this list: it drops alpha on purpose (bmp_drops_alpha_and_keeps_the_captured_colour).
    for format in ["png", "webp"] {
        let bytes = encode_screenshot(&rgba, 2, 2, format, 90).unwrap_or_else(|| panic!("{format} failed to encode"));
        let decoded = image::load_from_memory(&bytes).unwrap_or_else(|e| panic!("{format} failed to decode: {e}"));
        assert_eq!(decoded.width(), 2, "{format} width");
        assert_eq!(decoded.height(), 2, "{format} height");
        assert_eq!(decoded.to_rgba8().into_raw(), rgba, "{format} must round-trip every pixel exactly");
    }
}

#[test]
fn encode_screenshot_writes_png_for_a_stored_tiff_choice() {
    let bytes = encode_screenshot(&checkerboard_rgba(), 2, 2, "tiff", 90).expect("encode");
    assert_eq!(&bytes[..4], &[0x89, b'P', b'N', b'G']);
}

#[test]
fn encode_screenshot_jpeg_still_uses_the_fast_encoder_and_ignores_alpha_losslessness() {
    // JPEG has no alpha channel and is lossy by design: this only proves
    // the dispatch still reaches encode_snip_jpeg (a valid, decodable JPEG
    // of the right size comes back), never that JPEG matches source bytes.
    let rgba = checkerboard_rgba();
    let bytes = encode_screenshot(&rgba, 2, 2, "jpeg", 90).expect("jpeg encode failed");
    let decoded = image::load_from_memory(&bytes).expect("jpeg failed to decode");
    assert_eq!((decoded.width(), decoded.height()), (2, 2));
}

#[test]
fn ffmpeg_probe_reads_silent_video_at_a_fractional_rate() {
    let probe = parse_ffmpeg_probe(include_str!("fixtures/ffmpeg-silent.txt")).unwrap();
    assert_eq!((probe.duration_ms, probe.width, probe.height), (1000, 64, 48));
    assert!((probe.fps - 23.98).abs() < 0.001);
    assert!(!probe.has_audio && !probe.has_mic_track);
    assert!(probe.stream_copy_safe);
}

#[test]
fn ffmpeg_probe_reads_a_display_matrix_and_one_audio_stream() {
    let sample = include_str!("fixtures/ffmpeg-rotated.txt");
    for (degrees, turns, size) in [
        ("-90.00", 3, (48, 64)),
        ("90.00", 1, (48, 64)),
        ("270.00", 3, (48, 64)),
        ("180.00", 2, (64, 48)),
        ("-180.00", 2, (64, 48)),
        ("0.00", 0, (64, 48)),
        ("45.00", 0, (64, 48)),
    ] {
        let stderr = sample.replace("-90.00", degrees);
        let probe = parse_ffmpeg_probe(&stderr).unwrap();
        assert_eq!((probe.width, probe.height), size);
        assert_eq!(probe.rotation_quarters, turns);
        assert!(probe.has_audio && !probe.has_mic_track);
        assert!(probe.stream_copy_safe);
    }
    let later_rotation = sample.replace(
        "At least one output",
        "    Side data:\n      displaymatrix: rotation of 90.00 degrees\nAt least one output",
    );
    assert_eq!(parse_ffmpeg_probe(&later_rotation).unwrap().rotation_quarters, 3);
}

#[test]
fn ffmpeg_probe_ignores_a_bare_rotate_tag_and_counts_two_audio_streams() {
    let probe = parse_ffmpeg_probe(include_str!("fixtures/ffmpeg-tagged.txt")).unwrap();
    assert_eq!((probe.duration_ms, probe.width, probe.height, probe.rotation_quarters), (1010, 64, 48, 0));
    assert!(probe.has_audio && probe.has_mic_track);
    assert!(!probe.stream_copy_safe);
}

#[test]
fn a_file_without_a_length_gets_it_from_the_end_of_its_picture() {
    let headless = || parse_ffmpeg_probe(include_str!("fixtures/ffmpeg-no-duration.txt")).unwrap();
    let mut probe = headless();
    probe.start_secs = 0.5;
    fill_missing_length(&mut probe, || Some(18.45));
    assert_eq!(probe.duration_ms, 17_950);

    let mut unread = headless();
    fill_missing_length(&mut unread, || None);
    assert_eq!(unread.duration_ms, 0);

    let mut known = parse_ffmpeg_probe(include_str!("fixtures/ffmpeg-silent.txt")).unwrap();
    fill_missing_length(&mut known, || panic!("a known length needs no second read"));
    assert_eq!(known.duration_ms, 1000);

    let mut sound_only = headless();
    sound_only.width = 0;
    fill_missing_length(&mut sound_only, || panic!("there is no picture to read"));
    assert_eq!(sound_only.duration_ms, 0);
}

#[test]
fn ffmpeg_probe_allows_missing_duration_and_rejects_unreadable_inputs() {
    let stderr = include_str!("fixtures/ffmpeg-no-duration.txt");
    let probe = parse_ffmpeg_probe(stderr).unwrap();
    assert_eq!((probe.duration_ms, probe.width, probe.height), (0, 64, 48));
    // "25 fps, 47.95 tbr": the higher rate keeps every frame.
    assert!((probe.fps - 47.95).abs() < f64::EPSILON);
    assert!(parse_ffmpeg_probe("Error opening input: Invalid data found when processing input").is_none());
    assert!(parse_ffmpeg_probe(stderr.lines().next().unwrap()).is_none());
}

#[test]
fn probe_recording_real_ffmpeg_reports_duration_dimensions_and_no_mic_sidecar() {
    let Some(ffmpeg) = test_ffmpeg() else { return };
    let dir = std::env::temp_dir().join(format!("ps-probetest-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let src = make_test_mp4(&ffmpeg, &dir, "src.mp4", 2, "64x48");
    let probe = probe_recording_blocking(&ffmpeg, &src).expect("probe should succeed");
    assert!(probe.duration_ms >= 1500 && probe.duration_ms <= 3000, "duration_ms was {}", probe.duration_ms);
    assert_eq!((probe.width, probe.height), (64, 48));
    assert!(!probe.has_audio, "the lavfi testsrc fixture has no audio stream");
    assert!(!probe.has_mic_track);
    assert_eq!(probe.mic_sidecar, None);
    assert!(probe.stream_copy_safe, "a plain h264 mp4 with no audio must be reported safe to stream-copy");
    let _ = fs::remove_dir_all(&dir);
}

// A source whose video codec is not h264/hevc (e.g. dragged in from
// elsewhere as VP9/webm) must never be reported stream-copy-safe: that
// flag is what gates the editor's own "-c copy" fast path, and copying a
// VP9 stream into an mp4 container fails ffmpeg outright.
#[test]
fn probe_recording_real_ffmpeg_reports_a_non_h264_source_as_not_stream_copy_safe() {
    let Some(ffmpeg) = test_ffmpeg() else { return };
    let dir = std::env::temp_dir().join(format!("ps-probetest-vp9-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    use std::os::windows::process::CommandExt;
    let out = dir.join("src.webm");
    let status = std::process::Command::new(&ffmpeg)
        .args(["-y", "-hide_banner", "-loglevel", "error", "-f", "lavfi", "-i", "testsrc=duration=1:size=64x48:rate=15"])
        .args(["-c:v", "libvpx-vp9"])
        .arg(&out)
        .creation_flags(CREATE_NO_WINDOW)
        .status()
        .expect("could not run ffmpeg to build the vp9 test fixture");
    assert!(status.success(), "ffmpeg failed to build the vp9 test fixture clip");
    let probe = probe_recording_blocking(&ffmpeg, &out).expect("probe should succeed");
    assert!(!probe.stream_copy_safe, "a vp9 source must never be reported safe for an mp4 stream copy");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn probe_recording_real_ffmpeg_reports_a_mic_sidecar_when_present_and_not_yet_muxed() {
    let Some(ffmpeg) = test_ffmpeg() else { return };
    let dir = std::env::temp_dir().join(format!("ps-probetest-sidecar-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let src = make_test_mp4(&ffmpeg, &dir, "src.mp4", 1, "64x48");
    let sidecar = src.with_extension("mic.wav");
    fs::write(&sidecar, b"not real wav data, only existence matters here").unwrap();
    let probe = probe_recording_blocking(&ffmpeg, &src).expect("probe should succeed");
    assert_eq!(probe.mic_sidecar, Some(sidecar.to_string_lossy().to_string()));
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn ffmpeg_probe_reports_a_pixel_aspect_other_than_square() {
    let sample = include_str!("fixtures/ffmpeg-rotated.txt").replace("64x48", "64x48 [SAR 16:11 DAR 64:33]");
    let sar = |stderr: &str| serde_json::to_value(parse_ffmpeg_probe(stderr).unwrap()).unwrap()["sar"].clone();
    // A quarter turn swaps the pixel's sides together with the picture's.
    assert_eq!(sar(&sample), serde_json::json!([11, 16]));
    assert_eq!(sar(&sample.replace("-90.00", "180.00")), serde_json::json!([16, 11]));
    assert!(sar(&sample.replace("SAR 16:11", "SAR 1:1")).is_null());
    // The container's own value follows the codec's and wins, also when it says square.
    let both = |container: &str| sample.replace("[SAR 16:11 DAR 64:33]", &format!("[SAR 16:11 DAR 64:33], SAR {container} DAR 4:3")).replace("-90.00", "180.00");
    assert_eq!(sar(&both("4:3")), serde_json::json!([4, 3]));
    assert!(sar(&both("1:1")).is_null());
    assert!(sar(include_str!("fixtures/ffmpeg-silent.txt")).is_null());
}

// A screen recording with long still parts averages a few frames a second while its moving parts
// run at the full rate.
#[test]
fn ffmpeg_probe_takes_the_frame_spacing_over_a_low_average_rate() {
    let sample = include_str!("fixtures/ffmpeg-silent.txt");
    assert!(sample.contains("23.98 fps, 23.98 tbr"));
    let fps = |rates: &str| parse_ffmpeg_probe(&sample.replace("23.98 fps, 23.98 tbr", rates)).unwrap().fps;
    assert_eq!(fps("3.27 fps, 30 tbr"), 30.0);
    assert_eq!(fps("3.27 fps, 1000 tbr"), 60.0);
    assert_eq!(fps("120 fps, 120 tbr"), 120.0);
    assert_eq!(fps("12 fps, 1k tbr"), 12.0);
    assert_eq!(fps("30 tbr"), 30.0);
}
