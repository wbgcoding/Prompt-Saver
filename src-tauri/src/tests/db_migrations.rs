use super::*;
use rusqlite::OpenFlags;

// ---- Numbered database migrations ----

fn column_exists(conn: &Connection, table: &str, column: &str) -> bool {
    conn.prepare(&format!("SELECT 1 FROM pragma_table_info('{table}') WHERE name = '{column}'"))
        .unwrap()
        .exists([])
        .unwrap()
}

fn table_exists(conn: &Connection, table: &str) -> bool {
    conn.prepare("SELECT 1 FROM sqlite_schema WHERE type = 'table' AND name = ?1").unwrap().exists([table]).unwrap()
}

fn set_version(conn: &Connection, version: i32) {
    conn.pragma_update(None, "user_version", version).unwrap();
}

// The schema as it was before the two probed columns existed, with no version stamp.
fn write_old_database(path: &Path) {
    let conn = Connection::open(path).unwrap();
    conn.execute_batch(
        "CREATE TABLE prompts(id TEXT PRIMARY KEY, ord INTEGER NOT NULL, data TEXT NOT NULL);
         CREATE TABLE meta(key TEXT PRIMARY KEY, value TEXT NOT NULL);
         CREATE TABLE copy_log(ts INTEGER NOT NULL, id TEXT NOT NULL);
         CREATE TABLE prompt_versions(id INTEGER PRIMARY KEY AUTOINCREMENT, prompt_id TEXT NOT NULL, ts INTEGER NOT NULL, name TEXT NOT NULL, text TEXT NOT NULL);
         CREATE TABLE edit_state(id TEXT PRIMARY KEY, kind TEXT NOT NULL, target TEXT NOT NULL, size INTEGER NOT NULL, mtime INTEGER NOT NULL, ops TEXT NOT NULL, updated_at INTEGER NOT NULL);
         INSERT INTO prompts VALUES('p1', 0, '{}');
         INSERT INTO meta VALUES('settings', 'OLD-SETTINGS');
         INSERT INTO copy_log VALUES(5, 'p1');
         INSERT INTO prompt_versions(prompt_id, ts, name, text) VALUES('p1', 7, 'first', 'old text');
         INSERT INTO edit_state VALUES('e1', 'video', 'E:/a.mp4', 1, 2, '{}', 3);",
    )
    .unwrap();
}

// A database a later app version stamped and wrote to; its layout is unknown to this one.
fn write_newer_database(path: &Path) {
    let conn = Connection::open(path).unwrap();
    conn.execute_batch(
        "CREATE TABLE prompts(id TEXT PRIMARY KEY, ord INTEGER NOT NULL, data TEXT NOT NULL, extra TEXT);
         INSERT INTO prompts VALUES('future', 0, '{}', 'x');",
    )
    .unwrap();
    set_version(&conn, LATEST_DB_VERSION + 1);
}

