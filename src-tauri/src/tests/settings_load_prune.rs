use super::*;
use super::hotkeys_common::*;

// A prompt stored before per-prompt hotkeys existed has no hotkey field at all: it must load with an
// empty binding instead of failing the whole row.
#[test]
fn a_prompt_without_a_hotkey_field_still_loads() {
    let json = r#"{"id":"old","name":"N","text":"T","color":"","tags":["Work"]}"#;
    let p: Prompt = serde_json::from_str(json).unwrap();
    assert!(p.hotkey.is_empty());
    assert!(parse_accel(&p.hotkey).is_none());
}

// Settings JSON from an older version: unknown/removed fields (copy_history,
// a future field) are ignored and every missing field defaults: never a total
// parse failure that would wipe the user's settings.
#[test]
fn load_prune_drops_a_removed_value_and_keeps_a_live_one() {
    let mut s = Settings::default();
    s.ui_values.insert("syncFailMax".into(), 9.0);
    s.ui_values.insert("trashRetentionDays".into(), 30.0);
    assert!(s.has_removed_ui_values());
    s.migrate();
    assert!(!s.ui_values.contains_key("syncFailMax"));
    assert_eq!(s.ui_values.get("trashRetentionDays"), Some(&30.0));
    assert!(!s.has_removed_ui_values());
}

// The screenshot editor switch is gone (the editor always opens after a capture): a stored value of
// either polarity is dropped on load.
#[test]
fn the_removed_screenshot_editor_switch_is_dropped_on_load() {
    for stored in [true, false] {
        let mut s = Settings::default();
        s.ui_flags.insert("snipEditor".into(), stored);
        s.ui_flags.insert("screenshot".into(), false);
        assert!(s.has_removed_ui_values());
        s.migrate();
        assert!(!s.ui_flags.contains_key("snipEditor"));
        assert_eq!(s.ui_flags.get("screenshot"), Some(&false));
        assert!(!s.has_removed_ui_values());
    }
}

