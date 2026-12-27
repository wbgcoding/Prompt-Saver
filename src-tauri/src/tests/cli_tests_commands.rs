use super::*;

// ---- parsing ----

#[test]
fn every_top_level_command_parses_with_its_minimum_arguments() {
    assert!(matches!(parse(&args(&["version"])), Ok(Parsed::Run(Cmd::Version))));
    assert!(matches!(parse(&args(&["list"])), Ok(Parsed::Run(Cmd::List { .. }))));
    assert!(matches!(parse(&args(&["get", "p1"])), Ok(Parsed::Run(Cmd::Get { .. }))));
    assert!(matches!(parse(&args(&["copy", "p1"])), Ok(Parsed::Run(Cmd::Copy { .. }))));
    assert!(matches!(parse(&args(&["add", "--name", "n", "--text", "t"])), Ok(Parsed::Run(Cmd::Add { .. }))));
    assert!(matches!(parse(&args(&["edit", "p1", "--name", "n"])), Ok(Parsed::Run(Cmd::Edit { .. }))));
    assert!(matches!(parse(&args(&["delete", "p1"])), Ok(Parsed::Run(Cmd::Delete { .. }))));
    assert!(matches!(parse(&args(&["restore", "p1"])), Ok(Parsed::Run(Cmd::Restore { .. }))));
    assert!(matches!(parse(&args(&["tag", "list"])), Ok(Parsed::Run(Cmd::TagList { .. }))));
    assert!(matches!(parse(&args(&["tag", "add", "p1", "x"])), Ok(Parsed::Run(Cmd::TagAdd { .. }))));
    assert!(matches!(parse(&args(&["tag", "remove", "p1", "x"])), Ok(Parsed::Run(Cmd::TagRemove { .. }))));
    assert!(matches!(parse(&args(&["view", "list"])), Ok(Parsed::Run(Cmd::ViewList { .. }))));
    assert!(matches!(parse(&args(&["view", "add", "n"])), Ok(Parsed::Run(Cmd::ViewAdd { .. }))));
    assert!(matches!(parse(&args(&["view", "remove", "v1"])), Ok(Parsed::Run(Cmd::ViewRemove { .. }))));
    assert!(matches!(parse(&args(&["search", "q"])), Ok(Parsed::Run(Cmd::Search { .. }))));
    assert!(matches!(parse(&args(&["export", "out.json"])), Ok(Parsed::Run(Cmd::Export { .. }))));
    assert!(matches!(parse(&args(&["import", "in.json"])), Ok(Parsed::Run(Cmd::Import { .. }))));
    assert!(matches!(parse(&args(&["backup", "create"])), Ok(Parsed::Run(Cmd::BackupCreate { .. }))));
    assert!(matches!(parse(&args(&["backup", "list"])), Ok(Parsed::Run(Cmd::BackupList { .. }))));
    assert!(matches!(parse(&args(&["backup", "restore", "2024-01-01_00-00-00"])), Ok(Parsed::Run(Cmd::BackupRestore { .. }))));
    assert!(matches!(parse(&args(&["settings", "get", "theme"])), Ok(Parsed::Run(Cmd::SettingsGet { .. }))));
    assert!(matches!(parse(&args(&["settings", "set", "theme", "dark"])), Ok(Parsed::Run(Cmd::SettingsSet { .. }))));
}

#[test]
fn missing_required_arguments_are_a_bad_invocation() {
    parse_err(&["get"]);
    parse_err(&["copy"]);
    parse_err(&["add", "--name", "n"]); // no --text
    parse_err(&["add", "--text", "t"]); // no --name
    parse_err(&["delete"]);
    parse_err(&["restore"]);
    parse_err(&["tag"]);
    parse_err(&["tag", "add", "p1"]); // no tag name
    parse_err(&["view"]);
    parse_err(&["view", "add"]); // no name
    parse_err(&["search"]);
    parse_err(&["export"]);
    parse_err(&["import"]);
    parse_err(&["backup"]);
    parse_err(&["backup", "restore"]);
    parse_err(&["settings"]);
    parse_err(&["settings", "get"]);
    parse_err(&["settings", "set", "theme"]); // no value
    parse_err(&["nonsense"]);
    parse_err(&["get", "p1", "--extra"]); // unexpected argument
    parse_err(&["version", "--json"]); // takes no argument at all
    parse_err(&["describe", "x"]);
    parse_err(&["edit", "p1"]); // nothing to change
}

#[test]
fn edit_rejects_favorite_and_no_favorite_together() {
    parse_err(&["edit", "p1", "--favorite", "--no-favorite"]);
}

#[test]
fn ids_with_an_invalid_shape_are_rejected_before_any_lookup() {
    parse_err(&["get", "../escape"]);
    parse_err(&["get", "id with spaces"]);
    parse_err(&["get", ""]);
}

#[test]
fn bare_help_never_needs_the_rest_of_the_arguments() {
    assert!(matches!(parse(&args(&["--help"])), Ok(Parsed::Help(_))));
    assert!(matches!(parse(&args(&["get", "--help"])), Ok(Parsed::Help(_))));
    assert!(matches!(parse(&args(&["tag", "--help"])), Ok(Parsed::Help(_))));
    assert!(matches!(parse(&args(&["tag", "add", "--help"])), Ok(Parsed::Help(_))));
    assert!(matches!(parse(&args(&["backup", "restore", "--help"])), Ok(Parsed::Help(_))));
}

// ---- list / get / copy / search: exit codes and both output forms ----

