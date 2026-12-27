use super::*;
use super::hotkeys_common::*;

#[test]
fn dup_pair_is_ignored_checks_shared_group_membership() {
    // Groups replace pairs - "a" and "d" each belong to a DIFFERENT ignored
    // group (from two separate ignore_dups calls); neither call ever put them
    // together, so they must NOT count as ignored even though both ids are
    // independently "in some ignored group somewhere".
    let groups = vec![
        vec!["a".to_string(), "b".to_string(), "c".to_string()],
        vec!["c".to_string(), "d".to_string(), "e".to_string()],
    ];
    assert!(dup_pair_is_ignored(&groups, "a", "b"), "same group, both directions");
    assert!(dup_pair_is_ignored(&groups, "b", "a"));
    assert!(dup_pair_is_ignored(&groups, "d", "e"), "second group on its own");
    assert!(dup_pair_is_ignored(&groups, "a", "c"), "c belongs to both groups - still ignored with a");
    assert!(dup_pair_is_ignored(&groups, "c", "d"), "and still ignored with d");
    assert!(!dup_pair_is_ignored(&groups, "a", "d"), "never co-ignored in any single call");
    assert!(!dup_pair_is_ignored(&groups, "a", "z"), "z was never ignored at all");
}

#[test]
fn screen_identity_differs_by_name_even_at_the_same_bounds() {
    let a = screen_identity("Dell-1", 1920, 0, 1920, 1080);
    let b = screen_identity("Dell-2", 1920, 0, 1920, 1080);
    assert_ne!(a, b);
    assert_eq!(a, screen_identity("Dell-1", 1920, 0, 1920, 1080));
}

#[test]
fn a_dragged_position_lands_only_on_a_pill_or_folder_that_exists() {
    let mut s = Settings::default();
    s.floating.insert("p1".into(), Pos::default());
    s.float_folders.push(FloatFolder { id: "f1".into(), name: String::new(), pos: Pos::default(), scale: 1.0, members: Vec::new() });
    let spot = Pos { x: 40, y: 50, screen: "s".into() };
    apply_float_pos(&mut s, "p1", false, spot.clone());
    apply_float_pos(&mut s, "f1", true, spot.clone());
    apply_float_pos(&mut s, "gone", false, spot.clone());
    apply_float_pos(&mut s, "gone", true, spot);
    assert_eq!((s.floating["p1"].x, s.floating["p1"].y), (40, 50));
    assert_eq!((s.float_folders[0].pos.x, s.float_folders[0].pos.y), (40, 50));
    assert_eq!(s.floating.len(), 1, "no entry for an unknown pill");
    assert_eq!(s.float_folders.len(), 1);
}

#[test]
fn a_spot_dragged_while_the_store_was_busy_goes_out_with_the_next_save() {
    let mut s = Settings::default();
    s.floating.insert("waiting-pill".into(), Pos::default());
    let spot = Pos { x: 70, y: 80, screen: "s".into() };
    queue_float_pos("waiting-pill", false, spot);
    assert!(float_pos_waiting(), "a waiting spot counts as owed to disk");
    merge_pending_float_pos(&mut s);
    assert_eq!((s.floating["waiting-pill"].x, s.floating["waiting-pill"].y), (70, 80));
    assert!(!float_pos_waiting());
    let save = include_str!("../store_save.rs").replace("\r\n", "\n");
    // Every copy of the data file and the recall take the waiting spots in as well.
    for (file, count) in [
        (include_str!("../backups.rs"), 3),
        (include_str!("../vault_export.rs"), 1),
        (include_str!("../cli_callers.rs"), 1),
        (include_str!("../floating_sync.rs"), 2),
    ] {
        assert_eq!(file.matches("merge_pending_float_pos(&mut store.settings)").count(), count);
    }
    for sig in ["fn flush_settings_at_exit(", "fn flush_settings_now(", "fn flush_settings_for_session_end("] {
        let body = save.split(sig).nth(1).unwrap().split("\n}\n").next().unwrap();
        assert!(body.contains("!settings_owed()"), "{sig}");
        assert!(body.find("merge_pending_float_pos(").unwrap() < body.find("flush_settings").unwrap(), "{sig}");
    }
}

