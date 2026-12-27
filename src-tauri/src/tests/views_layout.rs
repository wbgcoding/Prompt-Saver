use super::*;
use super::hotkeys_common::*;

#[test]
fn dissolving_a_folder_adds_members_the_view_did_not_list() {
    let mut view = test_view("v");
    view.members = vec!["a".to_string()];
    let members = vec!["a".to_string(), "b".to_string()];
    seat_dissolved_members(&mut view, &members, &[[0, 0]]);
    let layout = view.layouts.get(&grid_key(view.cols, view.rows)).expect("a layout");
    assert!(layout.contains_key("a") && layout.contains_key("b"));
    assert!(layout.values().all(|c| *c != [0, 0]), "another folder's cell stays free");
    assert_eq!(view.members, vec!["a".to_string(), "b".to_string()], "each member listed once");
}

#[test]
fn reorder_views_by_id_moves_a_view_to_a_new_position() {
    let views = vec![test_view("a"), test_view("b"), test_view("c")];
    // "c" moved to the front, same as dropping its tab before "a"'s.
    let order: Vec<String> = ["c", "a", "b"].iter().map(|s| s.to_string()).collect();
    let out = reorder_views_by_id(views, &order);
    let ids: Vec<&str> = out.iter().map(|v| v.id.as_str()).collect();
    assert_eq!(ids, ["c", "a", "b"]);
}

#[test]
fn reorder_views_by_id_keeps_a_view_missing_from_order() {
    // A stale caller that only named two of three views must still get all
    // three back: the third keeps its old relative place instead of vanishing.
    let views = vec![test_view("a"), test_view("b"), test_view("c")];
    let order: Vec<String> = ["c", "a"].iter().map(|s| s.to_string()).collect();
    let out = reorder_views_by_id(views, &order);
    let ids: Vec<&str> = out.iter().map(|v| v.id.as_str()).collect();
    assert_eq!(ids, ["c", "a", "b"], "the view left out of order must still be present");
}

#[test]
fn reorder_views_by_id_ignores_an_unknown_id_and_never_touches_members() {
    // A view's own data (its membership list here) rides along with it
    // untouched: reordering is a pure array shuffle, never a rebuild.
    let mut a = test_view("a");
    a.members = vec!["p1".to_string(), "p2".to_string()];
    let mut b = test_view("b");
    b.members = vec!["p3".to_string()];
    let views = vec![a, b];
    let order: Vec<String> = ["ghost", "b", "a"].iter().map(|s| s.to_string()).collect();
    let out = reorder_views_by_id(views, &order);
    let ids: Vec<&str> = out.iter().map(|v| v.id.as_str()).collect();
    assert_eq!(ids, ["b", "a"], "an id not among the views must be skipped, not inserted");
    assert_eq!(out[0].members, vec!["p3".to_string()]);
    assert_eq!(out[1].members, vec!["p1".to_string(), "p2".to_string()]);
}

#[test]
fn first_free_cell_skips_other_folder_cells() {
    // 3x1 grid, tile "a" on [0,0]: the plain scan would find [1,0] free.
    let mut view = test_view("v1");
    view.cols = 3;
    view.rows = 1;
    view.layouts.insert(
        grid_key(view.cols, view.rows),
        HashMap::from([("a".to_string(), [0, 0])]),
    );
    assert_eq!(first_free_cell(&view), Some([1, 0]));
    // A folder sits on [1,0] (outside view.layouts): the scan must skip it, or a
    // dissolved member handed that cell would save fine but never render.
    assert_eq!(first_free_cell_excluding(&view, &[[1, 0]]), Some([2, 0]));
    assert_eq!(first_free_cell_excluding(&view, &[[1, 0], [2, 0]]), None);
}

#[test]
fn place_ids_in_view_fills_free_cells_and_skips_already_placed_ids() {
    // 2x1 grid, "a" already on [0,0].
    let mut layout = HashMap::from([("a".to_string(), [0, 0])]);
    let ids: Vec<String> = vec!["a".to_string(), "b".to_string()];
    assert!(place_ids_in_view(
        &mut layout, &ids, 2, 1, &std::collections::HashSet::new(), &std::collections::HashSet::new()
    ));
    assert_eq!(layout.get("a"), Some(&[0, 0])); // untouched, was already placed
    assert_eq!(layout.get("b"), Some(&[1, 0]));
}

