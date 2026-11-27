use super::*;
use super::md_sync_multi_common::*;

// ---- line endings, names, cells, views ----

#[test]
fn multi_a_file_saved_with_windows_line_endings_imports_clean_and_stays_put() {
    let rig = Rig::new();
    let id = rig.a.add("Crlf", "first\nsecond");
    rig.settle();
    let path = rig.dir.join(format!("{id}.md"));
    let text = fs::read_to_string(&path).unwrap().replace('\n', "\r\n");
    fs::write(&path, text).unwrap();
    rig.settle();
    assert_eq!(rig.a.get(&id).unwrap().text, "first\nsecond");
    assert_eq!(rig.b.get(&id).unwrap().text, "first\nsecond");
    rig.assert_converged();
    assert!(rig.conflict_copies().is_empty(), "the converted file was taken for a conflicting edit");
}

#[test]
fn multi_a_hand_edit_saved_without_a_final_newline_is_imported() {
    let rig = Rig::new();
    let id = rig.a.add("Notepad", "before");
    rig.settle();
    let path = rig.dir.join(format!("{id}.md"));
    // Plain editors write the body exactly as typed, with no closing newline.
    let text = fs::read_to_string(&path).unwrap().replace("before", "typed in an editor");
    fs::write(&path, text.trim_end_matches('\n')).unwrap();
    rig.settle();
    assert_eq!(rig.a.get(&id).unwrap().text, "typed in an editor");
    assert_eq!(rig.b.get(&id).unwrap().text, "typed in an editor");
    rig.assert_converged();
    assert!(rig.conflict_copies().is_empty(), "the hand edit was taken for a conflicting edit");
}

#[cfg(windows)]
#[test]
fn multi_a_file_that_cannot_be_swapped_is_not_overwritten_in_place() {
    use std::os::windows::fs::OpenOptionsExt;
    let rig = Rig::new();
    let id = rig.a.add("Held open", "version one");
    rig.settle();
    let path = rig.dir.join(format!("{id}.md"));
    let before = fs::read(&path).unwrap();
    // A cloud client or a viewer holds the file open without letting it be replaced.
    let held = fs::OpenOptions::new().read(true).share_mode(1 | 2).open(&path).unwrap();
    rig.a.edit(&id, |p| p.text = "version two".into());
    let failed = rig.a.flush(&rig.dir);
    assert_eq!(fs::read(&path).unwrap(), before, "the file was rewritten in place");
    assert!(failed >= 1, "the refused write was not counted, so nobody retries it");
    drop(held);
    rig.settle();
    assert_eq!(rig.b.get(&id).unwrap().text, "version two");
    rig.assert_converged();
}