// The store is busy in the moment a screen goes away: the noted screen says that Windows moved it.
#[test]
fn a_lost_screen_is_recognised_while_the_store_is_busy() {
    let left = vec![("main".to_string(), 0, 0, 1920, 1080)];
    let mut settings = Settings::default();
    settings.floating.insert("noted-pill".into(), Pos { x: 5, y: 5, screen: "gone-monitor".into() });
    settings.float_folders.push(FloatFolder { id: "noted-folder".into(), name: String::new(), pos: Pos { x: 5, y: 5, screen: "gone-monitor".into() }, scale: 1.0, members: Vec::new() });
    let store = std::sync::Mutex::new(Store { prompts: Vec::new(), trash: Vec::new(), settings, prompts_locked: false, search_index: Default::default(), written: Default::default() });
    for (id, is_folder) in [("noted-pill", false), ("noted-folder", true)] {
        let busy = store.lock().unwrap();
        assert_eq!(spot_screen(&store, id, is_folder), None, "{id}: nothing noted yet");
        drop(busy);
        assert_eq!(spot_screen(&store, id, is_folder).as_deref(), Some("gone-monitor"));
        let busy = store.lock().unwrap();
        let screen = spot_screen(&store, id, is_folder);
        assert_eq!(screen.as_deref(), Some("gone-monitor"), "{id}: known without the store");
        assert!(!keeps_moved_spot((10, 10), screen.as_deref(), false, &left), "moved by Windows, not by hand");
        drop(busy);
    }
}

#[test]
fn a_float_scale_is_stored_only_for_an_existing_prompt() {
    let mut store = Store { prompts: vec![Prompt { id: "p1".into(), ..Default::default() }], trash: Vec::new(), settings: Settings::default(), prompts_locked: false, search_index: Default::default(), written: Default::default() };
    store.settings.float_size.insert("p1".into(), [300.0, 80.0]);
    assert_eq!(store_float_scale(&mut store, "gone", 1.5), None);
    assert!(store.settings.float_scale.is_empty(), "no orphan entry for an unknown id");
    assert_eq!(store_float_scale(&mut store, "p1", 1.5), Some(false));
    assert_eq!(store.settings.float_scale.get("p1"), Some(&1.5));
    assert!(store.settings.float_size.is_empty(), "a size button wins over a dragged box");
}

// The identity is stored in settings (Pos.screen). It comes from the standard library hasher, whose
// output Rust does not promise to keep across releases. These values are what saved positions hold
// today: if a toolchain change alters them this fails the build, because every saved pill and
// folder would otherwise park on the main screen once after the update.
#[test]
fn screen_identity_keeps_the_value_saved_positions_hold() {
    assert_eq!(screen_identity("Dell-1", 1920, 0, 1920, 1080), "8c5356d20a9be2b0");
    assert_eq!(screen_identity("", 0, 0, 1366, 768), "6aa3c1701a34d531");
}

#[test]
fn resolve_float_spot_parks_a_position_outside_every_current_screen() {
    let screens = vec![("main".to_string(), 0, 0, 1920, 1080)];
    let pos = Pos { x: 5000, y: 5000, screen: "gone-monitor".to_string() };
    let (x, y, parked) = resolve_float_spot(&pos, 200.0, 80.0, &screens, None, &[]);
    assert!(parked);
    // Landed inside the main screen's work area, not at the stale coordinates.
    assert!(x >= 0.0 && x + 200.0 <= 1920.0);
    assert!(y >= 0.0 && y + 80.0 <= 1080.0);
    // The stored position itself is never touched by resolving a spot for it.
    assert_eq!((pos.x, pos.y, pos.screen.as_str()), (5000, 5000, "gone-monitor"));
}

#[test]
fn a_parked_box_lands_in_the_work_area_not_under_the_task_bar() {
    let screens = vec![("main".to_string(), 0, 0, 1920, 1080)];
    let pos = Pos { x: 5000, y: 5000, screen: "gone-monitor".to_string() };
    // A task bar of 48 px along the top and 100 px along the left.
    let work = Rect { x: 100.0, y: 48.0, w: 1820.0, h: 1032.0 };
    let (x, y, parked) = resolve_float_spot(&pos, 200.0, 80.0, &screens, Some(work), &[]);
    assert!(parked);
    assert!(x >= 100.0 && y >= 48.0, "({x}, {y}) is under the task bar");
    assert!(x + 200.0 <= 1920.0 && y + 80.0 <= 1080.0);
}

#[test]
fn resolve_float_spot_returns_home_once_the_same_screen_identity_reappears() {
    let screens = vec![("dell-1".to_string(), 1920, 0, 1920, 1080)];
    let pos = Pos { x: 2500, y: 100, screen: "dell-1".to_string() };
    let (x, y, parked) = resolve_float_spot(&pos, 200.0, 80.0, &screens, None, &[]);
    assert!(!parked);
    assert_eq!((x, y), (2500.0, 100.0));
}

#[test]
fn resolve_float_spot_stays_parked_for_a_different_identity_at_the_same_bounds() {
    // A second monitor with the exact dimensions and position of the one the
    // pill used to live on, but a different name: not the screen it left.
    let screens = vec![("dell-3".to_string(), 1920, 0, 1920, 1080)];
    let pos = Pos { x: 2500, y: 100, screen: "dell-1".to_string() };
    let (_, _, parked) = resolve_float_spot(&pos, 200.0, 80.0, &screens, None, &[]);
    assert!(parked);
}

