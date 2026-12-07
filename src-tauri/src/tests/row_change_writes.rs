use super::diff_writes_common::*;
use super::*;

// The narrow write of one prompt command (see RowChange): it writes the rows of that prompt and
// nothing else, leaves the stored table exactly where a full save of the same list would, and
// declines, writing nothing, whenever the row map cannot vouch for the tables.

fn serialized() -> usize {
    ROWS_SERIALIZED.with(|c| c.get())
}

fn reset_serialized() {
    ROWS_SERIALIZED.with(|c| c.set(0));
}

fn ids(conn: &Connection, table: &str) -> Vec<String> {
    stored_rows(conn, table).into_iter().map(|(id, _, _)| id).collect()
}

fn seeded(n: usize) -> (Connection, WrittenRows, Vec<Prompt>) {
    let mut conn = row_test_db();
    let mut written = WrittenRows::new();
    let prompts = numbered_prompts(n);
    db_write_prompts_and_trash(&mut conn, &prompts, &[], &mut written).unwrap();
    (conn, written, prompts)
}

// A full save of the same lists afterwards finds nothing to do: no row printed, nothing renumbered.
fn assert_full_save_is_a_no_op(conn: &mut Connection, written: &mut WrittenRows, live: &[Prompt], trash: &[Prompt]) {
    let before = (stored_rows(conn, "prompts"), stored_rows(conn, "trash"));
    reset_serialized();
    db_write_prompts_and_trash(conn, live, trash, written).unwrap();
    assert_eq!(serialized(), 0, "a full save after a narrow write prints no row");
    assert_eq!((stored_rows(conn, "prompts"), stored_rows(conn, "trash")), before, "and changes no stored row");
}

#[test]
fn an_edit_writes_one_row_and_a_full_save_agrees() {
    let (mut conn, mut written, mut prompts) = seeded(300);
    let before = stored_rows(&conn, "prompts");
    prompts[123].name = "Renamed".into();
    reset_serialized();
    let delta = db_write_row_change(&mut conn, RowChange::Edited("id123"), &prompts[123], 300, 0, &mut written).unwrap().unwrap();
    assert_eq!(serialized(), 1, "one row printed, not three hundred");
    assert_eq!(delta.changed, ["id123"]);
    assert!(delta.removed.is_empty());
    let after = stored_rows(&conn, "prompts");
    for (b, a) in before.iter().zip(&after) {
        assert_eq!((&a.0, a.1), (&b.0, b.1), "ids and positions stay");
        assert_eq!(a.2 == b.2, a.0 != "id123", "only the edited row got new bytes");
    }
    assert_eq!(stored_prompt(&after[123].2).name, "Renamed");
    assert_full_save_is_a_no_op(&mut conn, &mut written, &prompts, &[]);
}

#[test]
fn an_edit_that_changes_nothing_stored_writes_no_row() {
    let (mut conn, mut written, prompts) = seeded(20);
    let before = stored_rows(&conn, "prompts");
    reset_serialized();
    let delta = db_write_row_change(&mut conn, RowChange::Edited("id005"), &prompts[5], 20, 0, &mut written).unwrap().unwrap();
    assert_eq!(delta, Default::default());
    assert_eq!(stored_rows(&conn, "prompts"), before);
}

#[test]
fn an_add_lands_at_the_end_and_a_full_save_agrees() {
    let (mut conn, mut written, mut prompts) = seeded(50);
    prompts.push(test_prompt("fresh"));
    reset_serialized();
    let delta = db_write_row_change(&mut conn, RowChange::Added("fresh"), &prompts[50], 51, 0, &mut written).unwrap().unwrap();
    assert_eq!(serialized(), 1);
    assert_eq!(delta.changed, ["fresh"]);
    assert_eq!(ids(&conn, "prompts").last().map(String::as_str), Some("fresh"));
    assert_full_save_is_a_no_op(&mut conn, &mut written, &prompts, &[]);
}

