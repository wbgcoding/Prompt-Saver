use super::*;
use super::backup_import_common::test_prompt;
use super::common::scratch_dir;
use super::diff_writes_common::numbered_prompts;

// ---- row key: one DPAPI-sealed data key, every data.db value sealed under it ----

// A real database file with the full schema and the current migrations applied.
fn migrated_db(area: &str, tag: &str) -> (PathBuf, Connection) {
    let dir = scratch_dir(area, tag);
    let path = dir.join("data.db");
    let conn = Connection::open(&path).unwrap();
    migrate_db(&conn).unwrap();
    (path, conn)
}

fn raw_cell(conn: &Connection, sql: &str) -> String {
    conn.query_row(sql, [], |r| r.get(0)).unwrap()
}

fn stored_key_text_of(conn: &Connection) -> Option<String> {
    conn.query_row("SELECT value FROM meta WHERE key = 'row_key_v1'", [], |r| r.get(0)).ok()
}

#[test]
fn rowkey_migration_creates_the_key_and_bumps_the_version_together() {
    let (_, conn) = migrated_db("rowkey", "fresh");
    assert_eq!(db_schema_version(&conn).unwrap(), LATEST_DB_VERSION);
    assert!(stored_key_text_of(&conn).is_some(), "a database at the latest version always carries its row key");
    // The key is itself DPAPI-sealed (v1 text is raw base64 of the DPAPI blob, never 32 plain bytes).
    let blob = base64_decode(&stored_key_text_of(&conn).unwrap());
    assert!(blob.len() > 32, "the stored key must be the sealed blob, not the raw key");
}

#[test]
fn rowkey_database_with_v2_values_carries_a_newer_version_number() {
    // Builds that check the schema version (every build from this one on) refuse anything newer
    // than they know. The one release before the row key (3.1.0) has no such check and would read
    // `enc:v2:` text as plain: that way back is the data.db.pre-v2 copy, see the test below.
    const PREVIOUS_RELEASE_LATEST: i32 = 1;
    let dir = scratch_dir("rowkey", "oldrefuse");
    let conn = Connection::open(dir.join("data.db")).unwrap();
    // A database as the previous release left it: version 1, settings sealed per value.
    migrate_schema_v1_for_test(&conn);
    conn.execute_batch("PRAGMA user_version = 1").unwrap();
    let v1 = enc_str(&serde_json::to_string(&Settings::default()).unwrap());
    conn.execute("INSERT INTO meta(key, value) VALUES('settings', ?1)", params![v1]).unwrap();

    migrate_db(&conn).unwrap();

    let version = db_schema_version(&conn).unwrap();
    assert!(version > PREVIOUS_RELEASE_LATEST, "a version-checking build must see a newer database");
    // Key, first v2 value and the version bump are one commit: nothing v2 exists at version 1.
    assert!(stored_key_text_of(&conn).is_some());
    let settings = raw_cell(&conn, "SELECT value FROM meta WHERE key = 'settings'");
    assert!(settings.starts_with(ENC_PREFIX_V2), "the settings row is the first v2 value");
    assert!(read_db_settings(&conn).0.is_some(), "and it reads back");
}

fn migrate_schema_v1_for_test(conn: &Connection) {
    let tx = Transaction::new_unchecked(conn, rusqlite::TransactionBehavior::Immediate).unwrap();
    let saved = db_schema_version(&tx).unwrap();
    assert_eq!(saved, 0);
    // Only the first migration step: what a build before the row key ran.
    tx.execute_batch(
        "CREATE TABLE IF NOT EXISTS prompts(id TEXT PRIMARY KEY, ord INTEGER NOT NULL, data TEXT NOT NULL);
         CREATE TABLE IF NOT EXISTS trash(id TEXT PRIMARY KEY, ord INTEGER NOT NULL, data TEXT NOT NULL);
         CREATE TABLE IF NOT EXISTS meta(key TEXT PRIMARY KEY, value TEXT NOT NULL);
         CREATE TABLE IF NOT EXISTS copy_log(ts INTEGER NOT NULL, id TEXT NOT NULL);
         CREATE TABLE IF NOT EXISTS usage_daily(day INTEGER NOT NULL, id TEXT NOT NULL, n INTEGER NOT NULL, PRIMARY KEY(day, id));
         CREATE TABLE IF NOT EXISTS prompt_versions(id INTEGER PRIMARY KEY AUTOINCREMENT, prompt_id TEXT NOT NULL, ts INTEGER NOT NULL, name TEXT NOT NULL, text TEXT NOT NULL, variants TEXT NOT NULL DEFAULT '');
         CREATE TABLE IF NOT EXISTS clip_inbox(id INTEGER PRIMARY KEY AUTOINCREMENT, ts INTEGER NOT NULL, text TEXT NOT NULL);
         CREATE TABLE IF NOT EXISTS edit_state(id TEXT PRIMARY KEY, kind TEXT NOT NULL, target TEXT NOT NULL, size INTEGER NOT NULL, mtime INTEGER NOT NULL, ops TEXT NOT NULL, updated_at INTEGER NOT NULL, vetted TEXT);
         CREATE TABLE IF NOT EXISTS editor_drafts(id TEXT PRIMARY KEY, prompt_id TEXT NOT NULL, name TEXT NOT NULL, text TEXT NOT NULL, variants TEXT NOT NULL DEFAULT '', updated_at INTEGER NOT NULL);",
    )
    .unwrap();
    tx.commit().unwrap();
}

