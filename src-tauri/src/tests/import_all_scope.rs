use super::*;
use super::backup_import_common::*;
use super::prompts_voice_common::PICK_HISTORY_LOCK;

#[test]
fn import_all_data_scope_leaves_settings_untouched() {
    let mut store = Store {
        prompts: vec![test_prompt("live")],
        trash: Vec::new(),
        settings: Settings::default(),
        prompts_locked: true, // must be cleared once data is actually replaced
        search_index: Default::default(),
        written: Default::default(),
    };
    store.settings.ui_texts.insert("marker".into(), "LIVE".into());
    let mut backup_settings = Settings::default();
    backup_settings.ui_texts.insert("marker".into(), "BACKUP".into());
    let backup = Backup { prompts: vec![test_prompt("backed-up")], settings: backup_settings };

    let (count, dropped, pw_dropped) = apply_import(&mut store, backup, true, false, &[]);

    assert_eq!(store.prompts.len(), 1, "data scope must replace the prompts list");
    assert_eq!(store.prompts[0].id, "backed-up");
    assert_eq!(count, 1);
    assert_eq!(dropped, 0);
    assert!(!pw_dropped, "settings were never touched, so no backup password can have been dropped");
    assert!(!store.prompts_locked, "a full data import supersedes any decrypt lock");
    assert_eq!(
        store.settings.ui_texts.get("marker").map(String::as_str),
        Some("LIVE"),
        "data scope must never touch settings"
    );
}

// An import taken before a prompt was deleted brings it back as a live prompt: the trash must
// not keep a second entry with that id, or restoring it and deleting it again both collide.
#[test]
fn an_import_that_brings_back_a_trashed_prompt_drops_its_trash_entry() {
    let _pick = PICK_HISTORY_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut store = Store {
        prompts: vec![test_prompt("live")],
        trash: vec![test_prompt("back"), test_prompt("stays")],
        settings: Settings::default(),
        prompts_locked: false,
        search_index: Default::default(),
        written: Default::default(),
    };
    let backup = Backup { prompts: vec![test_prompt("back")], settings: Settings::default() };
    apply_import(&mut store, backup, true, false, &[]);
    let trash_ids: Vec<&str> = store.trash.iter().map(|p| p.id.as_str()).collect();
    assert_eq!(trash_ids, vec!["stays"], "only the entry that came back as a live prompt leaves the trash");

    // A settings-only import leaves prompts and trash as they are.
    let backup = Backup { prompts: vec![test_prompt("stays")], settings: Settings::default() };
    apply_import(&mut store, backup, false, true, &[]);
    assert_eq!(store.trash.len(), 1);
}

// A store already holding the same id in both lists (from such an import) still restores.
#[test]
fn restoring_a_trash_entry_whose_id_is_live_gives_it_a_new_id() {
    let migrated_settings = || {
        let mut s = Settings::default();
        s.migrate();
        s
    };
    let mut store = Store {
        prompts: vec![test_prompt("x")],
        trash: vec![test_prompt("x")],
        settings: migrated_settings(),
        prompts_locked: false,
        search_index: Default::default(),
        written: Default::default(),
    };
    restore_trashed_core(&mut store, "x", |st| {
        let mut ids: Vec<&str> = st.prompts.iter().map(|p| p.id.as_str()).collect();
        ids.sort();
        ids.dedup();
        ids.len() == st.prompts.len()
    })
    .expect("the restore must not collide with the live prompt");
    assert_eq!(store.prompts.len(), 2);
    assert!(store.trash.is_empty());

    // A failed write puts the entry back under its own id.
    let mut store = Store {
        prompts: vec![test_prompt("x")],
        trash: vec![test_prompt("x")],
        settings: migrated_settings(),
        prompts_locked: false,
        search_index: Default::default(),
        written: Default::default(),
    };
    assert!(restore_trashed_core(&mut store, "x", |_| false).is_err());
    assert_eq!(store.trash[0].id, "x");
    assert_eq!(store.prompts.len(), 1);
}

