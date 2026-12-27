use super::*;
use super::backup_import_common::*;
use super::prompts_voice_common::PICK_HISTORY_LOCK;

#[test]
fn settings_only_payload_omits_every_leftover_receiver_secret() {
    let mut s = Settings::default();
    for k in OLD_REMOTE_SECRETS {
        s.ui_texts.insert(k.to_string(), "value".into());
    }
    s.ui_texts.insert("copyFont".into(), "Consolas".into());
    let payload = settings_only_payload(&s);
    for k in OLD_REMOTE_SECRETS {
        assert!(!payload.ui_texts.contains_key(k), "{k} must not be exported");
    }
    assert_eq!(payload.ui_texts.get("copyFont").map(String::as_str), Some("Consolas"));
    let json = serde_json::to_string(&payload).unwrap();
    assert!(!json.contains("remoteTls") && !json.contains("remotePassword"));
    let mut incoming = payload;
    incoming.ui_texts.insert("remoteTlsKey".into(), "planted".into());
    strip_denied_import_keys(&mut incoming);
    assert!(!incoming.ui_texts.contains_key("remoteTlsKey"));
}

#[test]
fn strip_remote_secrets_removes_exactly_the_four_secret_rows() {
    let mut texts = std::collections::HashMap::new();
    for k in OLD_REMOTE_SECRETS {
        texts.insert(k.to_string(), "value".to_string());
    }
    texts.insert("copyFont".into(), "Consolas".into());
    texts.insert(BACKUP_PW_KEY.into(), "sealed".into());
    strip_remote_secrets(&mut texts);
    let mut left: Vec<&str> = texts.keys().map(String::as_str).collect();
    left.sort_unstable();
    let mut want = vec!["copyFont", BACKUP_PW_KEY];
    want.sort_unstable();
    assert_eq!(left, want, "only the leftover receiver secrets go; every other row stays");
    for k in OLD_REMOTE_SECRETS {
        assert!(is_remote_secret_key(k));
    }
    assert!(!is_remote_secret_key("remotePort") && !is_remote_secret_key("copyFont"));
}

#[test]
fn a_full_import_never_brings_in_a_foreign_receiver_secret() {
    let _pick = PICK_HISTORY_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut store = Store { prompts: vec![], trash: Vec::new(), settings: Settings::default(), prompts_locked: false, search_index: Default::default(), written: Default::default() };
    let mut foreign = Settings::default();
    for k in OLD_REMOTE_SECRETS {
        foreign.ui_texts.insert(k.to_string(), "theirs".into());
    }
    let backup = Backup { prompts: vec![], settings: foreign };
    apply_import(&mut store, backup, false, true, &[]);
    for k in OLD_REMOTE_SECRETS {
        assert!(!store.settings.ui_texts.contains_key(k), "{k} must not arrive from a file");
    }
}

#[test]
fn a_full_import_keeps_the_readable_files_still_to_be_removed() {
    let _pick = PICK_HISTORY_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    for want_data in [true, false] {
        let mut store = Store { prompts: vec![], trash: Vec::new(), settings: Settings::default(), prompts_locked: false, search_index: Default::default(), written: Default::default() };
        store.settings.sync_secret_files = vec!["gone".into()];
        apply_import(&mut store, Backup { prompts: vec![], settings: Settings::default() }, want_data, true, &[]);
        assert_eq!(store.settings.sync_secret_files, ["gone"], "with prompts: {want_data}");
    }
}

#[test]
fn a_settings_file_cannot_set_consent_or_lock_switches() {
    let mut live = local_consent_settings();
    let mut file = SettingsOnlyExport::default();
    for k in CONSENT_KEYS {
        file.ui_flags.insert(k.into(), k == "voiceOnlineOk");
    }
    file.ui_flags.insert("copyFlash".into(), false);
    let skipped = strip_denied_import_keys(&mut file);
    assert_eq!(skipped, 1, "the consent row counts as skipped");
    merge_settings_only(&mut live, file, |_| true).unwrap();
    assert_consent_kept(&live, "settings-only import");
    assert_eq!(live.ui_flags.get("copyFlash"), Some(&false), "ordinary rows still apply");
}

