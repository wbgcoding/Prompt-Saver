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
    if let Some(b64) = stored.strip_prefix(ENC_PREFIX_V2) {
        return open_v2(b64);
    }
    dec_str_strict_keys(stored, &[])
}

// dec_str_strict against a given key list for the v2 form, so worker threads need no shared
// state and a live read can name the one key it may use (RowReader).
pub(crate) fn dec_str_strict_keys(stored: &str, keys: &[Arc<RowKey>]) -> Option<String> {
    if let Some(rest) = stored.strip_prefix(PLAINTEXT_ESCAPE) {
        return Some(rest.to_string());
    }
    if let Some(b64) = stored.strip_prefix(ENC_PREFIX_V2) {
        return open_v2_keys(b64, keys);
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
const MIGRATIONS: &[Migration] = &[(1, migrate_schema_v1), (2, migrate_row_key_v2)];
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

// Version 2 introduces the row key. The key (when DPAPI can seal one) and the first value
// written under it (the settings row) land in the same commit as the version bump, so a build
// that knows version 2 never meets a half-migrated file. The release before the row key does
// not check the version and cannot read `enc:v2:` values: going back to it is not supported.
fn migrate_row_key_v2(conn: &Connection) -> rusqlite::Result<()> {
    create_key_in_tx(conn)?;
    seal_settings_in_tx(conn)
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
        // Make this database's key known to the process, so its values read.
        let _ = load_row_key(conn);
        return Ok(());
    }
    // Check again under the writer lock because another opener may have upgraded the file.
    let tx = Transaction::new_unchecked(conn, TransactionBehavior::Immediate)?;
    migrate_db_in_transaction(&tx)?;
    tx.commit()?;
    let _ = load_row_key(conn);
    Ok(())
}

#[cfg(test)]
pub(crate) fn db_conn_init_schema(conn: &Connection) -> bool {
    migrate_db(conn).is_ok()
}

// The refusal db_conn() makes before it opens anything: the demo switch or a data folder move.
pub(crate) fn db_conn_blocked() -> bool {
    DEMO_TRANSITION_LOCKED.load(Ordering::Relaxed) || DATA_MOVE_IN_PROGRESS.load(Ordering::SeqCst)
}

pub(crate) fn db_conn(app: &AppHandle) -> Option<Connection> {
    // The choke point every writer goes through, including those that never call
    // data_dir_write_blocked() (save_editor_draft, save_edit_state, the copy log, version
    // snapshots). Checking here makes the demo-transition lock block all of them. None reads as
    // "DB unavailable", which callers already handle.
    if db_conn_blocked() {
        return None;
    }
    let conn = open_db_in(&data_dir(app), DATA_DIR_READONLY.load(Ordering::Relaxed))?;
    // A newer database opens read-only even without a foreign lock. Every writer here then fails on
    // its own, and the first sighting raises the same read-only state a foreign lock does so the
    // window can say why.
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
    // This database's rows are sealed under its own key: every opener makes it known.
    let _ = load_row_key(&conn);
    Ok(conn)
}

// The database of a folder this process may or may not write. While another machine owns it the
// file is only read: no migration, no journal change and no checkpoint on close.
pub(crate) fn open_db_in(dir: &Path, read_only: bool) -> Option<Connection> {
    if read_only {
        return open_db_readonly(&dir.join("data.db")).ok();
    }
    db_conn_at(dir)
}

// The shared index of WAL mode does not work over a network file system, so a database on a share
// or a mapped network drive uses the rollback journal.
pub(crate) fn journal_mode_for(on_network: bool) -> &'static str {
    if on_network { "delete" } else { "wal" }
}

pub(crate) fn is_network_folder(dir: &Path) -> bool {
    let raw = dir.to_string_lossy().replace('\\', "/");
    let local = raw.strip_prefix("//?/").filter(|rest| !rest.get(..4).is_some_and(|head| head.eq_ignore_ascii_case("unc/")));
    let raw = local.unwrap_or(&raw);
    if raw.starts_with("//") {
        return true;
    }
    let letter = raw.as_bytes().first().is_some_and(u8::is_ascii_alphabetic) && raw.as_bytes().get(1) == Some(&b':');
    letter && !crate::ffmpeg::is_local_absolute_path(&format!("{}/", &raw[..2]))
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
    // The mode persists per file and cannot be changed inside the migration transaction.
    let journal: String = conn.pragma_query_value(None, "journal_mode", |row| row.get(0)).ok()?;
    let on_network = is_network_folder(dir);
    let wanted = journal_mode_for(on_network);
    if on_network && journal == "wal" {
        // Leaving WAL needs the file alone. Another open connection only puts it off to the next
        // opening, so nothing waits for it here.
        conn.busy_timeout(Duration::ZERO).ok()?;
        let _ = conn.pragma_update(None, "journal_mode", wanted);
        conn.busy_timeout(Duration::from_secs(3)).ok()?;
    } else if !on_network && journal != wanted {
        conn.pragma_update(None, "journal_mode", wanted).ok()?;
    }
    writable_connection(conn)
}

