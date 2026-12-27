use super::*;
use super::tray_pills_common::*;

// ---- Tray quick menu ----

#[test]
fn importing_duplicate_prompt_ids_gives_each_one_its_own() {
    // `id` is the prompts table PRIMARY KEY: a duplicate made the whole rewrite
    // fail, and the failure went unnoticed, so the import "succeeded" and the old
    // prompts came back after a restart.
    let mut ps = sample_prompts();
    ps[1].id = ps[0].id.clone();
    ps.push({
        let mut p = ps[0].clone();
        p.id = String::new(); // a hand-written backup may leave it out entirely
        p
    });
    migrate_prompts(&mut ps);
    let ids: std::collections::HashSet<&str> = ps.iter().map(|p| p.id.as_str()).collect();
    assert_eq!(ids.len(), ps.len(), "every prompt must end up with a unique id");
    assert!(ps.iter().all(|p| !p.id.is_empty()), "no prompt may be left without an id");
}

#[test]
fn the_screenshot_switch_decides_the_capture_exclusion() {
    // A fresh profile stays protected; the retired "captureExclusion" row is dropped and no
    // longer decides anything.
    let mut had = Settings::default();
    had.ui_flags.insert("captureExclusion".into(), false);
    had.migrate();
    assert!(capture_excluded(&had));
    assert!(!had.ui_flags.contains_key("captureExclusion"), "the old key is retired");
    let mut fresh = Settings::default();
    fresh.migrate();
    assert!(capture_excluded(&fresh), "the protection is the shipped default");

    // The mapping the live toggle in set_ui_flag has to follow: allow = do NOT
    // exclude. Passing the flag straight to set_capture_exclusion inverts it.
    let mut on = Settings::default();
    on.ui_flags.insert(ALLOW_SCREENSHOT_KEY.into(), true);
    assert!(!capture_excluded(&on), "allowing screenshots must not exclude");
    let mut off = Settings::default();
    off.ui_flags.insert(ALLOW_SCREENSHOT_KEY.into(), false);
    assert!(capture_excluded(&off), "refusing screenshots must exclude");
}

#[test]
fn an_imported_view_cannot_exceed_the_grid_ceiling() {
    // A hand-edited backup used to be able to ask for a grid of u32::MAX cells,
    // which the renderer then tried to build: the window never painted again.
    let mut s = Settings {
        views: vec![test_view("v1"), test_view("v2")],
        ..Default::default()
    };
    s.views[0].cols = u32::MAX;
    s.views[0].rows = 999_999;
    s.views[1].cols = 0; // and the other direction: a grid with no cells at all
    s.views[1].rows = 0;
    s.migrate();
    assert_eq!(s.views[0].cols, GRID_MAX);
    assert_eq!(s.views[0].rows, GRID_MAX);
    assert_eq!(s.views[1].cols, GRID_MIN);
    assert_eq!(s.views[1].rows, GRID_MIN);
    // More views than the ceiling are cut, not carried.
    let mut s = Settings {
        views: (0..MAX_VIEWS + 20).map(|i| test_view(&format!("v{i}"))).collect(),
        ..Default::default()
    };
    s.migrate();
    assert_eq!(s.views.len(), MAX_VIEWS);
}

#[test]
fn a_drop_on_top_of_another_pill_merges() {
    // Dropped 30px away: overlapping and inside the default 40px radius.
    let dragged = pill_at(130.0, 100.0);
    let others = vec![("other".to_string(), pill_at(100.0, 100.0))];
    assert_eq!(merge_target(dragged, &others, 40.0), Some("other"));
}

#[test]
fn a_small_drag_never_merges() {
    // The pill moved four pixels and touches nothing else: the case that must
    // never turn a nudge into a folder.
    let others = vec![
        ("a".to_string(), pill_at(600.0, 100.0)),
        ("b".to_string(), pill_at(100.0, 400.0)),
    ];
    assert_eq!(merge_target(pill_at(104.0, 100.0), &others, 40.0), None);
    // And a pill that stayed exactly where it was matches nothing either.
    assert_eq!(merge_target(pill_at(100.0, 100.0), &others, 40.0), None);
}

