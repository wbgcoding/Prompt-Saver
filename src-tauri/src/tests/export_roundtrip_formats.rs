use super::*;

#[test]
fn txt_roundtrip_keeps_every_field() {
    let out = to_txt(&sample_prompts());
    let data = parse_txt(&out);
    assert_eq!(data.prompts.len(), 2);
    let p1 = &data.prompts[0];
    assert_eq!(p1.name, "Mail");
    assert_eq!(p1.text, "Hello\nWorld");
    assert_eq!(p1.color, "#ef4444");
    assert_eq!(p1.font, "mono");
    assert_eq!(p1.font_size, 24);
    assert_eq!(p1.image, "data:image/png;base64,QUJD");
    assert!(p1.show_image && p1.copy_image);
    let p2 = &data.prompts[1];
    assert_eq!(p2.font, "");
    assert_eq!(p2.font_size, 1);
    assert_eq!(p2.file_path, "C:\\tmp\\report.pdf");
    assert_eq!(p2.pdf_page, 3);
    assert_eq!(p1.pdf_page, 0, "the omitted @pdfpage line must default to 0");
    assert_eq!(p2.icon_path, "C:\\tmp\\clip.mp4");
    assert_eq!(p2.caption, "Mein Untertitel");
    assert_eq!(p2.caption_size, 18);
    assert!(p2.show_image && !p2.copy_image);
    assert_eq!(p1.tags, vec!["Work".to_string(), "E-Mail".to_string()]);
    assert!(p2.tags.is_empty());
}

#[test]
fn csv_roundtrip_keeps_every_field() {
    let out = to_csv(&sample_prompts());
    let rows = parse_csv(&out);
    // header + 2 prompts (no settings/views blocks in a prompts-only export)
    assert_eq!(rows.len(), 3);
    assert_eq!(rows[1][0], "Mail");
    assert_eq!(rows[1][4], "mono");
    assert_eq!(rows[1][5], "24");
    assert_eq!(rows[1][8], "1");
    assert_eq!(rows[1][9], "1");
    assert_eq!(rows[1][10], "data:image/png;base64,QUJD");
    assert_eq!(rows[2][6], "C:\\tmp\\report.pdf");
    assert_eq!(rows[2][7], "C:\\tmp\\clip.mp4");
    assert_eq!(rows[2][11], "Mein Untertitel");
    assert_eq!(rows[2][12], "18");
    assert_eq!(rows[1][13], "Work,E-Mail");
    assert_eq!(rows[2][13], "");
    assert_eq!(rows[1][15], "0");
    assert_eq!(rows[2][15], "3");
}

// A choice variable is plain prompt text, so neither exporter may touch
// its `|` or its commas: a mangled token would silently lose the options.
#[test]
fn choice_variable_survives_txt_and_csv_export() {
    const BODY: &str = "Write a {?tone|formal,casual,witty} note about {?Topic}.";
    let mut prompts = sample_prompts();
    prompts[0].text = BODY.into();
    prompts[0].image = String::new(); // a text prompt, not the media sample
    prompts[0].show_image = false;
    prompts[0].copy_image = false;
    assert_eq!(parse_txt(&to_txt(&prompts)).prompts[0].text, BODY);
    assert_eq!(parse_csv(&to_csv(&prompts))[1][1], BODY);
    assert_eq!(parse_csv_data(&to_csv(&prompts)).prompts[0].text, BODY);
}

#[test]
fn json_roundtrip_keeps_every_field_including_favorite() {
    let mut prompts = sample_prompts();
    prompts[0].favorite = true; // the one field CSV/TXT cannot carry
    let out = to_json(&prompts);
    let data = parse_json_data(&out).expect("valid JSON");
    assert_eq!(data.prompts.len(), 2);
    let p1 = &data.prompts[0];
    assert_eq!(p1.name, "Mail");
    assert_eq!(p1.text, "Hello\nWorld");
    assert_eq!(p1.color, "#ef4444");
    assert_eq!(p1.font, "mono");
    assert_eq!(p1.font_size, 24);
    assert_eq!(p1.image, "data:image/png;base64,QUJD");
    assert!(p1.show_image && p1.copy_image);
    assert_eq!(p1.tags, vec!["Work".to_string(), "E-Mail".to_string()]);
    assert_eq!(p1.notes, "Ask Anna first.\nDeadline: Friday");
    assert!(p1.favorite, "JSON export must keep favorite, unlike CSV/TXT");
    let p2 = &data.prompts[1];
    assert_eq!(p2.file_path, "C:\\tmp\\report.pdf");
    assert_eq!(p2.pdf_page, 3);
    assert_eq!(p2.icon_path, "C:\\tmp\\clip.mp4");
    assert_eq!(p2.caption, "Mein Untertitel");
    assert_eq!(p2.caption_size, 18);
    assert!(!p2.favorite);
}