// What the prompts/trash tables are known to hold: per table, a row id maps to a signature of
// that row's fields (row_signature). Sealing the same text twice gives different bytes, and
// decrypting the table to compare would cost what this map saves, so a save skips
// re-sealing untouched rows by hash. One map per table, keyed by the id itself: a save looks a
// row up without building a key string for it.
//
// Anything that changes those tables outside write_rows (a restored or swapped data.db, a
// raw DELETE, a move to another folder) must call Store::forget_written_rows. That keeps
// the keys, which record that this process knew the row and may delete it later, and
// voids the hashes.
pub(crate) type RowMap = HashMap<String, u64>;

#[derive(Default, Clone, Debug)]
pub(crate) struct WrittenRows {
    prompts: RowMap,
    trash: RowMap,
    // Set by invalidate_all and cleared by the next full write of that table (adopt_written_rows):
    // while set, the map says nothing about what the table holds, so a write of one row alone
    // cannot stand in for a save of the table.
    prompts_voided: bool,
    trash_voided: bool,
}

impl WrittenRows {
    pub(crate) fn new() -> Self {
        Self::default()
    }

    // `table` is always one of our two hardcoded names.
    pub(crate) fn table(&self, table: &str) -> &RowMap {
        match table {
            "prompts" => &self.prompts,
            "trash" => &self.trash,
            other => unreachable!("no row map for table {other}"),
        }
    }

    fn table_mut(&mut self, table: &str) -> &mut RowMap {
        match table {
            "prompts" => &mut self.prompts,
            "trash" => &mut self.trash,
            other => unreachable!("no row map for table {other}"),
        }
    }

    pub(crate) fn insert(&mut self, table: &str, id: String, hash: u64) {
        self.table_mut(table).insert(id, hash);
    }

    // Void every hash (the ids stay): the next save rewrites every row.
    pub(crate) fn invalidate_all(&mut self) {
        for hash in self.values_mut() {
            *hash = STALE_ROW_HASH;
        }
        self.prompts_voided = true;
        self.trash_voided = true;
    }

    // Whether the map of `table` still describes the whole table: nothing voided it since the
    // last full write (or the load that filled it).
    pub(crate) fn describes(&self, table: &str) -> bool {
        match table {
            "prompts" => !self.prompts_voided,
            "trash" => !self.trash_voided,
            other => unreachable!("no row map for table {other}"),
        }
    }

    pub(crate) fn values_mut(&mut self) -> impl Iterator<Item = &mut u64> {
        self.prompts.values_mut().chain(self.trash.values_mut())
    }
}

// The "<table>\u{1}<id>" key a lookup by one string uses; only the tests address the map that way.
#[cfg(test)]
pub(crate) fn row_key(table: &str, id: &str) -> String {
    // \u{1} cannot occur in a table name, so the two halves can never run together.
    format!("{table}\u{1}{id}")
}

#[cfg(test)]
impl WrittenRows {
    pub(crate) fn get(&self, key: &str) -> Option<&u64> {
        let (table, id) = key.split_once('\u{1}')?;
        self.table(table).get(id)
    }

    pub(crate) fn contains_key(&self, key: &str) -> bool {
        self.get(key).is_some()
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.prompts.is_empty() && self.trash.is_empty()
    }

    pub(crate) fn clear(&mut self) {
        self.prompts.clear();
        self.trash.clear();
    }
}

// What one table write changes in its half of the map once it has committed: entries to set
// (new or changed rows) and ids to drop (rows that left the table). Everything else stays as it
// is, so a one-row save leaves a 100,000-entry map untouched instead of rebuilding it.
#[derive(Default, Debug)]
pub(crate) struct RowsUpdate {
    set: Vec<(String, u64)>,
    drop: Vec<String>,
}

