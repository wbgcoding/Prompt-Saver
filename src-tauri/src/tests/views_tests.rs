use super::*;

#[test]
fn shrinking_a_grid_never_moves_a_folder_onto_one_that_still_fits() {
    // The folder that no longer fits comes FIRST in the list: it must not take the
    // cell the in-bounds one holds.
    let mut folders = vec![
        test_tile_folder("far", "v1", [5, 5], &["a", "b"]),
        test_tile_folder("near", "v1", [0, 0], &["c", "d"]),
        test_tile_folder("other-view", "v2", [9, 9], &["e", "f"]),
    ];
    fit_folders_to_grid(&mut folders, "v1", 3, 3);
    assert_eq!(folders[1].cell, [0, 0], "the folder that fits stays where it was");
    assert_eq!(folders[0].cell, [1, 0], "the moved one takes the first free cell");
    assert_eq!(folders[2].cell, [9, 9], "another view's folder is not touched");
}

#[test]
fn a_palette_change_recolours_views_and_grid_folders() {
    let mut settings = Settings::default();
    let mut view = test_view("v");
    view.color = "#111111".to_string();
    settings.views = vec![view];
    let mut old = test_tile_folder("old", "v", [0, 0], &["a", "b"]);
    old.color = "#111111".to_string();
    let mut other = test_tile_folder("other", "v", [1, 0], &["c", "d"]);
    other.color = "#333333".to_string();
    settings.tile_folders = vec![old, other];
    let map = HashMap::from([("#111111".to_string(), "#222222".to_string())]);
    assert!(remap_settings_colors(&mut settings, &map));
    assert_eq!(settings.views[0].color, "#222222");
    assert_eq!(settings.tile_folders[0].color, "#222222");
    assert_eq!(settings.tile_folders[1].color, "#333333");
    assert!(!remap_settings_colors(&mut settings, &map), "nothing left in the old hue");
}

#[test]
fn a_layout_lands_in_the_view_and_size_it_was_made_for() {
    let mut settings = Settings::default();
    let mut first = test_view("a");
    first.layouts.insert(grid_key(2, 2), HashMap::from([("p".to_string(), [0, 0])]));
    let mut second = test_view("b");
    second.layouts.insert(grid_key(2, 2), HashMap::from([("q".to_string(), [1, 1])]));
    settings.views = vec![first, second];
    settings.active_view = "b".to_string();
    let known = std::collections::HashSet::from(["p".to_string(), "q".to_string()]);
    let moved = HashMap::from([("p".to_string(), [1, 0])]);
    assert!(apply_layout(&mut settings, "a", 2, 2, moved.clone(), &known));
    assert_eq!(settings.views[0].layouts[&grid_key(2, 2)]["p"], [1, 0]);
    assert_eq!(settings.views[1].layouts[&grid_key(2, 2)], HashMap::from([("q".to_string(), [1, 1])]));
    assert!(settings.views[1].members.is_empty(), "the active view gets no member of another");
    assert!(!apply_layout(&mut settings, "gone", 2, 2, moved, &known));
}

#[test]
fn taking_a_prompt_out_never_drops_it_on_a_cell_a_folder_keeps() {
    let mut view = test_view("v");
    view.cols = 3;
    view.rows = 1;
    let folders = vec![
        test_tile_folder("origin", "v", [0, 0], &["x", "a", "b"]),
        test_tile_folder("other", "v", [1, 0], &["c", "d"]),
    ];
    let cells: Vec<[u32; 2]> = folders.iter().map(|f| f.cell).collect();
    // Onto another folder's cell, and onto the origin folder that keeps two members.
    assert_eq!(take_out_target_cell(&view, &folders, &cells, "x", [1, 0]), Ok([2, 0]));
    assert_eq!(take_out_target_cell(&view, &folders, &cells, "x", [0, 0]), Ok([2, 0]));
    // A free cell is used as asked.
    assert_eq!(take_out_target_cell(&view, &folders, &cells, "x", [2, 0]), Ok([2, 0]));
    // The origin folder that would dissolve may be dropped on (its last member is settled aside).
    let small = vec![test_tile_folder("origin", "v", [0, 0], &["x", "a"])];
    assert_eq!(take_out_target_cell(&view, &small, &[[0, 0]], "x", [0, 0]), Ok([0, 0]));
    // No free cell at all: refused.
    let mut full = test_view("v");
    full.cols = 2;
    full.rows = 1;
    let two = vec![
        test_tile_folder("origin", "v", [0, 0], &["x", "a", "b"]),
        test_tile_folder("other", "v", [1, 0], &["c", "d"]),
    ];
    let cells: Vec<[u32; 2]> = two.iter().map(|f| f.cell).collect();
    assert_eq!(take_out_target_cell(&full, &two, &cells, "x", [1, 0]), Err(()));
}

