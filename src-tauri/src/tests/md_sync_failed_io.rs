use super::*;
use super::md_sync_multi_common::*;

#[cfg(windows)]
#[test]
fn multi_a_read_that_failed_is_tried_again_not_taken_as_handled() {
    let rig = Rig::new();
    let id = rig.a.add("Shared", "start");
    rig.settle();
    rig.b.edit(&id, |p| p.text = "edited on B".into());
    rig.b.step(&rig.dir);
    let path = rig.dir.join(format!("{id}.md"));
    {
        let _held = hold_exclusively(&path);
        for _ in 0..3 {
            rig.tick(3);
            rig.a.poll(&rig.dir);
        }
        assert_eq!(rig.a.get(&id).unwrap().text, "start");
    }
    for _ in 0..3 {
        rig.tick(3);
        rig.a.poll(&rig.dir);
    }
    assert_eq!(rig.a.get(&id).unwrap().text, "edited on B", "the edit was never read once the file was free again");
}

#[cfg(windows)]
#[test]
fn multi_a_file_that_cannot_be_read_is_not_replaced_by_the_next_save() {
    let rig = Rig::new();
    let id = rig.a.add("Shared", "start");
    let other = rig.a.add("Other", "x");
    rig.settle();
    rig.b.edit(&id, |p| p.text = "edited on B".into());
    rig.b.step(&rig.dir);
    let path = rig.dir.join(format!("{id}.md"));
    {
        let _held = hold_unreadable(&path);
        rig.tick(3);
        rig.a.edit(&other, |p| p.text = "y".into());
        let failed = rig.a.flush(&rig.dir);
        assert!(failed >= 1, "a file that could not be read must be counted for a retry");
    }
    let on_disk = fs::read_to_string(&path).unwrap_or_default();
    assert!(on_disk.contains("edited on B"), "B's newer version was replaced without a look: {on_disk:?}");
    rig.settle();
    assert_eq!(rig.a.get(&id).unwrap().text, "edited on B");
    rig.assert_converged();
}

#[test]
fn multi_leaving_a_folder_keeps_a_file_edited_since_it_was_last_read() {
    let rig = Rig::new();
    let id = rig.a.add("Shared", "start");
    rig.settle();
    let path = rig.dir.join(format!("{id}.md"));
    // An editor saves the file; the poll has not looked at it yet.
    let edited = fs::read_to_string(&path).unwrap().replace("start", "edited in an editor, not imported yet");
    fs::write(&path, edited).unwrap();
    age_file(&path, 5);
    let data = sync_tmp_dir("multi-leave-data");
    let err = rig.a.run(|| sync_delete_dir(&rig.dir, &data)).expect_err("an unread edit must stop the delete");
    assert!(err.contains(&format!("{id}.md")), "the edited file is named: {err}");
    assert!(fs::read_to_string(&path).unwrap().contains("not imported yet"), "the edit was deleted unseen");
    let _ = fs::remove_dir_all(&data);
}

#[test]
fn multi_an_outside_edit_whose_copy_cannot_be_written_is_not_overwritten() {
    let rig = Rig::new();
    let id = rig.a.add("Plain", "before");
    rig.settle();
    let path = rig.dir.join(format!("{id}.md"));
    let text = fs::read_to_string(&path).unwrap().replace("before", "utf sixteen words");
    let mut bytes = vec![0xFF, 0xFE];
    bytes.extend(text.encode_utf16().flat_map(|u| u.to_le_bytes()));
    fs::write(&path, &bytes).unwrap();
    rig.tick(3);
    block_conflict_copies(&rig, &id);
    rig.a.edit(&id, |p| p.text = "changed in the app".into());
    let failed = rig.a.flush(&rig.dir);
    assert!(failed >= 1, "a write that skipped the file must be counted for a retry");
    assert_eq!(fs::read(&path).unwrap(), bytes, "the only copy of the outside edit was replaced");
}