impl RowsUpdate {
    pub(crate) fn of(set: Vec<(String, u64)>, drop: Vec<String>) -> Self {
        RowsUpdate { set, drop }
    }
}

// The hash every invalidated entry carries. row_signature never returns it, so such an
// entry matches no content and the row is rewritten by the next save.
pub(crate) const STALE_ROW_HASH: u64 = 0;

// A 64-bit hash of a row's content, taken from the fields themselves: no json is printed to get it.
// The map entry for a row says "the row with this id in that table holds this content", and
// content is exactly the fields, so two prompts with equal fields hash alike however they were
// stored. The destructuring names every field: adding one to Prompt does not compile until it
// is hashed here too, which is what keeps a new field from being skipped by a save.
pub(crate) fn row_signature(p: &Prompt) -> u64 {
    use std::hash::{Hash, Hasher};
    let Prompt {
        id,
        name,
        text,
        color,
        image,
        show_image,
        copy_image,
        file_path,
        pdf_page,
        icon_path,
        caption,
        caption_size,
        font,
        font_size,
        favorite,
        tags,
        notes,
        hotkey,
        hotkey_paste,
        trashed_at,
        variants,
        rotate_mode,
        rotate_auto,
        media_duration_ms,
        media_width,
        media_height,
        media_size_bytes,
        image_text,
        secret,
    } = p;
    let mut h = std::collections::hash_map::DefaultHasher::new();
    for s in [id, name, text, color, image, file_path, icon_path, caption, font, notes, hotkey, hotkey_paste, rotate_mode, image_text]
    {
        hash_text(&mut h, s);
    }
    for list in [tags, variants] {
        h.write_usize(list.len());
        for s in list {
            hash_text(&mut h, s);
        }
    }
    (*show_image, *copy_image, *favorite, *rotate_auto, *secret).hash(&mut h);
    (*pdf_page, *caption_size, *font_size, *media_width, *media_height).hash(&mut h);
    (*trashed_at, *media_duration_ms, *media_size_bytes).hash(&mut h);
    // 0 is reserved for an invalidated entry (STALE_ROW_HASH).
    h.finish().max(1)
}

// Short text goes through the std hasher; a long one (a picture's data URL runs to hundreds of
// kilobytes) through fast_hash, which reads it several times quicker. Both look at every byte.
fn hash_text(h: &mut std::collections::hash_map::DefaultHasher, s: &str) {
    use std::hash::{Hash, Hasher};
    if s.len() <= 512 {
        s.hash(h);
    } else {
        h.write_usize(s.len());
        h.write_u64(fast_hash(s.as_bytes()));
    }
}

// Four independent multiply chains over 32-byte blocks. A change in any single 8-byte word
// always changes its chain (each step is invertible in the word and in the state), so an edit
// confined to one place cannot go unnoticed; several edits could only cancel by chance, 1 in
// 2^64 like any 64-bit hash. Not made for adversaries: it only tells two versions of one row apart.
fn fast_hash(bytes: &[u8]) -> u64 {
    use std::hash::Hasher;
    const K: u64 = 0x9E37_79B9_7F4A_7C15;
    let mut lanes = [K, K.rotate_left(13), K.rotate_left(29), K.rotate_left(47)];
    let (blocks, rest) = bytes.as_chunks::<32>();
    for block in blocks {
        for (i, lane) in lanes.iter_mut().enumerate() {
            let mut w = [0u8; 8];
            w.copy_from_slice(&block[i * 8..i * 8 + 8]);
            *lane = (lane.rotate_left(23) ^ u64::from_le_bytes(w)).wrapping_mul(K);
        }
    }
    let mut h = std::collections::hash_map::DefaultHasher::new();
    for lane in lanes {
        h.write_u64(lane);
    }
    h.write(rest);
    h.finish()
}

// Two prompts sharing one id can only be a caller bug; writing them would silently
// collapse into one row. The whole write is rejected.
pub(crate) fn duplicate_row_id_error(table: &str) -> rusqlite::Error {
    rusqlite::Error::SqliteFailure(
        rusqlite::ffi::Error::new(rusqlite::ffi::SQLITE_CONSTRAINT_PRIMARYKEY),
        Some(format!("duplicate id in {table}")),
    )
}