#[test]
fn a_prompt_placed_on_the_grid_becomes_a_view_member() {
    let mut view: View = serde_json::from_str(r#"{"id":"v","name":"V"}"#).expect("a minimal view");
    view.members = vec!["a".into()];
    let layout: HashMap<String, [u32; 2]> =
        [("a".to_string(), [0, 0]), ("b".to_string(), [1, 0]), ("gone".to_string(), [2, 0])].into_iter().collect();
    let known: std::collections::HashSet<String> = ["a", "b"].iter().map(|s| s.to_string()).collect();
    seat_layout_ids_as_members(&mut view, &layout, &known);
    assert_eq!(view.members, vec!["a".to_string(), "b".to_string()]);
}

#[test]
fn a_stale_layout_drops_the_ids_of_deleted_prompts() {
    let layout: HashMap<String, [u32; 2]> =
        [("a".to_string(), [0, 0]), ("gone".to_string(), [1, 0])].into_iter().collect();
    let known: std::collections::HashSet<String> = ["a".to_string()].into_iter().collect();
    let kept = layout_of_known(layout, &known);
    assert_eq!(kept.len(), 1);
    assert!(kept.contains_key("a"));
}

#[test]
fn renaming_a_tag_to_another_casing_recases_it() {
    let mut prompts = vec![test_prompt("a")];
    prompts[0].tags = vec!["css".to_string()];
    assert!(rename_tag_in(&mut prompts, "css", "CSS"));
    assert_eq!(prompts[0].tags, vec!["CSS".to_string()]);
}

// A refused new-folder save must not have pulled members out of their old folders first.
#[test]
fn a_refused_new_folder_save_leaves_the_existing_folders_untouched() {
    let mut settings = Settings { views: vec![test_view("v")], ..Settings::default() };
    settings.tile_folders = vec![test_tile_folder("old", "v", [0, 0], &["a", "b", "c"])];
    let ids: Vec<String> = ["a", "b", "c", "d"].iter().map(|s| s.to_string()).collect();
    let before = settings.tile_folders.clone();
    let members = || vec!["a".to_string(), "d".to_string()];
    let save = |s: &mut Settings, view: &str, members: Vec<String>| {
        apply_tile_folder_save(s, &ids, "", String::new(), String::new(), view.to_string(), [1, 0], members)
    };
    assert!(save(&mut settings, "ghost-view", members()).is_err());
    assert!(save(&mut settings, "v", vec!["a".to_string()]).is_err());
    assert_eq!(settings.tile_folders.len(), before.len());
    assert_eq!(settings.tile_folders[0].members, before[0].members, "no member was pulled out");
    // At the cap the new folder is refused too.
    let mut full = settings.clone();
    while full.tile_folders.len() < MAX_TILE_FOLDERS {
        full.tile_folders.push(test_tile_folder("filler", "v", [9, 9], &["z"]));
    }
    let n = full.tile_folders.len();
    assert!(save(&mut full, "v", members()).is_err());
    assert_eq!(full.tile_folders.len(), n);
    assert_eq!(full.tile_folders[0].members, before[0].members);
    // A valid save still moves the member out of its old folder.
    assert!(save(&mut settings, "v", members()).is_ok());
    assert!(!settings.tile_folders.iter().find(|f| f.id == "old").map(|f| f.members.contains(&"a".to_string())).unwrap_or(false));
}

// One prompt named twice is one member: no folder, and the tile keeps its cell.
#[test]
fn a_folder_of_one_prompt_named_twice_is_refused() {
    let mut settings = Settings { views: vec![test_view("v")], ..Settings::default() };
    let ids = vec!["a".to_string()];
    let key = grid_key(settings.views[0].cols, settings.views[0].rows);
    settings.views[0].members = ids.clone();
    settings.views[0].layouts.entry(key.clone()).or_default().insert("a".to_string(), [1, 1]);
    let members = vec!["a".to_string(), "a".to_string()];
    let saved = apply_tile_folder_save(&mut settings, &ids, "", String::new(), String::new(), "v".to_string(), [1, 1], members);
    assert!(saved.is_err());
    assert!(settings.tile_folders.is_empty());
    assert_eq!(settings.views[0].layouts[&key].get("a"), Some(&[1, 1]));
}

// A prompt pulled out of another view's folder is a tile of that view again, on a free cell.
#[test]
fn a_prompt_pulled_out_of_another_views_folder_gets_a_cell_there() {
    let mut settings = Settings { views: vec![test_view("v"), test_view("w")], ..Settings::default() };
    let ids: Vec<String> = ["a", "b", "c", "d"].iter().map(|s| s.to_string()).collect();
    let key = grid_key(settings.views[1].cols, settings.views[1].rows);
    settings.views[1].members = ids.clone();
    settings.views[1].layouts.entry(key.clone()).or_default().insert("d".to_string(), [0, 0]);
    settings.tile_folders = vec![test_tile_folder("other", "w", [1, 0], &["a", "b", "c"])];
    let members = vec!["a".to_string(), "d".to_string()];
    apply_tile_folder_save(&mut settings, &ids, "", String::new(), String::new(), "v".to_string(), [0, 0], members).unwrap();
    let cell = settings.views[1].layouts[&key].get("a").copied();
    assert!(cell.is_some_and(|c| c != [0, 0] && c != [1, 0]), "no free cell for the pulled prompt: {cell:?}");
}

#[test]
fn hot_path_commands_run_off_the_main_thread() {
    // Contrast: a sync command runs on the event-loop thread and freezes the
    // window while a backup holds the store. No red test exists for this (it
    // needs a live event loop), so the attribute itself is asserted.
    for (src, name) in [
        (include_str!("../logging.rs"), "log_error"),
        (include_str!("../settings_cmds.rs"), "get_settings"),
        (include_str!("../autostart.rs"), "set_always_on_top"),
        (include_str!("../theme.rs"), "current_theme"),
        (include_str!("../settings_cmds.rs"), "set_ui_value"),
        (include_str!("../views.rs"), "add_view"),
        (include_str!("../views.rs"), "remap_colors"),
        (include_str!("../views.rs"), "delete_view"),
        (include_str!("../views.rs"), "save_tile_folder"),
        (include_str!("../views.rs"), "take_out_of_tile_folder"),
        (include_str!("../views.rs"), "delete_tile_folder"),
        (include_str!("../theme.rs"), "save_custom_theme"),
        (include_str!("../theme.rs"), "delete_custom_theme"),
    ] {
        let at = src.find(&format!("fn {name}(")).expect(name);
        let head = &src[..at];
        let attr = head.rfind("#[tauri::command").expect(name);
        assert!(
            head[attr..].starts_with("#[tauri::command(async)]"),
            "{name} must be an async command"
        );
    }
}

// A change of view, cell or folder that is saved without writing the prompt files is undone at
// the next start: the files still name the old place and are read first.
#[test]
fn commands_that_move_a_tile_or_folder_also_write_the_sync_folder() {
    let views = include_str!("../views.rs").replace("\r\n", "\n");
    let folders = include_str!("../folders.rs").replace("\r\n", "\n");
    let floating = include_str!("../floating_sync.rs").replace("\r\n", "\n");
    let batch = include_str!("../prompts_batch.rs").replace("\r\n", "\n");
    let body = |src: &str, name: &str| -> String {
        let at = src.find(&format!("fn {name}(")).unwrap_or_else(|| panic!("fn {name} is missing"));
        let len = src[at..].find("\n}").expect("end of fn");
        src[at..at + len].to_string()
    };
    let helper = body(&views, "save_placement");
    assert!(helper.contains("save_settings(") && helper.contains("spawn_sync_write_all("), "{helper}");
    for (src, names) in [
        (&views, &["set_layout", "set_view_grid", "delete_view", "rename_view", "reorder_views",
            "save_tile_folder", "take_out_of_tile_folder", "delete_tile_folder"][..]),
        (&folders, &["float_folder_drop", "rename_float_folder", "dissolve_float_folder", "remove_folder_member"][..]),
        (&floating, &["toggle_floating"][..]),
    ] {
        for name in names {
            assert!(body(src, name).contains("save_placement(&app, "), "{name} does not write the sync folder");
        }
    }
    let mut arms = 0;
    for part in batch.split("apply_view_batch_action(").skip(1) {
        let arm = &part[..part.find('}').expect("end of the arm")];
        assert!(arm.contains("spawn_sync_write_all("), "a bulk view change does not write the sync folder: {arm}");
        arms += 1;
    }
    assert!(arms > 0, "the bulk view change is missing");
}

// Settings saved with the removed tag-colour field still load, and the next write drops it.
#[test]
fn old_settings_with_tag_colors_load_and_lose_the_field() {
    let loaded: Settings = serde_json::from_str(r##"{"tag_colors":{"work":"#3b82f6"},"theme":"dark"}"##).unwrap();
    assert_eq!(loaded.theme, "dark");
    let written = serde_json::to_string(&loaded).unwrap();
    assert!(!written.contains("tag_colors"), "the next settings write must not carry the old field");
}

fn rehash_test_images(count: usize, size: usize) -> Vec<Prompt> {
    (0..count)
        .map(|i| {
            let body: String = (0..size).map(|k| (b'A' + ((k * 7 + i * 13) % 26) as u8) as char).collect();
            Prompt { id: format!("rehash-cache-{i}"), image: format!("data:image/png;base64,{body}"), ..Prompt::default() }
        })
        .collect()
}

// The rehash tests share the process-wide image rev cache and some ids; one at a time.
static IMAGE_REVS_TEST_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

#[test]
fn get_state_rehash_is_cached() {
    let _serial = IMAGE_REVS_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut prompts = rehash_test_images(300, 300 * 1024);
    let t = std::time::Instant::now();
    let first = slim_prompts(&prompts, None);
    let first_time = t.elapsed();
    let t = std::time::Instant::now();
    let second = slim_prompts(&prompts, None);
    let second_time = t.elapsed();
    println!("rehash: first {first_time:?}, second {second_time:?}");
    for (p, s) in prompts.iter().zip(&first) {
        assert_eq!(s.image_rev, crate::text_hash(&p.image), "a cold cache keeps today's rev");
    }
    assert!(first.iter().zip(&second).all(|(a, b)| a.image_rev == b.image_rev));
    assert!(second_time * 10 < first_time, "second {second_time:?} must take under 10% of first {first_time:?}");

    prompts[7].image.push('A');
    let third = slim_prompts(&prompts, None);
    assert_ne!(third[7].image_rev, first[7].image_rev, "an appended char changes the rev");
    assert_eq!(third[7].image_rev, crate::text_hash(&prompts[7].image));
    for i in (0..300).filter(|i| *i != 7) {
        assert_eq!(third[i].image_rev, first[i].image_rev, "an untouched prompt keeps its rev");
    }
}

// A same-length edit that leaves both 4 KB ends untouched must still change the rev: the
// fingerprint samples strided windows across the whole string, the middle one included.
#[test]
fn a_same_length_edit_in_the_middle_of_an_image_changes_its_rev() {
    let _serial = IMAGE_REVS_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut prompts = rehash_test_images(1, 100_000);
    prompts[0].id = "rehash-middle-edit".to_string();
    let before = slim_prompts(&prompts, None)[0].image_rev;
    let mid = prompts[0].image.len() / 2;
    assert_eq!(prompts[0].image.len() % 2, 0);
    let old = prompts[0].image.as_bytes()[mid];
    let new = if old == b'A' { 'B' } else { 'A' };
    prompts[0].image.replace_range(mid..mid + 1, &new.to_string());
    let after = slim_prompts(&prompts, None)[0].image_rev;
    assert_eq!(after, crate::text_hash(&prompts[0].image));
    assert_ne!(after, before, "the stale thumbnail must not survive a middle edit");
}

#[test]
fn a_prompt_without_an_image_keeps_rev_zero_and_gone_prompts_leave_the_cache() {
    let _serial = IMAGE_REVS_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let prompts = rehash_test_images(3, 8 * 1024);
    let empty = Prompt { id: "rehash-cache-none".to_string(), ..Prompt::default() };
    assert_eq!(slim_prompts(std::slice::from_ref(&empty), None)[0].image_rev, 0);
    slim_prompts(&prompts, None);
    crate::settings_cmds::prune_image_revs(&prompts[..1]);
    assert!(crate::settings_cmds::image_rev_cached("rehash-cache-0"));
    assert!(!crate::settings_cmds::image_rev_cached("rehash-cache-2"));
}
