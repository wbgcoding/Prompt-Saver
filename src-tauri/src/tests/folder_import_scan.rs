use super::*;

// ---- Folder import ----

#[test]
fn scan_import_folder_turns_subfolders_into_tags_and_reads_only_md_and_txt() {
    let dir = std::env::temp_dir().join(format!("ps-import-folder-tags-{}", std::process::id()));
    let sub = dir.join("Work").join("Clients");
    fs::create_dir_all(&sub).unwrap();
    fs::write(sub.join("Note.txt"), b"Hello").unwrap();
    fs::write(dir.join("Top.md"), b"Top level").unwrap();
    fs::write(dir.join("ignored.jpg"), b"not text").unwrap();
    let (items, truncated) = scan_import_folder(&dir, 5, 500);
    assert!(!truncated);
    assert_eq!(items.len(), 2, "only the two text files count, never the image");
    let nested = items.iter().find(|i| i.name == "Note").unwrap();
    assert_eq!(nested.tags, vec!["Work".to_string(), "Clients".to_string()]);
    let top = items.iter().find(|i| i.name == "Top").unwrap();
    assert!(top.tags.is_empty());
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn split_folder_note_extracts_a_short_first_line_and_keeps_a_long_one_as_text() {
    let (text, note) = split_folder_note("Shopping list\nMilk\nEggs");
    assert_eq!(note, "Shopping list");
    assert_eq!(text, "Milk\nEggs");
    let long_first = "x".repeat(IMPORT_FOLDER_NOTE_MAX_CHARS + 1);
    let (text2, note2) = split_folder_note(&format!("{long_first}\nrest"));
    assert!(note2.is_empty());
    assert_eq!(text2, format!("{long_first}\nrest"));
    // A one-line file has no "rest" left to separate the note from.
    let (text3, note3) = split_folder_note("Just one line");
    assert!(note3.is_empty());
    assert_eq!(text3, "Just one line");
}

#[test]
fn import_folder_files_reads_a_rotation_separator_into_variants() {
    let dir = std::env::temp_dir().join(format!("ps-import-folder-rotate-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join("Greeting.txt"), format!("Hi{VARIANT_SEP}Hello{VARIANT_SEP}Hey")).unwrap();
    let content = read_import_folder_file(&dir.join("Greeting.txt")).unwrap();
    let (raw_text, variants) = split_variants(&content);
    let (text, note) = split_folder_note(&raw_text);
    assert!(note.is_empty());
    assert_eq!(text, "Hi");
    assert_eq!(variants, vec!["Hello".to_string(), "Hey".to_string()]);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn scan_import_folder_leaves_out_a_folder_past_the_depth_limit_entirely() {
    let dir = std::env::temp_dir().join(format!("ps-import-folder-depth-{}", std::process::id()));
    let deep = dir.join("a").join("b").join("c");
    fs::create_dir_all(&deep).unwrap();
    fs::write(dir.join("a").join("shallow.txt"), b"shallow").unwrap();
    fs::write(deep.join("deep.txt"), b"deep").unwrap();
    // depth 2 = the base folder plus one level of subfolders: "a" is
    // included, "a/b" is already past the limit and never descended into.
    let (items, _) = scan_import_folder(&dir, 2, 500);
    assert_eq!(items.len(), 1);
    assert_eq!(items[0].name, "shallow");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn scan_import_folder_stops_at_the_maximum_and_reports_truncation() {
    let dir = std::env::temp_dir().join(format!("ps-import-folder-max-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    for i in 0..5 {
        fs::write(dir.join(format!("n{i}.txt")), b"x").unwrap();
    }
    let (items, truncated) = scan_import_folder(&dir, 5, 3);
    assert_eq!(items.len(), 3);
    assert!(truncated);
    let (items2, truncated2) = scan_import_folder(&dir, 5, 5);
    assert_eq!(items2.len(), 5);
    assert!(!truncated2);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn scan_import_folder_marks_an_oversized_or_binary_file_unreadable_with_a_reason() {
    let dir = std::env::temp_dir().join(format!("ps-import-folder-oversize-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let huge = vec![b'a'; (MAX_IMPORT_FOLDER_FILE_BYTES + 1) as usize];
    fs::write(dir.join("huge.txt"), &huge).unwrap();
    fs::write(dir.join("bad.txt"), [0xff, 0xfe, 0x00]).unwrap();
    fs::write(dir.join("ok.txt"), b"fine").unwrap();
    let (items, _) = scan_import_folder(&dir, 5, 500);
    let huge_item = items.iter().find(|i| i.name == "huge").unwrap();
    assert!(!huge_item.readable);
    assert_eq!(huge_item.skip_reason, "too-large");
    let bad_item = items.iter().find(|i| i.name == "bad").unwrap();
    assert!(!bad_item.readable);
    assert_eq!(bad_item.skip_reason, "bad-encoding");
    let ok_item = items.iter().find(|i| i.name == "ok").unwrap();
    assert!(ok_item.readable);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn import_folder_files_appends_a_prompt_with_tags_note_and_variants() {
    let dir = std::env::temp_dir().join(format!("ps-import-folder-confirm-{}", std::process::id()));
    let sub = dir.join("Recipes");
    fs::create_dir_all(&sub).unwrap();
    fs::write(sub.join("Cake.txt"), format!("A short title\nFlour, sugar, eggs{VARIANT_SEP}Butter, sugar, eggs")).unwrap();
    let mut store = Store {
        prompts: Vec::new(),
        trash: Vec::new(),
        settings: Settings::default(),
        prompts_locked: false,
        search_index: Default::default(),
        written: Default::default(),
    };
    let path = sub.join("Cake.txt");
    let content = read_import_folder_file(&path).unwrap();
    let tags = import_folder_tags(&dir, &path);
    let (raw_text, variants) = split_variants(&content);
    let (text, note) = split_folder_note(&raw_text);
    let items = vec![ImportedPrompt {
        name: "Cake".to_string(),
        text,
        color: String::new(),
        font: String::new(),
        font_size: 0,
        file_path: String::new(),
        pdf_page: 0,
        icon_path: String::new(),
        caption: String::new(),
        caption_size: 0,
        show_image: false,
        copy_image: false,
        image: String::new(),
        tags,
        notes: note,
        variants,
        rotate_mode: String::new(),
        favorite: false,
        secret: false,
    }];
    let count = append_imported_prompts(&mut store, items, &[]);
    assert_eq!(count, 1);
    let p = &store.prompts[0];
    assert_eq!(p.tags, vec!["Recipes".to_string()]);
    assert_eq!(p.notes, "A short title");
    assert_eq!(p.text, "Flour, sugar, eggs");
    assert_eq!(p.variants, vec!["Butter, sugar, eggs".to_string()]);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn folder_import_skips_paths_that_leave_the_chosen_folder() {
    assert!(has_import_folder_ext(Path::new("sub/note.MD")));
    assert!(has_import_folder_ext(Path::new("note.txt")));
    assert!(!has_import_folder_ext(Path::new("config")));
    assert!(!has_import_folder_ext(Path::new("id_rsa.pub")));
    assert!(folder_rel_path_is_safe("note.md"));
    assert!(folder_rel_path_is_safe("sub/deeper/note.md"));
    assert!(!folder_rel_path_is_safe("../x.md"));
    assert!(!folder_rel_path_is_safe("sub/../../x.md"));
    assert!(!folder_rel_path_is_safe("C:\\Windows\\win.ini"));
    assert!(!folder_rel_path_is_safe("/etc/x.md"));
    assert!(!folder_rel_path_is_safe("\\\\server\\share\\x.md"));
    assert!(!folder_rel_path_is_safe(""));
}

#[test]
fn read_import_folder_file_drops_a_byte_order_mark() {
    let dir = std::env::temp_dir().join(format!("ps-import-folder-bom-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join("Bom.txt"), "\u{feff}Title\nBody text").unwrap();
    let content = read_import_folder_file(&dir.join("Bom.txt")).unwrap();
    assert_eq!(content, "Title\nBody text", "a BOM must not stick to the first line");
    let (text, note) = split_folder_note(&content);
    assert_eq!((text.as_str(), note.as_str()), ("Body text", "Title"));
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn csv_round_trip_keeps_text_that_starts_with_an_apostrophe_and_a_formula_char() {
    for text in ["'- quoted list", "'@user", "''=x", "=SUM(A1)", "-5", "'plain", "''plain", "plain"] {
        let rows = parse_csv(&csv_row(&[text, "b"]));
        assert_eq!(rows, vec![vec![text.to_string(), "b".to_string()]], "round trip of {text:?}");
    }
    // A file written before this rule guarded only real formula starts with one quote.
    assert_eq!(parse_csv("\"'=1+1\";\"'x\"")[0], vec!["=1+1".to_string(), "'x".to_string()]);
}