#[test]
fn merge_needs_both_the_radius_and_a_real_overlap() {
    let target = pill_at(100.0, 100.0);
    let others = vec![("other".to_string(), target)];
    // Centre distance exactly on the radius still counts as a hit ...
    assert_eq!(merge_target(pill_at(140.0, 100.0), &others, 40.0), Some("other"));
    // ... one pixel further does not.
    assert_eq!(merge_target(pill_at(141.0, 100.0), &others, 40.0), None);
    // Overlapping but far apart at the centres (a long text pill whose end just
    // touches) is not a merge either.
    let wide = vec![("wide".to_string(), Rect { x: 0.0, y: 100.0, w: 260.0, h: 80.0 })];
    assert!(pill_at(250.0, 100.0).overlaps(&wide[0].1));
    assert_eq!(merge_target(pill_at(250.0, 100.0), &wide, 40.0), None);
    // Two small pills close enough by centre distance but with a gap between them:
    // near is not on top of, so nothing merges.
    let small = Rect { x: 100.0, y: 100.0, w: 10.0, h: 10.0 };
    let apart = vec![("apart".to_string(), Rect { x: 130.0, y: 100.0, w: 10.0, h: 10.0 })];
    assert!(!small.overlaps(&apart[0].1));
    assert_eq!(merge_target(small, &apart, 40.0), None);
}

#[test]
fn the_nearest_pill_wins_a_crowded_drop() {
    let dragged = pill_at(100.0, 100.0);
    let others = vec![
        ("far".to_string(), pill_at(130.0, 100.0)),
        ("near".to_string(), pill_at(110.0, 100.0)),
        ("out".to_string(), pill_at(400.0, 100.0)),
    ];
    assert_eq!(merge_target(dragged, &others, 40.0), Some("near"));
}

#[test]
fn folder_invariants_are_restored_and_idempotent() {
    let known = ids(&["a", "b", "c", "d", "e"]);
    let mut folders = vec![
        folder_of("f1", &["a", "gone", "b"]),
        folder_of("f2", &["b", "c", "d"]), // b already belongs to f1
        folder_of("f3", &["e"]),           // a single member is not a folder
        folder_of("f4", &["ghost", "phantom"]),
    ];
    normalize_float_folders(&mut folders, &known);
    assert_eq!(folders.len(), 2);
    assert_eq!(folders[0].members, ids(&["a", "b"]));
    assert_eq!(folders[1].id, "f2");
    assert_eq!(folders[1].members, ids(&["c", "d"]));
    // Running it again changes nothing.
    let before: Vec<Vec<String>> = folders.iter().map(|f| f.members.clone()).collect();
    normalize_float_folders(&mut folders, &known);
    let after: Vec<Vec<String>> = folders.iter().map(|f| f.members.clone()).collect();
    assert_eq!(before, after);
}

#[test]
fn a_prompt_lives_in_at_most_one_folder() {
    let known = ids(&["a", "b", "c"]);
    let mut folders = vec![folder_of("f1", &["a", "b"]), folder_of("f2", &["a", "c"])];
    normalize_float_folders(&mut folders, &known);
    assert_eq!(folders[0].members, vec!["a", "b"]);
    // f2 lost the duplicate and is down to one member, so it dissolves.
    assert_eq!(folders.len(), 1);
}

#[test]
fn a_broken_folder_scale_is_clamped() {
    let known = ids(&["a", "b"]);
    let mut folders = vec![folder_of("f1", &["a", "b"])];
    folders[0].scale = f64::NAN;
    normalize_float_folders(&mut folders, &known);
    assert_eq!(folders[0].scale, 1.0);
    folders[0].scale = 99.0;
    normalize_float_folders(&mut folders, &known);
    assert_eq!(folders[0].scale, 3.0);
}

