use super::*;

#[test]
fn a_failed_repack_makes_the_inbox_scrub_a_failure() {
    let conn = Connection::open_in_memory().unwrap();
    conn.execute_batch(
        "CREATE TABLE clip_inbox(id INTEGER PRIMARY KEY AUTOINCREMENT, ts INTEGER NOT NULL, text TEXT NOT NULL);
             INSERT INTO clip_inbox(ts, text) VALUES(1, 'secret');",
    )
    .unwrap();
    // A VACUUM cannot run inside a transaction, so the repack step fails here.
    conn.execute_batch("BEGIN").unwrap();
    assert_eq!(scrub_clip_inbox(&conn), None);
    conn.execute_batch("ROLLBACK").unwrap();
    assert_eq!(scrub_clip_inbox(&conn), Some(1));
    assert_eq!(scrub_clip_inbox(&conn), Some(0), "nothing left: no repack needed, still a success");
}

#[test]
fn a_failing_row_leaves_the_copy_history_untouched() {
    let conn = Connection::open_in_memory().unwrap();
    conn.execute_batch(
        "CREATE TABLE copy_log(ts INTEGER NOT NULL, id TEXT NOT NULL);
             INSERT INTO copy_log VALUES(1, 'keep');
             CREATE TRIGGER no_bad BEFORE INSERT ON copy_log WHEN NEW.id = 'bad' BEGIN SELECT RAISE(ABORT, 'no'); END;",
    )
    .unwrap();
    let rows = [
        CopyLogRow { ts: 2, id: "a".into() },
        CopyLogRow { ts: 3, id: "bad".into() },
        CopyLogRow { ts: 4, id: "b".into() },
    ];
    assert!(db_restore_copy_log(&conn, &rows).is_err());
    let n: i64 = conn.query_row("SELECT COUNT(*) FROM copy_log", [], |r| r.get(0)).unwrap();
    assert_eq!(n, 1, "the rows before the failing one must not stay");
    assert!(db_restore_copy_log(&conn, &rows[..1]).is_ok());
    let n: i64 = conn.query_row("SELECT COUNT(*) FROM copy_log", [], |r| r.get(0)).unwrap();
    assert_eq!(n, 2);
}

#[test]
fn the_clip_inbox_cap_defaults_and_clamps() {
    let mut s = Settings::default();
    assert_eq!(clip_inbox_cap(&s), 50);
    s.ui_values.insert("clipInboxMax".into(), 5.0);
    assert_eq!(clip_inbox_cap(&s), 10);
    s.ui_values.insert("clipInboxMax".into(), 999.0);
    assert_eq!(clip_inbox_cap(&s), 200);
}

#[test]
fn the_clip_cap_counts_rows_and_an_undo_sorts_below_newer_copies() {
    let conn = Connection::open_in_memory().unwrap();
    conn.execute_batch(
        "CREATE TABLE clip_inbox(id INTEGER PRIMARY KEY AUTOINCREMENT, ts INTEGER NOT NULL, text TEXT NOT NULL);",
    )
    .unwrap();
    for i in 0..10u64 {
        db_add_clip(&conn, i, &format!("t{i}"), 50).unwrap();
    }
    // Dismissing single entries leaves holes in the ids; the cap must not eat real rows.
    for id in [2, 4, 6, 8] {
        conn.execute("DELETE FROM clip_inbox WHERE id = ?1", params![id]).unwrap();
    }
    db_add_clip(&conn, 10, "t10", 7).unwrap();
    assert_eq!(db_count_clips(&conn), 7);
    // Clear, a new copy arrives, then the undo brings the old rows back.
    let old = db_list_clips(&conn);
    conn.execute("DELETE FROM clip_inbox", []).unwrap();
    db_add_clip(&conn, 20, "fresh", 50).unwrap();
    let items: Vec<ClipRestoreItem> =
        old.iter().rev().map(|c| ClipRestoreItem { id: Some(c.id), ts: c.ts, text: c.text.clone() }).collect();
    db_restore_clips(&conn, &items, 50).unwrap();
    let texts: Vec<String> = db_list_clips(&conn).into_iter().map(|c| c.text).collect();
    assert_eq!(texts.first().map(String::as_str), Some("fresh"), "the new copy stays the newest");
    assert_eq!(texts.len(), 8);
    // A cap smaller than the restored set drops the oldest, never the new copy.
    db_restore_clips(&conn, &[], 3).unwrap();
    assert_eq!(db_list_clips(&conn).first().map(|c| c.text.as_str()), Some("fresh"));
    assert_eq!(db_count_clips(&conn), 3);
}