#[test]
fn place_ids_in_view_is_all_or_nothing_when_the_view_is_full() {
    // A batch that doesn't fully fit must place NOTHING, not a partial subset
    //: a caller that already removed these ids from their source view relies on
    // this to know the move truly failed.
    let mut layout = HashMap::from([("a".to_string(), [0, 0])]);
    let before = layout.clone();
    let ids: Vec<String> = vec!["b".to_string(), "c".to_string()]; // only 1 free cell for 2 ids
    assert!(!place_ids_in_view(
        &mut layout, &ids, 2, 1, &std::collections::HashSet::new(), &std::collections::HashSet::new()
    ));
    assert_eq!(layout, before);
}

#[test]
fn place_ids_in_view_counts_grid_folder_cells_as_occupied() {
    // A folder's cell lives outside `layout` (it is the folder's own `cell`
    // field, not a layout entry): without passing it as extra_occupied, addView could hand a
    // prompt the same cell a folder already sits on.
    let mut layout: HashMap<String, [u32; 2]> = HashMap::new();
    let folder_cells = std::collections::HashSet::from([(0u32, 0u32)]);
    let ids: Vec<String> = vec!["a".to_string()];
    assert!(place_ids_in_view(&mut layout, &ids, 2, 1, &folder_cells, &std::collections::HashSet::new()));
    assert_eq!(layout.get("a"), Some(&[1, 0])); // [0,0] was the folder's, must be skipped
}

#[test]
fn place_ids_in_view_skips_ids_already_placed_in_a_folder() {
    // "a" lives in a grid folder of this view: it needs no cell of its own
    // and must not eat the view's only free one, or a full target would
    // wrongly refuse a move that has nothing left to place.
    let mut layout: HashMap<String, [u32; 2]> = HashMap::new();
    let folder_cells = std::collections::HashSet::from([(0u32, 0u32)]); // the folder's own cell
    let folder_members = std::collections::HashSet::from(["a".to_string()]);
    let ids: Vec<String> = vec!["a".to_string()];
    assert!(place_ids_in_view(&mut layout, &ids, 1, 1, &folder_cells, &folder_members));
    assert!(layout.is_empty(), "a folder member must never get a layout entry of its own");
}

#[test]
fn place_ids_in_view_heals_a_stray_layout_entry_for_a_folder_member() {
    // Old data: "a" already sits in a folder AND still carries a leftover
    // layout entry from before it joined: that entry must be dropped, not
    // left behind occupying a cell the grid never shows as taken.
    let mut layout = HashMap::from([("a".to_string(), [1, 0])]);
    let folder_members = std::collections::HashSet::from(["a".to_string()]);
    let ids: Vec<String> = vec!["a".to_string()];
    assert!(place_ids_in_view(&mut layout, &ids, 2, 1, &std::collections::HashSet::new(), &folder_members));
    assert!(!layout.contains_key("a"), "the stray entry for a folder member must be removed");
}

#[test]
fn view_capacity_deficit_counts_only_the_ids_still_missing_a_cell() {
    // 2x1 grid, "a" already placed: one free cell, two new ids asked for.
    let layout = HashMap::from([("a".to_string(), [0, 0])]);
    let ids: Vec<String> = vec!["a".to_string(), "b".to_string(), "c".to_string()];
    // "a" is already there and doesn't count against the need.
    assert_eq!(
        view_capacity_deficit(
            &layout, &ids, 2, 1, &std::collections::HashSet::new(), &std::collections::HashSet::new()
        ),
        1
    );
    // A folder cell shrinks the free count the same way it does in place_ids_in_view.
    let folder_cells = std::collections::HashSet::from([(1u32, 0u32)]);
    let empty: HashMap<String, [u32; 2]> = HashMap::new();
    let one_id: Vec<String> = vec!["z".to_string()];
    assert_eq!(
        view_capacity_deficit(
            &empty, &one_id, 1, 1, &std::collections::HashSet::new(), &std::collections::HashSet::new()
        ),
        0
    );
    assert_eq!(
        view_capacity_deficit(
            &layout, &["b".to_string()], 2, 1, &folder_cells, &std::collections::HashSet::new()
        ),
        1
    );
}

#[test]
fn view_capacity_deficit_does_not_count_an_id_already_placed_in_a_folder() {
    // A 1x1 target whose only cell the folder itself occupies: the deficit
    // for an id already sitting in that folder must be 0, not 1, or a full
    // target would refuse a move that has nothing left to place.
    let empty: HashMap<String, [u32; 2]> = HashMap::new();
    let folder_cells = std::collections::HashSet::from([(0u32, 0u32)]);
    let folder_members = std::collections::HashSet::from(["a".to_string()]);
    assert_eq!(view_capacity_deficit(&empty, &["a".to_string()], 1, 1, &folder_cells, &folder_members), 0);
}

