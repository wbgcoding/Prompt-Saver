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

// How many rows of `before` ended up with another position.
fn changed_positions(before: &[Option<i64>], after: &[i64]) -> usize {
    before.iter().zip(after).filter(|(b, a)| **b != Some(**a)).count()
}

#[test]
fn positions_with_gaps_stay_and_a_new_row_at_the_end_takes_the_next_one() {
    let stored = vec![Some(3), Some(9), Some(10), Some(40), None, None];
    assert_eq!(row_positions(&stored), [3, 9, 10, 40, 41, 42]);
    assert_eq!(row_positions(&[None, None]), [0, 1]);
    assert_eq!(row_positions(&[]), Vec::<i64>::new());
}

#[test]
fn a_new_row_in_the_middle_takes_a_free_gap_or_pushes_only_its_neighbours() {
    // A gap between 10 and 20 is free: nothing else moves.
    assert_eq!(row_positions(&[Some(10), None, Some(20), Some(21)]), [10, 11, 20, 21]);
    // No gap: the rows behind the new one move up by one, and the ones in front keep theirs.
    let stored: Vec<Option<i64>> = vec![Some(0), Some(1), None, Some(2), Some(3), Some(4), Some(5), Some(6)];
    let after = row_positions(&stored);
    assert_eq!(after, [0, 1, 2, 3, 4, 5, 6, 7]);
    assert_eq!(changed_positions(&stored, &after), 6, "the new row and the five behind it");
    // A gap three rows further on ends the shift there.
    let stored: Vec<Option<i64>> = vec![Some(0), Some(1), None, Some(2), Some(3), Some(9), Some(10), Some(11)];
    let after = row_positions(&stored);
    assert_eq!(after, [0, 1, 2, 3, 4, 9, 10, 11]);
}

#[test]
fn a_drag_in_a_dense_table_renumbers_only_the_span_it_crossed() {
    // Row 40 of 100 moved down to place 60, and row 70 up to place 20 (the lists as a drag leaves them).
    let mut down_list: Vec<Option<i64>> = (0..100).map(Some).collect();
    let row = down_list.remove(40);
    down_list.insert(60, row);
    let after = row_positions(&down_list);
    assert!(after.windows(2).all(|w| w[0] < w[1]));
    assert!(changed_positions(&down_list, &after) <= 2 * 21, "a drag over 20 rows moved {} rows", changed_positions(&down_list, &after));
    let mut up_list: Vec<Option<i64>> = (0..100).map(Some).collect();
    let row = up_list.remove(70);
    up_list.insert(20, row);
    let after = row_positions(&up_list);
    assert!(after.windows(2).all(|w| w[0] < w[1]));
    assert!(changed_positions(&up_list, &after) <= 2 * 51, "moved {}", changed_positions(&up_list, &after));
}

#[test]
fn a_drag_over_gaps_costs_one_write_when_the_gaps_have_room() {
    // Positions in steps of 10 (a table that had rows removed): the dragged row takes a free place.
    let mut list: Vec<Option<i64>> = (0..50).map(|i| Some(i * 10)).collect();
    let row = list.remove(30);
    list.insert(5, row);
    let after = row_positions(&list);
    assert!(after.windows(2).all(|w| w[0] < w[1]));
    assert_eq!(changed_positions(&list, &after), 1, "only the dragged row is written again");
}

#[test]
fn any_order_comes_out_strictly_rising() {
    // A fixed pseudo-random permutation, with gaps and rows without a position mixed in.
    let mut seed = 12345u64;
    let mut next = move || {
        seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (seed >> 33) as usize
    };
    for round in 0..40 {
        let n = 1 + next() % 60;
        let mut ords: Vec<i64> = (0..n as i64).map(|i| i * (1 + (round % 3) as i64)).collect();
        for i in (1..n).rev() {
            ords.swap(i, next() % (i + 1));
        }
        let stored: Vec<Option<i64>> = ords.iter().map(|&o| if next() % 7 == 0 { None } else { Some(o) }).collect();
        let after = row_positions(&stored);
        assert_eq!(after.len(), n);
        assert!(after.windows(2).all(|w| w[0] < w[1]), "round {round}: {stored:?} gave {after:?}");
        assert!(after.iter().all(|&o| o >= 0));
    }
}

#[test]
fn a_drag_after_gaps_writes_only_the_moved_rows() {
    let mut conn = row_test_db();
    let mut prompts = numbered_prompts(2000);
    let mut written = WrittenRows::new();
    db_write_prompts(&mut conn, &prompts, &mut written).unwrap();
    // Ten rows removed make gaps; the rest keep their positions.
    for at in [1990usize, 1500, 1200, 900, 700, 500, 300, 200, 100, 10] {
        prompts.remove(at);
    }
    db_write_prompts(&mut conn, &prompts, &mut written).unwrap();
    let before: HashMap<String, i64> = stored_rows(&conn, "prompts").into_iter().map(|(id, o, _)| (id, o)).collect();
    // One prompt dragged from place 400 to place 1000.
    let row = prompts.remove(400);
    prompts.insert(1000, row);
    db_write_prompts(&mut conn, &prompts, &mut written).unwrap();
    let after = stored_rows(&conn, "prompts");
    assert_eq!(
        after.iter().map(|r| r.0.as_str()).collect::<Vec<_>>(),
        prompts.iter().map(|p| p.id.as_str()).collect::<Vec<_>>(),
        "the stored order follows the list"
    );
    assert!(after.windows(2).all(|w| w[0].1 < w[1].1));
    let rewritten = after.iter().filter(|r| before.get(&r.0) != Some(&r.1)).count();
    assert!(rewritten <= 2 * 601, "a drag over 600 rows rewrote {rewritten} of {}", after.len());
    assert!(rewritten >= 1);
}

#[test]
fn rows_with_one_position_load_in_id_order() {
    let conn = row_test_db();
    let sealer = RowSealer::for_conn(&conn);
    for id in ["id_c", "id_a", "id_b"] {
        let p = test_prompt(id);
        conn.execute("INSERT INTO prompts(id, ord, data) VALUES(?1, 7, ?2)", params![id, sealer.seal(&serde_json::to_string(&p).unwrap())]).unwrap();
    }
    let (rows, failures) = read_prompt_rows(&conn, "prompts");
    assert_eq!(failures, 0);
    let ids: Vec<String> = rows.into_iter().map(|r| r.parsed.unwrap().0.id).collect();
    assert_eq!(ids, ["id_a", "id_b", "id_c"], "a tie in position is broken by id, the same way every time");
}