#[test]
fn a_database_from_before_the_version_stamp_keeps_its_rows_and_gets_the_latest_version() {
    let dir = scratch_dir("db-migrations", "unversioned");
    // Exactly today's schema, no stamp: what every install has on disk before this change.
    {
        let conn = Connection::open(dir.join("data.db")).unwrap();
        assert!(db_conn_init_schema(&conn));
        conn.execute_batch("INSERT INTO prompts VALUES('p1', 0, '{}'); INSERT INTO copy_log VALUES(5, 'p1');").unwrap();
        set_version(&conn, 0);
    }
    let conn = db_conn_at(&dir).expect("an unversioned database opens");
    assert_eq!(db_schema_version(&conn).unwrap(), LATEST_DB_VERSION);
    let ids: i64 = conn.query_row("SELECT COUNT(*) FROM prompts WHERE id = 'p1'", [], |r| r.get(0)).unwrap();
    assert_eq!(ids, 1, "the row survives the upgrade");
    let log: i64 = conn.query_row("SELECT COUNT(*) FROM copy_log", [], |r| r.get(0)).unwrap();
    assert_eq!(log, 1);
    let journal: String = conn.pragma_query_value(None, "journal_mode", |r| r.get(0)).unwrap();
    assert_eq!(journal, "wal", "the journal mode is still set on open");
    drop(conn);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn an_old_database_missing_the_probed_columns_is_upgraded_in_place() {
    let dir = scratch_dir("db-migrations", "old-columns");
    write_old_database(&dir.join("data.db"));
    let conn = db_conn_at(&dir).expect("an old database opens");
    assert_eq!(db_schema_version(&conn).unwrap(), LATEST_DB_VERSION);
    assert!(column_exists(&conn, "prompt_versions", "variants"));
    assert!(column_exists(&conn, "edit_state", "vetted"));
    for table in ["trash", "usage_daily", "clip_inbox", "editor_drafts"] {
        assert!(table_exists(&conn, table), "{table} is created by the first step");
    }
    let variants: String = conn.query_row("SELECT variants FROM prompt_versions WHERE prompt_id = 'p1'", [], |r| r.get(0)).unwrap();
    assert_eq!(variants, "", "an old version row takes the column default");
    let name: String = conn.query_row("SELECT name FROM prompt_versions WHERE prompt_id = 'p1'", [], |r| r.get(0)).unwrap();
    assert_eq!(name, "first");
    let settings: String = conn.query_row("SELECT value FROM meta WHERE key = 'settings'", [], |r| r.get(0)).unwrap();
    assert_eq!(settings, "OLD-SETTINGS");
    let state: i64 = conn.query_row("SELECT COUNT(*) FROM edit_state WHERE id = 'e1' AND vetted IS NULL", [], |r| r.get(0)).unwrap();
    assert_eq!(state, 1);
    drop(conn);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn a_fresh_database_is_stamped_with_the_latest_version_and_reopens_unchanged() {
    let dir = scratch_dir("db-migrations", "fresh");
    let conn = db_conn_at(&dir).expect("a fresh folder opens");
    assert_eq!(db_schema_version(&conn).unwrap(), LATEST_DB_VERSION);
    conn.execute_batch("INSERT INTO prompts VALUES('p1', 0, '{}');").unwrap();
    drop(conn);
    let again = db_conn_at(&dir).expect("the same folder opens again");
    assert_eq!(db_schema_version(&again).unwrap(), LATEST_DB_VERSION);
    let rows: i64 = again.query_row("SELECT COUNT(*) FROM prompts", [], |r| r.get(0)).unwrap();
    assert_eq!(rows, 1, "a second open does not touch the data");
    assert!(migrate_db(&again).is_ok(), "running the migrations on an up-to-date file is a no-op");
    drop(again);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn the_migration_table_is_numbered_without_gaps_from_one() {
    let source = include_str!("../store_db.rs").replace("\r\n", "\n");
    let table = source.split("const MIGRATIONS: &[Migration] = &[").nth(1).and_then(|rest| rest.split("];").next()).expect("the table exists");
    let numbers: Vec<u32> = table.split('(').skip(1).filter_map(|step| step.split(',').next()?.trim().parse().ok()).collect();
    assert!(!numbers.is_empty());
    for (index, number) in numbers.iter().enumerate() {
        assert_eq!(*number as usize, index + 1, "steps are numbered 1, 2, 3 in order");
    }
    assert_eq!(*numbers.last().unwrap() as i32, LATEST_DB_VERSION);
}

#[test]
fn a_newer_database_opens_read_only_and_stays_byte_for_byte_untouched() {
    let dir = scratch_dir("db-migrations", "newer");
    let path = dir.join("data.db");
    write_newer_database(&path);
    let before = fs::read(&path).unwrap();
    assert!(db_schema_is_newer(&path));
    {
        let conn = db_conn_at(&dir).expect("a newer database still opens for reading");
        assert!(db_connection_is_readonly(&conn), "no write can go through the connection");
        let extra: String = conn.query_row("SELECT extra FROM prompts WHERE id = 'future'", [], |r| r.get(0)).unwrap();
        assert_eq!(extra, "x", "the data stays readable");
        assert!(conn.execute("INSERT INTO prompts VALUES('mine', 1, '{}', NULL)", []).is_err(), "a write is refused");
        assert!(migrate_db(&conn).is_err(), "the migrations refuse it as well");
        assert_eq!(db_schema_version(&conn).unwrap(), LATEST_DB_VERSION + 1);
    }
    assert_eq!(fs::read(&path).unwrap(), before, "the file is exactly as it was");
    assert!(!dir.join("data.db-wal").exists() && !dir.join("data.db-shm").exists(), "no journal files are left beside it");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn a_folder_holding_a_newer_database_is_read_only_and_takes_no_lock() {
    let _g = DdlockGuard::capture();
    let dir = scratch_dir("db-migrations", "newer-lock");
    write_newer_database(&dir.join("data.db"));
    acquire_data_dir_lock(&dir);
    assert!(DATA_DIR_READONLY.load(Ordering::Relaxed), "the store reports read-only");
    assert!(newer_database());
    let status = data_dir_lock_status();
    assert!(status.read_only && status.newer_database && status.other_host.is_none());
    assert!(!data_dir_lock_path(&dir).exists(), "a newer store is not even given a lock file");
    let ordinary = scratch_dir("db-migrations", "older-lock");
    acquire_data_dir_lock(&ordinary);
    assert!(!newer_database(), "the next folder is judged on its own");
    assert!(!DATA_DIR_READONLY.load(Ordering::Relaxed));
    let _ = fs::remove_dir_all(&dir);
    let _ = fs::remove_dir_all(&ordinary);
}

#[test]
fn restoring_an_older_backup_migrates_it_and_keeps_the_live_rows_it_has_no_table_for() {
    let dir = scratch_dir("db-migrations", "restore-old");
    let target = dir.join("data.db");
    {
        let conn = db_conn_at(&dir).unwrap();
        conn.execute_batch("INSERT INTO prompts VALUES('live', 0, '{}'); INSERT INTO trash VALUES('gone', 0, '{}');").unwrap();
    }
    let staged = dir.join("backup.db");
    write_old_database(&staged);
    restore_selective(&target, &staged, "data").unwrap();
    let conn = Connection::open(&target).unwrap();
    assert_eq!(db_schema_version(&conn).unwrap(), LATEST_DB_VERSION);
    let id: String = conn.query_row("SELECT id FROM prompts", [], |r| r.get(0)).unwrap();
    assert_eq!(id, "p1", "the backup's prompts replace the live ones");
    let trash: i64 = conn.query_row("SELECT COUNT(*) FROM trash", [], |r| r.get(0)).unwrap();
    assert_eq!(trash, 1, "a backup without a trash table leaves the live trash alone");
    let versions: i64 = conn.query_row("SELECT COUNT(*) FROM prompt_versions WHERE prompt_id = 'p1'", [], |r| r.get(0)).unwrap();
    assert_eq!(versions, 1, "history from before the variants column is restored too");
    drop(conn);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn restoring_everything_from_an_older_backup_leaves_a_migrated_file_to_swap_in() {
    let dir = scratch_dir("db-migrations", "restore-all");
    let target = dir.join("data.db");
    drop(db_conn_at(&dir).unwrap());
    let staged = dir.join("backup.db");
    write_old_database(&staged);
    keep_machine_in_staged(&target, &staged).unwrap();
    let conn = Connection::open(&staged).unwrap();
    assert_eq!(db_schema_version(&conn).unwrap(), LATEST_DB_VERSION, "the file that gets renamed onto the live one is current");
    assert!(column_exists(&conn, "prompt_versions", "variants"));
    drop(conn);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn a_newer_backup_or_a_newer_live_database_is_never_restored_over() {
    let dir = scratch_dir("db-migrations", "restore-newer");
    let target = dir.join("data.db");
    {
        let conn = db_conn_at(&dir).unwrap();
        conn.execute_batch("INSERT INTO prompts VALUES('live', 0, '{}');").unwrap();
    }
    let staged = dir.join("backup.db");
    write_newer_database(&staged);
    assert_eq!(restore_selective(&target, &staged, "data").unwrap_err(), NEWER_DB_ERROR);
    assert_eq!(keep_machine_in_staged(&target, &staged).unwrap_err(), NEWER_DB_ERROR);
    let live: String = Connection::open(&target).unwrap().query_row("SELECT id FROM prompts", [], |r| r.get(0)).unwrap();
    assert_eq!(live, "live", "a refused restore changes nothing");

    let newer_dir = scratch_dir("db-migrations", "restore-newer-live");
    let newer_target = newer_dir.join("data.db");
    write_newer_database(&newer_target);
    let older = newer_dir.join("backup.db");
    write_old_database(&older);
    assert_eq!(restore_selective(&newer_target, &older, "data").unwrap_err(), NEWER_DB_ERROR);
    let _ = fs::remove_dir_all(&dir);
    let _ = fs::remove_dir_all(&newer_dir);
}

// Only a database from a newer app is handed out read-only; a file that is merely write-protected
// is "unavailable", so the window reports a database problem instead of blaming the app version.
#[test]
fn a_read_only_connection_to_a_current_database_counts_as_unavailable() {
    let dir = scratch_dir("db-migrations", "write-protected");
    drop(db_conn_at(&dir).expect("a fresh folder opens"));
    let path = dir.join("data.db");

    let readonly = Connection::open_with_flags(&path, OpenFlags::SQLITE_OPEN_READ_ONLY).unwrap();
    assert!(writable_connection(readonly).is_none(), "a connection that cannot write is not a database to save into");
    let writable = Connection::open(&path).unwrap();
    assert!(writable_connection(writable).is_some());

    let newer = dir.join("newer.db");
    write_newer_database(&newer);
    let conn = Connection::open_with_flags(&newer, OpenFlags::SQLITE_OPEN_READ_ONLY).unwrap();
    assert!(connection_is_newer(&conn), "only a higher schema version marks the data as newer");
    let current = Connection::open_with_flags(&path, OpenFlags::SQLITE_OPEN_READ_ONLY).unwrap();
    assert!(!connection_is_newer(&current), "a current database opened read-only is not newer");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn a_database_on_a_network_folder_uses_the_rollback_journal() {
    assert_eq!(journal_mode_for(false), "wal");
    assert_eq!(journal_mode_for(true), "delete");
    for share in [r"\\nas\data\Prompt-Saver", r"\\?\UNC\nas\data", "//nas/data"] {
        assert!(is_network_folder(Path::new(share)), "{share}");
    }
    let here = std::env::temp_dir();
    assert!(!is_network_folder(&here));
    assert!(!is_network_folder(Path::new(&format!(r"\\?\{}", here.display()))));
    assert!(!is_network_folder(Path::new("relative")));
}