#[test]
fn rowkey_v2_round_trip_through_the_store_writers() {
    let (_, mut conn) = migrated_db("rowkey", "roundtrip");
    let prompts = numbered_prompts(5);
    let mut written = WrittenRows::new();
    db_write_prompts(&mut conn, &prompts, &mut written).unwrap();
    for (_, _, blob) in stored_rows(&conn, "prompts") {
        assert!(blob.starts_with(ENC_PREFIX_V2), "a data.db row is written as v2: {}", &blob[..12.min(blob.len())]);
        assert!(!blob.contains("Name "), "the stored text carries no plaintext");
    }
    let settings = Settings { minimize_to_tray: false, ..Settings::default() };
    db_write_settings(&conn, &settings).unwrap();
    assert!(raw_cell(&conn, "SELECT value FROM meta WHERE key = 'settings'").starts_with(ENC_PREFIX_V2));

    let mut loaded = WrittenRows::new();
    let (rows, settings_back, plaintext, failures, unreadable) = db_load(&conn, &mut loaded);
    assert_eq!((rows.len(), plaintext, failures, unreadable), (5, false, 0, false));
    assert!(settings_back.is_some_and(|s| !s.minimize_to_tray));
    assert_eq!(as_json_all(&rows), as_json_all(&prompts));
    // A save right after the load rewrites nothing: the row hashes come from the fields.
    let before = stored_rows(&conn, "prompts");
    db_write_prompts(&mut conn, &rows, &mut loaded).unwrap();
    assert_eq!(before, stored_rows(&conn, "prompts"));
}

fn as_json_all(rows: &[Prompt]) -> Vec<String> {
    rows.iter().map(|p| serde_json::to_string(p).unwrap()).collect()
}

fn stored_rows(conn: &Connection, table: &str) -> Vec<(String, i64, String)> {
    super::diff_writes_common::stored_rows(conn, table)
}

#[test]
fn rowkey_nonce_is_fresh_for_every_write() {
    let (_, conn) = migrated_db("rowkey", "nonce");
    let a = enc_row(&conn, "same text");
    let b = enc_row(&conn, "same text");
    assert!(a.starts_with(ENC_PREFIX_V2) && b.starts_with(ENC_PREFIX_V2));
    assert_ne!(a, b, "sealing the same text twice must give different bytes");
    let nonce = |s: &str| base64_decode(s.strip_prefix(ENC_PREFIX_V2).unwrap())[..12].to_vec();
    assert_ne!(nonce(&a), nonce(&b));
    assert_eq!(dec_str(&a), "same text");
    assert_eq!(dec_str(&b), "same text");
}

#[test]
fn rowkey_v1_values_stay_readable() {
    let (_, mut conn) = migrated_db("rowkey", "v1read");
    let p = test_prompt("old1");
    let json = serde_json::to_string(&p).unwrap();
    let v1 = enc_str(&json);
    assert!(v1.starts_with(ENC_PREFIX), "enc_str keeps writing v1");
    conn.execute("INSERT INTO prompts(id, ord, data) VALUES('old1', 0, ?1)", params![v1]).unwrap();
    assert_eq!(dec_str_strict(&v1).as_deref(), Some(json.as_str()));
    let mut written = WrittenRows::new();
    let (rows, _, plaintext, failures, _) = db_load(&conn, &mut written);
    assert_eq!((rows.len(), plaintext, failures), (1, false, 0), "a v1 row loads and counts as sealed");
    // An untouched v1 row is not rewritten by a save.
    db_write_prompts(&mut conn, &rows, &mut written).unwrap();
    assert_eq!(raw_cell(&conn, "SELECT data FROM prompts"), v1);
}

