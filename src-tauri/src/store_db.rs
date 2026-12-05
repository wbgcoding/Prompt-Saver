use super::*;
use rusqlite::{OpenFlags, TransactionBehavior, MAIN_DB};

// Decrypt a stored value. Legacy (un-prefixed) values pass through for migration; an
// undecryptable prefixed value (e.g. another Windows account) yields "" so the row is
// skipped rather than fed garbage to the JSON parser.
pub(crate) fn dec_str(stored: &str) -> String {
    dec_str_strict(stored).unwrap_or_default()
}

// dec_str that tells "could not be read" (None) from "reads as empty" (Some("")),
// for the callers that must never act on a value they could not read.
pub(crate) fn dec_str_strict(stored: &str) -> Option<String> {
    if let Some(rest) = stored.strip_prefix(PLAINTEXT_ESCAPE) {
        return Some(rest.to_string());
    }
    #[cfg(windows)]
    if let Some(b64) = stored.strip_prefix(ENC_PREFIX) {
        let ct = base64_decode(b64);
        if !ct.is_empty() {
            if let Some(pt) = store_crypt::unprotect(&ct) {
                if let Ok(s) = String::from_utf8(pt) {
                    return Some(s);
                }
            }
        }
        return None;
    }
    Some(stored.to_string())
}

type Migration = (i32, fn(&Connection) -> rusqlite::Result<()>);
const MIGRATIONS: &[Migration] = &[(1, migrate_schema_v1)];
pub(crate) const LATEST_DB_VERSION: i32 = MIGRATIONS[MIGRATIONS.len() - 1].0;
pub(crate) const NEWER_DB_ERROR: &str = "newer-database";
// The command line's wording; the window shows the translated errNewerDatabase instead.
pub(crate) fn newer_db_message() -> String {
    format!(
        "This data was saved by a newer {}. Update the app to edit it; until then it opens read-only.",
        crate::brand::DISPLAY_NAME
    )
}

fn migrate_schema_v1(conn: &Connection) -> rusqlite::Result<()> {
    conn.execute_batch(
            "CREATE TABLE IF NOT EXISTS prompts(id TEXT PRIMARY KEY, ord INTEGER NOT NULL, data TEXT NOT NULL);
             CREATE TABLE IF NOT EXISTS trash(id TEXT PRIMARY KEY, ord INTEGER NOT NULL, data TEXT NOT NULL);
             CREATE TABLE IF NOT EXISTS meta(key TEXT PRIMARY KEY, value TEXT NOT NULL);
             CREATE TABLE IF NOT EXISTS copy_log(ts INTEGER NOT NULL, id TEXT NOT NULL);
             CREATE INDEX IF NOT EXISTS idx_copy_log_ts ON copy_log(ts);
             CREATE INDEX IF NOT EXISTS idx_copy_log_id ON copy_log(id);
             CREATE TABLE IF NOT EXISTS usage_daily(day INTEGER NOT NULL, id TEXT NOT NULL, n INTEGER NOT NULL, PRIMARY KEY(day, id));
             CREATE TABLE IF NOT EXISTS prompt_versions(id INTEGER PRIMARY KEY AUTOINCREMENT, prompt_id TEXT NOT NULL, ts INTEGER NOT NULL, name TEXT NOT NULL, text TEXT NOT NULL, variants TEXT NOT NULL DEFAULT '');
             CREATE INDEX IF NOT EXISTS idx_pv_prompt ON prompt_versions(prompt_id);
             CREATE TABLE IF NOT EXISTS clip_inbox(id INTEGER PRIMARY KEY AUTOINCREMENT, ts INTEGER NOT NULL, text TEXT NOT NULL);
             CREATE TABLE IF NOT EXISTS edit_state(id TEXT PRIMARY KEY, kind TEXT NOT NULL, target TEXT NOT NULL, size INTEGER NOT NULL, mtime INTEGER NOT NULL, ops TEXT NOT NULL, updated_at INTEGER NOT NULL, vetted TEXT);
             CREATE TABLE IF NOT EXISTS editor_drafts(id TEXT PRIMARY KEY, prompt_id TEXT NOT NULL, name TEXT NOT NULL, text TEXT NOT NULL, variants TEXT NOT NULL DEFAULT '', updated_at INTEGER NOT NULL);",
    )?;
    // prompt_versions predates the variants column. A new install gets it from CREATE TABLE;
    // an existing data.db needs the ALTER. Checked via PRAGMA table_info so a real failure
    // (locked, full, corrupt disk) is not swallowed as "already migrated".
    let has_variants_column = conn
        .prepare("SELECT 1 FROM pragma_table_info('prompt_versions') WHERE name = 'variants'")
        .and_then(|mut s| s.exists([]))?;
    if !has_variants_column {
        conn.execute("ALTER TABLE prompt_versions ADD COLUMN variants TEXT NOT NULL DEFAULT ''", [])?;
    }
    // edit_state predates the vetted column (the files trusted when a state was saved). A row
    // without it keeps the old restore rule.
    let has_vetted_column = conn
        .prepare("SELECT 1 FROM pragma_table_info('edit_state') WHERE name = 'vetted'")
        .and_then(|mut s| s.exists([]))?;
    if !has_vetted_column {
        conn.execute("ALTER TABLE edit_state ADD COLUMN vetted TEXT", [])?;
    }
    Ok(())
}