#[test]
fn saved_searches_become_pins() {
    let saved = serde_json::json!([
        { "name": "Old", "query": "Alpha", "tags": ["work"], "sort": "az" },
        { "name": "Newer", "query": "beta", "tags": [], "sort": "" },
        { "name": "Empty", "query": "  ", "tags": [], "sort": "" },
        { "name": "Dup", "query": "ALPHA ", "tags": ["Work"], "sort": "" },
        { "name": "Tags only", "query": "", "tags": ["b", "a"], "sort": "" },
    ])
    .to_string();
    let mut s = Settings::default();
    s.ui_texts.insert("savedSearches".into(), saved.clone());
    s.ui_flags.insert("savedSearches".into(), true);
    assert!(s.has_removed_ui_values());
    s.migrate();
    assert!(!s.ui_texts.contains_key("savedSearches"));
    assert!(!s.ui_flags.contains_key("savedSearches"));
    let pins: Vec<serde_json::Value> = serde_json::from_str(s.state_text("pinnedSearches").unwrap()).unwrap();
    // Newest first; the empty entry and the case-insensitive duplicate (the newer one wins) are gone.
    let shape: Vec<(String, Vec<String>, String)> = pins
        .iter()
        .map(|p| {
            (
                p["query"].as_str().unwrap().to_string(),
                p["tags"].as_array().unwrap().iter().map(|t| t.as_str().unwrap().to_string()).collect(),
                p["sort"].as_str().unwrap().to_string(),
            )
        })
        .collect();
    assert_eq!(
        shape,
        vec![
            ("".to_string(), vec!["a".to_string(), "b".to_string()], "".to_string()),
            ("ALPHA".to_string(), vec!["work".to_string()], "".to_string()),
            ("beta".to_string(), vec![], "".to_string()),
        ]
    );
    assert!(pins.iter().all(|p| p.get("name").is_none()));
    // A second run changes nothing.
    let before = s.state_text("pinnedSearches").map(String::from);
    s.migrate();
    assert_eq!(s.state_text("pinnedSearches").map(String::from), before);
    assert!(!s.ui_texts.contains_key("pinnedSearches"), "the pins live in the state, not among the settings");

    // Existing pins stay untouched and the old list is still dropped.
    let mut s = Settings::default();
    s.ui_texts.insert("pinnedSearches".into(), "[{\"query\":\"keep\",\"tags\":[],\"sort\":\"\"}]".into());
    s.ui_texts.insert("savedSearches".into(), saved.clone());
    s.migrate();
    assert_eq!(s.state_text("pinnedSearches").unwrap(), "[{\"query\":\"keep\",\"tags\":[],\"sort\":\"\"}]");
    assert!(!s.ui_texts.contains_key("savedSearches"));

    // Recent searches were switched off: pins would be hidden, so the switch turns on.
    let mut s = Settings::default();
    s.ui_texts.insert("savedSearches".into(), saved.clone());
    s.ui_flags.insert("searchSuggest".into(), false);
    s.migrate();
    assert_eq!(s.ui_flags.get("searchSuggest"), Some(&true));
    // Saved searches were switched off by the user: the pins are kept, the switch stays off.
    let mut s = Settings::default();
    s.ui_texts.insert("savedSearches".into(), saved);
    s.ui_flags.insert("searchSuggest".into(), false);
    s.ui_flags.insert("savedSearches".into(), false);
    s.migrate();
    assert_eq!(s.ui_flags.get("searchSuggest"), Some(&false));
    assert!(s.state.contains_key("pinnedSearches"));

    // At most ten pins; nothing usable stores no key; garbage is dropped without a panic.
    let many: Vec<serde_json::Value> = (0..14).map(|i| serde_json::json!({ "query": format!("q{i}"), "tags": [], "sort": "" })).collect();
    let mut s = Settings::default();
    s.ui_texts.insert("savedSearches".into(), serde_json::Value::Array(many).to_string());
    s.migrate();
    let pins: Vec<serde_json::Value> = serde_json::from_str(s.state_text("pinnedSearches").unwrap()).unwrap();
    assert_eq!(pins.len(), 10);
    assert_eq!(pins[0]["query"], "q13");
    let mut s = Settings::default();
    s.ui_texts.insert("savedSearches".into(), "[{\"name\":\"x\",\"query\":\"\",\"tags\":[]}]".into());
    s.migrate();
    assert!(!s.state.contains_key("pinnedSearches"));
    let mut s = Settings::default();
    s.ui_texts.insert("savedSearches".into(), "not json".into());
    s.migrate();
    assert!(!s.state.contains_key("pinnedSearches") && !s.ui_texts.contains_key("savedSearches"));
}

#[test]
fn tag_filter_choices_are_dropped() {
    let mut s = Settings::default();
    s.ui_texts.insert("tagFilterMode".into(), "or".into());
    s.ui_texts.insert("tagSort".into(), "usage".into());
    assert!(s.has_removed_ui_values());
    s.migrate();
    assert!(!s.ui_texts.contains_key("tagFilterMode"));
    assert!(!s.ui_texts.contains_key("tagSort"));
    assert!(!s.has_removed_ui_values());
}

#[test]
fn toggle_pairs_are_gone_with_their_durations() {
    let run = |flags: &[(&str, bool)], values: &[(&str, f64)]| {
        let mut s = Settings::default();
        for (k, v) in flags {
            s.ui_flags.insert((*k).into(), *v);
        }
        for (k, v) in values {
            s.ui_values.insert((*k).into(), *v);
        }
        let dirty = s.has_removed_ui_values();
        s.migrate();
        assert_eq!(dirty, !flags.is_empty());
        for (k, _) in flags {
            assert!(!s.ui_flags.contains_key(*k), "{k} survived migrate");
        }
        s
    };
    // The durations are fixed now: a stored switch or number leaves nothing behind, and an off
    // switch no longer writes a 0 for them.
    let s = run(&[("copyBubble", false)], &[]);
    assert!(!s.ui_values.contains_key("bubbleMs"));
    let s = run(&[("undoToast", false)], &[("undoToastMs", 5000.0)]);
    assert!(!s.ui_values.contains_key("undoToastMs"));
    let s = run(&[("tooltipDelay", false)], &[]);
    assert!(!s.ui_values.contains_key("tooltipDelayMs"));
    let s = run(&[("editorDraft", true)], &[("editorDraftSecs", 9.0)]);
    assert!(!s.ui_values.contains_key("editorDraftSecs"));
    // Nothing stored: nothing written.
    let s = run(&[], &[]);
    assert!(s.ui_values.is_empty());
}

