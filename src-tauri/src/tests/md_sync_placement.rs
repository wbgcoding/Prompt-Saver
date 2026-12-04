use super::*;
use super::md_sync_common::*;

#[test]
fn md_roundtrip_preserves_editable_fields() {
    let p = sync_test_prompt();
    let content = prompt_to_md(&p, &SyncPlacement::default());
    let updated = apply_md_to_prompt(&p, &content).expect("valid frontmatter");
    assert_eq!(updated.name, p.name);
    assert_eq!(updated.color, p.color);
    assert_eq!(updated.tags, p.tags);
    assert_eq!(updated.notes, p.notes);
    // The closing newline the writer adds is the file's, not the prompt's: a
    // round trip must hand back exactly the text that went in.
    assert_eq!(updated.text, "Hello\nWorld");
    // Re-serializing the round-tripped prompt must be byte-identical: otherwise
    // sync_write_all()'s "only write if content differs" guard would loop forever.
    assert_eq!(prompt_to_md(&updated, &SyncPlacement::default()), content);
}

// image_text is a search index, never synchronized: the
// Markdown mirror writes a fixed set of named fields, so a value that is
// simply never mentioned there cannot leak into the file on disk.
#[test]
fn md_sync_never_carries_image_text() {
    let mut p = sync_test_prompt();
    p.image_text = "invoice total due friday".into();
    let content = prompt_to_md(&p, &SyncPlacement::default());
    assert!(!content.contains("invoice"), "OCR-recognized text leaked into the synced file: {content}");
}

#[test]
fn sync_placement_for_is_empty_when_the_prompt_has_no_placement() {
    let settings = Settings::default();
    let placement = sync_placement_for(&sync_test_prompt(), &settings);
    assert_eq!(placement.view, "");
    assert_eq!(placement.grid, "");
    assert_eq!(placement.cell, "");
    assert_eq!(placement.tile_folder, "");
    assert_eq!(placement.float_folder, "");
}

#[test]
fn sync_placement_for_reports_a_plain_grid_cell() {
    let mut settings = Settings::default();
    let mut view = test_view("v1");
    view.layouts.insert(grid_key(view.cols, view.rows), HashMap::from([("p1".to_string(), [2, 3])]));
    settings.views.push(view);
    let placement = sync_placement_for(&sync_test_prompt(), &settings);
    assert_eq!(placement.view, "V1");
    assert_eq!(placement.grid, grid_key(default_cols(), default_rows()));
    assert_eq!(placement.cell, "2,3");
    assert_eq!(placement.tile_folder, "");
}

#[test]
fn sync_placement_for_reports_tile_folder_membership_over_a_plain_cell() {
    let mut settings = Settings::default();
    settings.views.push(test_view("v1"));
    let mut folder = test_tile_folder("f1", "v1", [4, 5], &["p1"]);
    folder.name = "Team".to_string();
    folder.color = "#ff0000".to_string();
    settings.tile_folders.push(folder);
    let placement = sync_placement_for(&sync_test_prompt(), &settings);
    assert_eq!(placement.view, "V1");
    assert_eq!(placement.cell, "4,5");
    assert_eq!(placement.tile_folder, "Team");
    assert_eq!(placement.tile_folder_color, "#ff0000");
}

#[test]
fn sync_placement_for_reports_float_folder_membership_independently() {
    let mut settings = Settings::default();
    settings.float_folders.push(FloatFolder {
        id: "ff1".into(),
        name: "Pills".into(),
        pos: Pos { x: 0, y: 0, ..Default::default() },
        scale: 1.0,
        members: vec!["p1".to_string(), "p2".to_string()],
    });
    let placement = sync_placement_for(&sync_test_prompt(), &settings);
    assert_eq!(placement.float_folder, "Pills");
    assert_eq!(placement.view, "", "a floating pill with no grid tile has no grid placement");
}

