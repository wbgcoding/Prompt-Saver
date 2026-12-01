use super::*;
use super::storage_common::*;
use super::prompts_voice_common::PICK_HISTORY_LOCK;

// A backfill pass is mid-recognition when the switch goes off and the clear runs:
// the text it returns afterwards must not land anywhere.
#[test]
fn a_pass_started_before_the_ocr_clear_never_writes_its_text() {
    let _epoch = OCR_EPOCH_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut store = secret_test_store(vec![image_text_prompt("a", "")]);
    store.settings.ui_flags.insert("ocrIndex".into(), true);
    let pic = store.prompts[0].image.clone();
    // sanity: an uninterrupted pass writes
    let started = ocr_epoch();
    assert!(apply_ocr_backfill_text(&mut store, "a", &pic, "first".into(), started));
    assert_eq!(store.prompts[0].image_text, "first");
    // a picture swapped while the pass ran blocks the write
    store.prompts[0].image_text.clear();
    assert!(!apply_ocr_backfill_text(&mut store, "a", "other-picture.png", "wrong".into(), started));
    assert!(store.prompts[0].image_text.is_empty());
    store.prompts[0].image_text = "first".into();
    // second pass: the recognizer "flips the flag off and clears" before returning
    let started = ocr_epoch();
    let recognize = |store: &mut Store| {
        store.settings.ui_flags.insert("ocrIndex".into(), false);
        assert!(clear_ocr_index_text(store));
        "late text".to_string()
    };
    let text = recognize(&mut store);
    assert!(!apply_ocr_backfill_text(&mut store, "a", &pic, text, started));
    assert!(store.prompts.iter().chain(store.trash.iter()).all(|p| p.image_text.is_empty()));
    // switched back on, but the stale pass (old epoch) still must not write
    store.settings.ui_flags.insert("ocrIndex".into(), true);
    assert!(!apply_ocr_backfill_text(&mut store, "a", &pic, "stale".into(), started));
    assert!(store.prompts[0].image_text.is_empty());
}

#[test]
fn a_failed_write_stops_the_ocr_backfill_and_takes_its_text_back_out() {
    let _epoch = OCR_EPOCH_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut store = secret_test_store(vec![image_text_prompt("a", "")]);
    store.settings.ui_flags.insert("ocrIndex".into(), true);
    let pic = store.prompts[0].image.clone();
    let started = ocr_epoch();
    let r = apply_ocr_backfill_and_save(&mut store, "a", &pic, "text".into(), started, |_| false);
    assert_eq!(r, Err("save-failed".to_string()));
    assert!(store.prompts[0].image_text.is_empty(), "memory matches the disk");
    let r = apply_ocr_backfill_and_save(&mut store, "a", &pic, "text".into(), started, |_| true);
    assert_eq!(r, Ok(()));
    assert_eq!(store.prompts[0].image_text, "text");
    // a stale pass writes nothing and asks for no save
    let r = apply_ocr_backfill_and_save(&mut store, "a", "other.png", "x".into(), started, |_| panic!("no write for a skipped text"));
    assert_eq!(r, Ok(()));
}