#[test]
fn rowkey_conversion_moves_every_table_and_column_and_is_idempotent() {
    let (_, conn) = migrated_db("rowkey", "convert");
    let p = serde_json::to_string(&test_prompt("a")).unwrap();
    let seal1 = |s: &str| enc_str(s);
    conn.execute("INSERT INTO prompts(id, ord, data) VALUES('a', 0, ?1)", params![seal1(&p)]).unwrap();
    conn.execute("INSERT INTO trash(id, ord, data) VALUES('t', 0, ?1)", params![seal1(&p)]).unwrap();
    conn.execute(
        "INSERT INTO prompt_versions(prompt_id, ts, name, text, variants) VALUES('a', 1, ?1, ?2, ?3)",
        params![seal1("vname"), seal1("vtext"), seal1("vvars")],
    )
    .unwrap();
    conn.execute("INSERT INTO clip_inbox(ts, text) VALUES(1, ?1)", params![seal1("clip")]).unwrap();
    conn.execute(
        "INSERT INTO edit_state(id, kind, target, size, mtime, ops, updated_at, vetted) VALUES('k:1', 'k', ?1, 1, 1, ?2, 1, ?3)",
        params![seal1("C:/x.mp4"), seal1("{\"ops\":1}"), seal1("[]")],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO editor_drafts(id, prompt_id, name, text, variants, updated_at) VALUES('current', 'a', ?1, ?2, ?3, 1)",
        params![seal1("dn"), seal1("dt"), seal1("dv")],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO editor_drafts(id, prompt_id, name, text, variants, updated_at) VALUES('composer', '', '', ?1, '', 1)",
        params![seal1("composer text")],
    )
    .unwrap();
    // A plain (never sealed) value and an empty one stay exactly as they are.
    conn.execute("INSERT INTO prompt_versions(prompt_id, ts, name, text, variants) VALUES('a', 2, 'plain', 'plain', '')", []).unwrap();
    conn.execute("INSERT INTO meta(key, value) VALUES('settings', ?1)", params![seal1(&serde_json::to_string(&Settings::default()).unwrap())]).unwrap();

    let converted = rowkey_convert(&conn);
    assert_eq!(converted, 2 + 3 + 1 + 3 + 3 + 1 + 1, "every v1 value of every table is converted");
    for sql in [
        "SELECT data FROM prompts",
        "SELECT data FROM trash",
        "SELECT name FROM prompt_versions WHERE ts = 1",
        "SELECT text FROM prompt_versions WHERE ts = 1",
        "SELECT variants FROM prompt_versions WHERE ts = 1",
        "SELECT text FROM clip_inbox",
        "SELECT target FROM edit_state",
        "SELECT ops FROM edit_state",
        "SELECT vetted FROM edit_state",
        "SELECT name FROM editor_drafts WHERE id = 'current'",
        "SELECT text FROM editor_drafts WHERE id = 'current'",
        "SELECT variants FROM editor_drafts WHERE id = 'current'",
        "SELECT text FROM editor_drafts WHERE id = 'composer'",
        "SELECT value FROM meta WHERE key = 'settings'",
    ] {
        assert!(raw_cell(&conn, sql).starts_with(ENC_PREFIX_V2), "{sql} must be v2 after the conversion");
    }
    assert_eq!(raw_cell(&conn, "SELECT name FROM prompt_versions WHERE ts = 2"), "plain");
    // Values read back unchanged.
    assert_eq!(dec_str(&raw_cell(&conn, "SELECT data FROM trash")), p);
    assert_eq!(dec_str(&raw_cell(&conn, "SELECT text FROM editor_drafts WHERE id = 'composer'")), "composer text");
    assert_eq!(dec_str(&raw_cell(&conn, "SELECT vetted FROM edit_state")), "[]");
    assert!(composer_draft_read_with(&conn, false).is_some_and(|t| t == "composer text"));
    assert!(editor_draft_read_with(&conn, false).is_some_and(|d| d.text == "dt" && d.name == "dn"));

    // Second run: nothing left, nothing rewritten.
    let snapshot = raw_cell(&conn, "SELECT group_concat(data, '|') FROM prompts");
    assert_eq!(rowkey_convert(&conn), 0);
    assert_eq!(raw_cell(&conn, "SELECT group_concat(data, '|') FROM prompts"), snapshot);
}

fn rowkey_convert(conn: &Connection) -> usize {
    convert_v1_rows(conn).unwrap()
}

#[test]
fn rowkey_conversion_leaves_a_value_that_changed_meanwhile_alone() {
    let (_, conn) = migrated_db("rowkey", "cas");
    conn.execute("INSERT INTO clip_inbox(ts, text) VALUES(1, ?1)", params![enc_str("old")]).unwrap();
    let racing = enc_row(&conn, "newer");
    // The conversion reads the v1 value; before it writes, a writer replaces the cell.
    let stored: String = raw_cell(&conn, "SELECT text FROM clip_inbox");
    conn.execute("UPDATE clip_inbox SET text = ?1", params![racing.clone()]).unwrap();
    let changed = conn
        .execute("UPDATE clip_inbox SET text = ?1 WHERE rowid = 1 AND text = ?2", params![enc_row(&conn, "old"), stored])
        .unwrap();
    assert_eq!(changed, 0, "the compare-and-swap form the conversion uses skips a changed cell");
    assert_eq!(raw_cell(&conn, "SELECT text FROM clip_inbox"), racing);
}

