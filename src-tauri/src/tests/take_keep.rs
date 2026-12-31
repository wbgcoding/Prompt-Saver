use super::*;

// The shown take and the editor's file are process-wide.
pub(super) static SHOWN_TAKE_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

macro_rules! source {
    ($path:literal) => {
        include_str!($path).replace("\r\n", "\n")
    };
}

#[test]
fn a_move_under_way_counts_for_the_quit_question_and_the_exit_waits_for_it() {
    let _serial = SHOWN_TAKE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    assert!(wait_for_take_moves(Duration::from_millis(1)));
    let held = TakeMove::begin().unwrap();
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
    let _serial = SHOWN_TAKE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let held = std::env::temp_dir().join(format!("ps-editor-held-{}.mp4", std::process::id()));
    let elsewhere = std::env::temp_dir().join("ps-no-capture-folder");
    editor_holds(&elsewhere, Some(held.to_string_lossy().to_string()), false, &Default::default());
    assert!(protected_take_paths().contains(&held) && protected_take_paths().contains(&held.with_extension("mic.wav")));
    editor_holds(&elsewhere, None, true, &Default::default());
    assert!(!protected_take_paths().contains(&held));
    assert!(source!("../../../ui/editorSession.js").contains("\"set_editor_recording\""));
}

#[test]
fn a_take_moved_before_its_sidecars_brings_them_along_at_the_next_start() {
    let dir = scratch_dir("keep", "sidecars");
    let staging = dir.join("recordings");
    let dest = dir.join("videos");
    let trash = discard_trash_dir(&dest);
    for d in [&staging, &dest, &trash] {
        fs::create_dir_all(d).unwrap();
    }
    let take = staging.join("rec-a.mp4");
    let mic = staging.join("rec-a.mic.wav");
    let cam = staging.join("rec-a.cam.json");
    for f in [&take, &mic, &cam] {
        fs::write(f, b"x").unwrap();
    }
    // Cut off between the video and its sidecars: the marker already names the destination.
    let target = dest.join("rec-a.mp4");
    move_take_with_sidecars(&take, &target, |from, to| {
        assert_eq!(fs::read_to_string(keep_marker_path(from)).unwrap(), to.to_string_lossy());
        fs::rename(from, to)
    })
    .unwrap();
    assert!(dest.join("rec-a.mic.wav").is_file() && !keep_marker_path(&take).exists());
    fs::rename(dest.join("rec-a.mic.wav"), &mic).unwrap();
    fs::rename(dest.join("rec-a.cam.json"), &cam).unwrap();
    fs::write(keep_marker_path(&take), target.to_string_lossy().as_bytes()).unwrap();
    assert!(is_kept_by_marker(&mic) && is_kept_by_marker(&cam), "the sweep spares them without the video");
    assert_eq!(rescue_marked_takes(&staging, &dest), 0);
    assert!(dest.join("rec-a.mic.wav").is_file() && dest.join("rec-a.cam.json").is_file());
    assert!(!keep_marker_path(&take).exists());
    // A destination on a drive that is away keeps the marker.
    fs::write(&mic, b"x").unwrap();
    fs::write(keep_marker_path(&take), dir.join("away").join("rec-a.mp4").to_string_lossy().as_bytes()).unwrap();
    rescue_marked_takes(&staging, &dest);
    assert!(keep_marker_path(&take).is_file() && mic.is_file());
    // A take that was on its way into the discard folder is not brought back.
    let gone = staging.join("rec-b.mp4");
    fs::write(&gone, b"x").unwrap();
    fs::write(keep_marker_path(&gone), trash.join("rec-b.mp4").to_string_lossy().as_bytes()).unwrap();
    // The empty claim of a move that never happened does not push the take to a second name.
    let claimed = staging.join("rec-c.mp4");
    fs::write(&claimed, b"x").unwrap();
    fs::write(dest.join("rec-c.mp4"), b"").unwrap();
    fs::write(keep_marker_path(&claimed), dest.join("rec-c.mp4").to_string_lossy().as_bytes()).unwrap();
    assert_eq!(rescue_marked_takes(&staging, &dest), 1);
    assert!(gone.is_file() && !keep_marker_path(&gone).exists() && !dest.join("rec-b.mp4").exists());
    assert!(dest.join("rec-c.mp4").is_file() && !dest.join("rec-c (2).mp4").exists());
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn an_avi_take_whose_sidecar_could_not_follow_stays_marked() {
    let dir = scratch_dir("keep", "avi");
    let staging = dir.join("recordings");
    let dest = dir.join("videos");
    let blocker = dest.join("rec-1.mic.wav");
    fs::create_dir_all(&staging).unwrap();
    fs::create_dir_all(blocker.join("in the way")).unwrap();
    let take = staging.join("rec-1.avi");
    let mic = staging.join("rec-1.mic.wav");
    fs::write(&take, b"video").unwrap();
    fs::write(&mic, b"sound").unwrap();
    let target = dest.join("rec-1.avi");
    let _ = move_take_with_sidecars(&take, &target, |from, to| fs::rename(from, to));
    assert!(target.is_file() && mic.is_file());
    let marker = keep_marker_path(&take);
    assert_eq!(fs::read_to_string(&marker).ok(), Some(target.to_string_lossy().into_owned()), "the sidecar is left without a marker");
    fs::remove_dir_all(&blocker).unwrap();
    rescue_marked_takes(&staging, &dest);
    assert!(blocker.is_file() && !mic.exists() && !marker.exists());
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn a_take_attached_in_an_unsaved_editor_is_kept_at_quit() {
    let _serial = SHOWN_TAKE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let dir = scratch_dir("keep", "editor");
    let staging = dir.join("recordings");
    fs::create_dir_all(&staging).unwrap();
    let take = staging.join("rec-a.mp4");
    fs::write(&take, b"x").unwrap();
    editor_holds(&staging, Some(take.to_string_lossy().to_string()), false, &Default::default());
    keep_undecided_takes(&staging);
    editor_holds(&staging, None, false, &Default::default());
    assert!(keep_marker_path(&take).is_file());
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn a_shown_take_is_marked_at_once_and_a_discarded_one_never_comes_back() {
    let _serial = SHOWN_TAKE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let dir = scratch_dir("keep", "shown");
    let staging = dir.join("recordings");
    let dest = dir.join("videos");
    fs::create_dir_all(&staging).unwrap();
    let raw = staging.join("rec-a.mp4");
    let converted = staging.join("rec-a.webm");
    fs::write(&raw, b"x").unwrap();
    fs::write(&converted, b"x").unwrap();
    let text = |p: &Path| p.to_string_lossy().to_string();
    show_pending_take(&staging, Some(text(&raw)));
    assert!(keep_marker_path(&raw).is_file(), "marked while the dialog is open");
    assert_eq!(rescue_marked_takes(&staging, &dest), 0, "the start-up move leaves the shown take");
    show_pending_take(&staging, Some(text(&converted)));
    assert!(!keep_marker_path(&raw).exists() && keep_marker_path(&converted).is_file());
    show_pending_take(&staging, None);
    assert!(keep_marker_path(&converted).is_file(), "the unload at a quit removes nothing");
    release_take(&staging, &text(&converted), None);
    assert!(!keep_marker_path(&converted).exists());
    fs::write(keep_marker_path(&raw), b"").unwrap();
    assert!(discard_recording_file_in(std::slice::from_ref(&staging), &dest, &raw).is_some());
    assert!(!keep_marker_path(&raw).exists());
    assert_eq!(source!("../../../ui/capture.js").matches("\"release_recording_take\"").count(), 2);
    assert!(source!("../ffmpeg.rs").contains("keep_marker_path(&dst)"), "a conversion carries the marker over");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn a_take_in_the_editor_is_marked_so_a_crash_does_not_lose_it() {
    let _serial = SHOWN_TAKE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let dir = scratch_dir("keep", "crash");
    let staging = dir.join("recordings");
    fs::create_dir_all(&staging).unwrap();
    let (take, other, saved) = (staging.join("rec-a.mp4"), staging.join("rec-b.mp4"), staging.join("rec-c.mp4"));
    for f in [&take, &other, &saved] {
        fs::write(f, b"x").unwrap();
    }
    let text = |p: &Path| Some(p.to_string_lossy().to_string());
    let none = std::collections::HashSet::new();
    // The dialog's release may land after the editor reported the file: the marker stays.
    show_pending_take(&staging, text(&take));
    editor_holds(&staging, text(&take), false, &none);
    release_take(&staging, &take.to_string_lossy(), None);
    assert!(keep_marker_path(&take).is_file(), "marked while the editor holds it");
    show_pending_take(&staging, None);
    // Replaced by another file: the earlier one is let go.
    editor_holds(&staging, text(&other), true, &none);
    assert!(!keep_marker_path(&take).exists() && keep_marker_path(&other).is_file());
    // The page going away leaves the marker.
    editor_holds(&staging, None, false, &none);
    assert!(keep_marker_path(&other).is_file());
    editor_holds(&staging, text(&other), false, &none);
    editor_holds(&staging, None, true, &none);
    assert!(!keep_marker_path(&other).exists(), "discarded");
    // A saved prompt already names it: nothing to keep.
    let named = std::collections::HashSet::from([pending_key(&saved.to_string_lossy())]);
    editor_holds(&staging, text(&saved), false, &named);
    assert!(!keep_marker_path(&saved).exists());
    editor_holds(&staging, None, true, &none);
    let session = source!("../../../ui/editorSession.js");
    assert!(session.contains("reportEditorFile(\"\", true)"));
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn marked_takes_wait_while_a_prompt_cannot_be_read() {
    let _serial = SHOWN_TAKE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let dir = scratch_dir("keep", "unreadable");
    let staging = dir.join("recordings");
    let dest = dir.join("videos");
    fs::create_dir_all(&staging).unwrap();
    fs::create_dir_all(&dest).unwrap();
    let take = staging.join("rec-a.mp4");
    fs::write(&take, b"x").unwrap();
    fs::write(keep_marker_path(&take), b"").unwrap();
    let none = std::collections::HashSet::new();
    assert_eq!(settle_marked_takes(&staging, &dest, &none, true, &mut |_, _| Ok(())), 0);
    assert!(take.is_file() && keep_marker_path(&take).is_file(), "waits for a start that reads every prompt");
    assert_eq!(settle_marked_takes(&staging, &dest, &none, false, &mut |_, _| Ok(())), 1);
    assert!(source!("../startup.rs").contains("settle_marked_takes(&staging, &rescue_to, &attached, unreadable, &mut follow)"));
    let _ = fs::remove_dir_all(&dir);
}

// A flush cannot be observed from here: its place is checked in the source, and a read-only take,
// whose copy cannot be opened for writing as it is, still moves.
#[test]
fn a_copy_is_on_the_drive_before_the_original_goes() {
    let dir = scratch_dir("keep", "flush");
    let (src, dst) = (dir.join("a.mp4"), dir.join("b.mp4"));
    fs::write(&src, b"video").unwrap();
    let mut readonly = fs::metadata(&src).unwrap().permissions();
    readonly.set_readonly(true);
    fs::set_permissions(&src, readonly).unwrap();
    let moved = copy_then_remove(&src, &dst);
    let kept_readonly = fs::metadata(&dst).map(|m| m.permissions().readonly()).unwrap_or(false);
    for f in [&src, &dst] {
        if let Ok(m) = fs::metadata(f) {
            let mut p = m.permissions();
            #[allow(clippy::permissions_set_readonly_false)]
            p.set_readonly(false);
            let _ = fs::set_permissions(f, p);
        }
    }
    // The original is removed despite its flag, as before.
    assert!(moved.is_ok() && kept_readonly && !src.exists(), "{moved:?}");
    let media = source!("../media_files.rs");
    assert!(media.contains("fs::copy(src, &temp).and_then(|_| flush_to_disk(&temp)).and_then(|_| fs::rename(&temp, dst))"));
    assert!(media.contains("f.sync_all()"));
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn saved_editor_work_follows_a_take_the_next_start_moves() {
    let dir = scratch_dir("keep", "follow");
    let staging = dir.join("recordings");
    let dest = dir.join("videos");
    fs::create_dir_all(&staging).unwrap();
    let take = staging.join("rec-a.mp4");
    fs::write(&take, b"video").unwrap();
    fs::write(keep_marker_path(&take), b"").unwrap();
    let meta = fs::metadata(&take).unwrap();
    let time = meta.modified().unwrap().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs() as i64;
    let conn = edit_state_test_conn();
    conn.execute("ALTER TABLE edit_state ADD COLUMN vetted TEXT", []).unwrap();
    let old = take.to_string_lossy().to_string();
    let ops = serde_json::json!({"v": 1, "ops": [{"tool": "clip", "path": old}]}).to_string();
    // A time one second off stands for a drive that rounds it.
    edit_state_write(&conn, "video", &old, 5, time - 1, "{\"v\":1}", 77).unwrap();
    crate::drafts::edit_state_write_vetted(&conn, "video", "E:/other.mp4", 1, 2, &ops, std::slice::from_ref(&old), 78).unwrap();

    // The first start ends between the move and the rows: nothing is swept, the marker stays.
    assert_eq!(rescue_marked_takes_following(&staging, &dest, &mut |_, _| Err("cut off".into())), 1);
    let moved = dest.join("rec-a.mp4");
    assert!(moved.is_file() && !take.exists() && keep_marker_path(&take).is_file());
    assert_eq!(crate::drafts::sweep_edit_state_conn(&conn, |p| p == "E:/" || p.ends_with("other.mp4") || crate::drafts::state_source_present(p), 0.0), 0);

    let mut follow = |from: &Path, to: &Path| crate::drafts::rebase_edit_state_file(&conn, from, to).map(|_| ());
    rescue_marked_takes_following(&staging, &dest, &mut follow);
    assert!(!keep_marker_path(&take).exists());
    let new = moved.to_string_lossy().to_string();
    assert_eq!(edit_state_read(&conn, "video", &new, 5, time).map(|r| r.1).as_deref(), Some("{\"v\":1}"));
    assert!(edit_state_read(&conn, "video", &old, 5, time - 1).is_none());
    let other = edit_state_read(&conn, "video", "E:/other.mp4", 1, 2).unwrap().1;
    let other: serde_json::Value = serde_json::from_str(&other).unwrap();
    assert_eq!(other["ops"][0]["path"], new.as_str());
    assert_eq!(crate::drafts::edit_state_vetted_read(&conn, "video", "E:/other.mp4"), Some(vec![new]));
    assert_eq!(crate::drafts::rebase_edit_state_file(&conn, &take, &moved), Ok(0), "a second run finds nothing");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn a_take_move_and_a_data_folder_move_never_run_together() {
    let _serial = SHOWN_TAKE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let dir = scratch_dir("keep", "datamove");
    let staging = dir.join("recordings");
    let dest = dir.join("videos");
    fs::create_dir_all(&staging).unwrap();
    let take = staging.join("rec-a.mp4");
    fs::write(&take, b"video").unwrap();
    fs::write(keep_marker_path(&take), b"").unwrap();
    let none = std::collections::HashSet::new();

    crate::snip::DATA_MOVE_BUSY.store(true, std::sync::atomic::Ordering::SeqCst);
    let moving = crate::snip::DataMoveGuard;
    assert_eq!(TakeMove::begin().err().as_deref(), Some("data-move-busy"));
    assert_eq!(take_moves_running(), 0, "a refused move is not counted");
    assert_eq!(settle_marked_takes(&staging, &dest, &none, false, &mut |_, _| Ok(())), 0);
    assert!(take.is_file() && keep_marker_path(&take).is_file(), "the rescue waits for the next start");
    drop(moving);

    // The folder move sees the rescue while it runs.
    let mut seen = 0;
    let mut follow = |_: &Path, _: &Path| {
        seen = take_moves_running();
        Ok::<(), String>(())
    };
    assert_eq!(settle_marked_takes(&staging, &dest, &none, false, &mut follow), 1);
    assert_eq!((seen, take_moves_running()), (1, 0));

    // The adoption claims the folder move first and then looks for takes on their way.
    let cmds = source!("../data_cmds.rs");
    let adoption = &cmds[cmds.find("fn takeover_apply(").unwrap()..];
    let claim = adoption.find("DATA_MOVE_BUSY.compare_exchange").unwrap();
    let look = adoption.find("take_moves_running() > 0").expect("looks for takes on their way");
    assert!(claim < look && look < adoption.find("copy_media_subdirs(").unwrap());
    let media = source!("../media_files.rs");
    for command in ["discard_recording_file", "discard_recording_parts"] {
        let body = media.split(&format!("fn {command}(")).nth(1).unwrap().split("\n}\n").next().unwrap();
        assert!(body.contains("TakeMove::begin()"), "{command} holds the move guard");
    }
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn a_take_whose_copy_already_arrived_is_not_stored_twice() {
    let dir = scratch_dir("keep", "arrived");
    let staging = dir.join("recordings");
    let dest = dir.join("videos");
    fs::create_dir_all(&staging).unwrap();
    fs::create_dir_all(&dest).unwrap();
    let take = staging.join("rec-a.mp4");
    let target = dest.join("rec-a.mp4");
    let note = |to: &Path| fs::write(keep_marker_path(&take), to.to_string_lossy().as_bytes()).unwrap();
    fs::write(&take, b"video").unwrap();
    fs::write(&target, b"video").unwrap();
    fs::write(take.with_extension("mic.wav"), b"mic").unwrap();
    note(&target);
    assert_eq!(rescue_marked_takes(&staging, &dest), 1);
    assert!(!take.exists() && !keep_marker_path(&take).exists());
    assert!(target.with_extension("mic.wav").is_file(), "the sidecar followed");
    assert_eq!(fs::read_dir(&dest).unwrap().count(), 2, "one video and its sidecar");
    // The same length with other bytes is another file: the take is stored beside it.
    fs::write(&take, b"other").unwrap();
    note(&target);
    assert_eq!(rescue_marked_takes(&staging, &dest), 1);
    assert_eq!(fs::read(&target).unwrap(), b"video");
    assert_eq!(fs::read_dir(&dest).unwrap().count(), 3);
    // A noted target that is the take itself never deletes it.
    fs::write(&take, b"own").unwrap();
    note(&take);
    assert_eq!(rescue_marked_takes(&staging, &dest), 1);
    assert_eq!(fs::read_dir(&dest).unwrap().count(), 4);
    let _ = fs::remove_dir_all(&dir);
}

// A copy under a name of the user's own that was cut short leaves no hidden partial file behind.
#[test]
fn the_rescue_removes_the_partial_copy_left_at_the_noted_place() {
    let dir = scratch_dir("keep", "partial");
    let staging = dir.join("recordings");
    let dest = dir.join("videos");
    let other = dir.join("other");
    for d in [&staging, &dest, &other] {
        fs::create_dir_all(d).unwrap();
    }
    let take = staging.join("rec-a.mp4");
    fs::write(&take, b"video").unwrap();
    let partial = other.join(".talk.mp4.moving");
    fs::write(&partial, b"vi").unwrap();
    fs::write(keep_marker_path(&take), other.join("talk.mp4").to_string_lossy().as_bytes()).unwrap();
    assert_eq!(rescue_marked_takes(&staging, &dest), 1);
    assert!(!partial.exists(), "the partial copy goes");
    assert!(dest.join("rec-a.mp4").is_file(), "the take is in the recordings folder");
    let _ = fs::remove_dir_all(&dir);
}

// "Save as" onto an older recording: its microphone track would be mixed into the new video.
#[test]
fn saving_over_a_recording_takes_its_old_side_files_along() {
    let dir = scratch_dir("takekeep", "save-over");
    fs::create_dir_all(&dir).unwrap();
    let write = |name: &str, text: &str| fs::write(dir.join(name), text).unwrap();
    let read = |name: &str| fs::read_to_string(dir.join(name)).ok();
    let gone = std::cell::RefCell::new(Vec::new());
    let recycle = |p: &Path| {
        gone.borrow_mut().push(p.file_name().unwrap().to_string_lossy().into_owned());
        fs::remove_file(p).map_err(|e| e.to_string())
    };
    let save = |from: &str, to: &str| save_take_over(&dir.join(from), &dir.join(to), |a, b| fs::rename(a, b), &recycle);
    let old = |stem: &str| {
        for ext in ["mp4", "mic.wav", KEYS_SIDECAR_EXT, CAM_SIDECAR_EXT] {
            write(&format!("{stem}.{ext}"), "old");
        }
    };

    // The new take brings a microphone track only: that one replaces the old, the others go.
    old("a");
    write("new.mp4", "new");
    write("new.mic.wav", "new");
    save("new.mp4", "a.mp4").unwrap();
    assert_eq!((read("a.mp4").as_deref(), read("a.mic.wav").as_deref()), (Some("new"), Some("new")));
    assert_eq!(*gone.borrow(), [format!("a.{KEYS_SIDECAR_EXT}"), format!("a.{CAM_SIDECAR_EXT}")]);
    gone.borrow_mut().clear();

    // A move that fails takes nothing away.
    old("b");
    assert!(save("missing.mp4", "b.mp4").is_err());
    // Another video of the same name still owns them.
    write("b.webm", "other");
    write("new.mp4", "new");
    save("new.mp4", "b.mp4").unwrap();
    // Saved onto itself, or beside side files without a recording that is replaced.
    old("c");
    save("c.mp4", "c.mp4").unwrap();
    write("d.mic.wav", "mine");
    write("new.mp4", "new");
    save("new.mp4", "d.mp4").unwrap();
    assert!(gone.borrow().is_empty(), "{:?}", gone.borrow());
    assert!(read("b.mic.wav").is_some() && read("c.mic.wav").is_some() && read("d.mic.wav").is_some());
    let _ = fs::remove_dir_all(&dir);
}