#[test]
fn list_prints_every_prompt_in_text_and_json() {
    let mut store = fixture_store();
    let dir = std::env::temp_dir();
    let text = run_cmd(&mut store, &dir, &["list"]);
    assert_eq!(text.code, 0);
    assert!(text.stdout.contains("p1") && text.stdout.contains("p2"));
    let json = run_cmd(&mut store, &dir, &["list", "--json"]);
    assert_eq!(json.code, 0);
    let parsed: Vec<serde_json::Value> = serde_json::from_str(json.stdout.trim()).expect("valid JSON array");
    assert_eq!(parsed.len(), 2);
}

#[test]
fn list_favorite_filters_down_to_the_starred_prompt() {
    let mut store = fixture_store();
    let dir = std::env::temp_dir();
    let out = run_cmd(&mut store, &dir, &["list", "--favorite"]);
    assert_eq!(out.code, 0);
    assert!(out.stdout.contains("p1"));
    assert!(!out.stdout.contains("p2"));
}

#[test]
fn get_returns_not_found_for_an_unknown_id() {
    let mut store = fixture_store();
    let dir = std::env::temp_dir();
    let out = run_cmd(&mut store, &dir, &["get", "does-not-exist"]);
    assert_eq!(out.code, 2);
    assert!(out.stdout.is_empty());
    assert!(!out.stderr.is_empty());
}

#[test]
fn get_prints_the_full_prompt_in_text_and_json() {
    let mut store = fixture_store();
    let dir = std::env::temp_dir();
    let text = run_cmd(&mut store, &dir, &["get", "p1"]);
    assert_eq!(text.code, 0);
    assert!(text.stdout.contains("alpha text"));
    let json = run_cmd(&mut store, &dir, &["get", "p1", "--json"]);
    assert_eq!(json.code, 0);
    let v: serde_json::Value = serde_json::from_str(json.stdout.trim()).expect("valid JSON object");
    assert_eq!(v["id"], "p1");
    assert_eq!(v["text"], "alpha text");
}

#[test]
fn copy_reports_not_found_for_an_unknown_id() {
    let mut store = fixture_store();
    let dir = std::env::temp_dir();
    let out = run_cmd(&mut store, &dir, &["copy", "does-not-exist"]);
    assert_eq!(out.code, 2);
}

#[test]
#[ignore = "writes the real clipboard; run on the VM with --ignored"]
fn real_clipboard_copy_never_changes_the_store() {
    let _clip = crate::tests::rotation_settings::CLIPBOARD_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut store = fixture_store();
    let before = store.prompts.len();
    let dir = std::env::temp_dir();
    let out = run_cmd(&mut store, &dir, &["copy", "p1"]);
    assert_eq!(out.code, 0, "stderr: {}", out.stderr);
    assert_eq!(store.prompts.len(), before);
}

#[test]
fn copy_reads_its_text_without_touching_the_clipboard() {
    let mut store = fixture_store();
    assert_eq!(copy_source(&store, "p1").ok().as_deref(), Some("alpha text"));
    assert_eq!(copy_source(&store, "nope").err().map(|o| o.code), Some(2));
    store.prompts[0].secret = true;
    assert_eq!(copy_source(&store, "p1").err().map(|o| o.code), Some(4), "a confidential prompt is never copied");
}

#[test]
fn search_matches_name_text_and_tags_case_insensitively() {
    let mut store = fixture_store();
    let dir = std::env::temp_dir();
    let by_name = run_cmd(&mut store, &dir, &["search", "ALPHA"]);
    assert!(by_name.stdout.contains("p1") && !by_name.stdout.contains("p2"));
    let by_tag = run_cmd(&mut store, &dir, &["search", "", "--tag", "work"]);
    assert!(by_tag.stdout.contains("p1") && !by_tag.stdout.contains("p2"));
    let none = run_cmd(&mut store, &dir, &["search", "no-such-word-anywhere"]);
    assert!(none.stdout.is_empty());
}

#[test]
fn search_never_matches_the_ciphertext_of_a_confidential_prompt() {
    let mut store = fixture_store();
    let dir = std::env::temp_dir();
    store.prompts[0].secret = true;
    store.prompts[0].text = "zzsealedblobzz".to_string();
    let name = store.prompts[0].name.to_lowercase();
    let by_text = run_cmd(&mut store, &dir, &["search", "sealedblob"]);
    assert!(by_text.stdout.is_empty(), "the stored text of a confidential prompt is not searchable");
    let by_name = run_cmd(&mut store, &dir, &["search", &name]);
    assert!(by_name.stdout.contains("p1"), "its name still is");
}

// ---- mutating commands: refused without --yes, applied with it ----

#[test]
fn add_is_refused_without_yes_and_leaves_the_store_untouched() {
    let mut store = fixture_store();
    let dir = std::env::temp_dir();
    let before = store.prompts.len();
    let out = run_cmd(&mut store, &dir, &["add", "--name", "New", "--text", "hi"]);
    assert_eq!(out.code, 4);
    assert_eq!(store.prompts.len(), before);
}

#[test]
fn add_with_yes_appends_a_new_prompt_and_prints_its_id() {
    let mut store = fixture_store();
    let dir = std::env::temp_dir();
    let before = store.prompts.len();
    let out = run_cmd(&mut store, &dir, &["add", "--name", "New", "--text", "hi", "--tags", "a,b", "--yes"]);
    assert_eq!(out.code, 0);
    assert_eq!(store.prompts.len(), before + 1);
    let new_id = out.stdout.trim();
    let added = store.prompts.iter().find(|p| p.id == new_id).expect("new prompt present");
    assert_eq!(added.name, "New");
    assert_eq!(added.tags, vec!["a".to_string(), "b".to_string()]);
    // JSON form reports the same id as an object field, not a bare line.
    let out2 = run_cmd(&mut store, &dir, &["add", "--name", "N2", "--text", "t2", "--yes", "--json"]);
    let v: serde_json::Value = serde_json::from_str(out2.stdout.trim()).unwrap();
    assert!(v["id"].as_str().is_some());
}