#[test]
fn a_refused_hotkey_is_cleared_only_when_both_writes_land() {
    let mut p = test_prompt("p1");
    p.hotkey = "Ctrl+Alt+1".into();
    let mut store = secret_test_store(vec![p]);
    store.settings.hotkey = "Ctrl+Alt+A".into();
    store.settings.voice_hotkey = "Ctrl+Alt+V".into();
    let refused = |app: bool, voice: bool| RefusedHotkeys {
        app: Some("Ctrl+Alt+A".into()),
        app_refused: app,
        voice: Some("Ctrl+Alt+V".into()),
        voice_refused: voice,
        prompts: vec![("p1".to_string(), "Ctrl+Alt+1".to_string())],
    };

    let ok = clear_refused_hotkeys(&mut store, &refused(true, true), &mut |_| true, &mut |_| true);
    assert!(ok);
    assert!(store.settings.hotkey.is_empty() && store.settings.voice_hotkey.is_empty() && store.prompts[0].hotkey.is_empty());

    store.settings.hotkey = "Ctrl+Alt+A".into();
    store.settings.voice_hotkey = "Ctrl+Alt+V".into();
    store.prompts[0].hotkey = "Ctrl+Alt+1".into();
    let ok = clear_refused_hotkeys(&mut store, &refused(true, true), &mut |_| true, &mut |_| false);
    assert!(!ok);
    assert_eq!(store.settings.hotkey, "Ctrl+Alt+A", "a failed settings write keeps the key");
    assert_eq!(store.settings.voice_hotkey, "Ctrl+Alt+V");
    assert_eq!(store.prompts[0].hotkey, "Ctrl+Alt+1");

    let mut settings_calls = 0;
    let ok = clear_refused_hotkeys(&mut store, &refused(false, false), &mut |_| false, &mut |_| {
        settings_calls += 1;
        true
    });
    assert!(!ok);
    assert_eq!(store.prompts[0].hotkey, "Ctrl+Alt+1", "a failed prompt write keeps the key");
    assert_eq!(settings_calls, 0, "settings are not written after a failed prompt write");

    // A key the user typed after the refused one was read is not cleared.
    store.settings.hotkey = "Ctrl+Alt+B".into();
    store.settings.voice_hotkey = "Ctrl+Alt+W".into();
    store.prompts[0].hotkey = "Ctrl+Alt+2".into();
    let ok = clear_refused_hotkeys(&mut store, &refused(true, true), &mut |_| panic!("nothing to write"), &mut |_| panic!("nothing to write"));
    assert!(ok);
    assert_eq!(store.settings.hotkey, "Ctrl+Alt+B");
    assert_eq!(store.settings.voice_hotkey, "Ctrl+Alt+W");
    assert_eq!(store.prompts[0].hotkey, "Ctrl+Alt+2");
}

#[test]
fn reset_settings_leaves_a_usable_state() {
    // reset_settings replaces the settings with Settings::default() + migrate().
    // If that produced no view, the first grid mutation would index views[0] and
    // panic (the same trap import_all guards against), leaving a dead app.
    let mut s = Settings::default();
    s.migrate();
    assert!(!s.views.is_empty(), "reset must leave at least one view");
    assert!(
        s.views.iter().any(|v| v.id == s.active_view),
        "active_view must point at an existing view"
    );
    assert_eq!(s.views[0].cols, default_cols());
    assert_eq!(s.views[0].rows, default_rows());
    assert_eq!(s.theme, default_theme(), "theme back to default");
    assert!(s.ui_flags.is_empty() && s.ui_values.is_empty(), "expert tweaks cleared");
}

#[test]
fn a_failed_settings_write_keeps_the_old_settings_and_the_corrupt_row_lock_on_reset() {
    let _serial = SETTINGS_LOCK_TEST.lock().unwrap_or_else(|e| e.into_inner());
    let _pick = PICK_HISTORY_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut settings = Settings::default();
    settings.migrate();
    settings.ui_texts.insert("marker".into(), "OLD".into());
    let mut store = Store { prompts: vec![test_prompt("keep")], trash: Vec::new(), settings, prompts_locked: false, search_index: Default::default(), written: Default::default() };
    SETTINGS_LOCKED.store(true, Ordering::Relaxed);

    let r = reset_settings_core(&mut store, |_| false);

    assert_eq!(r.map(|_| ()), Err("save-failed".to_string()));
    assert_eq!(store.settings.ui_texts.get("marker").map(String::as_str), Some("OLD"), "memory keeps the old settings");
    assert!(SETTINGS_LOCKED.load(Ordering::Relaxed), "the corrupt-row lock stays");
    assert_eq!(store.prompts.len(), 1, "the prompts are untouched");

    let ok = reset_settings_core(&mut store, |_| true);
    assert!(ok.is_ok());
    assert!(!store.settings.ui_texts.contains_key("marker"), "a written reset takes effect");
    assert!(!SETTINGS_LOCKED.load(Ordering::Relaxed), "a written reset releases the lock");
}

#[test]
fn a_failed_trash_restore_keeps_the_receiver_secrets_in_the_live_settings() {
    let mut settings = Settings::default();
    settings.migrate();
    let mut store = Store { prompts: Vec::new(), trash: Vec::new(), settings, prompts_locked: false, search_index: Default::default(), written: Default::default() };
    let mut p = test_prompt("trashed");
    p.id = "t1".into();
    p.trashed_at = 5;
    store.trash.push(p);
    store.settings.ui_texts.insert(BACKUP_PW_KEY.into(), "hash".into());
    store.settings.ui_texts.insert(SECRET_SALT_KEY.into(), "sealed".into());
    let r = restore_trashed_core(&mut store, "t1", |_| false);
    assert_eq!(r, Err("save-failed".to_string()));
    assert_eq!(store.settings.ui_texts.get(BACKUP_PW_KEY).map(String::as_str), Some("hash"));
    assert_eq!(store.settings.ui_texts.get(SECRET_SALT_KEY).map(String::as_str), Some("sealed"));
    assert_eq!(store.trash.len(), 1);
    assert_eq!(store.trash[0].trashed_at, 5);
    assert!(store.prompts.is_empty());
}

