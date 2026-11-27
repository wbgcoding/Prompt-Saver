use super::*;

// Real hardware, not run by a plain `cargo test --lib` (needs a live
// display + default playback device): `cargo test --lib -- --ignored
// rec_audio_real_recording_produces_a_video_and_an_audio_track`. Proves
// the whole path end to end: WASAPI capture, the feeder's audio tick,
// send_audio_buffer (without needing a Media Foundation reader); an MP4
// with N tracks has exactly N "trak" box markers, so one video + one
// system-audio track means exactly two.
#[test]
#[cfg(windows)]
#[ignore]
fn rec_audio_real_recording_produces_a_video_and_an_audio_track() {
    let dir = std::env::temp_dir().join(format!("ps-audio-probe-{}", std::process::id()));
    let out = recording::new_output_path(&dir).expect("output path");
    let audio = recording::AudioConfig {
        system: true, mic: false, mic_device_id: String::new(), kbps: 192,
    };
    let session = recording::start(
        recording::RecTarget::Monitor(0), out, audio, "all",
        recording::RecStartOptions {
            show_cursor: true, video_kbps: 12000, video_fps: 30, canvas_ceiling: (8192, 4320),
            disk_warn_mb: 500.0, max_min: 0.0, max_mb: 0.0,
        },
    )
    .expect("start");
    std::thread::sleep(std::time::Duration::from_secs(4));
    let (path, _dropped, _encode_error, _mic_wav, _canvas_note, _crop_rect, _canvas_size, _resize_crop_at_ms) = recording::stop(session);
    let bytes = std::fs::read(&path).expect("read output file");
    assert!(bytes.len() > 10_000, "output suspiciously small: {} bytes", bytes.len());
    let track_count = bytes.windows(4).filter(|w| *w == b"trak").count();
    let durations = mp4_track_durations_secs(&bytes);
    let handlers = mp4_track_handler_types(&bytes);
    println!("track durations (s): {durations:?} handlers: {handlers:?}");
    let _ = std::fs::remove_file(&path);
    assert_eq!(track_count, 2, "expected 1 video + 1 audio track box, found {track_count}");
    assert_eq!(durations.len(), 2, "expected a declared duration for each track");
}

// Same proof, mic-only: `cargo test --lib -- --ignored rec_audio_real_recording_mic_only`.
#[test]
#[cfg(windows)]
#[ignore]
fn rec_audio_real_recording_mic_only() {
    let dir = std::env::temp_dir().join(format!("ps-audio-probe-mic-{}", std::process::id()));
    let out = recording::new_output_path(&dir).expect("output path");
    let audio = recording::AudioConfig {
        system: false, mic: true, mic_device_id: String::new(), kbps: 192,
    };
    let session = recording::start(
        recording::RecTarget::Monitor(0), out, audio, "all",
        recording::RecStartOptions {
            show_cursor: true, video_kbps: 12000, video_fps: 30, canvas_ceiling: (8192, 4320),
            disk_warn_mb: 500.0, max_min: 0.0, max_mb: 0.0,
        },
    )
    .expect("start");
    std::thread::sleep(std::time::Duration::from_secs(4));
    let (path, _dropped, _encode_error, _mic_wav, _canvas_note, _crop_rect, _canvas_size, _resize_crop_at_ms) = recording::stop(session);
    let bytes = std::fs::read(&path).expect("read output file");
    assert!(bytes.len() > 10_000, "output suspiciously small: {} bytes", bytes.len());
    let track_count = bytes.windows(4).filter(|w| *w == b"trak").count();
    let _ = std::fs::remove_file(&path);
    assert_eq!(track_count, 2, "expected 1 video + 1 audio track box, found {track_count}");
}

