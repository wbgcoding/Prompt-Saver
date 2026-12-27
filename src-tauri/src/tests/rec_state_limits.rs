use super::*;

// ---- Recording: state machine + clock + filename, no hardware needed ----

#[test]
fn rec_phase_allows_the_documented_transitions_only() {
    assert!(rec_can_start(RecPhase::Idle));
    assert!(!rec_can_start(RecPhase::Recording));
    assert!(!rec_can_start(RecPhase::Paused));

    assert!(rec_can_pause(RecPhase::Recording));
    assert!(!rec_can_pause(RecPhase::Idle));
    assert!(!rec_can_pause(RecPhase::Paused));

    assert!(rec_can_resume(RecPhase::Paused));
    assert!(!rec_can_resume(RecPhase::Recording));
    assert!(!rec_can_resume(RecPhase::Idle));

    assert!(rec_can_finish(RecPhase::Recording));
    assert!(rec_can_finish(RecPhase::Paused));
    assert!(!rec_can_finish(RecPhase::Idle));
}

#[test]
fn rec_clock_freezes_during_a_pause_and_resumes_from_where_it_left_off() {
    assert_eq!(rec_clock_ticks(0, Some(50_000)), 50_000);
    // paused: no active segment, only the frozen accumulated value counts.
    assert_eq!(rec_clock_ticks(50_000, None), 50_000);
    // resumed: accumulated carries over, the fresh segment adds on top.
    assert_eq!(rec_clock_ticks(50_000, Some(10_000)), 60_000);
}

#[test]
fn record_clock_pause_freezes_wall_time_progress() {
    let clock = RecordClock::new();
    std::thread::sleep(std::time::Duration::from_millis(30));
    clock.pause();
    let frozen = clock.now_ticks();
    std::thread::sleep(std::time::Duration::from_millis(30));
    assert_eq!(clock.now_ticks(), frozen, "ticks must not advance while paused");
    clock.resume();
    std::thread::sleep(std::time::Duration::from_millis(10));
    assert!(clock.now_ticks() > frozen, "ticks must advance again after resume");
}

#[test]
fn a_paused_span_before_a_later_reader_joins_never_inflates_its_position() {
    // camera_screen_elapsed_ms (camera.rs) reads this same clock live, at
    // the moment a camera take starts, to place it on the screen
    // recording's own timeline. A screen recording paused for a while
    // before the camera joins must not push that position later than
    // where the screen recording's own output actually is: only the
    // active segments may count, exactly like the ticks assertions
    // above, just phrased at the "another reader joins later" level this
    // bug was found at.
    let clock = RecordClock::new();
    let t0 = std::time::Instant::now();
    std::thread::sleep(std::time::Duration::from_millis(20));
    clock.pause();
    let pause_start = std::time::Instant::now();
    std::thread::sleep(std::time::Duration::from_millis(200)); // the paused span
    clock.resume();
    // Measured, not assumed: a loaded machine can make thread::sleep
    // overshoot its nominal duration by far more than the two short
    // active segments below ever could on their own, so the real paused
    // wall time (however long it actually took) is what gets subtracted,
    // not the 200ms asked for.
    let real_pause_ms = pause_start.elapsed().as_millis() as i64;
    std::thread::sleep(std::time::Duration::from_millis(20)); // the camera joins here
    let elapsed_ms = clock.now_ticks() / 10_000;
    let wall_ms = t0.elapsed().as_millis() as i64;
    assert!(
        elapsed_ms <= wall_ms - real_pause_ms + 50,
        "the paused span (~{real_pause_ms}ms of {wall_ms}ms wall time) must not count toward \
             the camera's join position, got {elapsed_ms}ms"
    );
}

#[test]
fn rec_filename_matches_the_spec_pattern() {
    assert_eq!(rec_filename(2026, 9, 3, 8, 5, 9), "rec-2026-09-03_080509.mp4");
    assert_eq!(rec_filename(2026, 12, 31, 23, 59, 0), "rec-2026-12-31_235900.mp4");
}