#[test]
fn reset_expert_keeps_the_keys_and_drops_the_preferences() {
    let mut s = Settings::default();
    s.ui_texts.insert(SECRET_SALT_KEY.to_string(), "salt".into());
    s.ui_texts.insert(SECRET_VERIFY_KEY.to_string(), "verify".into());
    s.ui_texts.insert(BACKUP_PW_KEY.to_string(), "sealed".into());
    s.ui_texts.insert("copyFont".to_string(), "mono".into());
    s.ui_flags.insert("clipWatcher".to_string(), true);
    s.ui_flags.insert("promptHotkeys".to_string(), false);
    s.state.insert("tourSeen".to_string(), serde_json::Value::Bool(true));
    s.state.insert("storagePanelOpen".to_string(), serde_json::Value::Bool(true));
    s.ui_flags.insert("demoMode".to_string(), true);
    s.ui_values.insert("trayRecentN".to_string(), 9.0);
    reset_expert_settings(&mut s);
    assert_eq!(s.ui_flags.get("demoMode"), Some(&true), "a running demo session keeps its marker in the same write");
    assert_eq!(s.state_flag("tourSeen"), Some(true), "the tour stays seen");
    assert_eq!(s.state_flag("storagePanelOpen"), Some(true), "an open panel stays open");
    assert!(!s.ui_flags.contains_key("clipWatcher") && !s.ui_flags.contains_key("promptHotkeys"));
    assert_eq!(s.ui_flags.len(), 1, "only the demo marker is left among the flags");
    s.ui_flags.clear();
    for (k, v) in [(SECRET_SALT_KEY, "salt"), (SECRET_VERIFY_KEY, "verify"), (BACKUP_PW_KEY, "sealed")] {
        assert_eq!(s.ui_texts.get(k).map(String::as_str), Some(v), "{k} must survive");
    }
    assert!(!s.ui_texts.contains_key("copyFont"));
    assert!(s.ui_flags.is_empty() && s.ui_values.is_empty());
}

// Only the demo start arguments change the demo marker: a plain flag write would
// leave a demo store saved without it (or a real store marked as demo).
#[test]
fn set_ui_flag_refuses_the_demo_marker() {
    let src = include_str!("../settings_cmds.rs").replace("\r\n", "\n");
    let at = src.find("pub(crate) fn set_ui_flag(").expect("set_ui_flag exists");
    let rest = &src[at..];
    let body = &rest[..rest.find("\n}\n").unwrap_or(rest.len())];
    let guard = body.find("\"demo-mode-flag\"").expect("set_ui_flag refuses the demo marker");
    let write = body.find("ui_flags.insert(").expect("set_ui_flag writes the flag");
    assert!(guard < write, "the refusal comes before the write");
}

#[test]
fn reset_expert_keeps_the_retention_windows_that_keep_longer() {
    let mut s = Settings::default();
    s.ui_values.insert("historyDays".to_string(), 0.0);
    s.ui_values.insert("recordingRetentionDays".to_string(), 365.0);
    s.ui_values.insert("trashRetentionDays".to_string(), 7.0);
    s.ui_values.insert("trayRecentN".to_string(), 9.0);
    reset_expert_settings(&mut s);
    assert_eq!(s.ui_values.get("historyDays"), Some(&0.0), "forever stays forever");
    assert_eq!(s.ui_values.get("recordingRetentionDays"), Some(&365.0));
    assert!(!s.ui_values.contains_key("trashRetentionDays"), "a shorter window falls back to the default");
    assert!(!s.ui_values.contains_key("trayRecentN"));
}

