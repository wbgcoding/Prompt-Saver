use super::*;
use super::md_sync_common::*;

// The checks below compare multi-line source text; a checkout with Windows line endings
// must read the same as one with Unix endings.
macro_rules! source {
    ($path:literal) => {
        include_str!($path).replace("\r\n", "\n")
    };
}

#[test]
fn sync_scan_keeps_the_records_of_other_folders() {
    let a = sync_tmp_dir("scan-a");
    let b = sync_tmp_dir("scan-b");
    let in_b = b.join("p1.md");
    fs::write(&in_b, "x").unwrap();
    sync_seen_record_own_write(&in_b);
    let gone = a.join("gone.md");
    sync_seen_lock().insert(sync_seen_key(&gone), SyncSeen { stamp: SyncStamp { mtime_ns: 1, len: 1 }, handled: true, hash: 0 });
    sync_scan_folder(&a).unwrap();
    assert!(sync_seen_lock().contains_key(&sync_seen_key(&in_b)), "another folder's record must survive a scan");
    assert!(!sync_seen_lock().contains_key(&sync_seen_key(&gone)), "a vanished file in the scanned folder is dropped");
    let _ = fs::remove_dir_all(&a);
    let _ = fs::remove_dir_all(&b);
}

#[test]
fn sync_same_dir_compares_by_identity_not_spelling() {
    let dir = sync_tmp_dir("same-dir");
    let name = dir.file_name().unwrap().to_string_lossy().to_uppercase();
    let shouting = dir.with_file_name(name);
    assert_ne!(dir, shouting, "a plain path compare (the old check) calls them different");
    assert!(sync_same_dir(&dir, &shouting), "the same folder in another letter case is the same folder");
    assert!(sync_same_dir(&dir, &dir.join(".")));
    let other = sync_tmp_dir("same-dir-other");
    assert!(!sync_same_dir(&dir, &other));
    assert!(sync_same_dir(&dir, &dir.join("inner")), "a folder inside the other counts too");
    assert!(
        sync_same_dir(&dir, &dir.with_file_name("ps-sync-no-such-folder-anywhere")),
        "a path that cannot be resolved is treated as maybe the same, so nothing gets deleted"
    );
    let _ = fs::remove_dir_all(&dir);
    let _ = fs::remove_dir_all(&other);
}

#[test]
fn sync_poll_takes_a_trashed_id_out_of_the_trash_instead_of_adding_a_second_row() {
    let mut trashed = sync_test_prompt();
    trashed.trashed_at = 5;
    let content = prompt_to_md(&trashed, &SyncPlacement::default());
    let mut store = sync_apply_store(Vec::new(), vec![trashed]);
    store.settings.views.push(super::hotkeys_common::test_view("v1"));
    store.settings.active_view = "v1".to_string();
    // The delete marker was seen here and is gone now: another machine restored the prompt.
    store.settings.sync_trash_marks.insert("p1".to_string(), sync_now_secs());
    let (changed, _) = sync_apply(&mut store, "p1", content, true);
    assert!(changed);
    assert_eq!(store.prompts.len(), 1, "the file brings the one prompt back, not a second row");
    assert!(store.trash.is_empty());
    assert_eq!(store.prompts[0].trashed_at, 0);
}

#[test]
fn sync_poll_leaves_a_trashed_prompt_alone_when_its_file_is_only_the_deletes_leftover() {
    let mut trashed = sync_test_prompt();
    trashed.trashed_at = 5;
    let content = prompt_to_md(&trashed, &SyncPlacement::default());
    let mut store = sync_apply_store(Vec::new(), vec![trashed]);
    let (changed, _) = sync_apply(&mut store, "p1", content.clone(), true);
    assert!(!changed, "an unchanged file with no sign of a restore must not undo a delete");
    assert!(store.prompts.is_empty());
    assert_eq!(store.trash.len(), 1);
    // A marker seen a long time ago that has gone since is expiry, not a restore.
    store.settings.sync_trash_marks.insert("p1".to_string(), sync_now_secs().saturating_sub(SYNC_TOMB_SECS + 10));
    let (changed, _) = sync_apply(&mut store, "p1", content, true);
    assert!(!changed);
    assert_eq!(store.trash.len(), 1);
}

#[test]
fn sync_poll_does_not_import_a_file_whose_id_is_a_confidential_entry_in_the_trash() {
    let mut trashed = sync_test_prompt();
    trashed.secret = true;
    let content = prompt_to_md(&trashed, &SyncPlacement::default());
    let mut store = sync_apply_store(Vec::new(), vec![trashed]);
    let (changed, _) = sync_apply(&mut store, "p1", content, true);
    assert!(!changed);
    assert!(store.prompts.is_empty(), "a confidential trash entry must not come back from a file");
    assert_eq!(store.trash.len(), 1);
}

