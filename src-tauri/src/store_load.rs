use super::*;

// The raw copies kept while writes were locked by an unreadable row. Each incident gets its own
// timestamped copy (`data.db.locked.<unix seconds>.bak`); the newest two stay and anything older
// than 90 days goes at launch. A data wipe removes them all, so they never outlive the library.
const LOCKED_BAK_KEEP: usize = 2;
const LOCKED_BAK_MAX_AGE_SECS: u64 = 90 * 86_400;
// A relaunch inside this window is the same incident, not a new copy.
const LOCKED_BAK_SAME_INCIDENT_SECS: u64 = 3600;

// (timestamp, path) of every locked copy, newest first. The legacy un-numbered name takes its
// file time.
fn locked_backups(dir: &Path) -> Vec<(u64, PathBuf)> {
    let mut out: Vec<(u64, PathBuf)> = Vec::new();
    let Ok(rd) = fs::read_dir(dir) else { return out };
    for e in rd.flatten() {
        let name = e.file_name().to_string_lossy().to_string();
        let ts = if name == "data.db.locked.bak" {
            e.metadata()
                .and_then(|m| m.modified())
                .ok()
                .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                .map(|d| d.as_secs())
                .unwrap_or(0)
        } else if let Some(n) = name.strip_prefix("data.db.locked.").and_then(|r| r.strip_suffix(".bak")) {
            match n.parse::<u64>() {
                Ok(v) => v,
                Err(_) => continue,
            }
        } else {
            continue;
        };
        out.push((ts, e.path()));
    }
    out.sort_by_key(|a| std::cmp::Reverse(a.0));
    out
}

// Drops the copies past the newest two or older than 90 days.
pub(crate) fn prune_locked_backups(dir: &Path, now: u64) {
    for (i, (ts, path)) in locked_backups(dir).into_iter().enumerate() {
        if i >= LOCKED_BAK_KEEP || now.saturating_sub(ts) > LOCKED_BAK_MAX_AGE_SECS {
            let _ = fs::remove_file(path);
        }
    }
}

// Copies the database aside for a lock incident (unless one was made within the hour) and
// rotates the older copies. With the open connection the copy is a VACUUM INTO, which also holds
// the committed rows still sitting in data.db-wal (the unreadable ones may be among them); a
// plain file copy of data.db is the fallback when that fails.
pub(crate) fn keep_locked_backup(dir: &Path, now: u64, conn: Option<&Connection>) {
    let newest = locked_backups(dir).first().map(|(ts, _)| *ts);
    if newest.is_none_or(|ts| now.saturating_sub(ts) >= LOCKED_BAK_SAME_INCIDENT_SECS) {
        let dest = dir.join(format!("data.db.locked.{now}.bak"));
        let snapshot = conn.is_some_and(|c| c.execute("VACUUM INTO ?1", params![dest.to_string_lossy()]).is_ok());
        if !snapshot {
            let _ = fs::remove_file(&dest);
            let _ = fs::copy(dir.join("data.db"), &dest);
        }
    }
    prune_locked_backups(dir, now);
}

// Removes every locked copy: the data wipe only.
pub(crate) fn remove_locked_backup(dir: &Path) {
    for (_, path) in locked_backups(dir) {
        let _ = fs::remove_file(path);
    }
}

// The writes a load defers until the data-folder lock is resolved (see load_store_inner).
#[derive(Default)]
pub(crate) struct StartupWrites {
    // Legacy prompts.json + settings.json found next to an empty database.
    pub(crate) legacy_import: Option<(Vec<Prompt>, Settings)>,
    // A prompts.json / settings.json left by a failed database write: the file is the truth and
    // goes back into the database.
    pub(crate) prompts_fallback: Option<Vec<Prompt>>,
    pub(crate) settings_fallback: Option<Settings>,
    // Fallback files that exist but could not be read back. They hold edits the database never
    // got, so they are renamed aside instead of being left where the next successful save
    // would delete them.
    pub(crate) quarantine: Vec<&'static str>,
}