#[test]
fn rec_feeder_queue_drops_oldest_when_full_and_counts_it() {
    let shared = RecFeederShared::new();
    for i in 0..(REC_QUEUE_CAP as i64 + 2) {
        shared.push(RecFrameItem { bytes: vec![], ts: i });
    }
    assert_eq!(shared.dropped.load(std::sync::atomic::Ordering::Relaxed), 2);
    // the two oldest (ts 0, 1) were dropped: what remains starts at ts 2.
    let first = shared.pop_or_stop().expect("queue should still have items");
    assert_eq!(first.ts, 2);
}

// A sink three times slower than the pictures arrive: it finishes one in every three.
#[test]
fn a_slow_encoder_keeps_a_bounded_backlog_and_counts_the_drops() {
    let cap = windows_capture::encoder::FRAME_QUEUE_LEN;
    let shared = RecFeederShared::new();
    let (mut in_flight, mut peak, mut taken) = (0usize, 0usize, 0u64);
    for frame in 0..90 {
        if frame % 3 == 0 {
            in_flight = in_flight.saturating_sub(1);
        }
        let sent: Result<bool, ()> = shared.hand_over(
            || {
                let room = in_flight < cap;
                in_flight += usize::from(room);
                Ok(room)
            },
            || false,
        );
        taken += u64::from(sent.unwrap());
        peak = peak.max(in_flight);
    }
    assert_eq!(peak, cap);
    let dropped = shared.dropped.load(std::sync::atomic::Ordering::Relaxed);
    assert_eq!(dropped, 90 - taken);
    assert!(dropped > 50, "two of three have no room, got {dropped}");
}

#[test]
fn a_refused_picture_is_offered_again_while_waiting_is_worth_it() {
    let shared = RecFeederShared::new();
    let mut tries = 0;
    let sent: Result<bool, ()> = shared.hand_over(
        || {
            tries += 1;
            Ok(tries == 3)
        },
        || true,
    );
    assert_eq!((sent, tries), (Ok(true), 3));
    assert_eq!(shared.dropped.load(std::sync::atomic::Ordering::Relaxed), 0);
    assert_eq!(shared.hand_over(|| Err::<bool, _>("broken"), || true), Err("broken"));
    assert!(!shared.has_queued());
    shared.push(RecFrameItem { bytes: vec![], ts: 0 });
    assert!(shared.has_queued());
}

// Needs the Windows H.264 encoder: `cargo test --lib -- --ignored refuses_frames`. With audio on
// and none fed, closing the file must not wait for room in the full video queue.
#[test]
#[cfg(windows)]
#[ignore]
fn the_encoder_refuses_frames_while_it_is_behind_and_still_closes_the_file() {
    use windows_capture::encoder::{
        AudioSettingsBuilder, ContainerSettingsBuilder, VideoEncoder, VideoSettingsBuilder, VideoSettingsSubType,
    };
    for with_audio in [false, true] {
        let path = std::env::temp_dir().join(format!("ps-slow-encoder-{}-{with_audio}.mp4", std::process::id()));
        let mut encoder = VideoEncoder::new(
            VideoSettingsBuilder::new(1280, 720).sub_type(VideoSettingsSubType::H264).frame_rate(60),
            AudioSettingsBuilder::default().disabled(!with_audio),
            ContainerSettingsBuilder::default(),
            &path,
        )
        .expect("encoder");
        let picture = vec![0u8; 1280 * 720 * 4];
        let refused = (0..200)
            .filter(|i| !encoder.send_frame_buffer(&picture, i * 166_667).expect("send"))
            .count();
        encoder.finish().expect("finish");
        let written = std::fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
        let _ = std::fs::remove_file(&path);
        assert!(refused > 0, "audio {with_audio}: 200 pictures at once must not all be queued");
        assert!(written > 0, "audio {with_audio}: the file is written");
    }
}