#[test]
fn a_full_import_cannot_set_consent_or_lock_switches() {
    let _pick = PICK_HISTORY_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut store = Store { prompts: vec![], trash: Vec::new(), settings: local_consent_settings(), prompts_locked: false, search_index: Default::default(), written: Default::default() };
    apply_import(&mut store, Backup { prompts: vec![], settings: hostile_consent_settings() }, false, true, &[]);
    assert_consent_kept(&store.settings, "full import");
    assert_eq!(store.settings.ui_flags.get("copyFlash"), Some(&false));
    // A machine that never had the rows does not receive them either.
    let mut bare = Store { prompts: vec![], trash: Vec::new(), settings: Settings::default(), prompts_locked: false, search_index: Default::default(), written: Default::default() };
    apply_import(&mut bare, Backup { prompts: vec![], settings: hostile_consent_settings() }, false, true, &[]);
    for k in CONSENT_KEYS {
        assert!(!bare.settings.ui_flags.contains_key(k), "{k} must not arrive");
    }
}

#[test]
fn a_settings_restore_cannot_set_consent_or_lock_switches() {
    let (target, staged) = consent_restore_pair("sel", &local_consent_settings(), Some(&hostile_consent_settings()));
    restore_selective(&target, &staged, "settings").unwrap();
    let after = read_settings_row(&Connection::open(&target).unwrap(), "main").unwrap();
    assert_consent_kept(&after, "settings-scope restore");
    assert_eq!(after.ui_flags.get("copyFlash"), Some(&false));
    let _ = std::fs::remove_file(&target);
    let _ = std::fs::remove_file(&staged);
}

#[test]
fn a_whole_snapshot_restore_cannot_set_consent_or_lock_switches() {
    // Shared by the in-app restore and the command-line standalone restore.
    let (target, staged) = consent_restore_pair("all", &local_consent_settings(), Some(&hostile_consent_settings()));
    keep_machine_in_staged(&target, &staged).unwrap();
    let after = read_settings_row(&Connection::open(&staged).unwrap(), "main").unwrap();
    assert_consent_kept(&after, "whole-snapshot restore");
    let _ = std::fs::remove_file(&target);
    let _ = std::fs::remove_file(&staged);
}

#[test]
fn a_whole_snapshot_restore_onto_a_machine_without_settings_drops_the_switches() {
    let dir = std::env::temp_dir();
    let target = dir.join(format!("{}-test-consent-none-target-{}.db", brand::SLUG, std::process::id()));
    let staged = dir.join(format!("{}-test-consent-none-staged-{}.db", brand::SLUG, std::process::id()));
    let _ = full_schema_db(&target, "target");
    let s = full_schema_db(&staged, "staged");
    db_write_settings(&s, &hostile_consent_settings()).unwrap();
    drop(s);
    keep_machine_in_staged(&target, &staged).unwrap();
    let after = read_settings_row(&Connection::open(&staged).unwrap(), "main").unwrap();
    for k in CONSENT_KEYS {
        assert!(!after.ui_flags.contains_key(k), "{k} must not arrive");
    }
    assert_eq!(after.ui_flags.get("copyFlash"), Some(&false));
    let _ = std::fs::remove_file(&target);
    let _ = std::fs::remove_file(&staged);
}

#[test]
fn restoring_prompts_on_a_synced_machine_leaves_the_folder_write_owed() {
    for scope in ["all", "data"] {
        let dir = std::env::temp_dir();
        let target = dir.join(format!("{}-test-owed-{scope}-target-{}.db", brand::SLUG, std::process::id()));
        let staged = dir.join(format!("{}-test-owed-{scope}-staged-{}.db", brand::SLUG, std::process::id()));
        let mut synced = Settings::default();
        synced.ui_flags.insert("promptSync".into(), true);
        synced.sync_secret_files = vec!["gone".into()];
        let t = full_schema_db(&target, "target");
        db_write_settings(&t, &synced).unwrap();
        drop(t);
        let s = full_schema_db(&staged, "staged");
        db_write_settings(&s, &Settings::default()).unwrap();
        drop(s);
        let after = if scope == "all" {
            keep_machine_in_staged(&target, &staged).unwrap();
            read_settings_row(&Connection::open(&staged).unwrap(), "main").unwrap()
        } else {
            restore_selective(&target, &staged, scope).unwrap();
            read_settings_row(&Connection::open(&target).unwrap(), "main").unwrap()
        };
        assert!(after.sync_restore_owed, "{scope}");
        assert_eq!(after.sync_secret_files, ["gone"], "{scope}: a readable file would stay in the folder");
        let _ = std::fs::remove_file(&target);
        let _ = std::fs::remove_file(&staged);
    }
}

