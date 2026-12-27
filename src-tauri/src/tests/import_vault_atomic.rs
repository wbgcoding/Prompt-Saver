use super::*;
use super::backup_import_common::*;
use super::prompts_voice_common::PICK_HISTORY_LOCK;

#[test]
fn a_full_import_that_fails_on_the_settings_write_leaves_everything_as_it_was() {
    let _serial = SETTINGS_LOCK_TEST.lock().unwrap_or_else(|e| e.into_inner());
    let _pick = PICK_HISTORY_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut conn = import_test_db();
    let mut store = import_test_store(&mut conn);
    let before_prompts = serde_json::to_string(&store.prompts).unwrap();
    let before_settings = serde_json::to_string(&store.settings).unwrap();
    conn.execute_batch("CREATE TRIGGER fail_settings BEFORE INSERT ON meta BEGIN SELECT RAISE(ABORT, 'injected'); END;").unwrap();
    SETTINGS_LOCKED.store(true, Ordering::Relaxed);
    store.prompts_locked = true;

    let r = import_with(&mut conn, &mut store, true, true);

    assert_eq!(r, Err("save-failed".to_string()));
    assert_eq!(serde_json::to_string(&store.prompts).unwrap(), before_prompts, "memory keeps the old prompts");
    assert_eq!(serde_json::to_string(&store.settings).unwrap(), before_settings, "memory keeps the old settings");
    assert!(store.prompts_locked, "the decrypt lock is put back");
    assert!(SETTINGS_LOCKED.load(Ordering::Relaxed), "the corrupt-row lock is put back");
    SETTINGS_LOCKED.store(false, Ordering::Relaxed);
    let (ids, marker) = disk_state(&conn);
    assert_eq!(ids, vec!["old1".to_string(), "old2".to_string()], "the prompt half must not have committed");
    assert_eq!(marker, "OLD");
}

#[test]
fn a_full_import_that_fails_on_the_prompt_write_leaves_everything_as_it_was() {
    let _serial = SETTINGS_LOCK_TEST.lock().unwrap_or_else(|e| e.into_inner());
    let _pick = PICK_HISTORY_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut conn = import_test_db();
    let mut store = import_test_store(&mut conn);
    let before_prompts = serde_json::to_string(&store.prompts).unwrap();
    let before_settings = serde_json::to_string(&store.settings).unwrap();
    conn.execute_batch("CREATE TRIGGER fail_prompts BEFORE INSERT ON prompts BEGIN SELECT RAISE(ABORT, 'injected'); END;").unwrap();

    let r = import_with(&mut conn, &mut store, true, true);

    assert_eq!(r, Err("save-failed".to_string()));
    assert_eq!(serde_json::to_string(&store.prompts).unwrap(), before_prompts);
    assert_eq!(serde_json::to_string(&store.settings).unwrap(), before_settings);
    let (ids, marker) = disk_state(&conn);
    assert_eq!(ids, vec!["old1".to_string(), "old2".to_string()]);
    assert_eq!(marker, "OLD", "the settings half must not have committed");
}

#[test]
fn a_full_import_commits_both_halves_and_a_reopened_store_agrees() {
    let _serial = SETTINGS_LOCK_TEST.lock().unwrap_or_else(|e| e.into_inner());
    let _pick = PICK_HISTORY_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut conn = import_test_db();
    let mut store = import_test_store(&mut conn);
    let (count, _, _, _) = import_with(&mut conn, &mut store, true, true).unwrap();
    assert_eq!(count, 1);
    assert_eq!(store.prompts.iter().map(|p| p.id.as_str()).collect::<Vec<_>>(), vec!["new1"]);
    let (ids, marker) = disk_state(&conn);
    assert_eq!(ids, vec!["new1".to_string()], "the replaced prompts are gone from disk too");
    assert_eq!(marker, "NEW");
}

