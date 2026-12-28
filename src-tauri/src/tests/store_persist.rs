use super::*;
use std::cell::{Cell, RefCell};

// ---- A failed database write is retried and reported, never written to a file ----

// The failure state is process-wide, so the tests that read or change it take turns.
fn persist_guard() -> std::sync::MutexGuard<'static, ()> {
    static TURN: Mutex<()> = Mutex::new(());
    let guard = TURN.lock().unwrap_or_else(|e| e.into_inner());
    persist_failures_reset();
    guard
}

// A second connection that holds the write lock, so the writer under test is refused at once.
fn lock_writes(dir: &Path) -> Connection {
    let blocker = Connection::open(dir.join("data.db")).unwrap();
    blocker.execute_batch("BEGIN IMMEDIATE").unwrap();
    blocker
}

fn write_two_prompts(conn: &mut Connection) -> rusqlite::Result<()> {
    conn.busy_timeout(Duration::ZERO)?;
    db_write_prompts(conn, &numbered_prompts(2), &mut WrittenRows::new())
}

fn names_in(dir: &Path) -> Vec<String> {
    fs::read_dir(dir).unwrap().flatten().map(|e| e.file_name().to_string_lossy().to_string()).collect()
}

#[test]
fn a_locked_database_is_retried_then_reported_and_nothing_goes_to_json() {
    let _turn = persist_guard();
    let dir = scratch_dir("persist", "locked");
    drop(db_conn_at(&dir).expect("a fresh folder opens"));
    let blocker = lock_writes(&dir);

    let attempts = Cell::new(0usize);
    let result = persist_with_retry(&[0, 0, 0], || db_conn_at(&dir), |conn| {
        attempts.set(attempts.get() + 1);
        write_two_prompts(conn)
    });
    assert!(result.is_err(), "a database that stays locked never takes the write");
    assert_eq!(attempts.get(), 4, "one try plus one retry per pause");

    let events = RefCell::new(Vec::new());
    persist_report("prompts", result.as_ref().map(|_| ()).map_err(String::as_str), &|event, kind| {
        events.borrow_mut().push((event.to_string(), kind.to_string()));
    });
    assert_eq!(*events.borrow(), vec![("persist-failed".to_string(), "prompts".to_string())]);
    assert_eq!(persist_failures_now(), vec!["prompts".to_string()], "the window can ask for the state at startup");

    let names = names_in(&dir);
    assert!(
        !names.iter().any(|n| n.starts_with("prompts.json") || n.starts_with("settings.json")),
        "no fallback file may appear next to the database: {names:?}"
    );
    drop(blocker);
    let conn = db_conn_at(&dir).unwrap();
    let rows: i64 = conn.query_row("SELECT COUNT(*) FROM prompts", [], |r| r.get(0)).unwrap();
    assert_eq!(rows, 0, "the refused write left no rows behind");
    drop(conn);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn a_write_that_succeeds_on_a_retry_is_not_reported() {
    let _turn = persist_guard();
    let dir = scratch_dir("persist", "retry-wins");
    drop(db_conn_at(&dir).expect("a fresh folder opens"));
    let blocker = RefCell::new(Some(lock_writes(&dir)));

    let attempts = Cell::new(0usize);
    let result = persist_with_retry(&[0, 0, 0], || db_conn_at(&dir), |conn| {
        attempts.set(attempts.get() + 1);
        if attempts.get() == 3 {
            blocker.borrow_mut().take(); // the other program lets go before the second retry
        }
        write_two_prompts(conn)
    });
    assert!(result.is_ok());
    assert_eq!(attempts.get(), 3, "the first try and the first retry failed, the second retry won");

    let events = RefCell::new(Vec::new());
    persist_report("prompts", Ok(()), &|event, kind| events.borrow_mut().push((event.to_string(), kind.to_string())));
    assert!(events.borrow().is_empty(), "nothing was wrong, so nothing is announced");
    assert!(persist_failures_now().is_empty());
    let conn = db_conn_at(&dir).unwrap();
    let rows: i64 = conn.query_row("SELECT COUNT(*) FROM prompts", [], |r| r.get(0)).unwrap();
    assert_eq!(rows, 2);
    drop(conn);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn a_database_that_cannot_be_opened_is_retried_like_a_locked_one() {
    let _turn = persist_guard();
    let opens = Cell::new(0usize);
    let result = persist_with_retry(&[0, 0, 0], || {
        opens.set(opens.get() + 1);
        None
    }, |_| Ok(()));
    assert_eq!(result.unwrap_err(), "the database could not be opened");
    assert_eq!(opens.get(), 4);
}

#[test]
fn the_failure_is_announced_per_write_and_the_recovery_once_per_kind() {
    let _turn = persist_guard();
    let events = RefCell::new(Vec::new());
    let emit = |event: &str, kind: &str| events.borrow_mut().push(format!("{event}:{kind}"));

    persist_report("prompts", Err("disk full"), &emit);
    persist_report("prompts", Err("disk full"), &emit);
    persist_report("settings", Err("disk full"), &emit);
    assert_eq!(*events.borrow(), ["persist-failed:prompts", "persist-failed:prompts", "persist-failed:settings"]);
    assert_eq!(persist_failures_now(), ["prompts", "settings"], "a kind is listed once however often it failed");

    events.borrow_mut().clear();
    persist_report("prompts", Ok(()), &emit);
    persist_report("prompts", Ok(()), &emit);
    assert_eq!(*events.borrow(), ["persist-recovered:prompts"], "the second success has nothing left to recover");
    assert_eq!(persist_failures_now(), ["settings"], "one kind recovering does not hide the other");
    persist_report("settings", Ok(()), &emit);
    assert!(persist_failures_now().is_empty());
}

#[test]
fn the_window_command_reports_what_failed_so_far() {
    let _turn = persist_guard();
    assert!(persist_failures().is_empty());
    persist_report("trash", Err("disk full"), &|_, _| {});
    assert_eq!(persist_failures(), ["trash"]);
}

#[test]
fn the_retry_schedule_pauses_longer_each_time() {
    assert_eq!(DB_WRITE_BACKOFF_MS.len(), 3, "three retries after the first try");
    assert!(DB_WRITE_BACKOFF_MS.windows(2).all(|pair| pair[0] < pair[1]));
}

// A launch that could not open the database shows an empty library. Saving that emptiness would
// replace the rows that are really there, so the store is locked and a write cannot delete rows
// it never read.
#[test]
fn the_store_of_an_unreadable_database_is_locked_and_deletes_nothing() {
    let dir = scratch_dir("persist", "unavailable");
    {
        let mut conn = db_conn_at(&dir).unwrap();
        db_write_prompts(&mut conn, &numbered_prompts(3), &mut WrittenRows::new()).unwrap();
    }
    let store = unavailable_store();
    assert!(store.prompts.is_empty() && store.prompts_locked);

    let mut conn = db_conn_at(&dir).unwrap();
    db_write_prompts(&mut conn, &store.prompts, &mut store.written.borrow_mut()).unwrap();
    let rows: i64 = conn.query_row("SELECT COUNT(*) FROM prompts", [], |r| r.get(0)).unwrap();
    assert_eq!(rows, 3, "a write that never learned about the rows must not delete them, even with the lock bypassed");
    drop(conn);
    let _ = fs::remove_dir_all(&dir);
}

// The sources of the save and load paths must not bring the file fallback back.
#[test]
fn the_save_and_load_paths_know_no_json_fallback() {
    let save = include_str!("../store_save.rs");
    let load = include_str!("../store_load.rs");
    assert!(!save.contains("write_sealed_json") && !save.contains("prompts.json") && !save.contains("settings.json"));
    assert!(!load.contains("write_sealed_json") && !load.contains("load_store_from_json"), "the load path only imports the legacy files once");
    assert!(save.contains("persist(app, \"prompts\"") && save.contains("persist_all_with(app, &[\"settings\"]"));
}

// A move between prompts and trash is one write; when it fails, both tables are behind.
#[test]
fn a_failed_move_flags_prompts_and_trash_with_one_announcement() {
    let _turn = persist_guard();
    let events = RefCell::new(Vec::new());
    let emit = |event: &str, kind: &str| events.borrow_mut().push(format!("{event}:{kind}"));

    persist_report_all(&["prompts", "trash"], Err("disk full"), &emit);
    assert_eq!(persist_failures_now(), ["prompts", "trash"]);
    assert_eq!(*events.borrow(), ["persist-failed:prompts"], "one failed write is one toast");
    assert!(persist_pending("trash") && persist_pending("prompts"));

    events.borrow_mut().clear();
    persist_report_all(&["prompts", "trash"], Ok(()), &emit);
    assert!(persist_failures_now().is_empty(), "both kinds clear together");
    assert_eq!(*events.borrow(), ["persist-recovered:prompts", "persist-recovered:trash"]);
}

// While the trash table is behind, a prompts-only write would delete the moved prompt's row
// from `prompts` and leave it in neither table. The two tables are written together then.
#[test]
fn a_prompts_write_while_trash_is_behind_commits_both_tables() {
    let _turn = persist_guard();
    assert!(!prompts_write_needs_trash(), "nothing pending: prompts alone");
    persist_report("prompts", Err("disk full"), &|_, _| {});
    assert!(!prompts_write_needs_trash(), "a prompts-only failure is retried by prompts alone");
    persist_report("trash", Err("disk full"), &|_, _| {});
    assert!(prompts_write_needs_trash());

    let src = include_str!("../store_save.rs");
    let body = &src[src.find("pub(crate) fn save_prompts(").unwrap()..src.find("pub(crate) fn save_trash(").unwrap()];
    assert!(body.contains("prompts_write_needs_trash()") && body.contains("save_prompts_and_trash"));
    let both = &src[src.find("fn write_prompts_and_trash(").unwrap()..src.find("pub(crate) fn save_settings(").unwrap()];
    assert!(both.contains("persist_all_with(app, &[\"prompts\", \"trash\"]"), "a failed move reports both tables");
}

// ---- Pending prompt edits are retried in the background and warned about at quit ----

#[test]
fn a_quiet_retry_stays_silent_on_failure_and_announces_the_recovery() {
    let _turn = persist_guard();
    let events = RefCell::new(Vec::new());
    let emit = |event: &str, kind: &str| events.borrow_mut().push(format!("{event}:{kind}"));
    assert!(!persist_pending_prompt_data());

    persist_report_all(&["prompts", "trash"], Err("disk full"), &emit);
    events.borrow_mut().clear();
    assert!(persist_pending_prompt_data());

    persist_outcome(&["prompts", "trash"], Err("still full"), false, &emit);
    assert!(events.borrow().is_empty(), "a background retry that fails again adds no toast");
    assert!(persist_pending_prompt_data(), "and the kinds stay listed");

    persist_outcome(&["prompts", "trash"], Ok(()), false, &emit);
    assert_eq!(*events.borrow(), ["persist-recovered:prompts", "persist-recovered:trash"]);
    assert!(!persist_pending_prompt_data());
}

#[test]
fn settings_alone_are_not_pending_prompt_data() {
    let _turn = persist_guard();
    persist_report("settings", Err("disk full"), &|_, _| {});
    assert!(!persist_pending_prompt_data(), "settings have their own retry");
    persist_report("trash", Err("disk full"), &|_, _| {});
    assert!(persist_pending_prompt_data());
}

// One attempt with no pause, the way the retry tick and the exit flush write.
#[test]
fn a_single_attempt_writes_both_tables_and_clears_the_pending_kinds() {
    let _turn = persist_guard();
    let dir = scratch_dir("persist", "single-attempt");
    drop(db_conn_at(&dir).expect("a fresh folder opens"));
    persist_report_all(&["prompts", "trash"], Err("disk full"), &|_, _| {});

    let blocker = lock_writes(&dir);
    let attempts = Cell::new(0usize);
    let blocked = persist_with_retry(&[], || db_conn_at(&dir), |conn| {
        attempts.set(attempts.get() + 1);
        conn.busy_timeout(Duration::ZERO)?;
        db_write_prompts_and_trash(conn, &numbered_prompts(2), &[], &mut WrittenRows::new())
    });
    assert!(blocked.is_err() && attempts.get() == 1, "no retry, no waiting");
    persist_outcome(&["prompts", "trash"], blocked.as_ref().map(|_| ()).map_err(String::as_str), false, &|_, _| {});
    assert!(persist_pending_prompt_data(), "the lock held, so the edit is still owed");
    drop(blocker);

    let done = persist_with_retry(&[], || db_conn_at(&dir), |conn| {
        db_write_prompts_and_trash(conn, &numbered_prompts(2), &[], &mut WrittenRows::new())
    });
    assert!(done.is_ok());
    persist_outcome(&["prompts", "trash"], Ok(()), false, &|_, _| {});
    assert!(!persist_pending_prompt_data());
    let conn = db_conn_at(&dir).unwrap();
    let rows: i64 = conn.query_row("SELECT COUNT(*) FROM prompts", [], |r| r.get(0)).unwrap();
    assert_eq!(rows, 2);
    drop(conn);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn the_quit_warning_is_due_only_while_edits_are_owed_and_unconfirmed() {
    assert!(quit_unsaved_warning_due(true, false));
    assert!(!quit_unsaved_warning_due(true, true), "the user already chose to leave");
    assert!(!quit_unsaved_warning_due(false, false), "nothing owed, nothing to warn about");
}

// The retry tick, the exit flush and the quit warning are wired up, with the capability and
// the text in every language.
#[test]
fn the_retry_tick_the_exit_flush_and_the_quit_warning_are_wired() {
    let startup = include_str!("../startup.rs");
    assert!(startup.contains("\"prompt-save-retry\"") && startup.contains("retry_pending_prompt_data"));
    let lib = include_str!("../lib.rs");
    let exit = &lib[lib.find("RunEvent::Exit)").unwrap()..];
    assert!(exit.find("retry_pending_prompt_data").unwrap() < exit.find("flush_settings_at_exit").unwrap(), "prompts before settings at exit");
    let last = exit.rfind("flush_settings_at_exit(app)").unwrap();
    assert!(last > exit.find("sync_flush_on_exit(app)").unwrap(), "what the last folder write noted is saved too");
    assert!(lib.contains("bg_ops::confirm_quit_with_unsaved"));
    let quit = include_str!("../bg_ops.rs");
    assert!(quit.contains("\"bg-quit-unsaved\""));
    let caps = include_str!("../../capabilities/default.json");
    assert!(caps.contains("\"allow-confirm-quit-with-unsaved\""));
    for lang in ["de", "en", "es", "fr", "it", "ja", "nl", "pl", "pt", "ro", "tr", "zh"] {
        let file = fs::read_to_string(format!("{}/../ui/i18n/{lang}.js", env!("CARGO_MANIFEST_DIR"))).unwrap();
        assert!(file.contains("persistQuitUnsaved:") && file.contains("persistQuitTitle:"), "{lang} has the quit warning text");
    }
}

// The exit and the session end have seconds, not a back-off schedule: one attempt each, so a
// failing disk cannot hold the store lock or the shutdown for longer than the write itself.
#[test]
fn the_exit_and_session_end_flushes_make_a_single_attempt() {
    let save = include_str!("../store_save.rs").replace("\r\n", "\n");
    let session_end = &save[save.find("pub(crate) fn flush_settings_for_session_end(").unwrap()..];
    let session_end = &session_end[..session_end.find("\n}\n").unwrap()];
    assert!(session_end.contains("flush_settings_once(") && !session_end.contains("flush_settings(app"));
    let at_exit = &save[save.find("pub(crate) fn flush_settings_at_exit(").unwrap()..];
    let at_exit = &at_exit[..at_exit.find("\n}\n").unwrap()];
    assert!(at_exit.contains("flush_settings_once("));
    let once = &save[save.find("fn flush_settings_once(").unwrap()..];
    let once = &once[..once.find("\n}\n").unwrap()];
    assert!(once.contains("write_settings_outcome_with(app, settings, &[]"), "no pause between attempts, and only one");
    assert!(include_str!("../lib.rs").contains("flush_settings_at_exit(app)"));
}

// The write helper never hands a read-only connection to a writer, and the code that only reads
// the live database or a snapshot opens it read-only, so a close cannot checkpoint or touch it.
#[test]
fn writers_use_the_writable_connection_and_readers_open_read_only() {
    let persist_src = include_str!("../store_persist.rs");
    assert!(persist_src.contains("|| db_conn_write(app)") && !persist_src.contains("|| db_conn(app)"));

    let backups = include_str!("../backups.rs");
    for reader in [
        "let n = Connection::open(&path)",
        "let Ok(conn) = Connection::open(path) else { return Vec::new() }",
        "let conn = Connection::open(db).ok()?;",
        "let conn = Connection::open(src).map_err",
    ] {
        assert!(!backups.contains(reader), "a read-only user still opens read-write: {reader}");
    }
    assert!(!include_str!("../snip_data_move.rs").contains("let snap = Connection::open(&from)"));
    assert!(backups.matches("open_db_readonly(").count() >= 4 && include_str!("../snip_data_move.rs").contains("open_db_readonly("));
}

// ---- A leftover file whose startup write was refused stays, is reported, and the next save removes it ----

#[test]
fn a_refused_startup_write_keeps_the_file_reports_and_the_next_save_removes_it() {
    let _turn = persist_guard();
    let dir = scratch_dir("persist", "leftover");
    let (mut conn, written) = db_with_rows(&dir, 3);
    let mut edited = numbered_prompts(2);
    edited[0].name = "Edited while the database was locked".into();
    assert!(write_sealed_json(&dir.join("prompts.json"), &edited));
    assert!(write_sealed_json(&dir.join("settings.json"), &Settings::default()));
    let (_, _, _, startup) = plan_for(&dir, numbered_prompts(3));
    assert!(startup.prompts_fallback.is_some() && startup.settings_fallback.is_some());

    conn.busy_timeout(Duration::ZERO).unwrap();
    let blocker = lock_writes(&dir);
    let failures = apply_startup_writes(&dir, &mut conn, &written, startup, true);
    assert_eq!(failures.iter().map(|(kind, _)| *kind).collect::<Vec<_>>(), ["prompts", "settings"]);
    assert!(dir.join("prompts.json").is_file() && dir.join("settings.json").is_file(), "the only copy of the edits stays");
    assert!(!version_sweep_allowed(&dir, false));

    let events = RefCell::new(Vec::new());
    report_startup_failures(&failures, &|event, kind| events.borrow_mut().push(format!("{event}:{kind}")));
    assert_eq!(*events.borrow(), ["persist-failed:prompts", "persist-failed:settings"], "the window gets the banner and the retry");
    assert_eq!(persist_failures_now(), ["prompts", "settings"]);

    // A later save of the settings takes only the settings file.
    drop(blocker);
    drop_saved_leftovers(&dir, &["settings"]);
    assert!(dir.join("prompts.json").is_file() && !dir.join("settings.json").exists());

    // The prompts save that lands removes the other one, and the next load keeps the database rows.
    db_write_prompts(&mut conn, &edited, &mut written.borrow_mut()).unwrap();
    drop_saved_leftovers(&dir, &["prompts", "trash"]);
    assert!(!dir.join("prompts.json").exists());
    assert!(version_sweep_allowed(&dir, false));
    let (_, _, _, startup) = plan_for(&dir, edited.clone());
    assert!(startup.prompts_fallback.is_none() && startup.settings_fallback.is_none(), "nothing is reconciled at the next load");
    let (rows, ..) = db_load(&conn, &mut WrittenRows::new());
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0].name, "Edited while the database was locked");

    // Nothing is owed any more, so a file that shows up later is left alone.
    fs::write(dir.join("prompts.json"), "x").unwrap();
    drop_saved_leftovers(&dir, &["prompts"]);
    assert!(dir.join("prompts.json").is_file());
    drop(conn);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn a_leftover_whose_startup_write_succeeded_is_removed_at_once() {
    let _turn = persist_guard();
    let dir = scratch_dir("persist", "leftover-ok");
    let (mut conn, written) = db_with_rows(&dir, 3);
    assert!(write_sealed_json(&dir.join("prompts.json"), &numbered_prompts(2)));
    let (_, _, _, startup) = plan_for(&dir, numbered_prompts(3));
    let failures = apply_startup_writes(&dir, &mut conn, &written, startup, true);
    assert!(failures.is_empty());
    assert!(!dir.join("prompts.json").exists());
    assert!(persist_failures_now().is_empty());
    drop(conn);
    let _ = fs::remove_dir_all(&dir);
}

// A file another process holds open without share-delete cannot be removed: it stays pending and
// the next save that lands takes it away, so it is never reconciled over newer database rows.
#[cfg(windows)]
#[test]
fn a_leftover_that_cannot_be_removed_stays_pending_until_a_later_save() {
    use std::os::windows::fs::OpenOptionsExt;
    let _turn = persist_guard();
    let dir = scratch_dir("persist", "leftover-locked");
    let (mut conn, written) = db_with_rows(&dir, 3);
    assert!(write_sealed_json(&dir.join("prompts.json"), &numbered_prompts(2)));
    let (_, _, _, startup) = plan_for(&dir, numbered_prompts(3));

    let holder = fs::OpenOptions::new().read(true).share_mode(1).open(dir.join("prompts.json")).unwrap();
    let failures = apply_startup_writes(&dir, &mut conn, &written, startup, true);
    assert!(failures.is_empty(), "the database write itself landed");
    assert_eq!(prompt_rows(&conn), 2);
    assert!(dir.join("prompts.json").is_file(), "the open file could not be removed");

    drop_saved_leftovers(&dir, &["prompts"]);
    assert!(dir.join("prompts.json").is_file(), "still held, still pending");

    // The app may end while the file is still held: the next load must not read it over the save.
    assert!(leftover_superseded(&dir.join("prompts.json")));
    let (_, _, _, startup) = plan_for(&dir, numbered_prompts(2));
    assert!(startup.prompts_fallback.is_none());

    drop(holder);
    drop_saved_leftovers(&dir, &["prompts", "trash"]);
    assert!(!dir.join("prompts.json").exists(), "the next save removed it");
    assert!(!leftover_superseded(&dir.join("prompts.json")), "the marker goes with the file");
    let (_, _, _, startup) = plan_for(&dir, numbered_prompts(2));
    assert!(startup.prompts_fallback.is_none());
    drop(conn);
    let _ = fs::remove_dir_all(&dir);
}

// An import replaces the rows, so the leftover of a refused startup write must not outlive it.
#[test]
fn an_import_drops_the_leftovers_of_the_halves_it_wrote() {
    let _turn = persist_guard();
    let dir = scratch_dir("persist", "leftover-import");
    let (mut conn, written) = db_with_rows(&dir, 3);
    assert!(write_sealed_json(&dir.join("prompts.json"), &numbered_prompts(2)));
    assert!(write_sealed_json(&dir.join("settings.json"), &Settings::default()));
    let (_, _, _, startup) = plan_for(&dir, numbered_prompts(3));
    conn.busy_timeout(Duration::ZERO).unwrap();
    let blocker = lock_writes(&dir);
    let failures = apply_startup_writes(&dir, &mut conn, &written, startup, true);
    assert_eq!(failures.len(), 2);
    drop(blocker);

    drop_imported_leftovers(&dir, false, true);
    assert!(dir.join("prompts.json").is_file() && !dir.join("settings.json").exists());
    drop_imported_leftovers(&dir, true, false);
    assert!(!dir.join("prompts.json").exists());
    let (_, _, _, startup) = plan_for(&dir, numbered_prompts(3));
    assert!(startup.prompts_fallback.is_none() && startup.settings_fallback.is_none(), "nothing is reconciled over the import");
    drop(conn);
    let _ = fs::remove_dir_all(&dir);
}

// A restore replaces the rows, so the file from before it is moved aside and never reconciled.
#[test]
fn a_restore_sets_the_leftovers_of_the_restored_halves_aside() {
    let _turn = persist_guard();
    let dir = scratch_dir("persist", "leftover-restore");
    let (mut conn, written) = db_with_rows(&dir, 3);
    assert!(write_sealed_json(&dir.join("prompts.json"), &numbered_prompts(2)));
    assert!(write_sealed_json(&dir.join("settings.json"), &Settings::default()));
    let (_, _, _, startup) = plan_for(&dir, numbered_prompts(3));
    conn.busy_timeout(Duration::ZERO).unwrap();
    let blocker = lock_writes(&dir);
    assert_eq!(apply_startup_writes(&dir, &mut conn, &written, startup, true).len(), 2);
    drop(blocker);

    // Only the prompts half comes back: the settings file stays for the next launch.
    set_aside_restored_leftovers(&dir, "data");
    assert!(!dir.join("prompts.json").exists() && dir.join("settings.json").is_file());
    assert_eq!(leftover_names(&dir, "prompts.json.pre-restore-").len(), 1);
    assert!(leftover_names(&dir, "settings.json.pre-restore-").is_empty());
    let (_, _, _, startup) = plan_for(&dir, numbered_prompts(3));
    assert!(startup.prompts_fallback.is_none(), "the restored rows are not reconciled over");

    set_aside_restored_leftovers(&dir, "settings");
    assert!(!dir.join("settings.json").exists());
    assert_eq!(leftover_names(&dir, "settings.json.pre-restore-").len(), 1);

    // Nothing is owed any more: a file that shows up later is left alone by a later save.
    fs::write(dir.join("prompts.json"), format!("{ENC_PREFIX}x")).unwrap();
    drop_saved_leftovers(&dir, &["prompts", "trash", "settings"]);
    assert!(dir.join("prompts.json").is_file());
    set_aside_restored_leftovers(&dir, "all");
    assert!(!dir.join("prompts.json").exists());
    drop(conn);
    let _ = fs::remove_dir_all(&dir);
}

// A refused startup settings write is retried by the flush tick, not left until the next change.
#[test]
fn a_refused_startup_settings_write_is_owed_to_the_flush_tick() {
    let delay = SettingsDelay::new(0);
    owe_refused_startup_settings(&[("prompts", "locked".into())], &delay);
    assert!(!delay.owed(), "a refused prompts write has its own retry");
    owe_refused_startup_settings(&[("prompts", "locked".into()), ("settings", "locked".into())], &delay);
    assert!(delay.owed());
    assert!(!delay.due(), "it waits out the retry back-off");
    assert!(delay.take(true), "a forced flush (exit, backup) still writes it at once");
}

#[test]
fn the_connection_of_a_write_that_went_through_is_handed_on_exactly_once() {
    let _turn = persist_guard();
    let dir = scratch_dir("persist", "handed-on");
    drop(db_conn_at(&dir).expect("a fresh folder opens"));
    let handed = Cell::new(0usize);
    let result = persist_with_retry_then(&[0, 0], || db_conn_at(&dir), write_two_prompts, |conn| {
        handed.set(handed.get() + 1);
        drop(conn);
    });
    assert!(result.is_ok());
    assert_eq!(handed.get(), 1, "the finishing step runs once for the connection that wrote");

    // A first attempt that fails and a retry that works still hand on one connection.
    let handed = Cell::new(0usize);
    let attempts = Cell::new(0usize);
    let result = persist_with_retry_then(
        &[0, 0],
        || db_conn_at(&dir),
        |conn| {
            attempts.set(attempts.get() + 1);
            if attempts.get() == 1 {
                return Err(rusqlite::Error::InvalidQuery);
            }
            write_two_prompts(conn)
        },
        |_| handed.set(handed.get() + 1),
    );
    assert!(result.is_ok());
    assert_eq!((attempts.get(), handed.get()), (2, 1));

    // Every attempt failing hands nothing on: each failed connection is dropped where it was used.
    let handed = Cell::new(0usize);
    let result = persist_with_retry_then(
        &[0],
        || db_conn_at(&dir),
        |_| Err::<(), _>(rusqlite::Error::InvalidQuery),
        |_| handed.set(handed.get() + 1),
    );
    assert!(result.is_err());
    assert_eq!(handed.get(), 0);
}

#[test]
fn a_connection_closed_in_the_background_leaves_its_rows_readable() {
    let _turn = persist_guard();
    let dir = scratch_dir("persist", "bg-close");
    let mut conn = db_conn_at(&dir).expect("a fresh folder opens");
    write_two_prompts(&mut conn).unwrap();
    close_in_background(conn);
    let reopened = db_conn_at(&dir).expect("the folder opens while the close runs");
    let rows: i64 = reopened.query_row("SELECT COUNT(*) FROM prompts", [], |r| r.get(0)).unwrap();
    assert_eq!(rows, 2);
}

// ---- A connection still closing in the background is waited for ----

#[test]
fn a_pending_close_is_waited_for_and_a_short_wait_gives_up() {
    let (release, hold) = std::sync::mpsc::channel::<()>();
    let (done, finished) = std::sync::mpsc::channel::<()>();
    close_with(move || {
        let _ = hold.recv();
        let _ = done.send(());
    });
    assert!(!wait_for_closes(Duration::from_millis(30)), "a close that is still running is reported as pending");
    release.send(()).unwrap();
    assert!(wait_for_closes(Duration::from_secs(10)), "the wait returns once the close is done");
    assert!(finished.try_recv().is_ok(), "the closure had run to its end when the wait returned");
}

#[test]
fn a_wait_with_nothing_pending_returns_at_once() {
    let started = std::time::Instant::now();
    assert!(wait_for_closes(Duration::from_secs(10)));
    assert!(started.elapsed() < Duration::from_secs(5));
}

#[test]
fn a_connection_closed_in_the_background_lets_go_of_the_file() {
    let dir = std::env::temp_dir().join(format!("ps-bgclose-{}", gen_id()));
    fs::create_dir_all(&dir).unwrap();
    let conn = Connection::open(dir.join("data.db")).unwrap();
    conn.execute_batch("PRAGMA journal_mode=WAL; CREATE TABLE t(a); INSERT INTO t VALUES(1);").unwrap();
    close_in_background(conn);
    assert!(wait_for_closes(CLOSE_WAIT));
    // The file can be renamed and the folder removed right after the wait (a sharing violation otherwise).
    fs::rename(dir.join("data.db"), dir.join("moved.db")).unwrap();
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn the_rename_the_remove_the_copy_and_the_exit_wait_for_the_closes() {
    // (file, the code that needs the file free, how far before it the wait must stand)
    for (file, anchor, window) in [
        (include_str!("../backups.rs").replace("\r\n", "\n"), "fn keep_machine_in_staged", 400),
        (include_str!("../snip_data_move.rs").replace("\r\n", "\n"), "fn remove_app_data_in", 200),
        (include_str!("../data_cmds.rs").replace("\r\n", "\n"), "copy_live_store_files(src, dst, &mut landed)", 400),
        (include_str!("../snip_data_move.rs").replace("\r\n", "\n"), "checkpoint_dir(&data_dir(app))", 400),
        (include_str!("../lib.rs").replace("\r\n", "\n"), "remove_own_temp_leftovers();", 400),
    ] {
        let at = file.find(anchor).unwrap_or_else(|| panic!("{anchor} is gone"));
        let (before, after) = (&file[at.saturating_sub(window)..at], &file[at..(at + window).min(file.len())]);
        // The helper's own definition sits after its name, a call site before the work.
        let waits = if anchor.starts_with("fn ") { after } else { before };
        assert!(waits.contains("wait_for_closes(CLOSE_WAIT)"), "{anchor} must wait for the closes first");
    }
    let scrub = include_str!("../data_cmds.rs").replace("\r\n", "\n");
    let scrub = &scrub[scrub.find("pub(crate) fn finish_pending_scrub(").unwrap()..];
    assert!(scrub.find("ConnectionHold::new()").unwrap() < scrub.find("db_conn_write(app)").unwrap(), "the repack is waited for");
}

#[test]
fn unreadable_rows_are_reported_and_named_as_the_refusal() {
    let mut store = unavailable_store();
    UNREADABLE_ROWS.store(0, Ordering::Relaxed);
    assert_eq!(save_refusal(&store), "save-failed", "a database that did not open is a disk matter");
    UNREADABLE_ROWS.store(3, Ordering::Relaxed);
    let status = prompts_lock_view(store.prompts_locked);
    assert!(status.prompts_locked && status.unreadable_rows == 3);
    assert_eq!(save_refusal(&store), "prompts-locked");
    assert_eq!(export_guard(&store), Err("export-prompts-locked".to_string()));
    store.prompts_locked = false;
    let lifted = prompts_lock_view(store.prompts_locked);
    assert!(!lifted.prompts_locked && lifted.unreadable_rows == 0);
    assert_eq!(save_refusal(&store), "save-failed");
    assert_eq!(export_guard(&store), Ok(()));
    UNREADABLE_ROWS.store(0, Ordering::Relaxed);
}

#[test]
fn a_connection_a_background_job_holds_is_waited_for() {
    let held = ConnectionHold::new();
    assert!(!wait_for_closes(Duration::from_millis(30)), "the job still holds the file");
    let job = std::thread::spawn(move || {
        while !closes_awaited() {
            std::thread::sleep(Duration::from_millis(5));
        }
        drop(held);
    });
    assert!(wait_for_closes(Duration::from_secs(10)), "the job stops because something waits");
    job.join().unwrap();
}

// A file whose startup write failed is owed a removal; once the database has moved past it, it is
// set aside instead.
#[test]
fn a_leftover_owed_a_removal_is_kept_once_it_is_superseded() {
    use std::os::windows::fs::OpenOptionsExt;
    let hold = |path: PathBuf, share: u32| fs::OpenOptions::new().read(true).share_mode(share).open(path).unwrap();
    let _turn = persist_guard();
    let dir = scratch_dir("persist", "fallback-owed-superseded");
    let (mut conn, written) = db_with_rows(&dir, 3);
    assert!(write_sealed_json(&dir.join("prompts.json"), &numbered_prompts(2)));
    assert!(write_sealed_json(&dir.join("settings.json"), &Settings::default()));
    let (_, _, _, startup) = plan_for(&dir, numbered_prompts(3));
    conn.busy_timeout(Duration::ZERO).unwrap();
    let blocker = lock_writes(&dir);
    assert_eq!(apply_startup_writes(&dir, &mut conn, &written, startup, true).len(), 2);
    drop(blocker);

    // Prompts: a restore cannot rename the held file.
    let pinned = hold(dir.join("prompts.json"), 1);
    set_aside_restored_leftovers(&dir, "data");
    drop(pinned);
    drop_saved_leftovers(&dir, &["prompts", "trash"]);
    assert!(dir.join("prompts.json").is_file(), "kept after the restore");

    // Settings: a load could not read the held file, then the session saves.
    let held = hold(dir.join("settings.json"), 0);
    let _ = plan_for(&dir, numbered_prompts(3));
    drop(held);
    drop_saved_leftovers(&dir, &["settings"]);
    drop_saved_leftovers(&dir, &["settings"]);
    assert!(dir.join("settings.json").is_file(), "kept after the save");

    let (_, _, _, startup) = plan_for(&dir, numbered_prompts(3));
    apply_startup_writes(&dir, &mut conn, &written, startup, true);
    assert_eq!(leftover_names(&dir, "prompts.json.superseded-").len(), 1);
    assert_eq!(leftover_names(&dir, "settings.json.superseded-").len(), 1);
    drop(conn);
    let _ = fs::remove_dir_all(&dir);
}