#[test]
fn strip_ids_from_view_drops_them_from_every_layout_size_and_from_members() {
    // A view resized at least once carries more than one layout entry ("2x1" from
    // an earlier size, "3x1" the current one): a member dropped from the view
    // must lose its cell in BOTH, not just the size it happens to sit in today.
    let mut view = test_view("v1");
    view.cols = 3;
    view.rows = 1;
    view.members = vec!["a".to_string(), "b".to_string()];
    view.layouts.insert("2x1".to_string(), HashMap::from([("a".to_string(), [0, 0])]));
    view.layouts.insert(
        "3x1".to_string(),
        HashMap::from([("a".to_string(), [0, 0]), ("b".to_string(), [1, 0])]),
    );
    strip_ids_from_view(&mut view, &["a".to_string()]);
    assert_eq!(view.members, vec!["b".to_string()]);
    assert!(!view.layouts["2x1"].contains_key("a"));
    assert!(!view.layouts["3x1"].contains_key("a"));
    assert_eq!(view.layouts["3x1"].get("b"), Some(&[1, 0])); // untouched
}

#[test]
fn moving_between_views_places_in_the_target_and_strips_the_source() {
    // Goes through batch_prompts's actual "moveView" core (apply_view_batch_action),
    // not place_ids_in_view/strip_ids_from_view called directly: a regression
    // in the core's save handling or its folder-membership accounting now fails
    // this test too, not just its own dedicated ones. Proves "moved" means gone
    // from one view, present in the other, and durably saved.
    let mut settings = Settings::default();
    let mut from_view = test_view("home");
    from_view.cols = 2;
    from_view.rows = 1;
    from_view.members = vec!["a".to_string()];
    from_view.layouts.insert(grid_key(2, 1), HashMap::from([("a".to_string(), [0, 0])]));
    let mut to_view = test_view("work");
    to_view.cols = 2;
    to_view.rows = 1;
    settings.views = vec![from_view, to_view];

    let ids: Vec<String> = vec!["a".to_string()];
    let mut saved = false;
    let result = apply_view_batch_action(&mut settings, "moveView", &ids, "work", "home", |_s| {
        saved = true;
        true
    });

    assert!(result.is_ok());
    assert!(saved, "a successful move must call through to save");
    assert!(settings.views[0].members.is_empty());
    assert!(!settings.views[0].layouts[&grid_key(2, 1)].contains_key("a"));
    assert_eq!(settings.views[1].members, vec!["a".to_string()]);
    assert_eq!(settings.views[1].layouts[&grid_key(2, 1)].get("a"), Some(&[0, 0]));
}

#[test]
fn moveview_action_treats_an_existing_folder_member_as_already_placed() {
    // Same folder-membership case as place_ids_in_view's own tests, run
    // through the real "moveView" core this time: a 1x1 target whose only
    // cell a folder occupies, moving in an id the folder already lists as
    // a member: must succeed (not view-full) and never grow a second
    // layout entry for it.
    let mut settings = Settings::default();
    let mut from_view = test_view("home");
    from_view.members = vec!["a".to_string()];
    let mut to_view = test_view("work");
    to_view.cols = 1;
    to_view.rows = 1;
    settings.views = vec![from_view, to_view];
    settings.tile_folders.push(TileFolder {
        id: "tf1".to_string(),
        name: "Drafts".to_string(),
        color: String::new(),
        view_id: "work".to_string(),
        cell: [0, 0],
        members: vec!["a".to_string()],
    });

    let ids: Vec<String> = vec!["a".to_string()];
    let result = apply_view_batch_action(&mut settings, "moveView", &ids, "work", "home", |_s| true);

    assert!(result.is_ok(), "a target whose only cell a folder occupies must not report view-full: {result:?}");
    assert!(settings.views[0].members.is_empty(), "the source view must lose the moved id");
    assert!(
        settings.views[1].layouts.values().all(|l| !l.contains_key("a")),
        "an id already placed via a folder must never also get a layout entry"
    );
}