#[test]
fn deleting_a_prompt_purges_it_from_its_folder() {
    let mut settings = Settings::default();
    settings.ui_flags.insert("folders".into(), true);
    settings.float_folders = vec![folder_of("f1", &["a", "b", "c"]), folder_of("f2", &["d", "e"])];
    // delete_prompt needs an AppHandle, so exercise the same steps it performs.
    let mut alive = ids(&["a", "b", "c", "d", "e"]);
    alive.retain(|p| p != "c");
    normalize_float_folders(&mut settings.float_folders, &alive);
    assert_eq!(settings.float_folders[0].members, vec!["a", "b"]);
    // Losing a second member leaves one behind, so that folder dissolves and its
    // pill goes back to the free position it never gave up.
    alive.retain(|p| p != "d");
    normalize_float_folders(&mut settings.float_folders, &alive);
    assert_eq!(settings.float_folders.len(), 1);
    assert_eq!(settings.float_folders[0].id, "f1");
}

#[test]
fn the_window_plan_follows_the_feature_flag() {
    let mut settings = Settings::default();
    for id in ["a", "b", "c"] {
        settings.floating.insert(id.to_string(), Pos { x: 0, y: 0, ..Default::default() });
    }
    settings.float_folders = vec![folder_of("f1", &["a", "b"])];
    let known = ids(&["a", "b", "c"]);

    // On (the shipped default): the members lose their own window, the folder
    // gets one.
    let (pills, folders) = float_window_plan(&settings, &known);
    assert_eq!(pills, ids(&["c"]));
    assert_eq!(folders, ids(&["f1"]));

    // Off: every member is a plain pill again, no folder; switching the feature
    // off must put every pill back.
    settings.ui_flags.insert("folders".into(), false);
    let (pills, folders) = float_window_plan(&settings, &known);
    assert_eq!(pills, ids(&["a", "b", "c"]));
    assert!(folders.is_empty());
    settings.ui_flags.remove("folders");

    // An unpinned prompt never gets a window, folder member or not.
    settings.floating.remove("c");
    let (pills, _) = float_window_plan(&settings, &known);
    assert!(pills.is_empty());
}

#[test]
fn folder_layout_keeps_its_fixed_defaults() {
    let s = Settings::default();
    assert!(folders_on(&s), "the feature ships on");
    assert_eq!(MERGE_RADIUS, 40.0);
    assert_eq!(FOLDER_COLS, 3);
}

#[test]
fn folder_names_are_trimmed_and_stripped() {
    assert_eq!(folder_name_of("  Work  ").unwrap(), "Work");
    assert_eq!(folder_name_of("").unwrap(), "");
    // A pasted newline or control byte never reaches the window title.
    assert_eq!(folder_name_of("Wo\nrk\u{7}").unwrap(), "Work");
    assert!(folder_name_of(&"a".repeat(MAX_FOLDER_NAME)).is_ok());
    assert!(folder_name_of(&"a".repeat(MAX_FOLDER_NAME + 1)).is_err());
}

#[test]
fn a_folder_opens_below_when_there_is_room() {
    let icon = icon_at(400.0, 200.0);
    let l = folder_layout(icon, 260.0, 180.0, 6.0, primary_work());
    assert_eq!(l.side, FolderSide::Below);
    // The icon never moves: it still sits at its own screen position.
    assert_eq!(l.win.x + l.icon.0, icon.x);
    assert_eq!(l.win.y + l.icon.1, icon.y);
    // The popover hangs under it with the gap in between, aligned with the icon's
    // left edge: so the window origin IS the icon and nothing shifts sideways
    // when it opens.
    assert_eq!(l.win.y + l.pop.1, icon.bottom() + 6.0);
    assert_eq!(l.win.x + l.pop.0, icon.x);
    assert_eq!(l.icon, (0.0, 0.0));
    // One window covers both.
    assert_eq!(l.win.h, ICON + 6.0 + 180.0);
    assert_eq!(l.win.w, 260.0);
}

#[test]
fn opening_a_folder_never_moves_the_window_origin_sideways() {
    // Anywhere with room to the right, the popover starts at the icon's own left
    // edge: the origin stays put, so the icon cannot jump left/right for a frame.
    for x in [0.0, 400.0, 1000.0] {
        let icon = icon_at(x, 200.0);
        let l = folder_layout(icon, 230.0, 140.0, 6.0, primary_work());
        assert_eq!(l.win.x, icon.x, "origin moved at x={}", x);
        assert_eq!(l.icon.0, 0.0);
    }
}