#[test]
fn a_settings_restore_onto_a_machine_without_settings_drops_the_switches() {
    let dir = std::env::temp_dir();
    let target = dir.join(format!("{}-test-consent-selnone-target-{}.db", brand::SLUG, std::process::id()));
    let staged = dir.join(format!("{}-test-consent-selnone-staged-{}.db", brand::SLUG, std::process::id()));
    let t = full_schema_db(&target, "target");
    drop(t);
    let s = full_schema_db(&staged, "staged");
    let mut hostile = hostile_consent_settings();
    hostile.ui_flags.insert("remoteApi".into(), true);
    hostile.autostart = true;
    db_write_settings(&s, &hostile).unwrap();
    drop(s);
    restore_selective(&target, &staged, "settings").unwrap();
    let after = read_settings_row(&Connection::open(&target).unwrap(), "main").unwrap();
    for k in CONSENT_KEYS.iter().chain(["remoteApi"].iter()) {
        assert!(!after.ui_flags.contains_key(*k), "{k} must not arrive");
    }
    assert!(!after.autostart, "a restore must not register autostart on a bare machine");
    assert_eq!(after.ui_flags.get("copyFlash"), Some(&false));
    let _ = std::fs::remove_file(&target);
    let _ = std::fs::remove_file(&staged);
}

#[test]
fn a_snapshot_restore_onto_a_machine_without_settings_drops_the_switches() {
    let dir = std::env::temp_dir();
    let target = dir.join(format!("{}-test-consent-stagednone-target-{}.db", brand::SLUG, std::process::id()));
    let staged = dir.join(format!("{}-test-consent-stagednone-staged-{}.db", brand::SLUG, std::process::id()));
    let _ = std::fs::remove_file(&target);
    let s = full_schema_db(&staged, "staged");
    let mut hostile = hostile_consent_settings();
    hostile.autostart = true;
    db_write_settings(&s, &hostile).unwrap();
    drop(s);
    keep_machine_in_staged(&target, &staged).unwrap();
    let after = read_settings_row(&Connection::open(&staged).unwrap(), "main").unwrap();
    for k in CONSENT_KEYS {
        assert!(!after.ui_flags.contains_key(k), "{k} must not arrive");
    }
    assert!(!after.autostart, "a restore must not register autostart on a bare machine");
    assert_eq!(after.ui_flags.get("copyFlash"), Some(&false));
    let _ = std::fs::remove_file(&target);
    let _ = std::fs::remove_file(&staged);
}

#[test]
fn the_cli_refusal_and_the_import_denylist_are_one_list() {
    for k in CONSENT_KEYS {
        assert!(is_import_denied_flag(k), "{k} must be on the import denylist");
    }
}

#[test]
fn a_full_import_cannot_plant_network_or_machine_settings() {
    let _pick = PICK_HISTORY_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut store = Store { prompts: vec![], trash: Vec::new(), settings: Settings::default(), prompts_locked: false, search_index: Default::default(), written: Default::default() };
    store.settings.ui_flags.insert("remoteApi".into(), false);
    store.settings.ui_texts.insert("remotePasswordHash".into(), "mine".into());
    let backup = Backup { prompts: vec![], settings: hostile_settings() };
    apply_import(&mut store, backup, false, true, &[]);
    let s = &store.settings;
    for k in ["remoteNetworkFilter", "remoteTlsShortLived", "urlScheme", "urlSchemeOpenAllowed", "urlSchemeCopyAllowed", "demoMode", "allowMultipleInstances", "promptSync"] {
        assert!(!s.ui_flags.contains_key(k), "{k} must not be imported");
    }
    assert_eq!(s.ui_flags.get("remoteApi"), Some(&false), "this machine's own value stays");
    assert_eq!(s.ui_texts.get("remotePasswordHash").map(String::as_str), Some("mine"));
    assert!(!s.ui_texts.contains_key("remoteAllowedRanges"));
    assert!(!s.ui_values.contains_key("remotePort") && !s.ui_values.contains_key("remoteRateLimit"));
    assert!(!s.autostart, "a file cannot switch the autostart registration on");
    assert_eq!(s.ui_values.get("tileGap"), Some(&7.0), "ordinary settings still arrive");
    assert_eq!(s.ui_texts.get("copyFont").map(String::as_str), Some("Consolas"));
    assert_eq!(s.ui_flags.get("copyFlash"), Some(&false));
}