// image_text is a search index, never exported: ExportPrompt
// simply has no such field, proven here the same way slim_prompt's own
// safety tests prove it for the state payload and the picture bytes.
#[test]
fn json_export_never_carries_image_text() {
    let mut prompts = sample_prompts();
    prompts[0].image_text = "invoice total due friday".into();
    let out = to_json(&prompts);
    assert!(!out.contains("invoice"), "OCR-recognized text leaked into the export: {out}");
    assert!(!out.contains("image_text"), "the export still has an image_text field: {out}");
}

#[test]
fn json_roundtrip_keeps_rotating_entries_as_a_real_array() {
    let mut prompts = sample_prompts();
    prompts[0].variants = vec!["Second entry".to_string(), "Third, entry\nwith a newline".to_string()];
    prompts[0].rotate_mode = "random".to_string();
    let data = parse_json_data(&to_json(&prompts)).expect("valid JSON");
    let p = &data.prompts[0];
    assert_eq!(p.text, prompts[0].text, "text must not carry a variant-join marker in JSON");
    assert_eq!(p.variants, prompts[0].variants);
    assert_eq!(p.rotate_mode, "random");
}

#[test]
fn json_export_never_carries_machine_local_or_session_state() {
    let out = to_json(&sample_prompts());
    assert!(!out.contains("hotkey"), "hotkey bindings are machine-local, never exported");
    assert!(!out.contains("rotate_auto"), "rotate_auto is live per-session state, never exported");
    assert!(!out.contains("trashed_at"));
    assert!(!out.contains("\"id\""));
}

#[test]
fn parse_json_data_rejects_invalid_json_with_a_friendly_error() {
    match parse_json_data("not json") {
        Err(msg) => assert_eq!(msg, "the file is not valid JSON"),
        Ok(_) => panic!("\"not json\" must not parse as valid JSON"),
    }
}

