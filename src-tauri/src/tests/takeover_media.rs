use super::*;
use super::data_lock_common::DDLOCK_TEST_LOCK;

macro_rules! source {
    ($path:literal) => {
        include_str!($path).replace("\r\n", "\n")
    };
}

// An installed library with one attachment and one recording, and the folder that adopts it.
fn installed_and_portable(tag: &str) -> (PathBuf, PathBuf) {
    let root = scratch_dir("takeover", tag);
    let (src, dst) = (root.join("installed"), root.join("portable"));
    fs::create_dir_all(&src).unwrap();
    fs::create_dir_all(&dst).unwrap();
    Connection::open(src.join("data.db")).unwrap().execute_batch("CREATE TABLE t(x)").unwrap();
    touch(&src.join("files").join("a.png"));
    touch(&src.join("recordings").join("rec-1.mp4"));
    (src, dst)
}

#[test]
fn an_adopted_library_brings_its_attachments_and_points_at_them() {
    let (src, dst) = installed_and_portable("media");
    let mut landed = false;
    copy_media_subdirs(&src, &dst).unwrap();
    copy_live_store_files(&src, &dst, &mut landed).unwrap();
    let file = src.join("files").join("a.png").to_string_lossy().to_string();
    let take = src.join("recordings").join("rec-1.mp4").to_string_lossy().to_string();
    let mut prompts = vec![Prompt { file_path: file, icon_path: take, ..Default::default() }];
    rebase_store_media(&mut prompts, &mut [], &mut Settings::default(), &src, &dst);
    for path in [&prompts[0].file_path, &prompts[0].icon_path] {
        assert!(Path::new(path).starts_with(&dst) && Path::new(path).is_file(), "{path}");
    }
}

#[test]
fn a_failed_attachment_copy_leaves_the_current_library_as_it_was() {
    let (src, dst) = installed_and_portable("fail");
    fs::write(dst.join("data.db"), b"current").unwrap();
    fs::create_dir_all(dst.join("files")).unwrap();
    fs::write(dst.join("files").join("a.png"), b"other content").unwrap();
    assert!(copy_media_subdirs(&src, &dst).is_err());
    assert_eq!(fs::read(dst.join("data.db")).unwrap(), b"current");
    assert_eq!(fs::read(dst.join("files").join("a.png")).unwrap(), b"other content");
}

#[test]
fn every_command_that_replaces_the_store_rearms_what_reads_it() {
    let takeover = source!("../data_cmds.rs");
    let body = takeover.split("pub(crate) fn takeover_apply").nth(1).unwrap().split("\n}\n").next().unwrap();
    let steps = ["copy_media_subdirs(", "copy_then_swap(", "*store = fresh", "rebase_live_store_media(", "rebase_edit_state(", "apply_capture_tools_state(&app)", "refresh_after_store_swap(&app)"];
    let at: Vec<usize> = steps.iter().map(|s| body.find(s).unwrap_or_else(|| panic!("takeover misses {s}"))).collect();
    assert!(at.windows(2).all(|w| w[0] < w[1]), "{at:?}");
    let moved = source!("../snip_data_move.rs");
    let adopted = moved.split("if adopted {\n        // The folder already held").nth(1).unwrap().split("\n    }\n").next().unwrap();
    assert!(adopted.contains("apply_capture_tools_state(app)") && adopted.contains("refresh_after_store_swap(app)"));
}

#[test]
fn a_copy_is_flushed_to_disk_before_it_gets_its_name() {
    let moved = source!("../snip_data_move.rs");
    let body = body_of(&moved, "fn copy_file_atomic");
    let flush = body.find("flush_to_disk(").expect("no flush");
    assert!(flush < body.find("fs::rename(").unwrap());
    assert!(body_of(&moved, "fn flush_to_disk").contains("sync_all()"));
    let (src, dst) = installed_and_portable("readonly");
    let file = src.join("files").join("a.png");
    let mut perms = fs::metadata(&file).unwrap().permissions();
    perms.set_readonly(true);
    fs::set_permissions(&file, perms).unwrap();
    copy_media_subdirs(&src, &dst).unwrap();
    assert!(fs::metadata(dst.join("files").join("a.png")).unwrap().permissions().readonly());
}

fn body_of<'a>(source: &'a str, head: &str) -> &'a str {
    source.split(head).nth(1).unwrap_or_else(|| panic!("{head} is gone")).split("\n}\n").next().unwrap()
}

#[test]
fn a_failed_attachment_copy_takes_back_only_what_it_placed() {
    let (src, dst) = installed_and_portable("undo");
    touch(&dst.join("files").join("kept.png"));
    fs::create_dir_all(dst.join("recordings")).unwrap();
    fs::write(dst.join("recordings").join("rec-1.mp4"), b"other content").unwrap();
    assert!(copy_media_subdirs(&src, &dst).is_err());
    assert!(!dst.join("files").join("a.png").exists(), "what the attempt placed is taken back");
    assert!(dst.join("files").join("kept.png").is_file());
    assert_eq!(fs::read(dst.join("recordings").join("rec-1.mp4")).unwrap(), b"other content");
}