#[test]
fn multi_a_name_with_stray_spaces_does_not_split_into_two_views_or_two_names() {
    let rig = Rig::new();
    let id = rig.a.add("  Padded ", "body");
    rig.a.settings(|s| {
        let mut v = test_view("padded");
        v.name = "Work ".to_string();
        v.layouts.entry(grid_key(v.cols, v.rows)).or_default().insert(id.clone(), [2, 1]);
        s.views.push(v);
    });
    rig.settle();
    assert_eq!(views_named(&rig.a, "Work"), 1, "A grew a second view");
    assert_eq!(views_named(&rig.b, "Work"), 1, "B grew a second view");
    assert_eq!(rig.b.get(&id).unwrap().name, "Padded", "the file carries the name with its stray spaces");
    let file = fs::read_to_string(rig.dir.join(format!("{id}.md"))).unwrap();
    assert!(file.contains("name: Padded
"), "the file keeps stray spaces around the name: {file}");
    assert!(!file.contains("Work 
"), "the file keeps stray spaces around the view name: {file}");
}

#[test]
fn multi_a_cell_outside_the_smaller_grid_on_b_stays_where_a_put_it() {
    let mut rig = Rig::new();
    // B's first view is smaller than A's: the cell A picked does not exist there.
    rig.b.settings(|s| {
        s.views[0].cols = 3;
        s.views[0].rows = 3;
    });
    let id = rig.a.add("Far away", "text");
    rig.a.settings(|s| {
        let key = grid_key(s.views[0].cols, s.views[0].rows);
        s.views[0].layouts.entry(key).or_default().insert(id.clone(), [4, 3]);
        s.views[0].members.push(id.clone());
    });
    rig.settle();
    let on_b = local_cell_of(&rig.b, &id);
    assert_ne!(on_b, "4,3", "B cannot hold that cell");
    assert_eq!(cell_of(&rig.b, &id), "4,3", "B's file no longer says what A wrote");
    // B is closed and opened again: what it knew about the folder is gone, the library stays.
    rig.b.restart();
    rig.b.start(&rig.dir);
    // B edits the text: its write must not carry B's stand-in cell back to A.
    rig.b.edit(&id, |p| p.text = "text, edited on B".to_string());
    rig.settle();
    assert_eq!(rig.a.get(&id).unwrap().text, "text, edited on B");
    assert_eq!(cell_of(&rig.a, &id), "4,3", "A's tile was moved by B's write");
    assert_eq!(local_cell_of(&rig.b, &id), on_b, "B's own stand-in cell changed");
    let file = fs::read_to_string(rig.dir.join(format!("{id}.md"))).unwrap();
    assert!(file.contains("cell: 4,3\n"), "the file lost A's cell: {file}");
    assert!(file.contains("grid: 5x4\n"), "the file lost A's grid size: {file}");
    // Moving the tile on B is a real move and does travel.
    rig.b.settings(|s| {
        let key = grid_key(s.views[0].cols, s.views[0].rows);
        s.views[0].layouts.get_mut(&key).unwrap().insert(id.clone(), [2, 2]);
    });
    rig.b.edit(&id, |p| p.text = "moved on B".to_string());
    rig.settle();
    assert_eq!(cell_of(&rig.a, &id), "2,2", "a real move on B did not reach A");
}

#[test]
fn multi_a_renamed_view_is_renamed_on_the_other_side_not_added_again() {
    let mut rig = Rig::new();
    // The two first views have different ids, as on two real machines.
    rig.b.settings(|s| {
        s.views[0].id = "bmain".to_string();
        s.active_view = "bmain".to_string();
    });
    let id = rig.a.add("Tile", "text");
    put_in_view(&rig.a, "main", &id, [1, 1]);
    rig.settle();
    assert_eq!(view_names(&rig.b), vec!["Main".to_string()], "B grew a view on the first sync");
    // B is closed and opened again before the rename arrives.
    rig.b.restart();
    rig.b.start(&rig.dir);
    rig.a.settings(|s| s.views[0].name = "Job".to_string());
    rig.settle();
    assert_eq!(view_names(&rig.a), vec!["Job".to_string()], "A's views changed");
    assert_eq!(view_names(&rig.b), vec!["Job".to_string()], "the rename created a second view on B");
    assert_eq!(cell_of(&rig.b, &id), "1,1");
    rig.assert_converged();
}

#[test]
fn multi_a_view_made_on_a_is_renamed_on_b_after_it_was_created_there() {
    let mut rig = Rig::new();
    let mut fresh = test_view("fresh");
    fresh.name = "Fresh".to_string();
    rig.a.settings(|s| s.views.push(fresh));
    let id = rig.a.add("Tile", "text");
    put_in_view(&rig.a, "fresh", &id, [2, 0]);
    rig.settle();
    assert_eq!(view_names(&rig.b), vec!["Fresh".to_string(), "Main".to_string()]);
    rig.b.restart();
    rig.b.start(&rig.dir);
    rig.a.settings(|s| s.views.iter_mut().find(|v| v.id == "fresh").unwrap().name = "Fresher".to_string());
    rig.settle();
    assert_eq!(view_names(&rig.b), vec!["Fresher".to_string(), "Main".to_string()], "B kept the old name or added a view");
}

#[test]
fn multi_a_hand_typed_colour_that_is_not_a_hex_value_is_not_stored() {
    let rig = Rig::new();
    let id = rig.a.add("Tinted", "text");
    rig.a.edit(&id, |p| p.color = "#112233".into());
    rig.settle();
    let path = rig.dir.join(format!("{id}.md"));
    let file = fs::read_to_string(&path).unwrap();
    fs::write(&path, file.replace("color: #112233", "color: not-a-colour")).unwrap();
    rig.settle();
    assert_eq!(rig.a.get(&id).unwrap().color, "#112233");
    assert_eq!(rig.b.get(&id).unwrap().color, "#112233");
    let file = fs::read_to_string(&path).unwrap();
    fs::write(&path, file.replace("color: not-a-colour", "color: #ABCDEF")).unwrap();
    rig.settle();
    assert_eq!(rig.a.get(&id).unwrap().color, "#abcdef");
    assert_eq!(rig.b.get(&id).unwrap().color, "#abcdef");
    rig.assert_converged();
}
