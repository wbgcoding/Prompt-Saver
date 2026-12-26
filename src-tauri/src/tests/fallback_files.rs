use super::*;
use super::data_lock_common::*;

#[test]
fn a_fallback_file_beside_filled_rows_wins_and_waits_for_the_lock() {
    let dir = scratch_dir("ddlock", "fallback-wins");
    let (mut conn, written) = db_with_rows(&dir, 3);
    let mut edited = numbered_prompts(2);
    edited[0].name = "Edited while the database was locked".into();
    assert!(write_sealed_json(&dir.join("prompts.json"), &edited));
    let mut leftover = Settings::default();
    leftover.ui_texts.insert("marker".into(), "FROM-FILE".into());
    assert!(write_sealed_json(&dir.join("settings.json"), &leftover));

    let (prompts, settings, defaulted, startup) = plan_for(&dir, numbered_prompts(3));
    assert_eq!(prompts.len(), 2, "the file is the truth, the third row was deleted in that session");
    assert_eq!(prompts[0].name, "Edited while the database was locked");
    assert_eq!(settings.ui_texts.get("marker").map(String::as_str), Some("FROM-FILE"));
    assert!(!defaulted);

    // While another machine owns the folder nothing is written and no file is removed.
    apply_startup_writes(&dir, &mut conn, &written, startup, false);
    assert!(dir.join("prompts.json").is_file() && dir.join("settings.json").is_file());
    assert_eq!(prompt_rows(&conn), 3);

    // The load that owns the folder takes the file into the database and drops it.
    let (_, _, _, startup) = plan_for(&dir, numbered_prompts(3));
    apply_startup_writes(&dir, &mut conn, &written, startup, true);
    assert_eq!(prompt_rows(&conn), 2);
    assert!(!dir.join("prompts.json").exists() && !dir.join("settings.json").exists());
    let (rows, settings_row, ..) = db_load(&conn, &mut WrittenRows::new());
    assert_eq!(rows[0].name, "Edited while the database was locked");
    assert_eq!(settings_row.unwrap().ui_texts.get("marker").map(String::as_str), Some("FROM-FILE"));
    drop(conn);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn an_unreadable_fallback_file_is_set_aside_never_deleted() {
    let dir = scratch_dir("ddlock", "fallback-unreadable");
    let (mut conn, written) = db_with_rows(&dir, 3);
    fs::write(dir.join("prompts.json"), format!("{ENC_PREFIX}damaged")).unwrap();
    fs::write(dir.join("settings.json"), format!("{ENC_PREFIX}also damaged")).unwrap();

    let (prompts, _, _, startup) = plan_for(&dir, numbered_prompts(3));
    assert_eq!(prompts.len(), 3, "an unreadable file never replaces the rows");
    assert_eq!(startup.quarantine, ["prompts.json", "settings.json"]);

    apply_startup_writes(&dir, &mut conn, &written, startup, false);
    assert!(dir.join("prompts.json").is_file() && dir.join("settings.json").is_file(), "read-only: nothing moves");
    let (_, _, _, startup) = plan_for(&dir, numbered_prompts(3));
    apply_startup_writes(&dir, &mut conn, &written, startup, true);
    assert!(!dir.join("prompts.json").exists() && !dir.join("settings.json").exists());
    assert_eq!(leftover_names(&dir, "prompts.json.unreadable-").len(), 1);
    assert_eq!(leftover_names(&dir, "settings.json.unreadable-").len(), 1);
    assert_eq!(prompt_rows(&conn), 3);
    drop(conn);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn no_fallback_file_leaves_the_rows_alone_and_an_empty_one_is_ignored() {
    let dir = scratch_dir("ddlock", "fallback-none");
    let (conn, _written) = db_with_rows(&dir, 3);
    let (prompts, _, defaulted, startup) = plan_for(&dir, numbered_prompts(3));
    assert_eq!(prompts.len(), 3);
    assert!(defaulted);
    assert!(startup.prompts_fallback.is_none() && startup.settings_fallback.is_none() && startup.quarantine.is_empty());
    fs::write(dir.join("prompts.json"), "").unwrap();
    let (prompts, _, _, startup) = plan_for(&dir, numbered_prompts(3));
    assert_eq!(prompts.len(), 3, "a zero-byte file never held an edit");
    assert!(startup.prompts_fallback.is_none() && startup.quarantine.is_empty());
    drop(conn);
    let _ = fs::remove_dir_all(&dir);
}

// The orphan sweep deletes version rows of prompts the tables no longer hold: with a fallback
// file still pending the tables are not the whole library.
#[test]
fn the_version_sweep_waits_while_a_fallback_file_is_pending() {
    let dir = scratch_dir("ddlock", "fallback-sweep");
    assert!(version_sweep_allowed(&dir, false));
    assert!(!version_sweep_allowed(&dir, true), "never in a read-only instance");
    fs::write(dir.join("prompts.json"), "another program's file").unwrap();
    assert!(version_sweep_allowed(&dir, false), "a foreign file is not pending");
    fs::write(dir.join("prompts.json"), format!("{ENC_PREFIX}x")).unwrap();
    assert!(!version_sweep_allowed(&dir, false));
    let _ = fs::remove_dir_all(&dir);
}

// The other machine's newer build migrated the database while this instance waited for the
// lock: the takeover must notice that before it claims the folder, or the lock file naming this
// process would stay behind and keep the newer machine read-only until it goes stale.
#[test]
fn a_takeover_over_a_newer_database_claims_no_lock() {
    let _g = DdlockGuard::capture();
    let dir = scratch_dir("ddlock", "takeover-newer");
    let path = data_dir_lock_path(&dir);
    write_data_dir_lock(&path, &DataDirLockInfo { host: "OTHER-PC".to_string(), pid: 1, seen: now_secs(), id: "other".to_string(), beat: 0 });
    acquire_data_dir_lock(&dir);
    assert!(DATA_DIR_READONLY.load(Ordering::Relaxed));
    assert!(!newer_database());

    // The old owner is gone and its newer build left a database this one cannot write.
    let conn = Connection::open(dir.join("data.db")).unwrap();
    conn.execute_batch("CREATE TABLE prompts(id TEXT PRIMARY KEY, ord INTEGER NOT NULL, data TEXT NOT NULL)").unwrap();
    conn.pragma_update(None, "user_version", LATEST_DB_VERSION + 1).unwrap();
    drop(conn);
    write_data_dir_lock(&path, &DataDirLockInfo { host: local_host_name(), pid: 1, seen: now_secs(), id: "crashed-run".to_string(), beat: 0 });

    assert!(!refresh_data_dir_lock(&dir), "no takeover of a folder this version must not write");
    assert!(newer_database() && DATA_DIR_READONLY.load(Ordering::Relaxed));
    assert!(!DATA_DIR_LOCK_OWNED.load(Ordering::Relaxed));
    assert_eq!(read_data_dir_lock(&path).unwrap().id, "crashed-run", "the lock file is left exactly as it was");
    let _ = fs::remove_dir_all(&dir);
}

// The data folder of a portable copy is the exe's own folder: another program's settings.json or
// prompts.json there is neither data nor a damaged leftover.
#[test]
fn a_foreign_json_file_is_never_read_renamed_or_removed() {
    let dir = scratch_dir("ddlock", "fallback-foreign");
    let (mut conn, written) = db_with_rows(&dir, 3);
    let cases = [
        ("[]", r#"{"editor.fontSize": 14}"#),
        (r#"[{"id":1,"title":"todo"}]"#, "// comment\n{ \"floating\": true }"),
        ("not json at all {", r#"{"floating":{}}"#),
    ];
    for (prompts_json, settings_json) in cases {
        fs::write(dir.join("prompts.json"), prompts_json).unwrap();
        fs::write(dir.join("settings.json"), settings_json).unwrap();
        let (prompts, _, defaulted, startup) = plan_for(&dir, numbered_prompts(3));
        assert_eq!(prompts.len(), 3, "{prompts_json}");
        assert!(defaulted, "{settings_json}");
        assert!(startup.prompts_fallback.is_none() && startup.settings_fallback.is_none() && startup.quarantine.is_empty());
        assert!(!crate::cli::leftover_files_beside(&dir), "it does not hold up the command line");

        // Neither the first import of an empty database nor a restore touches it.
        let plan = StartupWrites { legacy_import: Some((numbered_prompts(3), Settings::default())), ..Default::default() };
        assert!(apply_startup_writes(&dir, &mut conn, &written, plan, true).is_empty());
        set_aside_restored_leftovers(&dir, "all");
        assert_eq!(fs::read_to_string(dir.join("prompts.json")).unwrap(), prompts_json);
        assert_eq!(fs::read_to_string(dir.join("settings.json")).unwrap(), settings_json);
    }
    drop(conn);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn an_unsealed_leftover_with_the_apps_own_keys_is_still_reconciled() {
    let dir = scratch_dir("ddlock", "fallback-plain-own");
    fs::write(dir.join("prompts.json"), serde_json::to_string(&numbered_prompts(2)).unwrap()).unwrap();
    fs::write(dir.join("settings.json"), serde_json::to_string(&Settings::default()).unwrap()).unwrap();
    let (prompts, _, defaulted, startup) = plan_for(&dir, numbered_prompts(3));
    assert_eq!(prompts.len(), 2);
    assert!(!defaulted && startup.prompts_fallback.is_some() && startup.settings_fallback.is_some());
    assert!(crate::cli::leftover_files_beside(&dir));
    let _ = fs::remove_dir_all(&dir);
}
