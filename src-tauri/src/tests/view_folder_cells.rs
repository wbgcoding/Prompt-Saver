use super::*;

#[test]
fn taking_a_prompt_out_moves_the_occupant_instead_of_dropping_it() {
    let mut view = test_view("v");
    view.cols = 2;
    view.rows = 1;
    let key = grid_key(2, 1);
    view.layouts.entry(key.clone()).or_default().insert("occ".to_string(), [0, 0]);
    place_taken_out_member(&mut view, &[], "new", [0, 0]).unwrap();
    let layout = &view.layouts[&key];
    assert_eq!(layout.get("new"), Some(&[0, 0]));
    assert_eq!(layout.get("occ"), Some(&[1, 0]), "the occupant keeps a cell");
}

#[test]
fn the_last_folder_member_takes_the_folder_cell() {
    let mut view = test_view("v");
    view.cols = 3;
    view.rows = 1;
    let key = grid_key(3, 1);
    view.layouts.entry(key.clone()).or_default().insert("out".to_string(), [2, 0]);
    let folders = vec![test_tile_folder("f", "v", [1, 0], &["rest"])];
    let mut views = vec![view];
    settle_lone_folder_members(&mut views, &folders);
    assert_eq!(views[0].layouts[&key].get("rest"), Some(&[1, 0]));
}

#[test]
fn the_last_folder_member_stays_in_a_full_view() {
    let mut view = test_view("v");
    view.cols = 1;
    view.rows = 1;
    view.layouts.entry(grid_key(1, 1)).or_default().insert("a".to_string(), [0, 0]);
    view.members = vec!["a".to_string()];
    let folders = vec![test_tile_folder("f", "v", [0, 0], &["rest"])];
    let mut views = vec![view];
    settle_lone_folder_members(&mut views, &folders);
    assert_eq!(views[0].members, ["a", "rest"]);
    assert_eq!(views[0].layouts[&grid_key(1, 1)].len(), 1);
}

#[test]
fn the_last_folder_member_joins_the_view_member_list() {
    let mut view = test_view("v");
    view.cols = 3;
    view.rows = 1;
    view.members = vec!["other".to_string()];
    let folders = vec![test_tile_folder("f", "v", [1, 0], &["rest"])];
    let mut views = vec![view];
    settle_lone_folder_members(&mut views, &folders);
    assert!(views[0].members.contains(&"rest".to_string()), "the seated member must be listed");
    assert_eq!(views[0].members.iter().filter(|m| *m == "rest").count(), 1);
    settle_lone_folder_members(&mut views, &folders);
    assert_eq!(views[0].members.iter().filter(|m| *m == "rest").count(), 1, "no duplicate on a repeat");
}

#[test]
fn the_last_folder_member_moves_aside_when_its_cell_was_taken() {
    let mut view = test_view("v");
    view.cols = 3;
    view.rows = 1;
    let key = grid_key(3, 1);
    view.layouts.entry(key.clone()).or_default().insert("out".to_string(), [1, 0]);
    let folders = vec![test_tile_folder("f", "v", [1, 0], &["rest"])];
    let mut views = vec![view];
    settle_lone_folder_members(&mut views, &folders);
    assert_eq!(views[0].layouts[&key].get("rest"), Some(&[0, 0]));
}

#[test]
fn taking_a_prompt_out_is_refused_when_nowhere_is_free() {
    let mut view = test_view("v");
    view.cols = 2;
    view.rows = 1;
    let key = grid_key(2, 1);
    view.layouts.entry(key.clone()).or_default().insert("occ".to_string(), [0, 0]);
    // the second cell belongs to another folder
    assert!(place_taken_out_member(&mut view, &[[1, 0]], "new", [0, 0]).is_err());
    let layout = &view.layouts[&key];
    assert_eq!(layout.get("occ"), Some(&[0, 0]));
    assert!(layout.get("new").is_none());
}

#[test]
fn deleting_a_view_also_drops_its_grid_folders() {
    let mut settings = Settings {
        views: vec![test_view("a"), test_view("b")],
        active_view: "a".to_string(),
        ..Settings::default()
    };
    settings.tile_folders.push(TileFolder {
        id: "f".to_string(),
        name: String::new(),
        color: String::new(),
        view_id: "a".to_string(),
        cell: [0, 0],
        members: vec!["x".to_string(), "y".to_string()],
    });
    let prompt_ids = vec!["x".to_string(), "y".to_string()];
    remove_view_from_settings(&mut settings, "a", &prompt_ids).unwrap();
    assert!(settings.tile_folders.is_empty(), "the orphan folder must not linger");
    assert_eq!(settings.active_view, "b");
    assert!(remove_view_from_settings(&mut settings, "b", &prompt_ids).is_err());
}