#[test]
fn apply_md_placement_creates_a_view_by_name_and_places_the_cell() {
    let mut settings = Settings::default();
    let fields = HashMap::from([
        ("view".to_string(), "Work".to_string()),
        ("grid".to_string(), "5x4".to_string()),
        ("cell".to_string(), "1,2".to_string()),
    ]);
    assert_eq!(apply_md_placement(&mut settings, "p1", &fields), (true, false, false));
    assert_eq!(settings.views.len(), 1);
    let view = &settings.views[0];
    assert_eq!(view.name, "Work");
    assert_eq!(view.cols, 5);
    assert_eq!(view.rows, 4);
    assert_eq!(view.layouts.get(&grid_key(5, 4)).and_then(|m| m.get("p1")), Some(&[1, 2]));
}

#[test]
fn apply_md_placement_reuses_an_existing_view_with_the_same_name() {
    let mut settings = Settings::default();
    settings.views.push(test_view("v1")); // name "V1"
    let existing_count = settings.views.len();
    let fields = HashMap::from([
        ("view".to_string(), "V1".to_string()),
        ("grid".to_string(), grid_key(default_cols(), default_rows())),
        ("cell".to_string(), "0,0".to_string()),
    ]);
    assert_eq!(apply_md_placement(&mut settings, "p1", &fields), (true, false, false));
    assert_eq!(settings.views.len(), existing_count, "must not create a second view for a name that already exists");
}

#[test]
fn apply_md_placement_falls_back_to_a_free_cell_on_collision() {
    let mut settings = Settings::default();
    let mut view = test_view("v1");
    view.cols = 2;
    view.rows = 1;
    view.layouts.insert(grid_key(2, 1), HashMap::from([("other".to_string(), [0, 0])]));
    settings.views.push(view);
    let fields = HashMap::from([
        ("view".to_string(), "V1".to_string()),
        ("grid".to_string(), "2x1".to_string()),
        ("cell".to_string(), "0,0".to_string()),
    ]);
    assert_eq!(apply_md_placement(&mut settings, "p1", &fields), (true, false, false));
    let key = grid_key(2, 1);
    assert_eq!(settings.views[0].layouts.get(&key).and_then(|m| m.get("p1")), Some(&[1, 0]));
}

#[test]
fn apply_md_placement_adopts_a_cleared_folder_colour() {
    let mut settings = Settings::default();
    settings.views.push(test_view("v1"));
    let mut fields = HashMap::from([
        ("view".to_string(), "V1".to_string()),
        ("grid".to_string(), grid_key(default_cols(), default_rows())),
        ("cell".to_string(), "0,0".to_string()),
        ("tile_folder".to_string(), "Team".to_string()),
        ("tile_folder_color".to_string(), "#00ff00".to_string()),
    ]);
    apply_md_placement(&mut settings, "p1", &fields);
    assert_eq!(settings.tile_folders[0].color, "#00ff00");
    fields.insert("tile_folder_color".to_string(), String::new());
    apply_md_placement(&mut settings, "p2", &fields);
    assert_eq!(settings.tile_folders.len(), 1);
    assert_eq!(settings.tile_folders[0].color, "", "the other machine cleared the colour");
}

#[test]
fn apply_md_placement_creates_a_tile_folder_and_drops_the_members_own_layout_entry() {
    let mut settings = Settings::default();
    settings.views.push(test_view("v1"));
    let fields = HashMap::from([
        ("view".to_string(), "V1".to_string()),
        ("grid".to_string(), grid_key(default_cols(), default_rows())),
        ("cell".to_string(), "0,0".to_string()),
        ("tile_folder".to_string(), "Team".to_string()),
        ("tile_folder_color".to_string(), "#00ff00".to_string()),
    ]);
    assert_eq!(apply_md_placement(&mut settings, "p1", &fields), (true, true, false));
    assert_eq!(settings.tile_folders.len(), 1);
    assert_eq!(settings.tile_folders[0].name, "Team");
    assert!(settings.tile_folders[0].members.iter().any(|m| m == "p1"));
    let key = grid_key(default_cols(), default_rows());
    assert!(
        settings.views[0].layouts.get(&key).map(|m| !m.contains_key("p1")).unwrap_or(true),
        "a folder member is not a tile of its own"
    );
}