#[test]
fn a_settings_file_previews_every_denied_key_as_skipped_and_changes_none() {
    let hostile = hostile_settings();
    let mut incoming = SettingsOnlyExport { ui_flags: hostile.ui_flags.clone(), ui_values: hostile.ui_values.clone(), ui_texts: hostile.ui_texts.clone() };
    incoming.ui_texts.insert(SECRET_SALT_KEY.into(), "foreign".into());
    incoming.ui_texts.insert(SECRET_VERIFY_KEY.into(), "foreign".into());
    let skipped = strip_denied_import_keys(&mut incoming);
    // 9 flags, 2 values, 4 texts + 3 certificate values + 2 vault keys
    assert_eq!(skipped, 9 + 2 + 4 + 3, "the vault rows are dropped silently");
    assert_eq!(incoming.ui_flags.keys().collect::<Vec<_>>(), vec!["copyFlash"]);
    assert_eq!(incoming.ui_values.keys().collect::<Vec<_>>(), vec!["tileGap"]);
    assert_eq!(incoming.ui_texts.keys().collect::<Vec<_>>(), vec!["copyFont"]);
    let mut live = Settings::default();
    live.ui_flags.insert("remoteApi".into(), false);
    let mut again = SettingsOnlyExport { ui_flags: hostile.ui_flags, ui_values: hostile.ui_values, ui_texts: hostile.ui_texts };
    strip_denied_import_keys(&mut again);
    let _ = merge_settings_only(&mut live, again, |_| true).unwrap();
    let after: serde_json::Value = serde_json::from_str(&serde_json::to_string(&live).unwrap()).unwrap();
    assert_eq!(after["ui_flags"]["remoteApi"], serde_json::json!(false));
    assert!(after["ui_flags"].get("remoteNetworkFilter").is_none());
    assert!(after["ui_texts"].get("remotePasswordHash").is_none());
}

#[test]
fn a_settings_import_that_cannot_be_saved_changes_nothing() {
    let mut live = Settings::default();
    live.ui_values.insert("tileGap".into(), 3.0);
    let before = serde_json::to_string(&live).unwrap();
    let mut saw = 0;
    let r = merge_settings_only(&mut live, theme_file(9.0), |_| {
        saw += 1;
        false
    });
    assert_eq!(r, Err("save-failed".to_string()));
    assert_eq!(saw, 1, "exactly one write was attempted");
    assert_eq!(serde_json::to_string(&live).unwrap(), before, "memory must equal what disk still holds");
}

#[test]
fn a_saved_settings_import_is_what_was_written_and_survives_a_reload() {
    let mut live = Settings::default();
    live.ui_values.insert("tileGap".into(), 3.0);
    live.ui_texts.insert("untouched".into(), "keep".into());
    let mut written = None;
    let changed = merge_settings_only(&mut live, theme_file(9.0), |s| {
        written = Some(serde_json::to_string(s).unwrap());
        true
    })
    .unwrap();
    assert_eq!(changed, 3);
    assert_eq!(written.as_deref(), Some(serde_json::to_string(&live).unwrap().as_str()), "what was saved is what is live");
    let reloaded: Settings = serde_json::from_str(&written.unwrap()).unwrap();
    assert_eq!(reloaded.ui_values.get("tileGap"), Some(&9.0));
    assert_eq!(reloaded.ui_flags.get("trayRecent"), Some(&true));
    assert_eq!(reloaded.ui_texts.get("untouched").map(String::as_str), Some("keep"), "a row the file never mentions stays");
    assert!(capture_excluded(&reloaded) == capture_excluded(&live), "the capture state follows the same settings");
}