#[test]
fn a_folder_at_the_bottom_edge_flips_above() {
    let icon = icon_at(400.0, 900.0); // bottom at 996, work ends at 1040
    let l = folder_layout(icon, 260.0, 180.0, 6.0, primary_work());
    assert_eq!(l.side, FolderSide::Above);
    assert_eq!(l.win.y + l.pop.1, icon.y - 6.0 - 180.0);
    assert_eq!(l.win.x + l.icon.0, icon.x);
    assert_eq!(l.win.y + l.icon.1, icon.y);
    // Still fully inside the work area.
    assert!(l.win.y >= primary_work().y && l.win.bottom() <= primary_work().bottom());
}

#[test]
fn a_tall_grid_in_the_middle_flips_sideways() {
    // Neither below nor above fits a 900px grid, so it goes to the right ...
    let icon = icon_at(400.0, 500.0);
    let l = folder_layout(icon, 300.0, 900.0, 6.0, primary_work());
    assert_eq!(l.side, FolderSide::Right);
    assert_eq!(l.win.x + l.pop.0, icon.right() + 6.0);
    // ... and to the left when the right edge is too close.
    let icon = icon_at(1700.0, 500.0);
    let l = folder_layout(icon, 300.0, 900.0, 6.0, primary_work());
    assert_eq!(l.side, FolderSide::Left);
    assert_eq!(l.win.x + l.pop.0, icon.x - 6.0 - 300.0);
    assert!(l.win.x >= 0.0 && l.win.right() <= 1920.0);
}

#[test]
fn a_folder_in_a_corner_keeps_the_whole_popover_on_screen() {
    let work = primary_work();
    for icon in [icon_at(0.0, 0.0), icon_at(1824.0, 0.0), icon_at(0.0, 944.0), icon_at(1824.0, 944.0)] {
        let l = folder_layout(icon, 400.0, 300.0, 6.0, work);
        assert!(l.win.x >= work.x, "left edge escaped at {:?}", icon);
        assert!(l.win.y >= work.y, "top edge escaped at {:?}", icon);
        assert!(l.win.right() <= work.right(), "right edge escaped at {:?}", icon);
        assert!(l.win.bottom() <= work.bottom(), "bottom edge escaped at {:?}", icon);
        // Whatever had to move, it was never the icon.
        assert_eq!(l.win.x + l.icon.0, icon.x);
        assert_eq!(l.win.y + l.icon.1, icon.y);
    }
}

#[test]
fn a_second_monitor_at_another_dpi_flips_on_its_own_edges() {
    // A 150% 2560x1440 screen to the RIGHT of the primary one: its work area
    // starts at x=1920, and every size arrives multiplied by 1.5.
    let work = Rect { x: 1920.0, y: 0.0, w: 2560.0, h: 1380.0 };
    let icon = Rect { x: 2000.0, y: 1200.0, w: ICON * 1.5, h: ICON * 1.5 };
    let l = folder_layout(icon, 260.0 * 1.5, 180.0 * 1.5, 6.0 * 1.5, work);
    // Below would run past that monitor's work area, so it flips there too.
    assert_eq!(l.side, FolderSide::Above);
    assert!(l.win.x >= work.x && l.win.right() <= work.right());
    assert!(l.win.y >= work.y && l.win.bottom() <= work.bottom());
    // A folder in that screen's top-left corner opens below and stays on it:
    // the primary monitor to the left is never used as spare room.
    let icon = Rect { x: 1930.0, y: 20.0, w: ICON * 1.5, h: ICON * 1.5 };
    let l = folder_layout(icon, 600.0, 200.0, 9.0, work);
    assert_eq!(l.side, FolderSide::Below);
    assert!(l.win.x >= work.x, "the popover leaked onto the primary monitor");
}

#[test]
fn a_popover_larger_than_the_screen_still_starts_on_it() {
    let work = primary_work();
    let l = folder_layout(icon_at(900.0, 500.0), 4000.0, 4000.0, 6.0, work);
    assert_eq!(l.win.x + l.pop.0, work.x);
    assert_eq!(l.win.y + l.pop.1, work.y);
}

