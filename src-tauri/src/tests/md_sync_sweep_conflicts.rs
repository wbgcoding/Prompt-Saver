use super::*;
use super::md_sync_common::*;

#[test]
fn sync_default_folder_is_named_after_the_brand_not_a_fixed_word() {
    // Fed a different slug it must produce that slug's folder: a hard-written
    // name would come out the same for every brand and fail right here.
    assert_eq!(sync_dir_leaf("other-brand"), "other-brand-sync");
    assert!(sync_dir_leaf(brand::SLUG).starts_with(brand::SLUG));
}

#[test]
fn sync_sweep_leaves_a_users_own_copy_of_one_of_our_files() {
    let dir = sync_tmp_dir("sweep-copy");
    write_ours(&dir, "p1.md", "kept, still in the library");
    // A copy the user made by hand. It carries our header (it is a copy of our
    // file), but its name could never be a prompt id, so it is not an orphan of
    // ours, and deleting it would destroy a file the user put there deliberately.
    write_ours(&dir, "p1 - Copy.md", "the user's own copy");
    write_ours(&dir, "gone.md", "belongs to a prompt that no longer exists");
    let wanted: std::collections::HashSet<String> = ["p1.md".to_string()].into_iter().collect();
    sync_known_note(&dir.join("p1 - Copy.md"));
    sync_known_note(&dir.join("gone.md"));
    sync_seen_record_own_write(&dir.join("p1 - Copy.md"));
    sync_seen_record_own_write(&dir.join("gone.md"));
    sync_sweep_orphans(&dir, &wanted);
    assert!(dir.join("p1.md").exists(), "a live prompt's file stays");
    assert!(dir.join("p1 - Copy.md").exists(), "a name this app could never have written is never swept");
    assert!(!dir.join("gone.md").exists(), "a real orphan of ours is still cleaned up");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn sync_sweep_leaves_a_users_own_deleted_file_of_any_age() {
    let dir = sync_tmp_dir("sweep-own-deleted");
    let month = Duration::from_secs(31 * 86400);
    for (name, text) in [("notes.deleted", "my list"), ("empty.deleted", ""), ("gone.deleted", "1")] {
        let path = dir.join(name);
        fs::write(&path, text).unwrap();
        backdate(&path, month);
    }
    // The timed marker also needs this machine to have seen it that long ago.
    let seen_at = sync_now_secs() - month.as_secs();
    sync_state().tomb_seen.lock().unwrap().insert(sync_seen_key(&dir.join("gone.deleted")), ("1".to_string(), seen_at));
    sync_sweep_orphans(&dir, &std::collections::HashSet::new());
    assert!(dir.join("notes.deleted").exists(), "a file with the user's own text is not a delete marker");
    assert!(!dir.join("empty.deleted").exists(), "an old empty marker goes");
    assert!(!dir.join("gone.deleted").exists(), "an old timed marker goes");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn sync_poll_never_writes_a_files_plaintext_into_a_confidential_prompt() {
    let mut secret = sync_test_prompt();
    secret.secret = true;
    secret.text = "CIPHERTEXT".into();
    let mut plain = sync_test_prompt();
    plain.text = "plaintext from another machine".into();
    let content = prompt_to_md(&plain, &SyncPlacement::default());
    let mut store = sync_apply_store(vec![secret], Vec::new());
    let (changed, _) = sync_apply(&mut store, "p1", content, false);
    assert!(!changed);
    assert_eq!(store.prompts[0].text, "CIPHERTEXT");
    assert!(store.prompts[0].secret);
}

#[test]
fn sync_write_leaves_a_file_the_app_has_never_known() {
    let dir = sync_tmp_dir("foreign-file");
    write_ours(&dir, "foreign.md", "another machine's prompt, not imported yet");
    let mut keep = sync_test_prompt();
    keep.id = "mine".into();
    sync_write_dir(&dir, &[keep], &Settings::default());
    assert!(dir.join("foreign.md").exists(), "a file the app never knew must survive the sweep");
    assert!(dir.join("mine.md").exists());
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn sync_write_still_sweeps_the_file_of_a_prompt_that_was_deleted() {
    let dir = sync_tmp_dir("deleted-file");
    let mut a = sync_test_prompt();
    a.id = "a".into();
    let mut b = sync_test_prompt();
    b.id = "b".into();
    sync_write_dir(&dir, &[a.clone(), b], &Settings::default());
    assert!(dir.join("b.md").exists());
    sync_write_dir(&dir, &[a], &Settings::default());
    assert!(!dir.join("b.md").exists(), "a deleted prompt takes its own file along");
    assert!(dir.join("a.md").exists());
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn sync_write_keeps_a_conflict_copy_of_an_edit_the_poll_noted_but_not_read() {
    let dir = sync_tmp_dir("unread-edit");
    let path = dir.join("p1.md");
    let mut edited = sync_test_prompt();
    edited.text = "edited outside the app".into();
    fs::write(&path, prompt_to_md(&edited, &SyncPlacement::default())).unwrap();
    // The poll has seen this stamp (Settle) but has not read the file yet.
    let stamp = sync_stamp_of(&path).unwrap();
    sync_seen_lock().insert(sync_seen_key(&path), SyncSeen { stamp, handled: false, hash: 0 });
    let mut app_side = sync_test_prompt();
    app_side.text = "changed inside the app".into();
    sync_write_dir(&dir, &[app_side], &Settings::default());
    let copies = fs::read_dir(&dir)
        .unwrap()
        .flatten()
        .filter(|e| e.file_name().to_string_lossy().starts_with("p1.conflict-"))
        .count();
    assert_eq!(copies, 1, "the unread outside edit must be kept as a conflict copy");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn sync_write_copies_an_undecodable_outside_edit_byte_for_byte() {
    let mut edited = sync_test_prompt();
    edited.text = "edited outside the app".into();
    let md = prompt_to_md(&edited, &SyncPlacement::default());
    let mut utf16 = vec![0xFFu8, 0xFE];
    for u in md.encode_utf16() {
        utf16.extend_from_slice(&u.to_le_bytes());
    }
    let mut ansi = md.clone().into_bytes();
    ansi.extend_from_slice(b"caf");
    ansi.push(0xE4);
    ansi.push(b'\n');
    // (tag, bytes, the poll already marked the stamp handled)
    for (tag, bytes, handled) in [("utf16", utf16, false), ("ansi", ansi, true)] {
        let dir = sync_tmp_dir(tag);
        let path = dir.join("p1.md");
        fs::write(&path, &bytes).unwrap();
        let stamp = sync_stamp_of(&path).unwrap();
        sync_seen_lock().insert(sync_seen_key(&path), SyncSeen { stamp, handled, hash: 0 });
        let mut app_side = sync_test_prompt();
        app_side.text = "changed inside the app".into();
        sync_write_dir(&dir, &[app_side], &Settings::default());
        let copies: Vec<_> = fs::read_dir(&dir)
            .unwrap()
            .flatten()
            .filter(|e| e.file_name().to_string_lossy().starts_with("p1.conflict-"))
            .collect();
        assert_eq!(copies.len(), 1, "{tag}: the outside edit must be kept as a conflict copy");
        assert_eq!(fs::read(copies[0].path()).unwrap(), bytes, "{tag}: the copy must be byte-identical");
        let _ = fs::remove_dir_all(&dir);
    }
}

#[test]
fn conflict_copies_in_the_same_second_never_overwrite_each_other() {
    let dir = sync_tmp_dir("conflict-names");
    let a = sync_write_conflict_copy(&dir, "p1", "", b"one").unwrap();
    let b = sync_write_conflict_copy(&dir, "p1", "", b"two").unwrap();
    let c = sync_write_conflict_copy(&dir, "p1", "-late", b"three").unwrap();
    let d = sync_write_conflict_copy(&dir, "p1", "-late", b"four").unwrap();
    let all = [&a, &b, &c, &d];
    for (i, x) in all.iter().enumerate() {
        for y in &all[i + 1..] {
            assert_ne!(x, y);
        }
    }
    assert_eq!(fs::read(&a).unwrap(), b"one");
    assert_eq!(fs::read(&b).unwrap(), b"two");
    assert_eq!(fs::read(&d).unwrap(), b"four");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn sync_startup_seed_keeps_an_edit_made_while_the_app_was_closed() {
    let dir = sync_tmp_dir("startup-seed");
    let mut stored = sync_test_prompt();
    stored.text = "the text this library holds".into();
    let mut other = sync_test_prompt();
    other.id = "p2".into();
    other.text = "ends with a newline\n".into();
    other.notes = "two\nlines".into();
    // p1 was edited by hand while the app was closed; p2 is an older build's file.
    let mut hand = stored.clone();
    hand.text = "typed by hand in the editor".into();
    fs::write(dir.join("p1.md"), prompt_to_md(&hand, &SyncPlacement::default())).unwrap();
    fs::write(dir.join("p2.md"), sync_legacy_md(&other)).unwrap();
    sync_seed_seen(&dir, &[stored.clone(), other.clone()], &Settings::default());
    let mut edited = stored.clone();
    edited.text = "changed inside the app".into();
    let mut edited2 = other.clone();
    edited2.text = "changed inside the app too".into();
    sync_write_dir(&dir, &[edited, edited2], &Settings::default());
    assert_eq!(sync_conflict_copies(&dir, "p1"), 1, "the hand edit must survive as a copy");
    assert_eq!(sync_conflict_copies(&dir, "p2"), 0, "a file matching the stored prompt needs no copy");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn sync_first_write_into_a_folder_keeps_a_differing_file_and_not_a_matching_one() {
    let dir = sync_tmp_dir("activation");
    let mut stored = sync_test_prompt();
    stored.text = "the text this library holds".into();
    let mut other = stored.clone();
    other.id = "p2".into();
    other.text = "ends with a newline\n".into();
    other.notes = "two\nlines".into();
    let mut foreign = stored.clone();
    foreign.text = "another machine's version".into();
    fs::write(dir.join("p1.md"), prompt_to_md(&foreign, &SyncPlacement::default())).unwrap();
    fs::write(dir.join("p2.md"), sync_legacy_md(&other)).unwrap();
    // No seed, no SYNC_SEEN entry: activation, or a switch to a folder with files.
    sync_write_dir(&dir, &[stored, other], &Settings::default());
    assert_eq!(sync_conflict_copies(&dir, "p1"), 1, "a differing file must be kept as a copy");
    assert_eq!(sync_conflict_copies(&dir, "p2"), 0, "a file in an older format of the same prompt is no conflict");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn sync_write_keeps_a_copy_of_a_file_that_arrived_while_its_prompt_was_trashed() {
    let dir = sync_tmp_dir("trash-restore");
    let path = dir.join("p1.md");
    let mut theirs = sync_test_prompt();
    theirs.text = "written by another machine meanwhile".into();
    fs::write(&path, prompt_to_md(&theirs, &SyncPlacement::default())).unwrap();
    // The poll saw it and skipped the trashed id: handled, but never known.
    let stamp = sync_stamp_of(&path).unwrap();
    sync_seen_lock().insert(sync_seen_key(&path), SyncSeen { stamp, handled: true, hash: 0 });
    sync_known_lock().remove(&sync_seen_key(&path));
    let mut restored = sync_test_prompt();
    restored.text = "the restored prompt".into();
    sync_write_dir(&dir, &[restored], &Settings::default());
    assert_eq!(sync_conflict_copies(&dir, "p1"), 1, "restoring must not overwrite the newer file silently");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn sync_sweep_leaves_a_file_with_an_edit_not_read_yet() {
    let dir = sync_tmp_dir("sweep-unread");
    let mut a = sync_test_prompt();
    a.id = "a".into();
    let mut b = sync_test_prompt();
    b.id = "b".into();
    sync_write_dir(&dir, &[a.clone(), b.clone()], &Settings::default());
    // An outside edit lands on b.md; the poll has noted its stamp, not read it.
    let path = dir.join("b.md");
    let mut edited = b.clone();
    edited.text = "edited outside the app".into();
    fs::write(&path, prompt_to_md(&edited, &SyncPlacement::default())).unwrap();
    let stamp = sync_stamp_of(&path).unwrap();
    sync_seen_lock().insert(sync_seen_key(&path), SyncSeen { stamp, handled: false, hash: 0 });
    sync_write_dir(&dir, &[a], &Settings::default());
    assert!(path.exists(), "an edit nobody has read must not be swept");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn sync_sweep_spares_a_file_whose_prompt_came_back_meanwhile() {
    let dir = sync_tmp_dir("sweep-live");
    let mut a = sync_test_prompt();
    a.id = "a".into();
    let mut b = sync_test_prompt();
    b.id = "b".into();
    sync_write_dir(&dir, &[a.clone(), b], &Settings::default());
    // A stale snapshot without b, while the library holds b by now (imported).
    sync_write_dir_checked(&dir, &[a], &Settings::default(), &|id| id == "b");
    assert!(dir.join("b.md").exists(), "a file whose prompt is live again must not be swept");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn sync_sweep_removes_the_file_of_an_entry_that_became_confidential() {
    let dir = sync_tmp_dir("sweep-secret");
    let mut a = sync_test_prompt();
    a.id = "a".into();
    let mut b = sync_test_prompt();
    b.id = "b".into();
    sync_write_dir(&dir, &[a.clone(), b.clone()], &Settings::default());
    assert!(dir.join("b.md").exists());
    b.secret = true;
    let library = vec![a.clone(), b];
    sync_write_dir_checked(&dir, &[a], &Settings::default(), &|id| sync_id_is_live(&library, id));
    assert!(!dir.join("b.md").exists(), "the plaintext file of a now confidential entry must go");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn sync_write_ignores_a_touch_that_left_the_bytes_alone() {
    let dir = sync_tmp_dir("touch-only");
    let path = dir.join("p1.md");
    let first = sync_test_prompt();
    sync_write_dir(&dir, std::slice::from_ref(&first), &Settings::default());
    // A cloud client re-touches the file: same bytes, newer modification time.
    let bytes = fs::read(&path).unwrap();
    let f = fs::OpenOptions::new().write(true).open(&path).unwrap();
    f.set_modified(std::time::SystemTime::now() + Duration::from_secs(30)).unwrap();
    drop(f);
    assert_eq!(fs::read(&path).unwrap(), bytes);
    let mut edited = first;
    edited.text = "changed inside the app".into();
    sync_write_dir(&dir, &[edited], &Settings::default());
    assert_eq!(sync_conflict_copies(&dir, "p1"), 0, "the app's own earlier content is no outside edit");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn sync_write_ignores_a_touch_the_scan_has_settled() {
    let dir = sync_tmp_dir("touch-scan");
    let path = dir.join("p1.md");
    let first = sync_test_prompt();
    sync_write_dir(&dir, std::slice::from_ref(&first), &Settings::default());
    let bytes = fs::read(&path).unwrap();
    let f = fs::OpenOptions::new().write(true).open(&path).unwrap();
    f.set_modified(std::time::SystemTime::now() + Duration::from_secs(30)).unwrap();
    drop(f);
    // The poll sees the new stamp (settle round) before the app saves its next edit.
    let (to_read, _, _) = sync_scan_folder(&dir).unwrap();
    assert!(to_read.is_empty());
    assert_eq!(fs::read(&path).unwrap(), bytes);
    let mut edited = first;
    edited.text = "changed inside the app".into();
    sync_write_dir(&dir, &[edited], &Settings::default());
    assert_eq!(sync_conflict_copies(&dir, "p1"), 0, "a touch alone is no outside edit, scanned or not");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn sync_requeued_candidate_is_read_again_and_not_overwritten_unseen() {
    let dir = sync_tmp_dir("requeue");
    let path = dir.join("p1.md");
    let mut edited = sync_test_prompt();
    edited.text = "edited outside the app".into();
    fs::write(&path, prompt_to_md(&edited, &SyncPlacement::default())).unwrap();
    let stamp = sync_stamp_of(&path).unwrap();
    let key = sync_seen_key(&path);
    // The poll read the file and marked it handled, but could not apply it.
    sync_seen_lock().insert(key.clone(), SyncSeen { stamp, handled: true, hash: sync_hash(&fs::read(&path).unwrap()) });
    sync_requeue_candidates(&dir, &[("p1".to_string(), String::new(), false)]);
    let entry = sync_seen_lock().get(&key).copied().unwrap();
    assert!(!entry.handled);
    assert_eq!(sync_scan_decision(Some(entry), stamp), SyncScan::Read);
    let mut app_side = sync_test_prompt();
    app_side.text = "changed inside the app".into();
    sync_write_dir(&dir, &[app_side], &Settings::default());
    assert_eq!(sync_conflict_copies(&dir, "p1"), 1);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn sync_conflict_copy_names_match_only_the_prompt_they_belong_to() {
    for name in ["p1.conflict-1700000000.md", "p1.conflict-1700000000-2.md", "p1.conflict-1700000000-late.md", "p1.conflict-1700000000-999-late.md"] {
        assert!(sync_is_conflict_copy_of(name, "p1"), "{name}");
    }
    for name in [
        "p1.md",
        "p10.conflict-1700000000.md",
        "xp1.conflict-1700000000.md",
        "p1.conflict-.md",
        "p1.conflict--late.md",
        "p1.conflict-late.md",
        "p1.conflict-1700000000-.md",
        "p1.conflict-1700000000-2-3.md",
        "p1.conflict-1700000000-late-2.md",
        "p1.conflict-1700000000 - Copy.md",
        "p1.conflict-1700000000.md.bak",
        "p1.conflict-of-interest.md",
        "p1.conflict-2024-05-01 notes.md",
        "p1.conflict-1700000000.txt",
    ] {
        assert!(!sync_is_conflict_copy_of(name, "p1"), "{name}");
    }
}

#[test]
fn sync_conflict_copies_of_confidential_prompts_alone_go_to_the_recycle_function() {
    let dir = sync_tmp_dir("secret-conflicts");
    let mut secret = sync_test_prompt();
    secret.id = "p1".into();
    secret.secret = true;
    let mut plain = sync_test_prompt();
    plain.id = "p10".into();
    let copies = [
        sync_write_conflict_copy(&dir, "p1", "", b"one").unwrap(),
        sync_write_conflict_copy(&dir, "p1", "", b"two").unwrap(),
        sync_write_conflict_copy(&dir, "p1", "-late", b"three").unwrap(),
    ];
    let kept = ["p10.conflict-1700000000.md", "p1.conflict-notes.md", "other.conflict-1700000000.md"];
    for name in kept {
        fs::write(dir.join(name), "stays").unwrap();
    }
    // A folder that happens to carry such a name is not one of our files.
    fs::create_dir(dir.join("p1.conflict-1.md")).unwrap();
    let asked = std::cell::RefCell::new(Vec::new());
    sync_recycle_secret_conflicts(&dir, &[secret, plain], &|path| {
        asked.borrow_mut().push(path.to_path_buf());
        fs::remove_file(path).map_err(|e| e.to_string())
    });
    let mut asked = asked.into_inner();
    asked.sort();
    let mut expected = copies.to_vec();
    expected.sort();
    assert_eq!(asked, expected);
    for name in kept {
        assert!(dir.join(name).exists(), "{name}");
    }
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn sync_conflict_copy_the_recycle_bin_refuses_stays_and_is_logged_once() {
    let dir = sync_tmp_dir("secret-conflict-refused");
    let mut secret = sync_test_prompt();
    secret.secret = true;
    let copy = sync_write_conflict_copy(&dir, "p1", "", b"outside edit").unwrap();
    let asked = std::cell::Cell::new(0);
    let refuse = |_: &Path| {
        asked.set(asked.get() + 1);
        Err("no recycle bin".to_string())
    };
    let prompts = [secret];
    sync_recycle_secret_conflicts(&dir, &prompts, &refuse);
    sync_recycle_secret_conflicts(&dir, &prompts, &refuse);
    assert_eq!(asked.get(), 2, "every write tries again");
    assert_eq!(fs::read(&copy).unwrap(), b"outside edit");
    assert!(!log_recycle_failed_once(&copy, "no recycle bin"), "the first round already logged this file");
    let _ = fs::remove_dir_all(&dir);
}

// Puts one small file into the recycle bin of the machine that runs it.
#[test]
#[ignore = "uses the real recycle bin"]
fn sync_write_moves_a_confidential_conflict_copy_into_the_real_recycle_bin() {
    let dir = sync_tmp_dir("secret-conflict-real");
    let mut secret = sync_test_prompt();
    secret.secret = true;
    let copy = sync_write_conflict_copy(&dir, "p1", "", b"outside edit").unwrap();
    sync_write_dir(&dir, &[secret], &Settings::default());
    assert!(!copy.exists());
    let _ = fs::remove_dir_all(&dir);
}