#[test]
fn apply_md_placement_never_turns_a_grid_only_prompt_into_a_floating_pill() {
    let mut settings = Settings::default();
    let fields = HashMap::from([("float_folder".to_string(), "Pills".to_string())]);
    assert_eq!(apply_md_placement(&mut settings, "p1", &fields), (false, false, false));
    assert!(settings.float_folders.is_empty(), "joining a pill folder from sync must never conjure a new pill window");
}

#[test]
fn apply_md_placement_joins_an_existing_floating_pill_to_a_pill_folder() {
    let mut settings = Settings::default();
    settings.floating.insert("p1".to_string(), Pos { x: 10, y: 10, ..Default::default() });
    let fields = HashMap::from([("float_folder".to_string(), "Pills".to_string())]);
    let (grid_placed, folders_touched, _) = apply_md_placement(&mut settings, "p1", &fields);
    assert!(!grid_placed, "no grid fields were supplied, so the caller should still fall back for the grid");
    assert!(folders_touched);
    assert_eq!(settings.float_folders.len(), 1);
    assert!(settings.float_folders[0].members.iter().any(|m| m == "p1"));
}

#[test]
fn apply_md_placement_returns_nothing_placed_when_every_field_is_absent() {
    let mut settings = Settings::default();
    let fields = HashMap::new();
    assert_eq!(apply_md_placement(&mut settings, "p1", &fields), (false, false, false));
    assert!(settings.views.is_empty());
}

#[test]
fn prompt_to_md_and_apply_md_placement_round_trip_a_tile_folder() {
    let mut settings = Settings::default();
    settings.views.push(test_view("v1"));
    let mut folder = test_tile_folder("f1", "v1", [2, 2], &["p1"]);
    folder.name = "Team".to_string();
    folder.color = "#7c5cff".to_string();
    settings.tile_folders.push(folder);
    let p = sync_test_prompt();
    let placement = sync_placement_for(&p, &settings);
    let md = prompt_to_md(&p, &placement);
    let (fields, _) = parse_frontmatter(&md).unwrap();
    let mut target = Settings::default();
    assert_eq!(apply_md_placement(&mut target, "p1", &fields), (true, true, false));
    assert_eq!(target.tile_folders[0].name, "Team");
    assert_eq!(target.tile_folders[0].color, "#7c5cff");
    assert_eq!(target.views[0].name, "V1");
}

// Re-importing a placement that already matches (only the prompt's TEXT
// changed on the other machine, not its position) must leave the cell alone:
// sync_resolve_cell must not see the prompt's own existing entry as a
// collision with itself.
#[test]
fn apply_md_placement_is_idempotent_for_the_prompts_own_current_cell() {
    let mut settings = Settings::default();
    let mut view = test_view("v1");
    view.layouts.insert(grid_key(view.cols, view.rows), HashMap::from([("p1".to_string(), [1, 1])]));
    settings.views.push(view);
    let fields = HashMap::from([
        ("view".to_string(), "V1".to_string()),
        ("grid".to_string(), grid_key(default_cols(), default_rows())),
        ("cell".to_string(), "1,1".to_string()),
    ]);
    apply_md_placement(&mut settings, "p1", &fields);
    let key = grid_key(default_cols(), default_rows());
    assert_eq!(
        settings.views[0].layouts.get(&key).and_then(|m| m.get("p1")),
        Some(&[1, 1]),
        "the prompt's own current cell must never read as occupied by itself"
    );
}