#[test]
fn no_stored_folder_switch_writes_no_folders_key() {
    let s = migrated_with_folder_flags(&[]);
    assert!(!s.ui_flags.contains_key("folders"));
}

#[test]
fn the_folder_switch_merge_runs_once_and_keeps_a_stored_choice() {
    let mut s = migrated_with_folder_flags(&[("tileFolders", false), ("pillFolders", false)]);
    let before = s.ui_flags.clone();
    s.migrate();
    assert_eq!(s.ui_flags, before);
    // An already stored "folders" wins over leftover old keys.
    let s = migrated_with_folder_flags(&[("folders", true), ("tileFolders", false), ("pillFolders", false)]);
    assert_eq!(s.ui_flags.get("folders"), Some(&true));
}

#[test]
fn a_stored_update_interval_is_dropped_because_the_check_runs_daily() {
    let mut s = Settings::default();
    s.ui_values.insert("updateCheckH".into(), 12.0);
    s.migrate();
    assert!(!s.ui_values.contains_key("updateCheckH"));
    // Nothing stored: nothing written.
    let mut s = Settings::default();
    s.migrate();
    assert!(!s.ui_values.contains_key("updateCheckH"));
}

#[test]
fn removed_key_lists_have_no_duplicates() {
    for list in [removed_ui_value_keys(), removed_ui_flag_keys(), removed_ui_text_keys()] {
        let mut seen = std::collections::HashSet::new();
        for k in list {
            assert!(seen.insert(*k), "{k} is listed twice");
        }
    }
}

#[test]
fn keys_of_removed_controls_are_dropped() {
    // The history window, the inbox badge, the view groups and the placeholder
    // window switch are gone; their stored keys must not linger.
    let mut s = Settings::default();
    for k in ["showJournal", "varPopupWindow", "viewGroups", "pausedIcons"] {
        s.ui_flags.insert(k.into(), false);
    }
    for k in ["journalWidth", "viewDropHoverMs", "viewGroupMaxRows", "clipSeenId"] {
        s.ui_values.insert(k.into(), 7.0);
    }
    assert!(s.has_removed_ui_values());
    s.migrate();
    assert!(s.ui_flags.is_empty(), "left: {:?}", s.ui_flags);
    for k in ["journalWidth", "viewDropHoverMs", "viewGroupMaxRows", "clipSeenId"] {
        assert!(!s.ui_values.contains_key(k), "{k} survived migrate");
    }
}

#[test]
fn fixed_size_and_timing_values_are_dropped_on_load() {
    // These expert rows became constants; a stored number must not linger or
    // come back if a row of the same name is ever added again.
    let keys = [
        "tooltipWidth", "scrollbarWidth", "toastWidth", "toastMs", "modalRadius", "modalScale",
        "loupeCells", "pickSwatchPx", "tagChipPx", "tagPopCols", "searchDebounceMs", "iconScale",
    ];
    let mut s = Settings::default();
    for k in keys {
        s.ui_values.insert(k.into(), 7.0);
    }
    s.ui_values.insert("searchListMax".into(), 12.0);
    assert!(s.has_removed_ui_values());
    s.migrate();
    for k in keys {
        assert!(!s.ui_values.contains_key(k), "{k} survived migrate");
    }
    assert_eq!(s.ui_values.get("searchListMax"), Some(&12.0), "a live value next to them stays");
    assert!(!s.has_removed_ui_values());
}

#[test]
fn the_library_colour_filter_switch_is_dropped_on_load() {
    let mut s = Settings::default();
    s.ui_flags.insert("colorFilter".into(), false);
    s.ui_flags.insert("libraryTypeFilter".into(), false);
    assert!(s.has_removed_ui_values());
    s.migrate();
    assert!(!s.ui_flags.contains_key("colorFilter"), "colorFilter survived migrate");
    assert_eq!(s.ui_flags.get("libraryTypeFilter"), Some(&false), "the neighbouring switch stays");
    assert!(!s.has_removed_ui_values());
}