// Both sources mixed into the one audio track: `cargo test --lib --
// --ignored rec_audio_real_recording_both_sources`.
#[test]
#[cfg(windows)]
#[ignore]
fn rec_audio_real_recording_both_sources() {
    let dir = std::env::temp_dir().join(format!("ps-audio-probe-both-{}", std::process::id()));
    let out = recording::new_output_path(&dir).expect("output path");
    let audio = recording::AudioConfig {
        system: true, mic: true, mic_device_id: String::new(), kbps: 192,
    };
    let session = recording::start(
        recording::RecTarget::Monitor(0), out, audio, "all",
        recording::RecStartOptions {
            show_cursor: true, video_kbps: 12000, video_fps: 30, canvas_ceiling: (8192, 4320),
            disk_warn_mb: 500.0, max_min: 0.0, max_mb: 0.0,
        },
    )
    .expect("start");
    std::thread::sleep(std::time::Duration::from_secs(4));
    let (path, _dropped, _encode_error, _mic_wav, _canvas_note, _crop_rect, _canvas_size, _resize_crop_at_ms) = recording::stop(session);
    let bytes = std::fs::read(&path).expect("read output file");
    assert!(bytes.len() > 10_000, "output suspiciously small: {} bytes", bytes.len());
    let track_count = bytes.windows(4).filter(|w| *w == b"trak").count();
    let _ = std::fs::remove_file(&path);
    assert_eq!(track_count, 2, "expected 1 video + 1 mixed-audio track box, found {track_count}");
}

// The acceptance number this was written against: "drift under
// 50ms over 10 minutes, clocked from WASAPI timestamps... measure it
// over a real 10-minute recording, do not assume it." Runs for a real
// ~10 real minutes: not part of any normal or CI run.
// `cargo test --lib -- --ignored --exact tests::rec_audio_real_10min_drift --nocapture`.
#[test]
#[cfg(windows)]
#[ignore]
fn rec_audio_real_10min_drift() {
    let dir = std::env::temp_dir().join(format!("ps-audio-drift-{}", std::process::id()));
    let out = recording::new_output_path(&dir).expect("output path");
    let audio = recording::AudioConfig {
        system: true, mic: false, mic_device_id: String::new(), kbps: 192,
    };
    let wall_start = std::time::Instant::now();
    let session = recording::start(
        recording::RecTarget::Monitor(0), out, audio, "all",
        recording::RecStartOptions {
            show_cursor: true, video_kbps: 12000, video_fps: 30, canvas_ceiling: (8192, 4320),
            disk_warn_mb: 500.0, max_min: 0.0, max_mb: 0.0,
        },
    )
    .expect("start");
    std::thread::sleep(std::time::Duration::from_secs(600));
    let (path, _dropped, _encode_error, _mic_wav, _canvas_note, _crop_rect, _canvas_size, _resize_crop_at_ms) = recording::stop(session);
    let wall_elapsed = wall_start.elapsed().as_secs_f64();
    let bytes = std::fs::read(&path).expect("read output file");
    let durations = mp4_track_durations_secs(&bytes);
    let _ = std::fs::remove_file(&path);
    assert_eq!(durations.len(), 2, "expected a video and an audio track, got {durations:?}");
    let (video_s, audio_s) = (durations[0], durations[1]);
    let av_drift_ms = ((video_s - audio_s).abs() * 1000.0).round();
    let audio_vs_wall_ms = ((audio_s - wall_elapsed).abs() * 1000.0).round();
    println!(
        "10-minute drift: wall={wall_elapsed:.3}s video={video_s:.3}s audio={audio_s:.3}s \
             video-vs-audio={av_drift_ms}ms audio-vs-wall={audio_vs_wall_ms}ms"
    );
    assert!(av_drift_ms < 50.0, "video/audio drift {av_drift_ms}ms exceeds the 50ms/10min budget");
}

// Pure naming/numbering check, no capture hardware needed: runs on
// every plain `cargo test --lib`.
#[test]
#[cfg(windows)]
fn continuation_output_path_keeps_the_stem_and_numbers_from_two() {
    let base = std::path::Path::new(r"C:\recordings\rec-2026-09-11_120000.mp4");
    assert_eq!(
        recording::continuation_output_path(base, 2),
        std::path::PathBuf::from(r"C:\recordings\rec-2026-09-11_120000_part2.mp4")
    );
    assert_eq!(
        recording::continuation_output_path(base, 5),
        std::path::PathBuf::from(r"C:\recordings\rec-2026-09-11_120000_part5.mp4")
    );
    // A continuation of a continuation still derives from the ORIGINAL
    // stem, never from an already-numbered one: callers are expected to
    // always pass the first part's own path in, matching how
    // finish_and_continue_recording resolves its own base_path.
    assert_eq!(
        recording::continuation_output_path(base, 3).file_stem().unwrap(),
        "rec-2026-09-11_120000_part3"
    );
}