#[test]
fn parse_json_data_skips_entries_with_neither_name_nor_text() {
    let data = parse_json_data(r#"[{"name":"","text":""},{"name":"Ok","text":"x"}]"#)
        .expect("valid JSON");
    assert_eq!(data.prompts.len(), 1);
    assert_eq!(data.prompts[0].name, "Ok");
}

#[test]
fn csv_export_feeds_import_parser_losslessly() {
    let out = to_csv(&sample_prompts());
    let data = parse_csv_data(&out);
    assert_eq!(data.prompts.len(), 2);
    let p1 = &data.prompts[0];
    assert!(p1.show_image && p1.copy_image);
    assert_eq!(p1.image, "data:image/png;base64,QUJD");
    assert_eq!(p1.text, "Hello\nWorld");
    assert_eq!(p1.tags, vec!["Work".to_string(), "E-Mail".to_string()]);
    let p2 = &data.prompts[1];
    assert_eq!(p2.file_path, "C:\\tmp\\report.pdf");
    assert_eq!(p2.pdf_page, 3);
    assert_eq!(p1.pdf_page, 0);
    assert_eq!(p2.icon_path, "C:\\tmp\\clip.mp4");
    assert_eq!(p2.caption, "Mein Untertitel");
    assert_eq!(p2.caption_size, 18);
    assert!(p2.tags.is_empty());
}

// An archived entry is just a prompt carrying a reserved tag: neither
// export nor backup ever filters by tag, so both already carry it through
// unchanged. This proves that stays true rather than assuming it.
#[test]
fn an_archived_prompt_is_included_in_export_and_backup() {
    let mut prompts = sample_prompts();
    prompts[0].tags.push("Archive".to_string());
    // Export: CSV and JSON both keep the tag on round trip.
    let data = parse_csv_data(&to_csv(&prompts));
    assert!(data.prompts[0].tags.contains(&"Archive".to_string()));
    let json = to_json(&prompts);
    assert!(json.contains("Archive"), "the archived prompt's tag did not make it into the JSON export");
    // Backup: the same content survives the real encrypt/decrypt round trip
    // backup_password_roundtrip_and_wrong_password_fails already proves is
    // byte-exact, here specifically carrying the archive tag through it.
    let blob = backup_encrypt(json.as_bytes(), None).expect("encrypt");
    let restored = backup_decrypt(&blob, None).expect("decrypt").expect("psb");
    assert_eq!(restored, json.as_bytes());
}

#[test]
fn is_archived_matches_only_the_reserved_tag_case_insensitively() {
    let mut p = sample_prompts()[0].clone();
    p.tags = vec!["Archive".to_string()];
    assert!(is_archived(&p, Some("archive")));
    assert!(!is_archived(&p, Some("something-else")));
    assert!(!is_archived(&p, None));
}

// An entry that happens to contain the join marker itself must not be
// split into extra entries on round trip.
#[test]
fn join_variants_survives_an_entry_containing_the_separator_verbatim() {
    let text = "a\n<!-- next -->\nb".to_string(); // looks like 2 entries, is 1
    let variants = vec!["c".to_string()];
    let joined = join_variants(&text, &variants);
    let (out_text, out_variants) = split_variants(&joined);
    assert_eq!(out_text, text);
    assert_eq!(out_variants, variants);
}

// Two marker lines in a row share the newline between them: escaping the pair as substrings
// handled only the first and the leftover turned into a real separator.
#[test]
fn join_variants_survives_two_consecutive_separator_lines() {
    let text = "a\n<!-- next -->\n<!-- next -->\nb".to_string();
    let variants = vec!["<!-- next -->\n<!-- next -->".to_string(), "c".to_string()];
    let (out_text, out_variants) = split_variants(&join_variants(&text, &variants));
    assert_eq!(out_text, text);
    assert_eq!(out_variants, variants);
    let (single, none) = split_variants(&join_variants(&text, &[]));
    assert_eq!(single, text);
    assert!(none.is_empty());
}

// A text that already holds an escaped-looking marker line must come back unchanged, not
// turn into the real marker.
#[test]
fn join_variants_keeps_a_literal_escaped_marker_line() {
    for line in ["<!-- \\next -->", "<!-- \\\\next -->", "<!-- next -->"] {
        let text = format!("x\n{line}\ny");
        let variants = vec![format!("{line}\n{line}"), String::new()];
        let (out_text, out_variants) = split_variants(&join_variants(&text, &variants));
        assert_eq!(out_text, text, "{line}");
        assert_eq!(out_variants, variants, "{line}");
    }
    let (t, v) = split_variants("x\n<!-- \\next -->\ny");
    assert_eq!(t, "x\n<!-- next -->\ny");
    assert!(v.is_empty(), "a file exported by the old escape still reads back as one entry");
}

// Rotating-prompt entries round-trip through every export/storage format
// without loss. Each format gets its OWN test since each chose its own way to
// embed the entries and could silently regress independently of the others.
#[test]
fn csv_roundtrip_keeps_rotating_entries() {
    let mut prompts = sample_prompts();
    prompts[0].variants = vec!["Second entry".to_string(), "Third, entry\nwith a newline".to_string()];
    prompts[0].rotate_mode = "random".to_string();
    let data = parse_csv_data(&to_csv(&prompts));
    let p = &data.prompts[0];
    assert_eq!(p.text, prompts[0].text);
    assert_eq!(p.variants, prompts[0].variants);
    assert_eq!(p.rotate_mode, "random");
}

#[test]
fn txt_roundtrip_keeps_rotating_entries_and_never_confuses_them_with_the_block_separator() {
    let mut prompts = sample_prompts();
    // Deliberately contains a bare "---" line inside an entry: the whole point
    // of VARIANT_SEP being a distinct marker is that this must NOT be mistaken
    // for the "\n\n---\n\n" boundary between two DIFFERENT prompts.
    prompts[0].variants = vec![
        "Second entry".to_string(),
        "---\nlooks like a separator, isn't one".to_string(),
    ];
    prompts[0].rotate_mode = "random".to_string();
    let data = parse_txt(&to_txt(&prompts));
    assert_eq!(data.prompts.len(), prompts.len(), "a variant containing \"---\" must never split into an extra prompt");
    let p = &data.prompts[0];
    assert_eq!(p.text, prompts[0].text);
    assert_eq!(p.variants, prompts[0].variants);
    assert_eq!(p.rotate_mode, "random");
}

#[test]
fn markdown_sync_roundtrip_keeps_rotating_entries() {
    let mut p = sample_prompts().remove(0);
    p.variants = vec!["Second entry".to_string(), "Third entry".to_string()];
    let md = prompt_to_md(&p, &SyncPlacement::default());
    assert!(md.contains("variants: 2"), "the header count is informational but should still be right");
    let restored = apply_md_to_prompt(&p, &md)
        .expect("a file this function itself just wrote must always be recognised as ours");
    assert_eq!(restored.text, p.text);
    assert_eq!(restored.variants, p.variants);
}

#[test]
fn markdown_sync_survives_a_hand_edit_that_removes_every_entry() {
    // The sync folder is the user's to hand-edit: deleting
    // every "<!-- next -->" marker must degrade to a plain prompt, never crash,
    // and never leave rotate_mode stranded on an empty list.
    let mut p = sample_prompts().remove(0);
    p.variants = vec!["Second entry".to_string()];
    p.rotate_mode = "random".to_string();
    let md = prompt_to_md(&p, &SyncPlacement::default()).replace(&format!("{VARIANT_SEP}Second entry"), "");
    let restored = apply_md_to_prompt(&p, &md).unwrap();
    assert!(restored.variants.is_empty());
    assert_eq!(restored.rotate_mode, "", "empty variants must never leave a stranded rotate_mode");
}

#[test]
fn backup_json_roundtrips_rotating_fields() {
    let mut p = sample_prompts().remove(0);
    p.variants = vec!["Second".to_string(), "Third".to_string()];
    p.rotate_mode = "random".to_string();
    let backup = Backup { prompts: vec![p.clone()], settings: Settings::default() };
    let json = serde_json::to_string(&backup).unwrap();
    let restored: Backup = serde_json::from_str(&json).unwrap();
    assert_eq!(restored.prompts[0].variants, p.variants);
    assert_eq!(restored.prompts[0].rotate_mode, p.rotate_mode);
}

#[test]
fn version_history_snapshots_and_restores_rotating_entries() {
    let conn = Connection::open_in_memory().unwrap();
    conn.execute_batch(
        "CREATE TABLE prompt_versions(id INTEGER PRIMARY KEY AUTOINCREMENT, prompt_id TEXT NOT NULL, ts INTEGER NOT NULL, name TEXT NOT NULL, text TEXT NOT NULL, variants TEXT NOT NULL DEFAULT '');",
    )
    .unwrap();
    let variants = vec!["b".to_string(), "c".to_string()];
    db_add_version(&conn, "p1", 100, "Name", "Entry one", &variants, 20).unwrap();
    let listed = db_list_versions(&conn, "p1");
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0].variants, variants);
    let (pid, name, text, restored_variants) = db_get_version(&conn, listed[0].id).unwrap();
    assert_eq!(pid, "p1");
    assert_eq!(name, "Name");
    assert_eq!(text, "Entry one");
    assert_eq!(restored_variants, variants);
}