#[test]
fn rowkey_unreadable_key_skips_the_row_and_never_panics() {
    let (_, conn) = migrated_db("rowkey", "wrongkey");
    // A value sealed under a key this database never held.
    let (_, other) = migrated_db("rowkey", "wrongkey-other");
    let foreign = enc_row(&other, &serde_json::to_string(&test_prompt("x")).unwrap());
    forget_keys_for_test();
    load_row_key(&conn);
    assert!(foreign.starts_with(ENC_PREFIX_V2));
    assert_eq!(dec_str_strict(&foreign), None, "a value of an unknown key is unreadable, not garbage");
    assert_eq!(dec_str(&foreign), "");
    conn.execute("INSERT INTO prompts(id, ord, data) VALUES('x', 0, ?1)", params![foreign]).unwrap();
    let (rows, _, _, failures, _) = db_load(&conn, &mut WrittenRows::new());
    assert!(rows.is_empty());
    assert_eq!(failures, 1, "an unreadable sealed row is a load failure, which locks the writes like a v1 one");
}

#[test]
fn rowkey_flipped_byte_is_rejected() {
    let (_, conn) = migrated_db("rowkey", "tamper");
    let sealed = enc_row(&conn, "a perfectly fine prompt text");
    assert_eq!(dec_str_strict(&sealed).as_deref(), Some("a perfectly fine prompt text"));
    let body = sealed.strip_prefix(ENC_PREFIX_V2).unwrap();
    let mut raw = base64_decode(body);
    for at in [0, 12, raw.len() / 2, raw.len() - 1] {
        raw[at] ^= 1;
        let tampered = format!("{ENC_PREFIX_V2}{}", base64_encode(&raw));
        assert_eq!(dec_str_strict(&tampered), None, "flipping byte {at} must fail the tag");
        raw[at] ^= 1;
    }
    for bad in [format!("{ENC_PREFIX_V2}"), format!("{ENC_PREFIX_V2}AAAA"), format!("{ENC_PREFIX_V2}!!!!not base64")] {
        assert_eq!(dec_str_strict(&bad), None);
    }
}

#[test]
fn rowkey_racing_openers_end_with_one_key() {
    let dir = scratch_dir("rowkey", "race");
    let path = dir.join("data.db");
    let barrier = Arc::new(std::sync::Barrier::new(6));
    let handles: Vec<_> = (0..6)
        .map(|_| {
            let (path, barrier) = (path.clone(), barrier.clone());
            std::thread::spawn(move || {
                let conn = Connection::open(&path).unwrap();
                conn.busy_timeout(Duration::from_secs(20)).unwrap();
                barrier.wait();
                migrate_db(&conn).unwrap();
                ensure_row_key(&conn).map(|k| k.0)
            })
        })
        .collect();
    let keys: Vec<[u8; 32]> = handles.into_iter().map(|h| h.join().unwrap().expect("every opener has a key")).collect();
    assert!(keys.windows(2).all(|w| w[0] == w[1]), "all openers must hold the same key");
    let conn = Connection::open(&path).unwrap();
    let rows: i64 = conn.query_row("SELECT COUNT(*) FROM meta WHERE key = 'row_key_v1'", [], |r| r.get(0)).unwrap();
    assert_eq!(rows, 1);
    assert_eq!(load_row_key(&conn).map(|k| k.0), Some(keys[0]));
}

#[test]
fn rowkey_a_stored_key_that_cannot_be_read_is_never_replaced() {
    let (_, conn) = migrated_db("rowkey", "keep");
    conn.execute("UPDATE meta SET value = 'AAAAAAAAAAAAAAAAAAAAAAAA' WHERE key = 'row_key_v1'", []).unwrap();
    assert!(ensure_row_key(&conn).is_none());
    assert_eq!(stored_key_text_of(&conn).as_deref(), Some("AAAAAAAAAAAAAAAAAAAAAAAA"), "rows sealed under it must not be buried by a new key");
    // Writers fall back to the per-value form meanwhile.
    assert!(enc_row(&conn, "x").starts_with(ENC_PREFIX));
}

