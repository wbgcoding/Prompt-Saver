use super::*;

// A load seeds the row map from the rows' content. These pin what that must keep true: a save
// right after a load rewrites nothing, whatever layout the stored text had.

#[test]
fn a_save_straight_after_a_load_rewrites_no_row() {
    let mut conn = row_test_db();
    let live = numbered_prompts(30);
    let bin: Vec<Prompt> = numbered_prompts(5).into_iter().map(|p| Prompt { id: format!("t{}", p.id), ..p }).collect();
    let mut written = WrittenRows::new();
    db_write_prompts_and_trash(&mut conn, &live, &bin, &mut written).unwrap();

    let mut loaded = WrittenRows::new();
    let (rows, _settings, _plain, failures, _unreadable) = db_load(&conn, &mut loaded);
    let (trash, trash_failures, _) = db_load_trash(&conn, &mut loaded);
    assert_eq!((rows.len(), trash.len(), failures, trash_failures), (30, 5, 0, 0));

    let before = (stored_rows(&conn, "prompts"), stored_rows(&conn, "trash"));
    db_write_prompts_and_trash(&mut conn, &rows, &trash, &mut loaded).unwrap();
    let after = (stored_rows(&conn, "prompts"), stored_rows(&conn, "trash"));
    if sealing_is_randomised() {
        assert!(before == after, "a load followed by a save must leave every stored blob as it was");
    }
    assert_eq!(after.0.len(), 30);
    assert_eq!(after.1.len(), 5);
}

#[test]
fn a_row_stored_in_another_layout_is_not_rewritten_for_that_alone() {
    let mut conn = row_test_db();
    let prompts = numbered_prompts(3);
    let mut written = WrittenRows::new();
    db_write_prompts(&mut conn, &prompts, &mut written).unwrap();
    // Row 1 as an older build might have printed it: same content, other text.
    let odd = serde_json::to_string_pretty(&prompts[1]).unwrap();
    conn.execute("UPDATE prompts SET data = ?1 WHERE id = 'id001'", params![enc_str(&odd)]).unwrap();
    let before = stored_rows(&conn, "prompts");

    let mut loaded = WrittenRows::new();
    let (rows, ..) = db_load(&conn, &mut loaded);
    assert_eq!(rows.len(), 3);
    db_write_prompts(&mut conn, &rows, &mut loaded).unwrap();
    let after = stored_rows(&conn, "prompts");
    assert!(before == after || !sealing_is_randomised(), "same content: nothing is written");
    assert_eq!(as_json(&stored_prompt(&after[1].2)), as_json(&prompts[1]));
}
