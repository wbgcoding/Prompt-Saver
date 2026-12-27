use super::*;
use super::storage_common::*;

#[test]
fn edit_state_is_sealed_and_keyed_without_the_path_and_reads_back() {
    let conn = edit_state_test_conn();
    let path = "c:/clips/secret-meeting.mp4";
    edit_state_write(&conn, "video", path, 10, 20, "{\"v\":1,\"ops\":[\"hello overlay text\"]}", (now_ms() / 1000) as i64).unwrap();
    let (id, target, ops): (String, String, String) = conn
        .query_row("SELECT id, target, ops FROM edit_state", [], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
        .unwrap();
    for stored in [&id, &target, &ops] {
        assert!(!stored.contains("secret-meeting") && !stored.contains("hello overlay"), "no plain path or overlay text at rest: {stored}");
    }
    let (_, back) = edit_state_read(&conn, "video", path, 10, 20).unwrap();
    assert!(back.contains("hello overlay text"));
    assert!(edit_state_read(&conn, "video", path, 10, 21).is_none(), "a changed mtime still misses");
    // The sweep reads the sealed path and drops the row once the file is gone.
    assert_eq!(sweep_edit_state_conn(&conn, |p| p == path, 30.0), 0);
    assert_eq!(sweep_edit_state_conn(&conn, |p| p != path, 30.0), 1);
}

#[test]
fn edit_state_reads_an_old_plain_row_and_replaces_it_on_save() {
    let conn = edit_state_test_conn();
    let path = "c:/clips/old.mp4";
    let now = (now_ms() / 1000) as i64;
    conn.execute(
        "INSERT INTO edit_state VALUES('video:c:/clips/old.mp4', 'video', 'c:/clips/old.mp4', 1, 2, '{\"v\":1}', ?1)",
        params![now],
    )
    .unwrap();
    assert_eq!(edit_state_read(&conn, "video", path, 1, 2).unwrap().1, "{\"v\":1}");
    assert_eq!(sweep_edit_state_conn(&conn, |_| true, 30.0), 0, "a plain legacy target still resolves in the sweep");
    edit_state_write(&conn, "video", path, 1, 2, "{\"v\":1,\"x\":1}", now).unwrap();
    let count: i64 = conn.query_row("SELECT COUNT(*) FROM edit_state", [], |r| r.get(0)).unwrap();
    assert_eq!(count, 1, "the legacy row is replaced, not duplicated");
    edit_state_discard(&conn, "video", path).unwrap();
    let count: i64 = conn.query_row("SELECT COUNT(*) FROM edit_state", [], |r| r.get(0)).unwrap();
    assert_eq!(count, 0);
}

#[test]
fn sweep_edit_state_removes_a_row_whose_target_is_gone() {
    let conn = edit_state_test_conn();
    let now = (now_ms() / 1000) as i64;
    conn.execute(
        "INSERT INTO edit_state VALUES('snip:c:\\gone.png', 'snip', 'c:\\gone.png', 1, 1, '{}', ?1)",
        params![now],
    )
    .unwrap();
    let removed = sweep_edit_state_conn(&conn, |p| p == "c:\\", 30.0);
    assert_eq!(removed, 1);
    let count: i64 = conn.query_row("SELECT COUNT(*) FROM edit_state", [], |r| r.get(0)).unwrap();
    assert_eq!(count, 0);
}

#[test]
fn sweep_edit_state_keeps_a_row_it_cannot_unseal_until_it_expires_by_age() {
    let conn = edit_state_test_conn();
    let now = (now_ms() / 1000) as i64;
    let sealed = format!("{ENC_PREFIX}AAAAAAAAAAAAAAAAAAAAAAAA");
    assert!(dec_str_strict(&sealed).is_none(), "the fixture must not unseal");
    for (id, updated) in [("fresh", now), ("old", now - 90 * 86400)] {
        conn.execute("INSERT INTO edit_state VALUES(?1, 'video', ?2, 1, 1, '{}', ?3)", params![id, sealed, updated]).unwrap();
    }
    assert_eq!(sweep_edit_state_conn(&conn, |_| false, 30.0), 1, "only the aged-out row goes");
    let left: String = conn.query_row("SELECT id FROM edit_state", [], |r| r.get(0)).unwrap();
    assert_eq!(left, "fresh");
}

#[test]
fn sweep_edit_state_keeps_a_fresh_row_whose_target_still_exists() {
    let conn = edit_state_test_conn();
    let now = (now_ms() / 1000) as i64;
    conn.execute(
        "INSERT INTO edit_state VALUES('snip:c:\\there.png', 'snip', 'c:\\there.png', 1, 1, '{}', ?1)",
        params![now],
    )
    .unwrap();
    let removed = sweep_edit_state_conn(&conn, |_| true, 30.0);
    assert_eq!(removed, 0);
    let count: i64 = conn.query_row("SELECT COUNT(*) FROM edit_state", [], |r| r.get(0)).unwrap();
    assert_eq!(count, 1);
}

#[test]
fn sweep_edit_state_removes_a_row_older_than_keep_days() {
    let conn = edit_state_test_conn();
    let stale = (now_ms() / 1000) as i64 - 40 * 86400; // 40 days ago, past a 30-day keep
    conn.execute(
        "INSERT INTO edit_state VALUES('video:c:\\old.mp4', 'video', 'c:\\old.mp4', 1, 1, '{}', ?1)",
        params![stale],
    )
    .unwrap();
    let removed = sweep_edit_state_conn(&conn, |_| true, 30.0);
    assert_eq!(removed, 1, "the file still exists, but the entry itself aged out");
}

#[test]
fn sweep_edit_state_zero_keep_days_means_forever() {
    let conn = edit_state_test_conn();
    let ancient = (now_ms() / 1000) as i64 - 3650 * 86400; // ten years ago
    conn.execute(
        "INSERT INTO edit_state VALUES('video:c:\\old.mp4', 'video', 'c:\\old.mp4', 1, 1, '{}', ?1)",
        params![ancient],
    )
    .unwrap();
    let removed = sweep_edit_state_conn(&conn, |_| true, 0.0);
    assert_eq!(removed, 0, "0 keep-days means never expire by age, same as trashRetentionDays");
}

#[test]
fn edit_state_ops_version_reads_v_and_rejects_junk() {
    assert_eq!(edit_state_ops_version("{\"v\":1,\"ops\":[]}"), Some(1));
    assert_eq!(edit_state_ops_version("{\"v\":2,\"ops\":[]}"), Some(2));
    assert_eq!(edit_state_ops_version("not json"), None, "corrupt JSON has no readable version");
    assert_eq!(edit_state_ops_version("{\"ops\":[]}"), None, "missing v field is unreadable, not v0");
    assert_eq!(edit_state_ops_version("{\"v\":\"one\"}"), None, "a non-numeric v is unreadable too");
}

#[test]
fn save_load_discard_edit_state_roundtrip_matches_only_on_the_exact_triple() {
    let conn = edit_state_test_conn();
    let id = "snip:c:\\shot.png";
    conn.execute(
        "INSERT INTO edit_state VALUES(?1, 'snip', 'c:\\shot.png', 100, 5000, '{\"v\":1,\"ops\":[]}', ?2)",
        params![id, (now_ms() / 1000) as i64],
    )
    .unwrap();
    let hit: Option<String> = conn
        .query_row(
            "SELECT ops FROM edit_state WHERE id = ?1 AND size = ?2 AND mtime = ?3",
            params![id, 100i64, 5000i64],
            |r| r.get(0),
        )
        .ok();
    assert_eq!(hit.as_deref(), Some("{\"v\":1,\"ops\":[]}"), "an exact path/size/mtime match restores the saved ops");
    let miss: Option<String> = conn
        .query_row(
            "SELECT ops FROM edit_state WHERE id = ?1 AND size = ?2 AND mtime = ?3",
            params![id, 100i64, 9999i64],
            |r| r.get(0),
        )
        .ok();
    assert!(miss.is_none(), "a changed mtime must never restore onto a file the ops were not drawn against");
    conn.execute("DELETE FROM edit_state WHERE id = ?1", params![id]).unwrap();
    let count: i64 = conn.query_row("SELECT COUNT(*) FROM edit_state", [], |r| r.get(0)).unwrap();
    assert_eq!(count, 0, "discard removes the row outright");
}

#[test]
fn editor_draft_is_sealed_at_rest_and_reads_back_plain() {
    let conn = editor_drafts_test_conn();
    editor_draft_write(&conn, "p1", "Secret name", "Secret body text", "[\"variant one\"]", 100).unwrap();
    let raw: (String, String, String) = conn
        .query_row("SELECT name, text, variants FROM editor_drafts WHERE id = 'current'", [], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
        .unwrap();
    for (stored, plain) in [(&raw.0, "Secret name"), (&raw.1, "Secret body text"), (&raw.2, "variant one")] {
        assert!(!stored.contains(plain), "the draft column must not hold the plaintext");
    }
    let d = editor_draft_read(&conn).unwrap();
    assert_eq!((d.name.as_str(), d.text.as_str(), d.variants.as_str()), ("Secret name", "Secret body text", "[\"variant one\"]"));
}

#[test]
fn a_parked_draft_outlives_the_next_editor_and_leaves_only_by_its_own_discard() {
    let conn = editor_drafts_test_conn();
    conn.execute("INSERT INTO editor_drafts VALUES('current','p1','old','old text','',5)", []).unwrap();
    editor_draft_park(&conn);
    let kept = editor_draft_read(&conn).unwrap();
    assert_eq!(kept.text, "old text", "a clear row is offered");
    assert_ne!(kept.id, "current", "sealing a parked row leaves it parked");
    editor_draft_write(&conn, "p2", "new", "new text", "", 9).unwrap();
    assert_eq!(editor_draft_read(&conn).unwrap().id, "current", "the live row is the newer one");
    editor_draft_discard(&conn, None);
    assert_eq!(editor_draft_read(&conn).unwrap().text, "old text");
    editor_draft_discard(&conn, Some(&kept.id));
    assert!(editor_draft_read(&conn).is_none());
}

#[test]
fn a_parked_draft_leaves_with_its_prompt_and_the_composer_text_stays() {
    let conn = editor_drafts_test_conn();
    for id in ["p1", "p2"] {
        editor_draft_write(&conn, id, "n", "x", "", 5).unwrap();
        editor_draft_park(&conn);
    }
    composer_draft_write(&conn, "typed", 6).unwrap();
    discard_editor_draft_of(&conn, "p1");
    discard_editor_draft_if(&conn, |t| t == "p2");
    assert!(editor_draft_read(&conn).is_none());
    editor_draft_discard(&conn, Some("composer"));
    assert_eq!(composer_draft_read_with(&conn, true).as_deref(), Some("typed"));
}

#[test]
fn an_unreadable_draft_never_hides_an_older_readable_one() {
    let conn = editor_drafts_test_conn();
    conn.execute("INSERT INTO editor_drafts VALUES('kept:1','p1','old','old text','',5)", []).unwrap();
    conn.execute("INSERT INTO editor_drafts VALUES('current','p2','enc:v1:AAAA','enc:v1:AAAA','enc:v1:AAAA',9)", []).unwrap();
    assert_eq!(editor_draft_read_with(&conn, false).unwrap().id, "kept:1");
    assert_eq!(editor_draft_read(&conn).unwrap().text, "old text");
}

#[test]
fn an_undecryptable_sealed_draft_is_dropped_not_offered_empty() {
    let conn = editor_drafts_test_conn();
    conn.execute(
        "INSERT INTO editor_drafts(id, prompt_id, name, text, variants, updated_at) VALUES('current','p1','enc:v1:AAAA','enc:v1:AAAA','enc:v1:AAAA',5)",
        [],
    )
    .unwrap();
    assert!(editor_draft_read(&conn).is_none());
    let count: i64 = conn.query_row("SELECT COUNT(*) FROM editor_drafts", [], |r| r.get(0)).unwrap();
    assert_eq!(count, 0, "the unreadable row is deleted");
}

#[test]
fn an_old_plain_edit_state_row_is_sealed_on_first_read() {
    let conn = edit_state_test_conn();
    conn.execute(
        "INSERT INTO edit_state VALUES('video:c:/clips/old.mp4', 'video', 'c:/clips/old.mp4', 1, 2, '{\"v\":1,\"t\":\"overlay words\"}', 77)",
        [],
    )
    .unwrap();
    let (_, ops) = edit_state_read(&conn, "video", "c:/clips/old.mp4", 1, 2).unwrap();
    assert!(ops.contains("overlay words"));
    let (id, target, stored_ops, updated): (String, String, String, i64) = conn
        .query_row("SELECT id, target, ops, updated_at FROM edit_state", [], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))
        .unwrap();
    assert!(!id.contains("old.mp4"), "the legacy id is gone");
    assert!(target.starts_with(ENC_PREFIX) && stored_ops.starts_with(ENC_PREFIX), "target and ops are sealed now");
    assert_eq!(updated, 77, "the retention clock keeps running");
    assert!(edit_state_read(&conn, "video", "c:/clips/old.mp4", 1, 2).unwrap().1.contains("overlay words"));
}

#[test]
fn startup_pass_seals_every_plain_edit_state_row_once() {
    let conn = edit_state_test_conn();
    for (id, target, ts) in [("video:c:/a/one.mp4", "c:/a/one.mp4", 11), ("video:c:/a/two.mp4", "c:/a/two.mp4", 22)] {
        conn.execute("INSERT INTO edit_state VALUES(?1, 'video', ?2, 1, 2, '{\"v\":1,\"t\":\"words\"}', ?3)", params![id, target, ts]).unwrap();
    }
    assert_eq!(edit_state_seal_all(&conn), 2);
    let mut st = conn.prepare("SELECT id, target, ops, updated_at FROM edit_state ORDER BY updated_at").unwrap();
    let rows: Vec<(String, String, String, i64)> = st.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?))).unwrap().flatten().collect();
    assert_eq!(rows.len(), 2);
    for ((id, target, ops, ts), (want_ts, path)) in rows.iter().zip([(11, "c:/a/one.mp4"), (22, "c:/a/two.mp4")]) {
        assert_eq!(*id, edit_state_id("video", path));
        assert!(target.starts_with(ENC_PREFIX) && ops.starts_with(ENC_PREFIX));
        assert_eq!(*ts, want_ts);
    }
    assert_eq!(edit_state_seal_all(&conn), 0, "a second run writes nothing");
}