#[test]
fn add_rejects_an_over_long_tag_and_changes_nothing() {
    let mut store = fixture_store();
    let dir = std::env::temp_dir();
    let before = store.prompts.len();
    let long_tag = "x".repeat(61);
    let out = run_cmd(&mut store, &dir, &["add", "--name", "New", "--text", "hi", "--tags", &long_tag, "--yes"]);
    assert_eq!(out.code, 4);
    assert_eq!(store.prompts.len(), before);
}

#[test]
fn edit_is_refused_without_yes() {
    let mut store = fixture_store();
    let dir = std::env::temp_dir();
    let out = run_cmd(&mut store, &dir, &["edit", "p1", "--name", "Changed"]);
    assert_eq!(out.code, 4);
    assert_eq!(store.prompts[0].name, "Alpha");
}

#[test]
fn edit_with_yes_changes_only_the_given_fields() {
    let mut store = fixture_store();
    let dir = std::env::temp_dir();
    let out = run_cmd(&mut store, &dir, &["edit", "p1", "--favorite" /* already true */, "--notes", "hello", "--yes"]);
    assert_eq!(out.code, 0);
    let p = store.prompts.iter().find(|p| p.id == "p1").unwrap();
    assert_eq!(p.text, "alpha text"); // untouched
    assert_eq!(p.notes, "hello");
}

#[test]
fn edit_on_an_unknown_id_is_not_found() {
    let mut store = fixture_store();
    let dir = std::env::temp_dir();
    let out = run_cmd(&mut store, &dir, &["edit", "ghost", "--name", "x", "--yes"]);
    assert_eq!(out.code, 2);
}

#[test]
fn delete_moves_a_prompt_to_the_trash_only_with_yes() {
    let mut store = fixture_store();
    let dir = std::env::temp_dir();
    let refused = run_cmd(&mut store, &dir, &["delete", "p1"]);
    assert_eq!(refused.code, 4);
    assert_eq!(store.prompts.len(), 2);
    let ok = run_cmd(&mut store, &dir, &["delete", "p1", "--yes"]);
    assert_eq!(ok.code, 0);
    assert_eq!(store.prompts.len(), 1);
    assert_eq!(store.trash.len(), 1);
    assert_eq!(store.trash[0].id, "p1");
}

#[test]
fn delete_of_an_unknown_id_is_not_found() {
    let mut store = fixture_store();
    let dir = std::env::temp_dir();
    let out = run_cmd(&mut store, &dir, &["delete", "ghost", "--yes"]);
    assert_eq!(out.code, 2);
}

#[test]
fn restore_moves_a_trashed_prompt_back_only_with_yes() {
    let mut store = fixture_store();
    let dir = std::env::temp_dir();
    let _ = run_cmd(&mut store, &dir, &["delete", "p1", "--yes"]);
    let refused = run_cmd(&mut store, &dir, &["restore", "p1"]);
    assert_eq!(refused.code, 4);
    assert_eq!(store.trash.len(), 1);
    let ok = run_cmd(&mut store, &dir, &["restore", "p1", "--yes"]);
    assert_eq!(ok.code, 0);
    assert_eq!(store.trash.len(), 0);
    assert!(store.prompts.iter().any(|p| p.id == "p1"));
    assert!(ok.mutated_settings, "the view placement is a settings change and must be saved");
    let view = store.settings.active_view_mut();
    assert!(view.members.iter().any(|m| m == "p1"), "a restored prompt belongs to the active view again");
    assert!(view.layouts.values().any(|l| l.contains_key("p1")), "and sits on a free cell");
}

#[test]
fn restore_gives_a_fresh_id_when_a_live_prompt_already_holds_it() {
    let mut store = fixture_store();
    let dir = std::env::temp_dir();
    let mut twin = store.prompts.iter().find(|p| p.id == "p1").unwrap().clone();
    twin.trashed_at = 5;
    store.trash.push(twin);
    let live = store.prompts.len();
    let ok = run_cmd(&mut store, &dir, &["restore", "p1", "--yes"]);
    assert_eq!(ok.code, 0);
    assert!(store.trash.is_empty());
    assert_eq!(store.prompts.len(), live + 1);
    let mut ids: Vec<&str> = store.prompts.iter().map(|p| p.id.as_str()).collect();
    ids.sort_unstable();
    ids.dedup();
    assert_eq!(ids.len(), live + 1, "no two prompts may share an id, the write would refuse them");
}

#[test]
fn tag_add_and_remove_round_trip_only_with_yes() {
    let mut store = fixture_store();
    let dir = std::env::temp_dir();
    let refused = run_cmd(&mut store, &dir, &["tag", "add", "p2", "urgent"]);
    assert_eq!(refused.code, 4);
    assert!(store.prompts[1].tags.is_empty());
    let ok = run_cmd(&mut store, &dir, &["tag", "add", "p2", "urgent", "--yes"]);
    assert_eq!(ok.code, 0);
    assert_eq!(store.prompts[1].tags, vec!["urgent".to_string()]);
    let missing = run_cmd(&mut store, &dir, &["tag", "remove", "p2", "no-such-tag", "--yes"]);
    assert_eq!(missing.code, 2);
    let removed = run_cmd(&mut store, &dir, &["tag", "remove", "p2", "urgent", "--yes"]);
    assert_eq!(removed.code, 0);
    assert!(store.prompts[1].tags.is_empty());
}