#[test]
fn import_all_settings_scope_leaves_data_untouched() {
    let _pick = PICK_HISTORY_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut store = Store {
        prompts: vec![test_prompt("live")],
        trash: Vec::new(),
        settings: Settings::default(),
        prompts_locked: false,
        search_index: Default::default(),
        written: Default::default(),
    };
    store.settings.ui_texts.insert("marker".into(), "LIVE".into());
    let mut backup_settings = Settings::default();
    backup_settings.ui_texts.insert("marker".into(), "BACKUP".into());
    backup_settings.ui_texts.insert(BACKUP_PW_KEY.into(), "foreign-pw".into());
    let backup = Backup { prompts: vec![test_prompt("backed-up")], settings: backup_settings };

    let (count, dropped, pw_dropped) = apply_import(&mut store, backup, false, true, &[]);

    assert_eq!(store.prompts.len(), 1, "settings scope must never touch prompts");
    assert_eq!(store.prompts[0].id, "live");
    assert_eq!(count, 1);
    assert_eq!(dropped, 0);
    assert!(pw_dropped, "the backup carried its own backup password, which must be reported as dropped");
    assert_eq!(
        store.settings.ui_texts.get("marker").map(String::as_str),
        Some("BACKUP"),
        "settings scope must apply the backup's settings"
    );
    assert!(
        !store.settings.ui_texts.contains_key(BACKUP_PW_KEY),
        "the foreign backup password must not survive - this machine had none to restore"
    );
}

// Finding 1 (security pass 348): a full backup restore used to overwrite
// the folder-authority settings outright, so a hostile backup file could
// point videoExportDir/recordingDir/screenshotDir/syncDir at any folder it
// liked and have export/cleanup/sync commands trust it from then on. This
// machine's own folders must survive a settings-scope import exactly like
// the backup password above.
#[test]
fn import_all_settings_scope_keeps_this_machines_own_folder_settings() {
    let _pick = PICK_HISTORY_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut store = Store {
        prompts: vec![test_prompt("live")],
        trash: Vec::new(),
        settings: Settings::default(),
        prompts_locked: false,
        search_index: Default::default(),
        written: Default::default(),
    };
    store.settings.ui_texts.insert("recordingDir".into(), "D:\\mine\\recordings".into());
    store.settings.ui_texts.insert("videoExportDir".into(), "D:\\mine\\exports".into());
    store.settings.ui_texts.insert("screenshotDir".into(), "D:\\mine\\shots".into());
    store.settings.ui_texts.insert("syncDir".into(), "D:\\mine\\sync".into());
    let mut backup_settings = Settings::default();
    backup_settings.ui_texts.insert("recordingDir".into(), "C:\\Windows\\System32".into());
    backup_settings.ui_texts.insert("videoExportDir".into(), "C:\\Windows\\System32".into());
    backup_settings.ui_texts.insert("screenshotDir".into(), "C:\\Windows\\System32".into());
    backup_settings.ui_texts.insert("syncDir".into(), "C:\\Windows\\System32".into());
    backup_settings.ui_texts.insert("marker".into(), "BACKUP".into());
    let backup = Backup { prompts: vec![test_prompt("backed-up")], settings: backup_settings };

    apply_import(&mut store, backup, false, true, &[]);

    assert_eq!(
        store.settings.ui_texts.get("marker").map(String::as_str),
        Some("BACKUP"),
        "an ordinary setting must still come from the backup"
    );
    for (key, own_value) in [
        ("recordingDir", "D:\\mine\\recordings"),
        ("videoExportDir", "D:\\mine\\exports"),
        ("screenshotDir", "D:\\mine\\shots"),
        ("syncDir", "D:\\mine\\sync"),
    ] {
        assert_eq!(
            store.settings.ui_texts.get(key).map(String::as_str),
            Some(own_value),
            "{key} must keep this machine's own folder, never the backup's",
        );
    }
}

// Finding 1 (security pass 348): set_ui_text is the generic string setter
// every ordinary expert-menu row uses: a folder-authority key must never
// be reachable through it, only through its own dedicated command.
#[test]
fn is_protected_folder_key_covers_every_folder_setting_and_nothing_else() {
    assert!(is_protected_folder_key("screenshotDir"));
    assert!(is_protected_folder_key("videoExportDir"));
    assert!(is_protected_folder_key("recordingDir"));
    assert!(is_protected_folder_key("syncDir"));
    assert!(!is_protected_folder_key("copyFont"), "an ordinary string setting must stay reachable");
    assert!(!is_protected_folder_key("dataDir"), "dataDir has its own separate command and storage, not a ui_texts key");
}

// The editor writes the last tool size and tool a moment after every change; those two rows
// are read by the editor alone, so they must not broadcast a settings change to the float windows.
#[test]
fn editor_only_text_rows_do_not_notify_the_float_windows() {
    assert!(!text_write_notifies("snipToolSizes"));
    assert!(!text_write_notifies("snipLastTool"));
    assert!(text_write_notifies("copyFont"), "an ordinary text setting still notifies");
    assert!(text_write_notifies("snipTextBack"), "only the two remembered-state rows are quiet");
}

