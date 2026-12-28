use super::*;
use super::data_lock_common::*;

// A data-folder move first writes the live state into the folder it is leaving,
// and the cleanup offered afterwards deletes exactly that folder. So a flush
// that could not write (a folder gone read-only, a permission change) has to
// abort the whole move: copying the now-stale files on and then authorising the
// deletion of the original is how the newest prompts would go for good.
#[test]
fn a_failed_flush_aborts_the_data_folder_move_and_authorises_no_cleanup() {
    // LAST_OLD_DATA_DIR is one global; the other tests that set it hold the same lock.
    let _serial = DDLOCK_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let root = std::env::temp_dir().join(format!("{}-test-datadir-move-{}", brand::SLUG, std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let current = root.join("old");
    let new = root.join("new");
    let pointer = root.join("pointer");
    for d in [&current, &new, &pointer] {
        std::fs::create_dir_all(d).unwrap();
    }
    std::fs::write(current.join("data.db"), b"the real store").unwrap();
    *LAST_OLD_DATA_DIR.lock().unwrap_or_else(|e| e.into_inner()) = None;

    let mut rebound = false;
    {
        let mut refuses = || -> Result<(), String> { Err("folder is read-only".to_string()) };
        let mut rebind = |_: bool| rebound = true;
        let moved = move_store_dir(&current, &new, &pointer, &mut refuses, &mut rebind, &mut || Ok(()));
        assert!(moved.is_err(), "a flush that could not persist the live state must fail the move");
    }
    assert!(!rebound, "the process must keep writing to the folder it never left");
    assert!(!new.join("data.db").exists(), "nothing may be copied to the new folder");
    assert!(
        !pointer.join("datapath").exists(),
        "future launches must still be pointed at the folder that holds the data"
    );
    assert!(
        LAST_OLD_DATA_DIR.lock().unwrap_or_else(|e| e.into_inner()).is_none(),
        "the folder still holding the only copy must never be offered for deletion"
    );

    // The same move with a flush that works goes all the way through.
    {
        let mut works = || -> Result<(), String> { Ok(()) };
        let mut rebind = |_: bool| rebound = true;
        let adopted = move_store_dir(&current, &new, &pointer, &mut works, &mut rebind, &mut || Ok(())).unwrap();
        assert!(!adopted, "a store copied across is the session's own: nothing to reload");
    }
    assert!(rebound, "the live store must be told it is writing to a different file now");
    assert!(new.join("data.db").exists(), "the store must arrive in the new folder");
    assert_eq!(
        std::fs::read_to_string(pointer.join("datapath")).unwrap(),
        new.to_string_lossy(),
        "the next launch must find the new folder"
    );
    assert_eq!(
        *LAST_OLD_DATA_DIR.lock().unwrap_or_else(|e| e.into_inner()),
        Some(current.clone()),
        "only a completed move may authorise cleaning up the old folder"
    );

    *LAST_OLD_DATA_DIR.lock().unwrap_or_else(|e| e.into_inner()) = None;
    let _ = std::fs::remove_dir_all(&root);
}

// Between the flush and the pointer write the old folder is already copied (or being copied), so
// a database write there would be lost with the folder the cleanup deletes. The write gate must
// be shut for exactly that span, open while the flush itself saves and while the rebase saves
// into the new folder, and never stay shut after a failed move.
#[test]
fn the_data_folder_move_shuts_database_writes_between_flush_and_pointer() {
    let _serial = DDLOCK_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let root = std::env::temp_dir().join(format!("{}-test-datadir-gate-{}", brand::SLUG, std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let current = root.join("old");
    let new = root.join("new");
    let pointer = root.join("pointer");
    for d in [&current, &new, &pointer] {
        std::fs::create_dir_all(d).unwrap();
    }
    std::fs::write(current.join("data.db"), b"the real store").unwrap();
    *LAST_OLD_DATA_DIR.lock().unwrap_or_else(|e| e.into_inner()) = None;
    let shut = || DATA_MOVE_IN_PROGRESS.load(Ordering::SeqCst);
    assert!(!shut());

    let seen = std::cell::RefCell::new(Vec::new());
    {
        let mut flush = || -> Result<(), String> {
            seen.borrow_mut().push(("flush", shut()));
            Ok(())
        };
        let mut rebind = |_: bool| seen.borrow_mut().push(("rebind", shut()));
        let mut rebase = || -> Result<(), String> {
            seen.borrow_mut().push(("rebase", shut()));
            Ok(())
        };
        assert_eq!(move_store_dir(&current, &new, &pointer, &mut flush, &mut rebind, &mut rebase), Ok(false));
    }
    assert_eq!(*seen.borrow(), [("flush", false), ("rebind", true), ("rebase", false)]);
    assert!(!shut(), "the gate opens again once the pointer is written");

    // A flush that fails after shutting the gate itself leaves it open again.
    let _ = std::fs::remove_dir_all(&new);
    std::fs::create_dir_all(&new).unwrap();
    let mut flush = || -> Result<(), String> {
        DATA_MOVE_IN_PROGRESS.store(true, Ordering::SeqCst);
        Err("checkpoint failed".to_string())
    };
    assert!(move_store_dir(&current, &new, &pointer, &mut flush, &mut |_| {}, &mut || Ok(())).is_err());
    assert!(!shut(), "a failed move must not leave database writes refused");

    // So does a copy that fails.
    std::fs::create_dir_all(current.join("files")).unwrap();
    let inside = current.join("files").join("deeper");
    std::fs::create_dir_all(&inside).unwrap();
    assert!(move_store_dir(&current, &inside, &pointer, &mut || Ok(()), &mut |_| {}, &mut || Ok(())).is_err());
    assert!(!shut());

    *LAST_OLD_DATA_DIR.lock().unwrap_or_else(|e| e.into_inner()) = None;
    let _ = std::fs::remove_dir_all(&root);
}

// The flush closure of the data folder move needs a running app, so this checks the source: the
// gate must be shut inside the block that holds the store lock, after the last flush save.
#[test]
fn the_data_folder_move_shuts_the_gate_while_the_flush_still_holds_the_store_lock() {
    let src = include_str!("../snip_data_move.rs").replace("\r\n", "\n");
    let start = src.find("fn move_data_dir_blocking").expect("move_data_dir_blocking exists");
    let body = &src[start..];
    let lock = body.find("let store = lock(&state);").expect("the flush takes the store lock");
    let settings = body.find("if !save_settings(app, &store.settings)").expect("the flush saves the settings");
    let gate = body.find("close_gate_unless_saving(&DATA_MOVE_IN_PROGRESS)?;").expect("the flush shuts the gate");
    let block_end = body[lock..].find("\n        }\n").map(|i| i + lock).expect("the lock block ends");
    assert!(lock < settings && settings < gate && gate < block_end, "the gate is set inside the locked block, after the last save");
}

// Picking a folder that already holds a store adopts it as it is. The caller has to
// reload the in-memory store from there, so the move must say that it happened and
// must leave the adopted files alone.
#[test]
fn moving_into_a_folder_with_a_store_reports_the_adoption_and_keeps_its_files() {
    // LAST_OLD_DATA_DIR is one global; the other tests that set it hold the same lock.
    let _serial = DDLOCK_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let root = std::env::temp_dir().join(format!("{}-test-datadir-adopt-{}", brand::SLUG, std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let current = root.join("old");
    let new = root.join("new");
    let pointer = root.join("pointer");
    for d in [&current, &new, &pointer] {
        std::fs::create_dir_all(d).unwrap();
    }
    std::fs::write(current.join("data.db"), b"this session").unwrap();
    std::fs::write(new.join("data.db"), b"the other library").unwrap();
    let mut works = || -> Result<(), String> { Ok(()) };
    let mut rebind = |_: bool| {};
    let adopted = move_store_dir(&current, &new, &pointer, &mut works, &mut rebind, &mut || Ok(())).unwrap();
    assert!(adopted, "an existing store in the target must be reported as adopted");
    assert_eq!(std::fs::read(new.join("data.db")).unwrap(), b"the other library");
    assert!(
        LAST_OLD_DATA_DIR.lock().unwrap_or_else(|e| e.into_inner()).is_none(),
        "nothing was copied, so the old folder must not be offered for deletion"
    );
    *LAST_OLD_DATA_DIR.lock().unwrap_or_else(|e| e.into_inner()) = None;
    let _ = std::fs::remove_dir_all(&root);
}

// Adopting an installed store copies its files one by one. If the database
// arrives and a later file does not (a full disk, a locked file), the folder
// already holds the adopted store while the process still has the empty one it
// replaced. write_rows' "only delete a row I can prove I knew about" guard (the
// allowMultipleInstances fix) now keeps a save with an empty `written` map from
// wiping those adopted rows either way: but the copy still has to report that
// something landed, so the caller reloads from what is really there instead of
// silently carrying on with a stale, now-wrong in-memory empty list.
#[test]
fn a_half_copied_takeover_reports_what_already_landed() {
    let root = std::env::temp_dir().join(format!("{}-test-takeover-partial-{}", brand::SLUG, std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let src = root.join("installed");
    let dst = root.join("portable");
    std::fs::create_dir_all(&src).unwrap();
    std::fs::create_dir_all(&dst).unwrap();

    let mine = numbered_prompts(3);
    let seed_db = |path: &std::path::Path| {
        let mut conn = Connection::open(path).unwrap();
        conn.execute_batch(
            "CREATE TABLE prompts(id TEXT PRIMARY KEY, ord INTEGER NOT NULL, data TEXT NOT NULL);
                 CREATE TABLE trash(id TEXT PRIMARY KEY, ord INTEGER NOT NULL, data TEXT NOT NULL);",
        )
        .unwrap();
        db_write_prompts(&mut conn, &mine, &mut WrittenRows::new()).unwrap();
    };
    seed_db(&src.join("data.db"));
    std::fs::write(src.join("settings.json"), format!("{ENC_PREFIX}x")).unwrap();
    // A folder where the temp copy of the second file wants to go: the copy fails there, after
    // the database has already arrived.
    std::fs::create_dir_all(dst.join("settings.json.copying")).unwrap();

    let mut landed = false;
    assert!(
        copy_store_files(&src, &dst, &mut landed).is_err(),
        "a file that cannot be written must fail the adoption"
    );
    assert!(landed, "the database arrived before the failure and must be reported as such");

    // With the store left as it was: the empty prompt list plus its (equally
    // empty) row map used to delete every adopted row on the next save. Now
    // write_rows itself refuses: it has no record of ever having seen these
    // rows, so it leaves them alone.
    {
        let mut conn = Connection::open(dst.join("data.db")).unwrap();
        db_write_prompts(&mut conn, &[], &mut WrittenRows::new()).unwrap();
        assert_eq!(
            stored_rows(&conn, "prompts").len(),
            3,
            "an empty written map must not be read as license to delete unseen rows"
        );
    }

    // What reloading first gives instead: the same save keeps every row.
    std::fs::copy(src.join("data.db"), dst.join("data.db")).unwrap();
    let mut conn = Connection::open(dst.join("data.db")).unwrap();
    let mut written = WrittenRows::new();
    let (reloaded, _settings, _mig, fails, _settings_unreadable) = db_load(&conn, &mut written);
    assert_eq!(fails, 0, "the adopted rows must be readable");
    db_write_prompts(&mut conn, &reloaded, &mut written).unwrap();
    assert_eq!(
        stored_rows(&conn, "prompts").iter().map(|r| r.0.clone()).collect::<Vec<_>>(),
        mine.iter().map(|p| p.id.clone()).collect::<Vec<_>>(),
        "a save after the reload must leave the adopted rows exactly where they are"
    );

    drop(conn);
    let _ = std::fs::remove_dir_all(&root);
}

// The takeover reload's build runs the trash and orphan-file sweeps, and the orphan sweep asks
// the live store what it still references (a second lock on the same std mutex). Built under
// the guard that froze the app; the swap alone may hold the lock. The thread and the timeout
// turn a regression into a failure instead of a hung suite.
#[test]
fn takeover_reload_builds_the_fresh_store_outside_the_store_lock() {
    let _serial = DdlockGuard::capture();
    let db = std::sync::Arc::new(Mutex::new(blank_store()));
    let (tx, rx) = std::sync::mpsc::channel();
    let worker_db = db.clone();
    std::thread::spawn(move || {
        let sweep_db = worker_db.clone();
        swap_in_fresh_store(&worker_db, move || {
            // What sweep_orphan_files_in's live check does while load_store is still running.
            let _live = sweep_db.lock().unwrap_or_else(|e| e.into_inner());
            let mut fresh = blank_store();
            fresh.prompts = numbered_prompts(2);
            fresh
        });
        let _ = tx.send(());
    });
    assert!(rx.recv_timeout(std::time::Duration::from_secs(10)).is_ok(), "the reload froze: it built the store while holding the store lock");
    assert_eq!(db.lock().unwrap().prompts.len(), 2, "the fresh store replaces the stale one");
}

// The build lifts the read-only flag (the lock is ours by then) while the live store is still the
// stale one. A save attempted in that window must be refused, and again after a build that fails.
#[test]
fn saves_stay_refused_from_the_lock_claim_until_the_store_is_swapped() {
    let _serial = DdlockGuard::capture();
    DATA_DIR_READONLY.store(true, Ordering::Relaxed);
    let db = std::sync::Arc::new(Mutex::new(blank_store()));
    let (built_tx, built_rx) = std::sync::mpsc::channel();
    let (go_tx, go_rx) = std::sync::mpsc::channel::<()>();
    let worker_db = db.clone();
    let worker = std::thread::spawn(move || {
        swap_in_fresh_store(&worker_db, move || {
            // What acquire_data_dir_lock does inside load_store: the folder is ours, read-only drops.
            DATA_DIR_READONLY.store(false, Ordering::Relaxed);
            built_tx.send(()).unwrap();
            go_rx.recv_timeout(std::time::Duration::from_secs(10)).unwrap();
            let mut fresh = blank_store();
            fresh.prompts = numbered_prompts(3);
            fresh
        });
    });
    built_rx.recv_timeout(std::time::Duration::from_secs(10)).expect("the build started");
    assert!(!DATA_DIR_READONLY.load(Ordering::Relaxed), "the claim lifted the read-only flag");
    assert!(data_dir_write_blocked_quiet(), "a save from the stale store would write old data here");
    go_tx.send(()).unwrap();
    worker.join().unwrap();
    assert!(!data_dir_write_blocked_quiet(), "saves resume once the fresh store is in place");
    assert_eq!(db.lock().unwrap().prompts.len(), 3);

    // A reload that fails must not leave saves refused for good.
    let failing = std::panic::catch_unwind(|| {
        swap_in_fresh_store(&Mutex::new(blank_store()), || -> Store { panic!("the folder could not be read") });
    });
    assert!(failing.is_err());
    assert!(!data_dir_write_blocked_quiet(), "an error during the reload releases the refusal");
}

// A unit test has no app handle to run the follow-up on, so this pins the wiring in the source:
// the takeover reload and the CLI command path both go through the one helper, and the helper
// carries the full list (grid, hotkeys, tray, float windows, float theme and language).
#[test]
fn takeover_reload_and_cli_share_the_refresh_helper() {
    let store = include_str!("../store_data_dir_lock.rs");
    let cli = include_str!("../cli_callers.rs");
    let reload = store.split("pub(crate) fn reload_after_takeover").nth(1).expect("reload fn").split("\n}").next().unwrap();
    assert!(reload.contains("refresh_after_store_swap(app)"), "the takeover reload must refresh hotkeys, tray and float windows");
    assert!(cli.contains("store::refresh_after_store_swap(app)"), "the CLI path shares the helper");
    assert!(!cli.contains("crate::rearm_hotkeys(app)"), "the list is not copied into the CLI path");
    let helper = store.split("pub(crate) fn refresh_after_store_swap").nth(1).expect("helper").split("\n}").next().unwrap();
    for call in ["\"store-synced\"", "rearm_hotkeys(app)", "rebuild_tray(app)", "sync_float_windows(app)", "notify_float_settings(app)"] {
        assert!(helper.contains(call), "the helper misses {call}");
    }
}

// old/, new/ and pointer/ of one move, each file written with its content.
fn move_case(tag: &str, files: &[(&str, &str)]) -> (PathBuf, Result<bool, String>) {
    let root = scratch_dir("move", tag);
    for (name, content) in files {
        let path = root.join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, content).unwrap();
    }
    std::fs::create_dir_all(root.join("pointer")).unwrap();
    let (current, new, pointer) = (root.join("old"), root.join("new"), root.join("pointer"));
    let moved = move_store_dir(&current, &new, &pointer, &mut || Ok(()), &mut |_| {}, &mut || Ok(()));
    (root, moved)
}

fn content(root: &Path, name: &str) -> Option<String> {
    std::fs::read_to_string(root.join(name)).ok()
}

#[test]
fn a_move_leaves_foreign_json_files_where_they_are() {
    let _serial = DDLOCK_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let (root, moved) = move_case(
        "foreign-json",
        &[("old/data.db", "db"), ("old/settings.json", "theirs, old"), ("old/prompts.json", "[]"), ("new/settings.json", "theirs, new")],
    );
    assert_eq!(moved, Ok(false));
    assert_eq!(content(&root, "new/settings.json").as_deref(), Some("theirs, new"), "never overwritten");
    assert_eq!(content(&root, "new/prompts.json"), None, "never taken along");
    assert_eq!(content(&root, "old/settings.json").as_deref(), Some("theirs, old"));
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn a_move_stops_before_copying_over_another_file() {
    let _serial = DDLOCK_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let own = format!("{ENC_PREFIX}pending");
    for name in ["settings.json", "recordings/clip.mp4", "files/a/b.png", "backups/2026-01-01_10-00-00/data.db"] {
        let (old, new) = (format!("old/{name}"), format!("new/{name}"));
        let mine = if name == "settings.json" { own.as_str() } else { "mine" };
        let (root, moved) = move_case("clash", &[("old/data.db", "db"), (&old, mine), (&new, "theirs")]);
        let error = moved.expect_err(name);
        assert!(error.contains(name.rsplit('/').next().unwrap()), "{error}");
        assert_eq!(content(&root, &new).as_deref(), Some("theirs"), "{name}");
        assert!(!root.join("new/data.db").exists() && !root.join("pointer/datapath").exists(), "{name}");
        let _ = std::fs::remove_dir_all(&root);
    }
}

#[test]
fn a_move_keeps_files_already_there_with_the_same_content() {
    let _serial = DDLOCK_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let own = format!("{ENC_PREFIX}pending");
    let (root, moved) = move_case(
        "same",
        &[
            ("old/data.db", "db"), ("old/settings.json", &own), ("new/settings.json", &own),
            ("old/files/a.png", "same"), ("new/files/a.png", "same"), ("old/files/b.png", "only old"),
        ],
    );
    assert_eq!(moved, Ok(false));
    assert_eq!(content(&root, "new/settings.json"), Some(own));
    assert_eq!(content(&root, "new/files/b.png").as_deref(), Some("only old"));
    assert!(root.join("new/data.db").is_file());
    let _ = std::fs::remove_dir_all(&root);
}

// Opens a file so that others can only do what `share` allows while the handle lives.
fn hold_open(path: &Path, share: u32) -> std::fs::File {
    use std::os::windows::fs::OpenOptionsExt;
    std::fs::OpenOptions::new().read(true).share_mode(share).open(path).unwrap()
}

fn old_folder_offered() -> Option<PathBuf> {
    LAST_OLD_DATA_DIR.lock().unwrap_or_else(|e| e.into_inner()).take()
}

#[test]
fn a_backup_that_could_not_be_copied_keeps_the_old_folder() {
    let _serial = DDLOCK_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let root = scratch_dir("move", "backup-held");
    let (old, new, pointer) = (root.join("old"), root.join("new"), root.join("pointer"));
    let snapshot = old.join("backups/2026-01-01_10-00-00/data.db");
    touch(&snapshot);
    touch(&old.join("data.db"));
    std::fs::create_dir_all(&pointer).unwrap();
    let held = hold_open(&snapshot, 0);
    let moved = move_store_dir(&old, &new, &pointer, &mut || Ok(()), &mut |_| {}, &mut || Ok(()));
    drop(held);
    assert_eq!(moved, Ok(false), "the library itself still moves");
    assert!(!new.join("backups/2026-01-01_10-00-00/data.db").exists());
    assert_eq!(old_folder_offered(), None, "the only copy of that backup is in the old folder");
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn a_file_attached_while_the_library_moves_comes_along() {
    let _serial = DDLOCK_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let root = scratch_dir("move", "late-file");
    let (old, new, pointer) = (root.join("old"), root.join("new"), root.join("pointer"));
    touch(&old.join("data.db"));
    touch(&old.join("files/a.png"));
    std::fs::create_dir_all(&pointer).unwrap();
    // The live store is told about its new folder after the copy, so this file came too late for it.
    let mut attach = |_: bool| {
        std::fs::write(old.join("files/late.png"), b"late").unwrap();
        std::fs::write(old.join("files/a.png"), b"written to its end").unwrap();
    };
    let moved = move_store_dir(&old, &new, &pointer, &mut || Ok(()), &mut attach, &mut || Ok(()));
    assert_eq!(moved, Ok(false));
    assert_eq!(std::fs::read(new.join("files/late.png")).ok().as_deref(), Some(&b"late"[..]));
    assert_eq!(std::fs::read(new.join("files/a.png")).ok().as_deref(), Some(&b"written to its end"[..]));
    assert_eq!(old_folder_offered(), Some(old.clone()), "nothing is left behind, so the old folder may go");
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn a_late_file_that_cannot_be_copied_keeps_the_old_folder() {
    let _serial = DDLOCK_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let root = scratch_dir("move", "late-held");
    let (old, new, pointer) = (root.join("old"), root.join("new"), root.join("pointer"));
    touch(&old.join("data.db"));
    touch(&old.join("files/a.png"));
    std::fs::create_dir_all(&pointer).unwrap();
    let mut held = None;
    let mut attach = |_: bool| {
        std::fs::write(old.join("files/late.png"), b"late").unwrap();
        held = Some(hold_open(&old.join("files/late.png"), 0));
    };
    let moved = move_store_dir(&old, &new, &pointer, &mut || Ok(()), &mut attach, &mut || Ok(()));
    drop(held);
    assert_eq!(moved, Ok(false), "the library itself still moves");
    assert_eq!(old_folder_offered(), None, "the only copy of that file is in the old folder");
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn a_move_stops_at_leftover_files_of_another_library() {
    let _serial = DDLOCK_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let sealed = format!("{ENC_PREFIX}other");
    let plain = r#"[{"id":"p1","name":"n","text":"t"}]"#;
    // The old folder has no such file, or only one of another program.
    for (name, theirs, mine) in [("prompts.json", sealed.as_str(), None), ("settings.json", &sealed, Some("{}")), ("prompts.json", plain, None)] {
        let new = format!("new/{name}");
        let old = format!("old/{name}");
        let mut files = vec![("old/data.db", "db"), ("old/files/a.png", "x"), (new.as_str(), theirs)];
        files.extend(mine.map(|m| (old.as_str(), m)));
        let (root, moved) = move_case("other-leftover", &files);
        let error = moved.expect_err(name);
        assert!(error.contains(name), "{error}");
        assert_eq!(content(&root, &new).as_deref(), Some(theirs), "{name} stays as it was");
        for made in ["new/data.db", "new/files", "pointer/datapath"] {
            assert!(!root.join(made).exists(), "{name}: {made}");
        }
        let _ = std::fs::remove_dir_all(&root);
    }
}

#[test]
fn a_move_stops_at_the_journal_of_another_database() {
    let _serial = DDLOCK_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let (root, moved) = move_case("other-wal", &[("old/data.db", "db"), ("new/data.db-wal", "frames")]);
    assert!(moved.expect_err("the journal would be replayed").contains("data.db-wal"));
    assert_eq!(content(&root, "new/data.db-wal").as_deref(), Some("frames"));
    assert!(!root.join("new/data.db").exists() && !root.join("pointer/datapath").exists());
    let _ = std::fs::remove_dir_all(&root);
    let (root, moved) = move_case("empty-wal", &[("old/data.db", "db"), ("new/data.db-wal", "")]);
    assert_eq!(moved, Ok(false), "an empty journal holds nothing");
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn a_move_takes_the_copies_of_an_unreadable_database_along() {
    let _serial = DDLOCK_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let copies = ["data.db.locked.bak", "data.db.locked.1700000000.bak"];
    let (root, moved) = move_case("locked", &[("old/data.db", "db"), ("old/data.db.locked.bak", "a"), ("old/data.db.locked.1700000000.bak", "b"), ("new/readme.txt", "theirs")]);
    assert_eq!(moved, Ok(false));
    for name in copies {
        assert_eq!(content(&root, &format!("new/{name}")), content(&root, &format!("old/{name}")), "{name}");
    }
    assert_eq!(old_folder_offered(), Some(root.join("old")));
    let _ = std::fs::remove_dir_all(&root);
    // One that differs from a file already there is neither copied nor given up.
    let (root, moved) = move_case("locked-clash", &[("old/data.db", "db"), ("old/data.db.locked.bak", "a"), ("new/data.db.locked.bak", "theirs")]);
    assert_eq!(moved, Ok(false));
    assert_eq!(content(&root, "new/data.db.locked.bak").as_deref(), Some("theirs"));
    assert_eq!(old_folder_offered(), None);
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn a_move_that_cannot_write_the_pointer_leaves_no_library_to_adopt() {
    let _serial = DDLOCK_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let root = scratch_dir("move", "pointer-refused");
    let (old, new) = (root.join("old"), root.join("new"));
    touch(&old.join("data.db"));
    std::fs::create_dir_all(&new).unwrap();
    // A file where the pointer folder should be.
    let nowhere = root.join("gone");
    touch(&nowhere);
    old_folder_offered(); // whatever an earlier test left
    let moved = move_store_dir(&old, &new, &nowhere, &mut || Ok(()), &mut |_| {}, &mut || Ok(()));
    assert!(moved.is_err());
    assert!(!new.join("data.db").exists(), "a retry would adopt it over newer changes");
    assert!(old.join("data.db").exists());
    assert_eq!(old_folder_offered(), None);
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn a_move_leaves_a_leftover_behind_that_the_database_already_holds() {
    let _serial = DDLOCK_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let root = scratch_dir("move", "imported-leftover");
    let (old, new, pointer) = (root.join("old"), root.join("new"), root.join("pointer"));
    for d in [&old, &new, &pointer] {
        std::fs::create_dir_all(d).unwrap();
    }
    let (mut conn, written) = db_with_rows(&old, 3);
    let leftover = old.join("prompts.json");
    std::fs::write(&leftover, format!("{ENC_PREFIX}pending")).unwrap();
    // Another program holds it: readable, but it cannot be removed.
    let held = hold_open(&leftover, 1);
    let plan = StartupWrites { prompts_fallback: Some(super::diff_writes_common::numbered_prompts(2)), ..Default::default() };
    assert!(apply_startup_writes(&old, &mut conn, &written, plan, true).is_empty());
    drop(conn);
    let moved = move_store_dir(&old, &new, &pointer, &mut || Ok(()), &mut |_| {}, &mut || Ok(()));
    drop(held);
    assert_eq!(moved, Ok(false));
    assert!(leftover.exists(), "the removal was refused");
    assert!(!new.join("prompts.json").exists(), "it would be read over newer changes there");
    old_folder_offered();
    drop_saved_leftovers(&old, &["prompts"]);
    let _ = std::fs::remove_dir_all(&root);
}

// A folder that already holds a library: the store in memory is the other library until it is
// swapped, so no save may pass from the pointer write on, not even between the two steps.
#[test]
fn a_move_into_another_library_refuses_saves_until_the_store_is_swapped() {
    let _serial = DdlockGuard::capture();
    let root = scratch_dir("move", "adopt-gap");
    let (old, pointer) = (root.join("old"), root.join("pointer"));
    std::fs::create_dir_all(&pointer).unwrap();
    std::fs::create_dir_all(&old).unwrap();
    std::fs::write(old.join("data.db"), b"mine").unwrap();
    for (target, holds_library) in [("other", true), ("empty", false)] {
        let new = root.join(target);
        std::fs::create_dir_all(&new).unwrap();
        if holds_library {
            std::fs::write(new.join("data.db"), b"theirs").unwrap();
        }
        let mut refusal = None;
        let mut rebase_open = None;
        let mut rebind = |adopted: bool| refusal = adopted.then(ReloadSaveBlock::raise);
        let mut rebase = || {
            rebase_open = Some(!data_dir_write_blocked_quiet());
            Ok(())
        };
        let adopted = move_store_dir(&old, &new, &pointer, &mut || Ok(()), &mut rebind, &mut rebase).unwrap();
        assert_eq!(adopted, holds_library);
        assert_eq!(data_dir_write_blocked_quiet(), holds_library, "{target}: before the swap");
        assert_eq!(rebase_open, (!holds_library).then_some(true), "{target}: the rebase saves");
        if holds_library {
            swap_in_fresh_store(&Mutex::new(blank_store()), blank_store);
            assert!(data_dir_write_blocked_quiet(), "the swap's own refusal must not lift this one");
        }
        drop(refusal);
        assert!(!data_dir_write_blocked_quiet());
    }
    let work = include_str!("../snip_data_move.rs");
    let work = &work[work.find("fn move_data_dir_blocking").unwrap()..];
    let raise = work.find("adopted.then(crate::ReloadSaveBlock::raise)").expect("the refusal starts before the gate opens");
    let swap = work.find("swap_in_fresh_store(&state").unwrap();
    let lift = work.find("drop(refuse_saves)").expect("and ends after the swap");
    assert!(raise < swap && swap < lift);
    *LAST_OLD_DATA_DIR.lock().unwrap_or_else(|e| e.into_inner()) = None;
    let _ = std::fs::remove_dir_all(&root);
}

// Without the final checkpoint the copied file lacks what the log still holds, so a database that
// cannot be opened for it ends the move.
#[test]
fn a_database_that_cannot_be_opened_for_the_last_checkpoint_ends_the_move() {
    let dir = scratch_dir("move", "checkpoint");
    std::fs::create_dir_all(dir.join("data.db")).unwrap();
    assert!(checkpoint_dir(&dir).is_err());
    std::fs::remove_dir(dir.join("data.db")).unwrap();
    drop(db_conn_at(&dir).unwrap());
    assert_eq!(checkpoint_dir(&dir), Ok(()));
    let _ = std::fs::remove_dir_all(&dir);
}