#[test]
fn a_data_only_import_never_writes_the_settings_row_and_a_settings_only_one_never_the_prompts() {
    let _serial = SETTINGS_LOCK_TEST.lock().unwrap_or_else(|e| e.into_inner());
    let _pick = PICK_HISTORY_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut conn = import_test_db();
    let mut store = import_test_store(&mut conn);
    // A failing settings write cannot matter to a data-only import.
    conn.execute_batch("CREATE TRIGGER fail_settings BEFORE INSERT ON meta BEGIN SELECT RAISE(ABORT, 'injected'); END;").unwrap();
    import_with(&mut conn, &mut store, true, false).unwrap();
    let (ids, marker) = disk_state(&conn);
    assert_eq!(ids, vec!["new1".to_string()]);
    assert_eq!(marker, "OLD");
    conn.execute_batch("DROP TRIGGER fail_settings;").unwrap();

    let mut store = import_test_store_again(&mut conn);
    conn.execute_batch("CREATE TRIGGER fail_prompts BEFORE INSERT ON prompts BEGIN SELECT RAISE(ABORT, 'injected'); END;").unwrap();
    import_with(&mut conn, &mut store, false, true).unwrap();
    let (ids, marker) = disk_state(&conn);
    assert_eq!(ids, vec!["old1".to_string(), "old2".to_string()], "a settings-only import leaves the prompt rows alone");
    assert_eq!(marker, "NEW");
}

#[test]
fn a_failed_settings_only_import_puts_back_a_hotkey_it_had_dropped() {
    let _serial = SETTINGS_LOCK_TEST.lock().unwrap_or_else(|e| e.into_inner());
    let _pick = PICK_HISTORY_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut conn = import_test_db();
    let mut store = import_test_store(&mut conn);
    store.prompts[0].hotkey = "CommandOrControl+Alt+K".into();
    store.prompts[1].hotkey = "CommandOrControl+Alt+J".into();
    let mut backup = import_test_backup();
    backup.settings.hotkey = "CommandOrControl+Alt+K".into(); // collides with old1
    let before = serde_json::to_string(&store.prompts).unwrap();
    let r = run_import(&mut store, backup, false, true, &[], |_, prompts, _| {
        assert!(prompts, "a dropped accelerator changes prompt rows, so they are written too");
        false
    });
    assert_eq!(r, Err("save-failed".to_string()));
    assert_eq!(serde_json::to_string(&store.prompts).unwrap(), before, "memory matches the disk again");
}

#[test]
fn a_reset_keeps_the_vault_so_a_confidential_prompt_still_opens() {
    let (mut old, p, _) = vault_fixture();
    old.theme = "ocean".into();
    old.ui_texts.insert(BACKUP_PW_KEY.into(), "sealed".into());
    assert!(still_opens(&old, &p));
    let fresh = settings_after_reset(&old);
    assert_eq!(fresh.theme, default_theme(), "everything else is reset");
    assert_eq!(fresh.ui_texts.get(BACKUP_PW_KEY).map(String::as_str), Some("sealed"));
    assert!(still_opens(&fresh, &p), "the same password must open the prompt after a reset");
}

#[test]
fn a_reset_never_shortens_what_the_old_settings_kept() {
    let mut old = Settings { retention_defaults_v2: false, ..Settings::default() };
    old.migrate(); // an install from before the 30/90-day defaults: keep forever
    let fresh = settings_after_reset(&old);
    assert_eq!(history_max_age(&fresh), None, "a reset must not start pruning the copy history");
    assert_eq!(fresh.ui_values.get("recordingRetentionDays"), Some(&0.0));
    // A window longer than the default is kept as well; a shorter one takes the default.
    let mut old = Settings::default();
    old.ui_values.insert("historyDays".into(), 365.0);
    old.ui_values.insert("recordingRetentionDays".into(), 7.0);
    let fresh = settings_after_reset(&old);
    assert_eq!(fresh.ui_values.get("historyDays"), Some(&365.0));
    assert!(!fresh.ui_values.contains_key("recordingRetentionDays"));
    // A fresh install resets to the defaults.
    let fresh = settings_after_reset(&Settings::default());
    assert!(!fresh.ui_values.contains_key("historyDays"));
    assert!(!fresh.ui_values.contains_key("recordingRetentionDays"));
}