#[test]
fn sync_poll_apply_reports_settings_changed_for_a_placement_only_file() {
    let p = sync_test_prompt();
    let mut settings = Settings::default();
    settings.views.push(test_view("v1"));
    let key = grid_key(settings.views[0].cols, settings.views[0].rows);
    settings.views[0].layouts.entry(key.clone()).or_default().insert("p1".into(), [0, 0]);
    let mut moved = settings.clone();
    moved.views[0].layouts.get_mut(&key).unwrap().insert("p1".into(), [2, 1]);
    let content = prompt_to_md(&p, &sync_placement_for(&p, &moved));
    let mut store = sync_apply_store(vec![p], Vec::new());
    store.settings = settings;
    let (changed, settings_changed) = sync_apply(&mut store, "p1", content, false);
    assert!(!changed, "a file that only moved the tile must not count as a changed prompt");
    assert!(settings_changed, "the flag the store-synced event keys on must be set for a moved tile");
    assert_eq!(store.settings.views[0].layouts[&key]["p1"], [2, 1]);
}

#[test]
fn sync_join_adopts_the_cell_and_colour_of_an_existing_grid_folder() {
    let p = sync_test_prompt();
    let mut settings = Settings::default();
    settings.views.push(test_view("v1"));
    settings.tile_folders.push({
        let mut f = test_tile_folder("f1", "v1", [0, 0], &["p1"]);
        f.name = "F".to_string();
        f
    });
    let grid = grid_key(settings.views[0].cols, settings.views[0].rows);
    let incoming_placement = SyncPlacement {
        view: "V1".into(),
        view_id: "v1".into(),
        grid,
        cell: "3,1".into(),
        tile_folder: "F".into(),
        tile_folder_color: "#ef4444".into(),
        float_folder: String::new(),
        float_removed: false,
    };
    let incoming = prompt_to_md(&p, &incoming_placement);
    let (_, fields_body) = parse_frontmatter(&incoming).unwrap();
    let _ = fields_body;
    let fields = parse_frontmatter(&incoming).unwrap().0;
    apply_md_placement(&mut settings, "p1", &fields);
    assert_eq!(settings.tile_folders.len(), 1);
    assert_eq!(settings.tile_folders[0].cell, [3, 1]);
    assert_eq!(settings.tile_folders[0].color, "#ef4444");
    assert_eq!(
        prompt_to_md(&p, &sync_placement_for(&p, &settings)),
        incoming,
        "after adopting, this machine writes exactly what it read, so the two stop rewriting each other"
    );
}

#[test]
fn sync_join_keeps_a_folders_cell_when_the_file_carries_none() {
    let mut settings = Settings::default();
    settings.views.push(test_view("v1"));
    settings.tile_folders.push({
        let mut f = test_tile_folder("f1", "v1", [2, 2], &["a"]);
        f.name = "F".to_string();
        f
    });
    assert!(sync_join_tile_folder(&mut settings, "b", "F", "", "v1", None));
    assert_eq!(settings.tile_folders[0].cell, [2, 2]);
}

#[test]
fn a_byte_order_mark_does_not_hide_an_edited_file() {
    let base = sync_test_prompt();
    let mut edited = sync_test_prompt();
    edited.text = "edited in an editor that adds a BOM".into();
    let content = format!("\u{feff}{}", prompt_to_md(&edited, &SyncPlacement::default()));
    let got = apply_md_to_prompt(&base, &content).expect("a BOM must not make the header unreadable");
    assert_eq!(got.text, edited.text);
}

#[test]
fn sync_decode_text_reads_utf8_bom_and_utf16_files() {
    let md = prompt_to_md(&sync_test_prompt(), &SyncPlacement::default());
    assert_eq!(sync_decode_text(md.clone().into_bytes()).as_deref(), Some(md.as_str()));
    let mut bom8 = vec![0xEF, 0xBB, 0xBF];
    bom8.extend_from_slice(md.as_bytes());
    assert_eq!(sync_decode_text(bom8).as_deref(), Some(md.as_str()));
    let mut le = vec![0xFF, 0xFE];
    le.extend(md.encode_utf16().flat_map(|u| u.to_le_bytes()));
    assert_eq!(sync_decode_text(le).as_deref(), Some(md.as_str()));
    let mut be = vec![0xFE, 0xFF];
    be.extend(md.encode_utf16().flat_map(|u| u.to_be_bytes()));
    assert_eq!(sync_decode_text(be).as_deref(), Some(md.as_str()));
    assert!(sync_decode_text(vec![0xFF, 0xFE, 0x41]).is_none(), "an odd UTF-16 length is not text");
    assert!(sync_decode_text(vec![0xC3, 0x28]).is_none());
}