#[test]
fn tag_list_counts_every_distinct_tag() {
    let mut store = fixture_store();
    let dir = std::env::temp_dir();
    let out = run_cmd(&mut store, &dir, &["tag", "list", "--json"]);
    assert_eq!(out.code, 0);
    let rows: Vec<serde_json::Value> = serde_json::from_str(out.stdout.trim()).unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0]["name"], "work");
    assert_eq!(rows[0]["count"], 1);
}

#[test]
fn view_add_and_remove_round_trip_only_with_yes() {
    let mut store = fixture_store();
    let dir = std::env::temp_dir();
    let refused = run_cmd(&mut store, &dir, &["view", "add", "Second"]);
    assert_eq!(refused.code, 4);
    assert_eq!(store.settings.views.len(), 1);
    let ok = run_cmd(&mut store, &dir, &["view", "add", "Second", "--yes"]);
    assert_eq!(ok.code, 0);
    assert_eq!(store.settings.views.len(), 2);
    let new_id = ok.stdout.trim().to_string();
    let remove_last = run_cmd(&mut store, &dir, &["view", "remove", "v1", "--yes"]);
    assert_eq!(remove_last.code, 0);
    assert_eq!(store.settings.views.len(), 1);
    // The one remaining view can never be removed.
    let refused_last = run_cmd(&mut store, &dir, &["view", "remove", &new_id, "--yes"]);
    assert_eq!(refused_last.code, 4);
    assert_eq!(store.settings.views.len(), 1);
}

#[test]
fn view_remove_dissolves_the_grid_folders_of_that_view() {
    let mut store = fixture_store();
    let dir = std::env::temp_dir();
    let ok = run_cmd(&mut store, &dir, &["view", "add", "Second", "--yes"]);
    let new_id = ok.stdout.trim().to_string();
    store.settings.tile_folders.push(crate::TileFolder {
        id: "f1".to_string(),
        name: "Folder".to_string(),
        color: String::new(),
        view_id: new_id.clone(),
        cell: [0, 0],
        members: vec!["p1".to_string(), "p2".to_string()],
    });
    let out = run_cmd(&mut store, &dir, &["view", "remove", &new_id, "--yes"]);
    assert_eq!(out.code, 0);
    assert!(store.settings.tile_folders.is_empty());
}

#[test]
fn view_remove_of_an_unknown_id_is_not_found() {
    let mut store = fixture_store();
    let dir = std::env::temp_dir();
    let out = run_cmd(&mut store, &dir, &["view", "remove", "ghost", "--yes"]);
    assert_eq!(out.code, 2);
}

// ---- settings ----

#[test]
fn settings_get_reports_not_found_for_an_unknown_key() {
    let mut store = fixture_store();
    let dir = std::env::temp_dir();
    let out = run_cmd(&mut store, &dir, &["settings", "get", "not-a-real-key"]);
    assert_eq!(out.code, 2);
    assert!(out.stderr.contains("never changed from its default"), "a real setting nobody changed gets the same answer: {}", out.stderr);
}

#[test]
fn leftover_receiver_secrets_can_neither_be_read_nor_written_here() {
    let mut store = fixture_store();
    let dir = std::env::temp_dir();
    for key in ["remoteTlsKey", "remoteTlsCert", "remoteTlsCa", "remotePasswordHash"] {
        store.settings.ui_texts.insert(key.to_string(), "sealed".to_string());
        let got = run_cmd(&mut store, &dir, &["settings", "get", key]);
        assert_eq!(got.code, 2, "{key} must not be readable");
        assert!(!got.stdout.contains("sealed"));
        let set = run_cmd(&mut store, &dir, &["settings", "set", key, "planted", "--yes"]);
        assert_ne!(set.code, 0, "{key} must not be writable");
        assert_eq!(store.settings.ui_texts.get(key).map(String::as_str), Some("sealed"));
    }
}

#[test]
fn a_refused_write_leaves_the_live_store_as_it_was() {
    let mut store = fixture_store();
    let dir = std::env::temp_dir();
    let id = store.prompts[0].id.clone();
    let before = (serde_json::to_string(&store.prompts).unwrap(), serde_json::to_string(&store.trash).unwrap(), serde_json::to_string(&store.settings).unwrap());
    for items in [vec!["delete", id.as_str(), "--yes"], vec!["settings", "set", "myFlag", "true", "--yes"]] {
        let parsed = match parse(&args(&items)).unwrap() {
            Parsed::Run(c) => c,
            Parsed::Help(_) => panic!("help"),
        };
        let out = exec_persisted(&mut store, &dir, &parsed, Path::new("."), |_, _| false);
        assert_eq!(out.code, 3, "{items:?}");
        let after = (serde_json::to_string(&store.prompts).unwrap(), serde_json::to_string(&store.trash).unwrap(), serde_json::to_string(&store.settings).unwrap());
        assert_eq!(after, before, "{items:?} must not change the live store");
    }
    let ok = match parse(&args(&["settings", "set", "myFlag", "true", "--yes"])).unwrap() {
        Parsed::Run(c) => c,
        Parsed::Help(_) => panic!("help"),
    };
    assert_eq!(exec_persisted(&mut store, &dir, &ok, Path::new("."), |_, _| true).code, 0);
    assert_eq!(store.settings.ui_flags.get("myFlag"), Some(&true));
}

#[test]
fn settings_set_ocr_index_off_erases_the_picture_text() {
    let _epoch = crate::tests::OCR_EPOCH_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut store = fixture_store();
    let dir = std::env::temp_dir();
    store.settings.ui_flags.insert("ocrIndex".into(), true);
    store.prompts[0].image_text = "read from a picture".into();
    let set = run_cmd(&mut store, &dir, &["settings", "set", "ocrIndex", "false", "--yes"]);
    assert_eq!(set.code, 0);
    assert!(set.mutated_settings && set.mutated_prompts && set.mutated_trash);
    assert_eq!(store.settings.ui_flags.get("ocrIndex"), Some(&false));
    assert!(store.prompts.iter().all(|p| p.image_text.is_empty()));
}