#[test]
fn rec_feeder_encode_error_latches_the_first_message_and_peek_does_not_consume() {
    let shared = RecFeederShared::new();
    assert_eq!(shared.peek_encode_error(), None);
    shared.set_encode_error("disk full".to_string());
    shared.set_encode_error("a later, different failure".to_string());
    // First failure wins: a failing encoder tends to repeat the same
    // error on every subsequent frame, so only the first is kept.
    assert_eq!(shared.peek_encode_error(), Some("disk full".to_string()));
    // Peeking twice must return the same thing (the live status poll and
    // the final stop payload both read it independently).
    assert_eq!(shared.peek_encode_error(), Some("disk full".to_string()));
}

#[test]
fn rec_feeder_resize_crop_is_none_before_any_call() {
    let shared = RecFeederShared::new();
    assert_eq!(shared.resize_crop_at_ms(), None);
}

#[test]
fn rec_feeder_resize_crop_latches_the_first_timestamp_and_tracks_the_largest_size() {
    let shared = RecFeederShared::new();
    // A synthetic stream: three frames past the resize point, at growing
    // sizes and later timestamps: only the FIRST one's timestamp may
    // stick, even though every one of them re-triggers the safety net.
    shared.mark_resize_crop(1000, 800, 25_000_000); // 2.5s in (100ns ticks)
    shared.mark_resize_crop(1200, 900, 30_000_000);
    shared.mark_resize_crop(1100, 850, 35_000_000);
    assert_eq!(shared.resize_crop_at_ms(), Some(2500), "must report the FIRST occurrence's time, not the latest");
    assert_eq!(shared.resize_crop_max_w.load(std::sync::atomic::Ordering::Relaxed), 1200);
    assert_eq!(shared.resize_crop_max_h.load(std::sync::atomic::Ordering::Relaxed), 900);
}

#[test]
fn rec_feeder_resize_crop_at_exactly_zero_ms_still_reports_a_hit() {
    // The ms+1 encoding trick must not swallow a genuine ts=0 frame.
    let shared = RecFeederShared::new();
    shared.mark_resize_crop(999, 777, 0);
    assert_eq!(shared.resize_crop_at_ms(), Some(0));
}

#[test]
fn recording_limit_reached_is_off_by_default() {
    assert!(!recording_limit_reached(u64::MAX, u64::MAX, 0.0, 0.0));
}

#[test]
fn recording_limit_reached_trips_on_the_minute_cap() {
    assert!(!recording_limit_reached(299, 0, 5.0, 0.0));
    assert!(recording_limit_reached(300, 0, 5.0, 0.0));
}

#[test]
fn recording_limit_reached_trips_on_the_size_cap() {
    let cap_bytes = 100 * 1024 * 1024;
    assert!(!recording_limit_reached(0, cap_bytes - 1, 0.0, 100.0));
    assert!(recording_limit_reached(0, cap_bytes, 0.0, 100.0));
}

#[test]
fn used_area_tracker_is_none_before_the_first_update() {
    let t = UsedAreaTracker::new();
    assert_eq!(t.get(), None);
}

#[test]
fn used_area_tracker_returns_the_union_of_every_update() {
    let t = UsedAreaTracker::new();
    t.update(100, 200, 50, 50); // covers (100,200)..(150,250)
    t.update(80, 300, 20, 20); // covers (80,300)..(100,320)
    t.update(120, 210, 10, 10); // fully inside the first rect
    // Union of the three: x in [80,150), y in [200,320).
    assert_eq!(t.get(), Some((80, 200, 70, 120)));
}

#[test]
fn scale_bitrate_to_used_area_is_unscaled_when_the_window_fills_the_canvas() {
    assert_eq!(scale_bitrate_to_used_area(12000, 1920, 1080, 1920, 1080), 12000);
}

#[test]
fn scale_bitrate_to_used_area_scales_down_proportionally_to_the_area_fraction() {
    // A 1920x1080 window on a 3840x2160 canvas covers exactly a quarter
    // of the area, so the bitrate is scaled to a quarter too.
    assert_eq!(scale_bitrate_to_used_area(12000, 1920, 1080, 3840, 2160), 3000);
}