#[test]
fn copying_into_a_view_never_touches_a_second_view() {
    // The "addView" (Ctrl-drop / copy) arm never calls strip_ids_from_view --
    // placing "a" into a target view must leave an unrelated view's own
    // members/layouts byte-for-byte unchanged, proving a copy really is one.
    let mut other_view = test_view("home");
    other_view.members = vec!["a".to_string()];
    other_view.layouts.insert(grid_key(2, 1), HashMap::from([("a".to_string(), [0, 0])]));
    let other_before = other_view.clone();

    let mut to_view = test_view("work");
    to_view.cols = 2;
    to_view.rows = 1;
    let ids: Vec<String> = vec!["a".to_string()];
    let mut settings = Settings { views: vec![other_view, to_view], ..Settings::default() };
    let result = apply_view_batch_action(&mut settings, "addView", &ids, "work", "home", |_s| true);
    assert!(result.is_ok(), "{result:?}");

    // The source view was never touched: View has no PartialEq of its own,
    // so the two fields a copy could plausibly disturb are compared directly.
    assert_eq!(settings.views[0].members, other_before.members);
    assert_eq!(settings.views[0].layouts, other_before.layouts);
    assert_eq!(settings.views[1].members, vec!["a".to_string()]);
    assert_eq!(settings.views[1].layouts[&grid_key(2, 1)].get("a"), Some(&[0, 0]));
}

#[test]
fn moveview_action_rolls_back_the_move_when_save_fails() {
    // A failed write must never leave the in-memory move standing: the disk
    // would show the old placement after a restart while the running app kept
    // showing the new one until then, exactly the drift 477 closes.
    let mut settings = Settings::default();
    let mut from_view = test_view("home");
    from_view.cols = 2;
    from_view.rows = 1;
    from_view.members = vec!["a".to_string()];
    from_view.layouts.insert(grid_key(2, 1), HashMap::from([("a".to_string(), [0, 0])]));
    let mut to_view = test_view("work");
    to_view.cols = 2;
    to_view.rows = 1;
    settings.views = vec![from_view, to_view];
    let before_from_members = settings.views[0].members.clone();
    let before_from_layouts = settings.views[0].layouts.clone();
    let before_to_members = settings.views[1].members.clone();
    let before_to_layouts = settings.views[1].layouts.clone();

    let ids: Vec<String> = vec!["a".to_string()];
    let result = apply_view_batch_action(&mut settings, "moveView", &ids, "work", "home", |_s| false);
    assert_eq!(result, Err("save-failed".to_string()));
    assert_eq!(settings.views[0].members, before_from_members, "the source view's members must be untouched");
    assert_eq!(settings.views[0].layouts, before_from_layouts, "the source view's layout must be untouched");
    assert_eq!(settings.views[1].members, before_to_members, "the target view's members must be untouched");
    assert_eq!(settings.views[1].layouts, before_to_layouts, "the target view's layout must be untouched");
}

#[test]
fn moveview_action_saves_and_keeps_the_move_when_the_write_succeeds() {
    let mut settings = Settings::default();
    let mut from_view = test_view("home");
    from_view.cols = 2;
    from_view.rows = 1;
    from_view.members = vec!["a".to_string()];
    from_view.layouts.insert(grid_key(2, 1), HashMap::from([("a".to_string(), [0, 0])]));
    let mut to_view = test_view("work");
    to_view.cols = 2;
    to_view.rows = 1;
    settings.views = vec![from_view, to_view];

    let ids: Vec<String> = vec!["a".to_string()];
    let mut saved = false;
    let result =
        apply_view_batch_action(&mut settings, "moveView", &ids, "work", "home", |_s| { saved = true; true });
    assert!(result.is_ok());
    assert!(saved, "a successful move must still call through to save");
    assert!(settings.views[0].members.is_empty());
    assert_eq!(settings.views[1].members, vec!["a".to_string()]);
}

// "home" and "notes" hold "a" (in "notes" inside a grid folder), "work" is the target.
fn settings_with_two_placements() -> Settings {
    let mut settings = Settings::default();
    let mut home = test_view("home");
    home.cols = 2;
    home.rows = 1;
    home.members = vec!["a".to_string()];
    home.layouts.insert(grid_key(2, 1), HashMap::from([("a".to_string(), [0, 0])]));
    let mut notes = test_view("notes");
    notes.cols = 2;
    notes.rows = 1;
    notes.members = vec!["a".to_string(), "b".to_string()];
    let mut work = test_view("work");
    work.cols = 2;
    work.rows = 1;
    settings.views = vec![home, notes, work];
    settings.tile_folders = vec![test_tile_folder("f", "notes", [0, 0], &["a", "b"])];
    settings
}

#[test]
fn a_move_without_a_source_takes_the_ids_out_of_every_other_view() {
    let ids = vec!["a".to_string()];
    let mut settings = settings_with_two_placements();
    apply_view_batch_action(&mut settings, "moveView", &ids, "work", "", |_s| true).unwrap();
    assert_eq!(settings.views[2].members, ["a"]);
    assert!(settings.views[0].members.is_empty());
    assert!(!settings.views[0].layouts[&grid_key(2, 1)].contains_key("a"));
    assert_eq!(settings.views[1].members, ["b"]);
    assert!(settings.tile_folders.is_empty(), "the folder left with one member dissolves");
}

