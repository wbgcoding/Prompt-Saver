use super::*;
use super::storage_common::*;

#[test]
fn undoing_a_batch_delete_restores_every_placement() {
    let mut store = placement_fixture();
    let ids: Vec<String> = ["p1", "p3", "p4"].iter().map(|s| s.to_string()).collect();
    let snapshot = capture_placements(&store.settings, &ids);
    move_batch_to_trash(&mut store, &ids, 100);
    assert!(store.settings.tile_folders.is_empty() && store.settings.float_folders.is_empty(), "both folders dissolved by the delete");
    assert!(!view_of(&store, "a").members.contains(&"p3".to_string()));
    // Another tile takes p3's old cell in view a before the undo.
    store.prompts.push(test_prompt("p9"));
    let a = store.settings.views.iter_mut().find(|v| v.id == "a").unwrap();
    a.members.push("p9".into());
    a.layouts.get_mut("4x3").unwrap().insert("p9".into(), [0, 0]);

    assert_eq!(restore_placed_core(&mut store, &snapshot, |_| true), Ok(3));
    assert!(store.trash.is_empty());
    let a = view_of(&store, "a");
    let b = view_of(&store, "b");
    assert_eq!(a.members[0], "p1", "member order kept for the view");
    assert!(a.members.contains(&"p3".to_string()) && a.members.contains(&"p4".to_string()));
    assert_eq!(b.members, vec!["p3".to_string(), "p6".to_string()], "the second view membership is back");
    assert_eq!(b.layouts["4x3"].get("p3"), Some(&[1, 1]), "its cell in the second view is back");
    let la = &a.layouts["4x3"];
    assert_eq!(la.get("p9"), Some(&[0, 0]), "the tile that took the cell stays");
    let p3_cell = la.get("p3").copied().expect("p3 is on the grid again");
    assert_ne!(p3_cell, [0, 0], "a taken cell falls back to a free one");
    let mut cells: Vec<[u32; 2]> = la.values().copied().collect();
    cells.sort();
    cells.dedup();
    assert_eq!(cells.len(), la.len(), "no two tiles share a cell");
    assert!(!la.contains_key("p1"), "a folder member owns no cell");
    let tf = &store.settings.tile_folders[0];
    assert_eq!((tf.id.as_str(), tf.cell, tf.members.clone()), ("tf", [2, 0], vec!["p1".to_string(), "p2".to_string()]));
    assert_eq!(store.settings.float_folders[0].members, vec!["p4".to_string(), "p5".to_string()]);
    assert_eq!(store.settings.floating.get("p3").map(|p| (p.x, p.y)), Some((40, 50)));
    assert_eq!(store.settings.float_scale.get("p3"), Some(&1.5));
}

#[test]
fn a_failed_batch_undo_leaves_the_trash_and_settings_untouched() {
    let mut store = placement_fixture();
    let ids: Vec<String> = vec!["p3".to_string(), "p4".to_string()];
    let snapshot = capture_placements(&store.settings, &ids);
    move_batch_to_trash(&mut store, &ids, 100);
    let members_before = view_of(&store, "a").members.clone();
    assert_eq!(restore_placed_core(&mut store, &snapshot, |_| false), Err("save-failed".to_string()));
    assert_eq!(store.trash.len(), 2);
    assert_eq!(store.prompts.len(), 4);
    assert_eq!(view_of(&store, "a").members, members_before);
    assert!(store.settings.floating.is_empty());
    assert_eq!(restore_placed_core(&mut store, &[], |_| true), Err("not-found".to_string()));
}

