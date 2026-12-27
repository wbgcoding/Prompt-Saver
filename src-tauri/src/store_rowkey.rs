use super::*;
use ring::aead::{Aad, LessSafeKey, Nonce, UnboundKey, AES_256_GCM};
use rusqlite::TransactionBehavior;
use zeroize::Zeroize;

// Row sealing for data.db. One random 32-byte key is sealed once with DPAPI and kept in the
// `meta` table (`row_key_v1`); every stored value is then AES-256-GCM sealed under that key,
// which costs microseconds where a DPAPI call per row cost a round trip to the security
// service. The protection level is unchanged: the key itself opens only for the Windows
// account that created it.
//
// Stored form: `enc:v2:` + base64(nonce(12) | ciphertext | tag(16)), nonce random per write.
// Files outside data.db (legacy JSON, name caches, key sidecars, vault exports) keep the
// DPAPI-per-value `enc:v1:` form of enc_str.

pub(crate) const ENC_PREFIX_V2: &str = "enc:v2:";
pub(crate) const ROW_KEY_META: &str = "row_key_v1";
const NONCE_LEN: usize = 12;
const TAG_LEN: usize = 16;

// The data key and its ready AES-256-GCM key, built once per key instead of once per value. The
// raw bytes are wiped when dropped (ring owns the expanded schedule and frees it on its own);
// deliberately no Debug, Clone or Display, so it cannot reach a log line by accident.
pub(crate) struct RowKey(pub(crate) [u8; 32], LessSafeKey);

impl RowKey {
    pub(crate) fn new(bytes: [u8; 32]) -> Option<RowKey> {
        let aead = LessSafeKey::new(UnboundKey::new(&AES_256_GCM, &bytes).ok()?);
        Some(RowKey(bytes, aead))
    }
}

impl Drop for RowKey {
    fn drop(&mut self) {
        self.0.zeroize();
    }
}

// Every key this process has met, with the DPAPI-sealed form it was read from. The live
// database's key is among them, and so is the key of a backup that is being read or restored.
// A stored value is opened against each in turn: the AEAD tag tells the right key from a wrong
// one, so a value is never read under a key it was not sealed with. Keyed by the sealed text,
// a database file swapped in underneath (restore, takeover) simply presents another entry.
const MAX_KNOWN_KEYS: usize = 32;
type KeyList = Vec<(String, Arc<RowKey>)>;
#[cfg(not(test))]
static KNOWN_KEYS: Mutex<KeyList> = Mutex::new(Vec::new());
// Tests run on parallel threads against their own databases: each thread keeps its own list, so
// one test forgetting its keys cannot unseat another.
#[cfg(test)]
thread_local! {
    static KNOWN_KEYS: std::cell::RefCell<KeyList> = const { std::cell::RefCell::new(Vec::new()) };
}

#[cfg(not(test))]
fn with_keys<R>(f: impl FnOnce(&mut KeyList) -> R) -> R {
    f(&mut KNOWN_KEYS.lock().unwrap_or_else(|e| e.into_inner()))
}

#[cfg(test)]
fn with_keys<R>(f: impl FnOnce(&mut KeyList) -> R) -> R {
    KNOWN_KEYS.with(|keys| f(&mut keys.borrow_mut()))
}

// Test hook: this thread forgets every key it met, as a fresh process would.
#[cfg(test)]
pub(crate) fn forget_keys_for_test() {
    with_keys(|keys| keys.clear());
}

// The key behind a DPAPI-sealed key text: from the cache, else unsealed once. None when it
// cannot be read (another Windows account, a copied database, a damaged value).
pub(crate) fn key_from_sealed(sealed_b64: &str) -> Option<Arc<RowKey>> {
    if let Some(key) = with_keys(|keys| keys.iter().find(|(blob, _)| blob == sealed_b64).map(|(_, key)| key.clone())) {
        return Some(key);
    }
    let sealed = b64_decode_strict(sealed_b64)?;
    let mut raw = store_crypt::unprotect(&sealed)?;
    let key = <[u8; 32]>::try_from(raw.as_slice()).ok().and_then(RowKey::new).map(Arc::new);
    raw.zeroize();
    let key = key?;
    let key = with_keys(|keys| {
        if let Some((_, existing)) = keys.iter().find(|(blob, _)| blob == sealed_b64) {
            return existing.clone();
        }
        if keys.len() >= MAX_KNOWN_KEYS {
            keys.remove(0);
        }
        keys.push((sealed_b64.to_string(), key.clone()));
        key
    });
    Some(key)
}