#[test]
fn a_move_without_a_source_is_all_or_nothing() {
    let ids = vec!["a".to_string()];
    let mut settings = settings_with_two_placements();
    let result = apply_view_batch_action(&mut settings, "moveView", &ids, "work", "", |_s| false);
    assert_eq!(result, Err("save-failed".to_string()));
    assert_eq!(settings.views[0].members, ["a"]);
    assert_eq!(settings.views[0].layouts[&grid_key(2, 1)].get("a"), Some(&[0, 0]));
    assert_eq!(settings.views[1].members, ["a", "b"]);
    assert_eq!(settings.tile_folders[0].members, ["a", "b"]);
    assert!(settings.views[2].members.is_empty());

    let mut settings = settings_with_two_placements();
    settings.views[2].cols = 1;
    settings.views[2].layouts.insert(grid_key(1, 1), HashMap::from([("z".to_string(), [0, 0])]));
    let result = apply_view_batch_action(&mut settings, "moveView", &ids, "work", "", |_s| true);
    assert_eq!(result, Err("view-full:1".to_string()));
    assert_eq!(settings.views[0].members, ["a"]);
    assert_eq!(settings.views[1].members, ["a", "b"]);
    assert_eq!(settings.tile_folders.len(), 1);
}

#[test]
fn dissolving_a_folder_on_a_full_view_keeps_every_member_in_it() {
    let mut view = test_view("v");
    view.cols = 1;
    view.rows = 1;
    view.members = vec!["a".to_string()];
    view.layouts.insert(grid_key(1, 1), HashMap::from([("a".to_string(), [0, 0])]));
    seat_dissolved_members(&mut view, &["b".to_string(), "c".to_string()], &[]);
    assert_eq!(view.members, ["a", "b", "c"]);
    assert_eq!(view.layouts[&grid_key(1, 1)].len(), 1);
    assert_eq!(view.layouts[&grid_key(1, 1)].get("a"), Some(&[0, 0]));
}

#[test]
fn addview_action_rolls_back_the_placement_when_save_fails() {
    let mut settings = Settings::default();
    let mut view = test_view("work");
    view.cols = 2;
    view.rows = 1;
    settings.views = vec![view];
    let before_members = settings.views[0].members.clone();
    let before_layouts = settings.views[0].layouts.clone();

    let ids: Vec<String> = vec!["a".to_string()];
    let result = apply_view_batch_action(&mut settings, "addView", &ids, "work", "", |_s| false);
    assert_eq!(result, Err("save-failed".to_string()));
    assert_eq!(settings.views[0].members, before_members, "the view's members must be untouched");
    assert_eq!(settings.views[0].layouts, before_layouts, "the view's layout must be untouched");
}

// `members` decides who belongs to a view, `layouts` only where they
// sit. A grid resize must never add or drop a member.
#[test]
fn rebuild_view_layout_grows_and_restores_old_positions() {
    let mut view = test_view("v1");
    view.cols = 2;
    view.rows = 2;
    view.members = vec!["a".into(), "b".into(), "c".into(), "d".into()];
    view.layouts.insert(
        grid_key(2, 2),
        HashMap::from([
            ("a".to_string(), [0, 0]),
            ("b".to_string(), [1, 0]),
            ("c".to_string(), [0, 1]),
            ("d".to_string(), [1, 1]),
        ]),
    );
    view.cols = 3;
    view.rows = 3;
    rebuild_view_layout(&mut view, &std::collections::HashSet::new(), &std::collections::HashSet::new());
    let layout = view.layouts.get(&grid_key(3, 3)).unwrap();
    assert_eq!(layout.len(), 4);
    assert_eq!(layout.get("a"), Some(&[0, 0]));
    assert_eq!(layout.get("b"), Some(&[1, 0]));
    assert_eq!(layout.get("c"), Some(&[0, 1]));
    assert_eq!(layout.get("d"), Some(&[1, 1]));
}

#[test]
fn rebuild_view_layout_grows_a_view_with_no_saved_layout_at_all() {
    // A view that has never been saved at 2x2 still gets all four members
    // placed when it grows to 3x3 - nothing to "remember" is not an excuse
    // to leave anyone off the grid.
    let mut view = test_view("v1");
    view.cols = 3;
    view.rows = 3;
    view.members = vec!["a".into(), "b".into(), "c".into(), "d".into()];
    rebuild_view_layout(&mut view, &std::collections::HashSet::new(), &std::collections::HashSet::new());
    let layout = view.layouts.get(&grid_key(3, 3)).unwrap();
    assert_eq!(layout.len(), 4);
}

