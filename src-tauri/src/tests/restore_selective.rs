use super::*;
use super::backup_import_common::*;

// A readable-but-foreign SQLite file (empty, wrong schema, a stray .db the user
// picked) must never pass as a restorable backup: for scope "all" it would be
// renamed straight onto the live data.db.
#[test]
fn stage_and_validate_backup_accepts_a_real_backup_and_rejects_a_foreign_db() {
    let root = std::env::temp_dir().join(format!("{}-test-stage-validate-{}", brand::SLUG, std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).unwrap();

    let real = root.join("real.db");
    full_schema_db(&real, "real");
    let staged = stage_and_validate_backup(&real, &root).expect("a real backup must be accepted");
    assert!(staged.exists());
    let _ = std::fs::remove_file(&staged);

    let foreign = root.join("foreign.db");
    let _ = std::fs::remove_file(&foreign);
    Connection::open(&foreign).unwrap().execute_batch("CREATE TABLE unrelated(x INTEGER);").unwrap();
    let err = stage_and_validate_backup(&foreign, &root).unwrap_err();
    assert_eq!(err, "backup-schema-mismatch");
    // Each call stages under a fresh name, so look for any staged copy, not the first one's path.
    let left_staged = std::fs::read_dir(&root).unwrap().flatten().any(|e| e.file_name().to_string_lossy().starts_with(STAGED_RESTORE_PREFIX));
    assert!(!left_staged, "a rejected file must not be left staged behind");

    let _ = std::fs::remove_dir_all(&root);
}

// ---- Backup content viewer ----

#[test]
fn backup_contents_from_matches_the_actual_content_of_a_created_backup() {
    let root = std::env::temp_dir().join(format!("{}-test-backup-contents-counts-{}", brand::SLUG, std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).unwrap();
    let db_path = root.join("staged.db");
    let mut conn = full_schema_db(&db_path, "counts");

    let mut prompts = numbered_prompts(3);
    // Same tag in two different castings: the header count is distinct tags,
    // never distinct spellings.
    prompts[0].tags = vec!["Work".into()];
    prompts[1].tags = vec!["work".into()];
    prompts[2].tags = vec!["Personal".into()];
    db_write_prompts(&mut conn, &prompts, &mut WrittenRows::new()).unwrap();

    let settings = Settings { views: vec![test_view("v1"), test_view("v2")], ..Settings::default() };
    conn.execute(
        "INSERT INTO meta(key, value) VALUES('settings', ?1)",
        params![enc_str(&serde_json::to_string(&settings).unwrap())],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO prompt_versions(prompt_id, ts, name, text, variants) VALUES(?1, ?2, 'N', 'T', '')",
        params![prompts[0].id, 1_700_000_000_i64],
    )
    .unwrap();

    let out = backup_contents_from(&conn, &root);
    assert_eq!(out.entries, 3, "entries must count every prompt actually in the snapshot");
    assert_eq!(out.views, 2, "views must come from the snapshot's own settings row");
    assert_eq!(out.tags, 2, "tags must be distinct keys, not distinct castings");
    assert_eq!(out.last_change, Some(1_700_000_000), "the newest edit anywhere must be reported");
    assert_eq!(out.items.len(), 3, "every prompt must appear in the detail list");
    let edited = out.items.iter().find(|i| i.id == prompts[0].id).unwrap();
    assert_eq!(edited.date, Some(1_700_000_000), "an edited prompt must carry its own edit date");
    let untouched = out.items.iter().find(|i| i.id == prompts[1].id).unwrap();
    assert_eq!(untouched.date, None, "a prompt with no version row was never edited");

    drop(conn);
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn backup_contents_from_reports_encryption_correctly_and_incorrectly() {
    let _guard = SEAL_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    if !sealing_is_randomised() {
        return; // DPAPI unavailable on this machine -- nothing to prove here
    }
    let root = std::env::temp_dir().join(format!("{}-test-backup-contents-encrypted-{}", brand::SLUG, std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).unwrap();

    // Correct: every row sealed the normal way.
    let sealed_path = root.join("sealed.db");
    let mut sealed_conn = full_schema_db(&sealed_path, "sealed");
    db_write_prompts(&mut sealed_conn, &numbered_prompts(2), &mut WrittenRows::new()).unwrap();
    let sealed_out = backup_contents_from(&sealed_conn, &root);
    assert!(sealed_out.encrypted, "a normally written snapshot must report itself as encrypted");
    drop(sealed_conn);

    // Incorrect: the rare fallback where DPAPI itself refused, so a row landed
    // in plain text: same case enc_str's own comment describes.
    let prior_sealed = STORE_SEALED.swap(true, Ordering::Relaxed);
    FORCE_PLAINTEXT_FALLBACK.with(|f| f.set(true));
    let _restore = SealOverrideGuard { prior_sealed };
    let plain_path = root.join("plain.db");
    let mut plain_conn = full_schema_db(&plain_path, "plain");
    db_write_prompts(&mut plain_conn, &numbered_prompts(2), &mut WrittenRows::new()).unwrap();
    let plain_out = backup_contents_from(&plain_conn, &root);
    assert!(!plain_out.encrypted, "a snapshot with a plaintext-fallback row must report itself as not encrypted");
    drop(plain_conn);

    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn restore_selective_data_scope_leaves_settings_untouched() {
    let dir = std::env::temp_dir();
    let target = dir.join(format!("{}-test-restore-data-target-{}.db", brand::SLUG, std::process::id()));
    let staged = dir.join(format!("{}-test-restore-data-staged-{}.db", brand::SLUG, std::process::id()));
    {
        let conn = full_schema_db(&target, "target");
        conn.execute_batch(
            "INSERT INTO prompts VALUES('live', 0, '{}');
                 INSERT INTO meta VALUES('settings', 'LIVE-SETTINGS');
                 INSERT INTO meta VALUES('copy_log_migrated', '1');",
        )
        .unwrap();
    }
    {
        let conn = full_schema_db(&staged, "staged");
        conn.execute_batch(
            "INSERT INTO prompts VALUES('backed-up', 0, '{}');
                 INSERT INTO meta VALUES('settings', 'BACKUP-SETTINGS');",
        )
        .unwrap();
    }
    restore_selective(&target, &staged, "data").unwrap();
    let conn = Connection::open(&target).unwrap();
    let prompt_id: String = conn.query_row("SELECT id FROM prompts", [], |r| r.get(0)).unwrap();
    assert_eq!(prompt_id, "backed-up", "data scope must replace the prompts table");
    let settings: String = conn.query_row("SELECT value FROM meta WHERE key='settings'", [], |r| r.get(0)).unwrap();
    assert_eq!(settings, "LIVE-SETTINGS", "data scope must never touch settings");
    let migrated: String = conn.query_row("SELECT value FROM meta WHERE key='copy_log_migrated'", [], |r| r.get(0)).unwrap();
    assert_eq!(migrated, "1", "data scope must never touch the migration marker");
    drop(conn);
    let _ = std::fs::remove_file(&target);
    let _ = std::fs::remove_file(&staged);
}

#[test]
fn restore_selective_flushes_the_wal_while_another_connection_is_open() {
    let dir = std::env::temp_dir();
    let target = dir.join(format!("{}-test-restore-wal-target-{}.db", brand::SLUG, std::process::id()));
    let staged = dir.join(format!("{}-test-restore-wal-staged-{}.db", brand::SLUG, std::process::id()));
    let wal = dir.join(format!("{}-test-restore-wal-target-{}.db-wal", brand::SLUG, std::process::id()));
    let other = {
        let conn = full_schema_db(&target, "target");
        conn.query_row("PRAGMA journal_mode=WAL", [], |_| Ok(())).unwrap();
        conn.execute_batch("INSERT INTO prompts VALUES('live', 0, '{}');").unwrap();
        conn
    };
    {
        let conn = full_schema_db(&staged, "staged");
        conn.execute_batch("INSERT INTO prompts VALUES('backed-up', 0, '{}');").unwrap();
    }
    restore_selective(&target, &staged, "data").unwrap();
    // The other connection is still open, so nothing may be left waiting in the WAL.
    let wal_len = std::fs::metadata(&wal).map(|m| m.len()).unwrap_or(0);
    assert_eq!(wal_len, 0, "the restored rows must be in the main file, not in the WAL");
    let id: String = other.query_row("SELECT id FROM prompts", [], |r| r.get(0)).unwrap();
    assert_eq!(id, "backed-up");
    drop(other);
    for ext in ["", "-wal", "-shm"] {
        let _ = std::fs::remove_file(dir.join(format!("{}-test-restore-wal-target-{}.db{ext}", brand::SLUG, std::process::id())));
    }
    let _ = std::fs::remove_file(&staged);
}

#[test]
fn restore_selective_settings_scope_leaves_data_untouched() {
    let dir = std::env::temp_dir();
    let target = dir.join(format!("{}-test-restore-settings-target-{}.db", brand::SLUG, std::process::id()));
    let staged = dir.join(format!("{}-test-restore-settings-staged-{}.db", brand::SLUG, std::process::id()));
    {
        let conn = full_schema_db(&target, "target");
        conn.execute_batch(
            "INSERT INTO prompts VALUES('live', 0, '{}');
                 INSERT INTO meta VALUES('settings', 'LIVE-SETTINGS');
                 INSERT INTO meta VALUES('copy_log_migrated', '1');",
        )
        .unwrap();
    }
    {
        let conn = full_schema_db(&staged, "staged");
        conn.execute_batch("INSERT INTO prompts VALUES('backed-up', 0, '{}');").unwrap();
        let mut theirs = Settings::default();
        theirs.ui_texts.insert("marker".into(), "BACKUP".into());
        db_write_settings(&conn, &theirs).unwrap();
    }
    restore_selective(&target, &staged, "settings").unwrap();
    let conn = Connection::open(&target).unwrap();
    let prompt_id: String = conn.query_row("SELECT id FROM prompts", [], |r| r.get(0)).unwrap();
    assert_eq!(prompt_id, "live", "settings scope must never touch prompts");
    let restored = read_settings_row(&conn, "main").expect("settings row");
    assert_eq!(restored.ui_texts.get("marker").map(String::as_str), Some("BACKUP"), "settings scope must apply the backup's settings");
    let migrated: String = conn.query_row("SELECT value FROM meta WHERE key='copy_log_migrated'", [], |r| r.get(0)).unwrap();
    assert_eq!(migrated, "1", "settings scope must never touch the migration marker");
    drop(conn);
    let _ = std::fs::remove_file(&target);
    let _ = std::fs::remove_file(&staged);
}

#[test]
fn restore_selective_settings_scope_refuses_an_unreadable_snapshot_row() {
    let dir = std::env::temp_dir();
    let target = dir.join(format!("{}-test-restore-badrow-target-{}.db", brand::SLUG, std::process::id()));
    let staged = dir.join(format!("{}-test-restore-badrow-staged-{}.db", brand::SLUG, std::process::id()));
    {
        let conn = full_schema_db(&target, "target");
        let mut live = Settings::default();
        live.ui_texts.insert("marker".into(), "LIVE".into());
        db_write_settings(&conn, &live).unwrap();
    }
    {
        let conn = full_schema_db(&staged, "staged");
        conn.execute_batch("INSERT INTO meta VALUES('settings', 'NOT-A-SETTINGS-ROW');").unwrap();
    }
    let err = restore_selective(&target, &staged, "settings").unwrap_err();
    assert_eq!(err, "backup-schema-mismatch");
    let after = read_settings_row(&Connection::open(&target).unwrap(), "main").expect("live row survives");
    assert_eq!(after.ui_texts.get("marker").map(String::as_str), Some("LIVE"));
    let _ = std::fs::remove_file(&target);
    let _ = std::fs::remove_file(&staged);
}

// A backup from before the daily usage table: its copy_log comes back, so the live daily rows
// and the seeded marker must go, else the period stats keep the pre-restore history.
#[test]
fn restore_selective_data_scope_without_usage_daily_clears_the_live_one_and_its_marker() {
    let dir = std::env::temp_dir();
    let target = dir.join(format!("{}-test-restore-usage-target-{}.db", brand::SLUG, std::process::id()));
    let staged = dir.join(format!("{}-test-restore-usage-staged-{}.db", brand::SLUG, std::process::id()));
    {
        let conn = full_schema_db(&target, "target");
        conn.execute_batch(
            "CREATE TABLE usage_daily(day INTEGER NOT NULL, id TEXT NOT NULL, n INTEGER NOT NULL, PRIMARY KEY(day, id));
                 INSERT INTO usage_daily VALUES(20000, 'live', 5);
                 INSERT INTO meta VALUES('usage_daily_seeded', '1');
                 INSERT INTO meta VALUES('settings', 'LIVE-SETTINGS');
                 INSERT INTO copy_log VALUES(1, 'live');",
        )
        .unwrap();
    }
    {
        let conn = full_schema_db(&staged, "staged");
        conn.execute_batch("INSERT INTO copy_log VALUES(86400, 'old');").unwrap();
    }
    restore_selective(&target, &staged, "data").unwrap();
    let conn = Connection::open(&target).unwrap();
    let daily: i64 = conn.query_row("SELECT COUNT(*) FROM usage_daily", [], |r| r.get(0)).unwrap();
    assert_eq!(daily, 0, "the pre-restore daily rows must go");
    let seeded: i64 = conn.query_row("SELECT COUNT(*) FROM meta WHERE key='usage_daily_seeded'", [], |r| r.get(0)).unwrap();
    assert_eq!(seeded, 0, "the seeded marker must go so the next read reseeds from the restored copy_log");
    let settings: String = conn.query_row("SELECT value FROM meta WHERE key='settings'", [], |r| r.get(0)).unwrap();
    assert_eq!(settings, "LIVE-SETTINGS");
    // The reseed the marker allows counts the restored copy_log.
    db_seed_usage_daily_once(&conn, 0).unwrap();
    let (day, id, n): (i64, String, i64) = conn.query_row("SELECT day, id, n FROM usage_daily", [], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?))).unwrap();
    assert_eq!((day, id.as_str(), n), (1, "old", 1));
    drop(conn);
    let _ = std::fs::remove_file(&target);
    let _ = std::fs::remove_file(&staged);
}

// A backup with the daily table but no counted copy yet: the restored copy_log must still be
// counted, so the live marker goes and the next read reseeds from it.
#[test]
fn restore_selective_data_scope_with_an_empty_usage_daily_reseeds_from_the_restored_copy_log() {
    let dir = std::env::temp_dir();
    let target = dir.join(format!("{}-test-restore-usage3-target-{}.db", brand::SLUG, std::process::id()));
    let staged = dir.join(format!("{}-test-restore-usage3-staged-{}.db", brand::SLUG, std::process::id()));
    let usage = "CREATE TABLE usage_daily(day INTEGER NOT NULL, id TEXT NOT NULL, n INTEGER NOT NULL, PRIMARY KEY(day, id));";
    {
        let conn = full_schema_db(&target, "target");
        conn.execute_batch(usage).unwrap();
        conn.execute_batch("INSERT INTO usage_daily VALUES(20000, 'live', 5); INSERT INTO meta VALUES('usage_daily_seeded', '1');").unwrap();
    }
    {
        let conn = full_schema_db(&staged, "staged");
        conn.execute_batch(usage).unwrap();
        conn.execute_batch("INSERT INTO copy_log VALUES(86400, 'old'); INSERT INTO copy_log VALUES(86500, 'old');").unwrap();
    }
    restore_selective(&target, &staged, "data").unwrap();
    let conn = Connection::open(&target).unwrap();
    let seeded: i64 = conn.query_row("SELECT COUNT(*) FROM meta WHERE key='usage_daily_seeded'", [], |r| r.get(0)).unwrap();
    assert_eq!(seeded, 0, "an empty restored daily table must not keep the live marker");
    db_seed_usage_daily_once(&conn, 0).unwrap();
    let (day, id, n): (i64, String, i64) = conn.query_row("SELECT day, id, n FROM usage_daily", [], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?))).unwrap();
    assert_eq!((day, id.as_str(), n), (1, "old", 2));
    drop(conn);
    let _ = std::fs::remove_file(&target);
    let _ = std::fs::remove_file(&staged);
}

// A backup that has the table replaces the live rows with its own and leaves the marker alone.
#[test]
fn restore_selective_data_scope_with_usage_daily_replaces_the_rows_and_keeps_the_marker() {
    let dir = std::env::temp_dir();
    let target = dir.join(format!("{}-test-restore-usage2-target-{}.db", brand::SLUG, std::process::id()));
    let staged = dir.join(format!("{}-test-restore-usage2-staged-{}.db", brand::SLUG, std::process::id()));
    let usage = "CREATE TABLE usage_daily(day INTEGER NOT NULL, id TEXT NOT NULL, n INTEGER NOT NULL, PRIMARY KEY(day, id));";
    {
        let conn = full_schema_db(&target, "target");
        conn.execute_batch(usage).unwrap();
        conn.execute_batch("INSERT INTO usage_daily VALUES(20000, 'live', 5); INSERT INTO meta VALUES('usage_daily_seeded', '1');").unwrap();
    }
    {
        let conn = full_schema_db(&staged, "staged");
        conn.execute_batch(usage).unwrap();
        conn.execute_batch("INSERT INTO usage_daily VALUES(10, 'old', 2);").unwrap();
    }
    restore_selective(&target, &staged, "data").unwrap();
    let conn = Connection::open(&target).unwrap();
    let id: String = conn.query_row("SELECT id FROM usage_daily", [], |r| r.get(0)).unwrap();
    assert_eq!(id, "old");
    let seeded: i64 = conn.query_row("SELECT COUNT(*) FROM meta WHERE key='usage_daily_seeded'", [], |r| r.get(0)).unwrap();
    assert_eq!(seeded, 1);
    drop(conn);
    let _ = std::fs::remove_file(&target);
    let _ = std::fs::remove_file(&staged);
}

#[test]
fn a_snapshot_restore_keeps_the_vault_rows_that_work_when_it_is_the_same_vault() {
    let local = vault_rows_settings(&[
        (SECRET_ID_KEY, "id-1"),
        (SECRET_SALT_KEY, "salt-new"),
        (SECRET_VERIFY_KEY, "verify-new"),
        (SECRET_WRAP_KEY, "wrap-new"),
        (SECRET_RECOVERY_KEY, "rec-new"),
    ]);
    let same = vault_rows_settings(&[(SECRET_ID_KEY, "id-1"), (SECRET_SALT_KEY, "salt-old"), (SECRET_VERIFY_KEY, "verify-old")]);
    let other = vault_rows_settings(&[(SECRET_ID_KEY, "id-2"), (SECRET_SALT_KEY, "salt-x"), (SECRET_VERIFY_KEY, "verify-x")]);
    for (theirs, keeps_local) in [(&same, true), (&other, false)] {
        let want = if keeps_local { &local } else { theirs };
        let (target, staged) = consent_restore_pair("vault-full", &local, Some(theirs));
        keep_machine_in_staged(&target, &staged).unwrap();
        let after = read_settings_row(&Connection::open(&staged).unwrap(), "main").unwrap();
        for row in SECRET_VAULT_KEYS {
            assert_eq!(after.ui_texts.get(row), want.ui_texts.get(row), "whole snapshot, same vault {keeps_local}: {row}");
        }
        let _ = std::fs::remove_file(&target);
        let _ = std::fs::remove_file(&staged);
        let (target, staged) = consent_restore_pair("vault-data", &local, Some(theirs));
        restore_selective(&target, &staged, "data").unwrap();
        let after = read_settings_row(&Connection::open(&target).unwrap(), "main").unwrap();
        for row in SECRET_VAULT_KEYS {
            assert_eq!(after.ui_texts.get(row), want.ui_texts.get(row), "data scope, same vault {keeps_local}: {row}");
        }
        let _ = std::fs::remove_file(&target);
        let _ = std::fs::remove_file(&staged);
    }
}

#[test]
fn restore_selective_skips_a_table_missing_from_an_older_backup() {
    let dir = std::env::temp_dir();
    let target = dir.join(format!("{}-test-restore-oldbackup-target-{}.db", brand::SLUG, std::process::id()));
    let staged = dir.join(format!("{}-test-restore-oldbackup-staged-{}.db", brand::SLUG, std::process::id()));
    {
        let conn = full_schema_db(&target, "target");
        conn.execute_batch(
            "INSERT INTO prompts VALUES('live', 0, '{}');
                 INSERT INTO trash VALUES('live-trashed', 0, '{}');
                 INSERT INTO meta VALUES('settings', 'LIVE-SETTINGS');",
        )
        .unwrap();
    }
    {
        // Pre-91 backup: no trash table at all.
        let _ = std::fs::remove_file(&staged);
        let conn = Connection::open(&staged).unwrap();
        conn.execute_batch(
            "CREATE TABLE prompts(id TEXT PRIMARY KEY, ord INTEGER NOT NULL, data TEXT NOT NULL);
                 CREATE TABLE meta(key TEXT PRIMARY KEY, value TEXT NOT NULL);
                 CREATE TABLE copy_log(ts INTEGER NOT NULL, id TEXT NOT NULL);
                 CREATE TABLE prompt_versions(id INTEGER PRIMARY KEY AUTOINCREMENT, prompt_id TEXT NOT NULL, ts INTEGER NOT NULL, name TEXT NOT NULL, text TEXT NOT NULL, variants TEXT NOT NULL DEFAULT '');
                 CREATE TABLE clip_inbox(id INTEGER PRIMARY KEY AUTOINCREMENT, ts INTEGER NOT NULL, text TEXT NOT NULL);
                 INSERT INTO prompts VALUES('backed-up', 0, '{}');",
        )
        .unwrap();
    }
    restore_selective(&target, &staged, "data").unwrap();
    let conn = Connection::open(&target).unwrap();
    let prompt_id: String = conn.query_row("SELECT id FROM prompts", [], |r| r.get(0)).unwrap();
    assert_eq!(prompt_id, "backed-up", "prompts (present in the old backup) must still be replaced");
    let trash_id: String = conn.query_row("SELECT id FROM trash", [], |r| r.get(0)).unwrap();
    assert_eq!(trash_id, "live-trashed", "trash (absent from the old backup) must be left alone, not wiped");
    drop(conn);
    let _ = std::fs::remove_file(&target);
    let _ = std::fs::remove_file(&staged);
}

// Every release before 3.1.0 wrote prompt_versions without its `variants`
// column. Restoring only the data out of such a backup used to fail on the
// column count alone and roll the whole thing back (prompts, trash and all),
// leaving the user with a backup they could not get their prompts out of.
#[test]
fn restore_selective_accepts_a_backup_table_that_predates_a_column() {
    let dir = std::env::temp_dir();
    let target = dir.join(format!("{}-test-restore-oldcolumns-target-{}.db", brand::SLUG, std::process::id()));
    let staged = dir.join(format!("{}-test-restore-oldcolumns-staged-{}.db", brand::SLUG, std::process::id()));
    {
        let conn = full_schema_db(&target, "target");
        conn.execute_batch(
            "INSERT INTO prompts VALUES('live', 0, '{}');
                 INSERT INTO prompt_versions(prompt_id, ts, name, text, variants)
                     VALUES('live', 1, 'Live', 'live text', 'a');",
        )
        .unwrap();
    }
    {
        let _ = std::fs::remove_file(&staged);
        let conn = Connection::open(&staged).unwrap();
        conn.execute_batch(
            "CREATE TABLE prompts(id TEXT PRIMARY KEY, ord INTEGER NOT NULL, data TEXT NOT NULL);
                 CREATE TABLE trash(id TEXT PRIMARY KEY, ord INTEGER NOT NULL, data TEXT NOT NULL);
                 CREATE TABLE meta(key TEXT PRIMARY KEY, value TEXT NOT NULL);
                 CREATE TABLE copy_log(ts INTEGER NOT NULL, id TEXT NOT NULL);
                 CREATE TABLE prompt_versions(id INTEGER PRIMARY KEY AUTOINCREMENT, prompt_id TEXT NOT NULL, ts INTEGER NOT NULL, name TEXT NOT NULL, text TEXT NOT NULL);
                 CREATE TABLE clip_inbox(id INTEGER PRIMARY KEY AUTOINCREMENT, ts INTEGER NOT NULL, text TEXT NOT NULL);
                 INSERT INTO prompts VALUES('backed-up', 0, '{}');
                 INSERT INTO prompt_versions(prompt_id, ts, name, text) VALUES('backed-up', 7, 'Older', 'older text');",
        )
        .unwrap();
    }

    restore_selective(&target, &staged, "data").expect("a backup without the newer column must still restore");

    let conn = Connection::open(&target).unwrap();
    let prompt_id: String = conn.query_row("SELECT id FROM prompts", [], |r| r.get(0)).unwrap();
    assert_eq!(prompt_id, "backed-up", "the prompts must come from the backup");
    let (pid, name, text, variants): (String, String, String, String) = conn
        .query_row("SELECT prompt_id, name, text, variants FROM prompt_versions", [], |r| {
            Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?))
        })
        .unwrap();
    assert_eq!((pid.as_str(), name.as_str(), text.as_str()), ("backed-up", "Older", "older text"));
    assert_eq!(variants, "", "the column the backup never had must fall back to its default");

    drop(conn);
    let _ = std::fs::remove_file(&target);
    let _ = std::fs::remove_file(&staged);
}