#[test]
fn visual_effect_switches_and_their_blur_value_are_dropped_on_load() {
    // The five effects are gone, and tileBlur only ever belonged to the first one.
    let flags = ["blurTilesUntilHover", "grayscaleMedia", "hideTileNames", "accentScrollbar", "smoothScroll"];
    let mut s = Settings::default();
    for k in flags {
        s.ui_flags.insert(k.into(), true);
    }
    s.ui_flags.insert("blurMediaUntilHover".into(), true);
    s.ui_values.insert("tileBlur".into(), 9.0);
    s.ui_values.insert("frostedBlur".into(), 9.0);
    assert!(s.has_removed_ui_values());
    s.migrate();
    for k in flags {
        assert!(!s.ui_flags.contains_key(k), "{k} survived migrate");
    }
    assert!(!s.ui_values.contains_key("tileBlur"), "tileBlur survived migrate");
    assert_eq!(s.ui_flags.get("blurMediaUntilHover"), Some(&true), "the kept blur switch stays");
    assert_eq!(s.ui_values.get("frostedBlur"), Some(&9.0), "the kept blur strength stays");
    assert!(!s.has_removed_ui_values());
}

#[test]
fn fine_tuning_values_and_safety_net_switches_are_dropped_on_load() {
    // These rows became constants and the sub-switches ship on for good; a stored
    // value must not linger, and a second pass must change nothing.
    let values = [
        "gridPad", "gridGap", "overlayDim", "animSpeed", "dragThreshold", "disarmMs", "composerMaxH",
        "modalMaxVh", "composerScale", "primaryScale", "snipPreviewVh", "ocrUpscaleUnderPx",
        "ocrIndexMaxChars", "recDiskWarnMb", "recAudioKbps", "keyOverlayHoldMs", "videoClipTtlMin",
        "syncPollSecs", "hlFontPx", "historyPreviewLen", "rotateTipLen", "trayLabelMax", "favStarSize",
        "viewBorder", "tileHotkeyBadgeOpacity", "mediaRadius", "mediaBlur", "snipEditUndoMax",
        "videoEditUndoMax", "savedSearchMax",
    ];
    let flags = [
        "floatPark", "etaShow", "chainVarCheck", "ocrAutoPickLang", "voiceAutoPickLang", "ocrLangAutoUpdate",
        "voiceLangAutoUpdate", "helpTips", "helpHighlight", "helpSketches", "historyDiff", "veOvRemember",
    ];
    let texts = ["snipScaleFilter", "fuzzyMaxTypos"];
    let mut s = Settings::default();
    for k in values {
         s.ui_values.insert(k.into(), 7.0);
    }
    for k in flags {
         s.ui_flags.insert(k.into(), false);
    }
    for k in texts {
         s.ui_texts.insert(k.into(), "x".into());
    }
    // Neighbours that stay: a value, a switch and a dropdown of the same screens.
    s.ui_values.insert("libraryWidth".into(), 700.0);
    s.ui_flags.insert("copyFlash".into(), false);
    s.ui_texts.insert("tileStyle".into(), "bold".into());
    assert!(s.has_removed_ui_values());
    s.migrate();
    for k in values {
         assert!(!s.ui_values.contains_key(k), "{k} survived migrate");
    }
    for k in flags {
         assert!(!s.ui_flags.contains_key(k), "{k} survived migrate");
    }
    for k in texts {
         assert!(!s.ui_texts.contains_key(k), "{k} survived migrate");
    }
    assert_eq!(s.ui_values.get("libraryWidth"), Some(&700.0));
    assert_eq!(s.ui_flags.get("copyFlash"), Some(&false));
    assert_eq!(s.ui_texts.get("tileStyle").map(String::as_str), Some("bold"));
    assert!(!s.has_removed_ui_values());
    let once = serde_json::to_string(&s).unwrap();
    s.migrate();
    assert_eq!(serde_json::to_string(&s).unwrap(), once, "a second migrate changes nothing");
}