#[test]
fn restore_version_as_new_keeps_the_source_and_starts_fresh_history() {
    let mut source = sample_prompts().remove(0);
    source.color = "#112233".to_string();
    source.image = "data:image/png;base64,AAA".to_string();
    source.favorite = true;
    source.tags = vec!["work".to_string()];
    let original_text = source.text.clone();
    let variants = vec!["Second".to_string()];
    let created = build_restored_prompt(&source, "Old name", "Old text".to_string(), variants.clone(), "(from 2026-01-01)");
    assert_eq!(source.text, original_text, "building the copy must never touch the source prompt");
    assert_eq!(created.name, "Old name (from 2026-01-01)");
    let spaced = build_restored_prompt(&source, "  Old name ", "t".to_string(), Vec::new(), "");
    assert_eq!(spaced.name, "Old name", "a restored copy is trimmed like any in-app save");
    assert_eq!(created.text, "Old text");
    assert_eq!(created.variants, variants);
    assert_eq!(created.color, source.color, "the colour marker comes from the current prompt, not the version");
    assert_eq!(created.image, source.image, "the image comes from the current prompt, not the version");
    assert_eq!(created.tags, source.tags, "tags come from the current prompt too, the version never stored them");
    assert_ne!(created.id, source.id);
    assert!(!created.favorite, "a restored-as-new copy starts unstarred like any other new entry");
    let conn = Connection::open_in_memory().unwrap();
    conn.execute_batch(
        "CREATE TABLE prompt_versions(id INTEGER PRIMARY KEY AUTOINCREMENT, prompt_id TEXT NOT NULL, ts INTEGER NOT NULL, name TEXT NOT NULL, text TEXT NOT NULL, variants TEXT NOT NULL DEFAULT '');",
    )
    .unwrap();
    assert!(db_list_versions(&conn, &created.id).is_empty(), "a restored-as-new entry starts with no history of its own");
}