#[test]
fn editor_draft_reads_an_old_unsealed_row() {
    let conn = editor_drafts_test_conn();
    conn.execute("INSERT INTO editor_drafts(id, prompt_id, name, text, variants, updated_at) VALUES('current','p1','Old','Old body','[]',5)", []).unwrap();
    let d = editor_draft_read(&conn).unwrap();
    assert_eq!((d.name.as_str(), d.text.as_str(), d.variants.as_str()), ("Old", "Old body", "[]"));
}

// A read-only instance (another machine owns the folder) reads edit states and drafts without
// sealing or deleting anything in the owner's database.
#[test]
fn a_read_only_read_of_edit_state_and_draft_writes_nothing() {
    let conn = edit_state_test_conn();
    conn.execute(
        "INSERT INTO edit_state VALUES('video:c:/clips/old.mp4', 'video', 'c:/clips/old.mp4', 1, 2, '{\"v\":1,\"t\":\"words\"}', 77)",
        [],
    )
    .unwrap();
    let (_, ops) = edit_state_read_with(&conn, "video", "c:/clips/old.mp4", 1, 2, false).unwrap();
    assert!(ops.contains("words"));
    let (id, ops_stored): (String, String) = conn.query_row("SELECT id, ops FROM edit_state", [], |r| Ok((r.get(0)?, r.get(1)?))).unwrap();
    assert_eq!(id, "video:c:/clips/old.mp4", "the row keeps its legacy id");
    assert!(!ops_stored.starts_with(ENC_PREFIX), "the row stays unsealed");

    let conn = editor_drafts_test_conn();
    conn.execute("INSERT INTO editor_drafts(id, prompt_id, name, text, variants, updated_at) VALUES('current','p1','Old','Old body','[]',5)", []).unwrap();
    assert_eq!(editor_draft_read_with(&conn, false).unwrap().text, "Old body");
    let raw: String = conn.query_row("SELECT text FROM editor_drafts", [], |r| r.get(0)).unwrap();
    assert_eq!(raw, "Old body", "the draft stays unsealed");
    conn.execute("UPDATE editor_drafts SET name='enc:v1:AAAA', text='enc:v1:AAAA', variants='enc:v1:AAAA'", []).unwrap();
    assert!(editor_draft_read_with(&conn, false).is_none());
    let count: i64 = conn.query_row("SELECT COUNT(*) FROM editor_drafts", [], |r| r.get(0)).unwrap();
    assert_eq!(count, 1, "an unreadable draft is not deleted from the owner's folder");
}