#[test]
fn multi_switching_on_writes_even_while_the_first_read_still_holds_writes_back() {
    let rig = Rig::new();
    let id = rig.a.add("Shared", "start");
    rig.a.state.booting.store(true, Ordering::SeqCst);
    let failed = rig.a.activate(&rig.dir);
    assert_eq!(failed, 0, "an activation was reported as a failed write because of the hold meant for the background writer");
    assert!(rig.dir.join(format!("{id}.md")).exists());
    let prompts = rig.a.lock().prompts.clone();
    let settings = rig.a.lock().settings.clone();
    let queued = rig.a.run(|| sync_write_all_core(&rig.dir, &prompts, &settings, &|_| true, &|| true, &|_, _, _| {}));
    assert_eq!(queued, 1, "the background writer must still wait for the first read");
}

#[test]
fn multi_the_activation_hold_ends_only_what_it_raised() {
    let rig = Rig::new();
    let booting = &rig.a.state.booting;
    booting.store(false, Ordering::SeqCst);
    rig.a.run(|| {
        let hold = sync_hold_writes_for_activation();
        assert!(booting.load(Ordering::SeqCst), "writes are not held back during the switch-on");
        drop(hold);
        assert!(!booting.load(Ordering::SeqCst), "the hold stayed on after the switch-on");
        booting.store(true, Ordering::SeqCst);
        drop(sync_hold_writes_for_activation());
        assert!(booting.load(Ordering::SeqCst), "the hold ended the first read's own hold");
    });
}

#[test]
fn multi_the_flag_is_set_only_after_writes_are_held_back_and_released_before_the_poll_starts() {
    let src = include_str!("../settings_cmds.rs").replace("\r\n", "\n");
    let at = |needle: &str| src.find(needle).unwrap_or_else(|| panic!("settings_cmds.rs lost `{needle}`"));
    let hold = at("sync_hold_writes_for_activation");
    let flag = at("store.settings.ui_flags.insert(key.clone(), enabled)");
    let release = at("drop(sync_hold)");
    let poll = at("start_sync_poll(app.clone())");
    assert!(hold < flag, "a save between the flag and the hold queues a write over a folder not read yet");
    assert!(flag < release && release < poll, "the hold must end after the activation and before the poll's own");
}

#[test]
fn multi_a_queued_write_leaves_a_folder_that_was_switched_away_from() {
    let rig = Rig::new();
    let id = rig.a.add("Shared", "start");
    let prompts = rig.a.lock().prompts.clone();
    let settings = rig.a.lock().settings.clone();
    let gone = sync_tmp_dir("multi-switched-away");
    let written = rig.a.run(|| sync_write_all_now_core(&gone, &prompts, &settings, &|_| true, &|| false, &|_, _, _| {}));
    assert_eq!(written, 0);
    assert!(!gone.join(format!("{id}.md")).exists(), "a write for the old folder landed after the switch");
    let again = rig.a.run(|| sync_write_all_now_core(&gone, &prompts, &settings, &|_| true, &|| true, &|_, _, _| {}));
    assert_eq!(again, 0);
    assert!(gone.join(format!("{id}.md")).exists(), "the current folder was not written");
    let _ = fs::remove_dir_all(&gone);
}

#[test]
fn multi_the_folder_switch_deletes_the_old_folder_under_the_run_lock() {
    let src = include_str!("../md_sync.rs").replace("\r\n", "\n");
    let body = &src[src.find("pub(crate) fn set_sync_dir(").expect("set_sync_dir")..];
    let lock = body.find("sync_run_lock()").expect("set_sync_dir takes the run lock");
    let delete = body.find("sync_delete_dir(&old").expect("set_sync_dir deletes the old folder");
    assert!(lock < delete, "a write queued for the old folder can run between the delete and its own check");
}

#[cfg(windows)]
#[test]
fn multi_a_folder_that_cannot_take_new_files_is_still_read() {
    let rig = Rig::new();
    let id = rig.b.add("From the share", "handed out");
    rig.b.step(&rig.dir);
    rig.settle();
    let late = rig.b.add("Added later", "second");
    rig.b.step(&rig.dir);
    let _locked = ReadOnlyFolder::new(&rig.dir);
    rig.tick(3);
    for _ in 0..3 {
        rig.tick(3);
        rig.a.poll(&rig.dir);
    }
    assert!(rig.a.get(&late).is_some(), "nothing was imported from a folder that is read-only for this user");
    assert!(rig.a.get(&id).is_some());
}