fn stored_key_text(conn: &Connection, schema: &str) -> Option<String> {
    let schema = if schema == "backup" { "backup" } else { "main" };
    conn.query_row(&format!("SELECT value FROM {schema}.meta WHERE key = ?1"), params![ROW_KEY_META], |r| r.get(0)).ok()
}

// The row key stored in `schema` of this connection ("main" or an attached "backup"), made
// known to this process. Never creates one.
pub(crate) fn load_row_key_schema(conn: &Connection, schema: &str) -> Option<Arc<RowKey>> {
    key_from_sealed(&stored_key_text(conn, schema)?)
}

pub(crate) fn load_row_key(conn: &Connection) -> Option<Arc<RowKey>> {
    load_row_key_schema(conn, "main")
}

pub(crate) fn new_sealed_key_text() -> Option<String> {
    use ring::rand::SecureRandom;
    let mut raw = [0u8; 32];
    ring::rand::SystemRandom::new().fill(&mut raw).ok()?;
    let sealed = store_crypt::protect(&raw);
    raw.zeroize();
    Some(base64_encode(&sealed?))
}

// Stores a fresh key unless the database already holds one. The caller owns a write
// transaction: INSERT OR IGNORE keeps the first key when another opener (the command line is a
// second process on the same file) got there first, and the caller re-reads what is stored.
// DPAPI being unavailable stores nothing; the store then keeps writing the per-value form.
pub(crate) fn create_key_in_tx(conn: &Connection) -> rusqlite::Result<()> {
    if stored_key_text(conn, "main").is_some() {
        return Ok(());
    }
    #[cfg(test)]
    if FORCE_PLAINTEXT_FALLBACK.with(|f| f.get()) {
        return Ok(());
    }
    if let Some(text) = new_sealed_key_text() {
        conn.execute("INSERT OR IGNORE INTO meta(key, value) VALUES(?1, ?2)", params![ROW_KEY_META, text])?;
    }
    Ok(())
}

// The row key of a database that is open for writing, created when the file has none yet (a
// file whose key row was lost, a fresh file). A stored key that cannot be read is NEVER
// replaced: its rows are sealed under it, and a new key would only bury them.
pub(crate) fn ensure_row_key(conn: &Connection) -> Option<Arc<RowKey>> {
    if let Some(key) = load_row_key(conn) {
        return Some(key);
    }
    if stored_key_text(conn, "main").is_some() || db_connection_is_readonly(conn) {
        return None;
    }
    let created = Transaction::new_unchecked(conn, TransactionBehavior::Immediate).and_then(|tx| {
        create_key_in_tx(&tx)?;
        tx.commit()
    });
    if created.is_err() {
        return None;
    }
    load_row_key(conn)
}

// What a writer seals a data.db value with: the database's row key, or the per-value DPAPI
// form while the database has none. Taken once per batch, so a save of thousands of rows asks
// the database for its key once.
pub(crate) struct RowSealer(Option<Arc<RowKey>>);

impl RowSealer {
    pub(crate) fn for_conn(conn: &Connection) -> RowSealer {
        #[cfg(test)]
        if FORCE_PLAINTEXT_FALLBACK.with(|f| f.get()) {
            return RowSealer(None);
        }
        RowSealer(load_row_key(conn))
    }

    pub(crate) fn with_key(key: Arc<RowKey>) -> RowSealer {
        RowSealer(Some(key))
    }

    pub(crate) fn seal(&self, plain: &str) -> String {
        match &self.0 {
            Some(key) => seal_v2(key, plain).unwrap_or_else(|| enc_str(plain)),
            None => enc_str(plain),
        }
    }
}

// Seals one data.db value. enc_str stays the writer for everything outside data.db.
pub(crate) fn enc_row(conn: &Connection, plain: &str) -> String {
    RowSealer::for_conn(conn).seal(plain)
}