#[test]
fn removed_flags_are_dropped() {
    // Every listed key, whatever the stored value (true or false), is dropped
    // once; a live switch next to it is untouched.
    for stored in [true, false] {
        let mut s = Settings::default();
        for k in removed_ui_flag_keys() {
            s.ui_flags.insert((*k).into(), stored);
        }
        s.ui_flags.insert("barToggles".into(), false);
        assert!(s.has_removed_ui_values());
        s.migrate();
        for k in removed_ui_flag_keys() {
            assert!(!s.ui_flags.contains_key(*k), "{k} survived migrate");
        }
        assert_eq!(s.ui_flags.get("barToggles"), Some(&false));
        assert!(!s.has_removed_ui_values());
    }
}

#[test]
fn stored_diagnostics_switches_are_gone_after_load() {
    // The recording sweep for broken files and the media measuring are always on; a store that
    // still holds either switch, or the marker of the folded group that held them, loses it once.
    let json = r#"{"ui_flags": {"mediaMetaBackfill": false, "recSweepBroken": false, "diagGroupSeeded": true, "copyFlash": false}}"#;
    let mut s: Settings = serde_json::from_str(json).unwrap();
    assert!(s.has_removed_ui_values());
    s.migrate();
    for k in ["mediaMetaBackfill", "recSweepBroken", "diagGroupSeeded"] {
        assert!(!s.ui_flags.contains_key(k), "{k} survived migrate");
    }
    assert_eq!(s.ui_flags.get("copyFlash"), Some(&false));
}

#[test]
fn the_fixed_placeholder_list_is_gone_after_load() {
    // The hand-kept list of fixed placeholder values and its switch no longer exist; both
    // go once on load.
    let json = r#"{"ui_flags": {"varFixed": true, "copyFlash": false}, "ui_texts": {"varFixed": "{\"a\":\"b\"}"}}"#;
    let mut s: Settings = serde_json::from_str(json).unwrap();
    assert!(s.has_removed_ui_values());
    s.migrate();
    assert!(!s.has_removed_ui_values());
    assert!(!s.ui_flags.contains_key("varFixed"));
    assert!(!s.ui_texts.contains_key("varFixed"));
    assert_eq!(s.ui_flags.get("copyFlash"), Some(&false));
}

#[test]
fn stored_reorder_switches_are_gone_after_load() {
    // Dragging to reorder tiles and rearrange favorites is always on now; an older
    // store that still holds either switch (on or off) loses it once on load.
    let json = r#"{"ui_flags": {"tileReorder": false, "favViewReorder": false, "copyFlash": false}}"#;
    let mut s: Settings = serde_json::from_str(json).unwrap();
    assert!(s.has_removed_ui_values());
    s.migrate();
    assert!(!s.has_removed_ui_values());
    assert!(!s.ui_flags.contains_key("tileReorder"));
    assert!(!s.ui_flags.contains_key("favViewReorder"));
    assert_eq!(s.ui_flags.get("copyFlash"), Some(&false));
}

#[test]
fn stored_core_function_switches_are_gone_after_load() {
    // The core functions are always on now; an older store that switched one off loses the
    // switch once on load, so the function comes back with the next start.
    let keys = [
        "librarySearch", "globalSearch", "favorites", "copyHistory", "importExport", "errorLog",
        "keyboardNav", "pasteMedia", "dragDrop",
    ];
    let mut s = Settings::default();
    for k in keys {
        s.ui_flags.insert(k.into(), false);
    }
    s.ui_flags.insert("copyFlash".into(), false);
    assert!(s.has_removed_ui_values());
    s.migrate();
    for k in keys {
        assert!(!s.ui_flags.contains_key(k), "{k} survived migrate");
    }
    assert_eq!(s.ui_flags.get("copyFlash"), Some(&false));
}