// Two files come out of a "finish and continue" style sequence, both
// playable, correctly numbered, and started from the exact same settings
// values (the same variables handed to `start` twice: the actual
// command instead reads them off the finishing session itself, but the
// effect this proves, identical settings on both calls, is the same).
// Needs a real display: `cargo test --lib -- --ignored
// rec_continue_two_parts_are_both_playable_with_matching_settings`.
#[test]
#[cfg(windows)]
#[ignore]
fn rec_continue_two_parts_are_both_playable_with_matching_settings() {
    let dir = std::env::temp_dir().join(format!("ps-continue-probe-{}", std::process::id()));
    let part1_path = recording::new_output_path(&dir).expect("output path");
    let audio = recording::AudioConfig { system: false, mic: false, mic_device_id: String::new(), kbps: 192 };
    let target = recording::RecTarget::Monitor(0);
    let (show_cursor, video_kbps, video_fps, canvas_mode, canvas_ceiling, disk_warn_mb, max_min, max_mb) =
        (true, 12000u32, 30u32, "all", (8192u32, 4320u32), 500.0f64, 0.0f64, 0.0f64);

    let session1 = recording::start(
        target, part1_path.clone(), audio.clone(), canvas_mode,
        recording::RecStartOptions { show_cursor, video_kbps, video_fps, canvas_ceiling, disk_warn_mb, max_min, max_mb },
    )
    .expect("start part 1");
    // The session retains exactly what it was built with: this is what
    // finish_and_continue_recording reads back to reopen the next part,
    // instead of re-reading settings that may have changed since.
    assert_eq!(session1.video_kbps, video_kbps);
    assert_eq!(session1.video_fps, video_fps);
    assert_eq!(session1.canvas_mode, canvas_mode);
    assert_eq!(session1.canvas_ceiling, canvas_ceiling);
    assert_eq!(session1.disk_warn_mb, disk_warn_mb);
    assert_eq!(session1.audio_config.system, audio.system);
    assert_eq!(session1.audio_config.mic, audio.mic);
    assert_eq!(session1.show_cursor, show_cursor);
    std::thread::sleep(std::time::Duration::from_secs(2));
    let (stopped1_path, _d1, _e1, _m1, _c1, _r1, _s1, _rc1) = recording::stop(session1);
    assert_eq!(stopped1_path, part1_path);

    let part2_path = recording::continuation_output_path(&part1_path, 2);
    let session2 = recording::start(
        target, part2_path.clone(), audio, canvas_mode,
        recording::RecStartOptions { show_cursor, video_kbps, video_fps, canvas_ceiling, disk_warn_mb, max_min, max_mb },
    )
    .expect("start part 2 with the SAME settings as part 1");
    std::thread::sleep(std::time::Duration::from_secs(2));
    let (stopped2_path, _d2, _e2, _m2, _c2, _r2, _s2, _rc2) = recording::stop(session2);
    assert_eq!(stopped2_path, part2_path);

    assert_ne!(part1_path, part2_path, "the two parts must not collide on the same file");
    assert_eq!(
        part2_path.file_stem().unwrap(),
        format!("{}_part2", part1_path.file_stem().unwrap().to_str().unwrap()).as_str()
    );

    for p in [&part1_path, &part2_path] {
        let bytes = std::fs::read(p).unwrap_or_else(|e| panic!("read {p:?}: {e}"));
        assert!(bytes.len() > 5_000, "{p:?} suspiciously small: {} bytes", bytes.len());
        assert!(mp4_has_moov(p), "{p:?} has no closed moov atom, not playable");
    }
    let _ = std::fs::remove_file(&part1_path);
    let _ = std::fs::remove_file(&part2_path);
}