#[test]
fn a_snapshot_restore_keeps_this_machines_network_and_credential_values() {
    let dir = std::env::temp_dir();
    for scope in ["settings", "all"] {
        let target = dir.join(format!("{}-test-restore-machine-{scope}-target-{}.db", brand::SLUG, std::process::id()));
        let staged = dir.join(format!("{}-test-restore-machine-{scope}-staged-{}.db", brand::SLUG, std::process::id()));
        {
            let conn = full_schema_db(&target, "target");
            db_write_settings(&conn, &local_machine_settings()).unwrap();
        }
        {
            let conn = full_schema_db(&staged, "staged");
            db_write_settings(&conn, &old_snapshot_settings()).unwrap();
        }
        if scope == "settings" {
            restore_selective(&target, &staged, scope).unwrap();
        } else {
            keep_machine_in_staged(&target, &staged).unwrap();
            std::fs::rename(&staged, &target).unwrap();
        }
        let conn = Connection::open(&target).unwrap();
        assert_machine_values_are_local(&read_settings_row(&conn, "main").expect("settings row"));
        drop(conn);
        let _ = std::fs::remove_file(&target);
        let _ = std::fs::remove_file(&staged);
    }
}

#[test]
fn a_full_import_keeps_the_update_choices_and_the_clipboard_watcher_of_this_machine() {
    let _pick = PICK_HISTORY_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut store = Store { prompts: vec![], trash: Vec::new(), settings: local_machine_settings(), prompts_locked: false, search_index: Default::default(), written: Default::default() };
    apply_import(&mut store, Backup { prompts: vec![], settings: old_snapshot_settings() }, false, true, &[]);
    assert_machine_values_are_local(&store.settings);
}

#[test]
fn a_settings_export_carries_no_password_hash_or_sealed_backup_password() {
    let mut s = Settings::default();
    s.ui_texts.insert("remotePasswordHash".into(), "hash".into());
    s.ui_texts.insert(BACKUP_PW_KEY.into(), "sealed".into());
    s.ui_texts.insert("copyFont".into(), "Consolas".into());
    let payload = settings_only_payload(&s);
    assert!(!payload.ui_texts.contains_key("remotePasswordHash"));
    assert!(!payload.ui_texts.contains_key(BACKUP_PW_KEY));
    assert!(payload.ui_texts.contains_key("copyFont"));
}

#[test]
fn a_window_copy_of_the_settings_has_no_leftover_receiver_secret() {
    let mut s = Settings::default();
    for k in ["remoteTlsKey", "remoteTlsCert", "remoteTlsCa", REMOTE_PASSWORD_KEY] {
        s.ui_texts.insert(k.into(), "secret".into());
    }
    s.ui_texts.insert(BACKUP_PW_KEY.into(), "sealed".into());
    s.ui_texts.insert("copyFont".into(), "Consolas".into());
    let copy = webview_settings(&s);
    for k in ["remoteTlsKey", "remoteTlsCert", "remoteTlsCa", REMOTE_PASSWORD_KEY, BACKUP_PW_KEY] {
        assert!(!copy.ui_texts.contains_key(k), "{k} must stay in the backend");
    }
    assert!(copy.ui_texts.contains_key("copyFont"), "ordinary rows still reach the window");
    assert!(s.ui_texts.contains_key(BACKUP_PW_KEY), "the stored settings keep it");
}

#[test]
fn a_window_copy_of_the_settings_has_no_vault_rows() {
    let mut s = Settings::default();
    for key in SECRET_VAULT_KEYS {
        s.ui_texts.insert(key.into(), "row".into());
    }
    s.ui_texts.insert("copyFont".into(), "Consolas".into());
    let copy = webview_settings(&s);
    for key in SECRET_VAULT_KEYS {
        assert!(!copy.ui_texts.contains_key(key), "{key} must stay in the backend");
        assert!(s.ui_texts.contains_key(key), "the stored settings keep {key}");
    }
    assert!(copy.ui_texts.contains_key("copyFont"));
}

