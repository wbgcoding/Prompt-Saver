use super::*;
use super::recording_audio_common::*;

// The checks below compare multi-line source text; a checkout with Windows line endings
// must read the same as one with Unix endings.
macro_rules! source {
    ($path:literal) => {
        include_str!($path).replace("\r\n", "\n")
    };
}

#[test]
fn visible_canvas_rect_never_leaves_the_canvas() {
    // Fully inside.
    assert_eq!(visible_canvas_rect(100, 50, 800, 600, 1920, 1080), Some((100, 50, 800, 600)));
    // Hanging over the right and bottom edge: only the visible part counts.
    assert_eq!(visible_canvas_rect(1500, 900, 800, 600, 1920, 1080), Some((1500, 900, 420, 180)));
    // Hanging over the left and top edge.
    assert_eq!(visible_canvas_rect(-300, -100, 1000, 500, 1920, 1080), Some((0, 0, 700, 400)));
    // Entirely off the canvas.
    assert_eq!(visible_canvas_rect(2000, 10, 800, 600, 1920, 1080), None);
    assert_eq!(visible_canvas_rect(-900, 10, 800, 600, 1920, 1080), None);
}

#[test]
fn the_first_frame_instant_is_kept_for_the_key_overlay_clock() {
    let shared = RecFeederShared::new();
    assert_eq!(shared.first_frame_mono_ms(), None);
    shared.mark_first_frame(0);
    assert_eq!(shared.first_frame_mono_ms(), Some(0), "a first frame at instant zero is still a first frame");
    assert!(shared.has_first_frame());
}

#[test]
fn a_lost_monitor_source_stops_the_take_with_its_own_code() {
    let shared = RecFeederShared::new();
    crate::recording::note_capture_source_lost(&shared, false);
    assert_eq!(shared.peek_encode_error().as_deref(), Some("capture-source-lost"));
    assert!(shared.is_stopping());
}

#[test]
fn a_closed_window_source_or_a_take_already_stopping_is_left_alone() {
    let window = RecFeederShared::new();
    crate::recording::note_capture_source_lost(&window, true);
    assert!(window.peek_encode_error().is_none() && !window.is_stopping());
    let stopping = RecFeederShared::new();
    stopping.request_stop();
    crate::recording::note_capture_source_lost(&stopping, false);
    assert!(stopping.peek_encode_error().is_none(), "a normal stop must not turn into an error");
}

#[test]
fn the_capture_handler_reports_a_closed_source() {
    let rec = source!("../recording.rs");
    let handler = rec.split("impl GraphicsCaptureApiHandler for RecHandler").nth(1).unwrap().split("\n}\n").next().unwrap();
    assert!(handler.contains("fn on_closed(") && handler.contains("note_capture_source_lost("));
    let capture_js = source!("../../../ui/capture.js");
    assert!(capture_js.contains("\"capture-source-lost\""));
}

#[test]
fn the_first_video_frame_is_marked_for_a_take_without_audio() {
    let shared = RecFeederShared::new();
    crate::recording::note_first_video_frame(&shared);
    assert!(shared.has_first_frame());
    assert!(shared.first_frame_mono_ms().is_some());
}

// Structural: the capture and the feeder run on real devices, so the wiring is pinned in the source.
#[test]
fn the_key_overlay_clock_is_moved_to_the_first_frame_from_both_sides() {
    let rec = source!("../recording.rs");
    let drain = rec.split("fn drain_pending_frames(").nth(1).unwrap().split("
}
").next().unwrap();
    assert!(drain.contains("note_first_video_frame("), "the feeder must move the overlay clock when the first frame arrives");
    let video_only = rec.split("fn feeder_loop(").nth(1).unwrap().split("
}
").next().unwrap();
    assert!(video_only.contains("note_first_video_frame("), "a take without audio must mark its first frame too");
    let helper = rec.split("fn note_first_video_frame(").nth(1).unwrap().split("
}
").next().unwrap();
    assert!(helper.contains("keylog::rebase_start(") && helper.contains("mark_first_frame("));
    let cmds = source!("../rec_cmds.rs");
    assert_eq!(cmds.matches("recording::align_key_overlay_start(").count(), 2, "start and continue must both align a late-installed capture");
}