#[test]
fn a_settings_only_import_keeps_the_local_vault_whatever_the_file_carries() {
    let _pick = PICK_HISTORY_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    for with_salt in [true, false] {
        let (settings, p, _) = vault_fixture();
        let mut store = vault_store(settings, p.clone());
        apply_import(&mut store, foreign_backup(with_salt), false, true, &[]);
        assert_eq!(store.settings.ui_texts.get("marker").map(String::as_str), Some("THEIRS"), "the settings did come in");
        assert!(still_opens(&store.settings, &p), "file with salt: {with_salt}");
    }
}

#[test]
fn a_settings_file_cannot_replace_the_local_vault() {
    let (mut live, p, _) = vault_fixture();
    let mut file = SettingsOnlyExport::default();
    file.ui_texts.insert(SECRET_SALT_KEY.into(), "Zm9yZWlnbi1zYWx0".into());
    file.ui_texts.insert(SECRET_VERIFY_KEY.into(), "Zm9yZWlnbi12ZXJpZnk=".into());
    file.ui_texts.insert("copyFont".into(), "Consolas".into());
    strip_denied_import_keys(&mut file);
    merge_settings_only(&mut live, file, |_| true).unwrap();
    assert_eq!(live.ui_texts.get("copyFont").map(String::as_str), Some("Consolas"));
    assert!(still_opens(&live, &p));
}

#[test]
fn a_full_import_with_data_takes_the_backups_own_vault_keys() {
    let _pick = PICK_HISTORY_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let (settings, p, _) = vault_fixture();
    let mut store = vault_store(settings, p);
    let mut backup = foreign_backup(true);
    backup.prompts = vec![test_prompt("theirs")];
    apply_import(&mut store, backup, true, true, &[]);
    assert_eq!(store.settings.ui_texts.get(SECRET_SALT_KEY).map(String::as_str), Some("Zm9yZWlnbi1zYWx0"));
    assert_eq!(store.settings.ui_texts.get(SECRET_VERIFY_KEY).map(String::as_str), Some("Zm9yZWlnbi12ZXJpZnk="));
}

// A settings-only restore of a stored snapshot merges the settings row in the
// database itself; the vault keys of the live row must come through it.
#[test]
fn a_settings_only_restore_keeps_the_local_vault() {
    let dir = std::env::temp_dir();
    let target = dir.join(format!("{}-test-restore-vault-target-{}.db", brand::SLUG, std::process::id()));
    let staged = dir.join(format!("{}-test-restore-vault-staged-{}.db", brand::SLUG, std::process::id()));
    let (live, p, _) = vault_fixture();
    {
        let conn = full_schema_db(&target, "target");
        db_write_settings(&conn, &live).unwrap();
    }
    {
        let conn = full_schema_db(&staged, "staged");
        let mut theirs = Settings::default();
        theirs.ui_texts.insert("marker".into(), "THEIRS".into());
        theirs.ui_texts.insert(SECRET_SALT_KEY.into(), "Zm9yZWlnbi1zYWx0".into());
        theirs.ui_texts.insert(SECRET_VERIFY_KEY.into(), "Zm9yZWlnbi12ZXJpZnk=".into());
        db_write_settings(&conn, &theirs).unwrap();
    }
    restore_selective(&target, &staged, "settings").unwrap();
    let conn = Connection::open(&target).unwrap();
    let (_, restored, _, _, _) = db_load(&conn, &mut WrittenRows::new());
    let restored = restored.expect("settings row");
    assert_eq!(restored.ui_texts.get("marker").map(String::as_str), Some("THEIRS"), "the backup settings did come in");
    assert!(still_opens(&restored, &p), "the local vault keys must survive");
    drop(conn);
    let _ = std::fs::remove_file(&target);
    let _ = std::fs::remove_file(&staged);
}