pub(crate) fn db_schema_version(conn: &Connection) -> rusqlite::Result<i32> {
    conn.pragma_query_value(None, "user_version", |row| row.get(0))
}

pub(crate) fn db_schema_is_newer(path: &Path) -> bool {
    Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY)
        .and_then(|conn| db_schema_version(&conn))
        .is_ok_and(|version| version > LATEST_DB_VERSION)
}

pub(crate) fn check_db_schema_version(version: i32) -> rusqlite::Result<()> {
    if version > LATEST_DB_VERSION {
        return Err(rusqlite::Error::SqliteFailure(
            rusqlite::ffi::Error::new(rusqlite::ffi::SQLITE_READONLY),
            Some(NEWER_DB_ERROR.to_string()),
        ));
    }
    Ok(())
}

pub(crate) fn migrate_db_in_transaction(tx: &Transaction<'_>) -> rusqlite::Result<()> {
    let version = db_schema_version(tx)?;
    check_db_schema_version(version)?;
    for &(_, migrate) in MIGRATIONS.iter().filter(|step| step.0 > version) {
        migrate(tx)?;
    }
    if version < LATEST_DB_VERSION {
        tx.pragma_update(None, "user_version", LATEST_DB_VERSION)?;
    }
    Ok(())
}

pub(crate) fn migrate_db(conn: &Connection) -> rusqlite::Result<()> {
    let version = db_schema_version(conn)?;
    check_db_schema_version(version)?;
    if version == LATEST_DB_VERSION {
        return Ok(());
    }
    // Check again under the writer lock because another opener may have upgraded the file.
    let tx = Transaction::new_unchecked(conn, TransactionBehavior::Immediate)?;
    migrate_db_in_transaction(&tx)?;
    tx.commit()
}

#[cfg(test)]
pub(crate) fn db_conn_init_schema(conn: &Connection) -> bool {
    migrate_db(conn).is_ok()
}

pub(crate) fn db_conn(app: &AppHandle) -> Option<Connection> {
    // The choke point every writer goes through, including those that never call
    // data_dir_write_blocked() (save_editor_draft, save_edit_state, the copy log, version
    // snapshots). Checking here makes the demo-transition lock block all of them. None reads as
    // "DB unavailable", which callers already handle.
    if DEMO_TRANSITION_LOCKED.load(Ordering::Relaxed) || DATA_MOVE_IN_PROGRESS.load(Ordering::SeqCst) {
        return None;
    }
    let conn = db_conn_at(&data_dir(app))?;
    // db_conn_at hands out a read-only connection only for a database newer than this app. Every
    // writer here then fails on its own, and the first sighting raises the same read-only state a
    // foreign lock does so the window can say why.
    if !newer_database() && connection_is_newer(&conn) {
        mark_newer_database();
        let _ = app.emit("data-dir-lock-changed", ());
    }
    Some(conn)
}

