use super::*;
use crate::video_graph::EditOp;
use super::video_common::*;

#[test]
fn export_video_real_ffmpeg_frame_overlay_draws_a_visible_border() {
    let Some(ffmpeg) = test_ffmpeg() else { return };
    let dir = std::env::temp_dir().join(format!("ps-ovtest-frame-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let src = make_test_mp4(&ffmpeg, &dir, "src.mp4", 1, "64x48");
    let dest = dir.join("out.mp4");
    run_overlay_export(&ffmpeg, &src, &dest, test_graph_source(1000, 64, 48, false), test_edit_op(serde_json::json!({"type":"frame","startMs":0,"endMs":1000,"rect":{"x":0,"y":0,"w":64,"h":48},"color":"#ffffff","thickness":4})));
    assert_rgb_near(sample_pixel_rgb24(&ffmpeg, &dest, 0, 0), [255, 255, 255], "the drawbox border must be white");
    assert!(sample_pixel_rgb24(&ffmpeg, &src, 0, 0).iter().any(|c| *c < 255 - 2 * PIXEL_SLACK), "the source under the border is not white already");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn export_video_real_ffmpeg_image_overlay_composites_the_picture() {
    let Some(ffmpeg) = test_ffmpeg() else { return };
    let dir = std::env::temp_dir().join(format!("ps-ovtest-image-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let src = make_test_mp4(&ffmpeg, &dir, "src.mp4", 1, "64x48");
    let badge = dir.join("badge.png");
    use std::os::windows::process::CommandExt;
    let status = std::process::Command::new(&ffmpeg)
        .args(["-y", "-hide_banner", "-loglevel", "error", "-f", "lavfi", "-i", "color=c=red:s=10x10", "-frames:v", "1"])
        .arg(&badge)
        .creation_flags(CREATE_NO_WINDOW)
        .status()
        .expect("could not build the badge fixture");
    assert!(status.success());
    let dest = dir.join("out.mp4");
    run_overlay_export(&ffmpeg, &src, &dest, test_graph_source(1000, 64, 48, false), test_edit_op(serde_json::json!({"type":"image","startMs":0,"endMs":1000,"rect":{"x":5,"y":5,"w":10,"h":10},"path":badge,"opacity":100})));
    assert_rgb_near(sample_pixel_rgb24(&ffmpeg, &dest, 6, 6), [252, 0, 0], "the overlaid badge must show its red pixels");
    let under = sample_pixel_rgb24(&ffmpeg, &src, 6, 6);
    assert!(under.iter().zip([252u8, 0, 0]).any(|(g, w)| g.abs_diff(w) > 2 * PIXEL_SLACK), "the source under the badge is not red already: {under:?}");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn export_video_real_ffmpeg_text_overlay_draws_its_plate_box() {
    let Some(ffmpeg) = test_ffmpeg() else { return };
    let font = PathBuf::from(windows_fonts_dir()).join("segoeui.ttf");
    if !font.is_file() { return; } // a stripped CI image without the standard fonts skips this
    let dir = std::env::temp_dir().join(format!("ps-ovtest-text-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let src = make_test_mp4(&ffmpeg, &dir, "src.mp4", 1, "64x48");
    let dest = dir.join("out.mp4");
    run_overlay_export(&ffmpeg, &src, &dest, test_graph_source(1000, 64, 48, false), test_edit_op(serde_json::json!({"type":"text","startMs":0,"endMs":1000,"x":5,"y":4,"fontPx":12,"color":"#ffffff","text":"Test","back":"plate"})));
    // (8,2) is a non-black texel of the test pattern under the plate box --
    // a corner-of-frame black pixel would stay black under a black@0.5
    // plate and hide a completely missing overlay.
    let before = sample_pixel_rgb24(&ffmpeg, &src, 8, 2);
    let after = sample_pixel_rgb24(&ffmpeg, &dest, 8, 2);
    assert_ne!(before, after, "the drawtext plate box must darken the frame under the caption");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn export_video_real_ffmpeg_text_overlay_draws_its_outline() {
    let Some(ffmpeg) = test_ffmpeg() else { return };
    let font = PathBuf::from(windows_fonts_dir()).join("segoeui.ttf");
    if !font.is_file() { return; } // a stripped CI image without the standard fonts skips this
    let dir = std::env::temp_dir().join(format!("ps-ovtest-text-outline-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let src = make_test_mp4(&ffmpeg, &dir, "src.mp4", 1, "64x48");
    let dest = dir.join("out.mp4");
    run_overlay_export(&ffmpeg, &src, &dest, test_graph_source(1000, 64, 48, false), test_edit_op(serde_json::json!({"type":"text","startMs":0,"endMs":1000,"x":5,"y":4,"fontPx":12,"color":"#ffffff","text":"Test","back":"outline"})));
    // (8,6) sits just above the caption's first letter, inside the outline's
    // 3px ring but outside the letter itself: confirmed empirically against
    // this exact filter string.
    let before = sample_pixel_rgb24(&ffmpeg, &src, 8, 6);
    assert!(before.iter().any(|c| c.abs_diff(17) > 2 * PIXEL_SLACK), "the source under the outline is not dark already: {before:?}");
    assert_rgb_near(sample_pixel_rgb24(&ffmpeg, &dest, 8, 6), [17, 17, 17],
        "the drawtext outline must paint its border colour around the caption");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn export_video_real_ffmpeg_pixelate_overlay_flattens_the_blocked_region() {
    let Some(ffmpeg) = test_ffmpeg() else { return };
    let dir = std::env::temp_dir().join(format!("ps-ovtest-pixelate-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let src = make_test_mp4(&ffmpeg, &dir, "src.mp4", 1, "64x48");
    let dest = dir.join("out.mp4");
    run_overlay_export(&ffmpeg, &src, &dest, test_graph_source(1000, 64, 48, false), test_edit_op(serde_json::json!({"type":"pixelate","startMs":0,"endMs":1000,"rect":{"x":24,"y":16,"w":16,"h":16},"blockPx":4})));
    let a = sample_pixel_rgb24(&ffmpeg, &dest, 24, 16);
    let b = sample_pixel_rgb24(&ffmpeg, &dest, 26, 16);
    assert_eq!(a, b, "two texels inside the same 4px pixelation block must come out identical");
    let original = sample_pixel_rgb24(&ffmpeg, &src, 24, 16);
    assert_ne!(a, original, "the pixelated block must actually differ from the untouched source");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn export_video_real_ffmpeg_spotlight_overlay_dims_outside_the_clear_rect() {
    let Some(ffmpeg) = test_ffmpeg() else { return };
    let dir = std::env::temp_dir().join(format!("ps-ovtest-spotlight-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let src = make_test_mp4(&ffmpeg, &dir, "src.mp4", 1, "64x48");
    let dest = dir.join("out.mp4");
    run_overlay_export(&ffmpeg, &src, &dest, test_graph_source(1000, 64, 48, false), test_edit_op(serde_json::json!({"type":"spotlight","startMs":0,"endMs":1000,"rect":{"x":22,"y":14,"w":20,"h":20},"dim":0.6})));
    // Outside the clear rect (50,24 is a non-black test-pattern texel, well
    // clear of the 22..42 x 14..34 clear rect) must be dimmed toward black;
    // inside the clear rect must match the untouched source.
    let dimmed = sample_pixel_rgb24(&ffmpeg, &dest, 50, 24);
    let original_corner = sample_pixel_rgb24(&ffmpeg, &src, 50, 24);
    assert_ne!(dimmed, original_corner, "outside the spotlight must be darkened");
    let clear = sample_pixel_rgb24(&ffmpeg, &dest, 30, 22);
    let original_clear = sample_pixel_rgb24(&ffmpeg, &src, 30, 22);
    assert_eq!(clear, original_clear, "inside the spotlight's clear rect the picture must be untouched");
    let _ = fs::remove_dir_all(&dir);
}

// Proves the "Lossless" quality tier actually stays lossless (a real
// -crf 0 re-encode) rather than silently falling back to an ordinary
// bitrate cap: the same request with only lossless_quality flipped and
// a deliberately low video_kbps must produce a dramatically larger file.
#[test]
fn export_video_real_ffmpeg_lossless_quality_is_far_larger_than_a_capped_bitrate_reencode() {
    let _gen = EXPORT_GEN_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let Some(ffmpeg) = test_ffmpeg() else { return };
    let dir = std::env::temp_dir().join(format!("ps-exporttest-lossless-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let src = make_test_mp4(&ffmpeg, &dir, "src.mp4", 3, "320x240");
    let lossless_dest = dir.join("lossless.mp4");
    let capped_dest = dir.join("capped.mp4");
    let lossless_req = ExportRequest {
        draft: None,
        src_path: src.to_string_lossy().to_string(),
        dest_path: lossless_dest.to_string_lossy().to_string(),
        ops: vec![EditOp::Scale { w: 320, h: 240 }],
        source: test_graph_source(3000, 320, 240, false),
        lossless_copy: false,
        copy_audio: CopyAudio::All,
        lossless_quality: true,
        format: "mp4".to_string(),
        video_kbps: Some(300),
        trim_start_ms: None,
        trim_end_ms: None,
        total_ms: 60_000,
        run: String::new(),
        after: Default::default(),
    };
    let capped_req = ExportRequest {
        draft: None,
        src_path: src.to_string_lossy().to_string(),
        dest_path: capped_dest.to_string_lossy().to_string(),
        ops: vec![EditOp::Scale { w: 320, h: 240 }],
        source: test_graph_source(3000, 320, 240, false),
        lossless_copy: false,
        copy_audio: CopyAudio::All,
        lossless_quality: false,
        format: "mp4".to_string(),
        video_kbps: Some(300),
        trim_start_ms: None,
        trim_end_ms: None,
        total_ms: 60_000,
        run: String::new(),
        after: Default::default(),
    };
    let gen1 = VIDEO_EXPORT_GEN.fetch_add(1, Ordering::SeqCst) + 1;
    run_editor_export(&ffmpeg, &src, &lossless_dest, &lossless_req, gen1, |_| {}).expect("lossless export should succeed");
    let gen2 = VIDEO_EXPORT_GEN.fetch_add(1, Ordering::SeqCst) + 1;
    run_editor_export(&ffmpeg, &src, &capped_dest, &capped_req, gen2, |_| {}).expect("capped export should succeed");
    let lossless_len = fs::metadata(&lossless_dest).unwrap().len();
    let capped_len = fs::metadata(&capped_dest).unwrap().len();
    assert!(
        lossless_len > capped_len * 2,
        "a crf-0 lossless re-encode ({lossless_len} bytes) must be dramatically larger than a 300kbps-capped one ({capped_len} bytes), otherwise Lossless quality is silently falling back to a bitrate cap again"
    );
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn export_video_real_ffmpeg_gif_with_an_audio_source_produces_a_silent_gif() {
    let _gen = EXPORT_GEN_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let Some(ffmpeg) = test_ffmpeg() else { return };
    let dir = std::env::temp_dir().join(format!("ps-exporttest-gif-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let src = make_test_mp4_with_audio(&ffmpeg, &dir, "src.mp4", 1, "64x48");
    let dest = dir.join("out.gif");
    let req = ExportRequest {
        draft: None,
        src_path: src.to_string_lossy().to_string(),
        dest_path: dest.to_string_lossy().to_string(),
        ops: vec![EditOp::Scale { w: 32, h: 32 }],
        source: test_graph_source(1000, 64, 48, true),
        lossless_copy: false,
        copy_audio: CopyAudio::All,
        lossless_quality: false,
        format: "gif".to_string(),
        video_kbps: None,
        trim_start_ms: None,
        trim_end_ms: None,
        total_ms: 60_000,
        run: String::new(),
        after: Default::default(),
    };
    let my_gen = VIDEO_EXPORT_GEN.fetch_add(1, Ordering::SeqCst) + 1;
    let out = run_editor_export(&ffmpeg, &src, &dest, &req, my_gen, |_| {}).expect("gif export should succeed");
    let bytes = fs::read(&out).unwrap();
    assert_eq!(&bytes[0..3], b"GIF");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn export_video_real_ffmpeg_two_clips_of_different_resolution_and_rate_concatenate_cleanly() {
    let _gen = EXPORT_GEN_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let Some(ffmpeg) = test_ffmpeg() else { return };
    let dir = std::env::temp_dir().join(format!("ps-clip-concat-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let main = make_test_mp4_with_audio(&ffmpeg, &dir, "main.mp4", 2, "64x48");
    let extra = make_test_mp4_with_audio(&ffmpeg, &dir, "extra.mp4", 1, "100x80");
    let dest = dir.join("out.mp4");
    let req = ExportRequest {
        draft: None,
        src_path: main.to_string_lossy().to_string(),
        dest_path: dest.to_string_lossy().to_string(),
        ops: vec![test_edit_op(serde_json::json!({"type":"clip","path":extra,"position":"end","durationMs":1000,"hasAudio":true}))],
        source: test_graph_source(2000, 64, 48, true),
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
    run_editor_export(&ffmpeg, &main, &dest, &req, my_gen, |_| {}).expect("concat export should succeed");
    let (_, video_codec, audio_count) = ffmpeg_format_and_video_codec(&ffmpeg, &dest);
    assert_eq!(video_codec, "h264");
    assert_eq!(audio_count, 1, "the two source audio tracks must end up mixed into one output track");
    let probe = probe_recording_blocking(&ffmpeg, &dest).expect("probe of the exported file should succeed");
    assert_eq!((probe.width, probe.height), (64, 48), "the joined clip must carry the MAIN video's own size, not the inserted clip's");
    assert!((2700..=3300).contains(&probe.duration_ms), "expected roughly 3s (2s main + 1s inserted), was {}ms", probe.duration_ms);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn export_video_real_ffmpeg_a_silent_inserted_clip_gets_silence_and_does_not_shift_the_track() {
    let _gen = EXPORT_GEN_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let Some(ffmpeg) = test_ffmpeg() else { return };
    let dir = std::env::temp_dir().join(format!("ps-clip-silence-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let main = make_test_mp4_with_audio(&ffmpeg, &dir, "main.mp4", 2, "64x48");
    // No -c:a at all: the inserted clip genuinely has no audio track,
    // so the graph must fill the gap with silence instead of
    // just skipping (or every track after it drifts out of sync).
    let extra = make_test_mp4(&ffmpeg, &dir, "extra.mp4", 1, "64x48");
    let dest = dir.join("out.mp4");
    let req = ExportRequest {
        draft: None,
        src_path: main.to_string_lossy().to_string(),
        dest_path: dest.to_string_lossy().to_string(),
        ops: vec![test_edit_op(serde_json::json!({"type":"clip","path":extra,"position":"end","durationMs":1000,"hasAudio":false}))],
        source: test_graph_source(2000, 64, 48, true),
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
    run_editor_export(&ffmpeg, &main, &dest, &req, my_gen, |_| {}).expect("export should succeed");
    let video_dur = ffmpeg_stream_duration_secs(&ffmpeg, &dest, "0:v:0");
    let audio_dur = ffmpeg_stream_duration_secs(&ffmpeg, &dest, "0:a:0");
    assert!((video_dur - audio_dur).abs() < 0.3, "audio must not drift from video once silence is inserted: video={video_dur}s audio={audio_dur}s");
    assert!((2.7..=3.3).contains(&video_dur), "expected roughly 3s total, was {video_dur}s");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn export_video_real_ffmpeg_video_overlay_appears_only_in_its_own_time_range() {
    let Some(ffmpeg) = test_ffmpeg() else { return };
    let dir = std::env::temp_dir().join(format!("ps-ovtest-video-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let src = make_test_mp4(&ffmpeg, &dir, "src.mp4", 3, "64x48");
    // A pure green clip: unmistakable against the base testsrc pattern's
    // own colours, so a hit at (0,0) rules out every branch except "the
    // overlay drew there".
    use std::os::windows::process::CommandExt;
    let overlay_src = dir.join("overlay.mp4");
    let status = std::process::Command::new(&ffmpeg)
        .args(["-y", "-hide_banner", "-loglevel", "error", "-f", "lavfi", "-i", "color=c=green:s=8x8:d=1", "-c:v", "libx264", "-pix_fmt", "yuv420p"])
        .arg(&overlay_src)
        .creation_flags(CREATE_NO_WINDOW)
        .status()
        .expect("could not build the green overlay fixture");
    assert!(status.success());
    let dest = dir.join("out.mp4");
    run_overlay_export(&ffmpeg, &src, &dest, test_graph_source(3000, 64, 48, false), test_edit_op(serde_json::json!({"type":"video","startMs":1000,"endMs":2000,"rect":{"x":0,"y":0,"w":8,"h":8},"path":overlay_src,"opacity":100,"videoDurationMs":1000})));
    let before = sample_pixel_rgb24_at(&ffmpeg, &dest, 0.2, 0, 0);
    let during = sample_pixel_rgb24_at(&ffmpeg, &dest, 1.5, 0, 0);
    let after = sample_pixel_rgb24_at(&ffmpeg, &dest, 2.8, 0, 0);
    // Pure green survives the h264 re-encode almost exactly but not
    // pixel-perfectly: a few units of quantization noise either way is
    // expected, not a sign the overlay drew the wrong thing.
    let is_green = |p: [u8; 3]| p[0] < 20 && (p[1] as i16 - 128).abs() < 20 && p[2] < 20;
    assert!(is_green(during), "the overlay must be visible at t=1.5s, sampled {during:?}");
    assert!(!is_green(before), "the overlay must not be visible before its range, sampled {before:?}");
    assert!(!is_green(after), "the overlay must not be visible after its range, sampled {after:?}");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn export_video_real_ffmpeg_video_overlay_starts_at_its_own_beginning() {
    let Some(ffmpeg) = test_ffmpeg() else { return };
    let dir = std::env::temp_dir().join(format!("ps-ovtest-videostart-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let src = make_test_mp4(&ffmpeg, &dir, "src.mp4", 6, "64x48");
    // A red half then a blue half, one second each: a clip whose own first
    // frame is unmistakably different from its own later frames, which a
    // constant-colour fixture (like the sibling test above) cannot tell
    // apart from "the overlay decoded from the wrong point in its file".
    use std::os::windows::process::CommandExt;
    let overlay_src = dir.join("overlay.mp4");
    let status = std::process::Command::new(&ffmpeg)
        .args(["-y", "-hide_banner", "-loglevel", "error"])
        .args(["-f", "lavfi", "-i", "color=c=red:s=8x8:d=1"])
        .args(["-f", "lavfi", "-i", "color=c=blue:s=8x8:d=1"])
        .args(["-filter_complex", "[0:v][1:v]concat=n=2:v=1:a=0[v]", "-map", "[v]"])
        .args(["-c:v", "libx264", "-pix_fmt", "yuv420p", "-r", "15"])
        .arg(&overlay_src)
        .creation_flags(CREATE_NO_WINDOW)
        .status()
        .expect("could not build the red/blue overlay fixture");
    assert!(status.success());
    let dest = dir.join("out.mp4");
    run_overlay_export(&ffmpeg, &src, &dest, test_graph_source(6000, 64, 48, false), test_edit_op(serde_json::json!({"type":"video","startMs":3000,"endMs":5000,"rect":{"x":0,"y":0,"w":8,"h":8},"path":overlay_src,"opacity":100,"videoDurationMs":2000})));
    let before = sample_pixel_rgb24_at(&ffmpeg, &dest, 2.5, 0, 0);
    let just_after_start = sample_pixel_rgb24_at(&ffmpeg, &dest, 3.3, 0, 0);
    let after_its_own_midpoint = sample_pixel_rgb24_at(&ffmpeg, &dest, 4.3, 0, 0);
    let is_red = |p: [u8; 3]| p[0] > 180 && p[1] < 40 && p[2] < 40;
    let is_blue = |p: [u8; 3]| p[0] < 40 && p[1] < 40 && p[2] > 180;
    assert!(!is_red(before) && !is_blue(before), "no overlay colour before its range, sampled {before:?}");
    assert!(is_red(just_after_start), "the overlay's own first (red) frame must show right after its start, sampled {just_after_start:?}");
    assert!(is_blue(after_its_own_midpoint), "the overlay's own second (blue) half must show once its own clip reaches it, sampled {after_its_own_midpoint:?}");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn export_video_real_ffmpeg_an_overlay_longer_than_the_recording_does_not_lengthen_it() {
    let Some(ffmpeg) = test_ffmpeg() else { return };
    let dir = std::env::temp_dir().join(format!("ps-ovtest-long-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let src = make_test_mp4(&ffmpeg, &dir, "src.mp4", 1, "64x48");
    let overlay = make_test_mp4(&ffmpeg, &dir, "overlay.mp4", 4, "16x16");
    let dest = dir.join("out.mp4");
    run_overlay_export(&ffmpeg, &src, &dest, test_graph_source(1000, 64, 48, false), test_edit_op(serde_json::json!({"type":"video","startMs":0,"endMs":1000,"rect":{"x":0,"y":0,"w":8,"h":8},"path":overlay,"opacity":100,"videoDurationMs":4000})));
    let secs = ffmpeg_stream_duration_secs(&ffmpeg, &dest, "0:v:0");
    assert!(secs < 1.5, "the export runs {secs} s for a recording of 1 s");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn export_video_real_ffmpeg_a_key_pressed_very_often_still_exports() {
    let Some(ffmpeg) = test_ffmpeg() else { return };
    let dir = std::env::temp_dir().join(format!("ps-ovtest-keys-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let src = make_test_mp4(&ffmpeg, &dir, "src.mp4", 7, "160x120");
    // ffmpeg refuses an enable expression built as one flat sum of about a hundred terms.
    let events: Vec<_> = (0..150)
        .flat_map(|i| [
            serde_json::json!({"vk": 32, "t_ms": i * 40, "down": true}),
            serde_json::json!({"vk": 32, "t_ms": i * 40 + 10, "down": false}),
        ])
        .collect();
    for (preset, name) in [("custom", "custom.mp4"), ("pressed", "pressed.mp4")] {
        let source = serde_json::from_value(serde_json::json!({
            "durationMs": 7000, "width": 160, "height": 120, "fps": 15,
            "keySidecar": {"hold_ms": 5, "events": events},
        })).unwrap();
        run_overlay_export(&ffmpeg, &src, &dir.join(name), source, test_edit_op(serde_json::json!({
            "type": "keys", "startMs": 0, "endMs": 7000, "rect": {"x": 0, "y": 0, "w": 100, "h": 40},
            "opacity": 100, "preset": preset, "color": "#ffffff", "activeColor": "#ff0000", "keys": [32],
        })));
    }
    let _ = fs::remove_dir_all(&dir);
}

// One second of red, then one second of blue.
fn red_then_blue(ffmpeg: &std::path::Path, dir: &std::path::Path, name: &str, format: &[&str]) -> std::path::PathBuf {
    use std::os::windows::process::CommandExt;
    let out = dir.join(name);
    let status = std::process::Command::new(ffmpeg)
        .args(["-y", "-hide_banner", "-loglevel", "error"])
        .args(["-f", "lavfi", "-i", "color=c=red:size=32x32:rate=10:duration=1"])
        .args(["-f", "lavfi", "-i", "color=c=blue:size=32x32:rate=10:duration=1"])
        .args(["-filter_complex", "concat=n=2:v=1:a=0"])
        .args(format)
        .arg(&out)
        .creation_flags(CREATE_NO_WINDOW)
        .status()
        .expect("could not run ffmpeg to build the test fixture");
    assert!(status.success(), "ffmpeg failed to build {name}");
    out
}

fn assert_red(sample: [u8; 3], when: &str) {
    assert!(sample[0] > 200 && sample[2] < 60, "{when}: expected red, got {sample:?}");
}

fn assert_blue(sample: [u8; 3], when: &str) {
    assert!(sample[2] > 200 && sample[0] < 60, "{when}: expected blue, got {sample:?}");
}

// An 80x40 photo, red on the left and blue on the right, tagged as EXIF orientation 6.
fn sideways_jpeg(ffmpeg: &std::path::Path, dir: &std::path::Path) -> std::path::PathBuf {
    use std::os::windows::process::CommandExt;
    let plain = dir.join("plain.jpg");
    let status = std::process::Command::new(ffmpeg)
        .args(["-y", "-hide_banner", "-loglevel", "error"])
        .args(["-f", "lavfi", "-i", "color=c=red:size=40x40:duration=1"])
        .args(["-f", "lavfi", "-i", "color=c=blue:size=40x40:duration=1"])
        .args(["-filter_complex", "hstack", "-frames:v", "1", "-q:v", "2"])
        .arg(&plain)
        .creation_flags(CREATE_NO_WINDOW)
        .status()
        .expect("could not run ffmpeg to build the test fixture");
    assert!(status.success(), "ffmpeg failed to build the photo");
    let bytes = fs::read(&plain).unwrap();
    let mut tagged = bytes[..2].to_vec();
    tagged.extend_from_slice(b"\xff\xe1\x00\x22Exif\0\0MM\0\x2a\0\0\0\x08");
    tagged.extend_from_slice(b"\0\x01\x01\x12\0\x03\0\0\0\x01\0\x06\0\0\0\0\0\0");
    tagged.extend_from_slice(&bytes[2..]);
    let photo = dir.join("photo.jpg");
    fs::write(&photo, tagged).unwrap();
    photo
}

#[test]
fn the_picture_check_tells_moving_and_turned_pictures_apart() {
    let Some(ffmpeg) = test_ffmpeg() else { return };
    let dir = std::env::temp_dir().join(format!("ps-ovtest-probe-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let facts = |path: &std::path::Path| {
        let probe = crate::video_editor::read_overlay_image(path);
        (probe.rot_quarters, probe.animated)
    };
    assert_eq!(facts(&red_then_blue(&ffmpeg, &dir, "moving.gif", &[])), (0, true));
    assert_eq!(facts(&red_then_blue(&ffmpeg, &dir, "moving.png", &["-f", "apng", "-plays", "1"])), (0, true));
    assert_eq!(facts(&red_then_blue(&ffmpeg, &dir, "one.gif", &["-frames:v", "1"])), (0, false));
    assert_eq!(facts(&red_then_blue(&ffmpeg, &dir, "one.png", &["-frames:v", "1", "-update", "1"])), (0, false));
    assert_eq!(facts(&sideways_jpeg(&ffmpeg, &dir)), (3, false));
    let broken = dir.join("broken.gif");
    fs::write(&broken, b"GIF89a").unwrap();
    assert_eq!(facts(&broken), (0, false));
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn export_video_real_ffmpeg_a_moving_picture_plays_over_and_over() {
    let Some(ffmpeg) = test_ffmpeg() else { return };
    let dir = std::env::temp_dir().join(format!("ps-ovtest-moving-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let src = make_test_mp4(&ffmpeg, &dir, "src.mp4", 16, "64x48");
    for (name, format) in [("moving.gif", &[][..]), ("moving.png", &["-f", "apng", "-plays", "1"][..])] {
        let picture = red_then_blue(&ffmpeg, &dir, name, format);
        let dest = dir.join(format!("{name}.mp4"));
        run_overlay_export(&ffmpeg, &src, &dest, test_graph_source(16_000, 64, 48, false), test_edit_op(serde_json::json!({
            "type": "image", "startMs": 10_000, "endMs": 15_000, "path": picture, "animated": true,
            "rect": {"x": 8, "y": 8, "w": 32, "h": 32},
        })));
        let at = |seconds| sample_pixel_rgb24_at(&ffmpeg, &dest, seconds, 24, 24);
        assert_red(at(10.5), name);
        assert_blue(at(11.5), name);
        assert_red(at(12.5), name);
        assert_blue(at(13.5), name);
        assert_red(at(14.5), name);
        let after = at(15.5);
        let plain = sample_pixel_rgb24_at(&ffmpeg, &src, 15.5, 24, 24);
        assert!(after.iter().zip(plain).all(|(a, b)| a.abs_diff(b) <= 24), "{name}: gone after its end, {after:?} {plain:?}");
    }
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn export_video_real_ffmpeg_a_phone_photo_stands_upright() {
    let Some(ffmpeg) = test_ffmpeg() else { return };
    let dir = std::env::temp_dir().join(format!("ps-ovtest-photo-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let src = make_test_mp4(&ffmpeg, &dir, "src.mp4", 1, "64x48");
    let photo = sideways_jpeg(&ffmpeg, &dir);
    let dest = dir.join("out.mp4");
    run_overlay_export(&ffmpeg, &src, &dest, test_graph_source(1000, 64, 48, false), test_edit_op(serde_json::json!({
        "type": "image", "startMs": 0, "endMs": 1000, "path": photo, "rotQuarters": 3,
        "rect": {"x": 10, "y": 4, "w": 20, "h": 40},
    })));
    assert_red(sample_pixel_rgb24_at(&ffmpeg, &dest, 0.2, 20, 12), "the top of the photo");
    assert_blue(sample_pixel_rgb24_at(&ffmpeg, &dest, 0.2, 20, 36), "the bottom of the photo");
    let _ = fs::remove_dir_all(&dir);
}

// A caption starts at the font's ascent, as in the preview, so letters of different height stand
// on one line.
#[test]
fn export_video_real_ffmpeg_captions_of_different_letters_share_a_baseline() {
    let Some(ffmpeg) = test_ffmpeg() else { return };
    let dir = std::env::temp_dir().join(format!("ps-ovtest-baseline-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    use std::os::windows::process::CommandExt;
    let src = dir.join("black.mp4");
    let status = std::process::Command::new(&ffmpeg)
        .args(["-y", "-hide_banner", "-loglevel", "error", "-f", "lavfi", "-i", "color=c=black:s=200x200:r=15:d=1", "-pix_fmt", "yuv420p"])
        .arg(&src)
        .creation_flags(CREATE_NO_WINDOW)
        .status()
        .unwrap();
    assert!(status.success());
    let baseline = |text: &str| {
        let dest = dir.join(format!("{text}.mp4"));
        run_overlay_export(&ffmpeg, &src, &dest, test_graph_source(1000, 200, 200, false), test_edit_op(serde_json::json!({"type":"text","startMs":0,"endMs":1000,"x":20,"y":40,"text":text,"font":"segoeui","fontPx":100,"color":"#ffffff","back":"none"})));
        let out = std::process::Command::new(&ffmpeg)
            .args(["-hide_banner", "-loglevel", "error", "-nostdin", "-i"])
            .arg(&dest)
            .args(["-frames:v", "1", "-f", "rawvideo", "-pix_fmt", "gray", "-"])
            .creation_flags(CREATE_NO_WINDOW)
            .output()
            .unwrap();
        out.stdout.as_chunks::<200>().0.iter().rposition(|row| row.iter().any(|&p| p > 128)).expect("the caption is drawn")
    };
    let (small, tall) = (baseline("x"), baseline("H"));
    let _ = fs::remove_dir_all(&dir);
    assert!(small.abs_diff(tall) <= 1, "x ends on row {small}, H on row {tall}");
}