#[test]
fn reset_settings_keeps_the_backup_password() {
    // Mirrors what reset_settings does with the store's settings. The sealed
    // backup password must survive: without it every password-protected
    // backup on disk would be undecryptable.
    let mut old = Settings { theme: "ocean".into(), ..Default::default() };
    old.ui_texts.insert(BACKUP_PW_KEY.to_string(), "sealed-blob".into());
    old.ui_texts.insert("screenshotDir".to_string(), "C:/shots".into());

    let backup_pw = old.ui_texts.remove(BACKUP_PW_KEY);
    let mut fresh = Settings::default();
    fresh.migrate();
    if let Some(pw) = backup_pw {
        fresh.ui_texts.insert(BACKUP_PW_KEY.to_string(), pw);
    }

    assert_eq!(fresh.ui_texts.get(BACKUP_PW_KEY).map(String::as_str), Some("sealed-blob"));
    assert!(!fresh.ui_texts.contains_key("screenshotDir"), "other texts are reset");
    assert_eq!(fresh.theme, default_theme());
}

#[test]
fn delete_all_data_clears_data_tables_only() {
    // The data-only wipe must empty every derived table but touch no settings.
    let conn = Connection::open_in_memory().unwrap();
    conn.execute_batch(
        "CREATE TABLE prompts(id TEXT PRIMARY KEY, ord INTEGER NOT NULL, data TEXT NOT NULL);
             CREATE TABLE trash(id TEXT PRIMARY KEY, ord INTEGER NOT NULL, data TEXT NOT NULL);
             CREATE TABLE meta(key TEXT PRIMARY KEY, value TEXT NOT NULL);
             CREATE TABLE copy_log(ts INTEGER NOT NULL, id TEXT NOT NULL);
             CREATE TABLE usage_daily(day INTEGER NOT NULL, id TEXT NOT NULL, n INTEGER NOT NULL, PRIMARY KEY(day, id));
             CREATE TABLE prompt_versions(id INTEGER PRIMARY KEY AUTOINCREMENT, prompt_id TEXT NOT NULL, ts INTEGER NOT NULL, name TEXT NOT NULL, text TEXT NOT NULL, variants TEXT NOT NULL DEFAULT '');
             CREATE TABLE clip_inbox(id INTEGER PRIMARY KEY AUTOINCREMENT, ts INTEGER NOT NULL, text TEXT NOT NULL);
             CREATE TABLE edit_state(id TEXT PRIMARY KEY, kind TEXT NOT NULL, target TEXT NOT NULL, size INTEGER NOT NULL, mtime INTEGER NOT NULL, ops TEXT NOT NULL, updated_at INTEGER NOT NULL);
             CREATE TABLE editor_drafts(id TEXT PRIMARY KEY, prompt_id TEXT NOT NULL, name TEXT NOT NULL, text TEXT NOT NULL, variants TEXT NOT NULL DEFAULT '', updated_at INTEGER NOT NULL);
             INSERT INTO editor_drafts VALUES('current', 'a', 'n', 'draft text', '', 1);
             INSERT INTO prompts VALUES('a', 0, '{}');
             INSERT INTO trash VALUES('b', 0, '{}');
             INSERT INTO meta VALUES('settings', '{\"theme\":\"ocean\"}');
             INSERT INTO copy_log VALUES(1, 'a');
             INSERT INTO usage_daily VALUES(1, 'a', 2);
             INSERT INTO prompt_versions(prompt_id, ts, name, text) VALUES('a', 1, 'n', 't');
             INSERT INTO clip_inbox(ts, text) VALUES(1, 'clip');
             INSERT INTO edit_state VALUES('snip:c', 'snip', 'c', 1, 1, '{}', 1);",
    )
    .unwrap();
    // A prompts row no save of this process knows about (sealed under another account).
    conn.execute("INSERT INTO prompts VALUES('foreign', 1, 'sealed')", []).unwrap();
    // Exactly the wipe delete_all_data runs.
    assert!(wipe_data_tables(&conn).is_empty());
    let count = |t: &str| -> i64 {
        conn.query_row(&format!("SELECT COUNT(*) FROM {t}"), [], |r| r.get(0)).unwrap()
    };
    assert_eq!(count("prompts"), 0);
    assert_eq!(count("trash"), 0, "a data wipe must not leave trashed prompts behind");
    assert_eq!(count("copy_log"), 0);
    assert_eq!(count("usage_daily"), 0, "the per-day counts go with the wipe");
    assert_eq!(count("prompt_versions"), 0);
    assert_eq!(count("clip_inbox"), 0);
    assert_eq!(count("edit_state"), 0);
    assert_eq!(count("editor_drafts"), 0, "a stale editor draft must not outlive the wipe");
    assert_eq!(count("meta"), 1, "settings must survive a data-only wipe");
}