// db_conn() for a caller that is about to WRITE. While another machine owns the data folder this
// instance is read-only, and a copy-log row, a draft or an edit state written through the plain
// connection would land in the owner's data.db. None reads as "DB unavailable", which every
// writer already handles; a caller that wants no error for this case checks
// data_dir_write_blocked_quiet() itself first.
pub(crate) fn db_conn_write(app: &AppHandle) -> Option<Connection> {
    if data_dir_write_blocked_quiet() {
        return None;
    }
    db_conn(app).filter(|conn| !db_connection_is_readonly(conn))
}

// True when the file's schema version is above what this app knows. Only that makes the data
// "from a newer version"; any other read-only connection is a file problem.
pub(crate) fn connection_is_newer(conn: &Connection) -> bool {
    db_schema_version(conn).is_ok_and(|version| version > LATEST_DB_VERSION)
}

// The connection when a write can go through it, otherwise None ("database unavailable"). A
// write-protected file opens read-only by itself and must not pass for a usable database.
pub(crate) fn writable_connection(conn: Connection) -> Option<Connection> {
    (!db_connection_is_readonly(&conn)).then_some(conn)
}

pub(crate) fn db_connection_is_readonly(conn: &Connection) -> bool {
    conn.is_readonly(MAIN_DB).unwrap_or(true)
}

pub(crate) fn open_db_readonly(path: &Path) -> rusqlite::Result<Connection> {
    let conn = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    conn.busy_timeout(Duration::from_secs(3))?;
    Ok(conn)
}

pub(crate) fn db_conn_at(dir: &Path) -> Option<Connection> {
    let path = dir.join("data.db");
    // A writable connection can checkpoint a newer database when it closes, even without DML.
    if let Ok(conn) = open_db_readonly(&path) {
        if connection_is_newer(&conn) {
            return Some(conn);
        }
    }
    let conn = Connection::open(&path).ok()?;
    conn.busy_timeout(Duration::from_secs(3)).ok()?;
    migrate_db(&conn).ok()?;
    // WAL mode persists per file and cannot be enabled inside the migration transaction.
    let journal: String = conn.pragma_query_value(None, "journal_mode", |row| row.get(0)).ok()?;
    if journal != "wal" {
        conn.pragma_update(None, "journal_mode", "WAL").ok()?;
    }
    writable_connection(conn)
}

// What the prompts/trash tables are known to hold: "<table>\u{1}<id>" maps to a hash of
// that row's plaintext JSON. Sealing the same text twice gives different bytes, and
// decrypting the table to compare would cost what this map saves, so a save skips
// re-sealing untouched rows by hash.
//
// Anything that changes those tables outside write_rows (a restored or swapped data.db, a
// raw DELETE, a move to another folder) must call Store::forget_written_rows. That keeps
// the keys, which record that this process knew the row and may delete it later, and
// voids the hashes.
pub(crate) type WrittenRows = HashMap<String, u64>;

// The hash every invalidated entry carries. row_hash never returns it, so such an
// entry matches no content and the row is rewritten by the next save.
pub(crate) const STALE_ROW_HASH: u64 = 0;

pub(crate) fn row_key(table: &str, id: &str) -> String {
    // \u{1} cannot occur in a table name, so the two halves can never run together.
    format!("{table}\u{1}{id}")
}

pub(crate) fn row_hash(json: &str) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    json.hash(&mut h);
    // 0 is reserved for an invalidated entry (STALE_ROW_HASH).
    h.finish().max(1)
}

// Two prompts sharing one id can only be a caller bug; writing them would silently
// collapse into one row. The whole write is rejected.
pub(crate) fn duplicate_row_id_error(table: &str) -> rusqlite::Error {
    rusqlite::Error::SqliteFailure(
        rusqlite::ffi::Error::new(rusqlite::ffi::SQLITE_CONSTRAINT_PRIMARYKEY),
        Some(format!("duplicate id in {table}")),
    )
}