// The prompts stay with a settings-only restore, and so does what their deletes still owe the
// sync folder.
#[test]
fn settings_from_elsewhere_keep_the_deletes_owed_to_the_folder() {
    let _pick = PICK_HISTORY_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let live = || Settings {
        sync_off_deletes: vec!["mine".into()],
        sync_trash_marks: [("owed".to_string(), 0)].into(),
        ..Settings::default()
    };
    let check = |s: &Settings, how: &str| {
        assert_eq!(s.sync_off_deletes, ["mine"], "{how}");
        assert_eq!(s.sync_trash_marks, [("owed".to_string(), 0)].into(), "{how}");
    };
    let mut store = blank_store();
    store.settings = live();
    let mut backup = foreign_backup(false);
    backup.settings.sync_off_deletes = vec!["theirs".into()];
    apply_import(&mut store, backup, false, true, &[]);
    check(&store.settings, "import");

    let dir = std::env::temp_dir();
    let target = dir.join(format!("{}-test-restore-owed-target-{}.db", brand::SLUG, std::process::id()));
    let staged = dir.join(format!("{}-test-restore-owed-staged-{}.db", brand::SLUG, std::process::id()));
    db_write_settings(&full_schema_db(&target, "target"), &live()).unwrap();
    let theirs = Settings { sync_off_deletes: vec!["theirs".into()], ..Settings::default() };
    db_write_settings(&full_schema_db(&staged, "staged"), &theirs).unwrap();
    restore_selective(&target, &staged, "settings").unwrap();
    let conn = Connection::open(&target).unwrap();
    let (_, restored, _, _, _) = db_load(&conn, &mut WrittenRows::new());
    check(&restored.expect("settings row"), "restore");
    drop(conn);
    let _ = std::fs::remove_file(&target);
    let _ = std::fs::remove_file(&staged);
}

// ---- review follow-ups: vault follows the prompts, stale fallbacks, snapshot restores ----

#[test]
fn a_data_import_takes_the_backups_vault_keys_or_keeps_local_ones_when_it_has_none() {
    let _pick = PICK_HISTORY_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let (settings, p, _) = vault_fixture();
    let mut store = vault_store(settings.clone(), p.clone());
    apply_import(&mut store, foreign_backup(true), true, false, &[]);
    assert_eq!(store.settings.ui_texts.get(SECRET_SALT_KEY).map(String::as_str), Some("Zm9yZWlnbi1zYWx0"), "keys follow the prompts");
    assert_eq!(store.settings.ui_texts.get("marker"), None, "data scope still leaves the other settings alone");

    let mut store = vault_store(settings.clone(), p.clone());
    apply_import(&mut store, foreign_backup(false), true, false, &[]);
    assert!(still_opens(&store.settings, &p), "a backup without keys keeps the local ones");
    let mut store = vault_store(settings, p.clone());
    apply_import(&mut store, foreign_backup(false), true, true, &[]);
    assert!(still_opens(&store.settings, &p), "full import of a backup without keys keeps the local ones");
    assert_eq!(store.settings.ui_texts.get("marker").map(String::as_str), Some("THEIRS"));
}

#[test]
fn carrying_vault_keys_from_a_source_without_them_changes_nothing() {
    let (with, _, _) = vault_fixture();
    let mut to = with.clone();
    carry_vault_keys(&Settings::default(), &mut to);
    assert_eq!(to.ui_texts.get(SECRET_SALT_KEY), with.ui_texts.get(SECRET_SALT_KEY));
    assert!(has_vault_keys(&to));
}

