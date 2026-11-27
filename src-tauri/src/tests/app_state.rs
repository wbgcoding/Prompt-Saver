use super::*;
use super::prompts_voice_common::PICK_HISTORY_LOCK;
use serde_json::Value;

fn state_fixture() -> Settings {
    let mut s = Settings::default();
    s.state.insert("tourSeen".into(), Value::Bool(true));
    s.state.insert("storagePanelOpen".into(), Value::Bool(true));
    s.state.insert("recentSearches".into(), Value::String("[\"alpha\"]".into()));
    s.state.insert("pinnedSearches".into(), Value::String("[{\"query\":\"keep\",\"tags\":[],\"sort\":\"\"}]".into()));
    s.state.insert("varDefaults".into(), Value::String("{\"name\":\"Ann\"}".into()));
    s.state.insert("pickHistory".into(), Value::String("#010203".into()));
    s
}

#[test]
fn the_settings_export_carries_no_app_state() {
    let mut s = state_fixture();
    s.ui_flags.insert("colorPicker".into(), true);
    s.ui_texts.insert("copyFont".into(), "mono".into());
    let payload = settings_only_payload(&s);
    let json = serde_json::to_string(&payload).unwrap();
    for k in STATE_FLAG_KEYS.iter().chain(STATE_TEXT_KEYS.iter()) {
        assert!(!json.contains(&format!("\"{k}\"")), "{k} must not be exported");
    }
    assert_eq!(payload.ui_flags.get("colorPicker"), Some(&true));
    assert_eq!(payload.ui_texts.get("copyFont").map(String::as_str), Some("mono"));
}

#[test]
fn a_settings_file_from_before_the_split_cannot_write_app_state() {
    let mut incoming = SettingsOnlyExport::default();
    incoming.ui_flags.insert("tourSeen".into(), false);
    incoming.ui_flags.insert("backupListOpen".into(), true);
    incoming.ui_texts.insert("pinnedSearches".into(), "[]".into());
    incoming.ui_texts.insert("varDefaults".into(), "{}".into());
    incoming.ui_texts.insert("copyFont".into(), "mono".into());
    let skipped = strip_denied_import_keys(&mut incoming);
    assert_eq!(skipped, 4);
    assert!(incoming.ui_flags.is_empty());
    assert_eq!(incoming.ui_texts.len(), 1);
}

#[test]
fn an_import_and_a_backup_restore_keep_this_machines_app_state() {
    let local = state_fixture();
    let mut incoming = Settings::default();
    incoming.state.insert("tourSeen".into(), Value::Bool(false));
    incoming.state.insert("pinnedSearches".into(), Value::String("[]".into()));
    keep_machine_settings(&local, &mut incoming);
    assert_eq!(incoming.state, local.state);
    // A file never brings state along, even through the plain row filter.
    let mut other = state_fixture();
    drop_machine_rows(&mut other);
    assert!(other.state.is_empty());
}

#[test]
fn old_rows_move_into_the_state_once() {
    let mut s = Settings::default();
    s.ui_flags.insert("tourSeen".into(), true);
    s.ui_flags.insert("backupListOpen".into(), false);
    s.ui_flags.insert("varDefaults".into(), false); // the expert switch stays a flag
    s.ui_texts.insert("recentSearches".into(), "[\"a\"]".into());
    s.ui_texts.insert("varDefaults".into(), "{\"x\":\"1\"}".into());
    s.ui_texts.insert("copyFont".into(), "mono".into());
    s.migrate();
    assert_eq!(s.state_flag("tourSeen"), Some(true));
    assert_eq!(s.state_flag("backupListOpen"), Some(false));
    assert_eq!(s.state_text("recentSearches"), Some("[\"a\"]"));
    assert_eq!(s.state_text("varDefaults"), Some("{\"x\":\"1\"}"));
    assert!(!s.ui_flags.contains_key("tourSeen") && !s.ui_flags.contains_key("backupListOpen"));
    assert_eq!(s.ui_flags.get("varDefaults"), Some(&false), "the switch is no state");
    assert!(!s.ui_texts.contains_key("recentSearches") && !s.ui_texts.contains_key("varDefaults"));
    assert_eq!(s.ui_texts.get("copyFont").map(String::as_str), Some("mono"));
    let once = s.state.clone();
    s.migrate();
    assert_eq!(s.state, once, "a second run changes nothing");
    // A row already in the state wins over a stale one among the settings.
    let mut s = Settings::default();
    s.state.insert("tourSeen".into(), Value::Bool(true));
    s.ui_flags.insert("tourSeen".into(), false);
    s.migrate();
    assert_eq!(s.state_flag("tourSeen"), Some(true));
}