// Bring one table in line with rows, touching as little as possible: deleted rows are
// removed, changed rows re-sealed and rewritten, moved rows only get their ord corrected.
// Runs inside the caller's transaction. `table` is always one of our two hardcoded names,
// so interpolating it is safe.
//
// Returns the map entries for the rows as they now stand; the caller adopts them only
// after COMMIT succeeds.
pub(crate) fn write_rows(
    tx: &Transaction,
    table: &str,
    rows: &[Prompt],
    written: &WrittenRows,
) -> rusqlite::Result<WrittenRows> {
    let mut keep: std::collections::HashSet<&str> = std::collections::HashSet::with_capacity(rows.len());
    for p in rows {
        if !keep.insert(p.id.as_str()) {
            return Err(duplicate_row_id_error(table));
        }
    }
    // Ids and positions only, nothing decrypted. Row presence comes from here, not the map, so
    // a row missing from the table is re-inserted even if the map lists it.
    let mut present: HashMap<String, i64> = HashMap::new();
    {
        let mut stmt = tx.prepare(&format!("SELECT id, ord FROM {table}"))?;
        let mut q = stmt.query([])?;
        while let Some(r) = q.next()? {
            present.insert(r.get(0)?, r.get(1)?);
        }
    }
    {
        // A row missing from keep is deleted only if this process already knew it (present in
        // written). With several processes on one folder another process can commit a new row between this
        // process's load and save; deleting on absence alone would destroy that unseen row.
        let mut del = tx.prepare(&format!("DELETE FROM {table} WHERE id = ?1"))?;
        for id in present.keys() {
            if !keep.contains(id.as_str()) && written.contains_key(&row_key(table, id)) {
                del.execute(params![id])?;
            }
        }
    }
    let mut fresh = WrittenRows::with_capacity(rows.len());
    let mut ins = tx.prepare(&format!("INSERT INTO {table}(id, ord, data) VALUES(?1, ?2, ?3)"))?;
    let mut upd = tx.prepare(&format!("UPDATE {table} SET ord = ?2, data = ?3 WHERE id = ?1"))?;
    let mut moved = tx.prepare(&format!("UPDATE {table} SET ord = ?2 WHERE id = ?1"))?;
    for (i, p) in rows.iter().enumerate() {
        let json = serde_json::to_string(p).unwrap_or_default();
        let hash = row_hash(&json);
        let key = row_key(table, &p.id);
        let ord = i as i64;
        match present.get(&p.id) {
            Some(&cur_ord) if written.get(&key) == Some(&hash) => {
                if cur_ord != ord {
                    moved.execute(params![p.id, ord])?;
                }
            }
            Some(_) => {
                upd.execute(params![p.id, ord, enc_str(&json)])?;
            }
            None => {
                ins.execute(params![p.id, ord, enc_str(&json)])?;
            }
        }
        fresh.insert(key, hash);
    }
    Ok(fresh)
}