#[test]
fn an_import_warns_when_trashed_confidential_prompts_lose_their_key() {
    let _serial = SETTINGS_LOCK_TEST.lock().unwrap_or_else(|e| e.into_inner());
    let _pick = PICK_HISTORY_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let (settings, p, _) = vault_fixture();
    for (trash_secret, expect) in [(true, true), (false, false)] {
        let mut store = vault_store(settings.clone(), p.clone());
        let mut t = test_prompt("trashed");
        t.secret = trash_secret;
        store.trash.push(t);
        let r = run_import(&mut store, foreign_backup(true), true, true, &[], |_, _, _| true).unwrap();
        assert_eq!(r.3, expect, "trash holds a confidential prompt: {trash_secret}");
    }
    let mut store = vault_store(settings, p);
    let mut t = test_prompt("trashed");
    t.secret = true;
    store.trash.push(t);
    let r = run_import(&mut store, foreign_backup(false), true, true, &[], |_, _, _| true).unwrap();
    assert!(!r.3, "keys unchanged, nothing to warn about");
}

#[test]
fn an_import_that_swaps_the_vault_keys_ends_the_unlocked_session() {
    let _serial = SETTINGS_LOCK_TEST.lock().unwrap_or_else(|e| e.into_inner());
    let _pick = PICK_HISTORY_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let (settings, p, _) = vault_fixture();
    for (foreign, expect_locked) in [(true, true), (false, false)] {
        *SECRET_SESSION.lock().unwrap_or_else(|e| e.into_inner()) =
            Some(SecretSession { key: SecretKey::new([7u8; 32]), unlocked_at: std::time::Instant::now() });
        let mut store = vault_store(settings.clone(), p.clone());
        run_import(&mut store, foreign_backup(foreign), true, true, &[], |_, _, _| true).unwrap();
        assert_eq!(secret_session_key(0).is_none(), expect_locked, "foreign keys: {foreign}");
    }
    *SECRET_SESSION.lock().unwrap_or_else(|e| e.into_inner()) = None;
}

#[test]
fn adopting_another_store_ends_the_session_only_when_its_vault_differs() {
    let _serial = SETTINGS_LOCK_TEST.lock().unwrap_or_else(|e| e.into_inner());
    let (settings, _, _) = vault_fixture();
    let foreign = foreign_backup(true).settings;
    for (new, expect_locked) in [(&foreign, true), (&settings, false)] {
        *SECRET_SESSION.lock().unwrap_or_else(|e| e.into_inner()) =
            Some(SecretSession { key: SecretKey::new([7u8; 32]), unlocked_at: std::time::Instant::now() });
        end_session_if_vault_changed(&settings, new);
        assert_eq!(secret_session_key(0).is_none(), expect_locked);
    }
    *SECRET_SESSION.lock().unwrap_or_else(|e| e.into_inner()) = None;
}

#[test]
fn a_data_restore_moves_the_vault_keys_along_with_the_prompts() {
    let dir = std::env::temp_dir();
    let target = dir.join(format!("{}-test-restore-vaultdata-target-{}.db", brand::SLUG, std::process::id()));
    let staged = dir.join(format!("{}-test-restore-vaultdata-staged-{}.db", brand::SLUG, std::process::id()));
    let (live, _, _) = vault_fixture();
    {
        let conn = full_schema_db(&target, "target");
        db_write_settings(&conn, &live).unwrap();
    }
    {
        let conn = full_schema_db(&staged, "staged");
        let mut theirs = Settings::default();
        theirs.ui_texts.insert("marker".into(), "THEIRS".into());
        theirs.ui_texts.insert(SECRET_SALT_KEY.into(), "Zm9yZWlnbi1zYWx0".into());
        theirs.ui_texts.insert(SECRET_VERIFY_KEY.into(), "Zm9yZWlnbi12ZXJpZnk=".into());
        db_write_settings(&conn, &theirs).unwrap();
    }
    restore_selective(&target, &staged, "data").unwrap();
    let conn = Connection::open(&target).unwrap();
    let after = read_settings_row(&conn, "main").expect("settings row");
    assert_eq!(after.ui_texts.get(SECRET_SALT_KEY).map(String::as_str), Some("Zm9yZWlnbi1zYWx0"));
    assert_eq!(after.ui_texts.get("marker"), None, "the other settings stay local");
    drop(conn);
    let _ = std::fs::remove_file(&target);
    let _ = std::fs::remove_file(&staged);
}