#[test]
fn rebuild_view_layout_never_skips_a_member_whose_remembered_cell_is_taken() {
    // "b" remembers [0,0] from a 1x2 layout; growing to 2x1 also wants to seat
    // "a" fresh, and "a" happens to land on [0,0] first. "b" must still get a
    // cell (the other free one), never be silently left off the grid - this is
    // the reported 2x2-to-3x3 loss, reduced to its smallest repro.
    let mut view = test_view("v1");
    view.cols = 1;
    view.rows = 2;
    view.members = vec!["a".into(), "b".into()];
    view.layouts.insert(grid_key(1, 2), HashMap::from([("b".to_string(), [0, 0])]));
    view.cols = 2;
    view.rows = 1;
    // Force "a" onto [0,0] first via an existing (stale) 2x1 layout entry, so
    // "b"'s remembered [0,0] is genuinely occupied by someone else.
    view.layouts.insert(grid_key(2, 1), HashMap::from([("a".to_string(), [0, 0])]));
    rebuild_view_layout(&mut view, &std::collections::HashSet::new(), &std::collections::HashSet::new());
    let layout = view.layouts.get(&grid_key(2, 1)).unwrap();
    assert_eq!(layout.len(), 2, "both members must have a cell, none dropped");
    assert_eq!(layout.get("a"), Some(&[0, 0]));
    assert_eq!(layout.get("b"), Some(&[1, 0]));
}

#[test]
fn rebuild_view_layout_shrink_keeps_membership_and_shows_overhang() {
    // 3x3 with nine members shrunk to 2x2: nobody loses membership, five have
    // no cell (overhang) instead of being dropped.
    let mut view = test_view("v1");
    view.cols = 3;
    view.rows = 3;
    let ids: Vec<String> = (0..9).map(|i| format!("p{i}")).collect();
    view.members = ids.clone();
    let mut full = HashMap::new();
    for (i, id) in ids.iter().enumerate() {
        full.insert(id.clone(), [(i % 3) as u32, (i / 3) as u32]);
    }
    view.layouts.insert(grid_key(3, 3), full);
    view.cols = 2;
    view.rows = 2;
    rebuild_view_layout(&mut view, &std::collections::HashSet::new(), &std::collections::HashSet::new());
    assert_eq!(view.members.len(), 9, "shrinking must never drop membership");
    let small = view.layouts.get(&grid_key(2, 2)).unwrap();
    assert_eq!(small.len(), 4, "only 4 cells exist, the other 5 are overhang");
    for id in &ids {
        if let Some(cell) = small.get(id) {
            assert!(cell[0] < 2 && cell[1] < 2);
        }
    }
    // Growing back to 3x3 restores exactly the old arrangement, untouched
    // the whole time under its own layouts key.
    view.cols = 3;
    view.rows = 3;
    rebuild_view_layout(&mut view, &std::collections::HashSet::new(), &std::collections::HashSet::new());
    let restored = view.layouts.get(&grid_key(3, 3)).unwrap();
    assert_eq!(restored.len(), 9);
    for (i, id) in ids.iter().enumerate() {
        assert_eq!(restored.get(id), Some(&[(i % 3) as u32, (i / 3) as u32]));
    }
}

#[test]
fn rebuild_view_layout_mixed_resize_does_not_fall_back_to_a_stale_layout() {
    // 2x3 has 6 members. A much older, incomplete 3x2 layout (only 2 of them)
    // is already on record from a previous visit at that size. Resizing to
    // 3x2 (one axis grows, the other shrinks) must top up the stale layout
    // from `members`, not just reuse it as-is and lose the other four.
    let mut view = test_view("v1");
    view.cols = 2;
    view.rows = 3;
    let ids: Vec<String> = (0..6).map(|i| format!("p{i}")).collect();
    view.members = ids.clone();
    view.layouts.insert(
        grid_key(3, 2),
        HashMap::from([("p0".to_string(), [0, 0]), ("p1".to_string(), [1, 0])]),
    );
    view.cols = 3;
    view.rows = 2;
    rebuild_view_layout(&mut view, &std::collections::HashSet::new(), &std::collections::HashSet::new());
    let layout = view.layouts.get(&grid_key(3, 2)).unwrap();
    assert_eq!(layout.len(), 6, "every member must be seated, not just the stale two");
}