#[test]
fn old_export_with_settings_imports_prompts_only() {
    // A legacy file that still carries @settings/@views must import its prompts
    // and silently ignore the settings blocks (no panic, no bogus prompt).
    let txt = "@settings\nlanguage=de\ntheme=midnight\n\n---\n\n@views\nv|View\n\n---\n\n### Old\nSome text";
    let data = parse_txt(txt);
    assert_eq!(data.prompts.len(), 1);
    assert_eq!(data.prompts[0].name, "Old");
}

#[test]
fn csv_roundtrip_keeps_a_prompt_named_like_a_legacy_block() {
    let mut prompts = sample_prompts();
    prompts[0].name = "@settings".into();
    prompts[1].name = "@views".into();
    let data = parse_csv_data(&to_csv(&prompts));
    let names: Vec<&str> = data.prompts.iter().map(|p| p.name.as_str()).collect();
    assert_eq!(names, ["@settings", "@views"]);
    assert!(data.view_defs.is_empty());
}

#[test]
fn old_csv_settings_and_views_rows_are_still_no_prompts() {
    let data = parse_csv_data("name;text\r\n\"'@settings\";\"language=de\"\r\n@views;Work\r\n@settings;theme=dark\r\nOld;Some text");
    let names: Vec<&str> = data.prompts.iter().map(|p| p.name.as_str()).collect();
    assert_eq!(names, ["Old"]);
    assert_eq!(data.language.as_deref(), Some("de"));
    assert_eq!(data.view_defs, ["Work"]);
    // A spreadsheet pads every row to the same width.
    let data = parse_csv_data("name;text;views;color\r\n@settings;language=de;;\r\n@views;Work;;\r\nOld;Some text;;");
    let names: Vec<&str> = data.prompts.iter().map(|p| p.name.as_str()).collect();
    assert_eq!(names, ["Old"]);
    assert_eq!(data.language.as_deref(), Some("de"));
    assert_eq!(data.view_defs, ["Work"]);
}

#[test]
fn old_exports_without_style_still_parse() {
    let txt = "### Old\nSome text\n@color #123456";
    let data = parse_txt(txt);
    assert_eq!(data.prompts.len(), 1);
    assert_eq!(data.prompts[0].text, "Some text");
    assert_eq!(data.prompts[0].color, "#123456");
    assert_eq!(data.prompts[0].font, "");
    assert_eq!(data.prompts[0].font_size, 0);
    assert_eq!(data.prompts[0].file_path, "");
}

#[test]
fn version_compare_pads_components() {
    assert!(version_newer("1.9.0", "1.8.9"));
    assert!(version_newer("2.0", "1.9.9"));
    assert!(!version_newer("1.9", "1.9.0")); // equal once padded
    assert!(!version_newer("1.9.0", "1.9"));
    assert!(!version_newer("1.8.0", "1.9.0"));
    assert!(version_newer("1.10.0", "1.9.0")); // numeric, not lexical
}