#[test]
fn resolve_float_spot_trusts_plain_coordinates_for_a_position_saved_before_screen_ids() {
    // Empty `screen` (upgraded from an older save) falls back to today's
    // coordinate check, so an ordinary upgrade never parks a button that
    // has not actually moved.
    let screens = vec![("dell-1".to_string(), 0, 0, 1920, 1080)];
    let pos = Pos { x: 100, y: 100, screen: String::new() };
    let (x, y, parked) = resolve_float_spot(&pos, 200.0, 80.0, &screens, None, &[]);
    assert!(!parked);
    assert_eq!((x, y), (100.0, 100.0));
}

#[test]
fn resolve_float_spot_never_parks_on_a_failed_monitor_probe() {
    let pos = Pos { x: 5000, y: 5000, screen: "dell-1".to_string() };
    let (x, y, parked) = resolve_float_spot(&pos, 200.0, 80.0, &[], None, &[]);
    assert!(!parked);
    assert_eq!((x, y), (5000.0, 5000.0));
}

#[test]
fn tile_folders_normalize_to_their_invariants() {
    let view_ids: Vec<String> = vec![test_view("v1").id];
    let ids: Vec<String> = ["a", "b", "c", "d"].iter().map(|s| s.to_string()).collect();
    let mut folders = vec![
        test_tile_folder("f1", "v1", [1, 1], &["a", "gone", "b"]),
        // Claims a prompt the first folder already holds, plus one of its own.
        test_tile_folder("f2", "v1", [1, 1], &["b", "c", "d"]),
        // A view that no longer exists takes its folder with it.
        test_tile_folder("f3", "vX", [0, 0], &["a", "c"]),
    ];
    normalize_tile_folders(&mut folders, &ids, &view_ids);
    assert_eq!(folders.len(), 2);
    assert_eq!(folders[0].members, vec!["a", "b"]); // unknown id dropped
    assert_eq!(folders[1].members, vec!["c", "d"]); // "b" belongs to f1
    // Two folders never sit on the same cell.
    assert_ne!(folders[0].cell, folders[1].cell);
    // Idempotent.
    let before: Vec<[u32; 2]> = folders.iter().map(|f| f.cell).collect();
    normalize_tile_folders(&mut folders, &ids, &view_ids);
    assert_eq!(folders.len(), 2);
    assert_eq!(folders.iter().map(|f| f.cell).collect::<Vec<_>>(), before);
    // Down to one member: the folder dissolves instead of lingering.
    folders[0].members.pop();
    normalize_tile_folders(&mut folders, &ids, &view_ids);
    assert_eq!(folders.len(), 1);
    assert_eq!(folders[0].id, "f2");
}

// A hand-edited/imported cell at u32::MAX used to hang normalize_tile_folders
// forever (saturating_add never moves off the cap while the store mutex is held,
// i.e. the app is dead on the next launch). Must terminate and clamp instead.
#[test]
fn tile_folder_cell_collision_at_u32_max_terminates() {
    let view_ids: Vec<String> = vec![test_view("v1").id];
    let ids: Vec<String> = ["a", "b", "c", "d"].iter().map(|s| s.to_string()).collect();
    let mut folders = vec![
        test_tile_folder("f1", "v1", [u32::MAX, 0], &["a", "b"]),
        test_tile_folder("f2", "v1", [u32::MAX, 0], &["c", "d"]),
    ];
    normalize_tile_folders(&mut folders, &ids, &view_ids); // must return, not hang
    assert_eq!(folders.len(), 2);
    assert!(folders.iter().all(|f| f.cell[0] <= GRID_MAX + 5), "cell must be clamped into range");
    assert_ne!(folders[0].cell, folders[1].cell, "still resolved to different cells");

    let mut sync_folders = vec![
        test_tile_folder("f1", "v1", [u32::MAX, 0], &["a", "b"]),
        test_tile_folder("f2", "v1", [u32::MAX, 0], &["c", "d"]),
    ];
    sync_normalize_tile_folders(&mut sync_folders, &ids, &view_ids);
    assert_eq!(sync_folders.len(), 2);
    assert!(sync_folders.iter().all(|f| f.cell[0] <= GRID_MAX + 5));
    assert_ne!(sync_folders[0].cell, sync_folders[1].cell);
}

