use super::*;
use std::sync::atomic::AtomicUsize;

// The raw copies kept while writes were locked by an unreadable row. Each incident gets its own
// timestamped copy (`data.db.locked.<unix seconds>.bak`); the newest two stay and anything older
// than 90 days goes at launch. A data wipe removes them all, so they never outlive the library.
const LOCKED_BAK_KEEP: usize = 2;
const LOCKED_BAK_MAX_AGE_SECS: u64 = 90 * 86_400;
// A relaunch inside this window is the same incident, not a new copy.
const LOCKED_BAK_SAME_INCIDENT_SECS: u64 = 3600;

// (timestamp, path) of every locked copy, newest first. The legacy un-numbered name takes its
// file time.
pub(crate) fn locked_backups(dir: &Path) -> Vec<(u64, PathBuf)> {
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

// Drops the copies past the newest two and, `by_age`, those older than 90 days. The newest one
// stays whatever the clock says.
pub(crate) fn prune_locked_backups(dir: &Path, now: u64, by_age: bool) {
    for (i, (ts, path)) in locked_backups(dir).into_iter().enumerate() {
        if i >= LOCKED_BAK_KEEP || (by_age && i > 0 && now.saturating_sub(ts) > LOCKED_BAK_MAX_AGE_SECS) {
            log_err("store_load remove file path", fs::remove_file(path));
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
            log_err("store_load remove file dest", fs::remove_file(&dest));
            log_err("store_load copy db", fs::copy(dir.join("data.db"), &dest));
        }
    }
    prune_locked_backups(dir, now, false);
}

// The write a load defers until the data-folder lock is resolved (see load_store_inner).
#[derive(Default)]
pub(crate) struct StartupWrites {
    // Legacy prompts.json + settings.json found next to an empty database.
    pub(crate) legacy_import: Option<(Vec<Prompt>, Settings)>,
    // A prompts.json / settings.json an earlier build left after a failed database write: the
    // file is the truth and goes back into the database.
    pub(crate) prompts_fallback: Option<Vec<Prompt>>,
    pub(crate) settings_fallback: Option<Settings>,
    // Fallback files that exist but could not be read back. They may hold edits the database
    // never got, so they are renamed aside instead of being left or deleted.
    pub(crate) quarantine: Vec<&'static str>,
    // Files with a superseded marker: set aside, never read.
    pub(crate) superseded: Vec<&'static str>,
}

// Who a prompts.json / settings.json belongs to. The name proves nothing: the data folder of a
// portable copy is the exe's own folder, or one the user picked, and another program may keep a
// file of that name there. This app's files carry its sealed prefix; an unsealed one counts only
// with the app's own keys. A foreign file is never read as data, renamed, overwritten or removed.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum FallbackFile {
    Absent,
    Own,
    Foreign,
    // There but not readable just now: not to be touched, and still counted as pending.
    Unread,
}

pub(crate) fn fallback_file(path: &Path) -> FallbackFile {
    let raw = match fs::read(path) {
        Ok(raw) => raw,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return FallbackFile::Absent,
        Err(_) if path.is_dir() => return FallbackFile::Foreign,
        Err(_) => return FallbackFile::Unread,
    };
    let text = String::from_utf8_lossy(&raw);
    if is_sealed(&text) || has_own_keys(path, &text) {
        FallbackFile::Own
    } else {
        FallbackFile::Foreign
    }
}

fn has_own_keys(path: &Path, text: &str) -> bool {
    let Ok(value) = serde_json::from_str::<serde_json::Value>(text) else { return false };
    if path.file_name().is_some_and(|n| n.eq_ignore_ascii_case("prompts.json")) {
        let rows = value.as_array().is_some_and(|rows| !rows.is_empty() && rows.iter().all(|r| r.get("id").is_some() && r.get("text").is_some()));
        rows && serde_json::from_value::<Vec<Prompt>>(value).is_ok()
    } else {
        let keys = value.get("floating").is_some() && value.get("ui_flags").is_some();
        keys && serde_json::from_value::<Settings>(value).is_ok()
    }
}