#[test]
fn rowkey_restoring_a_backup_with_a_foreign_key_keeps_every_row_readable() {
    let dir = scratch_dir("rowkey", "restore");
    let (target, staged) = (dir.join("live.db"), dir.join("backup.db"));
    let (live_prompts, backup_prompts) = (numbered_prompts(2), numbered_prompts(4));
    {
        let mut conn = Connection::open(&target).unwrap();
        migrate_db(&conn).unwrap();
        db_write_prompts(&mut conn, &live_prompts, &mut WrittenRows::new()).unwrap();
        db_write_settings(&conn, &Settings { minimize_to_tray: false, ..Settings::default() }).unwrap();
    }
    {
        let mut conn = Connection::open(&staged).unwrap();
        migrate_db(&conn).unwrap();
        // Another installation: its own key, never the live one.
        conn.execute("DELETE FROM meta WHERE key = 'row_key_v1'", []).unwrap();
        conn.execute("INSERT INTO meta(key, value) VALUES('row_key_v1', ?1)", params![new_sealed_key_text().unwrap()]).unwrap();
        db_write_prompts(&mut conn, &backup_prompts, &mut WrittenRows::new()).unwrap();
        conn.execute(
            "INSERT INTO prompt_versions(prompt_id, ts, name, text, variants) VALUES('id000', 1, ?1, ?2, ?3)",
            params![enc_row(&conn, "n"), enc_row(&conn, "t"), enc_row(&conn, "")],
        )
        .unwrap();
        conn.execute("INSERT INTO clip_inbox(ts, text) VALUES(1, ?1)", params![enc_row(&conn, "clip")]).unwrap();
    }
    let live_key = load_row_key(&Connection::open(&target).unwrap()).unwrap().0;
    let backup_key = load_row_key(&Connection::open(&staged).unwrap()).unwrap().0;
    assert_ne!(live_key, backup_key);

    restore_selective(&target, &staged, "data").unwrap();

    // Only what the live database itself holds may be known now: the backup's key is forgotten,
    // so a row still sealed under it would come back unreadable.
    forget_keys_for_test();
    let conn = Connection::open(&target).unwrap();
    assert!(load_row_key(&conn).is_some_and(|k| k.0 == live_key), "the live key stays the live key");
    let (rows, settings, _, failures, unreadable) = db_load(&conn, &mut WrittenRows::new());
    assert_eq!((rows.len(), failures, unreadable), (4, 0, false), "every restored row reads with the live key");
    assert!(settings.is_some_and(|s| !s.minimize_to_tray), "the data scope keeps the live settings");
    assert_eq!(dec_str(&raw_cell(&conn, "SELECT text FROM prompt_versions")), "t");
    assert_eq!(dec_str(&raw_cell(&conn, "SELECT text FROM clip_inbox")), "clip");
    for (_, _, blob) in stored_rows(&conn, "prompts") {
        assert!(blob.starts_with(ENC_PREFIX_V2));
    }
}

#[test]
fn rowkey_restoring_the_settings_row_of_a_foreign_key_reseals_it() {
    let dir = scratch_dir("rowkey", "restore-settings");
    let (target, staged) = (dir.join("live.db"), dir.join("backup.db"));
    {
        let conn = Connection::open(&target).unwrap();
        migrate_db(&conn).unwrap();
        db_write_settings(&conn, &Settings::default()).unwrap();
    }
    {
        let conn = Connection::open(&staged).unwrap();
        migrate_db(&conn).unwrap();
        conn.execute("DELETE FROM meta WHERE key = 'row_key_v1'", []).unwrap();
        conn.execute("INSERT INTO meta(key, value) VALUES('row_key_v1', ?1)", params![new_sealed_key_text().unwrap()]).unwrap();
        db_write_settings(&conn, &Settings { minimize_to_tray: false, ..Settings::default() }).unwrap();
    }
    restore_selective(&target, &staged, "settings").unwrap();
    forget_keys_for_test();
    let conn = Connection::open(&target).unwrap();
    load_row_key(&conn);
    let (settings, _, unreadable) = read_db_settings(&conn);
    assert!(!unreadable && settings.is_some_and(|s| !s.minimize_to_tray));
}

#[test]
fn rowkey_files_outside_the_database_keep_the_per_value_form() {
    // The legacy JSON pair, name caches and key sidecars are written by enc_str.
    let sealed = enc_str("{\"x\":1}");
    assert!(sealed.starts_with(ENC_PREFIX) && !sealed.starts_with(ENC_PREFIX_V2));
    let dir = scratch_dir("rowkey", "files");
    let path = dir.join("prompts.json");
    assert!(write_sealed_json(&path, &vec![test_prompt("a")]));
    let on_disk = fs::read_to_string(&path).unwrap();
    assert!(on_disk.starts_with(ENC_PREFIX), "a sealed file stays v1: {}", &on_disk[..8]);
    assert!(matches!(read_sealed_json::<Vec<Prompt>>(&path), SealedRead::Loaded(v) if v.len() == 1));
    // Plaintext that merely starts like a v2 value survives the plaintext fallback intact.
    FORCE_PLAINTEXT_FALLBACK.with(|f| f.set(true));
    let tricky = "enc:v2:this is just text";
    let stored = enc_str(tricky);
    FORCE_PLAINTEXT_FALLBACK.with(|f| f.set(false));
    assert_eq!(dec_str(&stored), tricky);
}