// Test hook: how many rows write_rows turned into json on this thread. A row that did not
// change must not be among them, which is what the diff-write tests assert.
#[cfg(test)]
thread_local! {
    pub(crate) static ROWS_SERIALIZED: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

#[cfg(test)]
pub(crate) fn note_row_serialized() {
    ROWS_SERIALIZED.with(|c| c.set(c.get() + 1));
}

#[cfg(not(test))]
pub(crate) fn note_row_serialized() {}

// Bring one table in line with rows, touching as little as possible: deleted rows are
// removed, changed rows re-sealed and rewritten, moved rows only get their ord corrected.
// Runs inside the caller's transaction. `table` is always one of our two hardcoded names,
// so interpolating it is safe.
//
// Returns what the map must change for the rows as they now stand; the caller adopts it only
// after COMMIT succeeds.
pub(crate) fn write_rows(
    tx: &Transaction,
    table: &str,
    rows: &[Prompt],
    written: &WrittenRows,
) -> rusqlite::Result<RowsUpdate> {
    write_rows_delta(tx, table, rows, written).map(|(update, _)| update)
}

// What one table write touched, by id: rows that are new or whose signature differs from the one
// the map held, and rows deleted from the table. The search index syncs from this instead of
// hashing every prompt again.
#[derive(Default, Debug, PartialEq, Eq)]
pub(crate) struct RowDelta {
    pub(crate) changed: Vec<String>,
    pub(crate) removed: Vec<String>,
}

// Below this many rows the per-row checks run on the calling thread: starting threads costs more.
const CHECK_PARALLEL_MIN_ROWS: usize = 512;

// What the map says about one row: its signature now, whether the map lists the id at all, and
// whether the listed signature is the same one.
struct RowCheck {
    sig: u64,
    listed: bool,
    unchanged: bool,
}

// One check per row, in order, on all cores for a large table (a save of one edited row still
// reads every row's fields: that is how an edit is found; the lookups ride along on the same
// threads because each is a cache miss in a large map).
fn row_checks(rows: &[Prompt], known: &RowMap) -> Vec<RowCheck> {
    let check = |p: &Prompt| {
        let sig = row_signature(p);
        let entry = known.get(p.id.as_str());
        RowCheck { sig, listed: entry.is_some(), unchanged: entry == Some(&sig) }
    };
    if rows.len() < CHECK_PARALLEL_MIN_ROWS {
        rows.iter().map(check).collect()
    } else {
        crate::parallel::par_map(rows, check)
    }
}

// Where each id sits in rows; a repeated id is rejected, before anything is written.
fn index_rows<'a>(table: &str, rows: &'a [Prompt]) -> rusqlite::Result<HashMap<&'a str, usize>> {
    let mut at: HashMap<&str, usize> = HashMap::with_capacity(rows.len());
    for (i, p) in rows.iter().enumerate() {
        if at.insert(p.id.as_str(), i).is_some() {
            return Err(duplicate_row_id_error(table));
        }
    }
    Ok(at)
}

// The rows' positions are read from this index instead of the table, which holds every row's
// whole sealed text: reading it takes about a fifth of the time at 100,000 rows. A failure to
// create it (a full disk) only means the plain table is read, unless SQLite rolled the whole
// transaction back with it: the writes that follow would then each commit on their own, so a
// move between the tables could lose its row half way. That case fails the save.
pub(crate) fn ensure_order_index(tx: &Transaction, table: &str) -> rusqlite::Result<()> {
    if let Err(e) = tx.execute_batch(&format!("CREATE INDEX IF NOT EXISTS {table}_ord ON {table}(ord, id)")) {
        if tx.is_autocommit() {
            return Err(e);
        }
    }
    Ok(())
}

