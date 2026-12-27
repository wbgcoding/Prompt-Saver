use super::*;
use crate::video_graph::EditOp;
use super::video_common::*;

#[test]
fn real_ffmpeg_the_probe_quarter_turns_match_what_autorotate_does_to_a_movie_source() {
    let Some(ffmpeg) = test_ffmpeg() else { return };
    let dir = std::env::temp_dir().join(format!("ps-rot-sign-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    // testsrc is asymmetric, so a wrong turn direction cannot hide behind a symmetric picture.
    let base = make_test_mp4(&ffmpeg, &dir, "base.mp4", 1, "96x64");
    for degrees in [90, -90, 180] {
        let rotated = dir.join(format!("rot{degrees}.mp4"));
        remux_with_display_rotation(&ffmpeg, &base, &rotated, degrees);
        let probe = probe_recording_blocking(&ffmpeg, &rotated).expect("probe");
        let ff = ff_path_for_test(&rotated);
        // Reference: ffmpeg's own autorotate of a plain `-i` input.
        let reference = raw_frame_of_graph(&ffmpeg, &rotated, "[1:v]null,format=rgb24[o]");
        let turned = raw_frame_of_graph(
            &ffmpeg,
            &rotated,
            &format!("movie='{ff}',{},format=rgb24[o]", rotation_filter_for_test(probe.rotation_quarters)),
        );
        assert_eq!(turned, reference, "rotation {degrees} (quarters {}) must reproduce autorotate", probe.rotation_quarters);
        // A movie= source alone is NOT autorotated: that is the bug the filter fixes.
        if degrees != 180 {
            let raw = raw_frame_of_graph(&ffmpeg, &rotated, &format!("movie='{ff}',format=rgb24[o]"));
            assert_ne!(raw, reference, "rotation {degrees}: an unrotated movie= must differ from autorotate");
        }
    }
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn export_video_real_ffmpeg_a_rotated_inserted_clip_comes_out_portrait() {
    let Some(ffmpeg) = test_ffmpeg() else { return };
    use std::os::windows::process::CommandExt;
    let dir = std::env::temp_dir().join(format!("ps-rot-clip-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let main = make_test_mp4(&ffmpeg, &dir, "main.mp4", 2, "32x64");
    // A pure green landscape clip stored sideways: displayed it is 32x64 and fills the portrait
    // frame; unrotated it is a 64x32 band with black bars above and below.
    let flat = dir.join("flat.mp4");
    let status = std::process::Command::new(&ffmpeg)
        .args(["-y", "-hide_banner", "-loglevel", "error", "-f", "lavfi", "-i", "color=c=green:s=64x32:d=1:r=15", "-c:v", "libx264", "-pix_fmt", "yuv420p"])
        .arg(&flat)
        .creation_flags(CREATE_NO_WINDOW)
        .status()
        .expect("could not build the green clip");
    assert!(status.success());
    let extra = dir.join("extra.mp4");
    remux_with_display_rotation(&ffmpeg, &flat, &extra, 90);
    let probe = probe_recording_blocking(&ffmpeg, &extra).expect("probe");
    assert_eq!((probe.width, probe.height, probe.rotation_quarters), (32, 64, 1));
    let is_green = |p: [u8; 3]| p[0] < 30 && p[1] > 90 && p[2] < 30;
    for (quarters, expect_filled) in [(probe.rotation_quarters, true), (0, false)] {
        let dest = dir.join(format!("out-{expect_filled}.mp4"));
        run_overlay_export(&ffmpeg, &main, &dest, test_graph_source(2000, 32, 64, false),
            test_edit_op(serde_json::json!({"type":"clip","path":extra,"position":"end","durationMs":1000,"rotQuarters":quarters})));
        let out = probe_recording_blocking(&ffmpeg, &dest).expect("probe of the export");
        assert_eq!((out.width, out.height), (32, 64));
        // Second 2.5 is inside the inserted clip; y=2 is the top edge of the portrait frame.
        let top = sample_pixel_rgb24_at(&ffmpeg, &dest, 2.5, 15, 2);
        assert_eq!(is_green(top), expect_filled, "rotation {quarters}: top edge sampled {top:?}");
    }
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn export_video_real_ffmpeg_cancel_leaves_no_destination_file() {
    let _gen = EXPORT_GEN_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let Some(ffmpeg) = test_ffmpeg() else { return };
    let dir = std::env::temp_dir().join(format!("ps-exporttest-cancel-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let src = make_test_mp4(&ffmpeg, &dir, "src.mp4", 8, "960x720");
    let dest = dir.join("out.mp4");
    let req = ExportRequest {
        draft: None,
        src_path: src.to_string_lossy().to_string(),
        dest_path: dest.to_string_lossy().to_string(),
        ops: Vec::new(),
        source: test_graph_source(8000, 960, 720, false),
        lossless_copy: false,
        copy_audio: CopyAudio::All,
        lossless_quality: false,
        format: "mp4".to_string(),
        video_kbps: Some(4000),
        trim_start_ms: None,
        trim_end_ms: None,
        total_ms: 60_000,
        run: String::new(),
        after: Default::default(),
    };
    let my_gen = VIDEO_EXPORT_GEN.fetch_add(1, Ordering::SeqCst) + 1;
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(150));
        video_export_cancelled().lock().unwrap_or_else(|e| e.into_inner()).insert(my_gen);
    });
    let result = run_editor_export(&ffmpeg, &src, &dest, &req, my_gen, |_| {});
    assert_eq!(result, Err("cancelled".to_string()));
    assert!(!dest.exists(), "a cancelled export must leave no destination file");
    video_export_cancelled().lock().unwrap_or_else(|e| e.into_inner()).remove(&my_gen);
    let _ = fs::remove_dir_all(&dir);
}

// A second export's generation must survive a first export's later
// cancellation: the whole point of scoping cancellation to a set of
// generation numbers instead of a single shared slot. Also proves two
// generations can be cancelled independently of each other, which a
// batch export (several generations running at once) relies on.
#[test]
fn export_video_cancelling_an_earlier_generation_does_not_cancel_a_later_one() {
    let _gen = EXPORT_GEN_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let gen_a = VIDEO_EXPORT_GEN.fetch_add(1, Ordering::SeqCst) + 1;
    let gen_b = VIDEO_EXPORT_GEN.fetch_add(1, Ordering::SeqCst) + 1;
    video_export_cancelled().lock().unwrap_or_else(|e| e.into_inner()).insert(gen_a);
    assert!(gen_a != gen_b);
    let is_cancelled_b = || video_export_cancelled().lock().unwrap_or_else(|e| e.into_inner()).contains(&gen_b);
    assert!(!is_cancelled_b(), "an older generation's cancellation must not affect a newer one");
    video_export_cancelled().lock().unwrap_or_else(|e| e.into_inner()).remove(&gen_a);
}

// The editor's Cancel must hit the editor's own export even when a batch
// export has reserved later generations since.
#[test]
fn editor_cancel_targets_the_editor_generation_not_a_later_batch_one() {
    let _gen = EXPORT_GEN_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let editor_gen = AtomicU64::new(0);
    let pending = AtomicBool::new(false);
    cancel_editor_export_in(&editor_gen, &pending);
    let gen_a = VIDEO_EXPORT_GEN.fetch_add(1, Ordering::SeqCst) + 1;
    editor_gen.store(gen_a, Ordering::SeqCst);
    let gen_b = VIDEO_EXPORT_GEN.fetch_add(1, Ordering::SeqCst) + 1;
    assert!(!video_export_cancelled().lock().unwrap_or_else(|e| e.into_inner()).contains(&gen_a));
    cancel_editor_export_in(&editor_gen, &pending);
    let set = video_export_cancelled().lock().unwrap_or_else(|e| e.into_inner());
    assert!(set.contains(&gen_a), "the editor's own export must be cancelled");
    assert!(!set.contains(&gen_b), "a batch job must not be cancelled by the editor");
    assert!(!set.contains(&0), "no export in flight leaves nothing behind");
    drop(set);
    video_export_cancelled().lock().unwrap_or_else(|e| e.into_inner()).remove(&gen_a);
}

// A Stop that lands while the editor's export is still validating (no generation registered
// yet) used to find nothing and vanish, so the export ran to the end. It is now kept as pending
// and the export, right after registering its generation, ends as cancelled.
#[test]
fn a_stop_before_the_export_registers_its_generation_cancels_it_on_registering() {
    let _gen = EXPORT_GEN_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let editor_gen = AtomicU64::new(0);
    let pending = AtomicBool::new(false);
    cancel_editor_export_in(&editor_gen, &pending);
    let my_gen = VIDEO_EXPORT_GEN.fetch_add(1, Ordering::SeqCst) + 1;
    let is_cancelled = || video_export_cancelled().lock().unwrap_or_else(|e| e.into_inner()).contains(&my_gen);
    assert!(!is_cancelled(), "nothing was running, so nothing is cancelled yet");
    register_editor_export_in(&editor_gen, &pending, my_gen);
    assert!(is_cancelled(), "the export that registers after a Stop must report as cancelled");
    assert!(!pending.load(Ordering::SeqCst), "the pending Stop is consumed by that export");
    video_export_cancelled().lock().unwrap_or_else(|e| e.into_inner()).remove(&my_gen);
}

// The same Stop reaches the real cancel check of a running export: with the pending Stop
// consumed, export_video_blocking returns "cancelled" and leaves no file.
#[test]
fn export_video_real_ffmpeg_a_stop_pending_at_registration_ends_the_export_cancelled() {
    let _gen = EXPORT_GEN_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let Some(ffmpeg) = test_ffmpeg() else { return };
    let dir = std::env::temp_dir().join(format!("ps-exporttest-pendingstop-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let src = make_test_mp4(&ffmpeg, &dir, "src.mp4", 8, "960x720");
    let dest = dir.join("out.mp4");
    let req = ExportRequest {
        draft: None,
        src_path: src.to_string_lossy().to_string(),
        dest_path: dest.to_string_lossy().to_string(),
        ops: Vec::new(),
        source: test_graph_source(8000, 960, 720, false),
        lossless_copy: false,
        copy_audio: CopyAudio::All,
        lossless_quality: false,
        format: "mp4".to_string(),
        video_kbps: Some(4000),
        trim_start_ms: None,
        trim_end_ms: None,
        total_ms: 60_000,
        run: String::new(),
        after: Default::default(),
    };
    let editor_gen = AtomicU64::new(0);
    let pending = AtomicBool::new(false);
    cancel_editor_export_in(&editor_gen, &pending);
    let my_gen = VIDEO_EXPORT_GEN.fetch_add(1, Ordering::SeqCst) + 1;
    register_editor_export_in(&editor_gen, &pending, my_gen);
    let result = run_editor_export(&ffmpeg, &src, &dest, &req, my_gen, |_| {});
    assert_eq!(result, Err("cancelled".to_string()));
    assert!(!dest.exists(), "a cancelled export must leave no destination file");
    video_export_cancelled().lock().unwrap_or_else(|e| e.into_inner()).remove(&my_gen);
    let _ = fs::remove_dir_all(&dir);
}

// A Stop that found no export and was followed by none (the editor closed the dialog, say) must
// not cancel the next export: the editor clears it first through clear_export_cancel.
#[test]
fn a_pending_stop_with_no_export_following_is_cleared_before_the_next_start() {
    let _gen = EXPORT_GEN_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let editor_gen = AtomicU64::new(0);
    let pending = AtomicBool::new(false);
    cancel_editor_export_in(&editor_gen, &pending);
    assert!(pending.load(Ordering::SeqCst), "a Stop with nothing registered is kept");
    clear_editor_cancel_in(&pending);
    let my_gen = VIDEO_EXPORT_GEN.fetch_add(1, Ordering::SeqCst) + 1;
    register_editor_export_in(&editor_gen, &pending, my_gen);
    assert!(
        !video_export_cancelled().lock().unwrap_or_else(|e| e.into_inner()).contains(&my_gen),
        "a cleared Stop must not cancel the next export"
    );
    video_export_cancelled().lock().unwrap_or_else(|e| e.into_inner()).remove(&my_gen);
}

// A Stop that hits a running export cancels it directly and leaves no pending mark that would
// cancel a later export.
#[test]
fn a_stop_during_a_running_export_leaves_no_pending_mark() {
    let _gen = EXPORT_GEN_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let editor_gen = AtomicU64::new(0);
    let pending = AtomicBool::new(false);
    let my_gen = VIDEO_EXPORT_GEN.fetch_add(1, Ordering::SeqCst) + 1;
    register_editor_export_in(&editor_gen, &pending, my_gen);
    cancel_editor_export_in(&editor_gen, &pending);
    assert!(video_export_cancelled().lock().unwrap_or_else(|e| e.into_inner()).contains(&my_gen));
    assert!(!pending.load(Ordering::SeqCst));
    video_export_cancelled().lock().unwrap_or_else(|e| e.into_inner()).remove(&my_gen);
}

// cancel_all_bg_ops used to call plain cancel_export(), which only ever
// cancels the single latest generation: correct for the single-editor
// button, wrong for a batch with several generations running at once
// (a window above one). Proves the fix: two concurrently "running" export
// rows must BOTH end up cancelled.
#[test]
fn cancel_all_exports_cancels_every_running_generation_not_just_the_latest() {
    let _gen = EXPORT_GEN_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let _guard = BG_OPS_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let gen_a = VIDEO_EXPORT_GEN.fetch_add(1, Ordering::SeqCst) + 1;
    let gen_b = VIDEO_EXPORT_GEN.fetch_add(1, Ordering::SeqCst) + 1;
    let id_a = format!("export-{gen_a}");
    let id_b = format!("export-{gen_b}");
    record_bg_op(&id_a, "export", "running", Some(10), None, 10.0);
    record_bg_op(&id_b, "export", "running", Some(20), None, 10.0);

    cancel_all_exports();

    let cancelled = video_export_cancelled().lock().unwrap_or_else(|e| e.into_inner());
    assert!(cancelled.contains(&gen_a), "the older of two concurrent generations must be cancelled too");
    assert!(cancelled.contains(&gen_b), "the newer generation must be cancelled");
    drop(cancelled);

    video_export_cancelled().lock().unwrap_or_else(|e| e.into_inner()).remove(&gen_a);
    video_export_cancelled().lock().unwrap_or_else(|e| e.into_inner()).remove(&gen_b);
    let mut ops = bg_ops().lock().unwrap_or_else(|e| e.into_inner());
    ops.remove(&id_a);
    ops.remove(&id_b);
}

#[test]
fn cancel_all_exports_stops_a_batch_from_queuing_its_next_item() {
    let _gen = EXPORT_GEN_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let _guard = BG_OPS_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    // The mark cancel_all_exports leaves is the newest generation; reserve one so that is ours.
    let mine = VIDEO_EXPORT_GEN.fetch_add(1, Ordering::SeqCst) + 1;
    let before = EXPORTS_CANCEL_EPOCH.load(Ordering::SeqCst);
    cancel_all_exports();
    assert_ne!(EXPORTS_CANCEL_EPOCH.load(Ordering::SeqCst), before, "a cancel-all moves the epoch");
    let src = video_editor_source();
    let body = &src[src.find("pub(crate) async fn export_recordings_batch").unwrap()..];
    let body = &body[..body.find("\n}\n").unwrap()];
    let check = body.find("EXPORTS_CANCEL_EPOCH.load(Ordering::SeqCst) != cancel_epoch").unwrap();
    let reserve = body.find("VIDEO_EXPORT_GEN.fetch_add").unwrap();
    assert!(check < reserve, "the epoch is checked before a generation is reserved");
    video_export_cancelled().lock().unwrap_or_else(|e| e.into_inner()).remove(&mine);
}

// Three recordings selected for a batch export, run one by one through
// run_batch_job_blocking exactly as export_recordings_batch itself does
// per item: all three destination files must exist.
#[test]
fn batch_export_runs_every_job_and_produces_every_file() {
    let _gen = EXPORT_GEN_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let Some(ffmpeg) = test_ffmpeg() else { return };
    let dir = std::env::temp_dir().join(format!("ps-batchtest-ok-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let srcs = [
        make_test_mp4(&ffmpeg, &dir, "src-a.mp4", 1, "64x48"),
        make_test_mp4(&ffmpeg, &dir, "src-b.mp4", 1, "64x48"),
        make_test_mp4(&ffmpeg, &dir, "src-c.mp4", 1, "64x48"),
    ];
    let mut ok = 0usize;
    for (i, src) in srcs.iter().enumerate() {
        let dest = dir.join(format!("out-{i}.mp4"));
        let my_gen = VIDEO_EXPORT_GEN.fetch_add(1, Ordering::SeqCst) + 1;
        let result = run_batch_job_blocking(
            &ffmpeg,
            &src.to_string_lossy(),
            &dest.to_string_lossy(),
            1000,
            "mp4",
            false,
            Some(2000),
            my_gen,
            |_| {},
        );
        match result {
            Ok(_) => {
                ok += 1;
                assert!(dest.exists(), "job {i} must produce its destination file");
            }
            Err(e) => panic!("job {i} unexpectedly failed: {e}"),
        }
    }
    assert_eq!(ok, 3);
    let _ = fs::remove_dir_all(&dir);
}

// One deliberately broken source must not stop the batch: the other
// two jobs still run and produce their files, and the batch's own
// ok/failed count reflects exactly the one failure.
#[test]
fn batch_export_one_broken_source_does_not_stop_the_others() {
    let _gen = EXPORT_GEN_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let Some(ffmpeg) = test_ffmpeg() else { return };
    let dir = std::env::temp_dir().join(format!("ps-batchtest-broken-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let broken = dir.join("broken.mp4");
    fs::write(&broken, b"not a real video file").unwrap();
    let srcs = [make_test_mp4(&ffmpeg, &dir, "src-a.mp4", 1, "64x48"), broken, make_test_mp4(&ffmpeg, &dir, "src-c.mp4", 1, "64x48")];
    let mut ok = 0usize;
    let mut failed = 0usize;
    for (i, src) in srcs.iter().enumerate() {
        let dest = dir.join(format!("out-{i}.mp4"));
        let my_gen = VIDEO_EXPORT_GEN.fetch_add(1, Ordering::SeqCst) + 1;
        let result = run_batch_job_blocking(&ffmpeg, &src.to_string_lossy(), &dest.to_string_lossy(), 1000, "mp4", false, Some(2000), my_gen, |_| {});
        match result {
            Ok(_) => {
                ok += 1;
                assert!(dest.exists(), "job {i} must produce its destination file");
            }
            Err(_) => failed += 1,
        }
    }
    assert_eq!(ok, 2, "the two valid recordings must still both succeed");
    assert_eq!(failed, 1, "only the broken recording must be counted as failed");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn copy_plan_picks_the_audio_handling_for_a_trim_only_export() {
    assert_eq!(copy_plan(&copy_request(CopyAudio::All, vec![], true)), CopyPlan::Plain);
    assert_eq!(copy_plan(&copy_request(CopyAudio::First, vec![], true)), CopyPlan::FirstAudio);
    assert_eq!(copy_plan(&copy_request(CopyAudio::Mix, vec![], true)), CopyPlan::VideoCopyMix);
    assert_eq!(copy_plan(&copy_request(CopyAudio::All, vec![EditOp::Scale { w: 32, h: 24 }], true)), CopyPlan::Reencode);
    assert_eq!(copy_plan(&copy_request(CopyAudio::All, vec![], false)), CopyPlan::Reencode);
}

#[test]
fn copy_audio_arrives_from_the_frontend_by_name_and_defaults_to_all() {
    let base = r#"{"src_path":"a","dest_path":"b","lossless_copy":true,"lossless_quality":false,"format":"mp4","video_kbps":null,"trim_start_ms":null,"trim_end_ms":null,"total_ms":1"#;
    let parse = |extra: &str| serde_json::from_str::<ExportRequest>(&format!("{base}{extra}}}")).unwrap().copy_audio;
    assert_eq!(parse(""), CopyAudio::All);
    assert_eq!(parse(r#","copy_audio":"first""#), CopyAudio::First);
    assert_eq!(parse(r#","copy_audio":"mix""#), CopyAudio::Mix);
}

#[test]
fn export_video_real_ffmpeg_copy_with_a_mic_track_leaves_one_audible_stream() {
    let _gen = EXPORT_GEN_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let Some(ffmpeg) = test_ffmpeg() else { return };
    let dir = std::env::temp_dir().join(format!("ps-exporttest-micmix-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let src = make_test_mp4_with_audio(&ffmpeg, &dir, "src.mp4", 3, "64x48");
    let sidecar = make_test_wav(&dir, "src.mic.wav", 3);
    mux_mic_track_blocking(&ffmpeg, &src, &sidecar, 128).expect("mux should succeed");
    assert!(probe_recording_blocking(&ffmpeg, &src).unwrap().has_mic_track);
    for (name, copy_audio, expect_mic_track) in [
        ("mix.mp4", CopyAudio::Mix, false),
        ("first.mp4", CopyAudio::First, false),
        ("all.mp4", CopyAudio::All, true),
    ] {
        let dest = dir.join(name);
        let mut req = copy_request(copy_audio, vec![], true);
        req.src_path = src.to_string_lossy().to_string();
        req.dest_path = dest.to_string_lossy().to_string();
        let my_gen = VIDEO_EXPORT_GEN.fetch_add(1, Ordering::SeqCst) + 1;
        run_editor_export(&ffmpeg, &src, &dest, &req, my_gen, |_| {}).unwrap_or_else(|e| panic!("{name}: {e}"));
        let probe = probe_recording_blocking(&ffmpeg, &dest).unwrap();
        assert!(probe.has_audio, "{name} must keep sound");
        assert_eq!(probe.has_mic_track, expect_mic_track, "{name}: audio stream count");
        assert!(probe.duration_ms <= 1600, "{name} was {}ms", probe.duration_ms);
    }
    let _ = fs::remove_dir_all(&dir);
}

// A GIF runs in two passes: the palette picture of the first and the staged files of both must go
// when a cancel arrives in either one. The folder name holds a % pattern, which the palette input
// must take literally.
#[test]
fn export_video_real_ffmpeg_gif_cancel_in_either_pass_leaves_no_files() {
    let _gen = EXPORT_GEN_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let Some(ffmpeg) = test_ffmpeg() else { return };
    let dir = std::env::temp_dir().join(format!("ps-exporttest-gifcancel %03d {}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let src = make_test_mp4(&ffmpeg, &dir, "src.mp4", 6, "960x720");
    let dest = dir.join("out.gif");
    let req = ExportRequest {
        draft: None,
        src_path: src.to_string_lossy().to_string(),
        dest_path: dest.to_string_lossy().to_string(),
        ops: Vec::new(),
        source: test_graph_source(6000, 960, 720, false),
        lossless_copy: false,
        copy_audio: CopyAudio::All,
        lossless_quality: false,
        format: "gif".to_string(),
        video_kbps: None,
        trim_start_ms: None,
        trim_end_ms: None,
        total_ms: 6000,
        run: String::new(),
        after: Default::default(),
    };
    let names = || -> Vec<String> {
        let mut names: Vec<_> = fs::read_dir(&dir).unwrap().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect();
        names.sort();
        names
    };
    let second_pass = || names().iter().any(|n| n.starts_with(".export-") && n.ends_with(".gif"));
    for cancel_second in [false, true] {
        let my_gen = VIDEO_EXPORT_GEN.fetch_add(1, Ordering::SeqCst) + 1;
        let mut cancelled_in_second = None;
        let result = run_editor_export(&ffmpeg, &src, &dest, &req, my_gen, |_| {
            let second = second_pass();
            if cancelled_in_second.is_none() && second == cancel_second {
                cancelled_in_second = Some(second);
                video_export_cancelled().lock().unwrap_or_else(|e| e.into_inner()).insert(my_gen);
            }
        });
        video_export_cancelled().lock().unwrap_or_else(|e| e.into_inner()).remove(&my_gen);
        assert_eq!(cancelled_in_second, Some(cancel_second), "the pass to cancel never reported progress");
        assert_eq!(result, Err("cancelled".to_string()), "second pass: {cancel_second}");
        assert_eq!(names(), ["src.mp4"], "second pass: {cancel_second}");
    }
    let mut seen = Vec::new();
    let my_gen = VIDEO_EXPORT_GEN.fetch_add(1, Ordering::SeqCst) + 1;
    run_editor_export(&ffmpeg, &src, &dest, &req, my_gen, |ms| seen.push(ms)).expect("gif export");
    assert_eq!(names(), ["out.gif", "src.mp4"]);
    assert!(seen.windows(2).all(|w| w[0] <= w[1]), "the bar never moves back: {seen:?}");
    assert!(seen.iter().any(|&ms| (2500..=3500).contains(&ms)), "the first pass fills the first half: {seen:?}");
    assert!(seen.last().is_some_and(|&ms| (5500..=6100).contains(&ms)), "{seen:?}");
    assert!((ffmpeg_stream_duration_secs(&ffmpeg, &dest, "0:v") - 6.0).abs() < 0.2);
    let _ = fs::remove_dir_all(&dir);
}