#[test]
fn restore_selective_rolls_back_everything_if_one_table_fails() {
    // "prompts" comes first in the copy order and would succeed on its own;
    // "trash" is made incompatible (its `data` column, which the live table
    // requires and has no default for, is missing) so its INSERT fails: proving
    // the whole thing runs in ONE transaction, not one commit per table.
    let dir = std::env::temp_dir();
    let target = dir.join(format!("{}-test-restore-rollback-target-{}.db", brand::SLUG, std::process::id()));
    let staged = dir.join(format!("{}-test-restore-rollback-staged-{}.db", brand::SLUG, std::process::id()));
    {
        let conn = full_schema_db(&target, "target");
        conn.execute_batch("INSERT INTO prompts VALUES('live', 0, '{}');").unwrap();
    }
    {
        let _ = std::fs::remove_file(&staged);
        let conn = Connection::open(&staged).unwrap();
        conn.execute_batch(
            "CREATE TABLE prompts(id TEXT PRIMARY KEY, ord INTEGER NOT NULL, data TEXT NOT NULL);
                 CREATE TABLE trash(id TEXT PRIMARY KEY, ord INTEGER NOT NULL);
                 INSERT INTO prompts VALUES('backed-up', 0, '{}');
                 INSERT INTO trash VALUES('backed-up-trashed', 0);",
        )
        .unwrap();
    }
    let result = restore_selective(&target, &staged, "data");
    assert!(result.is_err(), "a column-count mismatch on trash must surface as an error");
    let conn = Connection::open(&target).unwrap();
    let prompt_id: String = conn.query_row("SELECT id FROM prompts", [], |r| r.get(0)).unwrap();
    assert_eq!(prompt_id, "live", "prompts must roll back too, even though its own copy succeeded");
    drop(conn);
    let _ = std::fs::remove_file(&target);
    let _ = std::fs::remove_file(&staged);
}
