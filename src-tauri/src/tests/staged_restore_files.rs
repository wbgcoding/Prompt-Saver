use super::*;
use super::timer_common::*;

#[test]
fn two_staged_backups_never_share_one_file() {
    let root = std::env::temp_dir().join(format!("{}-test-stage-unique-{}", brand::SLUG, std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).unwrap();
    let (x, y) = (root.join("x.db"), root.join("y.db"));
    full_schema_db(&x, "x")
        .execute("INSERT INTO meta(key, value) VALUES('who', 'X')", [])
        .unwrap();
    full_schema_db(&y, "y")
        .execute("INSERT INTO meta(key, value) VALUES('who', 'Y')", [])
        .unwrap();
    let p1 = stage_and_validate_backup(&x, &root).unwrap();
    let p2 = stage_and_validate_backup(&y, &root).unwrap();
    assert_ne!(p1, p2);
    let who: String = Connection::open(&p1)
        .unwrap()
        .query_row("SELECT value FROM meta WHERE key = 'who'", [], |r| r.get(0))
        .unwrap();
    assert_eq!(who, "X", "the first staged copy is still the first backup");
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn stale_staged_restores_are_swept_but_other_files_stay() {
    let root = std::env::temp_dir().join(format!("{}-test-stage-sweep-{}", brand::SLUG, std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).unwrap();
    for name in ["data.db.restoring", "data.db.restoring-abc", "data.db", "data.db.locked.bak"] {
        std::fs::write(root.join(name), b"x").unwrap();
    }
    remove_stale_staged_restores(&root, Duration::from_secs(3600));
    assert!(root.join("data.db.restoring").exists(), "a young file is left alone");
    remove_stale_staged_restores(&root, Duration::ZERO);
    assert!(!root.join("data.db.restoring").exists());
    assert!(!root.join("data.db.restoring-abc").exists());
    assert!(root.join("data.db").exists());
    assert!(root.join("data.db.locked.bak").exists());
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn the_export_journal_sweeps_only_dead_staged_exports_of_this_host() {
    let root = std::env::temp_dir().join(format!("{}-test-export-journal-{}", brand::SLUG, std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).unwrap();
    let dead = root.join(".export-4000000001-123.mp4");
    let alive = root.join(".export-4000000002-456.mp4");
    let foreign = root.join("precious.docx");
    let other_host = root.join(".export-4000000003-789.mp4");
    for f in [&dead, &alive, &foreign, &other_host] {
        std::fs::write(f, b"x").unwrap();
    }
    let journal = root.join("export-staging.txt");
    let host = local_host_name();
    let mut lines: Vec<String> = [(&dead, 4000000001u32), (&alive, 4000000002), (&foreign, 1)]
        .iter()
        .map(|(f, pid)| journal_line(&host, *pid, f))
        .collect();
    let other_line = journal_line("OTHER-PC", 4000000003, &other_host);
    lines.push(other_line.clone());
    journal_write(&journal, &lines);
    sweep_stale_exports(&journal, &host, |pid| pid == 4000000002);
    assert!(!dead.exists(), "a staged file of a dead process is removed");
    assert!(alive.exists(), "a live process keeps its file");
    assert!(foreign.exists(), "a journal line that is not a staged export name is never deleted");
    assert!(other_host.exists(), "another host's staged file is never deleted");
    let left = journal_lines(&journal);
    assert_eq!(left, vec![journal_line(&host, 4000000002, &alive), other_line]);
    let mine = root.join(format!(".export-{}-1.mp4", std::process::id()));
    export_journal_add(&journal, &mine);
    assert_eq!(journal_lines(&journal).len(), 3);
    export_journal_remove(&journal, &mine);
    assert_eq!(journal_lines(&journal).len(), 2, "only this process's own line is removed");
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn a_journal_path_must_be_local_and_absolute() {
    assert!(is_local_absolute_path(r"C:\x\.export-1-1.mp4"));
    assert!(is_local_absolute_path(r"C:/x/.export-1-1.mp4"));
    assert!(!is_local_absolute_path(r"\\host\share\.export-1-1.mp4"));
    assert!(!is_local_absolute_path(r"//host/share/.export-1-1.mp4"));
    assert!(!is_local_absolute_path(r"\\?\UNC\host\share\.export-1-1.mp4"));
    assert!(!is_local_absolute_path(r".export-1-1.mp4"));
    assert!(!is_local_absolute_path(r"sub\.export-1-1.mp4"));
    assert!(!is_local_absolute_path(r"C:.export-1-1.mp4"));
}

#[test]
fn a_staged_restore_copy_is_stamped_with_now() {
    let root = std::env::temp_dir().join(format!("{}-test-stage-mtime-{}", brand::SLUG, std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).unwrap();
    let src = root.join("old.db");
    drop(full_schema_db(&src, "x"));
    let old = SystemTime::now() - Duration::from_secs(86400);
    std::fs::OpenOptions::new().write(true).open(&src).unwrap().set_modified(old).unwrap();
    let staged = stage_and_validate_backup(&src, &root).unwrap();
    let age = std::fs::metadata(&staged).unwrap().modified().unwrap().elapsed().unwrap_or_default();
    assert!(age < Duration::from_secs(60), "a fresh staged copy must not look stale");
    let _ = std::fs::remove_dir_all(&root);
}

// An append that lands between the scrub's read and its rename used to be
// overwritten by the rewritten copy: the read has to happen under the same lock.
#[test]
fn strip_user_path_lines_keeps_a_line_appended_while_it_waits_for_the_lock() {
    let path = std::env::temp_dir().join(format!("ps-crashlog-scrub-race-{}", std::process::id()));
    fs::write(&path, "[t=1 v1.0] panicked at C:\\Users\\Public\\example\\lib.rs:42\n").unwrap();
    let held = CrashLogLock::acquire(&path);
    let worker = {
        let path = path.clone();
        std::thread::spawn(move || strip_user_path_lines(&path))
    };
    std::thread::sleep(Duration::from_millis(100));
    {
        use std::io::Write;
        let mut f = fs::OpenOptions::new().append(true).open(&path).unwrap();
        f.write_all(b"[t=2 v1.0] LATE\n").unwrap();
    }
    drop(held);
    worker.join().unwrap();
    let text = fs::read_to_string(&path).unwrap();
    assert!(text.contains("LATE"), "the appended line must survive the scrub: {text:?}");
    assert!(!text.to_ascii_lowercase().contains("\\users\\"), "the path is still scrubbed: {text:?}");
    let _ = fs::remove_file(&path);
}

#[test]
fn a_standalone_restore_is_refused_while_another_machine_holds_the_folder() {
    let _g = DdlockGuard::capture();
    let (dir, name) = restore_fixture("restore-locked");
    write_data_dir_lock(
        &data_dir_lock_path(&dir),
        &DataDirLockInfo { host: "OTHER-PC".to_string(), pid: 999, seen: now_secs(), id: String::new(), beat: 0 },
    );
    let argv: Vec<String> = ["backup", "restore", &name, "--yes"].iter().map(|s| s.to_string()).collect();
    let code = cli::run_standalone_with(|| dir.clone(), &argv, &dir);
    assert_eq!(code, 3);
    assert_eq!(marker_of(&dir), "live", "the locked store must be untouched");
    assert_eq!(fs::read_dir(dir.join("backups")).unwrap().count(), 1, "no safety snapshot either");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn a_standalone_restore_of_a_free_folder_swaps_the_database_and_exits_zero() {
    let _g = DdlockGuard::capture();
    let (dir, name) = restore_fixture("restore-free");
    let argv: Vec<String> = ["backup", "restore", &name, "--yes"].iter().map(|s| s.to_string()).collect();
    let code = cli::run_standalone_with(|| dir.clone(), &argv, &dir);
    assert_eq!(code, 0);
    assert_eq!(marker_of(&dir), "backup");
    let _ = fs::remove_dir_all(&dir);
}

// The answer has to be on the wire before the relaunch: a restart inside the
// call drops the connection and the caller reads a restore that worked as a failure.
#[test]
fn the_answer_is_written_before_the_restart_runs() {
    let rt = tokio::runtime::Builder::new_current_thread().build().unwrap();
    let order = std::sync::Mutex::new(Vec::<&str>::new());
    rt.block_on(cli::answer_then_restart(
        async { order.lock().unwrap().push("answer") },
        true,
        || order.lock().unwrap().push("restart"),
    ));
    assert_eq!(*order.lock().unwrap(), vec!["answer", "restart"]);
    order.lock().unwrap().clear();
    rt.block_on(cli::answer_then_restart(
        async { order.lock().unwrap().push("answer") },
        false,
        || order.lock().unwrap().push("restart"),
    ));
    assert_eq!(*order.lock().unwrap(), vec!["answer"], "no restart unless one is due");
}

#[test]
fn a_data_wipe_removes_the_locked_database_copies_and_keeps_the_database() {
    let root = std::env::temp_dir().join(format!("{}-test-locked-bak-{}", brand::SLUG, std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).unwrap();
    for name in ["data.db", "data.db.locked.bak", "data.db.locked.1700000000.bak", "data.db.locked.1700009999.bak"] {
        std::fs::write(root.join(name), b"x").unwrap();
    }
    assert!(remove_store_copies(&root, true));
    assert!(!root.join("data.db.locked.bak").exists());
    assert!(!root.join("data.db.locked.1700000000.bak").exists());
    assert!(!root.join("data.db.locked.1700009999.bak").exists());
    assert!(root.join("data.db").exists());
    assert!(remove_store_copies(&root, true)); // already gone: harmless
    let _ = std::fs::remove_dir_all(&root);
}