// What a reader opens a data.db value with: the key of the database it was made for and no other.
// A value sealed under another database's key (a backup being read, a file swapped in) is
// unreadable here, never quietly readable because the process happened to meet that key. Taken
// once per batch, like the sealer.
pub(crate) struct RowReader(Option<Arc<RowKey>>);

impl RowReader {
    pub(crate) fn for_conn(conn: &Connection) -> RowReader {
        RowReader(load_row_key(conn))
    }

    // False while the database has no key this process can read: its `enc:v2:` values are then
    // unknown, not foreign.
    pub(crate) fn has_key(&self) -> bool {
        self.0.is_some()
    }

    pub(crate) fn keys(&self) -> Vec<Arc<RowKey>> {
        self.0.iter().cloned().collect()
    }

    pub(crate) fn dec_strict(&self, stored: &str) -> Option<String> {
        dec_str_strict_keys(stored, self.0.as_slice())
    }

    pub(crate) fn dec(&self, stored: &str) -> String {
        self.dec_strict(stored).unwrap_or_default()
    }
}

// One value read with the key of `conn`'s own database, for a caller with a single value; a loop
// takes a RowReader once instead.
pub(crate) fn dec_row(conn: &Connection, stored: &str) -> String {
    RowReader::for_conn(conn).dec(stored)
}

fn seal_v2(key: &RowKey, plain: &str) -> Option<String> {
    use ring::rand::SecureRandom;
    let mut nonce = [0u8; NONCE_LEN];
    ring::rand::SystemRandom::new().fill(&mut nonce).ok()?;
    let mut buf = Vec::with_capacity(NONCE_LEN + plain.len() + TAG_LEN);
    buf.extend_from_slice(&nonce);
    buf.extend_from_slice(plain.as_bytes());
    let mut body = buf.split_off(NONCE_LEN);
    key.1.seal_in_place_append_tag(Nonce::assume_unique_for_key(nonce), Aad::empty(), &mut body).ok()?;
    buf.extend_from_slice(&body);
    Some(format!("{ENC_PREFIX_V2}{}", b64_encode(&buf)))
}

// Every key this process has met, newest first.
pub(crate) fn known_keys() -> Vec<Arc<RowKey>> {
    with_keys(|keys| keys.iter().rev().map(|(_, key)| key.clone()).collect())
}

// The text of a v2 value (the part after the prefix), opened under the first known key whose
// tag verifies. None for a missing key, a flipped byte or a truncated value.
pub(crate) fn open_v2(b64: &str) -> Option<String> {
    open_v2_keys(b64, &known_keys())
}

// The same against a given key list, which a worker thread can use without touching the
// process-wide cache.
pub(crate) fn open_v2_keys(b64: &str, keys: &[Arc<RowKey>]) -> Option<String> {
    let mut raw = b64_decode_strict(b64)?;
    if raw.len() < NONCE_LEN + TAG_LEN {
        return None;
    }
    let mut nonce_bytes = [0u8; NONCE_LEN];
    nonce_bytes.copy_from_slice(&raw[..NONCE_LEN]);
    for (i, key) in keys.iter().enumerate() {
        // A failed open leaves the buffer unspecified, so every key but the last works on a copy.
        let last = i + 1 == keys.len();
        let mut buf = if last { std::mem::take(&mut raw) } else { raw.clone() };
        let Ok(nonce) = Nonce::try_assume_unique_for_key(&nonce_bytes) else { continue };
        if let Ok(plain) = key.1.open_within(nonce, Aad::empty(), &mut buf, NONCE_LEN..) {
            let len = plain.len();
            buf.truncate(len);
            return String::from_utf8(buf).ok();
        }
    }
    None
}