#[test]
fn rowkey_drafts_are_written_as_v2() {
    let (_, conn) = migrated_db("rowkey", "drafts");
    editor_draft_write(&conn, "p1", "name", "text", "vars", 5).unwrap();
    composer_draft_write(&conn, "composer", 6).unwrap();
    for sql in [
        "SELECT name FROM editor_drafts WHERE id = 'current'",
        "SELECT text FROM editor_drafts WHERE id = 'current'",
        "SELECT variants FROM editor_drafts WHERE id = 'current'",
        "SELECT text FROM editor_drafts WHERE id = 'composer'",
    ] {
        assert!(raw_cell(&conn, sql).starts_with(ENC_PREFIX_V2), "{sql}");
    }
    assert_eq!(editor_draft_read_with(&conn, true).map(|d| d.text).as_deref(), Some("text"));
    assert_eq!(composer_draft_read_with(&conn, true).as_deref(), Some("composer"));
    // A sealed v2 draft is not mistaken for a clear one and rewritten on read.
    let before = raw_cell(&conn, "SELECT text FROM editor_drafts WHERE id = 'composer'");
    composer_draft_read_with(&conn, true);
    assert_eq!(raw_cell(&conn, "SELECT text FROM editor_drafts WHERE id = 'composer'"), before);
}

#[test]
fn rowkey_edit_state_rows_are_v2_and_not_resealed_again() {
    let (_, conn) = migrated_db("rowkey", "editstate");
    edit_state_write(&conn, "video", "C:/rec/a.mp4", 10, 20, "{\"a\":1}", 30).unwrap();
    edit_state_write_vetted(&conn, "video", "C:/rec/b.mp4", 10, 20, "{\"a\":2}", &["C:/x".to_string()], 30).unwrap();
    for sql in ["SELECT target FROM edit_state WHERE size = 10 LIMIT 1", "SELECT ops FROM edit_state LIMIT 1"] {
        assert!(raw_cell(&conn, sql).starts_with(ENC_PREFIX_V2));
    }
    assert!(raw_cell(&conn, "SELECT vetted FROM edit_state WHERE vetted IS NOT NULL").starts_with(ENC_PREFIX_V2));
    assert_eq!(edit_state_seal_all(&conn), 0, "v2 rows count as sealed");
    assert_eq!(edit_state_vetted_read(&conn, "video", "C:/rec/b.mp4"), Some(vec!["C:/x".to_string()]));
}

#[test]
fn rowkey_key_is_wiped_when_dropped() {
    let mut key = std::mem::ManuallyDrop::new(RowKey::new([7u8; 32]).unwrap());
    // SAFETY: dropped exactly once; the storage stays valid and is only inspected afterwards.
    unsafe { std::mem::ManuallyDrop::drop(&mut key) };
    assert_eq!(key.0, [0u8; 32]);
}

#[test]
fn rowkey_sealed_values_never_carry_the_key_or_the_plain_text() {
    let (_, conn) = migrated_db("rowkey", "leak");
    let key = load_row_key(&conn).unwrap().0;
    let sealed = enc_row(&conn, "very secret words");
    let raw = base64_decode(sealed.strip_prefix(ENC_PREFIX_V2).unwrap());
    assert!(!raw.windows(17).any(|w| w == b"very secret words"));
    assert!(!raw.windows(32).any(|w| w == key));
}

#[test]
fn rowkey_batched_parallel_load_keeps_order_and_counts_every_failure() {
    let (_, mut conn) = migrated_db("rowkey", "parallel");
    // Enough text to take the threaded path: 150 rows of ~30 KB, a mix of v2, v1 and plain rows.
    let mut prompts = numbered_prompts(150);
    for (i, p) in prompts.iter_mut().enumerate() {
        p.text = format!("{i} {}", "word ".repeat(6_000));
    }
    let mut written = WrittenRows::new();
    db_write_prompts(&mut conn, &prompts, &mut written).unwrap();
    let json = |p: &Prompt| serde_json::to_string(p).unwrap();
    conn.execute("UPDATE prompts SET data = ?1 WHERE id = ?2", params![enc_str(&json(&prompts[7])), prompts[7].id]).unwrap();
    conn.execute("UPDATE prompts SET data = ?1 WHERE id = ?2", params![json(&prompts[9]), prompts[9].id]).unwrap();
    conn.execute("UPDATE prompts SET data = 'enc:v2:AAAA' WHERE id = ?1", params![prompts[11].id]).unwrap();
    let mut loaded = WrittenRows::new();
    let (rows, _, plaintext, failures, _) = db_load(&conn, &mut loaded);
    assert!(plaintext, "the plain row is noticed");
    assert_eq!(failures, 1, "exactly the damaged row fails");
    let expect: Vec<String> = prompts.iter().enumerate().filter(|(i, _)| *i != 11).map(|(_, p)| json(p)).collect();
    assert_eq!(as_json_all(&rows), expect, "order and content survive the worker threads");
}

// ---- review fixes: cold openers, downgrade copy, restore without a live key, own-key reads ----

#[test]
fn rowkey_a_cold_capture_check_reads_the_v2_settings_row() {
    // A fresh process (empty key cache) opens data.db read-only for the capture command line.
    let (path, conn) = migrated_db("rowkey", "cold");
    db_write_settings(&conn, &Settings::default()).unwrap();
    assert!(raw_cell(&conn, "SELECT value FROM meta WHERE key = 'settings'").starts_with(ENC_PREFIX_V2));
    drop(conn);
    forget_keys_for_test();
    assert!(crate::cli::check_cold_capture(path.parent().unwrap()).is_ok(), "the settings row must read with the database's own key");
}