#[test]
fn settings_set_refuses_non_finite_numbers_and_clamps_the_rest() {
    let mut store = fixture_store();
    let dir = std::env::temp_dir();
    for value in ["NaN", "nan", "inf", "-inf", "infinity", "1e999"] {
        let set = run_cmd(&mut store, &dir, &["settings", "set", "hoverLift", value, "--yes"]);
        assert_eq!(set.code, 4, "{value} must be refused");
        assert!(!set.mutated_settings);
        assert!(!store.settings.ui_values.contains_key("hoverLift"), "{value} was stored");
    }
    let set = run_cmd(&mut store, &dir, &["settings", "set", "importFolderMax", "1e18", "--yes"]);
    assert_eq!(set.code, 0);
    assert_eq!(store.settings.ui_values["importFolderMax"], 2000.0);
    // Stored settings with a non-finite number would not load again; the load path drops it too.
    let mut s = crate::Settings::default();
    s.ui_values.insert("keyWithoutARange".into(), f64::NAN);
    s.migrate();
    assert!(!s.ui_values.contains_key("keyWithoutARange"));
}

#[test]
fn settings_set_still_switches_the_key_display() {
    let mut store = fixture_store();
    let dir = std::env::temp_dir();
    for key in ["keyOverlay", "keyOverlayShortcutsOnly"] {
        for value in [true, false] {
            let set = run_cmd(&mut store, &dir, &["settings", "set", key, &value.to_string(), "--yes"]);
            assert_eq!(set.code, 0, "{key} {value}");
            assert_eq!(store.settings.ui_flags.get(key), Some(&value), "{key}");
        }
    }
}

#[test]
fn settings_set_refuses_every_key_with_its_own_dedicated_writer() {
    let mut store = fixture_store();
    let dir = std::env::temp_dir();
    for key in [
        "syncDir", "recordingDir", "screenshotDir", "videoExportDir", "backupDir", "secretVaultSalt", "secretVaultVerify", "secretVaultWrap", "secretVaultRecovery", "secretVaultRecoveryAsked",
        "backupPw", "remoteNetworkFilter", "remoteApi", "remoteAllowedRanges", "remotePort", "remoteRateLimit", "remoteTlsShortLived",
        "clipWatcher", "urlSchemeCopyAllowed", "urlScheme", "demoMode", "promptSync",
        "voiceOnlineOk", crate::whisper_custom::SETTING, "recentSearches", "pickHistory",
    ] {
        let before = serde_json::to_string(&store.settings).unwrap();
        for value in ["true", "12", "x"] {
            let set = run_cmd(&mut store, &dir, &["settings", "set", key, value, "--yes"]);
            assert_eq!(set.code, 4, "{key} must not be writable here");
            assert!(!set.mutated_settings, "{key} must not flag a settings write");
        }
        assert_eq!(serde_json::to_string(&store.settings).unwrap(), before, "{key} changed the store");
    }
    // `varDefaults` is an on/off switch too: only its remembered text is refused.
    let before = serde_json::to_string(&store.settings).unwrap();
    for value in ["x", "12", "{}"] {
        assert_eq!(run_cmd(&mut store, &dir, &["settings", "set", "varDefaults", value, "--yes"]).code, 4, "varDefaults {value}");
    }
    assert_eq!(serde_json::to_string(&store.settings).unwrap(), before);
    assert_eq!(run_cmd(&mut store, &dir, &["settings", "set", "varDefaults", "true", "--yes"]).code, 0);
    assert_eq!(store.settings.ui_flags.get("varDefaults"), Some(&true));
}

#[test]
fn settings_set_refuses_a_typed_app_setting_it_cannot_change() {
    let mut store = fixture_store();
    let dir = std::env::temp_dir();
    let before = serde_json::to_string(&store.settings).unwrap();
    for key in [
        "hotkey", "minimize_to_tray", "minimizeToTray", "auto_update", "float_folders", "untrusted_paths",
        "untrustedPaths", "syncRestoreOwed", "ui_flags", "uiTexts", "state",
    ] {
        let set = run_cmd(&mut store, &dir, &["settings", "set", key, "true", "--yes"]);
        assert_eq!(set.code, 4, "{key}");
        assert!(!set.mutated_settings, "{key}");
    }
    assert_eq!(run_cmd(&mut store, &dir, &["settings", "set", "voiceHotkey", "Ctrl+J", "--yes"]).code, 4);
    assert_eq!(serde_json::to_string(&store.settings).unwrap(), before);
    // These names are switches as well as app settings.
    for key in ["floating", "customThemes", "voiceHotkey", "recStopHotkey", "recPauseHotkey"] {
        assert_eq!(run_cmd(&mut store, &dir, &["settings", "set", key, "false", "--yes"]).code, 0, "{key}");
        assert_eq!(store.settings.ui_flags.get(key), Some(&false), "{key}");
    }
}