// Base64 for the row path. A value is a whole picture at times, so this skips the copy and the
// per-character branching the general decoder does; invalid input is None, never a partial
// result.
pub(crate) fn b64_decode_strict(s: &str) -> Option<Vec<u8>> {
    let bytes = s.as_bytes();
    let bytes = match bytes.iter().rev().take_while(|&&b| b == b'=').count() {
        pad @ 0..=2 => &bytes[..bytes.len() - pad],
        _ => return None,
    };
    if bytes.len() % 4 == 1 {
        return None;
    }
    let full = bytes.len() / 4;
    let tail = bytes.len() % 4;
    let mut out = vec![0u8; full * 3 + tail.saturating_sub(1)];
    let mut bad = 0u8;
    let (in_groups, _) = bytes.as_chunks::<4>();
    let (out_groups, _) = out.as_chunks_mut::<3>();
    for (c, o) in in_groups.iter().zip(out_groups.iter_mut()) {
        let (a, b, c2, d) = (
            B64_DECODE_TABLE[c[0] as usize],
            B64_DECODE_TABLE[c[1] as usize],
            B64_DECODE_TABLE[c[2] as usize],
            B64_DECODE_TABLE[c[3] as usize],
        );
        bad |= (a | b | c2 | d) & 0x80;
        let n = ((a as u32) << 18) | ((b as u32) << 12) | ((c2 as u32) << 6) | d as u32;
        o[0] = (n >> 16) as u8;
        o[1] = (n >> 8) as u8;
        o[2] = n as u8;
    }
    let rest = &bytes[full * 4..];
    if !rest.is_empty() {
        let mut v = [0u32; 3];
        for (i, &ch) in rest.iter().enumerate() {
            let p = B64_DECODE_TABLE[ch as usize];
            bad |= p & 0x80;
            v[i] = p as u32;
        }
        let base = full * 3;
        out[base] = ((v[0] << 2) | (v[1] >> 4)) as u8;
        if rest.len() == 3 {
            out[base + 1] = ((v[1] << 4) | (v[2] >> 2)) as u8;
        }
    }
    (bad == 0).then_some(out)
}

fn b64_encode(data: &[u8]) -> String {
    base64_encode(data)
}

// ---- one-time conversion of v1 rows ----

// Each data.db column that holds sealed values: (table, columns). The conversion and the
// backup restore both walk this list, so a column added here is covered by both.
pub(crate) const SEALED_COLUMNS: &[(&str, &[&str])] = &[
    ("prompts", &["data"]),
    ("trash", &["data"]),
    ("prompt_versions", &["name", "text", "variants"]),
    ("clip_inbox", &["text"]),
    ("edit_state", &["target", "ops", "vetted"]),
    ("editor_drafts", &["name", "text", "variants"]),
];

// Values per transaction. Sealing happens before the write lock is taken; the lock covers only
// the UPDATEs of one batch, so a save never waits long behind the conversion.
const CONVERT_BATCH_ROWS: usize = 200;
const CONVERT_BATCH_BYTES: usize = 24 * 1024 * 1024;

fn v1_filter(columns: &[&str]) -> String {
    columns.iter().map(|c| format!("{c} LIKE 'enc:v1:%'")).collect::<Vec<_>>().join(" OR ")
}

// Re-seals every readable v1 value of data.db as v2 and returns how many values were
// converted. Idempotent and safe to interrupt: each batch commits on its own, a value that
// changed meanwhile is left to its writer (the UPDATE only applies to the exact text that was
// read), and a value that cannot be read (another account) stays exactly as it is.
#[cfg(test)]
pub(crate) fn convert_v1_rows(conn: &Connection) -> rusqlite::Result<usize> {
    convert_v1_rows_until(conn, &|| false)
}

// Asks `stop` between two batches; what is left is converted at the next start.
pub(crate) fn convert_v1_rows_until(conn: &Connection, stop: &dyn Fn() -> bool) -> rusqlite::Result<usize> {
    let Some(key) = ensure_row_key(conn) else { return Ok(0) };
    let sealer = RowSealer::with_key(key);
    let mut converted = 0usize;
    for &(table, columns) in SEALED_COLUMNS {
        if !table_exists(conn, table) {
            continue;
        }
        let present: Vec<&str> = columns.iter().copied().filter(|c| column_exists(conn, table, c)).collect();
        if present.is_empty() {
            continue;
        }
        converted += convert_table(conn, &sealer, table, &present, stop)?;
    }
    converted += convert_settings(conn, &sealer)?;
    Ok(converted)
}

