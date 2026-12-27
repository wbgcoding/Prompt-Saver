use super::*;
use super::timer_common::*;

#[test]
fn fresh_settings_close_to_tray() {
    assert!(Settings::default().minimize_to_tray);
    let bare: Settings = serde_json::from_str("{}").unwrap();
    assert!(bare.minimize_to_tray, "a store without the field gets the new default");
    let kept: Settings = serde_json::from_str(r#"{"minimize_to_tray":false}"#).unwrap();
    assert!(!kept.minimize_to_tray, "a stored false stays false");
}

#[test]
fn old_store_keeps_retention_forever() {
    let mut s: Settings = serde_json::from_str("{}").unwrap();
    assert!(!s.retention_defaults_v2, "a store without the marker predates the new defaults");
    s.migrate();
    assert_eq!(s.ui_values.get("historyDays"), Some(&0.0));
    assert_eq!(s.ui_values.get("recordingRetentionDays"), Some(&0.0));
    assert_eq!(history_max_age(&s), None);
    assert!(s.retention_defaults_v2);
}

#[test]
fn old_store_keeps_explicit_retention() {
    let mut s: Settings = serde_json::from_str(r#"{"ui_values":{"historyDays":7.0}}"#).unwrap();
    s.migrate();
    assert_eq!(s.ui_values.get("historyDays"), Some(&7.0), "a stored value is never touched");
    assert_eq!(s.ui_values.get("recordingRetentionDays"), Some(&0.0));
    assert_eq!(history_max_age(&s), Some(7 * 86_400));
}

#[test]
fn new_store_gets_retention_defaults() {
    let mut s = Settings::default();
    s.migrate();
    assert!(!s.ui_values.contains_key("historyDays"));
    assert!(!s.ui_values.contains_key("recordingRetentionDays"));
    assert_eq!(history_max_age(&s), Some(30 * 86_400));
    assert_eq!(ui_default("recordingRetentionDays"), 90.0);
}

#[test]
fn secret_timeout_defaults_to_15() {
    let mut s = Settings::default();
    assert_eq!(secret_timeout_min(&s), 15, "an untouched store locks after 15 minutes");
    s.ui_values.insert("secretTimeoutMin".into(), 0.0);
    assert_eq!(secret_timeout_min(&s), 0, "a stored 0 stays 'only on quit'");
    s.ui_values.insert("secretTimeoutMin".into(), 60.0);
    assert_eq!(secret_timeout_min(&s), 60);
}

#[test]
fn cli_delete_drops_the_pill_size_like_the_app() {
    let _g = DdlockGuard::capture();
    let mut settings = Settings::default();
    settings.float_size.insert("p1".to_string(), [320.0, 90.0]);
    let dir = cli_store_fixture("cli-delete-size", "T", &settings);
    assert_eq!(cli_run(&dir, &["delete", "p1", "--yes"]), 0);
    let conn = db_conn_at(&dir).expect("store");
    let mut written = WrittenRows::new();
    let (prompts, settings, ..) = db_load(&conn, &mut written);
    let (trash, ..) = db_load_trash(&conn, &mut written);
    assert!(prompts.is_empty(), "the prompt left the library");
    assert_eq!(trash.iter().map(|p| p.id.as_str()).collect::<Vec<_>>(), ["p1"]);
    assert!(!settings.unwrap_or_default().float_size.contains_key("p1"), "the pill size is let go like the app's own delete does");
    assert_eq!(cli_run(&dir, &["delete", "nope", "--yes"]), 2, "an unknown id stays a not-found answer");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn cli_edit_keeps_a_restore_point() {
    let _g = DdlockGuard::capture();
    let dir = cli_store_fixture("cli-edit-history", "old", &Settings::default());
    assert_eq!(cli_run(&dir, &["edit", "p1", "--text", "new", "--yes"]), 0);
    let versions = cli_versions_of(&dir, "p1");
    assert_eq!(versions.len(), 1, "one edit, one restore point");
    assert_eq!((versions[0].name.as_str(), versions[0].text.as_str()), ("N", "old"));
    // The edit itself landed, and an edit that changes neither name nor text adds nothing.
    assert_eq!(cli_run(&dir, &["edit", "p1", "--text", "new", "--yes"]), 0);
    assert_eq!(cli_run(&dir, &["edit", "p1", "--favorite", "--yes"]), 0);
    assert_eq!(cli_versions_of(&dir, "p1").len(), 1);
    let (prompts, ..) = db_load(&db_conn_at(&dir).expect("store"), &mut WrittenRows::new());
    assert_eq!(prompts[0].text, "new");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn cli_edit_keeps_no_restore_point_with_history_off() {
    let _g = DdlockGuard::capture();
    let mut settings = Settings::default();
    settings.ui_flags.insert("promptHistory".to_string(), false);
    let dir = cli_store_fixture("cli-edit-history-off", "old", &settings);
    assert_eq!(cli_run(&dir, &["edit", "p1", "--text", "new", "--yes"]), 0);
    assert!(cli_versions_of(&dir, "p1").is_empty(), "history is switched off");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn old_store_keeps_grouped_history() {
    // The grouped list was the default: an old store without the switch, or with it on, keeps it.
    for json in ["{}", r#"{"ui_flags":{"historyGrouped":true}}"#] {
        let mut s: Settings = serde_json::from_str(json).unwrap();
        s.migrate();
        assert_eq!(s.ui_texts.get("journalSort").map(String::as_str), Some("grouped"), "{json}");
        assert!(!s.ui_flags.contains_key("historyGrouped"));
        assert!(s.history_sort_seeded);
    }
    // A switch that was off, or a sort already picked, is left alone.
    let mut off: Settings = serde_json::from_str(r#"{"ui_flags":{"historyGrouped":false}}"#).unwrap();
    off.migrate();
    assert!(!off.ui_texts.contains_key("journalSort"));
    let mut picked: Settings = serde_json::from_str(r#"{"ui_texts":{"journalSort":"old"}}"#).unwrap();
    picked.migrate();
    assert_eq!(picked.ui_texts.get("journalSort").map(String::as_str), Some("old"));
}

#[test]
fn fresh_install_history_is_newest_first() {
    let mut s = Settings::default();
    s.migrate();
    assert!(!s.ui_texts.contains_key("journalSort"));
    // Runs once: a later load of the same store does not bring the grouping back.
    let mut old: Settings = serde_json::from_str("{}").unwrap();
    old.migrate();
    old.ui_texts.remove("journalSort");
    old.migrate();
    assert!(!old.ui_texts.contains_key("journalSort"));
}

#[test]
fn headless_writes_are_refused_while_a_leftover_json_file_waits() {
    let _g = DdlockGuard::capture();
    let dir = cli_store_fixture("cli-leftover-json", "old", &Settings::default());
    for file in ["prompts.json", "settings.json"] {
        fs::write(dir.join(file), format!("{ENC_PREFIX}x")).unwrap();
        assert_eq!(cli_run(&dir, &["edit", "p1", "--text", "new", "--yes"]), 3, "{file} waits for the app");
        assert_eq!(cli_run(&dir, &["settings", "set", "theme", "dark", "--yes"]), 3, "{file}");
        assert_eq!(cli_run(&dir, &["get", "p1"]), 0, "a read still works");
        assert_eq!(cli_run(&dir, &["list"]), 0);
        fs::remove_file(dir.join(file)).unwrap();
    }
    assert_eq!(cli_run(&dir, &["edit", "p1", "--text", "new", "--yes"]), 0, "nothing waits any more");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn a_recent_sort_from_the_old_select_still_gets_the_grouping() {
    // 3.1.0 stored "recent" once the select was touched, and grouped that mode on its own.
    let mut recent: Settings = serde_json::from_str(r#"{"ui_texts":{"journalSort":"recent"}}"#).unwrap();
    recent.migrate();
    assert_eq!(recent.ui_texts.get("journalSort").map(String::as_str), Some("grouped"));
    let mut used: Settings = serde_json::from_str(r#"{"ui_texts":{"journalSort":"used"}}"#).unwrap();
    used.migrate();
    assert_eq!(used.ui_texts.get("journalSort").map(String::as_str), Some("used"));
    let mut off: Settings =
        serde_json::from_str(r#"{"ui_flags":{"historyGrouped":false},"ui_texts":{"journalSort":"recent"}}"#).unwrap();
    off.migrate();
    assert_eq!(off.ui_texts.get("journalSort").map(String::as_str), Some("recent"));
}

#[test]
fn defaults_standing_in_for_an_existing_install_keep_the_grouped_history() {
    // A settings row missing next to existing data is read as the defaults of a fresh install.
    let mut fresh = Settings::default();
    mark_existing_install(&mut fresh);
    assert!(!fresh.retention_defaults_v2);
    fresh.migrate();
    assert_eq!(fresh.ui_texts.get("journalSort").map(String::as_str), Some("grouped"));
}

// An unreadable settings row leaves the defaults (cap 100, 30 days) in memory; trimming the copy
// history under them would delete rows the user's real limits keep.
#[test]
fn the_copy_history_is_not_trimmed_while_the_settings_row_is_locked() {
    let s = Settings::default();
    assert_eq!(history_cap_and_cutoff_for(&s, true), (COPY_HISTORY_MAX, None));
    let (cap, cutoff) = history_cap_and_cutoff_for(&s, false);
    assert_eq!(cap, 100);
    assert!(cutoff.is_some(), "readable settings keep the default retention window");
}