#[test]
fn dissolving_a_folder_never_stacks_its_pills() {
    let work = primary_work();
    let pill = |x: f64, y: f64| Rect { x, y, w: 200.0, h: 80.0 };
    // Two members whose stored position is the SAME spot: exactly what merging
    // one pill onto another leaves behind.
    let out = spread_free_positions(&[pill(500.0, 400.0), pill(500.0, 400.0)], &[], work);
    assert_eq!(out[0], (500.0, 400.0), "the first one keeps its wish");
    assert_ne!(out[0], out[1]);
    let a = pill(out[0].0, out[0].1);
    let b = pill(out[1].0, out[1].1);
    assert!(!a.overlaps(&b), "the pills still cover each other: {:?} {:?}", a, b);
    // Both stay on screen.
    for (x, y) in out {
        assert!(x >= work.x && x + 200.0 <= work.right());
        assert!(y >= work.y && y + 80.0 <= work.bottom());
    }
    // A pill already on screen is an obstacle too.
    let out = spread_free_positions(&[pill(500.0, 400.0)], &[pill(500.0, 400.0)], work);
    assert!(!pill(out[0].0, out[0].1).overlaps(&pill(500.0, 400.0)));
    // Idempotent: positions that are already free are left exactly where they are.
    let free = [pill(100.0, 100.0), pill(600.0, 600.0)];
    assert_eq!(
        spread_free_positions(&free, &[], work),
        vec![(100.0, 100.0), (600.0, 600.0)]
    );
}

#[test]
fn a_dropped_pill_is_clamped_onto_its_work_area() {
    let work = primary_work();
    // Dropped past the right/bottom edge: pulled back so the whole pill shows.
    assert_eq!(clamp_to_work(work, 200.0, 80.0, 1900.0, 1030.0), (1720.0, 960.0));
    // Dropped past the top/left edge.
    assert_eq!(clamp_to_work(work, 200.0, 80.0, -50.0, -20.0), (0.0, 0.0));
    // Inside: untouched.
    assert_eq!(clamp_to_work(work, 200.0, 80.0, 500.0, 400.0), (500.0, 400.0));
    // A second monitor's origin is respected, not the desktop's.
    let right = Rect { x: 1920.0, y: 0.0, w: 1280.0, h: 1000.0 };
    assert_eq!(clamp_to_work(right, 200.0, 80.0, 1900.0, 10.0), (1920.0, 10.0));
    // A window bigger than the screen is pinned to the corner instead of pushed off.
    assert_eq!(clamp_to_work(work, 5000.0, 5000.0, 300.0, 300.0), (0.0, 0.0));
}