#[test]
fn rebuild_view_layout_excludes_grid_folder_members_from_their_own_cell() {
    // A prompt living inside a grid folder is still a view member but must
    // never also get its own individual layout cell.
    let mut view = test_view("v1");
    view.cols = 2;
    view.rows = 2;
    view.members = vec!["a".into(), "b".into()];
    let folder_members = std::collections::HashSet::from(["a".to_string()]);
    let folder_cells = std::collections::HashSet::from([(0u32, 0u32)]);
    rebuild_view_layout(&mut view, &folder_cells, &folder_members);
    let layout = view.layouts.get(&grid_key(2, 2)).unwrap();
    assert!(!layout.contains_key("a"), "folder member must not get its own tile");
    assert_eq!(layout.get("b"), Some(&[1, 0]));
}

#[test]
fn a_refused_batch_leaves_no_empty_layout_behind() {
    // A 1x1 target whose only cell a folder holds: both actions answer view-full, and the
    // layout map created for the size check must not stay in the settings.
    for action in ["addView", "moveView"] {
        let mut settings = Settings::default();
        let mut from_view = test_view("home");
        from_view.members = vec!["a".to_string()];
        let mut to_view = test_view("work");
        to_view.cols = 1;
        to_view.rows = 1;
        settings.views = vec![from_view, to_view];
        settings.tile_folders.push(TileFolder {
            id: "tf1".to_string(),
            name: "Drafts".to_string(),
            color: String::new(),
            view_id: "work".to_string(),
            cell: [0, 0],
            members: vec!["z".to_string()],
        });
        let ids: Vec<String> = vec!["a".to_string()];
        let result = apply_view_batch_action(&mut settings, action, &ids, "work", "home", |_s| true);
        assert!(matches!(result, Err(ref e) if e.starts_with("view-full")), "{action}: {result:?}");
        assert!(settings.views[1].layouts.is_empty(), "{action}: the empty layout must be rolled back");
        assert!(settings.views[1].members.is_empty(), "{action}: no member may be added");
    }
}

#[test]
fn removing_from_a_view_strips_every_grid_size_and_adds_no_empty_layout() {
    let mut settings = Settings::default();
    let mut view = test_view("home");
    view.cols = 2;
    view.rows = 1;
    view.members = vec!["a".to_string(), "b".to_string()];
    view.layouts.insert(grid_key(3, 1), HashMap::from([("a".to_string(), [0, 0]), ("b".to_string(), [1, 0])]));
    settings.views = vec![view];

    let ids: Vec<String> = vec!["a".to_string()];
    let result = apply_view_batch_action(&mut settings, "removeView", &ids, "home", "", |_s| true);

    assert!(result.is_ok());
    let view = &settings.views[0];
    assert_eq!(view.members, vec!["b".to_string()]);
    assert!(!view.layouts[&grid_key(3, 1)].contains_key("a"));
    assert_eq!(view.layouts[&grid_key(3, 1)].get("b"), Some(&[1, 0]));
    assert!(!view.layouts.contains_key(&grid_key(2, 1)), "no empty layout for the current size");
}

#[test]
fn a_batch_view_add_keeps_only_ids_the_library_still_has() {
    let prompts = vec![test_prompt("a"), test_prompt("c")];
    let ids: Vec<String> = ["c", "gone", "a"].iter().map(|s| s.to_string()).collect();
    assert_eq!(known_prompt_ids(&prompts, &ids), ["c", "a"]);
    assert!(known_prompt_ids(&prompts, &[]).is_empty());
}

#[test]
fn rebuild_view_layout_moves_a_saved_tile_off_a_cell_a_folder_now_holds() {
    // The 3x3 layout was saved before a grid folder took cell (1,1) in this view; switching
    // back must not leave the tile under the folder, where nothing would draw it.
    let mut view = test_view("v1");
    view.cols = 3;
    view.rows = 3;
    view.members = vec!["y".into()];
    view.layouts.insert(grid_key(3, 3), HashMap::from([("y".to_string(), [1, 1])]));
    let folder_cells = std::collections::HashSet::from([(1u32, 1u32)]);
    rebuild_view_layout(&mut view, &folder_cells, &std::collections::HashSet::new());
    let cell = *view.layouts.get(&grid_key(3, 3)).unwrap().get("y").expect("the tile keeps a cell");
    assert_ne!(cell, [1, 1], "the folder's cell is not the tile's");
    assert!(!folder_cells.contains(&(cell[0], cell[1])));
}