#[test]
fn settings_get_and_get_keep_the_vault_material_to_themselves() {
    let mut store = fixture_store();
    let dir = std::env::temp_dir();
    for key in ["secretVaultSalt", "secretVaultVerify", "secretVaultWrap", "secretVaultRecovery", "secretVaultRecoveryAsked", "backupPw"] {
        store.settings.ui_texts.insert(key.to_string(), "sealed-bytes".to_string());
        let got = run_cmd(&mut store, &dir, &["settings", "get", key]);
        assert_ne!(got.code, 0, "{key} must not be readable here");
        assert!(!got.stdout.contains("sealed-bytes"));
    }
    store.prompts[0].secret = true;
    store.prompts[0].text = "CIPHERTEXT".to_string();
    for extra in [&[][..], &["--json"][..]] {
        let mut argv = vec!["get", "p1"];
        argv.extend_from_slice(extra);
        let got = run_cmd(&mut store, &dir, &argv);
        assert_ne!(got.code, 0);
        assert!(!got.stdout.contains("CIPHERTEXT") && !got.stderr.contains("CIPHERTEXT"));
    }
    let plain = run_cmd(&mut store, &dir, &["get", "p2"]);
    assert_eq!(plain.code, 0);
}

#[test]
fn settings_round_trips_a_well_known_and_a_generic_key_only_with_yes() {
    let mut store = fixture_store();
    let dir = std::env::temp_dir();
    let refused = run_cmd(&mut store, &dir, &["settings", "set", "theme", "dark"]);
    assert_eq!(refused.code, 4);
    assert_ne!(store.settings.theme, "dark");
    let ok = run_cmd(&mut store, &dir, &["settings", "set", "theme", "dark", "--yes"]);
    assert_eq!(ok.code, 0);
    assert_eq!(store.settings.theme, "dark");
    let got = run_cmd(&mut store, &dir, &["settings", "get", "theme"]);
    assert_eq!(got.stdout.trim(), "dark");

    let _ = run_cmd(&mut store, &dir, &["settings", "set", "myFlag", "true", "--yes"]);
    assert_eq!(store.settings.ui_flags.get("myFlag"), Some(&true));
    let _ = run_cmd(&mut store, &dir, &["settings", "set", "myNumber", "12.5", "--yes"]);
    assert_eq!(ui_value_stored(&store.settings, "myNumber"), Some(12.5));
    let _ = run_cmd(&mut store, &dir, &["settings", "set", "myText", "hello", "--yes"]);
    assert_eq!(store.settings.ui_texts.get("myText").map(String::as_str), Some("hello"));
}

// ---- export / import: real files, since export writes and import reads one ----

#[test]
fn export_writes_a_file_and_refuses_to_overwrite_without_yes() {
    let tmp = TempDir::new("export");
    let out_path = tmp.path().join("out.json");
    let out_str = out_path.to_string_lossy().to_string();
    let mut store = fixture_store();
    let export_cmd = |confirmed: bool| Cmd::Export { path: out_str.clone(), format: "json".to_string(), ids: None, confirmed };

    let first = exec(&mut store, tmp.path(), &export_cmd(false), Path::new("."));
    assert_eq!(first.code, 0, "a new file needs no --yes: {}", first.stderr);
    assert!(out_path.exists());

    let refused = exec(&mut store, tmp.path(), &export_cmd(false), Path::new("."));
    assert_eq!(refused.code, 4, "an existing file must not be silently overwritten");

    let overwritten = exec(&mut store, tmp.path(), &export_cmd(true), Path::new("."));
    assert_eq!(overwritten.code, 0);
}

#[test]
fn export_leaves_confidential_entries_out() {
    let tmp = TempDir::new("export-secret");
    let mut store = fixture_store();
    store.prompts[0].secret = true;
    store.prompts[0].text = "SEALED-CIPHERTEXT".to_string();
    let out = exec(&mut store, tmp.path(), &Cmd::Export { path: "s.json".to_string(), format: "json".to_string(), ids: None, confirmed: false }, tmp.path());
    assert_eq!(out.code, 0, "{}", out.stderr);
    assert!(out.stdout.contains("exported 1 prompt"), "{}", out.stdout);
    let written = std::fs::read_to_string(tmp.path().join("s.json")).unwrap();
    assert!(!written.contains("SEALED-CIPHERTEXT"));
    assert!(written.contains("beta text"));
}

#[test]
fn export_ids_never_widen_or_silently_narrow_the_selection() {
    // A selection that came out empty is a usage error, not "export everything".
    for empty in ["", ",", " , "] {
        assert!(parse(&args(&["export", "o.json", "--ids", empty])).is_err(), "--ids {empty:?} must be refused");
    }
    let tmp = TempDir::new("export-ids");
    let mut store = fixture_store();
    let known = store.prompts[0].id.clone();
    let run = |store: &mut Store, ids: &[&str]| {
        let cmd = Cmd::Export { path: "o.json".to_string(), format: "json".to_string(), ids: Some(ids.iter().map(|s| s.to_string()).collect()), confirmed: true };
        exec(store, tmp.path(), &cmd, tmp.path())
    };
    let out = run(&mut store, &[&known, "p_missing"]);
    assert_eq!(out.code, 2);
    assert!(out.stderr.contains("p_missing"), "{}", out.stderr);
    assert!(!tmp.path().join("o.json").exists(), "nothing is written when an id is unknown");
    let ok = run(&mut store, &[&known]);
    assert_eq!(ok.code, 0, "{}", ok.stderr);
    assert!(ok.stdout.contains("exported 1 prompt"), "{}", ok.stdout);
    // A named confidential prompt is not dropped in silence.
    std::fs::remove_file(tmp.path().join("o.json")).unwrap();
    let hidden = store.prompts[1].id.clone();
    store.prompts[1].secret = true;
    let refused = run(&mut store, &[&known, &hidden]);
    assert_eq!(refused.code, 4, "{}", refused.stdout);
    assert!(refused.stderr.contains(&hidden), "{}", refused.stderr);
    assert!(!tmp.path().join("o.json").exists(), "nothing is written when a named prompt is confidential");
}