#[test]
fn stored_rows_of_the_removed_receiver_are_gone_after_load() {
    // A settings blob an earlier version wrote, secrets included.
    let json = r#"{
        "ui_flags": {"remoteApi": true, "remoteNetworkFilter": true, "remoteTlsShortLived": true,
                     "urlScheme": true, "urlSchemeOpenAllowed": true, "urlSchemeCopyAllowed": true, "copyFlash": false},
        "ui_values": {"remotePort": 4444.0, "remoteRateLimit": 30.0, "tileGap": 7.0},
        "ui_texts": {"remoteAllowedRanges": "10.0.0.0/8", "remotePasswordHash": "hash", "remoteTlsKey": "key",
                     "remoteTlsCert": "cert", "remoteTlsCa": "ca", "copyFont": "Consolas"}
    }"#;
    let mut s: Settings = serde_json::from_str(json).unwrap();
    assert!(s.has_removed_ui_values(), "the store re-saves a blob that still holds them");
    s.migrate();
    assert!(!s.has_removed_ui_values());
    let left = serde_json::to_string(&s).unwrap();
    for k in ["remoteApi", "remoteNetworkFilter", "remoteTlsShortLived", "urlScheme", "remotePort", "remoteRateLimit",
              "remoteAllowedRanges", "remotePasswordHash", "remoteTlsKey", "remoteTlsCert", "remoteTlsCa", "hash", "cert"] {
        assert!(!left.contains(&format!("\"{k}\"")), "{k} survived the load");
    }
    assert_eq!(s.ui_values.get("tileGap"), Some(&7.0));
    assert_eq!(s.ui_flags.get("copyFlash"), Some(&false));
    assert_eq!(s.ui_texts.get("copyFont").map(String::as_str), Some("Consolas"));
}

#[test]
fn stored_favorites_view_settings_are_gone_after_load() {
    // The favorites view was removed: its switches, column cap and saved layout are dropped on
    // load, whatever they held.
    let json = r#"{"ui_flags": {"favView": true, "favViewButton": true, "copyFlash": false},
        "ui_values": {"favMaxCols": 3.0},
        "ui_texts": {"favLayout": "{}", "copyFont": "Consolas"}}"#;
    let mut s: Settings = serde_json::from_str(json).unwrap();
    assert!(s.has_removed_ui_values());
    s.migrate();
    assert!(!s.has_removed_ui_values());
    assert!(!s.ui_flags.contains_key("favView"));
    assert!(!s.ui_flags.contains_key("favViewButton"));
    assert!(!s.ui_values.contains_key("favMaxCols"));
    assert!(!s.ui_texts.contains_key("favLayout"));
    assert_eq!(s.ui_flags.get("copyFlash"), Some(&false));
    assert_eq!(s.ui_texts.get("copyFont").map(String::as_str), Some("Consolas"));
}

#[test]
fn stored_library_tile_settings_are_gone_after_load() {
    // The library has no tile view any more: its switch, tile size and remembered mode are
    // dropped on load.
    let json = r#"{"ui_flags": {"libraryTiles": true, "copyFlash": false},
        "ui_values": {"libraryTileSize": 200.0},
        "ui_texts": {"libraryViewMode": "{}", "copyFont": "Consolas"}}"#;
    let mut s: Settings = serde_json::from_str(json).unwrap();
    assert!(s.has_removed_ui_values());
    s.migrate();
    assert!(!s.has_removed_ui_values());
    assert!(!s.ui_flags.contains_key("libraryTiles"));
    assert!(!s.ui_values.contains_key("libraryTileSize"));
    assert!(!s.ui_texts.contains_key("libraryViewMode"));
    assert_eq!(s.ui_flags.get("copyFlash"), Some(&false));
    assert_eq!(s.ui_texts.get("copyFont").map(String::as_str), Some("Consolas"));
}

#[test]
fn removed_fine_tuning_values_keep_their_former_defaults() {
    assert_eq!(ERROR_LOG_MAX, 100);
    assert_eq!(OCR_LANG_CACHE_H, 24.0);
    assert_eq!(VOICE_LANG_CACHE_H, 24.0);
    assert_eq!(REC_BROKEN_GRACE_MIN, 5.0);
    assert_eq!(REC_SWEEP_EVERY_MIN, 60.0);
    assert_eq!(CLIP_SECRET_MIN_LEN, 8);
    assert_eq!(OCR_UPSCALE_UNDER_PX, 300);
    assert_eq!(OCR_INDEX_MAX_CHARS, 20000);
    assert_eq!(crate::rec_cmds::REC_DISK_WARN_MB, 500.0);
    assert_eq!(crate::rec_cmds::REC_AUDIO_KBPS, 192);
    assert_eq!(crate::keylog::HOLD_MS, 400);
    assert_eq!(TRAY_LABEL_MAX, 40);
    assert_eq!(SYNC_POLL_SECS, 5);
    assert_eq!(CLIP_EXPORT_TTL_SECS, 3600);
}