// Same upsert SQL as save_editor_draft, run directly against a bare
// in-memory connection - the async command itself only exists to fetch its
// own AppHandle-bound connection, no test harness for that here (same
// reasoning as the edit_state roundtrip test right above).
#[test]
fn editor_draft_write_then_overwrite_keeps_a_single_current_row() {
    let conn = editor_drafts_test_conn();
    let upsert = "INSERT INTO editor_drafts(id, prompt_id, name, text, variants, updated_at) VALUES('current',?1,?2,?3,?4,?5)
             ON CONFLICT(id) DO UPDATE SET prompt_id=excluded.prompt_id, name=excluded.name, text=excluded.text, variants=excluded.variants, updated_at=excluded.updated_at";
    conn.execute(upsert, params!["neu", "First", "Hello", "[]", 100i64]).unwrap();
    conn.execute(upsert, params!["p1", "First edited", "Hello there", "[]", 200i64]).unwrap();
    let count: i64 = conn.query_row("SELECT COUNT(*) FROM editor_drafts", [], |r| r.get(0)).unwrap();
    assert_eq!(count, 1, "a second write overwrites the single current row, it never accumulates rows");
    let (prompt_id, name, text): (String, String, String) = conn
        .query_row("SELECT prompt_id, name, text FROM editor_drafts WHERE id = 'current'", [], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
        .unwrap();
    assert_eq!((prompt_id.as_str(), name.as_str(), text.as_str()), ("p1", "First edited", "Hello there"));
}

#[test]
fn editor_draft_delete_removes_the_row_the_same_way_a_save_does() {
    let conn = editor_drafts_test_conn();
    conn.execute(
        "INSERT INTO editor_drafts(id, prompt_id, name, text, variants, updated_at) VALUES('current','p1','A','B','[]',100)",
        [],
    )
    .unwrap();
    conn.execute("DELETE FROM editor_drafts WHERE id = 'current'", []).unwrap();
    let count: i64 = conn.query_row("SELECT COUNT(*) FROM editor_drafts", [], |r| r.get(0)).unwrap();
    assert_eq!(count, 0, "an orderly close, save or discard alike, must leave no draft behind");
}

#[test]
fn discard_editor_draft_if_removes_the_row_only_when_its_own_entry_matches() {
    let conn = editor_drafts_test_conn();
    conn.execute(
        "INSERT INTO editor_drafts(id, prompt_id, name, text, variants, updated_at) VALUES('current','p1','A','B','[]',100)",
        [],
    )
    .unwrap();
    discard_editor_draft_if(&conn, |t| t == "p2"); // an unrelated prompt was deleted
    let count: i64 = conn.query_row("SELECT COUNT(*) FROM editor_drafts", [], |r| r.get(0)).unwrap();
    assert_eq!(count, 1, "a draft for a different entry must survive an unrelated delete");
    discard_editor_draft_if(&conn, |t| t == "p1"); // its own entry was deleted
    let count: i64 = conn.query_row("SELECT COUNT(*) FROM editor_drafts", [], |r| r.get(0)).unwrap();
    assert_eq!(count, 0, "the draft disappears once the entry it belongs to is gone");
}

#[test]
fn discard_editor_draft_if_covers_a_batch_delete_set_too() {
    let conn = editor_drafts_test_conn();
    conn.execute(
        "INSERT INTO editor_drafts(id, prompt_id, name, text, variants, updated_at) VALUES('current','p3','A','B','[]',100)",
        [],
    )
    .unwrap();
    let ids: std::collections::HashSet<&str> = ["p1", "p2", "p3"].into_iter().collect();
    discard_editor_draft_if(&conn, |t| ids.contains(t));
    let count: i64 = conn.query_row("SELECT COUNT(*) FROM editor_drafts", [], |r| r.get(0)).unwrap();
    assert_eq!(count, 0, "batch_prompts's delete branch matches on the same idset a single delete uses a plain equality for");
}

#[test]
fn discard_editor_draft_if_is_a_no_op_when_no_draft_exists() {
    let conn = editor_drafts_test_conn();
    discard_editor_draft_if(&conn, |_| true); // nothing to delete, must not panic or error
    let count: i64 = conn.query_row("SELECT COUNT(*) FROM editor_drafts", [], |r| r.get(0)).unwrap();
    assert_eq!(count, 0);
}

#[test]
fn composer_draft_is_sealed_and_lives_beside_the_editor_draft() {
    let conn = editor_drafts_test_conn();
    editor_draft_write(&conn, "p1", "Name", "Editor body", "[]", 100).unwrap();
    composer_draft_write(&conn, "Half-typed composer text", 101).unwrap();
    let raw: String = conn.query_row("SELECT text FROM editor_drafts WHERE id = 'composer'", [], |r| r.get(0)).unwrap();
    assert!(!raw.contains("Half-typed"), "the composer draft must not hold the plaintext");
    assert_eq!(composer_draft_read_with(&conn, true).as_deref(), Some("Half-typed composer text"));
    // The editor draft is untouched by the composer row and the other way round.
    assert_eq!(editor_draft_read(&conn).unwrap().text, "Editor body");
    composer_draft_write(&conn, "Changed", 102).unwrap();
    assert_eq!(composer_draft_read_with(&conn, true).as_deref(), Some("Changed"));
    let rows: i64 = conn.query_row("SELECT COUNT(*) FROM editor_drafts", [], |r| r.get(0)).unwrap();
    assert_eq!(rows, 2);
}

#[test]
fn an_empty_composer_text_removes_the_draft() {
    let conn = editor_drafts_test_conn();
    composer_draft_write(&conn, "Something", 1).unwrap();
    composer_draft_write(&conn, "  \n ", 2).unwrap();
    assert!(composer_draft_read_with(&conn, true).is_none());
    let rows: i64 = conn.query_row("SELECT COUNT(*) FROM editor_drafts WHERE id = 'composer'", [], |r| r.get(0)).unwrap();
    assert_eq!(rows, 0);
}

#[test]
fn an_undecryptable_composer_draft_is_dropped_only_when_healing() {
    let conn = editor_drafts_test_conn();
    conn.execute("INSERT INTO editor_drafts(id, prompt_id, name, text, variants, updated_at) VALUES('composer','','','enc:v1:AAAA','',5)", []).unwrap();
    assert!(composer_draft_read_with(&conn, false).is_none());
    let kept: i64 = conn.query_row("SELECT COUNT(*) FROM editor_drafts", [], |r| r.get(0)).unwrap();
    assert_eq!(kept, 1, "a read-only instance never deletes");
    assert!(composer_draft_read_with(&conn, true).is_none());
    let left: i64 = conn.query_row("SELECT COUNT(*) FROM editor_drafts", [], |r| r.get(0)).unwrap();
    assert_eq!(left, 0);
}

#[test]
fn sweep_edit_state_keeps_rows_while_their_drive_or_share_is_away() {
    let conn = edit_state_test_conn();
    let now = (now_ms() / 1000) as i64;
    for target in ["e:\\clips\\a.mp4", "\\\\nas\\media\\b.mp4"] {
        conn.execute("INSERT INTO edit_state VALUES(?1, 'video', ?1, 1, 1, '{}', ?2)", params![target, now - 90 * 86400]).unwrap();
    }
    assert_eq!(sweep_edit_state_conn(&conn, |_| false, 30.0), 0);
    assert_eq!(sweep_edit_state_conn(&conn, |p| p.ends_with('\\'), 30.0), 2, "root back, file still gone");
}

#[test]
fn a_backup_snapshot_that_cannot_be_queried_is_not_counted_as_clean() {
    let dir = std::env::temp_dir().join(format!("ps-purge-unreadable-{}", std::process::id()));
    let folder = dir.join("20260101-000000");
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(folder.join("data.db"), [b'x'; 4096]).unwrap();
    let counts = purge_clip_inbox_from_backups_impl(&dir);
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(counts, (0, 1));
}

#[test]
fn a_save_still_running_when_the_draft_is_discarded_leaves_no_row() {
    let conn = edit_state_test_conn();
    conn.execute_batch("ALTER TABLE edit_state ADD COLUMN vetted TEXT;").unwrap();
    let (path, other) = ("c:/clips/discarded-late.mp4", "c:/clips/untouched-late.mp4");
    let now = (now_ms() / 1000) as i64;
    let rows = || conn.query_row("SELECT COUNT(*) FROM edit_state", [], |r| r.get::<_, i64>(0)).unwrap();
    // Both saves took their count, then one target was thrown away while they checked their files.
    let since = edit_state_discard_count("video", path);
    let other_since = edit_state_discard_count("video", other);
    edit_state_discard(&conn, "video", path).unwrap();
    edit_state_write_unless_discarded(&conn, "video", path, 1, 2, "{\"v\":1}", &[], now, since).unwrap();
    assert_eq!(rows(), 0, "the late write stays away");
    edit_state_write_unless_discarded(&conn, "video", other, 1, 2, "{\"v\":1}", &[], now, other_since).unwrap();
    assert_eq!(rows(), 1, "another target is not affected");
    // A save that starts after the discard stores again.
    let since = edit_state_discard_count("video", path);
    edit_state_write_unless_discarded(&conn, "video", path, 1, 2, "{\"v\":1}", &[], now, since).unwrap();
    assert_eq!(rows(), 2);
    // The command reads its count before it waits for the file checks.
    let src = include_str!("../drafts.rs").replace("\r\n", "\n");
    let body = src.split("pub(crate) async fn save_edit_state(").nth(1).unwrap();
    let body = &body[..body.find("edit_state_write_unless_discarded(").expect("the command writes through the check")];
    assert!(body.find("edit_state_discard_count(").unwrap() < body.find("spawn_blocking").unwrap());
}

#[test]
fn the_scheduled_edit_state_sweep_expires_nothing_by_age_after_a_clock_jump() {
    let src = include_str!("../drafts.rs").replace("\r\n", "\n");
    let rest = &src[src.find("pub(crate) fn sweep_edit_state_tick(").expect("the scheduled sweep")..];
    let body = &rest[..rest.find("\n}\n").unwrap()];
    assert!(body.contains("if age_purges_paused() { 0.0 } else { edit_state_keep_days(app) }"));
}

#[test]
fn a_finished_export_drops_only_the_draft_it_holds() {
    let conn = edit_state_test_conn();
    let path = "c:/clips/exported.mp4";
    let exported = r#"{"v":1,"ops":[{"tool":"cut"}],"audio":{}}"#;
    let count = || conn.query_row("SELECT COUNT(*) FROM edit_state", [], |r| r.get::<_, i64>(0)).unwrap();
    assert!(!edit_state_discard_exported(&conn, path, exported), "no draft, nothing to drop");
    edit_state_write(&conn, "video", path, 1, 2, r#"{"v":1,"ops":[],"audio":{}}"#, 3).unwrap();
    assert!(!edit_state_discard_exported(&conn, path, exported));
    assert_eq!(count(), 1, "later edits are not in the file and stay");
    edit_state_write(&conn, "video", path, 1, 2, exported, 3).unwrap();
    let since = edit_state_discard_count("video", path);
    assert!(edit_state_discard_exported(&conn, path, exported));
    assert_eq!((count(), edit_state_discard_count("video", path)), (0, since), "a save on its way is still stored");
    let body = include_str!("../video_editor_export.rs").split("fn export_video(").nth(1).unwrap();
    assert!(body.split("Err(_) => None,").next().unwrap().contains("edit_state_discard_exported("), "done by the backend after success");
}