fn table_exists(conn: &Connection, table: &str) -> bool {
    conn.query_row("SELECT 1 FROM sqlite_schema WHERE type = 'table' AND name = ?1", params![table], |_| Ok(())).is_ok()
}

fn column_exists(conn: &Connection, table: &str, column: &str) -> bool {
    conn.query_row("SELECT 1 FROM pragma_table_info(?1) WHERE name = ?2", params![table, column], |_| Ok(())).is_ok()
}

fn convert_table(conn: &Connection, sealer: &RowSealer, table: &str, columns: &[&str], stop: &dyn Fn() -> bool) -> rusqlite::Result<usize> {
    let select = format!("SELECT rowid, {} FROM {table} WHERE rowid > ?1 AND ({}) ORDER BY rowid LIMIT {CONVERT_BATCH_ROWS}", columns.join(", "), v1_filter(columns));
    let mut after = 0i64;
    let mut converted = 0usize;
    loop {
        if stop() {
            return Ok(converted);
        }
        // (rowid, column index, stored text, v2 text) for each value this batch converts.
        let mut changes: Vec<(i64, usize, String, String)> = Vec::new();
        let mut last = after;
        let mut bytes = 0usize;
        {
            let mut stmt = conn.prepare(&select)?;
            let mut rows = stmt.query(params![after])?;
            while let Some(row) = rows.next()? {
                let rowid: i64 = row.get(0)?;
                last = rowid;
                for (i, _) in columns.iter().enumerate() {
                    let stored: Option<String> = row.get(i + 1)?;
                    let Some(stored) = stored else { continue };
                    if !stored.starts_with(ENC_PREFIX) {
                        continue;
                    }
                    let Some(plain) = dec_str_strict(&stored) else { continue };
                    let sealed = sealer.seal(&plain);
                    if !sealed.starts_with(ENC_PREFIX_V2) {
                        continue;
                    }
                    bytes += sealed.len();
                    changes.push((rowid, i, stored, sealed));
                }
                if bytes >= CONVERT_BATCH_BYTES {
                    break;
                }
            }
        }
        if last == after {
            return Ok(converted);
        }
        if !changes.is_empty() {
            let tx = Transaction::new_unchecked(conn, TransactionBehavior::Immediate)?;
            for (rowid, i, old, new) in &changes {
                let column = columns[*i];
                converted += tx.execute(&format!("UPDATE {table} SET {column} = ?1 WHERE rowid = ?2 AND {column} = ?3"), params![new, rowid, old])?;
            }
            tx.commit()?;
        }
        after = last;
    }
}

fn convert_settings(conn: &Connection, sealer: &RowSealer) -> rusqlite::Result<usize> {
    let stored: Option<String> = conn.query_row("SELECT value FROM meta WHERE key = 'settings'", [], |r| r.get(0)).ok();
    let Some(stored) = stored.filter(|v| v.starts_with(ENC_PREFIX)) else { return Ok(0) };
    let Some(plain) = dec_str_strict(&stored) else { return Ok(0) };
    let sealed = sealer.seal(&plain);
    if !sealed.starts_with(ENC_PREFIX_V2) {
        return Ok(0);
    }
    conn.execute("UPDATE meta SET value = ?1 WHERE key = 'settings' AND value = ?2", params![sealed, stored])
}

// Re-seals the settings row inside the migration transaction, so the first v2 value lands in
// the same commit as the key and the version bump.
pub(crate) fn seal_settings_in_tx(conn: &Connection) -> rusqlite::Result<()> {
    let Some(key) = load_row_key(conn) else { return Ok(()) };
    convert_settings(conn, &RowSealer::with_key(key)).map(|_| ())
}

