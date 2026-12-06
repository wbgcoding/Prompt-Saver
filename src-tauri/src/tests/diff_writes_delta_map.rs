use super::diff_writes_common::*;
use super::*;

// The row map a save keeps (see WrittenRows) is changed by the delta of each committed write, not
// rebuilt: these pin that the delta lands exactly where a rebuild would, and that a table too
// large for the serial path (signatures on all cores) is compared the same way.

fn serialized() -> usize {
    ROWS_SERIALIZED.with(|c| c.get())
}

fn reset_serialized() {
    ROWS_SERIALIZED.with(|c| c.set(0));
}

// 700 rows: above the row count where signatures are taken on several threads.
const BIG: usize = 700;

fn ids(conn: &Connection, table: &str) -> Vec<String> {
    stored_rows(conn, table).into_iter().map(|(id, _, _)| id).collect()
}

#[test]
fn one_edit_in_a_large_table_prints_exactly_that_row() {
    let mut conn = row_test_db();
    let mut prompts = numbered_prompts(BIG);
    let mut written = WrittenRows::new();
    db_write_prompts(&mut conn, &prompts, &mut written).unwrap();
    for i in [0, 1, 255, 256, 511, 512, BIG - 1] {
        prompts[i].text.push('x');
        reset_serialized();
        let delta = db_write_prompts_delta(&mut conn, &prompts, &mut written).unwrap();
        assert_eq!(serialized(), 1, "edit of row {i}: one row printed");
        assert_eq!(delta.changed, vec![prompts[i].id.clone()]);
        assert!(delta.removed.is_empty());
    }
    reset_serialized();
    db_write_prompts(&mut conn, &prompts, &mut written).unwrap();
    assert_eq!(serialized(), 0, "after the edits a save prints nothing");
}

#[test]
fn a_changed_field_anywhere_in_a_row_is_seen() {
    let mut conn = row_test_db();
    let mut prompts = numbered_prompts(BIG);
    let mut written = WrittenRows::new();
    db_write_prompts(&mut conn, &prompts, &mut written).unwrap();
    let edits: [fn(&mut Prompt); 8] = [
        |p| p.name.push('!'),
        |p| p.color = "#123456".into(),
        |p| p.image = "data:image/png;base64,AAAA".into(),
        |p| p.favorite = !p.favorite,
        |p| p.tags.push("t".into()),
        |p| p.variants.push("v".into()),
        |p| p.pdf_page += 1,
        |p| p.secret = !p.secret,
    ];
    for (k, edit) in edits.iter().enumerate() {
        edit(&mut prompts[300 + k]);
        reset_serialized();
        db_write_prompts(&mut conn, &prompts, &mut written).unwrap();
        assert_eq!(serialized(), 1, "edit kind {k} must be written");
    }
}

#[test]
fn a_deleted_row_leaves_the_map_and_is_reported() {
    let mut conn = row_test_db();
    let mut prompts = numbered_prompts(BIG);
    let mut written = WrittenRows::new();
    db_write_prompts(&mut conn, &prompts, &mut written).unwrap();
    let gone = prompts.remove(10);
    let delta = db_write_prompts_delta(&mut conn, &prompts, &mut written).unwrap();
    assert_eq!(delta.removed, vec![gone.id.clone()]);
    assert!(!ids(&conn, "prompts").contains(&gone.id));
    assert_eq!(written.table("prompts").len(), BIG - 1, "the map follows the rows");
    assert!(!written.table("prompts").contains_key(&gone.id));
    // Put it back: it is new again, so it is inserted.
    prompts.insert(10, gone.clone());
    let delta = db_write_prompts_delta(&mut conn, &prompts, &mut written).unwrap();
    assert_eq!(delta.changed, vec![gone.id.clone()]);
    assert_eq!(ids(&conn, "prompts").len(), BIG);
}

#[test]
fn a_row_another_process_removed_leaves_the_map_without_error() {
    let mut conn = row_test_db();
    let prompts = numbered_prompts(40);
    let mut written = WrittenRows::new();
    db_write_prompts(&mut conn, &prompts, &mut written).unwrap();
    // The table loses a row this process listed, and this process drops the same row.
    conn.execute("DELETE FROM prompts WHERE id = 'id005'", []).unwrap();
    let mut kept = prompts.clone();
    kept.remove(5);
    let delta = db_write_prompts_delta(&mut conn, &kept, &mut written).unwrap();
    assert!(delta.removed.is_empty(), "nothing was left to delete");
    assert_eq!(written.table("prompts").len(), 39, "the map no longer lists the vanished row");
    assert!(!written.table("prompts").contains_key("id005"));
}

#[test]
fn a_row_missing_from_the_table_is_written_again_although_the_map_lists_it() {
    let mut conn = row_test_db();
    let prompts = numbered_prompts(BIG);
    let mut written = WrittenRows::new();
    db_write_prompts(&mut conn, &prompts, &mut written).unwrap();
    conn.execute("DELETE FROM prompts WHERE id = 'id123'", []).unwrap();
    reset_serialized();
    db_write_prompts(&mut conn, &prompts, &mut written).unwrap();
    assert_eq!(serialized(), 1);
    assert_eq!(ids(&conn, "prompts").len(), BIG);
}