#[test]
fn multi_the_poll_reads_the_folder_on_a_blocking_thread() {
    let src = include_str!("../md_sync_activate.rs").replace("\r\n", "\n");
    let body = &src[src.find("pub(crate) fn start_sync_poll(").expect("start_sync_poll")..];
    let call = body.find("sync_poll_once(&app2)").expect("the loop runs a poll round");
    let before = &body[..call];
    assert!(
        before.rfind("spawn_blocking").is_some_and(|at| call - at < 200),
        "a poll round that waits on an unreachable share would hold an async worker"
    );
    assert!(!body.contains("            sync_poll_once(&app);"), "a poll round runs directly in the async task");
}

#[test]
fn the_folder_check_never_waits_on_a_busy_store() {
    let mut settings = Settings::default();
    settings.ui_flags.insert("promptSync".to_string(), true);
    let store = Store { prompts: Vec::new(), trash: Vec::new(), settings, prompts_locked: false, search_index: Default::default(), written: Default::default() };
    let db = std::sync::Arc::new(Mutex::new(store));
    let dir = PathBuf::from("sync-dir");
    assert!(sync_target_current_in(&db, &dir, |_| PathBuf::from("sync-dir")));
    assert!(!sync_target_current_in(&db, &dir, |_| PathBuf::from("other-dir")));
    // Held by a long operation (a takeover copy): the writer holding SYNC_RUN must not queue behind it.
    let held = db.lock().unwrap();
    let (tx, rx) = std::sync::mpsc::channel();
    let (db2, dir2) = (db.clone(), dir.clone());
    std::thread::spawn(move || {
        let _ = tx.send(sync_target_current_in(&db2, &dir2, |_| PathBuf::from("other-dir")));
    });
    let answer = rx.recv_timeout(std::time::Duration::from_secs(5));
    drop(held);
    assert_eq!(answer, Ok(true), "a busy store counts as unchanged instead of blocking");
}

// The sync folder is the user's: a huge file under a prompt's name is never loaded whole, never
// replaced, and counts as a failed write for a retry.
#[test]
fn a_synced_file_past_the_size_cap_is_left_untouched_and_counted_failed() {
    let dir = sync_tmp_dir("oversize");
    let mut a = sync_test_prompt();
    a.id = "a".into();
    let path = dir.join("a.md");
    let big = vec![b'x'; MAX_SYNC_MD_BYTES as usize + 1];
    fs::write(&path, &big).unwrap();
    let failed = sync_write_dir(&dir, &[a], &Settings::default());
    assert_eq!(failed, 1, "an unreadable-size file is counted for a retry");
    assert_eq!(fs::metadata(&path).unwrap().len(), big.len() as u64, "the file must not be replaced");
    let _ = fs::remove_dir_all(&dir);
}

// Sets the modification time of a read-only file, as a cloud client does when it only
// touches a file: the attribute goes for the moment of the change.
fn touch_read_only(path: &Path, secs: u64) {
    let set = |readonly: bool| {
        let mut perms = fs::metadata(path).unwrap().permissions();
        perms.set_readonly(readonly);
        fs::set_permissions(path, perms).unwrap();
    };
    set(false);
    age_file(path, secs);
    set(true);
}

#[cfg(windows)]
#[test]
fn multi_a_touched_file_is_not_imported_over_an_edit_still_to_be_written() {
    let rig = Rig::new();
    let id = rig.a.add("Shared", "start");
    rig.settle();
    let path = rig.dir.join(format!("{id}.md"));
    let mut perms = fs::metadata(&path).unwrap().permissions();
    perms.set_readonly(true);
    fs::set_permissions(&path, perms.clone()).unwrap();
    rig.a.edit(&id, |p| p.text = "edited in the app".into());
    assert!(rig.a.flush(&rig.dir) > 0, "a read-only file cannot be replaced");
    rig.a.dirty.store(false, Ordering::SeqCst); // the retries are used up
    touch_read_only(&path, 60);
    for _ in 0..2 {
        rig.tick(3);
        rig.a.step(&rig.dir);
    }
    assert_eq!(rig.a.get(&id).unwrap().text, "edited in the app", "the touched file replaced the newer edit");
    #[allow(clippy::permissions_set_readonly_false)]
    perms.set_readonly(false);
    fs::set_permissions(&path, perms).unwrap();
    rig.settle();
    assert!(fs::read_to_string(&path).unwrap().contains("edited in the app"), "the edit is no longer due");
    rig.assert_converged();
}