// True when the file is there and not empty (an empty one never held an edit).
fn fallback_has_content(path: &Path) -> bool {
    fs::metadata(path).map(|m| m.len() > 0).unwrap_or(true)
}

// Renames an unreadable fallback file to `<name>.unreadable-<ms>` so the save that drops stale
// fallbacks can never remove it. Returns whether the rename happened.
pub(crate) fn quarantine_fallback(dir: &Path, file: &str) -> bool {
    let from = dir.join(file);
    let kept = format!("{file}.unreadable-{}", now_ms());
    if fs::rename(&from, dir.join(&kept)).is_ok() {
        append_crash_log(&format!("{file} fallback could not be read; kept as {kept}"));
        true
    } else {
        append_crash_log(&format!("{file} fallback could not be read and could not be set aside"));
        hold_fallback(dir, file);
        false
    }
}

// Performs the deferred writes, and only when this process may write into the folder. While
// another machine owns it nothing is written and no file is removed, so the owner's data and the
// fallback files stay exactly as they were; the next load that owns the folder retries.
pub(crate) fn apply_startup_writes(dir: &Path, conn: &mut Connection, written: &std::cell::RefCell<WrittenRows>, plan: StartupWrites, may_write: bool) {
    if !may_write {
        return;
    }
    for file in &plan.quarantine {
        quarantine_fallback(dir, file);
    }
    let mut written = written.borrow_mut();
    if let Some((j_prompts, j_settings)) = plan.legacy_import {
        let prompts_ok = db_write_prompts(conn, &j_prompts, &mut written).is_ok();
        let settings_ok = db_write_settings(conn, &j_settings).is_ok();
        // Once the data is in the DB, drop the legacy JSON files so the import never reruns.
        if prompts_ok && settings_ok {
            let _ = fs::remove_file(dir.join("prompts.json"));
            let _ = fs::remove_file(dir.join("settings.json"));
        }
    }
    if let Some(prompts) = plan.prompts_fallback {
        if db_write_prompts(conn, &prompts, &mut written).is_ok() {
            let _ = fs::remove_file(dir.join("prompts.json"));
        }
    }
    if let Some(settings) = plan.settings_fallback {
        if db_write_settings(conn, &settings).is_ok() {
            let _ = fs::remove_file(dir.join("settings.json"));
        }
    }
}

// One-time: move any legacy in-blob copy history into the copy_log table. Gated on a persistent
// meta marker written in the same transaction as the rows, so a failed resave cannot duplicate
// the history on the next launch. The last_used backfill always runs in memory; the table rows,
// the marker and emptying the blob list happen only when `may_write`, so a read-only process
// leaves the folder's history alone and the owner's next load migrates it. Returns true when the
// rows were moved and the settings need a resave.
pub(crate) fn migrate_copy_log_once(conn: &mut Connection, settings: &mut Settings, may_write: bool) -> bool {
    let already_migrated = conn.query_row("SELECT 1 FROM meta WHERE key='copy_log_migrated'", [], |_| Ok(())).is_ok();
    if already_migrated {
        return false;
    }
    let mut migrated_log = false;
    if !settings.copy_log.is_empty() {
        // copy_log is newest-first: insert oldest-first so rowid order stays chronological;
        // backfill last_used with each id's newest ts.
        for e in settings.copy_log.iter().rev() {
            if e.ts > 0 {
                settings.last_used.insert(e.id.clone(), e.ts);
            }
        }
        if may_write {
            // The rows and the marker commit together or not at all (a dropped transaction rolls
            // back), so a busy database leaves the blob history in place for the next load.
            let moved = (|| -> rusqlite::Result<()> {
                let tx = conn.transaction()?;
                {
                    let mut stmt = tx.prepare("INSERT INTO copy_log(ts, id) VALUES(?1, ?2)")?;
                    for e in settings.copy_log.iter().rev() {
                        stmt.execute(params![e.ts as i64, e.id])?;
                    }
                }
                tx.execute("INSERT OR REPLACE INTO meta(key, value) VALUES('copy_log_migrated', '1')", [])?;
                tx.commit()
            })();
            migrated_log = moved.is_ok();
        }
    } else if may_write {
        // No legacy history to move: mark done so we never re-check.
        let _ = conn.execute("INSERT OR REPLACE INTO meta(key, value) VALUES('copy_log_migrated', '1')", []);
    }
    // Emptied only once the rows are safe in the table.
    if migrated_log {
        settings.copy_log.clear();
    }
    migrated_log
}

