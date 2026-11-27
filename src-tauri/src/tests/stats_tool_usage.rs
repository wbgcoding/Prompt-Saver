use super::*;

#[test]
fn stats_export_entries_sorts_by_copies_and_carries_last_used() {
    let mut a = test_prompt("a");
    a.name = "Alpha".into();
    let mut b = test_prompt("b");
    b.name = "Beta".into();
    let mut store = Store {
        prompts: vec![a, b],
        trash: Vec::new(),
        settings: Settings::default(),
        prompts_locked: false,
        search_index: Default::default(),
        written: Default::default(),
    };
    store.settings.usage.insert("b".into(), 9);
    store.settings.usage.insert("a".into(), 2);
    store.settings.last_used.insert("b".into(), 1700000200);
    store.settings.last_used.insert("a".into(), 1700000100);
    let entries = stats_export_entries(&store);
    // most-copied first; a prompt never copied still appears (0, not dropped).
    assert_eq!(entries[0].name, "Beta");
    assert_eq!(entries[0].copies, 9);
    assert_eq!(entries[0].last_used, 1700000200);
    assert_eq!(entries[1].name, "Alpha");
    assert_eq!(entries[1].copies, 2);
    assert_eq!(entries[1].last_used, 1700000100);
}

#[test]
fn stats_export_entries_break_copy_ties_by_lowercase_name() {
    let mut store = Store {
        prompts: Vec::new(),
        trash: Vec::new(),
        settings: Settings::default(),
        prompts_locked: false,
        search_index: Default::default(),
        written: Default::default(),
    };
    for (id, name) in [("1", "beta"), ("2", "Alpha"), ("3", "alpine")] {
        let mut p = test_prompt(id);
        p.name = name.into();
        store.prompts.push(p);
        store.settings.usage.insert(id.into(), 4);
    }
    let names: Vec<String> = stats_export_entries(&store).into_iter().map(|e| e.name).collect();
    assert_eq!(names, vec!["Alpha", "alpine", "beta"]);
}

#[test]
fn stats_label_falls_back_from_name_to_text_to_id() {
    assert_eq!(stats_label("Name", "text", "id"), "Name");
    assert_eq!(stats_label("", &"x".repeat(60), "id"), "x".repeat(40));
    assert_eq!(stats_label("", "", "id"), "id");
    let mut p = test_prompt("sealed");
    p.name.clear();
    p.text = "ciphertext".into();
    p.secret = true;
    assert_eq!(stats_display_name(&p), "sealed", "a confidential text never labels a row");
}

#[test]
fn edit_state_stats_counts_rows_and_bytes() {
    let conn = rusqlite::Connection::open_in_memory().unwrap();
    assert_eq!(edit_state_stats(&conn), (0, 0), "a missing table reads as empty");
    conn.execute_batch("CREATE TABLE edit_state (id TEXT, ops TEXT); INSERT INTO edit_state VALUES ('a', 'xxxx'), ('b', 'yy');")
        .unwrap();
    assert_eq!(edit_state_stats(&conn), (2, 6));
}

// The statistics export reuses csv_row/csv_cell, but this asserts the
// guarantee directly against the stats formatter: a semicolon or a quote
// in a prompt name must not shift or break the row it sits in.
#[test]
fn stats_csv_export_escapes_semicolons_and_quotes_in_names() {
    let entries = vec![StatsExportEntry { name: "Weird;\"Name\"".into(), copies: 3, last_used: 100 }];
    let csv = stats_to_csv(&entries, &[], &[]);
    let rows = parse_csv(&csv);
    assert_eq!(rows[1][0], "Weird;\"Name\"");
    assert_eq!(rows[1][1], "3");
    assert_eq!(rows[1][2], "100");
}