#[test]
fn a_delete_moves_one_row_to_the_front_of_the_trash_without_renumbering() {
    let (mut conn, mut written, mut prompts) = seeded(60);
    let old = test_prompt("old-entry");
    db_write_prompts_and_trash(&mut conn, &prompts, std::slice::from_ref(&old), &mut written).unwrap();
    let before = stored_rows(&conn, "prompts");
    let gone = prompts.remove(10);
    reset_serialized();
    let delta = db_write_row_change(&mut conn, RowChange::Trashed(&gone.id), &gone, 59, 2, &mut written).unwrap().unwrap();
    assert_eq!(serialized(), 1, "only the trashed prompt is printed");
    assert_eq!(delta.removed, std::slice::from_ref(&gone.id));
    assert!(delta.changed.is_empty());
    let after = stored_rows(&conn, "prompts");
    assert_eq!(after.len(), 59);
    for row in &after {
        let was = before.iter().find(|b| b.0 == row.0).unwrap();
        assert_eq!(row, was, "no remaining prompt is rewritten or moved: {}", row.0);
    }
    assert_eq!(ids(&conn, "trash"), [gone.id.clone(), "old-entry".to_string()], "the front of the trash");
    let live = ids(&conn, "prompts");
    assert_eq!(live, prompts.iter().map(|p| p.id.clone()).collect::<Vec<_>>());
    assert_full_save_is_a_no_op(&mut conn, &mut written, &prompts, &[gone, old]);
}

#[test]
fn a_restore_puts_the_prompt_at_the_end_and_a_full_save_agrees() {
    let (mut conn, mut written, mut prompts) = seeded(40);
    let gone = prompts.remove(3);
    db_write_prompts_and_trash(&mut conn, &prompts, std::slice::from_ref(&gone), &mut written).unwrap();
    // Back under the same id, then under a new one (the old id was taken in the meantime).
    for back in [gone.id.clone(), "renewed".to_string()] {
        let mut live = prompts.clone();
        let mut returned = gone.clone();
        returned.id = back.clone();
        live.push(returned.clone());
        reset_serialized();
        let delta = db_write_row_change(&mut conn, RowChange::Restored { from: &gone.id, id: &back }, &returned, 40, 0, &mut written).unwrap().unwrap();
        assert_eq!(serialized(), 1);
        assert_eq!(delta.changed, std::slice::from_ref(&back));
        assert_eq!(ids(&conn, "prompts").last(), Some(&back), "at the end of the list");
        assert!(ids(&conn, "trash").is_empty(), "the trash entry is gone");
        assert_full_save_is_a_no_op(&mut conn, &mut written, &live, &[]);
        // Undo for the second round.
        db_write_prompts_and_trash(&mut conn, &prompts, std::slice::from_ref(&gone), &mut written).unwrap();
    }
}

#[test]
fn a_delete_in_the_middle_keeps_the_order_a_fresh_load_sees() {
    let (mut conn, mut written, mut prompts) = seeded(30);
    for at in [5usize, 0, 20, 10] {
        let gone = prompts.remove(at);
        let trash_len = stored_rows(&conn, "trash").len() + 1;
        db_write_row_change(&mut conn, RowChange::Trashed(&gone.id), &gone, prompts.len(), trash_len, &mut written).unwrap().unwrap();
    }
    let rows = stored_rows(&conn, "prompts");
    assert!(rows.windows(2).all(|w| w[0].1 < w[1].1), "positions still strictly rise");
    assert_eq!(rows.iter().map(|r| r.0.clone()).collect::<Vec<_>>(), prompts.iter().map(|p| p.id.clone()).collect::<Vec<_>>());
    // A move in the middle (a drag) renumbers once, and the stored order follows the list.
    prompts.swap(2, 15);
    db_write_prompts_and_trash(&mut conn, &prompts, &[], &mut written).unwrap_or(());
    let rows = stored_rows(&conn, "prompts");
    assert_eq!(rows.iter().map(|r| r.0.clone()).collect::<Vec<_>>(), prompts.iter().map(|p| p.id.clone()).collect::<Vec<_>>());
}