#[test]
fn export_relative_paths_resolve_against_the_callers_cwd_not_this_process() {
    let tmp = TempDir::new("export-cwd");
    let mut store = fixture_store();
    let out = exec(&mut store, tmp.path(), &Cmd::Export { path: "rel.json".to_string(), format: "json".to_string(), ids: None, confirmed: false }, tmp.path());
    assert_eq!(out.code, 0);
    assert!(tmp.path().join("rel.json").exists());
}

#[test]
fn import_requires_yes_and_appends_exported_prompts() {
    let tmp = TempDir::new("import");
    let mut store = fixture_store();
    let export_path = tmp.path().join("dump.json");
    let e = exec(&mut store, tmp.path(), &Cmd::Export { path: export_path.to_string_lossy().to_string(), format: "json".to_string(), ids: None, confirmed: false }, Path::new("."));
    assert_eq!(e.code, 0);

    let mut fresh = Store { prompts: Vec::new(), trash: Vec::new(), settings: crate::Settings::default(), prompts_locked: false, search_index: Default::default(), written: std::cell::RefCell::new(WrittenRows::new()) };
    let refused = run_cmd(&mut fresh, tmp.path(), &["import", export_path.to_str().unwrap()]);
    assert_eq!(refused.code, 4);
    assert_eq!(fresh.prompts.len(), 0);
    let ok = run_cmd(&mut fresh, tmp.path(), &["import", export_path.to_str().unwrap(), "--yes"]);
    assert_eq!(ok.code, 0);
    assert_eq!(fresh.prompts.len(), 2);
}

#[test]
fn import_of_a_missing_file_fails_cleanly() {
    let tmp = TempDir::new("import-missing");
    let mut store = fixture_store();
    let out = run_cmd(&mut store, tmp.path(), &["import", "does-not-exist.json", "--yes"]);
    assert_eq!(out.code, 2, "a missing file is not a locked store");
}

#[test]
fn a_file_problem_is_a_bad_path_not_a_locked_store() {
    let tmp = TempDir::new("file-problems");
    let mut store = fixture_store();
    // A folder where a file is expected exists but cannot be read as one.
    std::fs::create_dir(tmp.path().join("folder.json")).unwrap();
    assert_eq!(run_cmd(&mut store, tmp.path(), &["import", tmp.path().join("folder.json").to_str().unwrap(), "--yes"]).code, 1);
    // An export whose parent is a file cannot be written.
    std::fs::write(tmp.path().join("plain.txt"), "x").unwrap();
    assert_eq!(run_cmd(&mut store, tmp.path(), &["export", tmp.path().join("plain.txt").join("out.json").to_str().unwrap(), "--yes"]).code, 1);
}

// ---- backups: real files under a temp "data dir" ----

#[test]
fn backup_create_then_list_finds_the_new_snapshot() {
    let tmp = TempDir::new("backup");
    // do_backup_at requires a real data.db to snapshot.
    let mut conn = db_conn_at(tmp.path()).expect("open store");
    let mut written = WrittenRows::new();
    db_write_prompts(&mut conn, &[], &mut written).ok();
    let store = fixture_store();
    let created = cmd_backup_create(&store, tmp.path(), Some(1), true);
    assert_eq!(created.code, 0, "stderr: {}", created.stderr);
    let listed = cmd_backup_list(&store, tmp.path(), true);
    assert_eq!(listed.code, 0);
    let rows: Vec<serde_json::Value> = serde_json::from_str(listed.stdout.trim()).unwrap();
    assert_eq!(rows.len(), 1);
}

// With rows that cannot be read, the retention values are unknown and the new snapshot holds the
// damaged state: it is kept beside the older ones and pushes none out.
#[test]
fn a_backup_of_a_locked_store_drops_no_older_snapshot() {
    let tmp = TempDir::new("backup-locked");
    let mut conn = db_conn_at(tmp.path()).expect("open store");
    let mut written = WrittenRows::new();
    db_write_prompts(&mut conn, &[], &mut written).ok();
    drop(conn);
    let root = tmp.path().join("backups");
    for day in 1..=12 {
        crate::tests::fake_snapshot(&root, &format!("2026-01-{day:02}_10-00-00"));
    }
    let mut store = fixture_store();
    store.prompts_locked = true;
    let created = cmd_backup_create(&store, tmp.path(), Some(10), false);
    assert_eq!(created.code, 0, "stderr: {}", created.stderr);
    assert_eq!(std::fs::read_dir(&root).unwrap().count(), 13);
}

// A full restore replaces the database, so the old journal files go with it. (A selective
// restore leaves them alone; SQLite itself folds or drops them when it closes the live file.)
#[test]
fn a_full_restore_removes_the_old_journal_files() {
    let tmp = TempDir::new("restore-journal");
    let mut conn = db_conn_at(tmp.path()).expect("open store");
    let mut written = WrittenRows::new();
    db_write_prompts(&mut conn, &[], &mut written).ok();
    drop(conn);
    let store = fixture_store();
    let created = cmd_backup_create(&store, tmp.path(), Some(5), true);
    assert_eq!(created.code, 0, "stderr: {}", created.stderr);
    let name = serde_json::from_str::<serde_json::Value>(created.stdout.trim()).unwrap()["name"].as_str().unwrap().to_string();
    let wal = tmp.path().join("data.db-wal");
    let shm = tmp.path().join("data.db-shm");
    std::fs::write(&wal, b"journal").unwrap();
    std::fs::write(&shm, b"index").unwrap();
    restore_backup_standalone(tmp.path(), &name, 5, "all", &store).unwrap();
    assert!(!wal.exists() && !shm.exists());
}