// Restore: values the backup sealed under its own key are opened with it and sealed again under
// the live key, inside the caller's transaction, so no restored row is left that only the
// backup's key could read. `backup_key` None (an unreadable key) leaves the values as they came:
// they read as unreadable, exactly like any other value this account cannot open. A live database
// whose stored key cannot be read (`live` None) gets the per-value form, which this account opens
// without any row key: sealing under the backup's key would only last until the next start.
pub(crate) fn reseal_restored(conn: &Connection, tables: &[&str], backup_key: Option<&Arc<RowKey>>, live: Option<&Arc<RowKey>>) -> rusqlite::Result<()> {
    let Some((backup_key, sealer)) = restore_sealer(backup_key, live) else { return Ok(()) };
    for &(table, columns) in SEALED_COLUMNS {
        if !tables.contains(&table) {
            continue;
        }
        let present: Vec<&str> = columns.iter().copied().filter(|c| column_exists(conn, table, c)).collect();
        for column in present {
            let rowids: Vec<i64> = {
                let mut stmt = conn.prepare(&format!("SELECT rowid FROM {table} WHERE {column} LIKE 'enc:v2:%'"))?;
                let rows = stmt.query_map([], |r| r.get(0))?;
                rows.collect::<rusqlite::Result<_>>()?
            };
            for rowid in rowids {
                let stored: String = conn.query_row(&format!("SELECT {column} FROM {table} WHERE rowid = ?1"), params![rowid], |r| r.get(0))?;
                let Some(plain) = open_v2_with(&stored, backup_key) else { continue };
                conn.execute(&format!("UPDATE {table} SET {column} = ?1 WHERE rowid = ?2"), params![sealer.seal(&plain), rowid])?;
            }
        }
    }
    Ok(())
}

// The backup key to open restored values with and the sealer to write them again, or None when
// nothing needs to change (no readable backup key, or both databases share one key).
fn restore_sealer<'a>(backup_key: Option<&'a Arc<RowKey>>, live: Option<&Arc<RowKey>>) -> Option<(&'a Arc<RowKey>, RowSealer)> {
    let backup_key = backup_key?;
    match live {
        Some(live) if backup_key.0 == live.0 => None,
        Some(live) => Some((backup_key, RowSealer::with_key(live.clone()))),
        None => Some((backup_key, RowSealer(None))),
    }
}

// The settings row of a restore, same rule.
pub(crate) fn reseal_restored_settings(conn: &Connection, backup_key: Option<&Arc<RowKey>>, live: Option<&Arc<RowKey>>) -> rusqlite::Result<()> {
    let Some((backup_key, sealer)) = restore_sealer(backup_key, live) else { return Ok(()) };
    let stored: Option<String> = conn.query_row("SELECT value FROM meta WHERE key = 'settings'", [], |r| r.get(0)).ok();
    let Some(stored) = stored else { return Ok(()) };
    let Some(plain) = open_v2_with(&stored, backup_key) else { return Ok(()) };
    conn.execute("UPDATE meta SET value = ?1 WHERE key = 'settings'", params![sealer.seal(&plain)])?;
    Ok(())
}

// A v2 value opened under one named key only.
fn open_v2_with(stored: &str, key: &RowKey) -> Option<String> {
    let raw = b64_decode_strict(stored.strip_prefix(ENC_PREFIX_V2)?)?;
    if raw.len() < NONCE_LEN + TAG_LEN {
        return None;
    }
    let (nonce, body) = raw.split_at(NONCE_LEN);
    let mut buf = body.to_vec();
    let n = key.1.open_in_place(Nonce::try_assume_unique_for_key(nonce).ok()?, Aad::empty(), &mut buf).ok()?.len();
    buf.truncate(n);
    String::from_utf8(buf).ok()
}

// True while the background conversion of this process runs, so a second load (takeover,
// restore) does not start another one.
static CONVERTING: AtomicBool = AtomicBool::new(false);

// Starts the conversion on its own thread, after a short pause so the window is up first. It
// opens its own connection to the live database.
pub(crate) fn spawn_conversion(app: &AppHandle) {
    if CONVERTING.swap(true, Ordering::SeqCst) {
        return;
    }
    let app = app.clone();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_secs(4));
        let held = ConnectionHold::new();
        if let Some(conn) = db_conn_write(&app) {
            if let Err(e) = convert_v1_rows_until(&conn, &closes_awaited) {
                append_crash_log(&format!("row key conversion stopped, resumes at the next start: {e}"));
            }
        }
        drop(held);
        CONVERTING.store(false, Ordering::SeqCst);
    });
}
