use super::*;

#[test]
fn a_panic_log_line_keeps_only_the_location_and_the_message_length() {
    let msg = "no such prompt for hunter2 and friends";
    let line = panic_log_line(Some(("src/x.rs", 12, 5)), msg);
    assert!(!line.contains("hunter2") && !line.contains("no such"), "unquoted data stays out too: {line}");
    assert!(line.contains("x.rs:12:5") && line.contains(&msg.chars().count().to_string()), "{line}");
    let none = panic_log_line(None, msg);
    assert!(!none.contains("hunter2") && none.contains(&msg.chars().count().to_string()), "{none}");
}

#[test]
fn a_stale_crash_log_lock_is_reclaimed_at_once() {
    let path = std::env::temp_dir().join(format!("ps-crashlog-stale-{}", std::process::id()));
    let lock_path = path.with_extension("log.lock");
    fs::write(&lock_path, std::process::id().to_string()).unwrap();
    let old = SystemTime::now() - Duration::from_secs(60);
    fs::OpenOptions::new().write(true).open(&lock_path).unwrap().set_modified(old).unwrap();
    let began = std::time::Instant::now();
    let lock = CrashLogLock::acquire(&path);
    assert!(lock.held, "an old marker must not block the log");
    // Well under the 2 s wait for a live owner, with room for a loaded parallel test run.
    assert!(began.elapsed() < Duration::from_millis(1000), "took {:?}", began.elapsed());
    drop(lock);
    assert!(!lock_path.exists());
}

#[test]
fn a_marker_whose_owner_is_gone_is_reclaimed_before_it_is_old() {
    let path = std::env::temp_dir().join(format!("ps-crashlog-dead-{}", std::process::id()));
    let lock_path = path.with_extension("log.lock");
    // A process id far above anything the system hands out: no such process.
    let dead_pid: u32 = 0x7FFF_FFF0;
    fs::write(&lock_path, dead_pid.to_string()).unwrap();
    let began = std::time::Instant::now();
    let lock = CrashLogLock::acquire(&path);
    assert!(lock.held);
    assert!(began.elapsed() < Duration::from_millis(500), "took {:?}", began.elapsed());
    drop(lock);
}

#[test]
fn a_fresh_marker_of_a_live_process_is_waited_for_the_full_deadline() {
    let path = std::env::temp_dir().join(format!("ps-crashlog-live-{}", std::process::id()));
    let lock_path = path.with_extension("log.lock");
    fs::write(&lock_path, std::process::id().to_string()).unwrap();
    let began = std::time::Instant::now();
    let lock = CrashLogLock::acquire(&path);
    assert!(!lock.held, "a live owner's marker is respected");
    assert!(began.elapsed() >= Duration::from_millis(1900), "gave up after {:?}", began.elapsed());
    drop(lock);
    assert!(lock_path.exists(), "someone else's marker is not removed");
    let _ = fs::remove_file(&lock_path);
}

#[test]
fn the_fs_log_gate_lets_three_through_per_window_and_counts_the_rest() {
    let t0 = std::time::Instant::now();
    let mut slots: Vec<FsLogSlot> = Vec::new();
    assert_eq!(fs_log_gate(&mut slots, "a", t0), Some(0));
    assert_eq!(fs_log_gate(&mut slots, "a", t0), Some(0));
    assert_eq!(fs_log_gate(&mut slots, "a", t0), Some(0));
    assert_eq!(fs_log_gate(&mut slots, "a", t0), None);
    assert_eq!(fs_log_gate(&mut slots, "a", t0), None);
    // Another context has its own budget.
    assert_eq!(fs_log_gate(&mut slots, "b", t0), Some(0));
    // The next window reports what was swallowed.
    assert_eq!(fs_log_gate(&mut slots, "a", t0 + FS_LOG_WINDOW), Some(2));
    assert_eq!(fs_log_gate(&mut slots, "a", t0 + FS_LOG_WINDOW), Some(0));
}

#[test]
fn log_err_writes_a_failure_once_per_budget_and_skips_a_missing_file() {
    let before = fs::read_to_string(crash_log_path()).unwrap_or_default().matches("log_err probe failed").count();
    for _ in 0..6 {
        log_err("log_err probe", Err::<(), _>(std::io::Error::other("disk said no")));
    }
    log_err("log_err probe", Ok(()));
    let text = fs::read_to_string(crash_log_path()).unwrap();
    assert_eq!(text.matches("log_err probe failed").count() - before, FS_LOG_PER_WINDOW as usize, "{text}");
    for _ in 0..6 {
        log_err("log_err gone", Err::<(), _>(std::io::Error::from(std::io::ErrorKind::NotFound)));
    }
    let text = fs::read_to_string(crash_log_path()).unwrap();
    assert!(!text.contains("log_err gone"), "a file that is already gone is not a failure");
}

#[test]
fn log_err_keeps_paths_out_of_the_line() {
    let path = ["C:", "Users", "Somebody", "AppData", "Roaming", "Prompt-Saver", "data.db"].join("\\");
    let err = std::io::Error::other(format!("could not write {path}"));
    log_err("log_err scrub probe", Err::<(), _>(err));
    let text = fs::read_to_string(crash_log_path()).unwrap();
    let line = text.lines().rev().find(|l| l.contains("log_err scrub probe")).expect("the failure is logged");
    assert!(!line.contains("Somebody"), "{line}");
}

// The data modules (store, backups, trash, prompts, paths, drafts, vault, md_sync) report a
// failed file removal, rename, write or copy through `log_err`; none ignores it with a bare
// `let _ = fs::...`.
#[test]
fn the_data_modules_leave_no_bare_ignored_file_operation() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let is_data_module = |name: &str| {
        ["store", "backups", "trash", "prompts", "paths", "drafts", "vault", "md_sync"].iter().any(|p| name == format!("{p}.rs") || name.starts_with(&format!("{p}_")))
    };
    let mut left: Vec<String> = Vec::new();
    let mut seen = 0;
    for entry in fs::read_dir(&dir).unwrap() {
        let path = entry.unwrap().path();
        let name = path.file_name().unwrap().to_string_lossy().to_string();
        if !name.ends_with(".rs") || !is_data_module(&name) {
            continue;
        }
        seen += 1;
        let text = fs::read_to_string(&path).unwrap().replace("\r\n", "\n");
        let lines: Vec<&str> = text.lines().collect();
        for (i, l) in lines.iter().enumerate() {
            let t = l.trim_start();
            let bare = t.starts_with("let _ = fs::")
                || t.starts_with("let _ = std::fs::")
                || (t.trim_end() == "let _ =" && lines.get(i + 1).is_some_and(|n| n.trim_start().starts_with("fs::") || n.trim_start().starts_with("std::fs::")));
            if bare {
                left.push(format!("{name}:{}", i + 1));
            }
        }
    }
    assert!(seen >= 20, "the data module list found only {seen} files");
    assert!(left.is_empty(), "ignored file operations left: {left:?}");
}