#[test]
fn prompts_and_trash_write_together_or_not_at_all() {
    // The whole point of the combined write - a failure partway through must
    // roll back BOTH tables, not just the one it failed on (the old two-
    // transaction version could durably commit prompts and then fail on trash,
    // stranding a moved prompt in neither table).
    let mut conn = Connection::open_in_memory().unwrap();
    conn.execute_batch(
        "CREATE TABLE prompts(id TEXT PRIMARY KEY, ord INTEGER NOT NULL, data TEXT NOT NULL);
             CREATE TABLE trash(id TEXT PRIMARY KEY, ord INTEGER NOT NULL, data TEXT NOT NULL);
             INSERT INTO prompts VALUES('before', 0, '{}');
             INSERT INTO trash VALUES('trashed-before', 0, '{}');",
    )
    .unwrap();
    let base = sample_prompts()[0].clone();
    let good_prompts = vec![Prompt { id: "a".into(), ..base.clone() }];
    // A duplicate id makes the second trash INSERT violate its PRIMARY KEY,
    // forcing the write to fail after the prompts half (same transaction)
    // already succeeded.
    let dup_trash = vec![
        Prompt { id: "dup".into(), ..base.clone() },
        Prompt { id: "dup".into(), ..base },
    ];
    let mut written = WrittenRows::new();
    assert!(db_write_prompts_and_trash(&mut conn, &good_prompts, &dup_trash, &mut written).is_err());
    assert!(
        written.is_empty(),
        "a write that never committed must not leave rows recorded as written"
    );
    let ids = |table: &str| -> Vec<String> {
        conn.prepare(&format!("SELECT id FROM {table} ORDER BY id"))
            .unwrap()
            .query_map([], |r| r.get(0))
            .unwrap()
            .flatten()
            .collect()
    };
    assert_eq!(
        ids("prompts"), vec!["before".to_string()],
        "a failed write must not touch prompts either, even though the prompts half alone would have succeeded"
    );
    assert_eq!(ids("trash"), vec!["trashed-before".to_string()]);
}

#[test]
fn pill_box_prefers_the_free_size_over_the_scale_box() {
    let p = test_prompt("p1");
    let mut s = Settings::default();
    assert_eq!(pill_box_of(&s, &p), pill_dims(is_image_prompt(&p), 1.0));
    s.float_scale.insert("p1".into(), 1.5);
    assert_eq!(pill_box_of(&s, &p), pill_dims(is_image_prompt(&p), 1.5));
    s.float_size.insert("p1".into(), [300.0, 60.0]);
    assert_eq!(pill_box_of(&s, &p), (300.0, 60.0));
}

#[test]
fn trash_round_trip_keeps_the_free_pill_size() {
    let mut store = placement_fixture();
    store.settings.float_size.insert("p3".into(), [210.0, 44.0]);
    let ids = vec!["p3".to_string()];
    let snapshot = capture_placements(&store.settings, &ids);
    assert_eq!(snapshot[0].float_size, Some([210.0, 44.0]));
    move_batch_to_trash(&mut store, &ids, 100);
    assert!(!store.settings.float_size.contains_key("p3"), "delete drops the free size");
    assert_eq!(restore_placed_core(&mut store, &snapshot, |_| true), Ok(1));
    assert_eq!(store.settings.float_size.get("p3"), Some(&[210.0, 44.0]));
}

#[test]
fn restoring_a_placement_over_a_live_id_takes_a_new_id() {
    let mut store = placement_fixture();
    let ids = vec!["p3".to_string()];
    let snapshot = capture_placements(&store.settings, &ids);
    move_batch_to_trash(&mut store, &ids, 100);
    let mut twin = store.trash[0].clone();
    twin.trashed_at = 0;
    store.prompts.push(twin);
    assert_eq!(restore_placed_core(&mut store, &snapshot, |_| true), Ok(1));
    let same_id = store.prompts.iter().filter(|p| p.id == "p3").count();
    assert_eq!(same_id, 1, "no second row with the live id");
    assert!(store.trash.is_empty());
}

#[test]
fn an_old_trash_entry_without_a_free_size_still_restores() {
    let old: PromptPlacement = serde_json::from_str(r#"{"id":"p3","float_scale":1.5}"#).expect("old snapshot parses");
    assert_eq!(old.float_size, None);
    let mut store = placement_fixture();
    let ids = vec!["p3".to_string()];
    move_batch_to_trash(&mut store, &ids, 100);
    assert_eq!(restore_placed_core(&mut store, &[old], |_| true), Ok(1));
    assert_eq!(store.settings.float_scale.get("p3"), Some(&1.5));
    assert!(!store.settings.float_size.contains_key("p3"));
}