#[test]
fn settings_without_folders_still_load() {
    // An older settings blob has no `float_folders` key at all.
    let s: Settings = serde_json::from_str(r#"{"theme":"dark"}"#).unwrap();
    assert!(s.float_folders.is_empty());
    // A folder from a newer build keeps the fields this version knows and fills in
    // the ones it does not carry.
    let s: Settings = serde_json::from_str(
        r##"{"float_folders":[{"id":"f","name":"Work","members":["a","b"],"future":1}]}"##,
    )
    .unwrap();
    assert_eq!(s.float_folders[0].name, "Work");
    assert_eq!(s.float_folders[0].scale, 1.0);
    assert_eq!(s.float_folders[0].pos.x, 0);
}

#[test]
fn a_scaled_folder_centre_follows_its_own_box() {
    let pos = Pos { x: 100, y: 200, ..Default::default() };
    let (x1, _) = folder_centre(&pos, 1.0, 1.0);
    let (x3, y3) = folder_centre(&pos, 3.0, 1.0);
    assert!(x3 > x1, "a 3x folder reaches further right than a 1x one");
    assert_eq!(x3, 100.0 + folder_box(3.0) / 2.0);
    assert_eq!(y3, 200.0 + folder_box(3.0) / 2.0);
    let (x2, _) = folder_centre(&pos, 1.0, 2.0);
    assert_eq!(x2, 100.0 + folder_box(1.0));
}

#[test]
fn a_destroyed_float_window_leaves_the_closing_list_and_resyncs_only_after_a_gave_up_waiter() {
    let mut list = vec![("a".to_string(), CloseWatch::Idle), ("b".to_string(), CloseWatch::Idle), ("c".to_string(), CloseWatch::Idle)];
    // Never waited on: forgotten, nothing to replay.
    assert!(!watch_destroyed(&mut list, "a"));
    // The waiter is still polling and will replay the plan itself.
    assert!(watch_claim(&mut list, "b"));
    assert!(!watch_claim(&mut list, "b"));
    assert!(!watch_destroyed(&mut list, "b"));
    // The waiter gave up with the window alive: the Destroyed event replays once.
    assert!(watch_claim(&mut list, "c"));
    assert!(watch_give_up(&mut list, "c"));
    assert!(!watch_claim(&mut list, "c"));
    assert!(watch_destroyed(&mut list, "c"));
    assert!(list.is_empty());
    assert!(!watch_destroyed(&mut list, "c"));
    // The window vanished before the waiter gave up: the waiter replays itself.
    assert!(!watch_give_up(&mut list, "c"));
}

#[test]
fn the_app_placing_a_parked_pill_is_not_a_user_drag() {
    // open_floating's own set_position fires Moved too; counting it as a drag wrote the park
    // spot over the stored home and ended parking.
    let mut placed = vec![("float-a".to_string(), (40, 60))];
    assert!(!moved_is_user_drag(&mut placed, "float-a", (40, 60)), "the app's own placement");
    assert!(!moved_is_user_drag(&mut placed, "float-a", (40, 60)), "a repeated event for it");
    assert!(moved_is_user_drag(&mut placed, "float-a", (45, 61)), "a real drag");
    assert!(moved_is_user_drag(&mut placed, "float-a", (40, 60)), "after a drag the old spot counts again");
    assert!(moved_is_user_drag(&mut placed, "float-b", (40, 60)), "a window the app never parked");
}

#[test]
fn the_app_moving_a_parked_window_is_remembered_so_it_is_not_a_drag() {
    // The pill menu and an opening folder move the window origin; the Moved event of that move
    // used to unpark the window and overwrite its saved home with the park spot.
    assert_eq!(app_move_spot(false, 40.4, 60.6), None, "a window that is not parked keeps recording");
    let spot = app_move_spot(true, 40.4, 60.6);
    assert_eq!(spot, Some((40, 61)));
    let mut placed = vec![("float-a".to_string(), spot.unwrap())];
    assert!(!moved_is_user_drag(&mut placed, "float-a", (40, 61)));
    assert!(moved_is_user_drag(&mut placed, "float-a", (90, 61)), "the next real drag still counts");
}

#[test]
fn closing_a_parked_folder_keeps_its_saved_home() {
    assert!(!collapse_stores_home(true));
    assert!(collapse_stores_home(false));
}
// Resizing a folder window starts from the stored home, except for a parked one: its home lies on
// a screen that is gone, and moving the window there would be taken for a drag.
#[test]
fn resizing_a_parked_folder_starts_from_where_its_icon_sits() {
    assert_eq!(folder_resize_origin(false, (100.0, 200.0), Some((5.0, 6.0))), (100.0, 200.0));
    assert_eq!(folder_resize_origin(true, (100.0, 200.0), Some((5.0, 6.0))), (5.0, 6.0));
    assert_eq!(folder_resize_origin(true, (100.0, 200.0), None), (100.0, 200.0), "no live window: the stored home");
}
#[test]
fn a_maximized_window_keeps_its_normal_bounds() {
    // Moved/Resized used to store the full work-area bounds, so quitting while maximized
    // restored a non-maximized window at that size and lost the user's own.
    let mut g = WindowGeom { x: 100, y: 80, width: 900, height: 600, maximized: false };
    geom_after_move(&mut g, 0, 0, true);
    geom_after_resize(&mut g, 1920, 1040, true);
    assert!(g.maximized);
    assert_eq!((g.x, g.y, g.width, g.height), (100, 80, 900, 600));
    geom_after_resize(&mut g, 820, 540, false);
    geom_after_move(&mut g, 120, 90, false);
    assert!(!g.maximized);
    assert_eq!((g.x, g.y, g.width, g.height), (120, 90, 820, 540));
}
// A move or resize that found the store busy is kept aside (the newest of each kind) and lands
// with the next merge, so the last geometry of a drag survives.
#[test]
fn a_geometry_event_held_back_by_a_busy_store_is_merged_later() {
    let mut s = Settings { window: Some(WindowGeom { x: 1, y: 2, width: 800, height: 600, maximized: false }), ..Default::default() };
    hold_geom_event(GeomEvent::Moved(10, 20, false));
    hold_geom_event(GeomEvent::Moved(30, 40, false));
    hold_geom_event(GeomEvent::Resized(900, 700, false));
    merge_pending_geom(&mut s);
    let g = s.window.unwrap();
    assert_eq!((g.x, g.y, g.width, g.height), (30, 40, 900, 700), "the newest of each kind wins");
    let before = (g.x, g.y);
    merge_pending_geom(&mut s);
    assert_eq!((s.window.unwrap().x, s.window.unwrap().y), before, "nothing is applied twice");
}
#[test]
fn old_saved_geometry_without_the_flag_loads_as_not_maximized() {
    let g: WindowGeom = serde_json::from_str(r#"{"x":1,"y":2,"width":3,"height":4}"#).unwrap();
    assert!(!g.maximized);
}
#[test]
fn the_quit_save_does_not_wait_behind_a_busy_store() {
    // do_full_exit used a blocking lock on the event-loop thread; a backup holding the store
    // froze every window. With the lock held the helper must report busy instead of waiting.
    let m = Mutex::new(7);
    let guard = m.lock().unwrap();
    let mut ran = false;
    assert!(!with_store_if_free(&m, |_| ran = true));
    assert!(!ran);
    drop(guard);
    assert!(with_store_if_free(&m, |v| assert_eq!(*v, 7)));
}

#[test]
fn float_recall_queries_monitors_before_taking_the_store_lock() {
    // Structural fix (call order), so no red test exists: monitor queries wait
    // for the main thread, which may itself be waiting on the store lock. The
    // old body queried them after the lock; this pins the order.
    let src = floating_source();
    let at = src.find("fn float_recall(").expect("float_recall");
    let end = src[at..].find("\n}").expect("end") + at;
    let body = &src[at..end];
    let lock_at = body.find("lock(&state)").expect("takes the store lock");
    // The scale factor comes from main_scale_factor, which does the monitor query.
    assert!(src.contains("fn main_scale_factor(") && src.contains("available_monitors("));
    for q in ["screen_snapshot(", "main_scale_factor("] {
        let q_at = body.find(q).unwrap_or_else(|| panic!("{q} missing"));
        assert!(q_at < lock_at, "{q} must run before the store lock is taken");
    }
}

#[test]
fn a_drag_hint_tick_overtaken_by_the_drop_lights_nothing() {
    // The poll read generation 1, then the drop bumped it to 2 and cleared the highlight.
    let mut cur = (2, None);
    assert_eq!(hint_change(&mut cur, 1, Some("float-a".into())), None);
    assert_eq!(cur.1, None);
    assert_eq!(hint_change(&mut cur, 2, Some("float-a".into())), Some(None));
    assert_eq!(hint_change(&mut cur, 2, None), Some(Some("float-a".into())));
}

#[test]
fn the_folder_window_never_receives_the_picture_text() {
    let mut prompt = sample_prompts().remove(0);
    prompt.image_text = "text read from the picture".to_string();
    let folder = FloatFolder {
        id: "f".to_string(),
        name: String::new(),
        pos: Pos::default(),
        scale: 1.0,
        members: vec![prompt.id.clone()],
    };
    let view = folder_view(&folder, &[prompt]);
    assert_eq!(view.members.len(), 1);
    assert!(view.members[0].image_text.is_empty());
}

#[test]
fn a_folder_whose_screen_was_unplugged_is_resized_where_it_is() {
    let main = ("a".to_string(), 0, 0, 1920, 1080);
    let second = ("b".to_string(), 1920, 0, 1920, 1080);
    let pos = Pos { x: 2220, y: 100, screen: "b".to_string() };
    // Not marked: the screen went away under the running app.
    assert!(folder_home_gone(false, &pos, std::slice::from_ref(&main)));
    assert!(!folder_home_gone(false, &pos, &[main.clone(), second]));
    assert!(folder_home_gone(true, &pos, std::slice::from_ref(&main)));
    let live = Some((300.0, 100.0));
    let gone = folder_home_gone(false, &pos, &[main]);
    assert_eq!(folder_resize_origin(gone, (2220.0, 100.0), live), (300.0, 100.0));
    let at = include_str!("../folders.rs").find("async fn set_float_folder_scale(").expect("command");
    let body = &include_str!("../folders.rs")[at..];
    assert!(body[..body.find("\n}").expect("end")].contains("folder_home_gone("), "the resize asks for a gone screen");
}

#[test]
fn a_member_taken_out_by_the_menu_lands_under_its_folder() {
    let icon = Rect { x: 2220.0, y: 300.0, w: 129.0, h: 146.0 };
    assert_eq!(taken_out_spot(icon), (2284.5, 592.0));
}

#[test]
fn an_overlapping_float_sync_becomes_one_rerun() {
    let gate = PassGate::new();
    let runs = std::cell::Cell::new(0);
    gate.run(|| {
        runs.set(runs.get() + 1);
        if runs.get() == 1 {
            gate.run(|| panic!("a second pass must not start"));
            gate.run(|| panic!("a second pass must not start"));
        }
    });
    assert_eq!(runs.get(), 2);
    gate.run(|| runs.set(runs.get() + 1));
    assert_eq!(runs.get(), 3, "the gate is open again");
}

#[test]
fn a_float_window_is_only_wanted_while_pinned_shown_and_not_dissolved() {
    let ids: Vec<String> = ["a", "b", "c"].map(String::from).to_vec();
    let mut settings = Settings::default();
    for id in ["a", "b", "c"] {
        settings.floating.insert(id.to_string(), Pos::default());
    }
    settings.float_folders.push(FloatFolder {
        id: "f".to_string(),
        name: String::new(),
        pos: Pos::default(),
        scale: 1.0,
        members: vec!["b".to_string(), "c".to_string()],
    });
    let none = std::collections::HashSet::new();
    assert_eq!(wanted_floats(&settings, &ids, &none), (vec!["a".to_string()], vec!["f".to_string()]));
    let hidden = ["a".to_string(), "f".to_string()].into_iter().collect();
    assert_eq!(wanted_floats(&settings, &ids, &hidden), (Vec::new(), Vec::new()), "hidden for now");
    settings.floating.remove("a");
    settings.float_folders.clear();
    assert_eq!(wanted_floats(&settings, &ids, &none), (vec!["b".to_string(), "c".to_string()], Vec::new()), "unpinned, dissolved");
}

#[test]
fn a_window_destroyed_while_the_pass_waits_is_built_again() {
    assert!(float_needs_build(false, false));
    assert!(float_needs_build(true, true), "closing: the builder waits for the label");
    assert!(!float_needs_build(true, false));
    let src = floating_source();
    let body = &src[src.find("fn float_pass(").unwrap()..src.find("pub(crate) fn recall_wishes(").unwrap()];
    let closing = body.find("closing_labels()").unwrap();
    assert!(closing < body.find("webview_windows()").unwrap(), "closing marks are read before the live labels");
    assert!(!body.contains("is_closing("), "no closing state is read after the store lock was waited for");
}

#[test]
fn float_windows_are_built_only_by_the_gated_pass_and_never_pin_by_themselves() {
    let src = floating_source();
    let pass = &src[src.find("fn float_pass(").unwrap()..src.find("pub(crate) fn recall_wishes(").unwrap()];
    for call in ["open_floating(app", "open_folder_window(app"] {
        let total = src.matches(call).count() - src.matches(&format!("fn {call}")).count();
        assert_eq!(total, pass.matches(call).count(), "{call}: every call sits in the gated pass");
    }
    assert!(!src.contains("open_floating(&app"), "no direct build beside the pass");
    let pill = &src[src.find("fn open_floating(").unwrap()..src.find("fn keeps_moved_spot(").unwrap()];
    assert!(!pill.contains("floating.insert("), "a builder never writes the pin back");
    assert!(pill.contains("append_crash_log("));
    let folder = &src[src.find("fn open_folder_window(").unwrap()..src.find("fn sync_float_windows(").unwrap()];
    assert!(folder.contains("append_crash_log("), "a failed folder window is logged");
}

