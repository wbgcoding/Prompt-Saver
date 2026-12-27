use super::*;
use super::prompts_voice_common::*;

#[test]
fn record_pick_keeps_five_newest_and_skips_a_repeat() {
    let _serial = PICK_HISTORY_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    pick_history_list().lock().unwrap_or_else(|e| e.into_inner()).clear();
    for i in 1..=6u8 {
        record_pick([i, 0, 0], PICK_HISTORY_DEFAULT);
    }
    record_pick([6, 0, 0], PICK_HISTORY_DEFAULT); // the same colour twice in a row is not a new entry
    let hex = pick_history_hex();
    assert_eq!(hex.len(), PICK_HISTORY_DEFAULT);
    // Newest first, and the oldest ([1,0,0]) has fallen off the end.
    assert_eq!(hex[0], "#060000");
    assert_eq!(hex[PICK_HISTORY_DEFAULT - 1], "#020000");
    // Picking an earlier colour again puts it back on top as a fresh entry.
    record_pick([2, 0, 0], PICK_HISTORY_DEFAULT);
    assert_eq!(pick_history_hex()[0], "#020000");
}

#[test]
fn pick_history_persists_across_a_reload_and_respects_a_lowered_cap() {
    let _serial = PICK_HISTORY_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    pick_history_list().lock().unwrap_or_else(|e| e.into_inner()).clear();
    let mut s = Settings::default();
    record_pick([1, 0, 0], pick_history_max(&s));
    record_pick([2, 0, 0], pick_history_max(&s));
    s.state.insert("pickHistory".to_string(), serde_json::Value::String(pick_history_hex().join(",")));
    // Simulate a restart: clear the in-memory list, reload from the mirror.
    pick_history_list().lock().unwrap_or_else(|e| e.into_inner()).clear();
    load_pick_history(&s);
    assert_eq!(pick_history_hex(), vec!["#020000", "#010000"]);
    // Lowering the cap below the stored count trims on the next load.
    s.ui_values.insert("pickHistoryN".to_string(), 1.0);
    load_pick_history(&s);
    assert_eq!(pick_history_hex(), vec!["#020000"]);
    // 0 turns the feature off: the mirror is kept, but nothing loads back in.
    s.ui_values.insert("pickHistoryN".to_string(), 0.0);
    load_pick_history(&s);
    assert!(pick_history_hex().is_empty());
}