#[test]
fn outside_settings_that_switch_ocr_index_off_erase_the_picture_text() {
    let _epoch = OCR_EPOCH_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut store = Store { prompts: vec![sync_test_prompt()], trash: Vec::new(), settings: Settings::default(), prompts_locked: false, search_index: Default::default(), written: Default::default() };
    store.prompts[0].image_text = "read from a picture".into();
    store.settings.ui_flags.insert("ocrIndex".into(), true);
    assert!(!clear_ocr_text_if_switched_off(true, &mut store), "still on: nothing to erase");
    assert!(!store.prompts[0].image_text.is_empty());
    store.settings.ui_flags.insert("ocrIndex".into(), false);
    assert!(!clear_ocr_text_if_switched_off(false, &mut store), "was already off: left alone");
    assert!(clear_ocr_text_if_switched_off(true, &mut store));
    assert!(store.prompts[0].image_text.is_empty());
}

#[test]
fn a_full_import_that_switches_ocr_index_off_erases_prompt_and_trash_text() {
    let _serial = SETTINGS_LOCK_TEST.lock().unwrap_or_else(|e| e.into_inner());
    let _pick = PICK_HISTORY_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let _epoch = OCR_EPOCH_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut store = Store { prompts: vec![sync_test_prompt()], trash: vec![sync_test_prompt()], settings: Settings::default(), prompts_locked: false, search_index: Default::default(), written: Default::default() };
    store.prompts[0].image_text = "live".into();
    store.trash[0].image_text = "trashed".into();
    store.settings.ui_flags.insert("ocrIndex".into(), true);
    let mut incoming = import_test_backup();
    incoming.prompts[0].image_text = "kept by data".into();
    let mut wrote_prompts = false;
    run_import(&mut store, incoming, false, true, &[], |_, prompts, _| {
        wrote_prompts = prompts;
        true
    })
    .unwrap();
    assert!(wrote_prompts, "cleared prompt rows must be persisted");
    assert!(store.prompts.iter().all(|p| p.image_text.is_empty()));
    assert!(store.trash.iter().all(|p| p.image_text.is_empty()));
    // A data-only import leaves the switch alone and the text with it.
    store.settings.ui_flags.insert("ocrIndex".into(), true);
    store.trash[0].image_text = "trashed".into();
    run_import(&mut store, import_test_backup(), true, false, &[], |_, _, _| true).unwrap();
    assert_eq!(store.trash[0].image_text, "trashed");
}

#[test]
fn the_generic_text_setter_refuses_every_row_with_a_dedicated_writer() {
    for k in ["remoteAllowedRanges", "remotePasswordHash", "backupPw", "secretVaultSalt", "secretVaultVerify", "secretVaultWrap", "secretVaultRecovery", "remoteTlsKey", "screenshotDir", "syncDir"] {
        assert!(is_generic_text_write_denied(k), "{k} must not be writable generically");
    }
    for k in ["recentSearches", "pinnedSearches", "varDefaults", "pickHistory"] {
        assert!(is_generic_text_write_denied(k), "{k} is app state with its own setter");
    }
    for k in ["copyFont", "palette", "librarySort", "globalSearchRecent"] {
        assert!(!is_generic_text_write_denied(k), "{k} stays reachable");
    }
}

// Finding 1 (security pass 348): a settings-only import file is untrusted
// (it could be a hostile file, not necessarily the user's own export) --
// its folder-authority rows must be dropped before the diff/apply ever see
// them, so neither preview nor apply can be talked into changing them.
#[test]
fn strip_denied_import_keys_removes_every_folder_setting_and_nothing_else() {
    let mut incoming = SettingsOnlyExport::default();
    incoming.ui_texts.insert("screenshotDir".into(), "C:\\evil".into());
    incoming.ui_texts.insert("videoExportDir".into(), "C:\\evil".into());
    incoming.ui_texts.insert("recordingDir".into(), "C:\\evil".into());
    incoming.ui_texts.insert("syncDir".into(), "C:\\evil".into());
    incoming.ui_texts.insert("copyFont".into(), "Consolas".into());

    strip_denied_import_keys(&mut incoming);

    for key in PROTECTED_FOLDER_KEYS {
        assert!(!incoming.ui_texts.contains_key(key), "{key} must be stripped from an incoming settings file");
    }
    assert_eq!(incoming.ui_texts.get("copyFont").map(String::as_str), Some("Consolas"), "an ordinary setting must survive untouched");
}