// fallback_file, waiting a moment for a file another program (virus scanner, backup tool) holds.
pub(crate) fn fallback_file_settled(path: &Path) -> FallbackFile {
    let mut state = fallback_file(path);
    for _ in 0..5 {
        if state != FallbackFile::Unread {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
        state = fallback_file(path);
    }
    state
}

// A marker beside a leftover file says the database has moved past it while the file could not
// be read or renamed. Such a file is set aside by a later load and never read again.
fn superseded_marker(path: &Path) -> PathBuf {
    let mut name = path.file_name().unwrap_or_default().to_os_string();
    name.push(".superseded");
    path.with_file_name(name)
}

pub(crate) fn leftover_superseded(path: &Path) -> bool {
    superseded_marker(path).is_file()
}

pub(crate) fn mark_leftover_superseded(path: &Path) {
    log_err("store_load mark leftover superseded", fs::write(superseded_marker(path), b""));
}

// The file stays, under its mark, until a later load sets it aside: no save may remove it any more.
pub(crate) fn supersede_leftover(path: &Path) {
    mark_leftover_superseded(path);
    leftovers_unread().retain(|f| f != path);
    leftovers_pending().retain(|f| f != path);
}

pub(crate) fn clear_leftover_marks(path: &Path) {
    leftovers_unread().retain(|f| f != path);
    let marker = superseded_marker(path);
    if marker.is_file() {
        log_err("store_load remove superseded marker", fs::remove_file(marker));
    }
}

// Files a load could not read. The first successful write of their table marks them.
static LEFTOVERS_UNREAD: Mutex<Vec<PathBuf>> = Mutex::new(Vec::new());

fn leftovers_unread() -> std::sync::MutexGuard<'static, Vec<PathBuf>> {
    LEFTOVERS_UNREAD.lock().unwrap_or_else(|e| e.into_inner())
}

fn remember_unread_leftover(path: PathBuf) {
    append_crash_log(&format!("leftover {} is held by another program and was not read", path.display()));
    let mut unread = leftovers_unread();
    if !unread.contains(&path) {
        unread.push(path);
    }
}

// The state of a leftover file as a load may use it. A superseded one reads as not there and is
// queued to be set aside (or, with the file gone, to drop the marker).
fn leftover_for_load(dir: &Path, file: &'static str, startup: &mut StartupWrites) -> FallbackFile {
    let path = dir.join(file);
    let state = fallback_file_settled(&path);
    if !leftover_superseded(&path) {
        return state;
    }
    if state != FallbackFile::Unread {
        startup.superseded.push(file);
    }
    FallbackFile::Absent
}

// Renames a superseded file to `<name>.superseded-<ms>`; a foreign file of that name stays.
fn set_aside_superseded(dir: &Path, file: &str) {
    let path = dir.join(file);
    match fallback_file(&path) {
        FallbackFile::Unread => return,
        FallbackFile::Own => {
            let kept = format!("{file}.superseded-{}", now_ms());
            if let Err(e) = fs::rename(&path, dir.join(&kept)) {
                append_crash_log(&format!("{file} is older than the database and could not be set aside: {e}"));
                return;
            }
            append_crash_log(&format!("{file} is older than the database; kept as {kept}"));
        }
        FallbackFile::Absent | FallbackFile::Foreign => {}
    }
    clear_leftover_marks(&path);
}

// Whether a file of the app's may still be waiting under this name.
pub(crate) fn fallback_pending(path: &Path) -> bool {
    matches!(fallback_file(path), FallbackFile::Own | FallbackFile::Unread)
}

// read_sealed_json for these two names: another program's file reads as not there.
pub(crate) fn read_fallback<T: for<'de> Deserialize<'de>>(path: &PathBuf) -> SealedRead<T> {
    if fallback_file(path) == FallbackFile::Foreign {
        SealedRead::Missing
    } else {
        read_sealed_json(path)
    }
}

