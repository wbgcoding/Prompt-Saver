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
fn a_refused_expert_reset_keeps_the_settings() {
    let mut settings = Settings::default();
    settings.migrate();
    settings.ui_flags.insert("tooltips".into(), false);
    let mut store = Store { prompts: Vec::new(), trash: Vec::new(), settings, prompts_locked: false, search_index: Default::default(), written: Default::default() };
    assert_eq!(reset_expert_core(&mut store, |_| false), Err("save-failed".to_string()));
    assert_eq!(store.settings.ui_flags.get("tooltips"), Some(&false), "memory keeps what the file still holds");
    assert!(reset_expert_core(&mut store, |_| true).is_ok());
    assert!(!store.settings.ui_flags.contains_key("tooltips"));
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

// Every settings field has a decision: a new one does not compile here until it is put in
// the kept list (user data, bookkeeping) or the reset list (preference), and in the kept
// case copied in settings_after_reset.
#[test]
fn reset_settings_keeps_every_data_field() {
    let mut old = Settings::default();
    old.migrate();
    old.state.insert("k".into(), "v".into());
    old.usage.insert("p".into(), 3);
    old.last_used.insert("p".into(), 4);
    old.rotate_pos.insert("p".into(), 1);
    old.rotate_bag.insert("p".into(), vec![2]);
    old.dup_ignored = vec![vec!["a".into(), "b".into()]];
    old.custom_themes =
        vec![CustomTheme { id: "c1".into(), name: "Mine".into(), base: "dark".into(), vars: Default::default() }];
    old.theme = "c1".into();
    old.examples_seeded = true;
    old.example_prompt_ids = vec!["e".into()];
    old.example_prompt_seeds.insert("e".into(), 7);
    old.untrusted_paths.insert("C:/foreign.pdf".into());
    old.data_version += 1;
    old.skipped_versions = vec!["9.9.9".into()];
    old.last_seen_version = "9.9.8".into();
    old.sync_agreed.insert("p".into(), (1, 2));
    old.sync_trash_marks.insert("p".into(), 3);
    old.sync_tomb_seen.insert("p".into(), ("f".into(), 4));
    old.sync_off_deletes = vec!["q".into()];
    old.sync_restore_owed = true;
    old.sync_unmarks.insert("p".into(), ("f".into(), 5));
    old.sync_secret_files = vec!["s".into()];
    old.sync_folder.id = "folder".into();

    let fresh = settings_after_reset(&old);

    let Settings {
        theme: _, floating: _, float_scale: _, float_size: _, float_folders: _, video_prefs: _,
        window: _, manager_window: _, minimize_to_tray: _, retention_defaults_v2: _,
        history_sort_seeded: _, autostart: _, start_minimized: _, always_on_top: _, hotkey: _,
        voice_hotkey: _, rec_stop_hotkey: _, rec_pause_hotkey: _, auto_update: _, update_consent: _,
        show_header: _, show_composer: _, language: _, tile_font: _, tile_size: _, active_view: _,
        views: _, tile_folders: _, sync_file_cells: _, sync_float_members: _, ui_flags: _,
        ui_values: _, ui_texts: _,
        state, usage, last_used, rotate_pos, rotate_bag, dup_ignored, custom_themes,
        examples_seeded, example_prompt_ids, example_prompt_seeds, untrusted_paths, data_version,
        skipped_versions, last_seen_version, sync_agreed, sync_trash_marks, sync_tomb_seen,
        sync_restore_owed, sync_off_deletes, sync_unmarks, sync_secret_files, sync_folder,
    } = &fresh;
    assert!(*state == old.state, "state");
    assert!(*usage == old.usage, "usage");
    assert!(*last_used == old.last_used, "last_used");
    assert!(*rotate_pos == old.rotate_pos, "rotate_pos");
    assert!(*rotate_bag == old.rotate_bag, "rotate_bag");
    assert!(*dup_ignored == old.dup_ignored, "dup_ignored");
    assert!(*examples_seeded == old.examples_seeded, "examples_seeded");
    assert!(*example_prompt_ids == old.example_prompt_ids, "example_prompt_ids");
    assert!(*example_prompt_seeds == old.example_prompt_seeds, "example_prompt_seeds");
    assert!(*untrusted_paths == old.untrusted_paths, "untrusted_paths");
    assert!(*data_version == old.data_version, "data_version");
    assert!(*skipped_versions == old.skipped_versions, "skipped_versions");
    assert!(*last_seen_version == old.last_seen_version, "last_seen_version");
    assert!(*sync_agreed == old.sync_agreed, "sync_agreed");
    assert!(*sync_trash_marks == old.sync_trash_marks, "sync_trash_marks");
    assert!(*sync_tomb_seen == old.sync_tomb_seen, "sync_tomb_seen");
    assert!(*sync_restore_owed == old.sync_restore_owed, "sync_restore_owed");
    assert!(*sync_off_deletes == old.sync_off_deletes, "sync_off_deletes");
    assert!(*sync_unmarks == old.sync_unmarks, "sync_unmarks");
    assert!(*sync_secret_files == old.sync_secret_files, "sync_secret_files");
    assert!(sync_folder.id == old.sync_folder.id, "sync_folder");
    assert_eq!(custom_themes.len(), 1);
    assert_ne!(fresh.theme, "c1", "the chosen theme resets");
}

#[test]
fn both_resets_keep_the_data_entries_and_the_limits_that_keep_more() {
    let keeping: [(&str, f64); 14] = [
        ("historyDays", 0.0), ("recordingRetentionDays", 0.0), ("trashRetentionDays", 0.0),
        ("editStateKeepDays", 0.0), ("recDiscardKeepH", 0.0), ("historyMax", 5000.0),
        ("historyPerPrompt", 80.0), ("backupKeep", 50.0), ("backupDaily", 20.0),
        ("backupWeekly", 40.0), ("backupMonthly", 36.0), ("backupYearly", 10.0),
        ("clipInboxMax", 150.0), ("pickHistoryN", 20.0),
    ];
    let texts = [
        "varCounter", "archiveTag", crate::whisper_custom::SETTING, "syncDir", "backupDir",
        crate::whisper_move::DIR_KEY, BACKUP_PW_KEY, "takeoverDecision:x",
    ];
    let mut old = Settings::default();
    old.migrate();
    for (k, v) in keeping {
        assert!(v <= 0.0 || v > ui_default(k), "{k}: the old value must keep more than the default");
        old.ui_values.insert(k.into(), v);
    }
    for k in texts {
        old.ui_texts.insert(k.into(), format!("old {k}"));
    }
    old.ui_texts.insert("librarySort".into(), "name".into());
    old.ui_values.insert("trayRecentN".into(), ui_default("trayRecentN") + 1.0);
    old.ui_flags.insert("backupGfs".into(), true);
    old.ui_flags.insert("cleanupFiles".into(), false);

    let full = settings_after_reset(&old);
    let mut expert = old.clone();
    reset_expert_settings(&mut expert);
    for s in [&full, &expert] {
        for (k, v) in keeping {
            assert_eq!(ui_value(s, k), v, "{k}");
        }
        for k in texts {
            assert_eq!(s.ui_texts.get(k), Some(&format!("old {k}")), "{k}");
        }
        assert_eq!(s.ui_texts.get("librarySort"), None);
        assert_eq!(ui_value(s, "trayRecentN"), ui_default("trayRecentN"));
        assert_eq!(s.ui_flags.get("backupGfs"), Some(&true));
        assert_eq!(s.ui_flags.get("cleanupFiles"), Some(&false));
    }

    for (k, v) in [("editStateKeepDays", 90.0), ("recDiscardKeepH", 168.0)] {
        old.ui_values.insert(k.into(), v);
        assert_eq!(ui_value(&settings_after_reset(&old), k), v, "{k}");
    }
    for (k, v) in [("editStateKeepDays", 7.0), ("backupKeep", 3.0), ("historyMax", 0.0)] {
        old.ui_values.insert(k.into(), v);
        assert_eq!(ui_value(&settings_after_reset(&old), k), ui_default(k), "{k}");
    }
    old.ui_flags.insert("backupGfs".into(), false);
    old.ui_flags.insert("cleanupFiles".into(), true);
    let fresh = settings_after_reset(&old);
    assert_eq!(fresh.ui_flags.get("backupGfs"), None);
    assert_eq!(fresh.ui_flags.get("cleanupFiles"), None);
}

// A new numeric setting or a new text key the windows write fails here until it is listed:
// a limit or data entry in settings_cmds.rs (and in the test above), a preference below.
#[test]
fn every_value_and_text_key_has_a_reset_decision() {
    const KEPT_VALUES: [&str; 14] = [
        "historyDays", "recordingRetentionDays", "trashRetentionDays", "editStateKeepDays",
        "recDiscardKeepH", "historyMax", "historyPerPrompt", "backupKeep", "backupDaily",
        "backupWeekly", "backupMonthly", "backupYearly", "clipInboxMax", "pickHistoryN",
    ];
    const PLAIN_VALUES: [&str; 41] = [
        "videoVolume", "floatOpacity", "pillFontSize", "uiScale", "nameMaxLen", "maxViews",
        "gridMax", "copySoundVolume", "libraryCols", "libPreviewLines", "libraryWidth",
        "searchListMax", "tileRadius", "tileBorderWidth", "hoverLift", "hoverDim", "snipDelayMs",
        "snipSaveQuality", "recCountdownS", "recFps", "recBitrateKbps", "cameraFramerate",
        "recMaxMin", "recMaxMb", "voiceAutoStopSec", "voiceMaxMin", "whisperKeepMin", "frostedBlur",
        "statsTopN", "similarThreshold", "importFolderDepth", "importFolderMax", "autoPasteDelayMs",
        "clipMinChars", "secretTimeoutMin", "inkHaloStrength", "trayRecentN", "trayFavN",
        "notesTipLen", "loupeZoom", "backupIntervalH",
    ];
    for (k, _) in crate::ui_ranges::UI_VALUE_DEFAULTS {
        assert!(KEPT_VALUES.contains(k) != PLAIN_VALUES.contains(k), "{k}: keep it on reset or not?");
    }

    const KEPT_TEXTS: [&str; 2] = ["varCounter", "archiveTag"];
    const PLAIN_TEXTS: [&str; 30] = [
        "librarySort", "cameraDeviceName", "cameraDevice", "cameraDeviceList", "videoExportScale",
        "videoExportQuality", "videoExportFormat", "veOvLastTextColor", "veOvLastSpotlightShape",
        "veOvLastPixelateShape", "veOvLastKeysColor", "veOvLastKeysActiveColor",
        "veOvLastFrameColor", "statsPeriod", "snipToolSizes", "snipLastTool", "recCanvasMode",
        "palette", "journalSort", "expertCollapsed", "cameraMicName", "cameraMic", "whisperModel",
        "voiceMic", "voiceLang", "voiceEngine", "snipTextBack", "recQuality", "recMicDevice",
        "ocrLang",
    ];
    let ui = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../ui");
    let mut seen = 0;
    for file in std::fs::read_dir(ui).unwrap().flatten() {
        if file.path().extension().is_none_or(|e| e != "js") {
            continue;
        }
        let src = std::fs::read_to_string(file.path()).unwrap();
        for call in ["set_ui_text\", { key: \"", "persistUiText(\""] {
            for part in src.split(call).skip(1) {
                let k = part.split('"').next().unwrap();
                seen += 1;
                assert!(KEPT_TEXTS.contains(&k) || PLAIN_TEXTS.contains(&k), "{k}: keep it on reset or not?");
            }
        }
    }
    assert!(seen > 20, "the scan must find the writes, found {seen}");
}

const STORE_SIDE_FILES: [&str; 17] = [
    "data.db.locked.bak",
    "data.db.locked.1700000000.bak",
    "data.db.restoring",
    "data.db.restoring-p1760000000000000000_3",
    "data.db.restoring-p1760000000000000000_3-wal",
    "data.db.restoring-p1760000000000000000_3-shm",
    "data.db.adopting",
    "data.db.tmp",
    "data.db.copying",
    "prompts.json.copying",
    "settings.json.copying",
    "prompts.json.tmp",
    "settings.json.tmp-p123_4",
    "prompts.json.pre-restore-1760000000000",
    "settings.json.pre-restore-1760000000000",
    "prompts.json.unreadable-1760000000000",
    "settings.json.unreadable-1760000000000",
];

// Look-alikes of the names above and everything a wipe leaves in place.
const NOT_SIDE_FILES: [&str; 10] = [
    "backup.psb",
    "data.db",
    "data.db-wal",
    "data.db.locked.before-my-edit.bak",
    "data.db.restoring-notes.txt",
    "datadir.lock.json",
    "my.copying",
    "notes.txt",
    "prompts.json.pre-restore-mine",
    "scrub.pending",
];

#[test]
fn a_data_wipe_leaves_no_copy_of_the_store_and_no_foreign_file_goes() {
    let dir = scratch_dir("wipe", "side-files");
    for name in STORE_SIDE_FILES.iter().chain(&NOT_SIDE_FILES) {
        touch(&dir.join(name));
    }
    // Leftover fallback files of the app's carry prompts and counters; a foreign one stays.
    fs::write(dir.join("prompts.json"), format!("{ENC_PREFIX}x")).unwrap();
    fs::write(dir.join("settings.json"), r#"{"editor.fontSize": 14}"#).unwrap();
    assert!(remove_store_copies(&dir, true));
    let mut left: Vec<String> = fs::read_dir(&dir).unwrap().flatten().map(|e| e.file_name().to_string_lossy().to_string()).collect();
    left.sort();
    let mut kept: Vec<&str> = NOT_SIDE_FILES.iter().copied().chain(["settings.json"]).collect();
    kept.sort();
    assert_eq!(left, kept);

    // The app's own settings file only goes once the current settings are saved.
    fs::write(dir.join("settings.json"), format!("{ENC_PREFIX}x")).unwrap();
    assert!(remove_store_copies(&dir, false));
    assert!(dir.join("settings.json").exists());
    assert!(remove_store_copies(&dir, true));
    assert!(!dir.join("settings.json").exists());
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn the_old_data_folder_clean_up_knows_every_side_file() {
    for name in STORE_SIDE_FILES.iter().chain(&["scrub.pending"]) {
        assert!(crate::snip::is_app_data_file(name, false), "{name}");
    }
    for name in ["my.copying", "data.db.locked.before-my-edit.bak", "data.db.restoring-notes.txt", "prompts.json.pre-restore-mine"] {
        assert!(!crate::snip::is_app_data_file(name, false), "{name}");
    }
}

#[test]
fn a_data_wipe_drops_the_usage_counters() {
    let mut settings = Settings::default();
    settings.usage.insert("p1".to_string(), 3);
    settings.last_used.insert("p1".to_string(), 1_700_000_000);
    clear_prompt_placements(&mut settings);
    assert!(settings.usage.is_empty() && settings.last_used.is_empty());
}

#[test]
fn delete_all_data_removes_the_store_copies() {
    let data = include_str!("../data_cmds.rs").replace("\r\n", "\n");
    let at = data.find("pub(crate) async fn delete_all_data").unwrap();
    let body = &data[at..];
    let body = &body[..body.find("\n}\n").unwrap()];
    assert!(body.contains("remove_store_copies(&data_dir(&app), settings_saved)"));
}