#[test]
fn moved_rows_only_change_their_position() {
    let mut conn = row_test_db();
    let mut prompts = numbered_prompts(BIG);
    let mut written = WrittenRows::new();
    db_write_prompts(&mut conn, &prompts, &mut written).unwrap();
    prompts.swap(3, 600);
    reset_serialized();
    let delta = db_write_prompts_delta(&mut conn, &prompts, &mut written).unwrap();
    assert_eq!(serialized(), 0, "a move prints no row");
    assert!(delta.changed.is_empty());
    let stored = ids(&conn, "prompts");
    let expected: Vec<String> = prompts.iter().map(|p| p.id.clone()).collect();
    assert_eq!(stored, expected);
}

#[test]
fn a_repeated_id_is_refused_and_leaves_table_and_map_alone() {
    let mut conn = row_test_db();
    let prompts = numbered_prompts(BIG);
    let mut written = WrittenRows::new();
    db_write_prompts(&mut conn, &prompts, &mut written).unwrap();
    let before = stored_rows(&conn, "prompts");
    let mut bad = prompts.clone();
    bad[400].id = bad[2].id.clone();
    bad[2].text = "edited too".into();
    assert!(db_write_prompts(&mut conn, &bad, &mut written).is_err());
    assert_eq!(stored_rows(&conn, "prompts"), before, "nothing was written");
    reset_serialized();
    db_write_prompts(&mut conn, &prompts, &mut written).unwrap();
    assert_eq!(serialized(), 0, "the map still describes the table");
}

#[test]
fn forgetting_the_hashes_rewrites_every_row_and_keeps_deletes_working() {
    let mut conn = row_test_db();
    let mut prompts = numbered_prompts(BIG);
    let mut written = WrittenRows::new();
    db_write_prompts(&mut conn, &prompts, &mut written).unwrap();
    written.invalidate_all();
    prompts.remove(0);
    reset_serialized();
    let delta = db_write_prompts_delta(&mut conn, &prompts, &mut written).unwrap();
    assert_eq!(serialized(), BIG - 1, "every row is rewritten");
    assert_eq!(delta.removed, vec!["id000".to_string()], "a row the process knew is still deleted");
}

#[test]
fn prompts_and_trash_keep_separate_maps() {
    let mut conn = row_test_db();
    let both = numbered_prompts(5);
    let mut written = WrittenRows::new();
    db_write_prompts(&mut conn, &both, &mut written).unwrap();
    // The same ids live in the trash as well: neither half may disturb the other.
    db_write_trash(&mut conn, &both[..2], &mut written).unwrap();
    assert_eq!(written.table("prompts").len(), 5);
    assert_eq!(written.table("trash").len(), 2);
    db_write_trash(&mut conn, &[], &mut written).unwrap();
    assert_eq!(written.table("prompts").len(), 5);
    assert!(written.table("trash").is_empty());
    assert_eq!(ids(&conn, "prompts").len(), 5);
}

// The strongest form of the rule above: after a mixed run of saves the map a save kept equals the
// one a fresh load of the same file builds.
#[test]
fn the_kept_map_equals_a_fresh_load_after_mixed_saves() {
    let mut conn = row_test_db();
    let mut prompts = numbered_prompts(BIG);
    let mut trash = Vec::new();
    let mut written = WrittenRows::new();
    db_write_prompts_and_trash(&mut conn, &prompts, &trash, &mut written).unwrap();
    // Edit, move, add, delete and a move into the trash, one save each.
    prompts[10].text.push('x');
    db_write_prompts(&mut conn, &prompts, &mut written).unwrap();
    prompts.swap(3, 600);
    db_write_prompts(&mut conn, &prompts, &mut written).unwrap();
    let mut extra = numbered_prompts(BIG + 2);
    prompts.push(extra.pop().unwrap());
    db_write_prompts(&mut conn, &prompts, &mut written).unwrap();
    prompts.remove(42);
    db_write_prompts(&mut conn, &prompts, &mut written).unwrap();
    trash.push(prompts.remove(7));
    db_write_prompts_and_trash(&mut conn, &prompts, &trash, &mut written).unwrap();
    // A row another process removed, next to a local delete in the same save.
    let foreign = prompts[100].id.clone();
    conn.execute("DELETE FROM prompts WHERE id = ?1", [&foreign]).unwrap();
    prompts.retain(|p| p.id != foreign);
    prompts.remove(200);
    db_write_prompts(&mut conn, &prompts, &mut written).unwrap();

    let mut fresh = WrittenRows::new();
    let (loaded, ..) = db_load(&conn, &mut fresh);
    let (loaded_trash, ..) = db_load_trash(&conn, &mut fresh);
    assert_eq!(loaded_trash.len(), trash.len());
    assert_eq!(loaded.len(), prompts.len());
    assert_eq!(written.table("prompts"), fresh.table("prompts"));
    assert_eq!(written.table("trash"), fresh.table("trash"));
}

#[test]
fn a_save_adds_the_order_index_to_a_database_without_it() {
    let mut conn = row_test_db();
    let has_index = |conn: &Connection, name: &str| -> bool {
        conn.query_row("SELECT count(*) FROM sqlite_master WHERE type = 'index' AND name = ?1", [name], |r| r.get::<_, i64>(0))
            .unwrap()
            == 1
    };
    assert!(!has_index(&conn, "prompts_ord"));
    let prompts = numbered_prompts(3);
    db_write_prompts(&mut conn, &prompts, &mut WrittenRows::new()).unwrap();
    assert!(has_index(&conn, "prompts_ord"));
}