// Lists every row currently in `table` as known to this process (stale hash), so
// the next write_rows deletes the ones the new set leaves out. Only for a write
// that replaces the table wholesale: write_rows normally spares rows it never saw.
pub(crate) fn claim_present_rows(conn: &Connection, table: &str, written: &mut WrittenRows) -> rusqlite::Result<()> {
    let mut stmt = conn.prepare(&format!("SELECT id FROM {table}"))?;
    let ids: Vec<String> = stmt.query_map([], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?;
    for id in ids {
        written.entry(row_key(table, &id)).or_insert(STALE_ROW_HASH);
    }
    Ok(())
}

// Swap in one table's half of the map, after that table's write committed.
pub(crate) fn adopt_written_rows(written: &mut WrittenRows, table: &str, fresh: WrittenRows) {
    let prefix = row_key(table, "");
    written.retain(|k, _| !k.starts_with(&prefix));
    written.extend(fresh);
}

pub(crate) fn db_write_prompts(conn: &mut Connection, prompts: &[Prompt], written: &mut WrittenRows) -> rusqlite::Result<()> {
    let tx = conn.transaction()?;
    let fresh = write_rows(&tx, "prompts", prompts, written)?;
    tx.commit()?;
    adopt_written_rows(written, "prompts", fresh);
    Ok(())
}

// Same schema and shape as the prompt half, in its own table. A trashed prompt is simply
// absent from prompts, so every existing read of store.prompts stays correct without a
// deleted_at filter at every call site.
pub(crate) fn db_write_trash(conn: &mut Connection, trash: &[Prompt], written: &mut WrittenRows) -> rusqlite::Result<()> {
    let tx = conn.transaction()?;
    let fresh = write_rows(&tx, "trash", trash, written)?;
    tx.commit()?;
    adopt_written_rows(written, "trash", fresh);
    Ok(())
}

// delete_prompt/restore_prompt move a row between the two tables. One transaction for both
// halves means the move lands whole or not at all, instead of stranding the prompt in
// neither table.
pub(crate) fn db_write_prompts_and_trash(
    conn: &mut Connection,
    prompts: &[Prompt],
    trash: &[Prompt],
    written: &mut WrittenRows,
) -> rusqlite::Result<()> {
    let tx = conn.transaction()?;
    let fresh_prompts = write_rows(&tx, "prompts", prompts, written)?;
    let fresh_trash = write_rows(&tx, "trash", trash, written)?;
    tx.commit()?;
    adopt_written_rows(written, "prompts", fresh_prompts);
    adopt_written_rows(written, "trash", fresh_trash);
    Ok(())
}

// written collects what the table was found to hold (see WrittenRows), recorded straight
// from the rows as read, so the first save only writes what changed.
//
// The second return value is a failure count like db_load's: a row that could not be read,
// decrypted or parsed is present but unaccounted for, and the caller must fold it into the
// write-lock decision so a trash mutation cannot erase it. The third value says a row was
// stored unsealed, so the startup resave covers the trash table too.
pub(crate) fn db_load_trash(conn: &Connection, written: &mut WrittenRows) -> (Vec<Prompt>, usize, bool) {
    let mut trash = Vec::new();
    let mut failures = 0usize;
    let mut plaintext = false;
    match conn.prepare("SELECT data FROM trash ORDER BY ord") {
        Ok(mut stmt) => match stmt.query_map([], |r| r.get::<_, String>(0)) {
            Ok(rows) => {
                for row in rows {
                    match row {
                        Ok(data) => {
                            let encrypted = data.starts_with(ENC_PREFIX);
                            let plain = dec_str(&data);
                            match serde_json::from_str::<Prompt>(&plain) {
                                Ok(p) => {
                                    // An unsealed row gets the stale hash so the next write seals it; the key stays known so a
                                    // purge still deletes it. A sealed one is hashed as stored, which skips a parse-and-print
                                    // round trip per row: a row whose stored text differs from what a save would print (an
                                    // older layout) merely hashes differently and is rewritten once, never skipped wrongly.
                                    let hash = if encrypted {
                                        row_hash(&plain)
                                    } else {
                                        plaintext = true;
                                        STALE_ROW_HASH
                                    };
                                    written.insert(row_key("trash", &p.id), hash);
                                    trash.push(p);
                                }
                                Err(_) if encrypted => failures += 1,
                                Err(_) => {}
                            }
                        }
                        Err(_) => failures += 1,
                    }
                }
            }
            Err(_) => failures += 1,
        },
        Err(_) => failures += 1,
    }
    (trash, failures, plaintext)
}

pub(crate) fn db_write_settings(conn: &Connection, settings: &Settings) -> rusqlite::Result<()> {
    let json = enc_str(&serde_json::to_string(settings).unwrap_or_default());
    conn.execute(
        "INSERT INTO meta(key, value) VALUES('settings', ?1)
         ON CONFLICT(key) DO UPDATE SET value = ?1",
        params![json],
    )?;
    Ok(())
}

// Returns (prompts, settings, any_plaintext, load_failures). load_failures counts rows that
// are present but unaccounted for: an encrypted row that would not decrypt or parse, an
// unreadable row, or the SELECT itself failing. The true prompt count is then unknown, so
// the caller must avoid any destructive rewrite of the table.
pub(crate) fn db_load(conn: &Connection, written: &mut WrittenRows) -> (Vec<Prompt>, Option<Settings>, bool, usize, bool) {
    let mut prompts = Vec::new();
    let mut plaintext = false; // any legacy unencrypted row → re-save once to encrypt
    let mut failures = 0usize;
    match conn.prepare("SELECT data FROM prompts ORDER BY ord") {
        Ok(mut stmt) => match stmt.query_map([], |r| r.get::<_, String>(0)) {
            Ok(rows) => {
                for row in rows {
                    match row {
                        Ok(data) => {
                            let encrypted = data.starts_with(ENC_PREFIX);
                            if !encrypted {
                                plaintext = true;
                            }
                            let plain = dec_str(&data);
                            match serde_json::from_str::<Prompt>(&plain) {
                                Ok(p) => {
                                    // A legacy plaintext row carries the stale hash: it counts as changed and is sealed on
                                    // the next save, and its key still lets a later delete reach it. A sealed row is hashed
                                    // as stored (see db_load_trash).
                                    let hash = if encrypted {
                                        row_hash(&plain)
                                    } else {
                                        STALE_ROW_HASH
                                    };
                                    written.insert(row_key("prompts", &p.id), hash);
                                    prompts.push(p);
                                }
                                // An encrypted row that won't decrypt/parse is present-but-unreadable;
                                // a plaintext row that won't parse is genuinely corrupt (not a key issue).
                                Err(_) if encrypted => failures += 1,
                                Err(_) => {}
                            }
                        }
                        Err(_) => failures += 1,
                    }
                }
            }
            Err(_) => failures += 1,
        },
        Err(_) => failures += 1,
    }
    let (settings, settings_plaintext, settings_unreadable) = read_db_settings(conn);
    (prompts, settings, plaintext || settings_plaintext, failures, settings_unreadable)
}

pub(crate) fn read_db_settings(conn: &Connection) -> (Option<Settings>, bool, bool) {
    // A genuinely absent row (fresh install) is not a failure; only a row that is there but
    // unreadable counts (see settings_locked).
    let mut settings_unreadable = false;
    let raw = match conn.query_row("SELECT value FROM meta WHERE key='settings'", [], |r| {
        r.get::<_, String>(0)
    }) {
        Ok(v) => Some(v),
        Err(rusqlite::Error::QueryReturnedNoRows) => None,
        Err(_) => {
            settings_unreadable = true;
            None
        }
    };
    let plaintext = raw.as_deref().is_some_and(|v| !v.starts_with(ENC_PREFIX));
    let settings = raw.and_then(|s| match serde_json::from_str::<Settings>(&dec_str(&s)) {
        Ok(s) => Some(s),
        Err(_) => {
            settings_unreadable = true;
            None
        }
    });
    (settings, plaintext, settings_unreadable)
}

// Name of the variable that lets several processes run side by side (set to 1). It is read
// once at launch, before the single-instance guard is attached; there is no setting for it.
pub(crate) const ALLOW_MULTI_ENV: &str = "PROMPT_SAVER_ALLOW_MULTI";

// Only the value 1 allows it; unset, empty or anything else keeps the single instance.
pub(crate) fn allow_multi_value(value: Option<&std::ffi::OsStr>) -> bool {
    value.is_some_and(|v| v == "1")
}

// Read before the Tauri builder exists, since the single-instance plugin is attached at
// builder time.
pub(crate) fn early_allow_multiple_instances() -> bool {
    allow_multi_value(std::env::var_os(ALLOW_MULTI_ENV).as_deref())
}