#[test]
fn a_stored_state_of_the_wrong_kind_is_dropped() {
    let mut s = Settings::default();
    s.state.insert("tourSeen".into(), Value::String("yes".into()));
    s.state.insert("pinnedSearches".into(), Value::Bool(true));
    s.state.insert("unknownKey".into(), Value::Bool(true));
    s.migrate();
    assert!(s.state.is_empty());
}

#[test]
fn the_state_survives_the_json_round_trip_and_an_old_file_has_none() {
    let s = state_fixture();
    let back: Settings = serde_json::from_str(&serde_json::to_string(&s).unwrap()).unwrap();
    assert_eq!(back.state, s.state);
    let old: Settings = serde_json::from_str("{\"theme\":\"dark\"}").unwrap();
    assert!(old.state.is_empty());
}

#[test]
fn a_reset_keeps_the_pins_and_the_tour_state() {
    let mut old = state_fixture();
    old.theme = "ocean".into();
    old.ui_flags.insert("clipWatcher".into(), true);
    let fresh = settings_after_reset(&old);
    assert_eq!(fresh.theme, default_theme(), "the settings are reset");
    assert!(!fresh.ui_flags.contains_key("clipWatcher"));
    assert_eq!(fresh.state, old.state, "the app state is not touched");
    assert_eq!(fresh.state_flag("tourSeen"), Some(true));
    assert!(fresh.state_text("pinnedSearches").unwrap().contains("keep"));
}

#[test]
fn the_expert_reset_leaves_the_state_alone() {
    let mut s = state_fixture();
    s.ui_flags.insert("promptHotkeys".into(), false);
    s.ui_flags.insert("demoMode".into(), true);
    s.ui_texts.insert("copyFont".into(), "mono".into());
    reset_expert_settings(&mut s);
    assert_eq!(s.state, state_fixture().state);
    assert_eq!(s.ui_flags.len(), 1, "only the demo marker is left among the flags");
    assert!(!s.ui_texts.contains_key("copyFont"));
}

#[test]
fn the_state_setter_checks_key_and_kind() {
    assert!(state_value_accepted("tourSeen", &Value::Bool(true)).is_ok());
    assert!(state_value_accepted("tourSeen", &Value::String("x".into())).is_err());
    assert!(state_value_accepted("recentSearches", &Value::String("[]".into())).is_ok());
    assert!(state_value_accepted("recentSearches", &Value::Bool(true)).is_err());
    assert!(state_value_accepted("copyFont", &Value::String("mono".into())).is_err(), "a setting is no state");
    assert!(state_value_accepted("anything", &Value::Null).is_err());
    let big = Value::String("x".repeat(MAX_STATE_TEXT_BYTES + 1));
    assert!(state_value_accepted("pinnedSearches", &big).is_err());
}

#[test]
fn the_generic_setters_refuse_state_rows() {
    for k in STATE_TEXT_KEYS {
        assert!(is_generic_text_write_denied(k), "{k} has its own setter");
    }
    for k in STATE_FLAG_KEYS {
        assert!(is_import_denied_flag(k), "{k} is never imported or set by hand");
    }
}

#[test]
fn the_pick_history_text_is_read_from_the_state() {
    let _serial = PICK_HISTORY_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut s = Settings::default();
    s.state.insert("pickHistory".into(), Value::String("#020000,#010000".into()));
    load_pick_history(&s);
    assert_eq!(pick_history_hex(), vec!["#020000", "#010000"]);
    // A text left among the settings is no longer read.
    let mut s = Settings::default();
    s.ui_texts.insert("pickHistory".into(), "#030000".into());
    load_pick_history(&s);
    assert!(pick_history_hex().is_empty());
}