// A field that is PRESENT but empty ("tile_folder: ") is a deliberate "left
// this folder" from the writer, distinct from the key being absent entirely
// (an older file, untouched). It must actually remove existing local
// membership, or a folder left on one machine is silently restored by the
// other machine's own echo on the next poll.
#[test]
fn apply_md_placement_leaves_a_tile_folder_on_an_explicit_empty_field() {
    let mut settings = Settings::default();
    settings.views.push(test_view("v1"));
    settings.tile_folders.push(test_tile_folder("f1", "v1", [0, 0], &["p1", "p2"]));
    let fields = HashMap::from([
        ("view".to_string(), "V1".to_string()),
        ("grid".to_string(), grid_key(default_cols(), default_rows())),
        ("cell".to_string(), "3,3".to_string()),
        ("tile_folder".to_string(), String::new()),
    ]);
    let (placed, folders_touched, _) = apply_md_placement(&mut settings, "p1", &fields);
    assert!(placed);
    assert!(folders_touched);
    assert!(!settings.tile_folders[0].members.iter().any(|m| m == "p1"));
    let key = grid_key(default_cols(), default_rows());
    assert_eq!(settings.views[0].layouts.get(&key).and_then(|m| m.get("p1")), Some(&[3, 3]));
}

fn settings_with_pill_folder() -> Settings {
    let mut settings = Settings::default();
    settings.floating.insert("p1".to_string(), Pos { x: 0, y: 0, ..Default::default() });
    settings.float_folders.push(FloatFolder {
        id: "ff1".into(),
        name: "Pills".into(),
        pos: Pos { x: 0, y: 0, ..Default::default() },
        scale: 1.0,
        members: vec!["p1".to_string(), "p2".to_string()],
    });
    settings
}

// An empty value is what a machine writes that never had the prompt in a pill folder, and what a
// version from before the removal marker writes for every one: it must not take the prompt out.
#[test]
fn an_empty_float_folder_field_alone_never_removes_a_prompt() {
    let mut settings = settings_with_pill_folder();
    let fields = HashMap::from([("float_folder".to_string(), String::new())]);
    let (_, folders_touched, _) = apply_md_placement(&mut settings, "p1", &fields);
    assert!(!folders_touched);
    assert!(settings.float_folders[0].members.iter().any(|m| m == "p1"));
}

#[test]
fn the_removal_marker_takes_the_prompt_out_of_its_pill_folder() {
    let mut settings = settings_with_pill_folder();
    settings.sync_float_members.insert("p1".to_string());
    let fields = HashMap::from([
        ("float_folder".to_string(), String::new()),
        ("float_folder_removed".to_string(), "1".to_string()),
    ]);
    let (_, folders_touched, _) = apply_md_placement(&mut settings, "p1", &fields);
    assert!(folders_touched);
    assert!(!settings.float_folders[0].members.iter().any(|m| m == "p1"));
    assert!(!settings.sync_float_members.contains("p1"), "the removal is settled here as well");
}

#[test]
fn only_a_prompt_taken_out_of_a_pill_folder_here_writes_the_removal_marker() {
    let p = prompt_named("p1");
    let mut settings = Settings::default();
    // Never in a folder on this machine: its file says nothing about leaving.
    let placement = sync_placement_for(&p, &settings);
    assert!(!placement.float_removed);
    assert!(!prompt_to_md(&p, &placement).contains("float_folder_removed"));
    // Was in one (recorded), not any more: the marker is written.
    settings.sync_float_members.insert("p1".to_string());
    let placement = sync_placement_for(&p, &settings);
    assert!(placement.float_removed);
    assert!(prompt_to_md(&p, &placement).contains("float_folder: \nfloat_folder_removed: 1\n"));
    // Back in a folder: the name is written, no marker.
    let mut settings = settings_with_pill_folder();
    settings.sync_float_members.insert("p1".to_string());
    let placement = sync_placement_for(&p, &settings);
    assert_eq!(placement.float_folder, "Pills");
    assert!(!placement.float_removed);
}