thread_local! {
    // Set while a caller that holds the store guard loads another store: the startup sweeps
    // (trash retention, orphan attachment files) lock the store themselves, and the std mutex is
    // not reentrant.
    static LOAD_WITHOUT_SWEEPS: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

pub(crate) fn startup_sweeps_allowed() -> bool {
    !LOAD_WITHOUT_SWEEPS.with(|f| f.get())
}

struct SweepsOff(bool);
impl Drop for SweepsOff {
    fn drop(&mut self) {
        let prev = self.0;
        LOAD_WITHOUT_SWEEPS.with(|f| f.set(prev));
    }
}

// load_store for a caller that still holds the store guard (a takeover adopting a database, a
// restore checking the restored settings). It skips the retention sweep and the orphan-file
// sweep, which the next launch runs anyway; running them here would also delete files a
// still-open undo point refers to.
pub(crate) fn load_store_without_sweeps(app: &AppHandle) -> Store {
    let _off = SweepsOff(LOAD_WITHOUT_SWEEPS.with(|f| f.replace(true)));
    load_store(app)
}

pub(crate) fn load_store(app: &AppHandle) -> Store {
    let store = load_store_inner(app);
    store.sync_search_index();
    remember_backup_dir_choice(&store.settings);
    // The windows read media through the asset protocol, whose static scope allows nothing: the
    // folders and attachments of the store just loaded are allowed here (startup, folder switch,
    // restore and lock takeover all load through this).
    crate::asset_scope::allow_loaded(app, &store);
    store
}

fn load_store_inner(app: &AppHandle) -> Store {
    let dir = data_dir(app);
    if let Some(mut conn) = db_conn(app) {
        // Filled from the rows as they are read, so the first save of the session
        // already only writes what changed (see WrittenRows).
        let mut written = WrittenRows::new();
        // Every write this load would make is collected here and applied after the data-folder
        // lock was resolved: before that this process cannot tell whether another machine owns
        // the folder, and a skipped write has to leave the stored file exactly as it was.
        let mut startup = StartupWrites::default();
        let (mut prompts, settings_opt, needs_mig, prompt_fails, settings_unreadable) =
            db_load(&conn, &mut written);
        let (mut trash, trash_fails, trash_plain) = db_load_trash(&conn, &mut written);
        let decrypt_fails = prompt_fails + trash_fails;
        // A row (prompts, trash or settings) could not be read back or decrypted: preserve the raw
        // DB and lock the affected writes (prompts_locked, SETTINGS_LOCKED).
        let store_locked = decrypt_fails > 0 || settings_unreadable;
        if store_locked {
            append_crash_log(&format!(
                "{} row(s) failed to load reliably (query error, unreadable row, or decrypt failure){}; \
                 writes locked, raw DB copied to data.db.locked.<time>.bak",
                decrypt_fails,
                if settings_unreadable { " (settings row included)" } else { "" }
            ));
        }
        SETTINGS_LOCKED.store(settings_unreadable, Ordering::Relaxed);
        let mut settings = settings_opt.clone().unwrap_or_default();
        // True while `settings` is a blank default rather than something read from disk.
        let mut settings_defaulted = settings_opt.is_none();
        // Empty DB but legacy JSON present: import it once. A corrupt settings row must not count
        // as "nothing here yet", or an unrelated legacy JSON file would paper over SETTINGS_LOCKED.
        // A newer database may hold data in places this version cannot read, so nothing is imported over it.
        let use_legacy_json = !newer_database();
        if use_legacy_json && prompts.is_empty() && settings_opt.is_none() && !settings_unreadable && decrypt_fails == 0 {
            let j_settings_r: SealedRead<Settings> = read_sealed_json(&dir.join("settings.json"));
            let j_prompts_r: SealedRead<Vec<Prompt>> = read_sealed_json(&dir.join("prompts.json"));
            // An unreadable legacy file (wrong Windows account, corruption) is not "nothing to
            // import". Skip the whole import this launch and leave the file for inspection.
            if matches!(j_settings_r, SealedRead::Unreadable) || matches!(j_prompts_r, SealedRead::Unreadable) {
                append_crash_log(
                    "legacy prompts.json/settings.json present but could not be decrypted/parsed; \
                     import skipped this launch, files kept",
                );
            } else {
                let mut j_prompts = match j_prompts_r {
                    SealedRead::Loaded(v) => v,
                    _ => Vec::new(),
                };
                // Unique ids before the copy for the startup write is taken (see dedupe_prompt_ids).
                dedupe_prompt_ids(&mut j_prompts);
                let j_settings = match j_settings_r {
                    SealedRead::Loaded(v) => {
                        settings_defaulted = false;
                        v
                    }
                    _ => Settings::default(),
                };
                if !j_prompts.is_empty() || dir.join("settings.json").exists() {
                    // Written once the lock is resolved: this folder may belong to another machine.
                    startup.legacy_import = Some((j_prompts.clone(), j_settings.clone()));
                }
                prompts = j_prompts;
                settings = j_settings;
            }
        } else if use_legacy_json {
            // prompts.json and settings.json otherwise exist only as a fallback from a failed DB write
            // earlier, deleted once the DB accepts the data again. Their presence means the DB never
            // got that change, so the file is the truth. Retry the write; if the DB still refuses, keep
            // the file and loaded data so every launch retries instead of losing the edit.
            // Skipped when rows failed to decrypt: the store is locked then (prompts_locked), and a
            // partial retry would fight that lock.
            if decrypt_fails == 0 {
                let pj = dir.join("prompts.json");
                if pj.exists() {
                    match read_sealed_json::<Vec<Prompt>>(&pj) {
                        SealedRead::Loaded(fallback) => {
                            prompts = fallback;
                            dedupe_prompt_ids(&mut prompts);
                            startup.prompts_fallback = Some(prompts.clone());
                        }
                        // Unreadable, or a read error on a file that has content (a sync client
                        // or scanner holding it): either way the file may hold the only copy of
                        // an edit, so it is set aside once the folder is known to be writable.
                        SealedRead::Unreadable => startup.quarantine.push("prompts.json"),
                        SealedRead::Missing if fallback_has_content(&pj) => startup.quarantine.push("prompts.json"),
                        SealedRead::Missing => {}
                    }
                }
                let sj = dir.join("settings.json");
                if sj.exists() {
                    match read_sealed_json::<Settings>(&sj) {
                        SealedRead::Loaded(s) => {
                            settings = s;
                            settings_defaulted = false;
                            startup.settings_fallback = Some(settings.clone());
                        }
                        SealedRead::Unreadable => startup.quarantine.push("settings.json"),
                        SealedRead::Missing if fallback_has_content(&sj) => startup.quarantine.push("settings.json"),
                        SealedRead::Missing => {}
                    }
                }
            }
        }
        // Force a resave when the "ai" theme is rewritten to "neon", or the fix lives only in
        // memory until an unrelated change persists it.
        let theme_ai_before =
            settings.theme == "ai" || settings.custom_themes.iter().any(|c| c.base == "ai");
        let pruned_removed_values = settings.has_removed_ui_values();
        // An unreadable settings row, or a missing one next to existing data, belongs to an
        // existing install and must not start pruning under the new defaults.
        if settings_unreadable
            || (settings_defaulted && (!prompts.is_empty() || copy_log_has_rows(&conn)))
        {
            settings.retention_defaults_v2 = false;
        }
        let pin_retention = !settings.retention_defaults_v2;
        settings.migrate();
        load_pick_history(&settings); // restore the colour-pick history mirror
        migrate_prompts(&mut prompts);
        // A relative file_path (produced only by demo_prompts(), never by the attachment picker)
        // is resolved against the live data dir here instead of being stored absolute.
        resolve_relative_file_paths(&dir, &mut prompts);
        resolve_relative_file_paths(&dir, &mut trash);
        let mut store = Store {
            prompts,
            trash,
            settings,
            prompts_locked: decrypt_fails > 0,
            search_index: Default::default(),
            written: std::cell::RefCell::new(written),
        };
        acquire_data_dir_lock(&dir);
        // Only now is it known whether this process may write into the folder.
        let may_write = !DATA_DIR_READONLY.load(Ordering::Relaxed);
        // These touch files in the folder, so they wait for the lock: a read-only instance
        // writes and removes nothing there.
        if may_write {
            if store_locked {
                keep_locked_backup(&dir, crate::copy::now_secs(), Some(&conn));
            } else {
                // The copies may be the only pre-lock rows, so they stay for a while; the newest
                // two and 90 days cap what they keep of rows purged since.
                prune_locked_backups(&dir, crate::copy::now_secs());
            }
        }
        apply_startup_writes(&dir, &mut conn, &store.written, startup, may_write);
        let migrated_log = migrate_copy_log_once(&mut conn, &mut store.settings, may_write);
        if may_write {
            // Enforce the cap + retention window on the table at startup (e.g. after
            // the cap was lowered, or right after a large legacy import).
            let (cap, cutoff) = history_cap_and_cutoff(&store.settings);
            let _ = db_trim_copy(&conn, cap, cutoff);
        }
        // An existing install never sees the first-run tour; the tour's own Finish/Skip would never
        // write the flag for a store discovered this way.
        if tour_should_be_marked_seen(!store.prompts.is_empty(), store.settings.examples_seeded) {
            store.settings.state.entry("tourSeen".to_string()).or_insert(serde_json::Value::Bool(true));
        }
        // A purge whose version-history DELETE failed is not retried by the purge itself, so the
        // text would stay in prompt_versions. Only when no JSON fallback is waiting, so the tables
        // are the whole library.
        if version_sweep_allowed(&dir, DATA_DIR_READONLY.load(Ordering::Relaxed)) {
            db_sweep_orphan_versions(&conn);
        }
        // Seal every plain edit_state row an earlier version left behind, off the
        // main thread; idempotent, so running it on each load costs one cheap scan.
        {
            let app = app.clone();
            std::thread::spawn(move || {
                if let Some(conn) = db_conn_write(&app) {
                    edit_state_seal_all(&conn);
                }
            });
        }
        store.normalize_folders(); // Drop members whose prompt is gone
        sweep_trash(app, &mut store); // drop anything past the retention window
        // Data upgrades that rewrite stored content, once per step. Each later step
        // adds its own `data_version < N` block under this one.
        let mut data_upgraded = false;
        let may_upgrade = may_write;
        if may_upgrade && store.settings.data_version < 1 && upgrade_stored_placeholders(app, &mut store) {
            store.settings.data_version = DATA_VERSION;
            data_upgraded = true;
        }
        if needs_mig || migrated_log || trash_plain {
            // One-time: re-encrypt legacy plaintext rows / drop the migrated log from the blob.
            if trash_plain {
                save_prompts_and_trash(app, &store);
            } else {
                save_prompts(app, &store);
            }
            save_settings(app, &store.settings);
        } else if theme_ai_before || pruned_removed_values || pin_retention || data_upgraded {
            save_settings(app, &store.settings);
        }
        return store;
    }
    // Fallback: DB unavailable → read the JSON files directly.
    let (mut store, settings_unreadable) = load_store_from_json_parts(&dir);
    // The same write-lock the database path sets for a settings row it could not
    // read: a later settings write must not replace the unreadable file with defaults.
    SETTINGS_LOCKED.store(settings_unreadable, Ordering::Relaxed);
    acquire_data_dir_lock(&dir);
    if tour_should_be_marked_seen(!store.prompts.is_empty(), store.settings.examples_seeded) {
        store.settings.state.entry("tourSeen".to_string()).or_insert(serde_json::Value::Bool(true));
    }
    store.normalize_folders();
    sweep_trash(app, &mut store); // no-op here (fallback path never loads trash), kept for symmetry
    store
}

// What a launch can still recover when the database cannot be opened. Split out of
// load_store so the write-lock decision is testable without an AppHandle. With no second
// source, an unreadable file locks writes (like decrypt_fails in load_store) instead of
// presenting and saving an empty store.
#[cfg(test)]
pub(crate) fn load_store_from_json(dir: &Path) -> Store {
    load_store_from_json_parts(dir).0
}

// Also says whether settings.json was there but unreadable, so the caller that
// owns the process-wide settings write-lock can set it.
pub(crate) fn load_store_from_json_parts(dir: &Path) -> (Store, bool) {
    let mut unreadable = false;
    let mut settings_unreadable = false;
    let mut settings_missing = false;
    let mut settings = match read_sealed_json::<Settings>(&dir.join("settings.json")) {
        SealedRead::Loaded(s) => s,
        SealedRead::Unreadable => {
            unreadable = true;
            settings_unreadable = true;
            Settings { retention_defaults_v2: false, ..Settings::default() }
        }
        SealedRead::Missing => {
            settings_missing = true;
            Settings::default()
        }
    };
    settings.migrate();
    load_pick_history(&settings); // restore the colour-pick history mirror
    prune_history(&mut settings);
    let mut prompts_missing = false;
    let mut prompts = match read_sealed_json::<Vec<Prompt>>(&dir.join("prompts.json")) {
        SealedRead::Loaded(p) => p,
        SealedRead::Unreadable => {
            unreadable = true;
            Vec::new()
        }
        SealedRead::Missing => {
            prompts_missing = true;
            Vec::new()
        }
    };
    migrate_prompts(&mut prompts);
    // Missing settings next to existing prompts is an existing install, not a new one.
    if settings_missing && !prompts.is_empty() {
        settings.retention_defaults_v2 = false;
        settings.migrate();
    }
    // An earlier session already wrote data.db, so its rows exist on disk and db_conn just
    // could not open it this time. Without prompts.json either, an empty-but-unlocked store
    // would let the next save write that emptiness over the table and to prompts.json, which
    // load_store then trusts over the DB. settings.json is irrelevant here: a session whose
    // settings write fell back to the file leaves settings.json without prompts.json.
    if !unreadable && prompts_missing && dir.join("data.db").exists() {
        unreadable = true;
    }
    if unreadable {
        append_crash_log(
            "DB unavailable and prompts.json/settings.json fallback could not be decrypted/parsed; \
             writes locked to avoid saving an empty store over real data",
        );
    }
    // No usable database was read here, so nothing is known to be on disk: the map
    // starts empty and the next successful save writes every row. A usable prompt list
    // also carries the claim marker, so that first database write takes over the prompts
    // table and deletes the rows the list lacks; a locked store never writes.
    let mut written = WrittenRows::new();
    if !unreadable {
        written.insert(CLAIM_PROMPTS_KEY.to_string(), STALE_ROW_HASH);
    }
    let store = Store {
        prompts,
        trash: Vec::new(),
        settings,
        prompts_locked: unreadable,
        search_index: Default::default(),
        written: std::cell::RefCell::new(written),
    };
    (store, settings_unreadable)
}

pub(crate) fn gen_id() -> String {
    // nanos give cross-restart uniqueness; the per-process counter prevents
    // collisions when many ids are minted in the same tick (e.g. bulk import).
    static SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let seq = SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    format!("p{}_{}", nanos, seq)
}

// Non-blocking variant for code on the event-loop thread: None while another thread
// holds the mutex (a backup or import), a poisoned one is taken over like lock() does.
pub(crate) fn try_lock_ignoring_poison<T>(m: &Mutex<T>) -> Option<std::sync::MutexGuard<'_, T>> {
    match m.try_lock() {
        Ok(g) => Some(g),
        Err(std::sync::TryLockError::Poisoned(e)) => Some(e.into_inner()),
        Err(std::sync::TryLockError::WouldBlock) => None,
    }
}

pub(crate) fn lock<'a>(state: &'a State<'a, Db>) -> std::sync::MutexGuard<'a, Store> {
    state.lock().unwrap_or_else(|e| e.into_inner())
}