// The position every row is written with. A row keeps the position it holds as long as the
// rows that keep theirs run in the order of `rows` (strictly rising): a removed row leaves a gap
// and nothing else moves, and a row that is new at the end takes the next free position. Rows
// that are out of that order (a row dragged elsewhere, one inserted in the middle) are numbered
// again, and only they: the run of such rows takes the free positions between its neighbours, and
// when there are too few, the run grows one neighbour at a time, alternately to either side,
// until there are enough (the place the dragged row came from is free again, so a drag renumbers
// about the rows it passed). Never more than all rows, which is a plain renumbering.
pub(crate) fn row_positions(stored: &[Option<i64>]) -> Vec<i64> {
    let n = stored.len();
    let keeps = rows_that_keep_their_place(stored);
    let mut ord: Vec<i64> = stored.iter().map(|s| s.unwrap_or(0)).collect();
    let mut open: Vec<bool> = keeps.iter().map(|k| !k).collect();
    let mut i = 0;
    while i < n {
        if !open[i] {
            i += 1;
            continue;
        }
        let (mut a, mut b) = (i, i);
        let mut to_left = true;
        loop {
            while b + 1 < n && open[b + 1] {
                b += 1;
            }
            let lo = if a == 0 { -1 } else { ord[a - 1] };
            let hi = if b + 1 >= n { i64::MAX } else { ord[b + 1] };
            if hi.saturating_sub(lo) > (b - a + 1) as i64 {
                for (k, slot) in ord[a..=b].iter_mut().enumerate() {
                    *slot = lo + 1 + k as i64;
                }
                break;
            }
            // The neighbour on the other side when one side is at the end of the list.
            if (to_left && a > 0) || b + 1 >= n {
                a -= 1;
            } else {
                b += 1;
            }
            to_left = !to_left;
        }
        for flag in &mut open[a..=b] {
            *flag = false;
        }
        i = b + 1;
    }
    ord
}

// The rows that keep the position they hold: all of them when the positions already rise
// strictly with the new rows only at the end, else the longest strictly rising run of them
// (patience sorting; tails[k] ends the best run of length k + 1, each row remembers the one
// before it). A row without a position is new and never keeps one.
fn rows_that_keep_their_place(stored: &[Option<i64>]) -> Vec<bool> {
    let held: Vec<(usize, i64)> = stored
        .iter()
        .enumerate()
        .filter_map(|(i, s)| s.map(|ord| (i, ord)))
        .collect();
    let mut keeps = vec![false; stored.len()];
    let new_only_at_end = held.last().is_none_or(|&(i, _)| i + 1 == held.len());
    if new_only_at_end && held.windows(2).all(|w| w[0].1 < w[1].1) {
        for &(i, _) in &held {
            keeps[i] = true;
        }
        return keeps;
    }
    let mut tails: Vec<usize> = Vec::new();
    let mut before: Vec<Option<usize>> = vec![None; held.len()];
    for (k, &(_, ord)) in held.iter().enumerate() {
        let at = tails.partition_point(|&t| held[t].1 < ord);
        before[k] = at.checked_sub(1).map(|p| tails[p]);
        if at == tails.len() {
            tails.push(k);
        } else {
            tails[at] = k;
        }
    }
    let mut cursor = tails.last().copied();
    while let Some(k) = cursor {
        keeps[held[k].0] = true;
        cursor = before[k];
    }
    keeps
}