#[test]
fn a_retry_after_a_later_failure_takes_the_finished_recording() {
    let (src, dst) = installed_and_portable("retry");
    touch(&dst.join("files").join("a.png"));
    let placed = copy_media_subdirs(&src, &dst).unwrap();
    remove_placed_media(&placed);
    assert!(dst.join("files").join("a.png").is_file(), "a file that was there before stays");
    assert!(!dst.join("recordings").exists());
    fs::write(src.join("recordings").join("rec-1.mp4"), b"the finished, longer take").unwrap();
    copy_media_subdirs(&src, &dst).unwrap();
}

#[test]
fn a_move_that_cannot_write_its_pointer_takes_the_attachments_back() {
    // The move sets the remembered old folder, one global for all tests.
    let _serial = DDLOCK_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let (current, new) = installed_and_portable("pointer");
    let pointer = current.parent().unwrap().join("pointer");
    fs::create_dir_all(pointer.join("datapath")).unwrap();
    let moved = move_store_dir(&current, &new, &pointer, &mut || Ok(()), &mut |_| {}, &mut || Ok(()));
    assert!(moved.is_err());
    assert!(!new.join("files").join("a.png").exists());
}

#[test]
fn an_adoption_copies_the_attachments_without_holding_the_store() {
    let takeover = source!("../data_cmds.rs");
    let body = body_of(&takeover, "pub(crate) fn takeover_apply");
    let copy = body.find("copy_media_subdirs(").unwrap();
    assert!(copy < body.find("let mut store = lock(&state);").unwrap());
    assert!(body.find("DATA_MOVE_IN_PROGRESS.store(true").expect("saves are refused during the copy") < copy);
    assert!(body.contains("remove_placed_media(&media)"), "a later failure takes the attachments back");
}

#[test]
fn an_adoption_with_paths_left_behind_says_so_and_stays_undecided() {
    let takeover = source!("../data_cmds.rs");
    let body = body_of(&takeover, "pub(crate) fn takeover_apply");
    assert!(body.contains("kept = Some("), "the old folder is not carried out");
    assert!(body.contains("remember && kept.is_none()"), "the answer is recorded although the old folder is needed");
    assert!(body.trim_end().ends_with("Ok(kept)"));
}

#[test]
fn an_adoption_brings_files_added_during_the_copy_before_it_changes_paths() {
    let (src, dst) = installed_and_portable("late");
    copy_media_subdirs(&src, &dst).unwrap();
    touch(&src.join("files").join("late.png"));
    let mut seen = false;
    late_media_then_paths(&src, &dst, || {
        seen = dst.join("files").join("late.png").is_file();
        Ok(())
    })
    .unwrap();
    assert!(seen, "the late file is here when the paths change");
    // A late copy that fails leaves the paths alone.
    fs::create_dir_all(dst.join("files").join("blocked.png")).unwrap();
    touch(&src.join("files").join("blocked.png"));
    let mut changed = false;
    let failed = late_media_then_paths(&src, &dst, || {
        changed = true;
        Ok(())
    });
    assert!(failed.is_err() && !changed);
    let takeover = source!("../data_cmds.rs");
    let body = body_of(&takeover, "pub(crate) fn takeover_apply");
    assert!(body.find("copy_then_swap(").unwrap() < body.find("late_media_then_paths(&src, &dir,").expect("late pass"));
}

// A store file after data.db cannot be copied (a folder sits where its temp file goes): data.db
// has landed by then, so the store is reloaded from it, without the old write-ahead files.
#[test]
fn a_half_failed_takeover_copy_still_reloads_what_landed() {
    let (src, dst) = installed_and_portable("halfway");
    let rows = vec![Prompt { text: "kept".to_string(), ..Default::default() }];
    fs::write(src.join("prompts.json"), serde_json::to_string(&rows).unwrap()).unwrap();
    fs::create_dir_all(dst.join("prompts.json.copying")).unwrap();
    // The empty library's own database and write-ahead files.
    Connection::open(dst.join("data.db")).unwrap().execute_batch("CREATE TABLE own(x)").unwrap();
    fs::write(dst.join("data.db-wal"), b"").unwrap();
    fs::write(dst.join("data.db-shm"), b"stale").unwrap();
    let media = copy_media_subdirs(&src, &dst).unwrap();

    let mut reloaded = false;
    let (copied, swapped) = copy_then_swap(&src, &dst, &media, || {
        reloaded = true;
        assert!(!dst.join("data.db-wal").exists() && !dst.join("data.db-shm").exists());
    });
    assert!(copied.is_err(), "the second store file cannot arrive");
    assert!(swapped && reloaded, "what landed must be reloaded");
    assert!(media.iter().all(|f| f.exists()), "the adopted rows name these files");
}

// A copy that brings no database changes nothing and takes the attachments back.
#[test]
fn a_takeover_copy_that_brings_nothing_reloads_nothing() {
    let (src, dst) = installed_and_portable("nothing");
    fs::write(src.join("data.db"), b"not a database").unwrap();
    let media = copy_media_subdirs(&src, &dst).unwrap();
    assert!(!media.is_empty());

    let (copied, swapped) = copy_then_swap(&src, &dst, &media, || panic!("nothing arrived"));
    assert!(copied.is_err() && !swapped);
    assert!(media.iter().all(|f| !f.exists()));
}