#[test]
fn imported_rows_never_keep_a_network_path() {
    let unc = "\\\\host.example\\share\\x.mp4".to_string();
    let verbatim = "\\\\?\\UNC\\host.example\\share\\x.png".to_string();
    assert!(is_network_path(&unc));
    assert!(is_network_path("//host.example/share/x.mp4"));
    assert!(is_network_path(&verbatim));
    assert!(!is_network_path("C:/Users/Public/example/clip.mp4"));
    assert!(!is_network_path(""));
    assert!(!is_network_path("assets/demo.png"));

    let mut store = Store { prompts: Vec::new(), trash: Vec::new(), settings: Settings::default(), prompts_locked: false, search_index: Default::default(), written: Default::default() };
    let item = ImportedPrompt {
        name: "Pack".to_string(),
        text: "body".to_string(),
        color: String::new(),
        font: String::new(),
        font_size: 0,
        file_path: unc.clone(),
        pdf_page: 0,
        icon_path: "//host.example/share/i.mp4".to_string(),
        caption: String::new(),
        caption_size: 0,
        show_image: false,
        copy_image: false,
        image: verbatim.clone(),
        tags: Vec::new(),
        notes: String::new(),
        variants: Vec::new(),
        rotate_mode: String::new(),
        favorite: false,
        secret: false,
    };
    // The cut links are counted (file, icon and image) so the import can say why a file is gone.
    let counted = crate::import_export::append_imported_counted(&mut store, vec![item], &[]);
    assert_eq!((counted.count, counted.network_links_removed), (1, 3));
    let p = &store.prompts[0];
    assert!(p.file_path.is_empty() && p.icon_path.is_empty() && p.image.is_empty());
    assert_eq!(p.name, "Pack", "the row itself stays");

    let mut hostile = test_prompt("h");
    hostile.file_path = unc;
    hostile.icon_path = "C:/ok/local.mp4".to_string();
    let backup = Backup { prompts: vec![hostile], settings: Settings::default() };
    apply_import(&mut store, backup, true, false, &[]);
    assert!(store.prompts[0].file_path.is_empty(), "a full backup is cleared too");
    assert_eq!(store.prompts[0].icon_path, "C:/ok/local.mp4");
}

#[test]
fn imported_prompt_colours_are_held_to_the_hex_rule() {
    let item = |color: &str| ImportedPrompt {
        name: format!("C{color}"),
        text: "body".to_string(),
        color: color.to_string(),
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
        tags: Vec::new(),
        notes: String::new(),
        variants: Vec::new(),
        rotate_mode: String::new(),
        favorite: false,
        secret: false,
    };
    let mut store = Store { prompts: Vec::new(), trash: Vec::new(), settings: Settings::default(), prompts_locked: false, search_index: Default::default(), written: Default::default() };
    let items = vec![item("red"), item("#fff"), item(" #A1B2C3 "), item("")];
    assert_eq!(append_imported_prompts(&mut store, items, &[]), 4);
    let colors: Vec<&str> = store.prompts.iter().map(|p| p.color.as_str()).collect();
    assert_eq!(colors, ["", "", "#a1b2c3", ""]);
}

#[test]
fn a_second_import_of_the_same_file_adds_nothing_even_when_import_cleaned_the_rows() {
    // A name with padding and a line break is stored cleaned, a share link is cut: the stored
    // rows no longer carry the raw values, yet a re-import must still see them as present.
    let item = || ImportedPrompt {
        name: "  Two\nlines  ".to_string(),
        text: "body".to_string(),
        color: String::new(),
        font: String::new(),
        font_size: 0,
        file_path: r"\\server\share\doc.pdf".to_string(),
        pdf_page: 0,
        icon_path: String::new(),
        caption: String::new(),
        caption_size: 0,
        show_image: false,
        copy_image: false,
        image: String::new(),
        tags: Vec::new(),
        notes: String::new(),
        variants: Vec::new(),
        rotate_mode: String::new(),
        favorite: false,
        secret: false,
    };
    let mut store = Store { prompts: Vec::new(), trash: Vec::new(), settings: Settings::default(), prompts_locked: false, search_index: Default::default(), written: Default::default() };
    assert_eq!(append_imported_prompts(&mut store, vec![item()], &[]), 1);
    assert_ne!(store.prompts[0].name, item().name, "the stored name is the cleaned one");
    assert!(store.prompts[0].file_path.is_empty(), "the share link is cut");
    assert_eq!(append_imported_prompts(&mut store, vec![item()], &[]), 0);
    assert_eq!(store.prompts.len(), 1);
}