// Two views, "home" (3x1) holding a grid folder on cell (1,0) with `members`, and an empty "work".
fn settings_with_grid_folder(members: &[&str]) -> Settings {
    let mut settings = Settings::default();
    let mut home = test_view("home");
    home.cols = 3;
    home.rows = 1;
    home.members = members.iter().map(|s| s.to_string()).collect();
    let mut work = test_view("work");
    work.cols = 3;
    work.rows = 1;
    settings.views = vec![home, work];
    settings.tile_folders = vec![test_tile_folder("f", "home", [1, 0], members)];
    settings
}

#[test]
fn removing_a_folder_member_from_a_view_takes_it_out_of_the_folder() {
    let ids = vec!["a".to_string()];
    let mut settings = settings_with_grid_folder(&["a", "b", "c"]);
    apply_view_batch_action(&mut settings, "removeView", &ids, "home", "", |_s| true).unwrap();
    assert_eq!(settings.tile_folders[0].members, ["b", "c"]);

    let mut settings = settings_with_grid_folder(&["a", "b"]);
    apply_view_batch_action(&mut settings, "removeView", &ids, "home", "", |_s| true).unwrap();
    assert!(settings.tile_folders.is_empty(), "a folder left with one member dissolves");
    assert_eq!(settings.views[0].layouts[&grid_key(3, 1)].get("b"), Some(&[1, 0]));
    assert_eq!(settings.views[0].members, ["b"]);
}

#[test]
fn moving_a_folder_member_to_another_view_takes_it_out_of_the_folder() {
    let ids = vec!["a".to_string()];
    let mut settings = settings_with_grid_folder(&["a", "b"]);
    apply_view_batch_action(&mut settings, "moveView", &ids, "work", "home", |_s| true).unwrap();
    assert!(settings.tile_folders.is_empty());
    assert_eq!(settings.views[0].members, ["b"]);
    assert_eq!(settings.views[1].members, ["a"]);
}

#[test]
fn a_failed_save_brings_the_folder_back_with_the_views() {
    let ids = vec!["a".to_string()];
    for action in ["removeView", "moveView"] {
        let mut settings = settings_with_grid_folder(&["a", "b"]);
        let target = if action == "moveView" { "work" } else { "home" };
        let mut emptied_before_save = false;
        let result = apply_view_batch_action(&mut settings, action, &ids, target, "home", |s| {
            emptied_before_save = s.tile_folders.is_empty();
            false
        });
        assert_eq!(result, Err("save-failed".to_string()));
        assert!(emptied_before_save, "{action}: the save carries the dissolved folder");
        assert_eq!(settings.tile_folders.len(), 1, "{action}");
        assert_eq!(settings.tile_folders[0].members, ["a", "b"], "{action}");
        assert!(settings.views[0].layouts.is_empty(), "{action}: no seated member may linger");
    }
}

#[test]
fn a_shrink_seats_every_remembered_member_before_the_ones_that_no_longer_fit() {
    let mut view = test_view("v1");
    view.cols = 3;
    view.rows = 2;
    view.members = vec!["d".into(), "a".into(), "b".into(), "c".into()];
    view.layouts.insert(
        grid_key(4, 2),
        HashMap::from([
            ("d".to_string(), [3, 0]),
            ("a".to_string(), [0, 0]),
            ("b".to_string(), [1, 0]),
            ("c".to_string(), [2, 0]),
        ]),
    );
    rebuild_view_layout_from(&mut view, Some(&grid_key(4, 2)), &std::collections::HashSet::new(), &std::collections::HashSet::new());
    let layout = &view.layouts[&grid_key(3, 2)];
    assert_eq!(layout.get("a"), Some(&[0, 0]));
    assert_eq!(layout.get("b"), Some(&[1, 0]));
    assert_eq!(layout.get("c"), Some(&[2, 0]));
    assert_eq!(layout.get("d"), Some(&[0, 1]));
}

#[test]
fn a_resize_to_a_new_size_follows_the_size_being_left() {
    for (left, cell) in [(grid_key(4, 4), [1u32, 1u32]), (grid_key(5, 5), [2, 2])] {
        // Fresh maps each round: their iteration order is random.
        for _ in 0..20 {
            let mut view = test_view("v1");
            view.cols = 3;
            view.rows = 3;
            view.members = vec!["a".into()];
            view.layouts.insert(grid_key(4, 4), HashMap::from([("a".to_string(), [1, 1])]));
            view.layouts.insert(grid_key(5, 5), HashMap::from([("a".to_string(), [2, 2])]));
            rebuild_view_layout_from(&mut view, Some(&left), &std::collections::HashSet::new(), &std::collections::HashSet::new());
            assert_eq!(view.layouts[&grid_key(3, 3)].get("a"), Some(&cell));
        }
    }
}
