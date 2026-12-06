use super::*;

#[test]
fn changing_one_prompt_rewrites_exactly_one_row() {
    let mut conn = row_test_db();
    let mut prompts = numbered_prompts(200);
    let mut written = WrittenRows::new();
    db_write_prompts(&mut conn, &prompts, &mut written).unwrap();
    let before = stored_rows(&conn, "prompts");
    if sealing_is_randomised() {
        assert_ne!(
            enc_str("probe"),
            enc_str("probe"),
            "sealing must be randomised, or comparing blobs proves nothing below"
        );
    }
    prompts[42].name = "Renamed".into();
    db_write_prompts(&mut conn, &prompts, &mut written).unwrap();
    let after = stored_rows(&conn, "prompts");
    assert_eq!(after.len(), before.len());
    for (b, a) in before.iter().zip(after.iter()) {
        assert_eq!(a.0, b.0, "order must not change");
        assert_eq!(a.1, b.1, "positions must not change");
        if a.0 == "id042" {
            assert_ne!(a.2, b.2, "the edited prompt must actually be rewritten");
        } else {
            assert_eq!(a.2, b.2, "an untouched prompt must keep the exact bytes it had");
        }
    }
    assert_eq!(stored_prompt(&after[42].2).name, "Renamed");
}

#[test]
fn reordering_prompts_moves_them_without_rewriting_any_content() {
    let mut conn = row_test_db();
    let mut prompts = numbered_prompts(20);
    let mut written = WrittenRows::new();
    db_write_prompts(&mut conn, &prompts, &mut written).unwrap();
    let before: HashMap<String, String> =
        stored_rows(&conn, "prompts").into_iter().map(|(id, _, data)| (id, data)).collect();
    prompts.reverse();
    db_write_prompts(&mut conn, &prompts, &mut written).unwrap();
    let after = stored_rows(&conn, "prompts");
    assert_eq!(
        after.iter().map(|r| r.0.as_str()).collect::<Vec<_>>(),
        prompts.iter().map(|p| p.id.as_str()).collect::<Vec<_>>(),
        "the stored order must follow the new list"
    );
    for (i, row) in after.iter().enumerate() {
        assert_eq!(row.1, i as i64, "ord must be the row's new position");
        assert_eq!(&row.2, before.get(&row.0).unwrap(), "a move must not re-seal the content");
    }
}

#[test]
fn trashing_and_restoring_moves_exactly_one_row_between_the_tables() {
    let mut conn = row_test_db();
    let mut written = WrittenRows::new();
    let prompts = numbered_prompts(3);
    db_write_prompts_and_trash(&mut conn, &prompts, &[], &mut written).unwrap();
    let before = stored_rows(&conn, "prompts");

    let mut live = prompts.clone();
    let trashed = live.remove(1);
    db_write_prompts_and_trash(&mut conn, &live, std::slice::from_ref(&trashed), &mut written).unwrap();
    let kept = stored_rows(&conn, "prompts");
    assert_eq!(kept.iter().map(|r| r.0.as_str()).collect::<Vec<_>>(), vec!["id000", "id002"]);
    assert_eq!(kept[0].2, before[0].2, "the prompt before the hole must not be rewritten");
    assert_eq!(kept[1], before[2], "the prompt after the hole keeps its row: positions only have to rise, so no renumbering is written");
    let bin = stored_rows(&conn, "trash");
    assert_eq!(bin.len(), 1);
    assert_eq!(as_json(&stored_prompt(&bin[0].2)), as_json(&trashed), "the trashed prompt must arrive whole");

    db_write_prompts_and_trash(&mut conn, &prompts, &[], &mut written).unwrap();
    let restored = stored_rows(&conn, "prompts");
    assert_eq!(
        restored.iter().map(|r| r.0.as_str()).collect::<Vec<_>>(),
        vec!["id000", "id001", "id002"]
    );
    assert_eq!(
        as_json(&stored_prompt(&restored[1].2)),
        as_json(&prompts[1]),
        "the restored prompt must come back whole"
    );
    assert!(stored_rows(&conn, "trash").is_empty(), "the trash row must be gone again");
}

#[test]
fn a_replaced_prompt_set_is_written_in_full_once_the_row_map_is_cleared() {
    // The trap this guards: the map says "id X on disk holds this content", a
    // restore/import then replaces the table behind the writer's back, and the
    // in-memory prompt still hashes to what the map remembers: so without
    // clearing, the row is skipped and the user's data never reaches the disk.
    let mut conn = row_test_db();
    let mut written = WrittenRows::new();
    let mine = numbered_prompts(3);
    db_write_prompts(&mut conn, &mine, &mut written).unwrap();

    // What a restore does: put someone else's rows straight into the table.
    let theirs: Vec<Prompt> = mine
        .iter()
        .map(|p| Prompt { name: format!("{} (from the backup)", p.name), ..p.clone() })
        .collect();
    conn.execute("DELETE FROM prompts", []).unwrap();
    {
        let mut ins = conn
            .prepare("INSERT INTO prompts(id, ord, data) VALUES(?1, ?2, ?3)")
            .unwrap();
        for (i, p) in theirs.iter().enumerate() {
            ins.execute(params![p.id, i as i64, enc_str(&serde_json::to_string(p).unwrap())]).unwrap();
        }
    }

    // Stale map: every row still hashes to what it did before, so the write is
    // skipped entirely and the table keeps the foreign content.
    let mut stale = written.clone();
    db_write_prompts(&mut conn, &mine, &mut stale).unwrap();
    assert_eq!(
        stored_rows(&conn, "prompts").iter().map(|r| stored_prompt(&r.2).name).collect::<Vec<_>>(),
        theirs.iter().map(|p| p.name.clone()).collect::<Vec<_>>(),
        "a stale map really does skip the write - which is why every wholesale replacement clears it"
    );

    // Cleared map (what Store::forget_written_rows does): the set on disk ends
    // up exactly the set in memory.
    written.clear();
    db_write_prompts(&mut conn, &mine, &mut written).unwrap();
    let stored: Vec<String> =
        stored_rows(&conn, "prompts").iter().map(|r| as_json(&stored_prompt(&r.2))).collect();
    assert_eq!(
        stored,
        mine.iter().map(as_json).collect::<Vec<_>>(),
        "after a full replacement the stored set must match the new one exactly"
    );
}

#[test]
fn the_first_save_after_forgetting_the_row_map_still_deletes_a_removed_prompt() {
    // forget_written_rows must void the hashes but keep the keys: a prompt moved to
    // the trash right after e.g. a settings reset is only deleted from `prompts`
    // when this process still knows it was there.
    let mut conn = row_test_db();
    let all = numbered_prompts(3);
    let mut written = WrittenRows::new();
    db_write_prompts(&mut conn, &all, &mut written).unwrap();
    let store = Store {
        prompts: all.clone(),
        trash: Vec::new(),
        settings: Settings::default(),
        prompts_locked: false,
        search_index: Default::default(),
        written: std::cell::RefCell::new(written),
    };
    store.forget_written_rows();

    let kept: Vec<Prompt> = all[..2].to_vec();
    let trash = vec![all[2].clone()];
    {
        let mut w = store.written.borrow_mut();
        db_write_prompts_and_trash(&mut conn, &kept, &trash, &mut w).unwrap();
    }
    assert_eq!(
        stored_rows(&conn, "prompts").iter().map(|r| r.0.clone()).collect::<Vec<_>>(),
        vec!["id000", "id001"],
        "the removed prompt must leave the prompts table on the first save after a forget"
    );
    assert_eq!(stored_rows(&conn, "trash").len(), 1);
}