#[test]
fn a_failing_item_leaves_the_clip_inbox_untouched() {
    let conn = Connection::open_in_memory().unwrap();
    conn.execute_batch(
        "CREATE TABLE clip_inbox(id INTEGER PRIMARY KEY AUTOINCREMENT, ts INTEGER NOT NULL, text TEXT NOT NULL);
             CREATE TRIGGER no_bad BEFORE INSERT ON clip_inbox WHEN NEW.ts = 99 BEGIN SELECT RAISE(ABORT, 'no'); END;",
    )
    .unwrap();
    let items = [
        ClipRestoreItem { id: None, ts: 1, text: "a".into() },
        ClipRestoreItem { id: None, ts: 99, text: "bad".into() },
        ClipRestoreItem { id: None, ts: 3, text: "b".into() },
    ];
    assert!(db_restore_clips(&conn, &items, 50).is_err());
    assert!(db_list_clips(&conn).is_empty(), "no partial restore");
    assert_eq!(db_count_clips(&conn), 0);
    assert!(db_restore_clips(&conn, &[ClipRestoreItem { id: None, ts: 1, text: "a".into() }, ClipRestoreItem { id: None, ts: 3, text: "b".into() }], 50).is_ok());
    assert_eq!(db_list_clips(&conn).len(), 2);
    assert_eq!(db_count_clips(&conn), 2, "the count matches the list without unsealing it");
}

#[test]
fn clearing_the_history_keeps_the_counters_when_the_delete_fails() {
    let mut s = Settings::default();
    s.usage.insert("a".into(), 4);
    s.last_used.insert("a".into(), 77);
    assert!(!clear_history_core(|| false, &mut s));
    assert_eq!(s.usage.get("a"), Some(&4));
    assert_eq!(s.last_used.get("a"), Some(&77));
    assert!(clear_history_core(|| true, &mut s));
    assert!(s.usage.is_empty() && s.last_used.is_empty());
}

#[test]
fn a_pair_of_writes_lands_together_or_not_at_all() {
    use std::cell::Cell;
    let undone = Cell::new(false);
    let second_ran = Cell::new(false);
    // The first write fails: the second never starts, nothing to undo.
    assert!(!save_pair_or_undo_first(|| false, || { second_ran.set(true); true }, || undone.set(true)));
    assert!(!second_ran.get() && !undone.get());
    // The second fails: the first is taken back and the call reports failure.
    assert!(!save_pair_or_undo_first(|| true, || false, || undone.set(true)));
    assert!(undone.get());
    // Both land: no undo.
    undone.set(false);
    assert!(save_pair_or_undo_first(|| true, || true, || undone.set(true)));
    assert!(!undone.get());
}

#[test]
fn a_failed_settings_save_after_clearing_history_restores_the_counters() {
    let mut s = Settings::default();
    s.usage.insert("a".into(), 4);
    s.last_used.insert("a".into(), 77);
    assert_eq!(clear_history_and_save(|| true, |_| false, &mut s), (true, false));
    assert_eq!(s.usage.get("a"), Some(&4));
    assert_eq!(s.last_used.get("a"), Some(&77));
    assert_eq!(clear_history_and_save(|| true, |c| c.usage.is_empty(), &mut s), (true, true));
    assert!(s.usage.is_empty() && s.last_used.is_empty());
}

#[test]
fn a_key_past_the_cutoff_is_a_gap_in_the_stop_time_drain_too() {
    use crate::keylog::past_cutoff;
    assert!(!past_cutoff(100, None));
    assert!(!past_cutoff(99, Some(100)));
    assert!(past_cutoff(100, Some(100)));
    let src = include_str!("../keylog.rs").replace("\r\n", "\n");
    let at = src.find("for raw in pending {").unwrap();
    let head = &src[at..at + 120];
    assert!(head.contains("past_cutoff(raw.t_ms, final_cutoff)"), "the drain at stop applies the cutoff");
}