#[test]
fn rowkey_every_opener_makes_the_database_key_known() {
    let (path, conn) = migrated_db("rowkey", "openers");
    db_write_settings(&conn, &Settings::default()).unwrap();
    drop(conn);
    forget_keys_for_test();
    let ro = open_db_readonly(&path).unwrap();
    assert!(!read_db_settings(&ro).2, "a read-only opener reads the settings row");
    forget_keys_for_test();
    let rw = db_conn_at(path.parent().unwrap()).unwrap();
    assert!(!read_db_settings(&rw).2, "a writable opener reads the settings row");
}

fn pre_v2_database(tag: &str) -> (PathBuf, Connection) {
    let dir = scratch_dir("rowkey", tag);
    let path = dir.join("data.db");
    let conn = Connection::open(&path).unwrap();
    migrate_schema_v1_for_test(&conn);
    conn.execute_batch("PRAGMA user_version = 1").unwrap();
    let v1 = enc_str(&serde_json::to_string(&Settings::default()).unwrap());
    conn.execute("INSERT INTO meta(key, value) VALUES('settings', ?1)", params![v1]).unwrap();
    (path, conn)
}

#[test]
fn rowkey_migration_keeps_one_copy_of_the_pre_key_database() {
    let (path, conn) = pre_v2_database("prev2");
    let copy = path.with_file_name("data.db.pre-v2");
    assert!(!copy.exists());
    migrate_db(&conn).unwrap();
    assert!(copy.exists(), "the database as the previous release left it is kept for a way back");
    {
        let old = Connection::open_with_flags(&copy, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY).unwrap();
        assert_eq!(db_schema_version(&old).unwrap(), 1);
        assert!(stored_key_text_of(&old).is_none());
        let settings = raw_cell(&old, "SELECT value FROM meta WHERE key = 'settings'");
        assert!(settings.starts_with(ENC_PREFIX) && !settings.starts_with(ENC_PREFIX_V2), "the copy holds no v2 value");
    }
    // A second migration run (a start after the file was brought back to version 1) keeps the
    // first copy as it is.
    let first = fs::read(&copy).unwrap();
    conn.execute("UPDATE meta SET value = 'changed' WHERE key = 'settings'", []).unwrap();
    conn.execute_batch("PRAGMA user_version = 1").unwrap();
    migrate_db(&conn).unwrap();
    assert_eq!(fs::read(&copy).unwrap(), first, "an existing copy is never overwritten");
}

#[test]
fn rowkey_a_fresh_database_leaves_no_pre_v2_copy() {
    let (path, _conn) = migrated_db("rowkey", "nocopy");
    assert!(!path.with_file_name("data.db.pre-v2").exists());
}

fn corrupt_live_key(conn: &Connection) {
    conn.execute("UPDATE meta SET value = 'AAAAAAAAAAAAAAAAAAAAAAAA' WHERE key = 'row_key_v1'", []).unwrap();
}

#[test]
fn rowkey_restore_into_a_database_whose_key_cannot_be_read_keeps_rows_readable() {
    let dir = scratch_dir("rowkey", "restore-nolive");
    let (target, staged) = (dir.join("live.db"), dir.join("backup.db"));
    {
        let mut conn = Connection::open(&target).unwrap();
        migrate_db(&conn).unwrap();
        db_write_prompts(&mut conn, &numbered_prompts(2), &mut WrittenRows::new()).unwrap();
        corrupt_live_key(&conn);
    }
    {
        let mut conn = Connection::open(&staged).unwrap();
        migrate_db(&conn).unwrap();
        db_write_prompts(&mut conn, &numbered_prompts(4), &mut WrittenRows::new()).unwrap();
        conn.execute(
            "INSERT INTO prompt_versions(prompt_id, ts, name, text, variants) VALUES('id000', 1, ?1, ?2, ?3)",
            params![enc_row(&conn, "n"), enc_row(&conn, "t"), enc_row(&conn, "")],
        )
        .unwrap();
    }
    restore_selective(&target, &staged, "data").unwrap();
    forget_keys_for_test();
    let conn = Connection::open(&target).unwrap();
    let (rows, _, _, failures, _) = db_load(&conn, &mut WrittenRows::new());
    assert_eq!((rows.len(), failures), (4, 0), "restored rows read after a restart without the backup's key");
    assert_eq!(dec_str(&raw_cell(&conn, "SELECT text FROM prompt_versions")), "t");
}