#[test]
fn a_wiped_library_leaves_no_old_row_bytes_in_the_database_or_its_log() {
    let dir = std::env::temp_dir().join(format!("ps-wipe-scrub-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    let db = dir.join("data.db");
    let conn = Connection::open(&db).unwrap();
    conn.query_row("PRAGMA journal_mode=WAL", [], |_| Ok(())).unwrap();
    conn.execute_batch("CREATE TABLE prompts(id TEXT PRIMARY KEY, ord INTEGER NOT NULL, data TEXT NOT NULL);").unwrap();
    let marker = "ZQXJ-confidential-marker-ZQXJ";
    for i in 0..40 {
        conn.execute("INSERT INTO prompts VALUES (?1, ?1, ?2)", rusqlite::params![i, format!("{marker} {i}")]).unwrap();
    }
    conn.execute("DELETE FROM prompts", []).unwrap();
    let holds_marker = || {
        ["data.db", "data.db-wal"].iter().any(|n| {
            fs::read(dir.join(n)).map(|b| b.windows(marker.len()).any(|w| w == marker.as_bytes())).unwrap_or(false)
        })
    };
    assert!(holds_marker(), "the fixture must show the leftover first");
    assert!(scrub_freed_pages(&conn));
    assert!(!holds_marker(), "deleted rows must not survive in free pages or the log");
    drop(conn);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn the_remove_examples_count_skips_examples_already_deleted_by_hand() {
    let a = test_prompt("a");
    let b = test_prompt("b");
    let ids = vec!["a".to_string(), "b".to_string(), "gone".to_string()];
    let prompts = vec![a, b];
    assert_eq!(examples_pending_ids(&ids, &HashMap::new(), &prompts), vec!["a".to_string(), "b".to_string()]);
    // dismiss itself still sees the missing id, which is harmless there
    assert_eq!(examples_still_pristine(&ids, &HashMap::new(), &prompts).len(), 3);
}

#[test]
fn an_imported_name_is_trimmed_to_one_line_like_an_editor_save() {
    let mut store = Store { prompts: Vec::new(), trash: Vec::new(), settings: Settings::default(), prompts_locked: false, search_index: Default::default(), written: Default::default() };
    let item = ImportedPrompt {
        name: "  Work  Pack ".to_string(),
        text: "body".to_string(),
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
        tags: Vec::new(),
        notes: String::new(),
        variants: Vec::new(),
        rotate_mode: String::new(),
        favorite: false,
        secret: false,
    };
    assert_eq!(append_imported_prompts(&mut store, vec![item], &[]), 1);
    assert_eq!(store.prompts[0].name, crate::md_sync::sync_clean_name("  Work  Pack "));
    assert_eq!(store.prompts[0].name, store.prompts[0].name.trim());
}

// A full "data" import must actually delete the prompts it replaces ON DISK,
// not just in the in-memory list apply_import mutates directly. The two tests
// above only ever check store.prompts, which is always correct (apply_import
// assigns it outright) regardless of this bug: it takes a real write_rows
// round-trip through a DB to see whether the OLD rows a smaller import leaves
// behind actually get deleted, or silently survive to reappear after restart.
#[test]
fn import_all_data_scope_deletes_the_prompts_it_replaces_from_disk() {
    let mut conn = row_test_db();
    let mut written = WrittenRows::new();
    // "This process" genuinely loaded two prompts before the import: the exact
    // condition write_rows' delete guard requires to treat their disappearance
    // as a real, user-initiated removal rather than another instance's unseen work.
    let original = numbered_prompts(2);
    db_write_prompts(&mut conn, &original, &mut written).unwrap();
    assert_eq!(stored_rows(&conn, "prompts").len(), 2);

    let mut store = Store {
        prompts: original,
        trash: Vec::new(),
        settings: Settings::default(),
        prompts_locked: false,
        search_index: Default::default(),
        written: std::cell::RefCell::new(written),
    };
    // A one-prompt backup, with an id neither original prompt had.
    let backup = Backup { prompts: vec![test_prompt("imported-only")], settings: Settings::default() };
    apply_import(&mut store, backup, true, false, &[]);
    assert_eq!(store.prompts.len(), 1, "the in-memory list is always replaced outright");

    // The save import_all performs right after apply_import, using the SAME
    // store.written apply_import just (did not) clear.
    let mut written = store.written.into_inner();
    db_write_prompts(&mut conn, &store.prompts, &mut written).unwrap();

    let rows = stored_rows(&conn, "prompts");
    assert_eq!(rows.len(), 1, "the two replaced prompts must actually be deleted from disk, not just from memory");
    assert_eq!(rows[0].0, "imported-only");
}
