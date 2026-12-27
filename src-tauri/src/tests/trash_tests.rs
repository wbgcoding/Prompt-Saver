use super::*;

#[test]
fn the_wipe_repack_waits_out_a_connection_that_briefly_holds_the_write_lock() {
    let dir = std::env::temp_dir().join(format!("{}-test-scrub-busy-{}", brand::SLUG, std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let db = dir.join("data.db");
    let conn = Connection::open(&db).unwrap();
    conn.query_row("PRAGMA journal_mode=WAL", [], |_| Ok(())).unwrap();
    conn.execute_batch("CREATE TABLE prompts(id TEXT PRIMARY KEY, data TEXT NOT NULL); INSERT INTO prompts VALUES ('a', 'x');").unwrap();
    conn.execute("DELETE FROM prompts", []).unwrap();
    conn.execute_batch("PRAGMA busy_timeout=0;").unwrap();
    let (locked_tx, locked_rx) = std::sync::mpsc::channel();
    let other = db.clone();
    let holder = std::thread::spawn(move || {
        let c2 = Connection::open(&other).unwrap();
        c2.execute_batch("BEGIN IMMEDIATE;").unwrap();
        locked_tx.send(()).unwrap();
        std::thread::sleep(std::time::Duration::from_millis(400));
        c2.execute_batch("COMMIT;").unwrap();
    });
    locked_rx.recv().unwrap();
    assert!(scrub_freed_pages(&conn), "a short busy spell must not fail the repack");
    holder.join().unwrap();
    drop(conn);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_wipe_counts_as_incomplete_only_while_rows_are_left() {
    let conn = Connection::open_in_memory().unwrap();
    assert!(db_conn_init_schema(&conn));
    assert!(!data_wipe_rows_left(&conn), "an empty store has no rows left");
    db_add_version(&conn, "a", 1, "N", "t", &[], 5).unwrap();
    assert!(data_wipe_rows_left(&conn), "a surviving row keeps the wipe incomplete");
    wipe_data_tables(&conn);
    assert!(!data_wipe_rows_left(&conn));
}

#[test]
fn the_wipe_repack_gives_up_within_its_budget_and_finishes_on_the_next_start() {
    let dir = std::env::temp_dir().join(format!("{}-test-scrub-budget-{}", brand::SLUG, std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let db = dir.join("data.db");
    let conn = Connection::open(&db).unwrap();
    conn.query_row("PRAGMA journal_mode=WAL", [], |_| Ok(())).unwrap();
    conn.execute_batch("CREATE TABLE prompts(id TEXT PRIMARY KEY, data TEXT NOT NULL); INSERT INTO prompts VALUES ('a', 'x');").unwrap();
    conn.execute("DELETE FROM prompts", []).unwrap();
    // A lock wait far longer than the budget: an uncapped statement would blow the bound
    // below, while a slow runner's scheduling noise does not.
    conn.execute_batch("PRAGMA busy_timeout=10000;").unwrap();
    let (locked_tx, locked_rx) = std::sync::mpsc::channel();
    let (release_tx, release_rx) = std::sync::mpsc::channel::<()>();
    let other = db.clone();
    let holder = std::thread::spawn(move || {
        let c2 = Connection::open(&other).unwrap();
        c2.execute_batch("BEGIN IMMEDIATE;").unwrap();
        locked_tx.send(()).unwrap();
        let _ = release_rx.recv_timeout(std::time::Duration::from_secs(20));
        c2.execute_batch("COMMIT;").unwrap();
    });
    locked_rx.recv().unwrap();
    // A writer that never lets go: the repack stops at its budget instead of waiting on
    // 25 tries of 3 s each.
    let started = std::time::Instant::now();
    assert!(!scrub_freed_pages_within(&conn, std::time::Duration::from_millis(300)));
    assert!(started.elapsed() < std::time::Duration::from_secs(5), "the wait is capped, took {:?}", started.elapsed());
    // The unfinished scrub leaves a marker; the next start finishes it once the writer is gone.
    assert!(!finish_pending_scrub_in(&dir, &conn), "no marker, nothing to do");
    mark_scrub_pending(&dir);
    assert!(scrub_pending_marker(&dir).exists());
    release_tx.send(()).unwrap();
    holder.join().unwrap();
    assert!(finish_pending_scrub_in(&dir, &conn));
    assert!(!scrub_pending_marker(&dir).exists(), "the marker goes once the scrub worked");
    drop(conn);
    let _ = std::fs::remove_dir_all(&dir);

    // delete_all_data marks an unfinished scrub, and the start-up runs the pending one.
    let data = include_str!("../data_cmds.rs").replace("\r\n", "\n");
    let at = data.find("pub(crate) async fn delete_all_data").unwrap();
    let body = &data[at..];
    let body = &body[..body.find("\n}\n").unwrap()];
    let owed = body.find("mark_scrub_pending(").expect("the repack is noted");
    assert!(owed < body.find("lock(&state)").unwrap(), "the repack is owed before the first row goes");
    assert!(include_str!("../startup.rs").replace("\r\n", "\n").contains("finish_pending_scrub("), "the start-up finishes it");

    // Turning a prompt confidential rewrites its row; the freed plain text is scrubbed the same way.
    let vault = include_str!("../vault_unlock.rs").replace("\r\n", "\n");
    let at = vault.find("pub(crate) async fn set_prompt_secret").unwrap();
    let body = &vault[at..];
    let body = &body[..body.find("\n}\n").unwrap()];
    let secret_branch = &body[body.find("if secret {").unwrap()..];
    let repack = secret_branch.find("scrub_and_settle(").expect("the conversion repacks the database");
    let owed = secret_branch.find("mark_scrub_pending(").expect("the repack is noted");
    assert!(owed < secret_branch.find("std::thread::spawn").unwrap() && owed < repack, "the repack is owed before it starts");
}

#[test]
fn a_scrub_leaves_a_debt_noted_while_it_ran_to_its_own_repack() {
    let dir = std::env::temp_dir().join(format!("{}-test-scrub-newer-{}", brand::SLUG, std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let db = dir.join("data.db");
    let conn = Connection::open(&db).unwrap();
    conn.query_row("PRAGMA journal_mode=WAL", [], |_| Ok(())).unwrap();
    conn.execute_batch("CREATE TABLE prompts(id TEXT PRIMARY KEY, data TEXT NOT NULL); BEGIN IMMEDIATE;").unwrap();
    mark_scrub_pending(&dir);
    let (other_db, other_dir) = (db.clone(), dir.clone());
    let repack = std::thread::spawn(move || finish_pending_scrub_in(&other_dir, &Connection::open(&other_db).unwrap()));
    // The repack is waiting for the write lock when the next debt is noted.
    std::thread::sleep(std::time::Duration::from_millis(1000));
    mark_scrub_pending(&dir);
    conn.execute_batch("COMMIT;").unwrap();
    assert!(repack.join().unwrap(), "the repack itself worked");
    assert!(scrub_pending_marker(&dir).exists(), "the newer debt is still owed");
    assert!(finish_pending_scrub_in(&dir, &conn));
    assert!(!scrub_pending_marker(&dir).exists());
    drop(conn);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_reset_keeps_a_trash_that_never_empties_itself() {
    let mut old = Settings::default();
    old.ui_values.insert("trashRetentionDays".into(), 0.0);
    assert_eq!(trash_retention_secs(&settings_after_reset(&old)), None, "never-purge survives a reset");
    old.ui_values.insert("trashRetentionDays".into(), 365.0);
    assert_eq!(trash_retention_secs(&settings_after_reset(&old)), Some(365 * 86_400));
    old.ui_values.insert("trashRetentionDays".into(), 7.0);
    assert_eq!(trash_retention_secs(&settings_after_reset(&old)), Some(30 * 86_400), "a shorter window takes the default");
}

// The installed app can be running in the tray: its newest rows may exist only in data.db-wal,
// and a plain file copy of data.db would miss them.
#[test]
fn adopting_a_running_store_takes_a_snapshot_with_its_wal_rows() {
    let root = std::env::temp_dir().join(format!("{}-test-adopt-live-{}", brand::SLUG, std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let (src, dst) = (root.join("src"), root.join("dst"));
    std::fs::create_dir_all(&src).unwrap();
    std::fs::create_dir_all(&dst).unwrap();
    let live = db_conn_at(&src).unwrap();
    live.execute("PRAGMA wal_autocheckpoint=0", []).ok();
    live.execute("INSERT INTO meta(key, value) VALUES('wal_probe', '1')", []).unwrap();
    let mut landed = false;
    copy_live_store_files(&src, &dst, &mut landed).unwrap();
    assert!(landed);
    assert!(!dst.join("data.db.adopting").exists(), "the staging file is gone");
    let copy = Connection::open(dst.join("data.db")).unwrap();
    let n: i64 = copy.query_row("SELECT COUNT(*) FROM meta WHERE key='wal_probe'", [], |r| r.get(0)).unwrap();
    assert_eq!(n, 1, "the row that only lived in the log is in the adopted database");
    // A source that is no database lands nothing, so the caller keeps the store it has.
    let bad = root.join("bad");
    let bad_dst = root.join("bad_dst");
    std::fs::create_dir_all(&bad).unwrap();
    std::fs::create_dir_all(&bad_dst).unwrap();
    std::fs::write(bad.join("data.db"), b"not a database at all, just text").unwrap();
    let mut landed = false;
    assert!(copy_live_store_files(&bad, &bad_dst, &mut landed).is_err());
    assert!(!landed && !bad_dst.join("data.db").exists());
    drop(copy);
    drop(live);
    let _ = std::fs::remove_dir_all(&root);
}

// The deciding empty-library check and the swap run under one hold of the store lock, so a prompt added in
// between cannot be replaced by the adopted database.
#[test]
fn adopting_checks_and_swaps_under_one_store_lock() {
    let src = include_str!("../data_cmds.rs").replace("\r\n", "\n");
    let at = src.find("pub(crate) fn takeover_apply").unwrap();
    let body = &src[at..];
    let body = &body[..body.find("\n}\n").unwrap()];
    let adopt = &body[body.find("let mut store = lock(&state);").unwrap()..body.find("if remember ").unwrap()];
    let adopt = &adopt[..adopt.find("drop(store);").unwrap()];
    assert_eq!(adopt.matches("lock(&state)").count(), 1, "one acquisition for check and swap");
    assert!(adopt.find("lock(&state)").unwrap() < adopt.find("takeover_store_empty").unwrap());
    assert!(adopt.find("takeover_store_empty").unwrap() < adopt.find("copy_live_store_files").unwrap());
    assert!(adopt.find("copy_live_store_files").unwrap() < adopt.find("*store = fresh").unwrap());
}

// ---- Orphan sweep and retained backup snapshots ----

fn snap_dirs(tag: &str) -> (PathBuf, PathBuf, PathBuf) {
    let base = std::env::temp_dir().join(format!("ps-snaprefs-{}-{}-{}", tag, std::process::id(), gen_id()));
    let files = base.join("files");
    let backups = base.join("backups");
    std::fs::create_dir_all(&files).unwrap();
    std::fs::create_dir_all(&backups).unwrap();
    (base, files, backups)
}

fn snap_file(files: &Path, name: &str) -> PathBuf {
    let p = files.join(format!("p1760000000000000000_0_{name}"));
    std::fs::write(&p, b"x").unwrap();
    p
}

// A snapshot folder whose prompts table holds one prompt per attachment, in one plain unsealed row each.
pub(super) fn write_snapshot(backups: &Path, stamp: &str, attachments: &[&Path]) -> PathBuf {
    let folder = backups.join(stamp);
    std::fs::create_dir_all(&folder).unwrap();
    let raw = folder.join("raw.db");
    let conn = Connection::open(&raw).unwrap();
    conn.execute_batch(
        "CREATE TABLE prompts(id TEXT PRIMARY KEY, ord INTEGER NOT NULL, data TEXT NOT NULL);
         CREATE TABLE trash(id TEXT PRIMARY KEY, ord INTEGER NOT NULL, data TEXT NOT NULL);",
    )
    .unwrap();
    for (i, a) in attachments.iter().enumerate() {
        let p = Prompt { id: format!("p{i}"), file_path: a.to_string_lossy().to_string(), ..Default::default() };
        conn.execute("INSERT INTO prompts VALUES (?1, ?2, ?3)", rusqlite::params![p.id, i as i64, serde_json::to_string(&p).unwrap()]).unwrap();
    }
    drop(conn);
    gzip_to(&raw, &folder.join(BACKUP_DB_GZ)).unwrap();
    std::fs::remove_file(&raw).unwrap();
    folder
}

fn sweep_with_snapshots(files: &Path, backups: &Path, data: &Path) {
    let empty = std::collections::HashSet::new();
    sweep_orphan_files_in(files, &empty, || Some(std::collections::HashSet::new()), || snapshot_file_refs(backups, data));
}

#[test]
fn a_file_only_a_retained_snapshot_references_survives_the_sweep_until_the_snapshot_is_gone() {
    let (base, files, backups) = snap_dirs("keep");
    let kept = snap_file(&files, "kept.txt");
    let loose = snap_file(&files, "loose.txt");
    let folder = write_snapshot(&backups, "2026-01-01_00-00-00", &[&kept]);
    sweep_with_snapshots(&files, &backups, &base);
    assert!(kept.is_file(), "a snapshot still needs this attachment");
    assert!(!loose.exists(), "nothing references this one");
    std::fs::remove_dir_all(&folder).unwrap();
    sweep_with_snapshots(&files, &backups, &base);
    assert!(!kept.exists(), "once the snapshot is gone its references stop protecting the file");
    let _ = std::fs::remove_dir_all(&base);
}

#[test]
fn an_unreadable_snapshot_keeps_the_files_older_than_it() {
    let (base, files, backups) = snap_dirs("unreadable");
    let old = snap_file(&files, "old.txt");
    let folder = backups.join("2026-01-01_00-00-00");
    std::fs::create_dir_all(&folder).unwrap();
    let db = folder.join(BACKUP_DB_GZ);
    std::fs::write(&db, b"not a gzip stream").unwrap();
    let set_age = |ahead_secs: i64| {
        let now = std::time::SystemTime::now();
        let t = if ahead_secs >= 0 { now + Duration::from_secs(ahead_secs as u64) } else { now - Duration::from_secs((-ahead_secs) as u64) };
        std::fs::File::options().write(true).open(&db).unwrap().set_modified(t).unwrap();
    };
    set_age(3600);
    sweep_with_snapshots(&files, &backups, &base);
    assert!(old.is_file(), "a file that existed when the unreadable snapshot was made must stay");
    // A file made after that snapshot cannot be in it.
    set_age(-3600);
    sweep_with_snapshots(&files, &backups, &base);
    assert!(!old.exists(), "a file newer than every unreadable snapshot is swept as before");
    let _ = std::fs::remove_dir_all(&base);
}

// The pills and folders on screen read the tile font and size only on a settings-changed event.
#[test]
fn changing_the_tile_style_tells_the_floating_windows() {
    let src = include_str!("../settings_cmds.rs").replace("\r\n", "\n");
    let body = &src[src.find("pub(crate) fn set_tile_style").unwrap()..];
    let body = &body[..body.find("\n}\n").unwrap()];
    assert!(body.contains("notify_float_settings(&app)"));
}

// An unreadable settings row stands in as defaults (30 days of trash), which may be far shorter
// than what the user chose: the startup sweep must leave the trash alone then.
#[test]
fn the_startup_trash_sweep_waits_while_the_settings_row_is_unreadable() {
    assert!(!startup_trash_sweep_allowed(true));
    assert!(startup_trash_sweep_allowed(false));
    let src = include_str!("../store_load.rs").replace("\r\n", "\n");
    let guard = src.find("if startup_trash_sweep_allowed(settings_unreadable) {").unwrap();
    let sweep = src[guard..].find("sweep_trash(app, &mut store);").unwrap();
    assert!(sweep < 120, "the sweep call sits inside the guard");
}

#[test]
fn a_purge_erases_the_history_of_gone_prompts_only() {
    let with_id = |id: &str| Prompt { id: id.to_string(), ..Prompt::default() };
    // "a" sits in the trash and also lives (a stale row, or a legacy entry sharing its id).
    let live = vec![with_id("a")];
    let trash = vec![with_id("a"), with_id("b")];
    let ids = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
    assert_eq!(ids_gone_for_good(&trash, &live, &ids(&["a", "b"])), ids(&["b"]));
    assert_eq!(ids_gone_for_good(&trash, &live, &ids(&["b"])), ids(&["b"]));
    assert!(ids_gone_for_good(&trash, &live, &ids(&["x"])).is_empty(), "an id in neither list");
    // A stale row: the prompt is live again and no longer in the trash.
    assert!(ids_gone_for_good(&[], &live, &ids(&["a"])).is_empty());
}

// A cleanup whose purge could not be saved is a failure, not "nothing to clean up": the entries
// stay and the user must be told. The file list is read before the purge (so the caller can size
// the files after the lock is gone) and a nothing-due run is Ok(None).
#[test]
fn the_trash_cleanup_reports_a_failed_purge_and_keeps_the_nothing_due_case_apart() {
    use super::backup_import_common::test_prompt;
    let now = 10_000_000u64;
    let build = || {
        let mut settings = Settings::default();
        settings.migrate();
        settings.ui_values.insert("trashRetentionDays".to_string(), 1.0);
        let mut old = test_prompt("old");
        old.trashed_at = now - 1_000_000;
        old.file_path = "C:\\Clips\\old.png".to_string();
        let mut fresh = test_prompt("fresh");
        fresh.trashed_at = now - 100;
        Store { prompts: Vec::new(), trash: vec![old, fresh], settings, prompts_locked: false, search_index: Default::default(), written: Default::default() }
    };
    let mut store = build();
    let err = sweep_trash_core(&mut store, now, |_, ids| {
        assert_eq!(ids, ["old".to_string()]);
        Err("save-failed".to_string())
    });
    assert_eq!(err.err().as_deref(), Some("save-failed"));
    let mut store = build();
    let swept = sweep_trash_core(&mut store, now, |s, ids| {
        s.trash.retain(|p| !ids.contains(&p.id));
        Ok(None)
    })
    .unwrap()
    .expect("one stale entry");
    assert_eq!((swept.count, swept.file_paths.clone()), (1, vec!["C:\\Clips\\old.png".to_string()]));
    assert_eq!(store.trash.len(), 1);
    // Nothing old enough, or retention off: nothing due, the purge is never called.
    let mut store = build();
    assert!(sweep_trash_core(&mut store, now - 950_000, |_, _| panic!("no purge")).unwrap().is_none());
    store.settings.ui_values.insert("trashRetentionDays".to_string(), 0.0);
    assert!(sweep_trash_core(&mut store, now, |_, _| panic!("no purge")).unwrap().is_none());
}

#[test]
fn a_data_wipe_with_folder_sync_on_does_not_bring_the_prompts_back() {
    use super::md_sync_multi_common::*;
    let mut rig = Rig::new();
    let live = rig.a.add("Live", "text");
    let trashed = rig.a.add("Trashed", "other");
    rig.settle();
    rig.a.delete(&trashed);
    // The app closes before the folder has heard of the delete or the wipe.
    wipe_store_prompts(&mut rig.a.lock());
    rig.a.restart();
    let (prompts, trash, settings) = {
        let s = rig.a.lock();
        (s.prompts.clone(), s.trash.clone(), s.settings.clone())
    };
    assert!(sync_seed_owed(&rig.dir, &prompts, &trash, &settings), "the leftover files owe a write");
    rig.a.start(&rig.dir);
    rig.settle();
    for id in [&live, &trashed] {
        assert!(rig.a.get(id).is_none(), "a wiped prompt came back from the folder");
        assert!(rig.b.get(id).is_none(), "the other machine still holds a wiped prompt");
        assert!(!leftover_of(&rig, id).exists(), "the file of a wiped prompt stayed in the folder");
    }
}

#[test]
fn a_jump_of_the_clock_pauses_the_age_purges_for_three_days() {
    let conn = Connection::open_in_memory().unwrap();
    conn.execute_batch("CREATE TABLE meta(key TEXT PRIMARY KEY, value TEXT)").unwrap();
    let (day, start) = (86_400, 1_700_000_000);
    assert!(purge_clock_check(&conn, start, true), "a first start has nothing to compare with");
    assert!(purge_clock_check(&conn, start + 30 * day, true), "30 days is still a normal gap");
    let jumped = start + 395 * day;
    assert!(!purge_clock_check(&conn, jumped, true), "a year ahead purges nothing");
    assert!(!purge_clock_check(&conn, jumped + 60, true), "a second start with the same wrong date purges nothing");
    assert!(!purge_clock_check(&conn, jumped + 2 * day, true));
    assert!(purge_clock_check(&conn, jumped + 3 * day, true), "a real long absence purges three days later");
    // A clock that goes back ends the pause.
    assert!(!purge_clock_check(&conn, jumped + 100 * day, true));
    assert!(purge_clock_check(&conn, jumped + 4 * day, true));
    // An earlier date is recorded too, so the way forward from it counts as a gap again.
    assert!(purge_clock_check(&conn, start, true));
    assert!(!purge_clock_check(&conn, jumped, true));
    // Without the right to write nothing is recorded.
    assert!(!purge_clock_check(&conn, jumped + 100 * day, false));
    assert!(!purge_clock_check(&conn, jumped + day, false), "the pause seen earlier still holds");
    assert!(purge_clock_check(&conn, jumped + 3 * day, false));
}

#[test]
fn every_automatic_age_purge_stands_still_after_a_clock_jump() {
    let body = |src: &str, head: &str| -> String {
        let src = src.replace("\r\n", "\n");
        let rest = &src[src.find(head).expect("function")..];
        rest[..rest.find("\n}\n").unwrap()].to_string()
    };
    assert!(body(include_str!("../trash.rs"), "fn sweep_trash(app").contains("age_purges_paused()"));
    assert!(body(include_str!("../store_stats.rs"), "fn db_usage_daily_record(").contains("!age_purges_paused()"));
    assert!(include_str!("../copy.rs").contains("cutoff.filter(|_| !age_purges_paused())"));
    let load = include_str!("../store_load.rs");
    let checked = load.find("pause_age_purges_after_clock_jump(&conn").expect("the load compares the clock");
    let trimmed = load.find("cutoff.filter(|_| !age_purges_paused())").expect("the start-up trim asks");
    assert!(checked < trimmed && checked < load.find("sweep_trash(app, &mut store)").unwrap());
}

// ---- deleting for good and the version history ----

fn history_db() -> Connection {
    let conn = Connection::open_in_memory().unwrap();
    assert!(db_conn_init_schema(&conn));
    db_add_version(&conn, "a", 1, "A", "plain a", &["entry a".to_string()], 5).unwrap();
    db_add_version(&conn, "b", 1, "B", "plain b", &[], 5).unwrap();
    conn
}

#[test]
fn a_purge_takes_only_that_prompts_history_and_a_failed_save_takes_nothing() {
    let conn = history_db();
    let mut store = super::data_lock_common::blank_store();
    for id in ["a", "b"] {
        store.trash.push(Prompt { id: id.into(), ..Default::default() });
    }
    store.settings.rotate_pos.insert("a".into(), 1);
    let ids = vec!["a".to_string()];
    assert!(purge_core(&mut store, &ids, |_, _| false, || Some(&conn)).is_err());
    assert_eq!(store.trash.len(), 2, "a failed save keeps the entry");
    assert!(store.settings.rotate_pos.contains_key("a"), "and its rotation position");
    assert_eq!(db_list_versions(&conn, "a").len(), 1, "and its history");

    purge_core(&mut store, &ids, |_, _| true, || Some(&conn)).unwrap();
    assert_eq!(store.trash.iter().map(|p| p.id.as_str()).collect::<Vec<_>>(), ["b"]);
    assert!(!store.settings.rotate_pos.contains_key("a"));
    assert!(db_list_versions(&conn, "a").is_empty(), "the text of a purged prompt stayed in the history");
    assert_eq!(db_list_versions(&conn, "b").len(), 1);
}

#[test]
fn a_history_that_cannot_be_sealed_stays_and_is_sealed_at_the_next_unlock() {
    let mut conn = history_db();
    let key = [7u8; 32];
    conn.execute_batch("CREATE TRIGGER no_seal BEFORE UPDATE ON prompt_versions BEGIN SELECT RAISE(ABORT, 'no'); END;")
        .unwrap();
    assert!(seal_versions_logged(&mut conn, "a", &key).is_none(), "the caller has to hear about it");
    assert_eq!(db_list_versions(&conn, "a")[0].text, "plain a", "a failed seal deletes nothing");
    assert_eq!(db_list_versions(&conn, "b")[0].text, "plain b");

    conn.execute_batch("DROP TRIGGER no_seal;").unwrap();
    let secret = Prompt { id: "a".into(), secret: true, ..Default::default() };
    assert_eq!(seal_confidential_versions(&mut conn, std::slice::from_ref(&secret), &key), 1);
    assert_ne!(db_list_versions(&conn, "a")[0].text, "plain a", "no plain text is left behind");
    assert_eq!(db_list_versions(&conn, "b")[0].text, "plain b", "other prompts keep their history");
}
