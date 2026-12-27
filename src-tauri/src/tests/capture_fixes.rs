use super::*;

#[test]
fn a_window_canvas_is_sized_from_the_visible_frame() {
    use crate::recording::window_size;
    assert_eq!(window_size(Some((0, 0, 1000, 700)), (1014, 707)), (1000, 700));
    assert_eq!(window_size(None, (1014, 707)), (1014, 707));
}

#[test]
fn an_extended_path_becomes_a_plain_one_for_the_encoder() {
    use windows_capture::encoder::plain_winrt_path;
    assert_eq!(plain_winrt_path(r"\\?\UNC\server\share\x.mp4"), r"\\server\share\x.mp4");
    assert_eq!(plain_winrt_path(r"\\?\C:\x.mp4"), r"C:\x.mp4");
    assert_eq!(plain_winrt_path(r"C:\x.mp4"), r"C:\x.mp4");
}

#[test]
fn a_capture_error_halts_once_and_keeps_the_reason() {
    use std::sync::atomic::{AtomicBool, Ordering};
    use windows_capture::graphics_capture_api::end_on_capture_error;
    let halt = AtomicBool::new(false);
    let mut stored = None;
    assert!(!end_on_capture_error(&halt, None, |_| panic!("nothing failed")));
    assert!(!halt.load(Ordering::Relaxed));
    assert!(end_on_capture_error(&halt, Some("device removed".into()), |why| stored = Some(why.to_string())));
    assert!(halt.load(Ordering::Relaxed));
    assert_eq!(stored.as_deref(), Some("device removed"));
    assert!(!end_on_capture_error(&halt, Some("later".into()), |_| panic!("already halted")));
}

#[test]
fn a_failed_capture_stops_the_take_unless_the_switch_has_not_taken_over() {
    use std::sync::atomic::AtomicBool;
    let waiting = RecFeederShared::new();
    crate::recording::note_capture_failure(&waiting, Some(&AtomicBool::new(false)), "why");
    assert!(!waiting.is_stopping());
    let live = RecFeederShared::new();
    crate::recording::note_capture_failure(&live, None, "why");
    assert!(live.is_stopping());
    assert_eq!(live.peek_encode_error().as_deref(), Some("capture-source-lost"));
}

#[test]
fn a_full_video_queue_is_refused_before_the_frame_is_copied() {
    use std::sync::atomic::AtomicUsize;
    use windows_capture::encoder::{claim_queue_slot, FRAME_QUEUE_LEN};
    let queued = AtomicUsize::new(0);
    for _ in 0..FRAME_QUEUE_LEN {
        assert!(claim_queue_slot(&queued));
    }
    assert!(!claim_queue_slot(&queued));
    let src = include_str!("../../vendor/windows-capture/src/encoder.rs");
    let send = src.split("pub fn send_frame_buffer").nth(1).unwrap();
    assert!(send.find("claim_queue_slot").unwrap() < send.find("buffer.to_vec()").unwrap());
}

#[test]
fn a_sample_request_is_completed_even_when_the_sample_fails() {
    use std::cell::RefCell;
    use windows_capture::encoder::answer_sample_request;
    let calls = RefCell::new(Vec::new());
    let note = |what: &'static str| -> Result<(), &'static str> {
        calls.borrow_mut().push(what);
        Ok(())
    };
    let failed = answer_sample_request(|| Err("out of memory"), || note("end"), || note("complete"));
    assert_eq!(failed, Err("out of memory"));
    assert_eq!(*calls.borrow(), ["end", "complete"]);
    calls.borrow_mut().clear();
    assert_eq!(answer_sample_request(|| note("fill"), || note("end"), || note("complete")), Ok(()));
    assert_eq!(*calls.borrow(), ["fill", "complete"]);
}

#[test]
fn a_cloaked_window_does_not_cover_a_capture_target() {
    assert!(crate::capture::can_hide(true, false, false, 3));
    assert!(!crate::capture::can_hide(true, false, true, 3));
    assert!(!crate::capture::can_hide(true, true, false, 3));
    assert!(!crate::capture::can_hide(false, false, false, 3));
    assert!(!crate::capture::can_hide(true, false, false, 0));
    let src = include_str!("../capture.rs");
    assert!(src.contains("can_hide(IsWindowVisible(h) != 0, IsIconic(h) != 0, cloaked,"));
}

#[test]
fn a_camera_take_for_a_closed_window_leaves_no_file_and_no_session() {
    use crate::camera::{store_take, CamSession};
    let file = std::env::temp_dir().join(format!("ps-cam-take-{}.webm", std::process::id()));
    let session = || CamSession { output_path: file.clone(), companion_path: None, finishing: None };
    std::fs::write(&file, b"").unwrap();
    let mut slot = None;
    assert!(store_take(&mut slot, session(), 1, 2).is_err());
    assert!(slot.is_none());
    assert!(!file.exists());
    std::fs::write(&file, b"").unwrap();
    assert!(store_take(&mut slot, session(), 2, 2).is_ok());
    assert!(slot.is_some() && file.exists());
    let _ = std::fs::remove_file(&file);
}

#[test]
fn the_local_clock_is_read_in_one_place() {
    let reads: usize = [include_str!("../capture.rs"), include_str!("../camera.rs"), include_str!("../recording.rs")]
        .iter()
        .map(|src| src.matches("GetLocalTime()").count())
        .sum();
    assert_eq!(reads, 1);
}