// write_rows plus the delta of the write.
pub(crate) fn write_rows_delta(
    tx: &Transaction,
    table: &str,
    rows: &[Prompt],
    written: &WrittenRows,
) -> rusqlite::Result<(RowsUpdate, RowDelta)> {
    let mut delta = RowDelta::default();
    let mut update = RowsUpdate::default();
    let known = written.table(table);
    let sealer = RowSealer::for_conn(tx);
    ensure_order_index(tx, table)?;
    let checks = row_checks(rows, known);
    // Ids and positions of the stored rows, nothing decrypted, read as borrowed text in the
    // table's own order. Row presence comes from here, not the map, so a row missing from the
    // table is re-inserted even if the map lists it. The stored sequence is walked against
    // `rows` in step: a stored row that is the next one `rows` expects keeps the position it
    // holds (a gap left by a removed row is no reason to renumber the rest); the others (moved,
    // removed, added by another process) are `stray` and resolved below.
    let mut stored_ord: Vec<Option<i64>> = vec![None; rows.len()];
    let mut stray: Vec<(String, i64)> = Vec::new();
    {
        let mut stmt = tx.prepare(&format!("SELECT id, ord FROM {table} ORDER BY ord, id"))?;
        let mut q = stmt.query([])?;
        let mut next = 0usize;
        while let Some(r) = q.next()? {
            let id = r.get_ref(0)?.as_str().map_err(|e| {
                rusqlite::Error::FromSqlConversionFailure(0, rusqlite::types::Type::Text, Box::new(e))
            })?;
            let ord: i64 = r.get(1)?;
            if rows.get(next).is_some_and(|p| p.id == id) {
                stored_ord[next] = Some(ord);
                next += 1;
            } else {
                stray.push((id.to_owned(), ord));
            }
        }
    }
    // A row missing from rows is deleted only if this process already knew it (listed in the
    // map). With several processes on one folder another process can commit a new row between
    // this process's load and save; deleting on absence alone would destroy that unseen row.
    let mut gone: Vec<String> = Vec::new();
    let mut at: Option<HashMap<&str, usize>> = None;
    if !stray.is_empty() || stored_ord.iter().any(Option::is_none) {
        // Every row in place means the ids are distinct (the table's ids are). Otherwise rows may
        // repeat an id: checked before anything is written.
        let index = index_rows(table, rows)?;
        for (id, ord) in stray {
            match index.get(id.as_str()) {
                // Still one of the rows, in the wrong place: row_positions numbers it again.
                Some(&i) => stored_ord[i] = Some(ord),
                None if known.contains_key(&id) => gone.push(id),
                None => {}
            }
        }
        at = Some(index);
    }
    let targets = row_positions(&stored_ord);
    {
        let mut del = tx.prepare(&format!("DELETE FROM {table} WHERE id = ?1"))?;
        for id in &gone {
            del.execute(params![id])?;
        }
    }
    let mut ins = tx.prepare(&format!("INSERT INTO {table}(id, ord, data) VALUES(?1, ?2, ?3)"))?;
    let mut upd = tx.prepare(&format!("UPDATE {table} SET ord = ?2, data = ?3 WHERE id = ?1"))?;
    let mut moved = tx.prepare(&format!("UPDATE {table} SET ord = ?2 WHERE id = ?1"))?;
    let mut listed = 0usize;
    for (i, (p, check)) in rows.iter().zip(&checks).enumerate() {
        let ord = targets[i];
        listed += usize::from(check.listed);
        match stored_ord[i] {
            Some(cur_ord) if check.unchanged => {
                if cur_ord != ord {
                    moved.execute(params![p.id, ord])?;
                }
            }
            stored => {
                // Only a row that is new or changed is printed and sealed: the unchanged
                // majority costs one signature each, and the rest of a save is this branch.
                delta.changed.push(p.id.clone());
                let json = serde_json::to_string(p).unwrap_or_default();
                note_row_serialized();
                if stored.is_some() {
                    upd.execute(params![p.id, ord, sealer.seal(&json)])?;
                } else {
                    ins.execute(params![p.id, ord, sealer.seal(&json)])?;
                }
            }
        }
        if !check.unchanged {
            update.set.push((p.id.clone(), check.sig));
        }
    }
    // Entries for ids that are no longer in rows leave the map. Those just deleted are known; any
    // other (a row another process removed) is found by one pass over the map, and only when the
    // counts say there is one.
    update.drop = if known.len() - listed > gone.len() {
        let index = match at {
            Some(index) => index,
            None => index_rows(table, rows)?,
        };
        known.keys().filter(|id| !index.contains_key(id.as_str())).cloned().collect()
    } else {
        gone.clone()
    };
    delta.removed = gone;
    Ok((update, delta))
}