#[test]
fn a_narrow_write_declines_what_the_row_map_cannot_vouch_for() {
    let (mut conn, mut written, mut prompts) = seeded(10);
    let mut edited = prompts[4].clone();
    edited.name = "Changed".into();

    // The map was voided (the tables changed behind the writer's back).
    let stored = stored_rows(&conn, "prompts");
    written.invalidate_all();
    assert!(db_write_row_change(&mut conn, RowChange::Edited("id004"), &edited, 10, 0, &mut written).unwrap().is_none());
    assert_eq!(stored_rows(&conn, "prompts"), stored, "nothing written");
    written = WrittenRows::new();
    db_write_prompts_and_trash(&mut conn, &prompts, &[], &mut written).unwrap();
    let stored = stored_rows(&conn, "prompts"); // sealed afresh by the full write

    // The list has a size the change cannot explain (another prompt came or went unsaved).
    assert!(db_write_row_change(&mut conn, RowChange::Edited("id004"), &edited, 11, 0, &mut written).unwrap().is_none());
    prompts.push(test_prompt("extra"));
    assert!(db_write_row_change(&mut conn, RowChange::Added("extra"), &prompts[10], 12, 0, &mut written).unwrap().is_none());
    // An added id the map already knows, a trashed id it does not.
    assert!(db_write_row_change(&mut conn, RowChange::Added("id001"), &prompts[1], 11, 0, &mut written).unwrap().is_none());
    assert!(db_write_row_change(&mut conn, RowChange::Trashed("nobody"), &prompts[10], 9, 1, &mut written).unwrap().is_none());
    assert!(db_write_row_change(&mut conn, RowChange::Restored { from: "nobody", id: "x" }, &prompts[10], 11, 0, &mut written).unwrap().is_none());
    assert_eq!(stored_rows(&conn, "prompts"), stored, "nothing written by any declined change");

    // The map says the row exists, the table does not: the UPDATE touches no row, the write is
    // rolled back and declined.
    conn.execute("DELETE FROM prompts WHERE id = 'id004'", []).unwrap();
    assert!(db_write_row_change(&mut conn, RowChange::Edited("id004"), &edited, 10, 0, &mut written).unwrap().is_none());
    assert_eq!(ids(&conn, "prompts").len(), 9);
}

#[test]
fn a_write_alongside_the_rows_shares_their_transaction() {
    let (mut conn, mut written, prompts) = seeded(10);
    conn.execute_batch("CREATE TABLE marker(n INTEGER)").unwrap();
    let mark = |c: &Connection| c.execute("INSERT INTO marker VALUES (1)", []).map(|_| ());
    let count = |c: &Connection| c.query_row("SELECT COUNT(*) FROM marker", [], |r| r.get::<_, i64>(0)).unwrap();

    let mut edited = prompts[2].clone();
    edited.name = "Changed".into();
    assert!(db_write_row_change_with(&mut conn, RowChange::Edited("id002"), &edited, 10, 0, &mut written, &mark).unwrap().is_some());
    assert_eq!(count(&conn), 1, "it landed with the rows");

    // A change the narrow write declines rolls the other write back with it.
    assert!(db_write_row_change_with(&mut conn, RowChange::Edited("id002"), &edited, 99, 0, &mut written, &mark).unwrap().is_none());
    // One that fails halfway does too.
    conn.execute("DELETE FROM prompts WHERE id = 'id002'", []).unwrap();
    assert!(db_write_row_change_with(&mut conn, RowChange::Edited("id002"), &prompts[2], 10, 0, &mut written, &mark).unwrap().is_none());
    assert_eq!(count(&conn), 1, "a declined change leaves no trace of the other write");
}