#[test]
fn the_pill_folder_record_follows_the_folders_and_forgets_deleted_prompts() {
    let mut settings = settings_with_pill_folder();
    let prompts = vec![prompt_named("p1"), prompt_named("p3")];
    note_float_members(&mut settings, &prompts);
    assert!(settings.sync_float_members.contains("p1"));
    assert!(!settings.sync_float_members.contains("p2"), "p2 is no prompt here");
    settings.float_folders[0].members.clear();
    note_float_members(&mut settings, &prompts);
    assert!(settings.sync_float_members.contains("p1"), "a prompt taken out stays recorded until the removal is written");
    note_float_members(&mut settings, &[prompt_named("p3")]);
    assert!(settings.sync_float_members.is_empty());
}

#[test]
fn a_change_of_the_pill_folder_record_is_reported_so_it_gets_saved() {
    let mut settings = settings_with_pill_folder();
    let prompts = vec![prompt_named("p1")];
    assert!(note_float_members(&mut settings, &prompts), "a new id changes the record");
    assert!(!note_float_members(&mut settings, &prompts), "nothing new, nothing to save");
    assert!(note_float_members(&mut settings, &[prompt_named("p3")]), "a forgotten id changes it too");
    assert!(!note_float_members(&mut settings, &[prompt_named("p3")]));
    // A restart must bring the record back: it is part of the saved settings.
    settings.sync_float_members.insert("p1".to_string());
    let back: Settings = serde_json::from_str(&serde_json::to_string(&settings).unwrap()).unwrap();
    assert!(back.sync_float_members.contains("p1"));
}

// The record is saved by the same write that ends the folder sync's own note, and by the drop
// that puts a prompt into a pill folder here.
#[test]
fn the_pill_folder_record_is_saved_where_it_changes() {
    let sync = include_str!("../md_sync_write.rs").replace("\r\n", "\n");
    let at = sync.find("note_float_members(&mut store.settings, prompts)").expect("sync write notes members");
    assert!(sync[at..at + 300].contains("save_settings_soon()"), "a changed record is not saved");
    let folders = include_str!("../folders.rs").replace("\r\n", "\n");
    let drop = &folders[folders.find("fn float_folder_drop(").unwrap()..];
    let drop = &drop[..drop.find("\n}\n").unwrap()];
    assert!(drop.contains("note_float_members("), "a local join is not recorded");
}

// A field the key is entirely ABSENT for (as opposed to present-but-empty)
// means "this file predates the six placement fields": must NOT be read as a
// leave instruction, or every legacy sync file would strip every prompt out
// of every folder the moment this version first polls it.
#[test]
fn apply_md_placement_never_treats_a_missing_field_as_a_leave() {
    let mut settings = Settings::default();
    settings.tile_folders.push(test_tile_folder("f1", "v1", [0, 0], &["p1", "p2"]));
    let fields = HashMap::new(); // no tile_folder / float_folder key at all
    let (_, folders_touched, _) = apply_md_placement(&mut settings, "p1", &fields);
    assert!(!folders_touched);
    assert!(settings.tile_folders[0].members.iter().any(|m| m == "p1"));
}

// An unusable folder name (rejected by folder_name_of) must fall through to
// plain grid placement instead of claiming grid_placed=true for nothing: a
// brand-new prompt imported this way would otherwise land nowhere at all,
// invisible in every view.
#[test]
fn apply_md_placement_falls_back_to_the_grid_when_the_folder_name_is_rejected() {
    let mut settings = Settings::default();
    settings.views.push(test_view("v1"));
    let too_long = "x".repeat(MAX_FOLDER_NAME + 1);
    let fields = HashMap::from([
        ("view".to_string(), "V1".to_string()),
        ("grid".to_string(), grid_key(default_cols(), default_rows())),
        ("cell".to_string(), "0,0".to_string()),
        ("tile_folder".to_string(), too_long),
    ]);
    let (placed, folders_touched, _) = apply_md_placement(&mut settings, "p1", &fields);
    assert!(placed, "grid fields were valid - must not report nothing placed");
    assert!(!folders_touched);
    assert!(settings.tile_folders.is_empty());
    let key = grid_key(default_cols(), default_rows());
    assert_eq!(settings.views[0].layouts.get(&key).and_then(|m| m.get("p1")), Some(&[0, 0]));
}