// Lists every row currently in `table` as known to this process (stale hash), so
// the next write_rows deletes the ones the new set leaves out. Only for a write
// that replaces the table wholesale: write_rows normally spares rows it never saw.
pub(crate) fn claim_present_rows(conn: &Connection, table: &str, written: &mut WrittenRows) -> rusqlite::Result<()> {
    let mut stmt = conn.prepare(&format!("SELECT id FROM {table}"))?;
    let ids: Vec<String> = stmt.query_map([], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?;
    for id in ids {
        written.table_mut(table).entry(id).or_insert(STALE_ROW_HASH);
    }
    Ok(())
}

// Apply one table's update to the map, after that table's write committed.
pub(crate) fn adopt_written_rows(written: &mut WrittenRows, table: &str, update: RowsUpdate) {
    let map = written.table_mut(table);
    for id in &update.drop {
        map.remove(id);
    }
    map.extend(update.set);
    match table {
        "prompts" => written.prompts_voided = false,
        _ => written.trash_voided = false,
    }
}

// The same for the narrow write of one row change (store_rowchange.rs): the entries move, the
// voided flags stay as they are, since the other rows were not looked at.
pub(crate) fn adopt_row_change(written: &mut WrittenRows, table: &str, update: RowsUpdate) {
    let map = written.table_mut(table);
    for id in &update.drop {
        map.remove(id);
    }
    map.extend(update.set);
}

pub(crate) fn db_write_prompts(conn: &mut Connection, prompts: &[Prompt], written: &mut WrittenRows) -> rusqlite::Result<()> {
    db_write_prompts_delta(conn, prompts, written).map(|_| ())
}

// db_write_prompts that also reports which rows it touched (see RowDelta).
pub(crate) fn db_write_prompts_delta(conn: &mut Connection, prompts: &[Prompt], written: &mut WrittenRows) -> rusqlite::Result<RowDelta> {
    let tx = conn.transaction()?;
    let (update, delta) = write_rows_delta(&tx, "prompts", prompts, written)?;
    tx.commit()?;
    adopt_written_rows(written, "prompts", update);
    Ok(delta)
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
    db_write_prompts_and_trash_delta(conn, prompts, trash, written).map(|_| ())
}

// The same, reporting the prompts half's delta (the trash is not searched).
pub(crate) fn db_write_prompts_and_trash_delta(
    conn: &mut Connection,
    prompts: &[Prompt],
    trash: &[Prompt],
    written: &mut WrittenRows,
) -> rusqlite::Result<RowDelta> {
    let tx = conn.transaction()?;
    let (fresh_prompts, delta) = write_rows_delta(&tx, "prompts", prompts, written)?;
    let fresh_trash = write_rows(&tx, "trash", trash, written)?;
    tx.commit()?;
    adopt_written_rows(written, "prompts", fresh_prompts);
    adopt_written_rows(written, "trash", fresh_trash);
    Ok(delta)
}

// written collects what the table was found to hold (see WrittenRows), recorded straight
// from the rows as read, so the first save only writes what changed.
//
// The second return value is a failure count like db_load's: a row that could not be read,
// decrypted or parsed is present but unaccounted for, and the caller must fold it into the
// write-lock decision so a trash mutation cannot erase it. The third value says a row was
// stored unsealed, so the startup resave covers the trash table too.
pub(crate) fn db_load_trash(conn: &Connection, written: &mut WrittenRows) -> (Vec<Prompt>, usize, bool) {
    let _ = load_row_key(conn);
    let mut trash = Vec::new();
    let mut failures = 0usize;
    let mut plaintext = false;
    let (rows, read_failures) = read_prompt_rows(conn, "trash");
    failures += read_failures;
    for row in rows {
        match row.parsed {
            Some((p, hash)) => {
                // An unsealed row gets the stale hash so the next write seals it; the key stays known so a
                // purge still deletes it. A sealed one is hashed from its fields, whatever text it was
                // stored as, so a row in an older layout is not rewritten for that alone.
                if !row.encrypted {
                    plaintext = true;
                }
                written.insert("trash", p.id.clone(), hash);
                trash.push(p);
            }
            None if row.encrypted => failures += 1,
            None => {}
        }
    }
    (trash, failures, plaintext)
}

pub(crate) fn db_write_settings(conn: &Connection, settings: &Settings) -> rusqlite::Result<()> {
    let json = enc_row(conn, &serde_json::to_string(settings).unwrap_or_default());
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
    let _ = load_row_key(conn);
    let mut prompts = Vec::new();
    let mut plaintext = false; // any legacy unencrypted row → re-save once to encrypt
    let (rows, mut failures) = read_prompt_rows(conn, "prompts");
    for row in rows {
        if !row.encrypted {
            plaintext = true;
        }
        match row.parsed {
            Some((p, hash)) => {
                written.insert("prompts", p.id.clone(), hash);
                prompts.push(p);
            }
            // An encrypted row that won't decrypt/parse is present-but-unreadable;
            // a plaintext row that won't parse is genuinely corrupt (not a key issue).
            None if row.encrypted => failures += 1,
            None => {}
        }
    }
    let (settings, settings_plaintext, settings_unreadable) = read_db_settings(conn);
    (prompts, settings, plaintext || settings_plaintext, failures, settings_unreadable)
}

// One stored prompt row, opened and parsed. A legacy plaintext row carries the stale hash: it
// counts as changed and is sealed on the next save, and its key still lets a later delete reach
// it. A sealed row is hashed from its fields (see db_load_trash).
pub(crate) struct LoadedRow {
    encrypted: bool,
    pub(crate) parsed: Option<(Prompt, u64)>,
}

fn parse_row(data: &str, keys: &[Arc<RowKey>]) -> LoadedRow {
    let encrypted = is_sealed(data);
    let parsed = serde_json::from_str::<Prompt>(&dec_str_strict_keys(data, keys).unwrap_or_default())
        .ok()
        .map(|p| {
            let hash = if encrypted { row_signature(&p) } else { STALE_ROW_HASH };
            (p, hash)
        });
    LoadedRow { encrypted, parsed }
}

// Rows are read in batches and each batch is opened and parsed on several threads: a row holding
// a picture is a few hundred KB of text to decode, and the rows do not depend on each other. The
// batch bound keeps the raw text in memory to a few tens of MB; order is preserved.
const LOAD_BATCH_ROWS: usize = 64;
const LOAD_BATCH_BYTES: usize = 32 * 1024 * 1024;
const LOAD_PARALLEL_MIN_BYTES: usize = 256 * 1024;
const LOAD_MAX_THREADS: usize = 8;

fn parse_batch(batch: &[String], keys: &[Arc<RowKey>], out: &mut Vec<LoadedRow>) {
    let bytes: usize = batch.iter().map(String::len).sum();
    let threads = std::thread::available_parallelism().map_or(1, |n| n.get()).min(LOAD_MAX_THREADS).min(batch.len());
    if threads < 2 || bytes < LOAD_PARALLEL_MIN_BYTES {
        out.extend(batch.iter().map(|d| parse_row(d, keys)));
        return;
    }
    let next = std::sync::atomic::AtomicUsize::new(0);
    let mut parts: Vec<Vec<(usize, LoadedRow)>> = Vec::new();
    std::thread::scope(|scope| {
        let workers: Vec<_> = (0..threads)
            .map(|_| {
                scope.spawn(|| {
                    let mut mine = Vec::new();
                    loop {
                        let i = next.fetch_add(1, Ordering::Relaxed);
                        let Some(data) = batch.get(i) else { break };
                        mine.push((i, parse_row(data, keys)));
                    }
                    mine
                })
            })
            .collect();
        for worker in workers {
            match worker.join() {
                Ok(part) => parts.push(part),
                Err(panic) => std::panic::resume_unwind(panic),
            }
        }
    });
    let mut slots: Vec<Option<LoadedRow>> = (0..batch.len()).map(|_| None).collect();
    for (i, row) in parts.into_iter().flatten() {
        slots[i] = Some(row);
    }
    out.extend(slots.into_iter().flatten());
}

// Every row of `table` (prompts or trash) in order, plus the count of rows the database itself
// could not hand over.
pub(crate) fn read_prompt_rows(conn: &Connection, table: &str) -> (Vec<LoadedRow>, usize) {
    let mut out = Vec::new();
    let mut failures = 0usize;
    let keys = RowReader::for_conn(conn).keys();
    let Ok(mut stmt) = conn.prepare(&format!("SELECT data FROM {table} ORDER BY ord, id")) else { return (out, 1) };
    let Ok(rows) = stmt.query_map([], |r| r.get::<_, String>(0)) else { return (out, 1) };
    let mut batch: Vec<String> = Vec::new();
    let mut batch_bytes = 0usize;
    for row in rows {
        match row {
            Ok(data) => {
                batch_bytes += data.len();
                batch.push(data);
                if batch.len() >= LOAD_BATCH_ROWS || batch_bytes >= LOAD_BATCH_BYTES {
                    parse_batch(&batch, &keys, &mut out);
                    batch.clear();
                    batch_bytes = 0;
                }
            }
            Err(_) => failures += 1,
        }
    }
    parse_batch(&batch, &keys, &mut out);
    (out, failures)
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
    let plaintext = raw.as_deref().is_some_and(|v| !is_sealed(v));
    let reader = RowReader::for_conn(conn);
    let settings = raw.and_then(|s| match serde_json::from_str::<Settings>(&reader.dec(&s)) {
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
// Only test and debug builds read it: a release build always keeps the single instance.
pub(crate) const ALLOW_MULTI_ENV: &str = "PROMPT_SAVER_ALLOW_MULTI";

// Only the value 1 allows it; unset, empty or anything else keeps the single instance.
pub(crate) fn allow_multi_value(value: Option<&std::ffi::OsStr>) -> bool {
    value.is_some_and(|v| v == "1")
}

// Read before the Tauri builder exists, since the single-instance plugin is attached at
// builder time.
pub(crate) fn early_allow_multiple_instances() -> bool {
    cfg!(any(test, debug_assertions)) && allow_multi_value(std::env::var_os(ALLOW_MULTI_ENV).as_deref())
}