#[test]
fn rowkey_restoring_settings_into_a_database_whose_key_cannot_be_read_stays_readable() {
    let dir = scratch_dir("rowkey", "restore-settings-nolive");
    let (target, staged) = (dir.join("live.db"), dir.join("backup.db"));
    {
        let conn = Connection::open(&target).unwrap();
        migrate_db(&conn).unwrap();
        db_write_settings(&conn, &Settings::default()).unwrap();
        corrupt_live_key(&conn);
    }
    {
        let conn = Connection::open(&staged).unwrap();
        migrate_db(&conn).unwrap();
        db_write_settings(&conn, &Settings { minimize_to_tray: false, ..Settings::default() }).unwrap();
    }
    restore_selective(&target, &staged, "settings").unwrap();
    forget_keys_for_test();
    let conn = Connection::open(&target).unwrap();
    let (settings, _, unreadable) = read_db_settings(&conn);
    assert!(!unreadable && settings.is_some_and(|s| !s.minimize_to_tray));
}

#[test]
fn rowkey_live_rows_open_with_the_database_own_key_only() {
    let (_, conn) = migrated_db("rowkey", "ownkey");
    // Another database's key is cached in this process, as after reading a backup.
    let (_, other) = migrated_db("rowkey", "ownkey-other");
    let foreign_prompt = enc_row(&other, &serde_json::to_string(&test_prompt("x")).unwrap());
    let foreign_settings = enc_row(&other, &serde_json::to_string(&Settings::default()).unwrap());
    let foreign_text = enc_row(&other, "foreign draft");
    assert!(load_row_key(&other).is_some());
    conn.execute("INSERT INTO prompts(id, ord, data) VALUES('x', 0, ?1)", params![foreign_prompt]).unwrap();
    conn.execute("INSERT INTO meta(key, value) VALUES('settings', ?1)", params![foreign_settings]).unwrap();
    conn.execute("INSERT INTO editor_drafts(id, prompt_id, name, text, variants, updated_at) VALUES('composer', '', '', ?1, '', 1)", params![foreign_text]).unwrap();
    let (rows, _, _, failures, unreadable) = db_load(&conn, &mut WrittenRows::new());
    assert!(rows.is_empty());
    assert_eq!(failures, 1, "a row of another key is a load failure, not a readable row");
    assert!(unreadable, "so is a settings row of another key");
    assert_eq!(composer_draft_read_with(&conn, false), None);
}

#[test]
fn rowkey_history_rewrites_stay_in_the_row_key_form() {
    let mut conn = Connection::open_in_memory().unwrap();
    assert!(db_conn_init_schema(&conn));
    db_add_version(&conn, "p1", 10, "Name", "Old {#{a}#}", &[], 20).unwrap();
    assert_eq!(db_upgrade_version_rows(&mut conn).unwrap(), 1);
    assert!(raw_cell(&conn, "SELECT text FROM prompt_versions").starts_with(ENC_PREFIX_V2));
    assert!(raw_cell(&conn, "SELECT variants FROM prompt_versions").starts_with(ENC_PREFIX_V2));
}

#[test]
fn rowkey_vault_version_rewrites_stay_in_the_row_key_form() {
    let key = *secret_derive_key("pw", b"0123456789abcdef", KDF_V1).expect("derive");
    let other = *secret_derive_key("pw2", b"0123456789abcdef", KDF_V1).expect("derive");
    let mut conn = Connection::open_in_memory().unwrap();
    assert!(db_conn_init_schema(&conn));
    db_add_version(&conn, "sec", 1, "N", "plain secret body", &["a variant".to_string()], 20).unwrap();
    db_seal_versions(&mut conn, "sec", &key).unwrap();
    assert!(raw_cell(&conn, "SELECT text FROM prompt_versions").starts_with(ENC_PREFIX_V2), "sealing a confidential history");
    assert!(raw_cell(&conn, "SELECT variants FROM prompt_versions").starts_with(ENC_PREFIX_V2));
    assert_eq!(reseal_version_rows(&conn, &key, &other).unwrap(), 1);
    assert!(raw_cell(&conn, "SELECT text FROM prompt_versions").starts_with(ENC_PREFIX_V2), "renewing the vault key");
    assert!(raw_cell(&conn, "SELECT variants FROM prompt_versions").starts_with(ENC_PREFIX_V2));
}

#[test]
fn rowkey_a_draft_that_cannot_be_read_for_want_of_the_key_is_kept() {
    let (_, conn) = migrated_db("rowkey", "draftkeep");
    editor_draft_write(&conn, "p1", "name", "text", "vars", 5).unwrap();
    composer_draft_write(&conn, "composer text", 6).unwrap();
    // The key row is damaged (or its DPAPI blob is not this account's): the values are
    // v2, the key is unknown, nothing says the drafts are foreign.
    corrupt_live_key(&conn);
    forget_keys_for_test();
    assert_eq!(composer_draft_read_with(&conn, true), None);
    assert_eq!(editor_draft_read_with(&conn, true).map(|d| d.text), None);
    let kept: i64 = conn.query_row("SELECT COUNT(*) FROM editor_drafts", [], |r| r.get(0)).unwrap();
    assert_eq!(kept, 2, "an unreadable v2 draft is not healed away");
}