#[test]
fn snip_preview_rotates_and_cleans() {
    let gen = SNIP_GEN.load(Ordering::SeqCst);
    let p1 = write_snip_preview(b"first", gen).expect("write1");
    assert!(std::path::Path::new(&p1).exists());
    // A stale encode neither writes nor touches the current preview.
    assert!(write_snip_preview(b"stale", gen.wrapping_add(1)).is_none());
    assert!(std::path::Path::new(&p1).exists(), "stale encode keeps the live preview");
    let p2 = write_snip_preview(b"second", gen).expect("write2");
    assert_ne!(p1, p2);
    assert!(!std::path::Path::new(&p1).exists(), "previous preview deleted");
    assert!(std::path::Path::new(&p2).exists());
    remove_snip_preview();
    assert!(!std::path::Path::new(&p2).exists(), "cleanup removes file");
}

#[test]
fn base64_roundtrip_and_reject() {
    let data = b"\x00\x01\x02\xff\xfe hello";
    assert_eq!(base64_decode(&base64_encode(data)), data);
    assert!(base64_decode("not valid base64!@#").is_empty());
}

// A file written before tags existed must import unchanged, with no tags.
#[test]
fn old_exports_without_tags_still_parse() {
    let txt = "### Old\nSome text\n@color #123456\n@style mono 20";
    let data = parse_txt(txt);
    assert_eq!(data.prompts[0].text, "Some text");
    assert_eq!(data.prompts[0].color, "#123456");
    assert_eq!(data.prompts[0].font, "mono");
    assert!(data.prompts[0].tags.is_empty());

    // Same for a CSV row that stops before the tags column.
    let csv = "\"name\";\"text\"\r\n\"Old\";\"Some text\"";
    let data = parse_csv_data(csv);
    assert_eq!(data.prompts.len(), 1);
    assert!(data.prompts[0].tags.is_empty());
}

// A multi-line note survives both exporters, and a file written before
// notes existed still imports (with an empty note).
#[test]
fn notes_roundtrip_through_txt_and_csv() {
    let prompts = sample_prompts();
    let note = &prompts[0].notes;
    assert!(note.contains('\n'), "the sample note must be multi-line");

    let txt = to_txt(&prompts);
    // The line-based format may never carry a raw newline inside the marker.
    let marker = txt.lines().find(|l| l.starts_with("@notes ")).expect("@notes line");
    assert!(marker.contains("\\n"), "the newline must be escaped: {marker}");
    let data = parse_txt(&txt);
    assert_eq!(&data.prompts[0].notes, note);
    assert_eq!(data.prompts[0].text, "Hello\nWorld"); // marker did not eat the body
    assert!(data.prompts[1].notes.is_empty());

    let csv = to_csv(&prompts);
    assert_eq!(parse_csv(&csv)[1][14], *note);
    let data = parse_csv_data(&csv);
    assert_eq!(&data.prompts[0].notes, note);
    assert!(data.prompts[1].notes.is_empty());
}

// Security: a name/text starting with =, +, -, @ or a tab must not turn into a
// live formula when the CSV is opened in Excel/LibreOffice, but it must still
// come back exactly as typed on the next import into this app.
#[test]
fn csv_export_guards_formula_prefixes_and_import_undoes_it() {
    let mut prompts = sample_prompts();
    prompts[0].name = "=cmd|'/c calc'!A1".into();
    prompts[0].text = "-1 to 5 scale".into();
    prompts[0].notes = "@mention someone".into();
    let csv = to_csv(&prompts);
    assert!(csv.contains("\"'=cmd"), "the name must be guarded: {csv}");
    assert!(csv.contains("\"'-1 to 5"), "the text must be guarded: {csv}");
    assert!(csv.contains("\"'@mention"), "the notes must be guarded: {csv}");
    let data = parse_csv_data(&csv);
    assert_eq!(data.prompts[0].name, "=cmd|'/c calc'!A1");
    assert_eq!(data.prompts[0].text, "-1 to 5 scale");
    assert_eq!(data.prompts[0].notes, "@mention someone");
}