#[test]
fn scale_bitrate_to_used_area_never_exceeds_the_configured_full_canvas_value() {
    // A "used" area somehow reported larger than the canvas (should not
    // happen, but the clamp guards it regardless) never scales upward.
    assert_eq!(scale_bitrate_to_used_area(12000, 4000, 3000, 1920, 1080), 12000);
}

#[test]
fn scale_bitrate_to_used_area_floors_a_tiny_window_at_a_usable_rate() {
    assert_eq!(scale_bitrate_to_used_area(12000, 10, 10, 7680, 2160), 500);
}

#[test]
fn a_paused_tick_does_not_count_toward_the_recording_minute_limit() {
    let mut elapsed = 0u64;
    for paused in [false, false, true, true, true, false] {
        elapsed += active_tick_secs(paused);
    }
    assert_eq!(elapsed, 3);
    assert!(!recording_limit_reached(elapsed, 0, 1.0, 0.0), "a long pause must not reach the limit");
}

#[test]
fn the_disk_check_gap_cannot_fill_the_drive_at_the_highest_bitrate() {
    // 50 Mbps video plus generous audio, against the hard stop at a quarter of the 500 MB default warning.
    let bytes_per_sec = (50_000u64 + 512) * 1000 / 8;
    let critical = 500u64 * 1024 * 1024 / 4;
    assert!(bytes_per_sec * DISK_CHECK_SECS < critical / 4, "a check gap of {DISK_CHECK_SECS}s writes too much");
}

#[test]
fn recording_timestamps_never_go_backwards() {
    let mut last = None;
    assert_eq!(recording::strictly_increasing_ts(&mut last, 100), 100);
    // A hold resend stamped ahead of a frame that arrived meanwhile.
    assert_eq!(recording::strictly_increasing_ts(&mut last, 400), 400);
    assert_eq!(recording::strictly_increasing_ts(&mut last, 330), 401);
    assert_eq!(recording::strictly_increasing_ts(&mut last, 401), 402);
    assert_eq!(recording::strictly_increasing_ts(&mut last, 900), 900);
}

#[test]
fn record_clock_never_steps_backwards_while_another_thread_pauses_and_resumes() {
    use std::sync::atomic::{AtomicBool, Ordering};
    let clock = std::sync::Arc::new(RecordClock::new());
    let stop = std::sync::Arc::new(AtomicBool::new(false));
    let toggler = {
        let (clock, stop) = (clock.clone(), stop.clone());
        std::thread::spawn(move || {
            while !stop.load(Ordering::SeqCst) {
                clock.pause();
                clock.resume();
            }
        })
    };
    let mut last = 0i64;
    let started = std::time::Instant::now();
    while started.elapsed() < std::time::Duration::from_millis(400) {
        let now = clock.now_ticks();
        assert!(now >= last, "ticks went back from {last} to {now}");
        last = now;
    }
    stop.store(true, Ordering::SeqCst);
    toggler.join().unwrap();
}

#[test]
fn the_picture_that_changed_during_a_pause_enters_the_video_on_resume() {
    let clock = RecordClock::new();
    let shared = RecFeederShared::new();
    let frame = |mark: u8| RecFrameItem { bytes: vec![mark], ts: 0 };
    let queued = || shared.queue.lock().unwrap().iter().map(|f| f.bytes[0]).collect::<Vec<_>>();
    shared.deliver(&clock, frame(1));
    clock.pause();
    shared.deliver(&clock, frame(2));
    shared.deliver(&clock, frame(3));
    assert_eq!(queued(), vec![1], "nothing enters the video while it is paused");
    shared.release_held(&clock);
    assert_eq!(queued(), vec![1], "still paused");
    clock.resume();
    shared.release_held(&clock);
    assert_eq!(queued(), vec![1, 3], "the newest picture follows the resume");
    shared.release_held(&clock);
    assert_eq!(queued(), vec![1, 3], "and only once");
    // A new frame that beats the release makes the kept one stale.
    clock.pause();
    shared.deliver(&clock, frame(4));
    clock.resume();
    shared.deliver(&clock, frame(5));
    shared.release_held(&clock);
    assert_eq!(queued(), vec![1, 3, 5]);
}