// Structural: the first frame comes from a real capture, so the order is pinned in the source.
#[test]
fn a_continued_paused_take_starts_its_next_part_paused() {
    let rec = source!("../recording.rs");
    let inner = rec.split("fn start_inner(").nth(1).unwrap();
    let clock_at = inner.find("let clock = Arc::new(RecordClock::new());").unwrap();
    let pause_at = inner.find("clock.pause();").unwrap();
    let capture_at = inner.find("start_free_threaded(").unwrap();
    assert!(clock_at < pause_at && pause_at < capture_at, "the clock must be paused before any capture can deliver a frame");
    let cmds = source!("../rec_cmds.rs");
    assert!(cmds.contains("if carry_paused { recording::start_paused } else { recording::start }"));
}

#[test]
fn a_refused_start_removes_the_mic_sidecar_with_the_empty_output() {
    let dir = std::env::temp_dir().join(format!("ps-refused-start-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    let out = dir.join("rec-x.mp4");
    fs::write(&out, b"").unwrap();
    fs::write(out.with_extension("mic.wav"), b"RIFF").unwrap();
    recording::discard_start_leftovers(&out);
    assert!(!out.exists());
    assert!(!out.with_extension("mic.wav").exists());
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn a_converted_recordings_sidecars_stay_referenced_through_the_sweep() {
    let dir = std::env::temp_dir().join(format!("ps-test-rec-converted-sidecars-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    let video = dir.join("rec-2026-09-04_07-00-00.webm");
    let mic = dir.join("rec-2026-09-04_07-00-00.mic.wav");
    let keys = dir.join("rec-2026-09-04_07-00-00.keys.json");
    for f in [&video, &mic, &keys] {
        fs::write(f, b"data").unwrap();
        backdate(f, Duration::from_secs(45 * 60));
    }
    assert_eq!(mic_sidecar_video_path(&mic), Some(video.clone()));
    assert_eq!(keys_sidecar_video_path(&keys), Some(video.clone()));
    let mut referenced = std::collections::HashSet::new();
    referenced.insert(video.to_string_lossy().replace('/', "\\").to_lowercase());
    let (count, _) = sweep_stale_recordings_in(&dir, &referenced, &[], Duration::from_secs(600), Some(Duration::from_secs(30 * 60)));
    assert_eq!(count, 0, "the sidecars of a kept converted recording must survive");
    assert!(mic.exists() && keys.exists());
    let _ = fs::remove_dir_all(&dir);
}

#[cfg(windows)]
#[test]
fn a_paused_recording_does_not_spend_the_switch_first_frame_budget() {
    assert_eq!(recording::switch_wait_budget_after_tick(2000, true), 2000);
    assert_eq!(recording::switch_wait_budget_after_tick(2000, false), 1990);
    assert_eq!(recording::switch_wait_budget_after_tick(5, false), 0);
}

#[test]
fn reencode_refuses_a_png_header_claiming_huge_dimensions() {
    let mut ihdr = Vec::new();
    ihdr.extend_from_slice(b"IHDR");
    ihdr.extend_from_slice(&60_000u32.to_be_bytes());
    ihdr.extend_from_slice(&60_000u32.to_be_bytes());
    ihdr.extend_from_slice(&[8, 6, 0, 0, 0]);
    let mut crc = flate2::Crc::new();
    crc.update(&ihdr);
    let mut png = b"\x89PNG\r\n\x1a\n".to_vec();
    png.extend_from_slice(&13u32.to_be_bytes());
    png.extend_from_slice(&ihdr);
    png.extend_from_slice(&crc.sum().to_be_bytes());
    let began = std::time::Instant::now();
    assert!(reencode_screenshot_bytes(&png, "png", 90).is_err());
    assert!(began.elapsed() < Duration::from_secs(2), "took {:?}", began.elapsed());
}

#[test]
fn start_guard_drop_ends_every_thread_it_holds_within_a_second() {
    use std::sync::atomic::{AtomicBool, Ordering};
    let flag = Arc::new(AtomicBool::new(false));
    let (done_a, done_b, done_c) = (Arc::new(AtomicBool::new(false)), Arc::new(AtomicBool::new(false)), Arc::new(AtomicBool::new(false)));
    // The third thread blocks on a channel only the wake action closes, the way the
    // feeder waits on its queue until a stop is requested.
    let (tx, rx) = std::sync::mpsc::channel::<()>();
    let blocked = {
        let done = done_c.clone();
        std::thread::spawn(move || {
            let _ = rx.recv();
            done.store(true, Ordering::Relaxed);
        })
    };
    let mut guard = recording::StartGuard::new(move || drop(tx));
    guard.add_flag(flag.clone());
    guard.audio_threads.push(start_guard_spinner(&flag, &done_a));
    guard.audio_threads.push(start_guard_spinner(&flag, &done_b));
    guard.feeder = Some(blocked);
    let began = std::time::Instant::now();
    drop(guard);
    assert!(began.elapsed() < Duration::from_secs(1), "dropping the guard waited too long");
    assert!(done_a.load(Ordering::Relaxed) && done_b.load(Ordering::Relaxed), "the flagged threads ended");
    assert!(done_c.load(Ordering::Relaxed), "the thread blocked on the channel was woken and ended");
}

#[test]
fn start_guard_after_take_joins_and_stops_nothing() {
    use std::sync::atomic::{AtomicBool, Ordering};
    let flag = Arc::new(AtomicBool::new(false));
    let done = Arc::new(AtomicBool::new(false));
    let woke = Arc::new(AtomicBool::new(false));
    let mut guard = recording::StartGuard::new({
        let woke = woke.clone();
        move || woke.store(true, Ordering::Relaxed)
    });
    guard.add_flag(flag.clone());
    guard.audio_threads.push(start_guard_spinner(&flag, &done));
    let (audio, feeder, mic) = guard.take();
    drop(guard);
    assert!(!flag.load(Ordering::Relaxed), "a taken guard sets no stop flag");
    assert!(!woke.load(Ordering::Relaxed), "a taken guard runs no wake action");
    assert!(!done.load(Ordering::Relaxed), "the thread now belongs to the caller and still runs");
    assert_eq!((audio.len(), feeder.is_some(), mic.is_some()), (1, false, false));
    flag.store(true, Ordering::Relaxed);
    for t in audio {
        t.join().unwrap();
    }
    assert!(done.load(Ordering::Relaxed));
}

#[test]
fn a_new_recording_never_takes_an_existing_name() {
    let root = std::env::temp_dir().join(format!("ps-recname-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(&root).unwrap();
    let name = rec_filename(2026, 10, 18, 12, 0, 0);
    assert_eq!(free_rec_path(&root, &name), root.join(&name));
    fs::write(root.join(&name), b"x").unwrap();
    assert_eq!(free_rec_path(&root, &name), root.join("rec-2026-10-18_120000-2.mp4"));
    fs::write(root.join("rec-2026-10-18_120000-2.mp4"), b"x").unwrap();
    assert_eq!(free_rec_path(&root, &name), root.join("rec-2026-10-18_120000-3.mp4"));
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn a_new_recording_keeps_clear_of_a_converted_take_and_its_sidecars() {
    let root = std::env::temp_dir().join(format!("ps-recname-conv-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(&root).unwrap();
    let name = rec_filename(2026, 10, 25, 2, 30, 0);
    // A converted take leaves no mp4, only the new container and its sidecars.
    let stem = "rec-2026-10-25_023000";
    for tail in [".webm", ".mic.wav", ".keys.json", "_part2.mp4", "_part3.mp4"] {
        let leftover = format!("{stem}{tail}");
        fs::write(root.join(&leftover), b"x").unwrap();
        assert_eq!(free_rec_path(&root, &name), root.join(format!("{stem}-2.mp4")), "{leftover} must keep the stem taken");
        fs::remove_file(root.join(&leftover)).unwrap();
    }
    assert_eq!(free_rec_path(&root, &name), root.join(&name));
    // The suffixed stem is checked the same way.
    fs::write(root.join("rec-2026-10-25_023000.gif"), b"x").unwrap();
    fs::write(root.join("rec-2026-10-25_023000-2.mic.wav"), b"x").unwrap();
    assert_eq!(free_rec_path(&root, &name), root.join("rec-2026-10-25_023000-3.mp4"));
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn a_mic_sidecar_that_cannot_be_created_marks_the_mic_lost() {
    let queue = Arc::new(AudioQueueShared::new());
    let bad = std::env::temp_dir().join(format!("ps-nodir-{}", std::process::id())).join("x").join("rec.mic.wav");
    crate::recording::mic_wav_writer_loop(
        queue.clone(),
        Arc::new(RecordClock::new()),
        Arc::new(RecFeederShared::new()),
        Arc::new(AtomicBool::new(false)),
        bad,
    );
    assert!(queue.is_lost(), "the bar must hear about a mic track that is not being written");
}

// Structural fix, no red unit test: a refused thread spawn cannot be provoked in a test.
#[test]
fn a_refused_audio_thread_is_a_start_error_not_a_panic() {
    let audio = source!("../audio.rs");
    assert!(audio.contains("-> std::io::Result<thread::JoinHandle<()>>"));
    assert!(!audio.contains("expect(\"spawn rec-audio thread\")"));
    let rec = source!("../recording.rs");
    assert_eq!(rec.matches("audio_stop.clone().unwrap(),\n        ).map_err(|e| e.to_string())?").count(), 2);
}

// Structural fix, no red unit test: the encoder needs a real media session to fail on demand.
#[test]
fn the_feeder_stops_feeding_after_the_first_encoder_error() {
    let rec = source!("../recording.rs");
    let drain = rec.split("fn drain_pending_frames(").nth(1).unwrap().split("
}
").next().unwrap();
    assert!(drain.contains("shared.request_stop();") && drain.contains("return;"), "the drain must leave at the first error");
    assert!(rec.contains("!clock.is_paused() && shared.peek_encode_error().is_none()"), "hold and audio sends must stop after an error");
}

// Structural fix, no red unit test: the old shape could not fail at run time, which is the finding.
#[test]
fn stopping_and_cancelling_a_recording_return_plain_values() {
    let rec = source!("../recording.rs");
    assert!(rec.contains("pub fn stop(session: RecSession) -> StopResult {"));
    assert!(rec.contains("pub fn cancel(session: RecSession, trash_root: &Path) {"));
    assert!(rec.contains("fn finish_and_stop(mut session: RecSession) -> (u64, Option<String>) {"));
    let cmds = source!("../rec_cmds.rs");
    assert!(!cmds.contains("recording::cancel(session)?"));
    assert!(!cmds.contains("= stopped?;"));
}

#[test]
fn saving_the_parts_does_not_hold_the_shared_list_lock() {
    let part = |n: &str| RecordingPartInfo { path: n.to_string(), mic_wav_path: None, pending_crop: None, take: String::new() };
    let shared = std::sync::Mutex::new(vec![part("a"), part("b")]);
    let seen = with_parts_outside_lock(&shared, |mine| {
        assert!(shared.try_lock().is_ok(), "the lock is free while the parts are being moved");
        assert_eq!(mine.len(), 2);
        // "a" moved, "b" could not be: it must come back, ahead of a part added meanwhile.
        mine.retain(|p| p.path == "b");
        shared.lock().unwrap().push(part("c"));
        7
    });
    assert_eq!(seen, 7);
    let left: Vec<String> = shared.lock().unwrap().iter().map(|p| p.path.clone()).collect();
    assert_eq!(left, vec!["b".to_string(), "c".to_string()]);
}

// The stop flag is stored under the queue lock: the feeder checks it under that lock and then
// waits, so a store and wakeup landing between the check and the wait would be lost for good
// and the stop would hang on the feeder's join.
#[test]
fn the_feeder_never_misses_the_stop() {
    for round in 0..10_000 {
        let shared = std::sync::Arc::new(RecFeederShared::new());
        let (tx, rx) = std::sync::mpsc::channel();
        let feeder = {
            let shared = shared.clone();
            std::thread::spawn(move || {
                let _ = tx.send(shared.pop_or_stop().is_none());
            })
        };
        shared.request_stop();
        // A lost wakeup hangs for good, so the timeout only has to outlast a busy scheduler.
        match rx.recv_timeout(Duration::from_secs(30)) {
            Ok(stopped_empty) => assert!(stopped_empty, "round {round}: an empty queue answers None"),
            Err(_) => panic!("round {round}: the feeder slept through the stop"),
        }
        feeder.join().unwrap();
    }
}

#[test]
fn request_stop_takes_the_queue_lock_before_it_stores_the_flag() {
    let engine = source!("../rec_engine.rs");
    let body = engine.split("fn request_stop(").nth(1).unwrap().split("\n    }\n").next().unwrap();
    let lock = body.find("self.queue.lock()").expect("request_stop must take the queue lock");
    let store = body.find("stopping.store(").expect("request_stop must set the flag");
    assert!(lock < store, "the flag has to be stored under the queue lock");
}

// Structural: WGC sends a frame only when the picture changes, so a take without audio resends
// its last frame at the stop time before the file is closed, else a still ending is cut short.
// Structural: the window's own size tier has no placement, so the handler must be told the target
// kind itself, or closing that window would end the take with a "source lost" notice.
#[test]
fn the_capture_handler_knows_a_window_target_without_a_placement() {
    let rec = source!("../recording.rs");
    let handler = rec.split("impl GraphicsCaptureApiHandler for RecHandler").nth(1).unwrap().split("\n}\n").next().unwrap();
    assert!(handler.contains("note_capture_source_lost(&self.shared, self.window_target)"));
    assert!(!handler.contains("self.placement.is_some()"), "a missing placement does not mean a monitor target");
    let start = rec.split("fn start_inner(").nth(1).unwrap();
    assert!(start.contains("matches!(target, RecTarget::Window(_))"), "a started take flags a window target");
    let switch = rec.split("fn begin_switch_target(").nth(1).unwrap();
    assert!(switch.contains("Some(first_frame.clone()), true,"), "a switch only targets windows");
}

#[test]
fn a_take_without_audio_resends_its_last_frame_before_it_closes() {
    let rec = source!("../recording.rs");
    let video_only = rec.split("fn feeder_loop(").nth(1).unwrap().split("\n}\n").next().unwrap();
    assert!(video_only.starts_with("shared: Arc<RecFeederShared>, mut encoder: VideoEncoder, clock: Arc<RecordClock>)"));
    let resend = video_only.find("clock.now_ticks()").expect("the final resend is stamped with the take clock");
    let finish = video_only.find("encoder.finish()").expect("the feeder closes the file");
    assert!(resend < finish, "the last frame goes out before finish()");
}

#[test]
fn the_heal_tick_resets_the_reused_rec_bar_page_after_showing_it() {
    let bar = source!("../rec_bar.rs");
    let heal = bar.split("fn rec_bar_heal_tick(").nth(1).unwrap().split("\n}\n").next().unwrap();
    let show = heal.find("show_without_focus(&win)").expect("the heal tick shows the bar");
    let reset = heal.find("\"rec-bar-reset\"").expect("the heal tick must reset the reused bar page");
    assert!(show < reset, "the reset follows the show so the page re-arms its buttons and poll");
}

// A second overlay request returns early while one is up, so it must not touch the switch flag
// the running overlay was opened with: only the claim of a new session writes it.
#[test]
fn only_a_claimed_overlay_session_sets_the_switch_flag() {
    let src = source!("../snip_window.rs");
    assert_eq!(src.matches("REC_SWITCH_PICK.store(").count(), 1);
    let claim = src.split("pub(crate) async fn begin_capture(").nth(1).unwrap().split("\n}\n").next().unwrap();
    let claimed = claim.find("compare_exchange").expect("the session claim");
    assert!(claimed < claim.find("REC_SWITCH_PICK.store(switch_pick").expect("begin_capture stores the flag"));
    let switch = src.split("pub(crate) async fn open_recorder_switch(").nth(1).unwrap().split("\n}\n").next().unwrap();
    assert!(switch.contains("begin_capture(app, state, preview, false, true, true)"));
    assert_eq!(src.matches(", true, true).await").count(), 1, "only the switch picker asks for a switch");
}

// The recorded app keeps the keyboard: the bar and the outline are never activated.
#[test]
fn the_recording_bar_and_outline_never_take_the_focus() {
    let bar = source!("../rec_bar.rs");
    assert!(!bar.contains(".show()"), "a plain show activates the window");
}

// The stale sweep reads the chain's list and the result list: a stop registers the earlier parts
// there before it clears them here (a source-order check: the stop itself needs a live recording).
#[test]
fn a_stop_keeps_the_earlier_parts_listed_until_the_result_list_has_them() {
    let cmds = source!("../rec_cmds.rs");
    for name in ["fn finish_and_continue_recording(", "fn stop_recording_with("] {
        let at = cmds.find(name).unwrap();
        let body = &cmds[at..at + cmds[at..].find("\n}\n").unwrap()];
        assert!(!body.contains("std::mem::take(&mut *REC_SESSION_PARTS"), "{name} must not empty the list first");
        let register = body.find("register_result_parts(").expect("registers the parts");
        let held = body.find("let mut chain = REC_SESSION_PARTS.lock()").expect("holds the chain's list");
        let clear = body.find("chain.clear();").expect("clears the chain");
        assert!(held < register && register < clear, "{name}");
    }
}

// A picture that cannot be read must not end the capture unheard: one is left out, a run of them
// stops the take with a message.
#[test]
fn unreadable_pictures_stop_the_take_only_in_a_row() {
    let shared = RecFeederShared::new();
    let mut in_a_row = 0;
    for _ in 0..9 {
        crate::recording::note_unreadable_frame(&shared, &mut in_a_row, "device removed");
    }
    assert!(!shared.is_stopping() && shared.peek_encode_error().is_none());
    crate::recording::note_unreadable_frame(&shared, &mut in_a_row, "device removed");
    assert!(shared.is_stopping());
    assert_eq!(shared.peek_encode_error().as_deref(), Some("capture-source-lost"));
    let source = include_str!("../recording.rs");
    let handler = &source[source.find("fn on_frame_arrived(").unwrap()..source.find("fn on_closed(").unwrap()];
    assert!(!handler.contains("frame.buffer()?") && handler.contains("self.failed_frames = 0"));
}

// The bar's follow loop also notices that the recorded window was closed.
#[test]
fn a_healed_bar_follows_its_window_again() {
    let source = include_str!("../rec_bar.rs");
    let heal = &source[source.find("fn rec_bar_heal_tick(").unwrap()..source.find("static REC_BAR_TARGET").unwrap()];
    assert!(heal.contains("spawn_rec_bar_follow(app.clone()"));
}
