use super::*;

macro_rules! source {
    ($path:literal) => {
        include_str!($path).replace("\r\n", "\n")
    };
}

#[test]
fn a_move_under_way_counts_for_the_quit_question_and_the_exit_waits_for_it() {
    assert!(wait_for_take_moves(Duration::from_millis(1)));
    let held = TakeMove::begin();
    assert_eq!(take_moves_running(), 1);
    assert!(!wait_for_take_moves(Duration::from_millis(100)), "a move is still running");
    drop(held);
    assert!(wait_for_take_moves(Duration::from_millis(1)) && take_moves_running() == 0);
    assert!(source!("../bg_ops.rs").contains("quit_blockers(bg_ops_running_count() + take_moves_running()"));
    assert!(source!("../lib.rs").contains("wait_for_take_moves(REC_PARTS_QUIT_WAIT)"));
    let media = source!("../media_files.rs");
    for command in ["save_recording_as", "save_recording_now", "copy_recording_to_clipboard", "save_recording_parts"] {
        let body = media.split(&format!("async fn {command}(")).nth(1).unwrap().split("#[tauri::command]").next().unwrap();
        assert!(body.contains("TakeMove::begin()"), "{command} holds the move guard");
    }
}

// The copy to another drive, run on one volume: a missing target folder stands in for the drive
// that fills up or goes away.
#[test]
fn a_take_on_its_way_to_another_drive_keeps_a_marker_until_it_arrived() {
    let dir = scratch_dir("keep", "marker");
    let staging = dir.join("recordings");
    let dest = dir.join("videos");
    fs::create_dir_all(&staging).unwrap();
    fs::create_dir_all(&dest).unwrap();
    let take = staging.join("rec-a.mp4");
    fs::write(&take, b"video").unwrap();
    assert!(copy_then_remove(&take, &dir.join("gone").join("rec-a.mp4")).is_err());
    assert!(take.is_file() && keep_marker_path(&take).is_file(), "the next start still knows the take");
    assert_eq!(rescue_marked_takes(&staging, &dest), 1);
    assert!(dest.join("rec-a.mp4").is_file() && !keep_marker_path(&take).exists());
    fs::write(&take, b"video").unwrap();
    copy_then_remove(&take, &dest.join("rec-b.mp4")).unwrap();
    assert!(!keep_marker_path(&take).exists(), "an arrived take needs no marker");
    // Outside a capture folder nothing is marked.
    let other = dest.join("rec-b.mp4");
    assert!(copy_then_remove(&other, &dir.join("gone").join("rec-b.mp4")).is_err());
    assert!(!keep_marker_path(&other).exists());
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn a_cut_off_copy_is_cleared_away_and_nothing_else() {
    let dir = scratch_dir("keep", "cutoff");
    let target = dir.join("rec-a.mp4");
    let partial = dir.join(".rec-a.mp4.moving");
    let mic_partial = dir.join(".rec-a.mic.wav.moving");
    let busy = dir.join(".rec-busy.mp4.moving");
    let busy_target = dir.join("rec-busy.mp4");
    let full = dir.join("rec-full.mp4");
    let full_partial = dir.join(".rec-full.mp4.moving");
    let foreign = dir.join(".holiday.mp4.moving");
    let empty = dir.join("rec-empty.mp4");
    for f in [&target, &busy_target, &empty] {
        fs::write(f, b"").unwrap();
    }
    for f in [&partial, &mic_partial, &busy, &full, &full_partial, &foreign] {
        fs::write(f, b"half").unwrap();
    }
    let writer = std::os::windows::fs::OpenOptionsExt::share_mode(fs::OpenOptions::new().write(true), 7).open(&busy).unwrap();
    assert_eq!(remove_cut_off_copies(&dir), 3);
    drop(writer);
    assert!(!partial.exists() && !mic_partial.exists() && !target.exists() && !full_partial.exists());
    assert!(full.is_file(), "a target that holds data stays");
    assert!(busy.is_file() && busy_target.is_file(), "a copy still being written is left alone");
    assert!(foreign.is_file() && empty.is_file(), "files without our partial copy are not ours to remove");
    assert!(source!("../startup.rs").contains("remove_cut_off_copies"));
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn an_undecided_result_and_its_parts_are_marked_at_quit_and_session_end() {
    let dir = scratch_dir("keep", "undecided");
    let staging = dir.join("recordings");
    let saved = dir.join("videos");
    fs::create_dir_all(&staging).unwrap();
    fs::create_dir_all(&saved).unwrap();
    let shown = staging.join("rec-a.mp4");
    let part = staging.join("rec-a-part1.mp4");
    let moved = saved.join("rec-old.mp4");
    for f in [&shown, &part, &moved] {
        fs::write(f, b"x").unwrap();
    }
    let info = |p: &Path| RecordingPartInfo {
        path: p.to_string_lossy().to_string(),
        mic_wav_path: None,
        pending_crop: None,
        take: String::new(),
    };
    let gone = staging.join("rec-gone.mp4");
    let files = undecided_take_files(&staging, Some(shown.clone()), &[info(&part), info(&moved), info(&gone)]);
    assert_eq!(files, vec![shown.clone(), part.clone()], "only what still sits in the capture folder");
    assert_eq!(mark_takes_for_keep(&files), 2);
    assert!(keep_marker_path(&shown).is_file() && keep_marker_path(&part).is_file());
    // A take a prompt has attached meanwhile stays where that prompt looks for it.
    let attached = std::collections::HashSet::from([pending_key(&shown.to_string_lossy())]);
    unmark_attached_takes(&staging, &attached);
    assert!(!keep_marker_path(&shown).exists() && keep_marker_path(&part).is_file());
    assert!(source!("../bg_ops.rs").contains("keep_undecided_takes("), "quit");
    assert!(source!("../sessionend.rs").contains("keep_undecided_takes("), "session end");
    assert!(source!("../lib.rs").contains("keep_undecided_takes("), "exit");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn the_file_the_open_editor_holds_is_protected_until_it_reports_none() {
    let held = std::env::temp_dir().join("ps-editor-held.mp4");
    set_editor_recording(Some(held.to_string_lossy().to_string()));
    assert!(protected_take_paths().contains(&held) && protected_take_paths().contains(&held.with_extension("mic.wav")));
    set_editor_recording(None);
    assert!(!protected_take_paths().contains(&held));
    assert!(source!("../../../ui/editorSession.js").contains("\"set_editor_recording\""));
}