#[test]
fn primary_first_moves_the_primary_monitor_to_the_front() {
    let list = vec![
        ("side".to_string(), -1920, 0, 1920, 1080),
        ("main".to_string(), 0, 0, 2560, 1440),
    ];
    let ordered = primary_first(list.clone(), "main");
    assert_eq!(ordered[0].0, "main");
    assert_eq!(ordered[1].0, "side");
    // An unknown primary keeps the enumeration order.
    assert_eq!(primary_first(list, "").iter().map(|s| s.0.as_str()).collect::<Vec<_>>(), ["side", "main"]);
}

#[test]
fn a_moved_spot_the_user_did_not_choose_is_ignored() {
    let screens = vec![("main".to_string(), 0, 0, 1920, 1080)];
    assert!(!keeps_moved_spot((-32000, -32000), Some("main"), false, &screens), "minimized");
    assert!(!keeps_moved_spot((-32000, 10), Some("main"), true, &screens), "minimized while parked");
    assert!(!keeps_moved_spot((100, 100), Some("unplugged"), false, &screens), "moved off a gone screen");
    assert!(keeps_moved_spot((100, 100), Some("unplugged"), true, &screens), "a parked window dragged");
    assert!(keeps_moved_spot((-1800, 100), Some("main"), false, &screens), "a screen left of the main one");
    assert!(keeps_moved_spot((100, 100), Some(""), false, &screens));
    assert!(keeps_moved_spot((100, 100), Some("unplugged"), false, &[]), "a failed probe");
    assert_eq!(floating_source().matches(".minimizable(false)").count(), 2);
}

#[test]
fn an_arrow_key_move_off_a_gone_screen_is_kept() {
    let left = [("main".to_string(), 0, 0, 1920, 1080)];
    let now = std::time::Instant::now();
    let mut notes = Vec::new();
    note_nudge(&mut notes, "float-p", now);
    assert!(!take_nudge(&mut notes, "folder-p", now), "another window's note");
    let announced = take_nudge(&mut notes, "float-p", now);
    assert!(keeps_moved_spot((100, 100), Some("unplugged"), announced, &left));
    // The note is used up: what Windows moves afterwards is dropped again.
    let announced = take_nudge(&mut notes, "float-p", now);
    assert!(!keeps_moved_spot((100, 100), Some("unplugged"), announced, &left));
    // A step against the edge brings no Moved event, so its note runs out.
    note_nudge(&mut notes, "float-p", now);
    assert!(!take_nudge(&mut notes, "float-p", now + std::time::Duration::from_millis(1100)));
    assert!(notes.is_empty());
}

#[test]
fn ending_a_parking_reports_the_change_once() {
    let mut map = std::collections::HashMap::new();
    assert!(!set_parked(&mut map, "p", false), "never parked");
    assert!(set_parked(&mut map, "p", true));
    assert!(!set_parked(&mut map, "p", true), "still parked");
    assert!(set_parked(&mut map, "p", false));
    assert!(!set_parked(&mut map, "p", false));
}

#[test]
fn a_screen_that_returns_takes_its_parked_button_back() {
    let main = ("main".to_string(), 0, 0, 1920, 1080);
    let side = ("side".to_string(), 1920, 0, 1920, 1080);
    let work = Some(Rect { x: 0.0, y: 0.0, w: 1920.0, h: 1040.0 });
    let pos = Pos { x: 2500, y: 300, screen: "side".to_string() };
    let home = Rect { x: 2500.0, y: 300.0, w: 200.0, h: 60.0 };
    // The screen goes: parked on the main one.
    let (x, y, parked) = screen_change_spot(&pos, home, false, std::slice::from_ref(&main), work, &[]);
    assert!(parked && x + 200.0 <= 1920.0 && y + 60.0 <= 1040.0);
    // Another change while it is still gone leaves the parked one where it is.
    let at = Rect { x: 700.0, y: 500.0, ..home };
    assert_eq!(screen_change_spot(&pos, at, true, std::slice::from_ref(&main), work, &[]), (700.0, 500.0, true));
    // It comes back: the button jumps home.
    assert_eq!(screen_change_spot(&pos, at, true, &[main, side], work, &[]), (2500.0, 300.0, false));
    assert!(include_str!("../sessionend.rs").contains("screens_changed(&app)"));
}

#[test]
fn a_parked_button_windows_moves_keeps_its_stored_home() {
    let screens = [("main".to_string(), 0, 0, 1920, 1080), ("side".to_string(), 1920, 0, 1920, 1080)];
    assert!(!moved_spot_counts((10, 10), Some("side"), false, true, &screens), "screen back, moved by Windows");
    assert!(!moved_spot_counts((10, 10), Some("gone"), false, true, &screens), "screen gone, moved by Windows");
    assert!(moved_spot_counts((10, 10), Some("gone"), true, true, &screens), "dragged while parked");
    assert!(moved_spot_counts((10, 10), Some("side"), false, false, &screens), "not parked, screen there");
}