// ---- the key display in recordings follows the machine, never a file ----

const KEY_DISPLAY: [&str; 2] = ["keyOverlay", "keyOverlayShortcutsOnly"];

fn key_display(on: bool) -> Settings {
    let mut s = Settings::default();
    for k in KEY_DISPLAY {
        s.ui_flags.insert(k.into(), on);
    }
    s
}

fn assert_key_display(s: &Settings, want: Option<bool>, what: &str) {
    for k in KEY_DISPLAY {
        assert_eq!(s.ui_flags.get(k).copied(), want, "{what}: {k}");
    }
}

#[test]
fn a_settings_file_neither_switches_nor_carries_the_key_display() {
    for local in [false, true] {
        let mut live = key_display(local);
        let mut file = SettingsOnlyExport { ui_flags: key_display(!local).ui_flags, ..Default::default() };
        assert_eq!(strip_denied_import_keys(&mut file), 2, "both rows count as skipped");
        merge_settings_only(&mut live, file, |_| true).unwrap();
        assert_key_display(&live, Some(local), "settings import");
        let payload = settings_only_payload(&live);
        assert!(KEY_DISPLAY.iter().all(|k| !payload.ui_flags.contains_key(*k)), "a settings export leaves them out");
    }
}

#[test]
fn a_full_restore_keeps_the_key_display_of_this_machine() {
    let _pick = PICK_HISTORY_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    for local in [false, true] {
        let mut store = Store { prompts: vec![], trash: Vec::new(), settings: key_display(local), prompts_locked: false, search_index: Default::default(), written: Default::default() };
        apply_import(&mut store, Backup { prompts: vec![], settings: key_display(!local) }, false, true, &[]);
        assert_key_display(&store.settings, Some(local), "full import");
        let (target, staged) = consent_restore_pair(&format!("keys-all-{local}"), &key_display(local), Some(&key_display(!local)));
        keep_machine_in_staged(&target, &staged).unwrap();
        let after = read_settings_row(&Connection::open(&staged).unwrap(), "main").unwrap();
        assert_key_display(&after, Some(local), "whole-snapshot restore");
        let _ = std::fs::remove_file(&target);
        let _ = std::fs::remove_file(&staged);
    }
}

#[test]
fn a_settings_only_restore_keeps_the_key_display_of_this_machine() {
    for local in [false, true] {
        let (target, staged) = consent_restore_pair(&format!("keys-sel-{local}"), &key_display(local), Some(&key_display(!local)));
        restore_selective(&target, &staged, "settings").unwrap();
        let after = read_settings_row(&Connection::open(&target).unwrap(), "main").unwrap();
        assert_key_display(&after, Some(local), "settings-only restore");
        let _ = std::fs::remove_file(&target);
        let _ = std::fs::remove_file(&staged);
    }
}

#[test]
fn a_first_start_restore_leaves_the_key_display_unset() {
    let dir = std::env::temp_dir();
    for theirs in [false, true] {
        for way in ["settings", "all"] {
            let target = dir.join(format!("{}-test-keys-first-{way}-{theirs}-target-{}.db", brand::SLUG, std::process::id()));
            let staged = dir.join(format!("{}-test-keys-first-{way}-{theirs}-staged-{}.db", brand::SLUG, std::process::id()));
            drop(full_schema_db(&target, "target"));
            let s = full_schema_db(&staged, "staged");
            db_write_settings(&s, &key_display(theirs)).unwrap();
            drop(s);
            let after = if way == "all" {
                keep_machine_in_staged(&target, &staged).unwrap();
                read_settings_row(&Connection::open(&staged).unwrap(), "main").unwrap()
            } else {
                restore_selective(&target, &staged, way).unwrap();
                read_settings_row(&Connection::open(&target).unwrap(), "main").unwrap()
            };
            assert_key_display(&after, None, way);
            let _ = std::fs::remove_file(&target);
            let _ = std::fs::remove_file(&staged);
        }
    }
}