// A folder name is only unique WITHIN its own view: matching by name alone
// merged two same-named folders from different views into whichever the scan
// found first.
#[test]
fn sync_join_tile_folder_scopes_by_view_not_just_name() {
    let mut settings = Settings {
        views: vec![test_view("v1"), test_view("v2")],
        ..Default::default()
    };
    settings.tile_folders = vec![test_tile_folder("f1", "v1", [0, 0], &["a"])];
    settings.tile_folders[0].name = "Work".to_string();

    // Same name, DIFFERENT view -> must NOT merge into v1's folder.
    let ok = sync_join_tile_folder(&mut settings, "b", "Work", "", "v2", Some([0, 0]));
    assert!(ok);
    assert_eq!(settings.tile_folders.len(), 2, "same name in a different view must not merge");
    let v1_folder = settings.tile_folders.iter().find(|f| f.view_id == "v1").unwrap();
    let v2_folder = settings.tile_folders.iter().find(|f| f.view_id == "v2").unwrap();
    assert_eq!(v1_folder.members, vec!["a".to_string()]);
    assert_eq!(v2_folder.members, vec!["b".to_string()]);

    // Same name, SAME view -> must merge.
    let ok2 = sync_join_tile_folder(&mut settings, "c", "Work", "", "v1", Some([0, 0]));
    assert!(ok2);
    let v1_folder2 = settings.tile_folders.iter().find(|f| f.view_id == "v1").unwrap();
    assert!(v1_folder2.members.contains(&"c".to_string()));
    assert_eq!(settings.tile_folders.len(), 2, "the same-view join must still merge, not add a third folder");
}

// A folder whose members arrive in separate poll cycles (a cloud provider has
// no ordering/batching guarantee between two machines) must survive at 1
// member instead of being dissolved before the second file ever lands.
#[test]
fn sync_normalize_tile_folders_tolerates_a_still_forming_one_member_folder() {
    let ids = vec!["p1".to_string()];
    let view_ids = vec!["v1".to_string()];
    let mut folders = vec![test_tile_folder("f1", "v1", [0, 0], &["p1"])];
    sync_normalize_tile_folders(&mut folders, &ids, &view_ids);
    assert_eq!(folders.len(), 1, "a still-forming folder must survive a sync-triggered normalize");
    // But a genuinely empty folder (its only member vanished) still goes:
    // and the general, UI-facing normalize still dissolves anything under 2.
    let mut empty = vec![test_tile_folder("f2", "v1", [1, 0], &["gone"])];
    sync_normalize_tile_folders(&mut empty, &ids, &view_ids);
    assert!(empty.is_empty());
    let mut general = vec![test_tile_folder("f3", "v1", [0, 0], &["p1"])];
    normalize_tile_folders(&mut general, &ids, &view_ids);
    assert!(general.is_empty(), "the UI-facing normalize must keep dissolving a real 1-member folder");
}

#[test]
fn sync_normalize_float_folders_tolerates_a_still_forming_one_member_folder() {
    let ids = vec!["p1".to_string()];
    let mut folders = vec![FloatFolder {
        id: "f1".into(),
        name: "Team".into(),
        pos: Pos { x: 0, y: 0, ..Default::default() },
        scale: 1.0,
        members: vec!["p1".to_string()],
    }];
    sync_normalize_float_folders(&mut folders, &ids);
    assert_eq!(folders.len(), 1);
    let mut general = vec![FloatFolder {
        id: "f2".into(),
        name: "Team".into(),
        pos: Pos { x: 0, y: 0, ..Default::default() },
        scale: 1.0,
        members: vec!["p1".to_string()],
    }];
    normalize_float_folders(&mut general, &ids);
    assert!(general.is_empty());
}