// export_prompts is a #[tauri::command] async fn (AppHandle + State<'_, Db>)
// whose unrecognized-format arm returns before ever touching either: but the
// command itself still cannot be invoked directly in a unit test without
// Tauri's mock runtime, which this project does not depend on, and the match
// is not factored into a function of its own. This asserts against the actual
// committed source instead of a re-typed copy of the logic: the fallback arm
// must keep returning the stable code the frontend keys off, never a raw
// string interpolated from the caller-supplied format (that reached the user
// unlocalized for anything but "csv"/"txt" before this fix). Scoped to the
// function's own body (not the whole file) so this cannot false-positive on
// an unrelated comment elsewhere that happens to mention the old shape.
#[test]
fn export_prompts_unsupported_format_uses_a_stable_error_code() {
    let src = production_sources();
    assert_eq!(src.matches("async fn export_prompts(").count(), 1, "one export_prompts command");
    let start = src
        .find("async fn export_prompts(")
        .expect("export_prompts exists in the crate sources");
    let end = start
        + src[start..]
            .find("\n// Minimal CSV reader")
            .expect("export_prompts is followed by the parse_csv section comment");
    let body = &src[start..end];
    let needle = "_ => return Err(\"unsupported-export-format\".to_string()),";
    assert!(
        body.contains(needle),
        "export_prompts' unsupported-format arm no longer returns the stable \"unsupported-export-format\" code verbatim"
    );
    // Narrower than "no format!( anywhere in the function": export_prompts
    // legitimately uses format!() to build the save-file name. Only the
    // error-building shape (a format! fed straight into Err(..)) is the bug.
    assert!(
        !body.contains("Err(format!("),
        "export_prompts must never build its error via string interpolation again (it must stay the stable, non-localized-text-free code)"
    );
}

#[test]
fn resolved_for_export_resolves_the_text_and_every_rotating_variant() {
    let remembered: HashMap<String, String> = [("name".to_string(), "Alex".to_string())].into_iter().collect();
    let mut p = test_prompt("p1");
    p.text = "Hi {?name}".to_string();
    p.variants = vec!["Bye {?name}".to_string(), "no placeholder here".to_string()];
    let resolved = resolved_for_export(&p, &remembered);
    assert_eq!(resolved.text, "Hi Alex");
    assert_eq!(resolved.variants, vec!["Bye Alex".to_string(), "no placeholder here".to_string()]);
    // The live prompt itself must never be mutated by an export/sync pass.
    assert_eq!(p.text, "Hi {?name}");
}

// An exported theme file never carries the internal id, so importing it on
// another install (or re-importing it on the same one) always creates a fresh
// theme instead of silently colliding with (or overwriting) an existing one.
#[test]
fn theme_export_roundtrips_without_leaking_the_internal_id() {
    let mut vars = HashMap::new();
    vars.insert("bg".to_string(), "#123456".to_string());
    vars.insert("accent".to_string(), "#abcdef".to_string());
    let theme = CustomTheme { id: "secret-internal-id".to_string(), name: "My theme".to_string(), base: "dark".to_string(), vars };
    let export = ThemeExport { name: theme.name.clone(), base: theme.base.clone(), vars: theme.vars.clone() };
    let json = serde_json::to_string_pretty(&export).unwrap();
    assert!(!json.contains("secret-internal-id"), "the export must not carry the internal id: {json}");
    let back: ThemeExport = serde_json::from_str(&json).unwrap();
    assert_eq!(back.name, theme.name);
    assert_eq!(back.base, theme.base);
    assert_eq!(back.vars, theme.vars);
}

// A copy at 00:30 local time (CET) is 23:30 UTC the day before: the "last used" date uses the
// same local day the daily rows are bucketed into.
#[test]
fn the_txt_export_dates_the_last_use_in_local_time() {
    let utc_2330 = 1_700_000_000 - 1_700_000_000 % 86_400 + 23 * 3600 + 1800;
    let entries = vec![StatsExportEntry { name: "Mail".into(), copies: 1, last_used: utc_2330 }];
    let utc = stats_to_txt(&entries, &[], &[], StatsTxtLabels::default(), 0);
    let cet = stats_to_txt(&entries, &[], &[], StatsTxtLabels::default(), 3600);
    assert!(utc.contains("2023-11-14"), "{utc}");
    assert!(cet.contains("2023-11-15"), "{cet}");
}
