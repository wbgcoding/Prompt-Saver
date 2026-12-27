use super::*;
use super::backup_import_common::*;

#[test]
fn purge_clip_inbox_from_backups_scrubs_every_snapshot() {
    let dir = std::env::temp_dir().join(format!("{}-test-purge-backups-{}", brand::SLUG, std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();

    // A: gzipped snapshot (current format) with clip_inbox rows + a prompt that
    // must survive untouched.
    let folder_a = dir.join("20260101-000000");
    std::fs::create_dir_all(&folder_a).unwrap();
    let raw_a = dir.join("raw_a.db");
    {
        let conn = full_schema_db(&raw_a, "a");
        conn.execute_batch(
            "INSERT INTO prompts VALUES('p1', 0, '{}');
                 INSERT INTO clip_inbox(ts, text) VALUES(1, 'secret-a');
                 INSERT INTO clip_inbox(ts, text) VALUES(2, 'secret-b');",
        )
        .unwrap();
    }
    gzip_to(&raw_a, &folder_a.join("data.db.gz")).unwrap();
    let _ = std::fs::remove_file(&raw_a);

    // B: plain (pre-2.6, ungzipped) snapshot; also has clip_inbox rows.
    let folder_b = dir.join("20260102-000000");
    std::fs::create_dir_all(&folder_b).unwrap();
    {
        let conn = full_schema_db(&folder_b.join("data.db"), "b");
        conn.execute_batch("INSERT INTO clip_inbox(ts, text) VALUES(3, 'secret-c');").unwrap();
    }

    // C: nothing in its clip_inbox; must not be counted as purged.
    let folder_c = dir.join("20260103-000000");
    std::fs::create_dir_all(&folder_c).unwrap();
    let raw_c = dir.join("raw_c.db");
    {
        full_schema_db(&raw_c, "c");
    }
    gzip_to(&raw_c, &folder_c.join("data.db.gz")).unwrap();
    let _ = std::fs::remove_file(&raw_c);

    // D: a snapshot claiming to be gzipped that is not; gunzip must fail on
    // it, and that must be counted as a failure (it might hold clip_inbox
    // rows this run could never even look at), never silently skipped.
    let folder_d = dir.join("20260104-000000");
    std::fs::create_dir_all(&folder_d).unwrap();
    std::fs::write(folder_d.join("data.db.gz"), b"not actually gzip data").unwrap();

    let (purged, failed) = purge_clip_inbox_from_backups_impl(&dir);
    assert_eq!(purged, 2, "only A and B actually had clip_inbox rows to remove");
    assert_eq!(failed, 1, "D could not be opened and must be reported, not silently treated as clean");
    assert!(!folder_d.join("purge.tmp").exists(), "a failed unpack leaves no staged copy behind");

    let unpacked_a = dir.join("check_a.db");
    gunzip_to(&folder_a.join("data.db.gz"), &unpacked_a).unwrap();
    let conn = Connection::open(&unpacked_a).unwrap();
    let clip_count: i64 = conn.query_row("SELECT COUNT(*) FROM clip_inbox", [], |r| r.get(0)).unwrap();
    assert_eq!(clip_count, 0, "A's clip_inbox must be emptied");
    let prompt_id: String = conn.query_row("SELECT id FROM prompts", [], |r| r.get(0)).unwrap();
    assert_eq!(prompt_id, "p1", "the purge must never touch other tables");

    let conn = Connection::open(folder_b.join("data.db")).unwrap();
    let clip_count: i64 = conn.query_row("SELECT COUNT(*) FROM clip_inbox", [], |r| r.get(0)).unwrap();
    assert_eq!(clip_count, 0, "B's (ungzipped) clip_inbox must be emptied too");

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn backup_decrypt_passes_through_legacy_plaintext() {
    // Old .json backups have no PSB1 header: the caller falls back to plain JSON.
    assert!(backup_decrypt(br#"{"prompts":[]}"#, None).expect("no error").is_none());
}

#[test]
fn copy_log_caps_groups_and_prunes() {
    let conn = Connection::open_in_memory().unwrap();
    conn.execute_batch(
        "CREATE TABLE copy_log(ts INTEGER NOT NULL, id TEXT NOT NULL);
             CREATE INDEX idx_copy_log_ts ON copy_log(ts);",
    )
    .unwrap();
    // Cap 3: only the three newest events survive, newest-first by insertion.
    for i in 0..5u64 {
        db_append_copy(&conn, &CopyEntry { id: format!("p{i}"), ts: 100 + i }, 3, None).unwrap();
    }
    let recent: Vec<String> = db_recent_copies(&conn, 10, false).into_iter().map(|e| e.id).collect();
    assert_eq!(recent, ["p4", "p3", "p2"]);
    // Grouped: a repeated id collapses to one row at its most recent position.
    db_append_copy(&conn, &CopyEntry { id: "p4".into(), ts: 200 }, 3, None).unwrap();
    let grouped = db_recent_copies(&conn, 10, true);
    assert_eq!(grouped[0].id, "p4");
    assert_eq!(grouped.iter().filter(|e| e.id == "p4").count(), 1);
    // Retention cutoff drops entries older than the window.
    db_append_copy(&conn, &CopyEntry { id: "old".into(), ts: 50 }, 100, Some(150)).unwrap();
    assert!(db_recent_copies(&conn, 100, false).iter().all(|e| e.id != "old"));
    // Gapped rowids (e.g. after an age-prune) must never let the cap be exceeded.
    conn.execute("DELETE FROM copy_log", []).unwrap();
    for i in 0..10u64 {
        db_append_copy(&conn, &CopyEntry { id: format!("g{i}"), ts: 0 }, 5, None).unwrap();
    }
    conn.execute("DELETE FROM copy_log WHERE id IN ('g7','g8')", []).unwrap();
    for i in 10..15u64 {
        db_append_copy(&conn, &CopyEntry { id: format!("g{i}"), ts: 0 }, 5, None).unwrap();
    }
    let n: i64 = conn.query_row("SELECT COUNT(*) FROM copy_log", [], |r| r.get(0)).unwrap();
    assert!(n <= 5, "cap exceeded after gaps: {n}");
}

#[test]
fn restore_copy_history_reinserts_every_snapshotted_row() {
    let conn = Connection::open_in_memory().unwrap();
    conn.execute_batch("CREATE TABLE copy_log(ts INTEGER NOT NULL, id TEXT NOT NULL);").unwrap();
    // The snapshot comes from recent_copies, newest first.
    let rows = vec![
        CopyLogRow { ts: 20, id: "b".into() },
        CopyLogRow { ts: 10, id: "a".into() },
    ];
    db_restore_copy_log(&conn, &rows).unwrap();
    // db_recent_copies orders by rowid DESC: the newest copy (b) must come first again,
    // the order the journal showed before the clear.
    let restored: Vec<String> = db_recent_copies(&conn, 10, false).into_iter().map(|e| e.id).collect();
    assert_eq!(restored, ["b", "a"]);
    let ts: Vec<u64> = db_recent_copies(&conn, 10, false).into_iter().map(|e| e.ts).collect();
    assert_eq!(ts, [20, 10]);
}

#[test]
fn restore_clip_inbox_keeps_the_newest_within_the_cap() {
    let conn = Connection::open_in_memory().unwrap();
    conn.execute_batch(
        "CREATE TABLE clip_inbox(id INTEGER PRIMARY KEY AUTOINCREMENT, ts INTEGER NOT NULL, text TEXT NOT NULL);",
    )
    .unwrap();
    // Five snapshotted rows, oldest first: the order restore_clip_inbox
    // feeds them in after the frontend reverses clip_inbox_list's own
    // newest-first listing: capped at 3 like a real clipInboxMax setting.
    for i in 0..5u64 {
        db_add_clip(&conn, i, &format!("t{i}"), 3).unwrap();
    }
    let texts: Vec<String> = db_list_clips(&conn).into_iter().map(|c| c.text).collect();
    assert_eq!(texts, ["t4", "t3", "t2"]);
}

#[test]
fn daily_copies_are_zero_filled_and_bucketed() {
    // A day with no copies must still appear (as 0), not be skipped:
    // otherwise a gap in the chart would read as "the app broke that day"
    // instead of "nothing was copied".
    let conn = Connection::open_in_memory().unwrap();
    conn.execute_batch(
        "CREATE TABLE copy_log(ts INTEGER NOT NULL, id TEXT NOT NULL);
             CREATE INDEX idx_copy_log_ts ON copy_log(ts);",
    )
    .unwrap();
    const DAY: u64 = 86400;
    let today = now_secs() / DAY * DAY;
    // Two copies today, three two days ago, none yesterday, one outside the window.
    db_append_copy(&conn, &CopyEntry { id: "a".into(), ts: today + 10 }, 100, None).unwrap();
    db_append_copy(&conn, &CopyEntry { id: "b".into(), ts: today + 20 }, 100, None).unwrap();
    for i in 0..3u64 {
        db_append_copy(&conn, &CopyEntry { id: format!("c{i}"), ts: today - 2 * DAY + i }, 100, None).unwrap();
    }
    db_append_copy(&conn, &CopyEntry { id: "old".into(), ts: today - 20 * DAY }, 100, None).unwrap();
    let daily = export_daily(&conn, 14, 0, &["a", "b", "c0", "c1", "c2", "old"].into());
    assert_eq!(daily.len(), 14, "must always return exactly `days` buckets");
    assert_eq!(daily.last().unwrap().ts, today, "the newest bucket is today");
    assert_eq!(daily.last().unwrap().count, 2);
    assert_eq!(daily[daily.len() - 2].count, 0, "yesterday had nothing - must be 0, not missing");
    assert_eq!(daily[daily.len() - 3].count, 3, "two days ago");
    assert!(daily.iter().all(|d| d.ts % DAY == 0), "every bucket is a UTC day boundary");
}

#[test]
fn daily_copies_with_zero_days_is_empty() {
    let conn = Connection::open_in_memory().unwrap();
    conn.execute_batch("CREATE TABLE copy_log(ts INTEGER NOT NULL, id TEXT NOT NULL);").unwrap();
    assert!(export_daily(&conn, 0, 0, &Default::default()).is_empty());
}

#[test]
fn daily_copies_bucket_by_the_local_day() {
    let conn = Connection::open_in_memory().unwrap();
    conn.execute_batch("CREATE TABLE copy_log(ts INTEGER NOT NULL, id TEXT NOT NULL);").unwrap();
    const DAY: u64 = 86400;
    let offset = 2 * 3600i64; // two hours east of UTC
    let local_today = (now_secs() as i64 + offset) as u64 / DAY * DAY;
    // Half a minute past local midnight, which is still the previous day in UTC.
    let just_after_midnight = (local_today as i64 + 30 - offset) as u64;
    db_append_copy(&conn, &CopyEntry { id: "a".into(), ts: just_after_midnight }, 100, None).unwrap();
    // A minute before local midnight, the day before.
    db_append_copy(&conn, &CopyEntry { id: "b".into(), ts: just_after_midnight - 91 }, 100, None).unwrap();
    let daily = export_daily(&conn, 3, offset, &["a", "b"].into());
    assert_eq!(daily.len(), 3);
    assert_eq!(daily[2].ts, local_today);
    assert_eq!(daily[2].count, 1, "booked on the local day, not the UTC one");
    assert_eq!(daily[1].count, 1);
}

#[test]
fn grouped_journal_row_id_and_timestamp_come_from_the_same_copy() {
    // A clock that went backwards (or timestamps switched off mid-run) makes
    // the newest row by rowid NOT the newest by ts. Picking both with separate
    // aggregates then paired the newest row id with an older row's time, so the
    // delete button and the date shown belonged to different copies.
    let conn = Connection::open_in_memory().unwrap();
    conn.execute_batch(
        "CREATE TABLE copy_log(ts INTEGER NOT NULL, id TEXT NOT NULL);
             CREATE INDEX idx_copy_log_ts ON copy_log(ts);",
    )
    .unwrap();
    db_append_copy(&conn, &CopyEntry { id: "p1".into(), ts: 900 }, 100, None).unwrap();
    db_append_copy(&conn, &CopyEntry { id: "p1".into(), ts: 100 }, 100, None).unwrap();

    let grouped = db_recent_copies(&conn, 10, true);
    assert_eq!(grouped.len(), 1, "one row per prompt");
    let row = &grouped[0];
    let real_ts: i64 = conn
        .query_row("SELECT ts FROM copy_log WHERE rowid = ?1", params![row.rowid], |r| r.get(0))
        .unwrap();
    assert_eq!(
        row.ts as i64, real_ts,
        "the timestamp shown must be the one on the row the delete button targets"
    );
    assert_eq!(row.ts, 100, "the newest row by id is the second copy, ts 100");
}

#[test]
fn journal_rowid_deletes_exactly_one_entry() {
    // The rowid db_recent_copies() now returns has to target the exact row:
    // never "every copy of this prompt", in either view mode.
    let conn = Connection::open_in_memory().unwrap();
    conn.execute_batch(
        "CREATE TABLE copy_log(ts INTEGER NOT NULL, id TEXT NOT NULL);
             CREATE INDEX idx_copy_log_ts ON copy_log(ts);",
    )
    .unwrap();
    db_append_copy(&conn, &CopyEntry { id: "p1".into(), ts: 100 }, 100, None).unwrap();
    db_append_copy(&conn, &CopyEntry { id: "p1".into(), ts: 200 }, 100, None).unwrap();
    db_append_copy(&conn, &CopyEntry { id: "p2".into(), ts: 150 }, 100, None).unwrap();
    // Ungrouped: three distinct rows, delete-by-rowid removes exactly one.
    let ungrouped = db_recent_copies(&conn, 10, false);
    assert_eq!(ungrouped.len(), 3);
    let target = ungrouped.iter().find(|e| e.ts == 100).unwrap().rowid;
    conn.execute("DELETE FROM copy_log WHERE rowid = ?1", params![target]).unwrap();
    let after = db_recent_copies(&conn, 10, false);
    assert_eq!(after.len(), 2, "deleted the wrong number of rows");
    assert!(after.iter().any(|e| e.ts == 200), "the OTHER p1 copy must survive");
    assert!(after.iter().any(|e| e.ts == 150));
    // Grouped: p1's rowid is its most-recent (ts=200) copy; deleting it must
    // remove only that one row, not every copy_log row for p1.
    let grouped = db_recent_copies(&conn, 10, true);
    let p1 = grouped.iter().find(|e| e.id == "p1").unwrap();
    assert_eq!(p1.ts, 200);
    conn.execute("DELETE FROM copy_log WHERE rowid = ?1", params![p1.rowid]).unwrap();
    let n: i64 = conn
        .query_row("SELECT COUNT(*) FROM copy_log WHERE id = 'p1'", [], |r| r.get(0))
        .unwrap();
    assert_eq!(n, 0, "p1 only had that one row left, both must not survive a single delete");
}

#[test]
fn copy_log_cap_keeps_exactly_cap_rows_after_deletions() {
    let conn = Connection::open_in_memory().unwrap();
    conn.execute_batch("CREATE TABLE copy_log(ts INTEGER NOT NULL, id TEXT NOT NULL);").unwrap();
    for i in 0..5u64 {
        db_append_copy(&conn, &CopyEntry { id: format!("p{i}"), ts: 0 }, 5, None).unwrap();
    }
    // Two deletions leave rowid gaps; the next appends must still keep a full cap of rows.
    conn.execute("DELETE FROM copy_log WHERE id IN ('p1','p2')", []).unwrap();
    for i in 5..9u64 {
        db_append_copy(&conn, &CopyEntry { id: format!("p{i}"), ts: 0 }, 5, None).unwrap();
    }
    let ids: Vec<String> = db_recent_copies(&conn, 10, false).into_iter().map(|e| e.id).collect();
    assert_eq!(ids, ["p8", "p7", "p6", "p5", "p4"]);
}