#[test]
fn backup_restore_is_refused_without_yes_at_the_launch_dispatch_level() {
    // The refusal for backup restore happens before either caller (live or
    // standalone) touches a single file: checked directly on the parsed
    // command here, since exec() itself is never reached for this one.
    let cmd = match parse(&args(&["backup", "restore", "2024-01-01_00-00-00"])).unwrap() {
        Parsed::Run(c) => c,
        Parsed::Help(_) => unreachable!(),
    };
    assert!(!confirmed_of(&cmd));
    assert!(is_mutating(&cmd));
}

#[test]
fn backup_create_counts_as_a_data_folder_write_without_needing_confirmation() {
    let cmd = match parse(&args(&["backup", "create"])) {
        Ok(Parsed::Run(c)) => c,
        _ => unreachable!(),
    };
    assert!(writes_data_folder(&cmd), "a read-only instance must refuse a backup create");
    assert!(!is_mutating(&cmd), "it still needs no --yes");
    let list = match parse(&args(&["list"])) {
        Ok(Parsed::Run(c)) => c,
        _ => unreachable!(),
    };
    assert!(!writes_data_folder(&list));
}

// ---- housekeeping commands: sweep-recordings, backfill-media-meta ----

fn parsed_cmd(items: &[&str]) -> Cmd {
    match parse(&args(items)) {
        Ok(Parsed::Run(c)) => c,
        _ => panic!("expected {items:?} to parse as a command"),
    }
}

#[test]
fn housekeeping_commands_parse_need_yes_and_take_no_other_arguments() {
    for name in ["sweep-recordings", "backfill-media-meta"] {
        let bare = parsed_cmd(&[name]);
        assert!(is_mutating(&bare) && !confirmed_of(&bare), "{name} is refused without --yes");
        assert!(writes_data_folder(&bare), "{name} must be refused by a read-only instance");
        assert!(dry_run_description(&bare).starts_with("would "));
        assert!(confirmed_of(&parsed_cmd(&[name, "--yes"])));
        assert!(matches!(
            parsed_cmd(&[name, "--yes", "--json"]),
            Cmd::SweepRecordings { json: true, .. } | Cmd::BackfillMediaMeta { json: true, .. }
        ));
        parse_err(&[name, "--yes", "extra"]);
        parse_err(&[name, "--bogus"]);
    }
}

#[test]
fn sweep_recordings_removes_only_what_nobody_keeps() {
    let tmp = TempDir::new("sweep");
    let rec = tmp.path().join("recordings");
    std::fs::create_dir_all(&rec).unwrap();
    let old = std::time::SystemTime::now() - std::time::Duration::from_secs(400 * 86_400);
    let make = |name: &str, age: Option<std::time::SystemTime>| {
        let p = rec.join(name);
        std::fs::write(&p, b"0123456789").unwrap();
        if let Some(t) = age {
            std::fs::OpenOptions::new().write(true).open(&p).unwrap().set_modified(t).unwrap();
        }
        p
    };
    let stale = make("rec-stale.webm", Some(old));
    let kept = make("rec-kept.webm", Some(old));
    let fresh = make("rec-fresh.webm", None);
    let mut store = fixture_store();
    // The discard trash lives under the user's own folders: switched off so a test never reaches them.
    store.settings.ui_values.insert("recDiscardKeepH".to_string(), 0.0);
    store.prompts[0].file_path = kept.to_string_lossy().to_string();
    let out = run_cmd(&mut store, tmp.path(), &["sweep-recordings", "--yes"]);
    assert_eq!(out.code, 0);
    assert_eq!(out.stdout, "removed 1 file(s), 10 bytes\n");
    assert!(!stale.exists() && kept.exists() && fresh.exists());
    let again = run_cmd(&mut store, tmp.path(), &["sweep-recordings", "--yes", "--json"]);
    assert_eq!(again.stdout, "{\"removed\":0,\"bytes\":0}\n");
}

#[test]
fn backfill_media_meta_measures_unmeasured_attachments_only() {
    let mut store = fixture_store();
    store.prompts[0].file_path = "C:\\clips\\a.mp4".to_string();
    store.prompts[1].file_path = "C:\\clips\\b.mp4".to_string();
    store.prompts[1].media_size_bytes = 5; // already measured
    store.prompts[1].media_duration_ms = 900;
    let seen = std::cell::RefCell::new(Vec::new());
    let probe = |p: &Path| {
        seen.borrow_mut().push(p.to_string_lossy().to_string());
        (1500u64, 640u32, 480u32, 2048u64)
    };
    let out = cmd_backfill_media_meta(&mut store, &probe, false);
    assert_eq!(out.stdout, "updated 1 prompt(s)\n");
    assert_eq!(seen.borrow().as_slice(), ["C:\\clips\\a.mp4"]);
    assert_eq!((store.prompts[0].media_duration_ms, store.prompts[0].media_width, store.prompts[0].media_size_bytes), (1500, 640, 2048));
    assert_eq!(store.prompts[1].media_size_bytes, 5);
    // Nothing left to measure: a second run reports zero.
    let again = cmd_backfill_media_meta(&mut store, &probe, true);
    assert_eq!(again.stdout, "{\"updated\":0}\n");
    // An unreadable file (all zeros) stays unmeasured for a later run.
    store.prompts[0].media_duration_ms = 0;
    store.prompts[0].media_width = 0;
    store.prompts[0].media_size_bytes = 0;
    let unreadable = cmd_backfill_media_meta(&mut store, &|_: &Path| (0, 0, 0, 0), false);
    assert_eq!(unreadable.stdout, "updated 0 prompt(s)\n");
    assert_eq!(store.prompts[0].media_size_bytes, 0);
}