#[test]
fn old_settings_json_migrates() {
    let json = r#"{
            "theme":"dark","language":"de","minimize_to_tray":true,
            "copy_history":["a","b"],"ui_flags":{"floating":false},
            "tile_size":18,"removed_future_field":42
        }"#;
    let s: Settings = serde_json::from_str(json).expect("old settings must still parse");
    assert_eq!(s.theme, "dark");
    assert_eq!(s.language, "de");
    assert!(s.minimize_to_tray);
    assert_eq!(s.ui_flags.get("floating"), Some(&false));
    assert_eq!(s.tile_size, 18);
    assert!(s.usage.is_empty());
    assert!(s.auto_update); // missing field -> default_on
}

// Prompt JSON from an older version: removed field (favorite) ignored, missing
// new fields default; the prompt still loads.
#[test]
fn old_prompt_json_migrates() {
    let json = r#"{"id":"x1","name":"Old","text":"hi","favorite":true,"show_image":true}"#;
    let p: Prompt = serde_json::from_str(json).expect("old prompt must still parse");
    assert_eq!(p.id, "x1");
    assert_eq!(p.name, "Old");
    assert!(p.show_image);
    assert_eq!(p.color, ""); // missing -> default
    assert_eq!(p.caption_size, 0);
}

#[test]
fn a_stored_backup_start_delay_is_dropped_because_the_delay_is_fixed() {
    let mut s = Settings::default();
    s.ui_values.insert("backupStartDelayS".into(), 90.0);
    s.migrate();
    assert!(!s.ui_values.contains_key("backupStartDelayS"));
}

#[test]
fn settings_without_custom_themes_still_load() {
    // An older settings blob has no `custom_themes` key at all.
    let s: Settings = serde_json::from_str(r#"{"theme":"dark"}"#).unwrap();
    assert!(s.custom_themes.is_empty());
    // A theme entry from a newer build with unknown extra fields keeps what it can.
    let s: Settings = serde_json::from_str(
        r##"{"custom_themes":[{"id":"a","name":"N","base":"mono","vars":{"bg":"#111111"},"future":1}]}"##,
    )
    .unwrap();
    assert_eq!(s.custom_themes[0].base, "mono");
    assert_eq!(s.custom_themes[0].vars.get("bg").unwrap(), "#111111");
}

#[test]
fn settings_without_tile_folders_still_load() {
    let s: Settings = serde_json::from_str(r#"{"theme":"dark"}"#).unwrap();
    assert!(s.tile_folders.is_empty());
    // A folder from a newer build with unknown extra fields keeps what it can.
    let s: Settings = serde_json::from_str(
        r##"{"tile_folders":[{"id":"f","name":"Work","color":"#112233","view_id":"v1","cell":[2,3],"members":["a","b"],"future":1}]}"##,
    )
    .unwrap();
    assert_eq!(s.tile_folders[0].cell, [2, 3]);
    assert_eq!(s.tile_folders[0].members, vec!["a", "b"]);
    assert_eq!(s.tile_folders[0].color, "#112233");
}

#[test]
fn legacy_view_groups_key_is_ignored() {
    // A settings blob written while view groups existed still loads: the
    // group list is dropped, every view stays, in its stored order.
    let s: Settings = serde_json::from_str(
        r##"{"active_view":"b","views":[{"id":"b","name":"B"},{"id":"a","name":"A"}],
                 "view_groups":[{"id":"g","name":"G","color":"","view_ids":["a"]}]}"##,
    )
    .unwrap();
    let ids: Vec<&str> = s.views.iter().map(|v| v.id.as_str()).collect();
    assert_eq!(ids, vec!["b", "a"]);
    assert_eq!(s.active_view, "b");
    assert!(!serde_json::to_string(&s).unwrap().contains("view_groups"));
}

#[test]
fn font_size_clamped() {
    assert_eq!(clamp_font_size(0), 0);
    assert_eq!(clamp_font_size(1), 1);
    assert_eq!(clamp_font_size(8), 10);
    assert_eq!(clamp_font_size(99), 40);
}