// The sync folder is a directory the USER picks, so it can hold their own
// documents. Only files carrying our frontmatter may ever be swept.
#[test]
fn sync_sweep_spares_documents_the_app_did_not_write() {
    let dir = std::env::temp_dir().join(format!("ps-sweep-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    let mine = dir.join("p_stale.md");
    let theirs = dir.join("My shopping list.md");
    let obsidian = dir.join("Reading list.md");
    let kept = dir.join("p_live.md");
    fs::write(&mine, prompt_to_md(&sync_test_prompt(), &SyncPlacement::default())).unwrap();
    fs::write(&theirs, "# Shopping\n\n- milk\n").unwrap();
    // Someone else's frontmatter is still not ours.
    fs::write(&obsidian, "---\ntitle: Books\ntags: reading\n---\n\n- Dune\n").unwrap();
    fs::write(&kept, prompt_to_md(&sync_test_prompt(), &SyncPlacement::default())).unwrap();
    fs::write(dir.join("AGENTS.md"), sync_agents_md()).unwrap();

    sync_known_note(&mine);
    sync_seen_record_own_write(&mine);
    sync_known_note(&theirs);
    sync_known_note(&obsidian);
    let mut wanted = std::collections::HashSet::new();
    wanted.insert("p_live.md".to_string());
    sync_sweep_orphans(&dir, &wanted);

    assert!(!mine.exists(), "an orphaned prompt file must go");
    assert!(theirs.exists(), "a document without our frontmatter must survive");
    assert!(obsidian.exists(), "someone else's frontmatter must survive");
    assert!(kept.exists(), "a live prompt's file must stay");
    assert!(dir.join("AGENTS.md").exists(), "the readme must stay");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn a_copy_restored_from_a_confidential_entry_is_confidential_and_sealed() {
    let key = [7u8; 32];
    let mut source = test_prompt("src");
    source.secret = true;
    let mut copy = build_restored_prompt(&source, "n", "plain body".to_string(), vec!["plain entry".to_string()], "");
    assert!(!copy.secret);
    seal_restored_prompt(&mut copy, &key);
    assert!(copy.secret);
    assert_ne!(copy.text, "plain body");
    assert_eq!(secret_decrypt(&copy.text, &key).unwrap(), "plain body");
    assert_eq!(secret_decrypt(&copy.variants[0], &key).unwrap(), "plain entry");
}

#[test]
fn result_parts_survive_the_sweep_even_when_old() {
    let dir = std::env::temp_dir().join(format!("ps-test-result-parts-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    let part = part_info(&dir, "rec-2026-01-01-00-00-00.mp4");
    let part_mic = dir.join("rec-2026-01-01-00-00-00.mic.wav");
    fs::write(&part_mic, b"mic").unwrap();
    let stray = dir.join("rec-2026-01-01-00-00-09.mp4");
    fs::write(&stray, b"video").unwrap();
    for f in [Path::new(&part.path), part_mic.as_path(), stray.as_path()] {
        backdate(f, STALE_TEMP_FILE_AGE + Duration::from_secs(60));
    }
    *REC_RESULT_PARTS.lock().unwrap() = vec![part.clone()];
    let protected = protected_take_paths();
    REC_RESULT_PARTS.lock().unwrap().clear();
    let empty = std::collections::HashSet::new();
    let (count, _) = sweep_stale_recordings_in(&dir, &empty, &protected, Duration::from_secs(60), None);
    assert_eq!(count, 1, "only the file that is no part of the open take goes");
    assert!(Path::new(&part.path).exists(), "an earlier part waiting in the result dialog stays");
    assert!(part_mic.exists(), "and so does its mic track");
    assert!(!stray.exists());
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn pending_result_file_survives_the_sweep_even_when_old() {
    let dir = std::env::temp_dir().join(format!("ps-test-pending-result-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    let shown = dir.join("rec-2026-01-01-00-00-00.mp4");
    let shown_keys = dir.join("rec-2026-01-01-00-00-00.keys.json");
    let other = dir.join("rec-2026-01-01-00-00-05.mp4");
    for f in [&shown, &shown_keys, &other] {
        fs::write(f, b"video").unwrap();
        backdate(f, STALE_TEMP_FILE_AGE + Duration::from_secs(60));
    }
    let serial = crate::tests::take_keep::SHOWN_TAKE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    show_pending_take(&dir, Some(shown.to_string_lossy().to_string()));
    let protected = protected_take_paths();
    show_pending_take(&dir, None);
    drop(serial);
    assert!(protected_take_paths().iter().all(|p| p != &shown), "closing the dialog releases the file");
    let empty = std::collections::HashSet::new();
    let (count, _) = sweep_stale_recordings_in(&dir, &empty, &protected, Duration::from_secs(60), None);
    assert_eq!(count, 1);
    assert!(shown.exists() && shown_keys.exists(), "the file an open dialog shows stays with its sidecar");
    assert!(!other.exists());
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn a_failed_settings_write_leaves_a_new_prompt_out_of_the_store_and_the_grid() {
    let mut store = paired_fixture();
    let before = serde_json::to_string(&store.settings).unwrap();
    let (rows, undone) = (std::cell::Cell::new(false), std::cell::Cell::new(false));
    let p = test_prompt("n1");
    let r = add_placed_prompt_core(&mut store, &p, paired_save(true, false, &rows, &undone));
    assert_eq!(r, Err("save-failed".to_string()));
    assert!(store.prompts.is_empty());
    assert_eq!(serde_json::to_string(&store.settings).unwrap(), before, "no cell, no member left behind");
    assert!(!rows.get(), "the prompt rows are not written when the settings write failed");
    // And when only the rows fail, the settings written first are taken back.
    let (rows, undone) = (std::cell::Cell::new(false), std::cell::Cell::new(false));
    let r = add_placed_prompt_core(&mut store, &p, paired_save(false, true, &rows, &undone));
    assert_eq!(r, Err("save-failed".to_string()));
    assert!(rows.get() && undone.get());
    assert!(store.prompts.is_empty());
    assert_eq!(serde_json::to_string(&store.settings).unwrap(), before);
    // Both writes landing keeps the prompt and its seat.
    let (rows, undone) = (std::cell::Cell::new(false), std::cell::Cell::new(false));
    add_placed_prompt_core(&mut store, &p, paired_save(false, false, &rows, &undone)).unwrap();
    assert_eq!(store.prompts.len(), 1);
    assert!(store.settings.active_view_mut().members.iter().any(|m| m == "n1"));
}

#[test]
fn a_failed_settings_write_keeps_a_deleted_prompt_in_the_library_with_its_placement() {
    let mut store = paired_fixture();
    let p = test_prompt("d1");
    let (rows, undone) = (std::cell::Cell::new(false), std::cell::Cell::new(false));
    add_placed_prompt_core(&mut store, &p, paired_save(false, false, &rows, &undone)).unwrap();
    store.settings.floating.insert("d1".into(), Pos { x: 1, y: 2, ..Default::default() });
    let before = serde_json::to_string(&store.settings).unwrap();
    let (rows, undone) = (std::cell::Cell::new(false), std::cell::Cell::new(false));
    let r = delete_prompt_core(&mut store, "d1", 9, paired_save(true, false, &rows, &undone));
    assert_eq!(r, Err("save-failed".to_string()));
    assert_eq!(store.prompts.len(), 1);
    assert!(store.trash.is_empty());
    assert_eq!(serde_json::to_string(&store.settings).unwrap(), before, "view, cell and pill still name the prompt");
    assert!(!rows.get());
    // The batch variant behaves the same.
    let ids = vec!["d1".to_string()];
    let r = delete_batch_core(&mut store, &ids, 9, paired_save(true, false, &rows, &undone));
    assert_eq!(r, Err("save-failed".to_string()));
    assert_eq!(store.prompts.len(), 1);
    assert!(store.trash.is_empty());
    assert_eq!(serde_json::to_string(&store.settings).unwrap(), before);
    // A pair that lands moves it to the trash.
    assert_eq!(delete_batch_core(&mut store, &ids, 9, paired_save(false, false, &rows, &undone)), Ok(true));
    assert!(store.prompts.is_empty() && store.trash.len() == 1);
}

#[test]
fn a_failed_settings_write_seeds_no_example_prompts() {
    let mut store = paired_fixture();
    let before = serde_json::to_string(&store.settings).unwrap();
    let (rows, undone) = (std::cell::Cell::new(false), std::cell::Cell::new(false));
    let created = vec![test_prompt("e1"), test_prompt("e2")];
    let r = seed_examples_core(&mut store, created.clone(), paired_save(true, false, &rows, &undone));
    assert_eq!(r.err(), Some("save-failed".to_string()));
    assert!(store.prompts.is_empty());
    assert!(!store.settings.examples_seeded);
    assert_eq!(serde_json::to_string(&store.settings).unwrap(), before);
    assert!(!rows.get(), "nothing reached the prompt table, so a retry cannot duplicate");
    let seeded = seed_examples_core(&mut store, created, paired_save(false, false, &rows, &undone)).unwrap();
    assert_eq!(seeded.len(), 2);
    assert!(store.settings.examples_seeded && store.prompts.len() == 2);
}

#[test]
fn the_import_confirm_step_spends_the_picked_file_grant_once() {
    let picked = std::env::temp_dir().join("import_grant_probe_once.json");
    let other = std::env::temp_dir().join("import_grant_probe_other.json");
    assert!(take_import_file_grant(&picked).is_err(), "never picked");
    grant_picked_dir(&picked, "importFile");
    assert!(take_import_file_grant(&other).is_err(), "another file is not covered");
    assert!(take_import_file_grant(&picked).is_ok());
    assert!(take_import_file_grant(&picked).is_err(), "a grant is spent once");
    assert!(take_import_file_grant(Path::new(r"\\host\share\x.json")).is_err());
}

#[test]
fn a_held_path_is_inside_the_store_whatever_its_casing() {
    let files = std::path::Path::new("C:/Data/App/files");
    assert!(path_is_inside("c:/data/app/FILES/a_b.png", files));
    assert!(path_is_inside(r"C:\Data\App\files\a_b.png", files));
    assert!(!path_is_inside("C:/Data/App/files-old/a.png", files));
    assert!(!path_is_inside("C:/Pics/a.png", files));
}

// The single instance is the rule; only the environment variable lifts it, and only with 1.
#[test]
fn several_instances_need_the_environment_variable_set_to_one() {
    use std::ffi::OsStr;
    assert!(!allow_multi_value(None), "unset keeps the single instance");
    assert!(!allow_multi_value(Some(OsStr::new(""))));
    assert!(!allow_multi_value(Some(OsStr::new("0"))));
    assert!(!allow_multi_value(Some(OsStr::new("true"))));
    assert!(allow_multi_value(Some(OsStr::new("1"))));
    // The real read: no other test touches this variable.
    // SAFETY: nothing else reads or writes it while this runs.
    unsafe { std::env::remove_var(ALLOW_MULTI_ENV) };
    assert!(!early_allow_multiple_instances());
    unsafe { std::env::set_var(ALLOW_MULTI_ENV, "1") };
    assert!(early_allow_multiple_instances());
    unsafe { std::env::remove_var(ALLOW_MULTI_ENV) };
    assert!(!early_allow_multiple_instances());
}

// The list is per thread in tests, so a parallel test that reloads the history cannot empty it
// under a reader.
#[test]
fn the_pick_history_of_one_test_thread_is_not_seen_by_another() {
    let _serial = PICK_HISTORY_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    record_pick([9, 0, 0], PICK_HISTORY_DEFAULT);
    assert!(pick_history_hex().contains(&"#090000".to_string()));
    let other = std::thread::spawn(|| {
        load_pick_history(&Settings::default());
        pick_history_hex()
    })
    .join()
    .unwrap();
    assert!(other.is_empty());
    assert!(pick_history_hex().contains(&"#090000".to_string()), "another thread's reload leaves it alone");
}