#[test]
fn views_sharing_an_id_cannot_empty_the_list() {
    let mut settings = Settings {
        views: vec![test_view("a"), test_view("a"), test_view("b")],
        active_view: "a".to_string(),
        ..Settings::default()
    };
    settings.migrate();
    let ids: std::collections::HashSet<_> = settings.views.iter().map(|v| v.id.clone()).collect();
    assert_eq!(ids.len(), 3, "a later duplicate id must be replaced");
    assert_eq!(settings.views[0].id, "a");

    // Built by hand, past normalize: the guard alone must keep one view.
    let mut raw = Settings { views: vec![test_view("a"), test_view("a")], active_view: "a".to_string(), ..Settings::default() };
    assert!(remove_view_from_settings(&mut raw, "a", &[]).is_err());
    assert_eq!(raw.views.len(), 2);
}

#[test]
fn a_failed_settings_save_rolls_the_tag_rename_back_on_disk_too() {
    let mut p = test_prompt("p1");
    p.tags = vec!["Old".to_string()];
    let mut store = secret_test_store(vec![p]);
    let mut disk: Vec<Vec<String>> = Vec::new();
    let result = rename_tag_in_store(
        &mut store,
        "old",
        "New",
        &mut |st| {
            disk.push(st.prompts[0].tags.clone());
            true
        },
        &mut |_| false,
    );
    assert!(result.is_err());
    assert_eq!(store.prompts[0].tags, vec!["Old".to_string()]);
    assert_eq!(disk.last().unwrap(), &vec!["Old".to_string()], "the last write to disk is the original");
    assert_eq!(disk.len(), 2);
}

#[test]
fn renaming_the_archive_tag_moves_the_archive_name_and_rolls_back() {
    let mut p = test_prompt("p1");
    p.tags = vec!["Archive".to_string()];
    let mut store = secret_test_store(vec![p]);
    store.settings.ui_texts.insert("archiveTag".to_string(), "Archive".to_string());
    let failed = rename_tag_in_store(&mut store, "archive", "Old", &mut |_| true, &mut |_| false);
    assert!(failed.is_err());
    assert_eq!(store.settings.ui_texts.get("archiveTag").map(String::as_str), Some("Archive"));
    rename_tag_in_store(&mut store, "archive", "Old", &mut |_| true, &mut |_| true).unwrap();
    assert_eq!(store.settings.ui_texts.get("archiveTag").map(String::as_str), Some("Old"));
    // Another tag's rename leaves the archive name alone.
    rename_tag_in_store(&mut store, "other", "Else", &mut |_| true, &mut |_| true).unwrap();
    assert_eq!(store.settings.ui_texts.get("archiveTag").map(String::as_str), Some("Old"));
}

#[test]
fn a_failed_settings_save_rolls_the_tag_delete_back_on_disk_too() {
    let mut p = test_prompt("p1");
    p.tags = vec!["Old".to_string(), "Keep".to_string()];
    let mut store = secret_test_store(vec![p]);
    let mut disk: Vec<Vec<String>> = Vec::new();
    let result = delete_tag_in_store(
        &mut store,
        "old",
        &mut |st| {
            disk.push(st.prompts[0].tags.clone());
            true
        },
        &mut |_| false,
    );
    assert!(result.is_err());
    assert_eq!(store.prompts[0].tags, vec!["Old".to_string(), "Keep".to_string()]);
    assert_eq!(disk.last().unwrap(), &vec!["Old".to_string(), "Keep".to_string()]);
    assert_eq!(disk.len(), 2, "the delete and its undo were both written");

    // A clean run removes the tag and writes once.
    let mut writes = 0;
    delete_tag_in_store(&mut store, "old", &mut |_| { writes += 1; true }, &mut |_| true).unwrap();
    assert_eq!(store.prompts[0].tags, vec!["Keep".to_string()]);
    assert_eq!(writes, 1);
}

#[test]
fn a_view_colour_is_a_hex_value_or_nothing() {
    assert_eq!(clean_view_color(" #A1B2C3 "), "#a1b2c3");
    assert_eq!(clean_view_color(""), "");
    assert_eq!(clean_view_color("red"), "");
    assert_eq!(clean_view_color("#12345"), "");
}

#[test]
fn a_prompt_taken_out_of_a_folder_joins_the_views_member_list() {
    let mut view = test_view("v");
    view.cols = 2;
    view.rows = 1;
    assert!(!view.members.contains(&"new".to_string()));
    place_taken_out_member(&mut view, &[], "new", [0, 0]).unwrap();
    assert!(view.members.contains(&"new".to_string()), "a layout entry without a member would be dropped on the next resize");
    place_taken_out_member(&mut view, &[], "new", [1, 0]).unwrap();
    assert_eq!(view.members.iter().filter(|m| *m == "new").count(), 1);
}