#[test]
fn stats_txt_and_json_export_carry_the_same_entries_and_daily_counts() {
    let entries = vec![StatsExportEntry { name: "Mail".into(), copies: 5, last_used: 42 }];
    let daily = vec![DayCount { ts: 1700000000, count: 4 }];
    let txt = stats_to_txt(&entries, &daily, &[], StatsTxtLabels::default(), 0);
    assert!(txt.contains("Mail: 5 copies, last used 1970-01-01"));
    assert!(txt.contains("2023-11-14: 4"));
    let de = StatsTxtLabels {
        prompts: "Prompts".into(),
        daily: "Kopien pro Tag".into(),
        copies: "{n} Kopien, zuletzt {date}".into(),
        never: "nie".into(),
        ..Default::default()
    };
    let never = vec![StatsExportEntry { name: "Neu".into(), copies: 0, last_used: 0 }];
    let txt = stats_to_txt(&never, &daily, &[], de, 0);
    assert!(txt.contains("Kopien pro Tag\n=============="), "{txt}");
    assert!(txt.contains("Neu: 0 Kopien, zuletzt nie"), "{txt}");
    assert!(!txt.contains("1700000000"));
    let json = stats_to_json(&entries, &daily, &[]);
    let parsed: serde_json::Value = serde_json::from_str(&json).unwrap();
    assert_eq!(parsed["version"], 1);
    assert_eq!(parsed["entries"][0]["name"], "Mail");
    assert_eq!(parsed["entries"][0]["copies"], 5);
    assert_eq!(parsed["daily"][0]["count"], 4);
    assert_eq!(parsed["tools"].as_array().unwrap().len(), 0);
}

#[test]
fn apply_tool_usage_increments_exactly_once_per_call() {
    let mut settings = Settings::default();
    apply_tool_usage(&mut settings, "screenshot");
    assert_eq!(settings.usage.get(&tool_usage_key("screenshot")), Some(&1));
    apply_tool_usage(&mut settings, "screenshot");
    assert_eq!(settings.usage.get(&tool_usage_key("screenshot")), Some(&2), "a second use must add exactly one, not reset or double-count");
    // A different tool has its own counter, untouched by the one above.
    assert_eq!(settings.usage.get(&tool_usage_key("chain")), None);
    assert!(settings.last_used.get(&tool_usage_key("screenshot")).copied().unwrap_or(0) > 0);
}

#[test]
fn tool_usage_enabled_defaults_to_off_and_needs_an_explicit_true() {
    let settings = Settings::default();
    assert!(!tool_usage_enabled(&settings), "usage statistics must default to off, same as the frontend's own shipsOn reading");
    let mut on = Settings::default();
    on.ui_flags.insert("usageStats".into(), true);
    assert!(tool_usage_enabled(&on));
    let mut explicit_off = Settings::default();
    explicit_off.ui_flags.insert("usageStats".into(), false);
    assert!(!tool_usage_enabled(&explicit_off));
}

// Checks the count points against the same list the export reads, so a
// tool call site can never quietly go uninstrumented: every TOOL_KEYS
// entry must appear as a real record_tool_usage call somewhere in the
// frontend, whether through the main window's helper or a direct call
// from a window of its own.
#[test]
fn every_tool_key_has_a_matching_frontend_call_site() {
    // Most tools are counted from the main window through the recordToolUsage(key)
    // helper, but a few live in windows or shared modules of their own (the video
    // editor, the shared colour popup) and call record_tool_usage directly.
    let src = [
        main_window_js().as_str(),
        include_str!("../../../ui/video.js"),
        include_str!("../../../ui/videoCore.js"),
        include_str!("../../../ui/videoTexts.js"),
        include_str!("../../../ui/videoOps.js"),
        include_str!("../../../ui/videoTimeline.js"),
        include_str!("../../../ui/videoPlayback.js"),
        include_str!("../../../ui/videoEditPanel.js"),
        include_str!("../../../ui/videoPanels.js"),
        include_str!("../../../ui/videoKeyboard.js"),
        include_str!("../../../ui/videoEvents.js"),
        include_str!("../../../ui/videoGraph.js"),
        include_str!("../../../ui/videoKeys.js"),
        include_str!("../../../ui/videoExport.js"),
        include_str!("../../../ui/videoLoad.js"),
        include_str!("../../../ui/videoOverlays.js"),
        include_str!("../../../ui/videoPreview.js"),
        include_str!("../../../ui/colorpop.js"),
    ]
    .join("\n");
    for key in TOOL_KEYS {
        let via_helper = format!("recordToolUsage(\"{key}\")");
        let via_invoke = format!("tool: \"{key}\"");
        assert!(
            src.contains(&via_helper) || src.contains(&via_invoke),
            "TOOL_KEYS has \"{key}\" but no frontend file has a record_tool_usage call for it"
        );
    }
}