#[test]
fn a_round_trip_keeps_multi_line_notes_and_a_trailing_newline() {
    let mut p = sync_test_prompt();
    p.notes = "a\nb\\c\r\nd".into();
    p.text = "abc\n".into();
    let back = apply_md_to_prompt(&p, &prompt_to_md(&p, &SyncPlacement::default())).unwrap();
    assert_eq!(back.notes, p.notes);
    assert_eq!(back.text, p.text);
    p.text = "one\n\n".into();
    p.variants = vec!["two".into()];
    let back = apply_md_to_prompt(&p, &prompt_to_md(&p, &SyncPlacement::default())).unwrap();
    assert_eq!(back.text, p.text);
    assert_eq!(back.variants, p.variants);
    // A note without a line break keeps its exact old form: no churn for files that round-tripped fine.
    let mut plain = sync_test_prompt();
    plain.notes = "C:\\new\\file is fine".into();
    let md = prompt_to_md(&plain, &SyncPlacement::default());
    assert!(!md.contains("notes_enc"), "{md}");
    assert_eq!(apply_md_to_prompt(&plain, &md).unwrap().notes, "C:\\new\\file is fine");
}

#[test]
fn sync_startup_seed_lets_the_next_write_sweep_a_plaintext_file_of_a_now_confidential_prompt() {
    let dir = sync_tmp_dir("secret-left-behind");
    let mut p = sync_test_prompt();
    fs::write(dir.join("p1.md"), prompt_to_md(&p, &SyncPlacement::default())).unwrap();
    let foreign = dir.join("p9.md");
    fs::write(&foreign, "just my own notes, no header").unwrap();
    // The prompt became confidential while sync was off; the file stayed behind.
    p.secret = true;
    sync_seed_seen(&dir, &[p.clone()], &Settings::default());
    sync_write_dir(&dir, &[p], &Settings::default());
    assert!(!dir.join("p1.md").exists(), "the plaintext copy of a confidential prompt must not survive");
    assert!(foreign.exists(), "a file that is not ours is never touched");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn a_synced_file_keeps_a_network_path_as_written() {
    let mut p = sync_blank_prompt("p1".into());
    p.file_path = String::new();
    let md = format!("---\nname: x\ncolor: \ntags: \nnotes: \nfile: {}\nicon: //nas/ps/i.png\n---\nbody\n", r"\\nas\ps\a.pdf");
    let out = apply_md_to_prompt(&p, &md).unwrap();
    assert_eq!(out.file_path, r"\\nas\ps\a.pdf");
    assert_eq!(out.icon_path, "//nas/ps/i.png");
    let src = source!("../md_sync_apply.rs");
    assert!(!src.contains("is_network_path"), "the sync reader no longer blanks a path");
}

#[test]
fn a_synced_file_keeps_the_paths_it_names() {
    let p = md_sync_common::sync_test_prompt();
    let md = prompt_to_md(&p, &SyncPlacement::default());
    assert!(md.contains("file: \n") && md.contains("icon: \n"), "the fixture writes empty media lines");
    let net = md.replace("file: \n", "file: \\\\host\\share\\x.mp4\n").replace("icon: \n", "icon: //host/share/i.png\n");
    let got = apply_md_to_prompt(&p, &net).expect("valid frontmatter");
    assert_eq!(got.file_path, r"\\host\share\x.mp4", "a network file path from the folder is kept as written");
    assert_eq!(got.icon_path, "//host/share/i.png", "a network icon path from the folder is kept as written");
    let local = md.replace("file: \n", "file: C:/clips/a.mp4\n").replace("icon: \n", "icon: C:/clips/i.png\n");
    let got = apply_md_to_prompt(&p, &local).unwrap();
    assert_eq!((got.file_path.as_str(), got.icon_path.as_str()), ("C:/clips/a.mp4", "C:/clips/i.png"));
}

#[test]
fn the_startup_seed_removes_a_plaintext_file_of_a_confidential_prompt_itself() {
    let dir = md_sync_common::sync_tmp_dir("seed-removes-secret");
    let mut p = md_sync_common::sync_test_prompt();
    std::fs::write(dir.join("p1.md"), prompt_to_md(&p, &SyncPlacement::default())).unwrap();
    let foreign = dir.join("p9.md");
    std::fs::write(&foreign, "just my own notes, no header").unwrap();
    p.secret = true;
    let mut other = md_sync_common::sync_test_prompt();
    other.id = "p9".into();
    other.secret = true;
    sync_seed_seen(&dir, &[p, other], &Settings::default());
    assert!(!dir.join("p1.md").exists(), "the seed itself removes our plaintext copy");
    assert!(foreign.exists(), "a file that is not ours is never touched");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn notes_keep_the_spaces_they_start_and_end_with_through_a_file() {
    for notes in ["  indented", "trailing  ", "line1\n  ", "\n  second line", " "] {
        let mut p = sync_blank_prompt("p1".to_string());
        p.name = "Name".to_string();
        p.notes = notes.to_string();
        let md = prompt_to_md(&p, &SyncPlacement::default());
        let back = apply_md_to_prompt(&sync_blank_prompt("p1".to_string()), &md).expect("our own file reads back");
        assert_eq!(back.notes, notes, "the note changed on its way through the file:{nl}{md}", nl = "\n");
    }
}

// A new file that names a known view under a new name but carries no usable cell renames the
// view and places nothing, so the prompt still needs a seat in the active view.
#[test]
fn a_new_file_that_only_renames_a_known_view_is_still_seated_in_the_active_view() {
    let mut settings = Settings::default();
    settings.views.push(test_view("v1"));
    settings.active_view = "v1".into();
    let fields = HashMap::from([
        ("view".to_string(), "Renamed".to_string()),
        ("view_id".to_string(), "v1".to_string()),
        ("cell".to_string(), "x".to_string()),
    ]);
    assert_eq!(apply_md_placement(&mut settings, "p1", &fields), (false, false, true));
    assert_eq!(settings.views[0].name, "Renamed");

    let p = sync_test_prompt();
    let placement = SyncPlacement { view: "Renamed".into(), view_id: "v1".into(), cell: "x".into(), ..SyncPlacement::default() };
    let content = prompt_to_md(&p, &placement);
    let mut store = sync_apply_store(Vec::new(), Vec::new());
    store.settings.views.push(test_view("v1"));
    store.settings.active_view = "v1".into();
    let (changed, settings_changed) = sync_apply(&mut store, "p1", content, true);
    assert!(changed && settings_changed);
    assert!(
        store.settings.views[0].layouts.values().any(|l| l.contains_key("p1")),
        "the new prompt landed in no view"
    );
}

#[test]
fn sync_poll_apply_keeps_a_new_prompt_of_a_full_view_in_a_view() {
    let p = sync_test_prompt();
    // The sender has the prompt on cell 0,0 of view v1.
    let mut sender = Settings::default();
    sender.views.push(test_view("v1"));
    let key = grid_key(sender.views[0].cols, sender.views[0].rows);
    sender.views[0].layouts.entry(key).or_default().insert("p1".into(), [0, 0]);
    let content = prompt_to_md(&p, &sync_placement_for(&p, &sender));
    // Here v1 is a single cell and another prompt already sits on it.
    let mut other = sync_test_prompt();
    other.id = "p2".into();
    let mut store = sync_apply_store(vec![other], Vec::new());
    let mut view = test_view("v1");
    view.cols = 1;
    view.rows = 1;
    let key = grid_key(view.cols, view.rows);
    view.layouts.entry(key).or_default().insert("p2".into(), [0, 0]);
    view.members.push("p2".into());
    store.settings.views.push(view);
    let (changed, _) = sync_apply(&mut store, "p1", content, true);
    assert!(changed);
    assert!(store.prompts.iter().any(|q| q.id == "p1"));
    assert!(
        store.settings.views.iter().any(|v| v.members.iter().any(|m| m == "p1")),
        "a new prompt that finds its view full must still belong to a view, or it never shows"
    );
}

// Listing a dead network share takes many seconds, and every command needs the store meanwhile.
#[test]
fn the_folder_of_an_owed_restore_is_listed_without_the_store_lock() {
    let src = source!("../md_sync_poll.rs");
    let body = &src[src.find("fn sync_settle_restore(").unwrap()..];
    let body = &body[..body.find("\n}\n").unwrap()];
    let listed = body.find("fs::read_dir(dir)").expect("the folder is asked first");
    let first_lock_ends = body.find("\n    };\n").unwrap();
    let second_lock = body.find("let mut store = store_lock();").unwrap();
    assert!(first_lock_ends < listed && listed < second_lock, "the listing sits between the two locks");
}