// Renames an unreadable fallback file to `<name>.unreadable-<ms>`. Returns whether the rename
// happened; a file that stays is looked at again by the next launch.
pub(crate) fn quarantine_fallback(dir: &Path, file: &str) -> bool {
    let kept = format!("{file}.unreadable-{}", now_ms());
    if fs::rename(dir.join(file), dir.join(&kept)).is_ok() {
        append_crash_log(&format!("{file} fallback could not be read; kept as {kept}"));
        true
    } else {
        append_crash_log(&format!("{file} fallback could not be read and could not be set aside"));
        false
    }
}

// Reads the leftover prompts.json / settings.json beside a filled database into the plan.
// Removable at the legacy cutoff together with the rest of this file reconcile: builds from then
// on never write these files. A readable file of the app's is the truth (the database never got
// that change); one of its own that cannot be read back is only set aside.
pub(crate) fn plan_fallback_reconcile(
    dir: &Path,
    prompts: &mut Vec<Prompt>,
    settings: &mut Settings,
    settings_defaulted: &mut bool,
    startup: &mut StartupWrites,
) {
    let pj = dir.join("prompts.json");
    let state = leftover_for_load(dir, "prompts.json", startup);
    if state == FallbackFile::Unread {
        remember_unread_leftover(pj.clone());
    }
    if state == FallbackFile::Own {
        clear_leftover_marks(&pj);
        match read_sealed_json::<Vec<Prompt>>(&pj) {
            SealedRead::Loaded(fallback) => {
                *prompts = fallback;
                dedupe_prompt_ids(prompts);
                startup.prompts_fallback = Some(prompts.clone());
            }
            SealedRead::Unreadable => startup.quarantine.push("prompts.json"),
            SealedRead::Missing => {}
        }
    }
    let sj = dir.join("settings.json");
    let state = leftover_for_load(dir, "settings.json", startup);
    if state == FallbackFile::Unread {
        remember_unread_leftover(sj.clone());
    }
    if state == FallbackFile::Own {
        clear_leftover_marks(&sj);
        match read_sealed_json::<Settings>(&sj) {
            SealedRead::Loaded(s) => {
                *settings = s;
                *settings_defaulted = false;
                startup.settings_fallback = Some(settings.clone());
            }
            SealedRead::Unreadable => startup.quarantine.push("settings.json"),
            SealedRead::Missing => {}
        }
    }
}

// The orphan version sweep deletes rows: never in a read-only instance (the store belongs to
// another machine) and never while a prompts.json is still pending, because the tables are then
// not the whole library.
pub(crate) fn version_sweep_allowed(dir: &Path, read_only: bool) -> bool {
    !read_only && !fallback_pending(&dir.join("prompts.json"))
}

// Leftover files whose database write failed at startup. The file stays (it holds the only copy
// of the edits), and the first later write of that table that succeeds takes it away: from then
// on the database holds everything the file did.
static LEFTOVERS_PENDING: Mutex<Vec<PathBuf>> = Mutex::new(Vec::new());

fn leftovers_pending() -> std::sync::MutexGuard<'static, Vec<PathBuf>> {
    LEFTOVERS_PENDING.lock().unwrap_or_else(|e| e.into_inner())
}

// Whether this file's content is already in the database and only its removal is still owed. True
// for every pending file once the prompts and settings have been saved.
pub(crate) fn leftover_is_owed_removal(path: &Path) -> bool {
    leftovers_pending().iter().any(|f| f == path)
}

// Removes a leftover file; true once it is gone. A file another process still holds open stays,
// and the caller keeps it pending so the next successful save tries again.
fn remove_leftover(path: &Path) -> bool {
    // Older than the database: it is kept under another name, not removed.
    if leftover_superseded(path) {
        return true;
    }
    match fallback_file(path) {
        // Nothing of the app's is left under this name.
        FallbackFile::Absent | FallbackFile::Foreign => return true,
        FallbackFile::Unread => return false,
        FallbackFile::Own => {}
    }
    match fs::remove_file(path) {
        Ok(()) => true,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => true,
        Err(e) => {
            append_crash_log(&format!("leftover {} not removed: {e}", path.display()));
            false
        }
    }
}

// A startup write of `kind` ("prompts" / "settings") from its leftover `file`: a success removes
// the file, a failure keeps it, remembers it and is handed back so it gets reported.
fn settle_startup_write(
    dir: &Path,
    kind: &'static str,
    file: &'static str,
    outcome: rusqlite::Result<()>,
    failures: &mut Vec<(&'static str, String)>,
) {
    let path = dir.join(file);
    match outcome {
        Ok(()) => {
            if !remove_leftover(&path) {
                let mut pending = leftovers_pending();
                if !pending.contains(&path) {
                    pending.push(path);
                }
            }
        }
        Err(e) => {
            let mut pending = leftovers_pending();
            if !pending.contains(&path) {
                pending.push(path);
            }
            failures.push((kind, e.to_string()));
        }
    }
}

// After a successful database write of `kinds`: removes the leftover file of each kind whose
// startup write had failed. One that is still held is marked superseded, so a later load sets it
// aside even when no further save gets to remove it.
pub(crate) fn drop_saved_leftovers(dir: &Path, kinds: &[&'static str]) {
    for (kind, file) in [("prompts", "prompts.json"), ("settings", "settings.json")] {
        let path = dir.join(file);
        if kinds.contains(&kind) && leftovers_unread().contains(&path) {
            supersede_leftover(&path);
        }
    }
    let mut pending = leftovers_pending();
    if pending.is_empty() {
        return;
    }
    for (kind, file) in [("prompts", "prompts.json"), ("settings", "settings.json")] {
        let path = dir.join(file);
        if kinds.contains(&kind) && pending.contains(&path) {
            // Unmarked first: remove_leftover leaves a marked file where it is.
            clear_leftover_marks(&path);
            if remove_leftover(&path) {
                pending.retain(|f| *f != path);
            } else {
                mark_leftover_superseded(&path);
            }
        }
    }
}

// Reports the startup writes that failed the way every other failed save is reported, so the
// window shows the save-failed banner and the retry runs.
pub(crate) fn report_startup_failures(failures: &[(&'static str, String)], emit: &dyn Fn(&str, &str)) {
    for (kind, reason) in failures {
        persist_report(kind, Err(reason), emit);
    }
}

// Default settings standing in for those of an existing install: the retention defaults of a
// fresh install and its newest-first history must not apply, so the old behaviour is kept once.
pub(crate) fn mark_existing_install(settings: &mut Settings) {
    settings.retention_defaults_v2 = false;
    settings.history_sort_seeded = false;
}

// A refused startup settings write is owed like any collected change: the flush tick retries it
// after the back-off and writes the loaded block (the file's content), which then removes the
// leftover. Prompts are retried by their own pending write.
pub(crate) fn owe_refused_startup_settings(failures: &[(&'static str, String)], delay: &SettingsDelay) {
    if failures.iter().any(|(kind, _)| *kind == "settings") {
        delay.failed();
    }
}

// Performs the deferred writes, and only when this process may write into the folder. While
// another machine owns it nothing is written and no file is removed, so the owner's data and the
// fallback and legacy files stay exactly as they were; the next load that owns the folder retries.
// Returns the writes the database refused, per kind with the reason.
pub(crate) fn apply_startup_writes(
    dir: &Path,
    conn: &mut Connection,
    written: &std::cell::RefCell<WrittenRows>,
    plan: StartupWrites,
    may_write: bool,
) -> Vec<(&'static str, String)> {
    let mut failures = Vec::new();
    if !may_write {
        return failures;
    }
    for file in &plan.quarantine {
        quarantine_fallback(dir, file);
    }
    for file in &plan.superseded {
        set_aside_superseded(dir, file);
    }
    let mut written = written.borrow_mut();
    // Each file goes once its own table is in the database, so a refused half never leaves the
    // other file behind to be reconciled over newer edits at the next launch.
    if let Some((j_prompts, j_settings)) = plan.legacy_import {
        settle_startup_write(dir, "prompts", "prompts.json", db_write_prompts(conn, &j_prompts, &mut written), &mut failures);
        settle_startup_write(dir, "settings", "settings.json", db_write_settings(conn, &j_settings), &mut failures);
    }
    if let Some(prompts) = plan.prompts_fallback {
        settle_startup_write(dir, "prompts", "prompts.json", db_write_prompts(conn, &prompts, &mut written), &mut failures);
    }
    if let Some(settings) = plan.settings_fallback {
        settle_startup_write(dir, "settings", "settings.json", db_write_settings(conn, &settings), &mut failures);
    }
    failures
}

thread_local! {
    // Set while a caller that holds the store guard loads another store: the startup sweeps
    // (trash retention, orphan attachment files) lock the store themselves, and the std mutex is
    // not reentrant.
    static LOAD_WITHOUT_SWEEPS: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

// The trash retention of an unreadable settings row is unknown (the defaults stand in for it), so
// the startup sweep must not purge anything under the default window.
pub(crate) fn startup_trash_sweep_allowed(settings_unreadable: bool) -> bool {
    !settings_unreadable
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

// Prompt and trash rows the last load could not read. The window announces them, and a refused
// save names them as its reason.
pub(crate) static UNREADABLE_ROWS: AtomicUsize = AtomicUsize::new(0);

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct PromptsLockStatus {
    pub(crate) prompts_locked: bool,
    pub(crate) unreadable_rows: usize,
}

// `locked` is the store's own flag: a wipe or a full import lifts it, and the rows counted at
// load are then gone.
pub(crate) fn prompts_lock_view(locked: bool) -> PromptsLockStatus {
    PromptsLockStatus { prompts_locked: locked, unreadable_rows: if locked { UNREADABLE_ROWS.load(Ordering::Relaxed) } else { 0 } }
}

#[tauri::command]
pub(crate) async fn prompts_lock_status(state: State<'_, Db>) -> Result<PromptsLockStatus, String> {
    Ok(prompts_lock_view(lock(&state).prompts_locked))
}

pub(crate) fn load_store(app: &AppHandle) -> Store {
    // The search index is built in the background after start (search_index::warm_up), or by the
    // first search, so a large library does not wait for it here.
    let store = load_store_inner(app);
    remember_backup_dir_choice(&store.settings);
    // The windows read media through the asset protocol, whose static scope allows nothing: the
    // folders and attachments of the store just loaded are allowed here (startup, folder switch,
    // restore and lock takeover all load through this).
    crate::asset_scope::allow_loaded(app, &store);
    store
}

fn load_store_inner(app: &AppHandle) -> Store {
    let dir = data_dir(app);
    // Before the database is opened: opening it for writing migrates the file, which a folder
    // another machine owns must not get.
    acquire_data_dir_lock(&dir);
    if let Some(mut conn) = db_conn(app) {
        persist_report_ok(app, "database");
        // Filled from the rows as they are read, so the first save of the session
        // already only writes what changed (see WrittenRows).
        let mut written = WrittenRows::new();
        // Every write this load would make is collected here and applied in one place, which a
        // read-only instance skips: the stored files then stay exactly as they were.
        let mut startup = StartupWrites::default();
        let (mut prompts, settings_opt, needs_mig, prompt_fails, settings_unreadable) =
            db_load(&conn, &mut written);
        let (mut trash, trash_fails, trash_plain) = db_load_trash(&conn, &mut written);
        let decrypt_fails = prompt_fails + trash_fails;
        UNREADABLE_ROWS.store(decrypt_fails, Ordering::Relaxed);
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
            let p_state = leftover_for_load(&dir, "prompts.json", &mut startup);
            let s_state = leftover_for_load(&dir, "settings.json", &mut startup);
            let j_settings_r: SealedRead<Settings> =
                if s_state == FallbackFile::Absent { SealedRead::Missing } else { read_fallback(&dir.join("settings.json")) };
            let j_prompts_r: SealedRead<Vec<Prompt>> =
                if p_state == FallbackFile::Absent { SealedRead::Missing } else { read_fallback(&dir.join("prompts.json")) };
            // An unreadable legacy file (wrong Windows account, corruption) is not "nothing to
            // import". Skip the whole import this launch and leave the file for inspection.
            if matches!(j_settings_r, SealedRead::Unreadable) || matches!(j_prompts_r, SealedRead::Unreadable) {
                append_crash_log(
                    "legacy prompts.json/settings.json present but could not be decrypted/parsed; \
                     import skipped this launch, files kept",
                );
                // Once this session saves a table, its file is older than the database.
                for (file, state) in [("prompts.json", p_state), ("settings.json", s_state)] {
                    if matches!(state, FallbackFile::Own | FallbackFile::Unread) {
                        remember_unread_leftover(dir.join(file));
                    }
                }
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
                if !j_prompts.is_empty() || matches!(s_state, FallbackFile::Own | FallbackFile::Unread) {
                    // Written once the lock is resolved: this folder may belong to another machine.
                    startup.legacy_import = Some((j_prompts.clone(), j_settings.clone()));
                }
                prompts = j_prompts;
                settings = j_settings;
            }
        } else if use_legacy_json && decrypt_fails == 0 && !settings_unreadable {
            // A filled database with a prompts.json / settings.json beside it: an earlier build
            // wrote them when a database write failed (see plan_fallback_reconcile).
            plan_fallback_reconcile(&dir, &mut prompts, &mut settings, &mut settings_defaulted, &mut startup);
        }
        let pruned_removed_values = settings.has_removed_ui_values();
        // An unreadable settings row, or a missing one next to existing data, belongs to an
        // existing install and must not start pruning under the new defaults.
        if settings_unreadable
            || (settings_defaulted && (!prompts.is_empty() || copy_log_has_rows(&conn)))
        {
            mark_existing_install(&mut settings);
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
        // A read-only instance writes and removes nothing in the folder.
        let may_write = !DATA_DIR_READONLY.load(Ordering::Relaxed);
        if may_write {
            if store_locked {
                keep_locked_backup(&dir, crate::copy::now_secs(), Some(&conn));
            }
        }
        let startup_failures = apply_startup_writes(&dir, &mut conn, &store.written, startup, may_write);
        report_startup_failures(&startup_failures, &|event, kind| {
            let _ = app.emit(event, kind);
        });
        owe_refused_startup_settings(&startup_failures, &SETTINGS_DELAY);
        if startup_sweeps_allowed() {
            pause_age_purges_after_clock_jump(&conn, crate::copy::now_secs(), may_write);
        }
        if may_write {
            // The copies may be the only pre-lock rows, so they stay for a while; the newest two
            // and 90 days cap what they keep of rows purged since. After the clock check, which
            // holds the age limit back.
            prune_locked_backups(&dir, crate::copy::now_secs(), startup_sweeps_allowed() && !age_purges_paused());
            // Enforce the cap + retention window on the table at startup (e.g. after
            // the cap was lowered, or right after a large legacy import).
            let (cap, cutoff) = history_cap_and_cutoff(&store.settings);
            let _ = db_trim_copy(&conn, cap, cutoff.filter(|_| !age_purges_paused()));
        }
        // An existing install never sees the first-run tour; the tour's own Finish/Skip would never
        // write the flag for a store discovered this way.
        if tour_should_be_marked_seen(!store.prompts.is_empty(), store.settings.examples_seeded) {
            store.settings.state.entry("tourSeen".to_string()).or_insert(serde_json::Value::Bool(true));
            pin_legacy_flag_defaults(&mut store.settings.ui_flags);
        }
        // A purge whose version-history DELETE failed is not retried by the purge itself, so the
        // text would stay in prompt_versions. Never in a read-only instance (the store belongs to
        // another machine) and never while a prompts.json fallback is still pending.
        if version_sweep_allowed(&dir, DATA_DIR_READONLY.load(Ordering::Relaxed)) {
            db_sweep_orphan_versions(&conn);
        }
        // Seal every plain edit_state row an earlier version left behind, off the
        // main thread; idempotent, so running it on each load costs one cheap scan.
        {
            let app = app.clone();
            std::thread::spawn(move || {
                let _held = ConnectionHold::new();
                if let Some(conn) = db_conn_write(&app) {
                    edit_state_seal_all(&conn);
                }
            });
        }
        store.normalize_folders(); // Drop members whose prompt is gone
        if startup_trash_sweep_allowed(settings_unreadable) {
            sweep_trash(app, &mut store); // drop anything past the retention window
        }
        // Data upgrades that rewrite stored content, once per step. Each later step
        // adds its own `data_version < N` block under this one.
        let mut data_upgraded = false;
        let may_upgrade = may_write;
        if may_upgrade && store.settings.data_version < 1 && upgrade_stored_placeholders(app, &mut store) {
            store.settings.data_version = DATA_VERSION;
            data_upgraded = true;
        }
        let forgotten = sync_forget_confidential(&mut store);
        if may_write && !forgotten.is_empty() {
            sync_remove_forgotten(&sync_dir_path(app, &store.settings), &forgotten);
        }
        if needs_mig || trash_plain {
            // One-time: re-encrypt legacy plaintext rows.
            if trash_plain {
                save_prompts_and_trash(app, &store);
            } else {
                save_prompts(app, &store);
            }
            save_settings(app, &store.settings);
        } else if pruned_removed_values || pin_retention || data_upgraded || !forgotten.is_empty() {
            save_settings(app, &store.settings);
        }
        // Rows sealed one by one before the row key existed are re-sealed under it in the
        // background, a few seconds after the window is up. An interrupted run resumes at the
        // next start, and a store with unreadable rows is left exactly as it is.
        if may_write && !store_locked {
            spawn_conversion(app);
        }
        return store;
    }
    // The database could not be opened: there is nothing to show and nothing safe to save. An
    // empty store with locked writes keeps a later save from replacing the real rows with
    // emptiness; the window says so and the next launch tries again.
    persist_report("database", Err("the database could not be opened"), &|event, kind| {
        let _ = app.emit(event, kind);
    });
    SETTINGS_LOCKED.store(true, Ordering::Relaxed);
    UNREADABLE_ROWS.store(0, Ordering::Relaxed);
    let mut store = unavailable_store();
    store.normalize_folders();
    store
}

// The store of a launch that could not read the database (also what the command line works
// with then): empty, and locked so no write can run over the rows that are really there.
pub(crate) fn is_unavailable_store(store: &Store) -> bool {
    store.prompts_locked && store.prompts.is_empty() && store.trash.is_empty() && UNREADABLE_ROWS.load(Ordering::Relaxed) == 0
}

pub(crate) fn unavailable_store() -> Store {
    Store {
        prompts: Vec::new(),
        trash: Vec::new(),
        settings: Settings::default(),
        prompts_locked: true,
        search_index: Default::default(),
        written: std::cell::RefCell::new(WrittenRows::new()),
    }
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

// Whether a file name is one of the app's attachment copies, "<gen_id>_<name>". Cleanup removes
// nothing else from the files folder: whatever the user put there stays. The id carries the time in
// nanoseconds, so a short number ("p1_2_notes.pdf") is no id of the app's.
pub(crate) fn is_attachment_copy_name(name: &str) -> bool {
    let digits = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
    let mut parts = name.splitn(3, '_');
    matches!(
        (parts.next(), parts.next(), parts.next()),
        (Some(id), Some(seq), Some(_)) if id.strip_prefix('p').is_some_and(|n| n.len() >= 18 && digits(n)) && digits(seq)
    )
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
