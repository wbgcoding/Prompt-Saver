use super::*;

// Data folder lock. A data folder in a synced folder (OneDrive, Dropbox, ...) risks a
// corrupted SQLite file if two machines write at once. The single-instance plugin already
// covers a second process on this machine; this covers another machine.
//
// A small lock file (host, pid, last-seen time) beside the database is refreshed every
// DATA_DIR_LOCK_REFRESH_SECS by the scheduler. A machine that finds another host's lock
// fresh opens the store read-only for the session and says so in the window. A stale lock
// is taken over without asking, so a crash on one machine cannot lock out the others.
// Process-global like SETTINGS_LOCKED, since all writes funnel through the same save
// functions.
pub(crate) const DATA_DIR_LOCK_FILE: &str = "datadir.lock.json";
pub(crate) const DATA_DIR_LOCK_REFRESH_SECS: u64 = 30;
// Three missed refreshes: one slow tick is never mistaken for a crash, and a real crash
// does not lock the other machine out for long.
pub(crate) const DATA_DIR_LOCK_STALE_SECS: u64 = DATA_DIR_LOCK_REFRESH_SECS * 3;

#[derive(Serialize, Deserialize, Clone)]
pub(crate) struct DataDirLockInfo {
    pub(crate) host: String,
    pub(crate) pid: u32,
    // Writer's wall clock. Never trusted for staleness (clock skew); it only makes the content
    // change on each refresh.
    pub(crate) seen: u64,
    // Names one claim of the folder so a process can tell its own lock from one written over
    // it. Empty in locks from older versions.
    #[serde(default)]
    pub(crate) id: String,
    // Counts the refreshes of this claim.
    #[serde(default)]
    pub(crate) beat: u64,
}

// COMPUTERNAME is always set in a logged-in session; the fallback label just keeps the
// read-only banner readable.
pub(crate) fn local_host_name() -> String {
    std::env::var("COMPUTERNAME").ok().filter(|s| !s.trim().is_empty()).unwrap_or_else(|| "this computer".to_string())
}

pub(crate) fn data_dir_lock_path(dir: &Path) -> PathBuf {
    dir.join(DATA_DIR_LOCK_FILE)
}

pub(crate) fn read_data_dir_lock(path: &Path) -> Option<DataDirLockInfo> {
    serde_json::from_str(&fs::read_to_string(path).ok()?).ok()
}

// Never written in place, since another process reads the file while it is refreshed. A
// refused swap keeps the old lock and the next tick retries.
pub(crate) fn write_data_dir_lock(path: &Path, info: &DataDirLockInfo) -> bool {
    serde_json::to_string(info).is_ok_and(|json| write_bytes_atomic_strict(path, json.as_bytes()).is_ok())
}

pub(crate) static DATA_DIR_READONLY: AtomicBool = AtomicBool::new(false);
pub(crate) static DATA_DIR_LOCK_HOST: Mutex<Option<String>> = Mutex::new(None);
pub(crate) static DATA_DIR_NEWER_DATABASE: AtomicBool = AtomicBool::new(false);

pub(crate) fn newer_database() -> bool {
    DATA_DIR_NEWER_DATABASE.load(Ordering::Relaxed)
}

pub(crate) fn mark_newer_database() {
    DATA_DIR_NEWER_DATABASE.store(true, Ordering::Relaxed);
    DATA_DIR_READONLY.store(true, Ordering::Relaxed);
    DATA_DIR_LOCK_OWNED.store(false, Ordering::Relaxed);
    *DATA_DIR_LOCK_HOST.lock().unwrap_or_else(|e| e.into_inner()) = None;
}

// Set by restore_backup after its swap and before the relaunch. From then on nothing may
// write: the in-memory store is the one being replaced, so a write (the exit flush, a settings
// tick, an in-flight command) would put the old data over the restored one. The relaunched
// process starts with false.
pub(crate) static DEMO_TRANSITION_LOCKED: AtomicBool = AtomicBool::new(false);

// Set by move_store_dir from the moment the live state has been flushed into the folder being
// left until the redirect pointer is written. data_dir() still names the old folder in that
// span, so a write now (a copy-log row, a draft, a version snapshot) would land in a file that
// is already copied and is deleted afterwards. db_conn() answers "unavailable" while it is set.
pub(crate) static DATA_MOVE_IN_PROGRESS: AtomicBool = AtomicBool::new(false);

pub(crate) enum LockOutcome {
    Owned,
    ReadOnly(String),
}

// Who is asking: this machine, this process, and the id of this claim.
pub(crate) struct LockMe<'a> {
    pub(crate) host: &'a str,
    pub(crate) pid: u32,
    pub(crate) id: &'a str,
}

// Judges a foreign lock dead from what this process saw on its own monotonic clock, never
// from the other machine's timestamp: dead only when its content has not changed for
// DATA_DIR_LOCK_STALE_SECS. A live owner rewrites it every refresh.
pub(crate) struct LockObserver {
    key: Option<String>,
    since: Instant,
    // When this process first lost the takeover of the current dead lock to another claimant.
    lost_since: Option<Instant>,
}

impl LockObserver {
    pub(crate) fn new(now: Instant) -> Self {
        Self { key: None, since: now, lost_since: None }
    }

    pub(crate) fn is_dead(&mut self, key: &str, now: Instant) -> bool {
        if self.key.as_deref() != Some(key) {
            self.key = Some(key.to_string());
            self.since = now;
            self.lost_since = None;
            return false;
        }
        now.saturating_duration_since(self.since) >= Duration::from_secs(DATA_DIR_LOCK_STALE_SECS)
    }
}

const TAKEOVER_MARKER_PREFIX: &str = "datadir.lock.json.claim-";

// One marker per dead lock content, the same name on every machine, so create_new on it lets
// exactly one claimant take that lock over (an exclusive create holds on SMB shares too).
pub(crate) fn takeover_marker_path(lock: &Path, dead_key: &str) -> PathBuf {
    let hash = crate::ffmpeg::hex_lower(&crate::ffmpeg::sha256(dead_key.as_bytes())[..8]);
    lock.with_file_name(format!("{TAKEOVER_MARKER_PREFIX}{hash}"))
}

pub(crate) fn is_takeover_marker_name(lower_name: &str) -> bool {
    lower_name.starts_with(TAKEOVER_MARKER_PREFIX)
}

fn create_marker(marker: &Path) -> std::io::Result<()> {
    fs::OpenOptions::new().write(true).create_new(true).open(marker).map(drop)
}

// Wins the right to take over the dead lock, or not. A marker left by a claimant that died
// mid-takeover is cleared once the lock has stood still for another stale limit after the
// loss; the rename lets only one process clear it.
fn win_takeover(lock: &Path, dead_key: &str, me: &LockMe, obs: &mut LockObserver, now: Instant) -> bool {
    let marker = takeover_marker_path(lock, dead_key);
    match create_marker(&marker) {
        Ok(()) => return true,
        Err(e) if e.kind() != std::io::ErrorKind::AlreadyExists => return false,
        Err(_) => {}
    }
    let lost = *obs.lost_since.get_or_insert(now);
    if now.saturating_duration_since(lost) < Duration::from_secs(DATA_DIR_LOCK_STALE_SECS) {
        return false;
    }
    let name = marker.file_name().and_then(|n| n.to_str()).unwrap_or_default();
    let aside = marker.with_file_name(format!("{name}.stale-{}", me.id));
    if fs::rename(&marker, &aside).is_err() {
        return false;
    }
    log_err("store_data_dir_lock remove file aside", fs::remove_file(&aside));
    obs.lost_since = None;
    create_marker(&marker).is_ok()
}

// Clears takeover markers once a claim has held for a while, so no late claimant of the old
// content is still between its read and its marker create.
pub(crate) fn remove_takeover_markers(lock: &Path) {
    let Some(dir) = lock.parent() else { return };
    let Ok(entries) = fs::read_dir(dir) else { return };
    for entry in entries.flatten() {
        if entry.file_name().to_str().is_some_and(|n| is_takeover_marker_name(&n.to_lowercase())) {
            log_err("store_data_dir_lock remove file path", fs::remove_file(entry.path()));
        }
    }
}

pub(crate) fn lock_content_key(e: &DataDirLockInfo) -> String {
    format!("{}|{}|{}|{}|{}", e.host, e.pid, e.id, e.beat, e.seen)
}

// The claim itself, free of statics so tests can race it. With no lock file the claim uses
// create_new, which only one starter wins. Any other failure is not ownership: the lock is
// judged like a foreign one, and an unreadable folder counts as busy. A takeover happens
// only after the stale limit and only by the one claimant that creates the takeover marker
// for that dead content; the file is then read back and the claim holds only if it carries
// our id.
pub(crate) fn claim_data_dir_lock(path: &Path, me: &LockMe, obs: &mut LockObserver, now: Instant, settle: Duration) -> LockOutcome {
    use std::io::Write;
    let unknown = || LockOutcome::ReadOnly(String::new()); // no host known: the UI shows its own placeholder
    let info = DataDirLockInfo { host: me.host.to_string(), pid: me.pid, seen: now_secs(), id: me.id.to_string(), beat: 0 };
    let Ok(json) = serde_json::to_string(&info) else { return unknown() };
    if let Ok(mut f) = fs::OpenOptions::new().write(true).create_new(true).open(path) {
        if f.write_all(json.as_bytes()).and_then(|_| f.sync_all()).is_err() {
            drop(f);
            log_err("store_data_dir_lock remove file path", fs::remove_file(path));
            return unknown();
        }
        return LockOutcome::Owned;
    }
    let mut text = fs::read_to_string(path);
    if text.as_ref().ok().is_some_and(|t| serde_json::from_str::<DataDirLockInfo>(t).is_err()) {
        // Most likely a write that is still landing.
        std::thread::sleep(settle);
        text = fs::read_to_string(path);
    }
    let Ok(text) = text else { return unknown() };
    let dead_key = match serde_json::from_str::<DataDirLockInfo>(&text) {
        Ok(e) => {
            if e.id == me.id {
                return LockOutcome::Owned;
            }
            let key = lock_content_key(&e);
            // A lock naming this machine is never foreign, whatever its age (crash and restart on one
            // computer). It is still watched, so a takeover loss kept from older content is reset.
            let dead = obs.is_dead(&key, now);
            if e.host != me.host && !dead {
                return LockOutcome::ReadOnly(e.host);
            }
            key
        }
        Err(_) => {
            let key = format!("raw|{text}");
            if !obs.is_dead(&key, now) {
                return unknown();
            }
            key
        }
    };
    if !win_takeover(path, &dead_key, me, obs, now) {
        std::thread::sleep(settle);
        return match read_data_dir_lock(path) {
            Some(e) if e.id == me.id => LockOutcome::Owned,
            Some(e) => LockOutcome::ReadOnly(e.host),
            None => unknown(),
        };
    }
    if write_bytes_atomic_strict(path, json.as_bytes()).is_err() {
        return unknown();
    }
    std::thread::sleep(settle);
    match read_data_dir_lock(path) {
        Some(e) if e.id == me.id => LockOutcome::Owned,
        Some(e) => LockOutcome::ReadOnly(e.host),
        None => unknown(),
    }
}

pub(crate) enum RefreshOutcome {
    Kept,
    // The file names another claim: ownership is gone.
    Lost(String),
    // Unreadable right now; nothing was written.
    Skipped,
}

// One refresh of an owned lock: read first, rewrite only our own claim.
pub(crate) fn refresh_owned_lock(path: &Path, me: &LockMe, beat: u64) -> RefreshOutcome {
    let fresh = DataDirLockInfo { host: me.host.to_string(), pid: me.pid, seen: now_secs(), id: me.id.to_string(), beat };
    match fs::read_to_string(path) {
        Ok(text) => match serde_json::from_str::<DataDirLockInfo>(&text) {
            Ok(e) if e.id == me.id => {
                write_data_dir_lock(path, &fresh);
                RefreshOutcome::Kept
            }
            // Another instance on this computer (more than one allowed) took the claim: the folder is
            // not lost, since a claim is only ever contested between machines. Writing ours back
            // keeps both instances writable instead of trading read-only turns every tick.
            Ok(e) if e.host == me.host => {
                write_data_dir_lock(path, &fresh);
                RefreshOutcome::Kept
            }
            Ok(e) => RefreshOutcome::Lost(e.host),
            Err(_) => RefreshOutcome::Skipped,
        },
        // A vanished lock is recreated like a first claim, so a claim another machine made
        // meanwhile wins and the next refresh reports the loss.
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            use std::io::Write;
            let Ok(json) = serde_json::to_string(&fresh) else { return RefreshOutcome::Skipped };
            match fs::OpenOptions::new().write(true).create_new(true).open(path) {
                Ok(mut f) => {
                    if f.write_all(json.as_bytes()).and_then(|_| f.sync_all()).is_err() {
                        drop(f);
                        log_err("store_data_dir_lock remove file path", fs::remove_file(path));
                        return RefreshOutcome::Skipped;
                    }
                    RefreshOutcome::Kept
                }
                Err(_) => RefreshOutcome::Skipped,
            }
        }
        Err(_) => RefreshOutcome::Skipped,
    }
}

// This process's identity for the lock: the claim id is minted once.
pub(crate) fn lock_claim_id() -> &'static str {
    static ID: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    ID.get_or_init(gen_id)
}

pub(crate) static DATA_DIR_LOCK_OWNED: AtomicBool = AtomicBool::new(false);
static DATA_DIR_LOCK_BEAT: AtomicU64 = AtomicU64::new(0);
static DATA_DIR_LOCK_WATCH: Mutex<Option<LockObserver>> = Mutex::new(None);
const LOCK_SETTLE: Duration = Duration::from_millis(300);

fn apply_lock_outcome(outcome: LockOutcome) {
    match outcome {
        LockOutcome::ReadOnly(host) => {
            DATA_DIR_LOCK_OWNED.store(false, Ordering::Relaxed);
            DATA_DIR_READONLY.store(true, Ordering::Relaxed);
            *DATA_DIR_LOCK_HOST.lock().unwrap_or_else(|e| e.into_inner()) = Some(host);
        }
        LockOutcome::Owned => {
            // Beats count from this claim, so the second one clears its takeover markers even when
            // an earlier ownership in this process already counted past it.
            DATA_DIR_LOCK_BEAT.store(0, Ordering::Relaxed);
            DATA_DIR_LOCK_OWNED.store(true, Ordering::Relaxed);
            DATA_DIR_READONLY.store(false, Ordering::Relaxed);
            *DATA_DIR_LOCK_HOST.lock().unwrap_or_else(|e| e.into_inner()) = None;
        }
    }
}

fn claim_with_process_state(dir: &Path) -> LockOutcome {
    let host = local_host_name();
    let me = LockMe { host: &host, pid: std::process::id(), id: lock_claim_id() };
    let now = Instant::now();
    let mut guard = DATA_DIR_LOCK_WATCH.lock().unwrap_or_else(|e| e.into_inner());
    let obs = guard.get_or_insert_with(|| LockObserver::new(now));
    claim_data_dir_lock(&data_dir_lock_path(dir), &me, obs, now, LOCK_SETTLE)
}

// Decides read-only vs. owned for dir and claims it if owned. Called at load_store() and
// after set_data_dir(). A
// foreign lock not yet watched for the whole stale limit keeps the store read-only.
pub(crate) fn acquire_data_dir_lock(dir: &Path) {
    *DATA_DIR_LOCK_WATCH.lock().unwrap_or_else(|e| e.into_inner()) = None;
    DATA_DIR_LOCK_OWNED.store(false, Ordering::Relaxed);
    // A newer store must remain untouched, including its folder lock.
    if db_schema_is_newer(&dir.join("data.db")) {
        mark_newer_database();
        return;
    }
    apply_lock_outcome(claim_with_process_state(dir));
    DATA_DIR_NEWER_DATABASE.store(false, Ordering::Relaxed);
}

// Scheduler tick. An owner reads the lock first and gives up the folder when it names
// another claim (after a long sleep or clock skew), never erasing the taker's lock. A
// read-only process never writes while the owner is alive and takes over once the lock has
// stood still for the stale limit. On that takeover the lock is ours, but the store in memory is
// still the one loaded before the old owner's last changes, so the read-only flag stays up until
// reload_after_takeover() has replaced the store; a reload that failed is asked for again.
pub(crate) fn refresh_data_dir_lock(dir: &Path) -> LockTick {
    let before = lock_view();
    if tick_data_dir_lock(dir) {
        LockTick::Takeover
    } else if lock_view() != before {
        LockTick::Changed
    } else {
        LockTick::Unchanged
    }
}

#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub(crate) enum LockTick {
    Unchanged,
    // Read-only now, or another owner than before: the windows have to say so.
    Changed,
    // The folder is ours and its store has to be read again.
    Takeover,
}

// What the read-only banner shows.
fn lock_view() -> (bool, bool, Option<String>) {
    let host = DATA_DIR_LOCK_HOST.lock().unwrap_or_else(|e| e.into_inner()).clone();
    (DATA_DIR_READONLY.load(Ordering::Relaxed), newer_database(), host)
}

fn tick_data_dir_lock(dir: &Path) -> bool {
    if newer_database() {
        return false;
    }
    let path = data_dir_lock_path(dir);
    if DATA_DIR_LOCK_OWNED.load(Ordering::Relaxed) {
        let host = local_host_name();
        let me = LockMe { host: &host, pid: std::process::id(), id: lock_claim_id() };
        let beat = DATA_DIR_LOCK_BEAT.fetch_add(1, Ordering::Relaxed) + 1;
        match refresh_owned_lock(&path, &me, beat) {
            RefreshOutcome::Lost(other) => apply_lock_outcome(LockOutcome::ReadOnly(other)),
            RefreshOutcome::Kept => {
                if beat == 2 {
                    remove_takeover_markers(&path);
                }
                return DATA_DIR_READONLY.load(Ordering::Relaxed);
            }
            RefreshOutcome::Skipped => {}
        }
    } else if DATA_DIR_READONLY.load(Ordering::Relaxed) && DATA_DIR_LOCK_WATCH.lock().unwrap_or_else(|e| e.into_inner()).is_some() {
        // The machine that held the folder may have migrated the database meanwhile. A newer
        // store is never claimed, so no lock naming this process is left behind to keep that
        // machine read-only.
        if db_schema_is_newer(&dir.join("data.db")) {
            mark_newer_database();
            return false;
        }
        match claim_with_process_state(dir) {
            LockOutcome::Owned => {
                DATA_DIR_LOCK_BEAT.store(0, Ordering::Relaxed);
                DATA_DIR_LOCK_OWNED.store(true, Ordering::Relaxed);
                return true;
            }
            other => apply_lock_outcome(other),
        }
    }
    false
}

// Second half of a takeover: reads the folder again, replaces the stale store and its row
// bookkeeping, and tells every window to refetch and drop the read-only banner. load_store()
// re-resolves the lock, which names this process by now, so it is also what clears the
// read-only flag. Should the claim not hold after all, or the database not open just now, the
// flag stays and the next tick tries again.
pub(crate) fn reload_after_takeover(app: &AppHandle) {
    if !swap_after_takeover(&app.state::<Db>(), || load_store(app)) {
        return;
    }
    crate::search_index::warm_up_in_background(app);
    crate::apply_capture_tools_state(app);
    refresh_after_store_swap(app);
    let _ = app.emit("data-dir-lock-changed", ());
}

// What has to follow whenever the live store was replaced or changed behind the windows' back
// (takeover reload, CLI command): the grid refetches, and the armed hotkeys, the tray, the float
// buttons and their theme and language re-read the new prompts and settings. Without it they keep
// serving the old texts and the next layout write saves from a stale view.
pub(crate) fn refresh_after_store_swap(app: &AppHandle) {
    let _ = app.emit_to("main", "store-synced", StoreSyncRefresh::FULL);
    crate::rearm_hotkeys(app);
    crate::rebuild_tray(app);
    crate::sync_float_windows(app);
    crate::notify_float_settings(app);
    // The float buttons read their own prompt again: its name, text and picture may have changed.
    let _ = app.emit("prompts-reloaded", ());
}

// Replaces the live store with what `build` reads. The build runs BEFORE the store lock is
// taken: its startup sweeps (trash retention, orphan attachment files) look at the live store
// themselves, and the std mutex is not reentrant, so building under the guard froze the app.
// Only the swap itself is under the lock. Every save stays refused from before the build until
// after the swap: the build resolves the folder lock (which lifts the read-only flag) while the
// live store is still the stale one, and a save from it in that gap would write old data over the
// other machine's newest changes. The refusal is raised before the read-only flag can drop and
// released by a drop guard, so a failing or panicking build cannot leave saves blocked for good.
pub(crate) fn swap_in_fresh_store(db: &Db, build: impl FnOnce() -> Store) {
    let _refuse_saves = ReloadSaveBlock::raise();
    let fresh = build();
    put_fresh_store(db, fresh);
}

// The swap of a takeover. A sync client or a virus scanner may hold the database at that moment:
// the store in memory then stays, readable and read-only as before. False in that case.
pub(crate) fn swap_after_takeover(db: &Db, build: impl FnOnce() -> Store) -> bool {
    let _refuse_saves = ReloadSaveBlock::raise();
    let host = DATA_DIR_LOCK_HOST.lock().unwrap_or_else(|e| e.into_inner()).clone();
    let fresh = build();
    if is_unavailable_store(&fresh) {
        DATA_DIR_READONLY.store(true, Ordering::Relaxed);
        let mut shown = DATA_DIR_LOCK_HOST.lock().unwrap_or_else(|e| e.into_inner());
        if shown.is_none() {
            *shown = host;
        }
        return false;
    }
    put_fresh_store(db, fresh);
    true
}

fn put_fresh_store(db: &Db, fresh: Store) {
    let mut store = db.lock().unwrap_or_else(|e| e.into_inner());
    crate::vault::end_session_if_vault_changed(&store.settings, &fresh.settings);
    *store = fresh;
    crate::store::mirror_minimize_to_tray(&store.settings);
}

// How many hold saves back while another library replaces the store in memory; the write gates
// below refuse everything until the last one is done.
static STORE_RELOADING: AtomicUsize = AtomicUsize::new(0);

pub(crate) struct ReloadSaveBlock;
impl ReloadSaveBlock {
    pub(crate) fn raise() -> Self {
        STORE_RELOADING.fetch_add(1, Ordering::SeqCst);
        Self
    }
}
impl Drop for ReloadSaveBlock {
    fn drop(&mut self) {
        STORE_RELOADING.fetch_sub(1, Ordering::SeqCst);
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct DataDirLockStatus {
    pub(crate) read_only: bool,
    pub(crate) other_host: Option<String>,
    pub(crate) newer_database: bool,
    // The custom data folder the app could not reach at startup, so this session runs on
    // the default folder.
    pub(crate) unreachable_dir: Option<String>,
}

// Polled once at startup to fill the persistent read-only banner before the first render.
#[tauri::command]
pub(crate) fn data_dir_lock_status() -> DataDirLockStatus {
    DataDirLockStatus {
        read_only: DATA_DIR_READONLY.load(Ordering::Relaxed),
        other_host: DATA_DIR_LOCK_HOST.lock().unwrap_or_else(|e| e.into_inner()).clone(),
        newer_database: newer_database(),
        unreachable_dir: unreachable_data_dir(),
    }
}

// The same gate without the refusal event, for background jobs that would otherwise raise the
// toast on every round.
pub(crate) fn data_dir_write_blocked_quiet() -> bool {
    DEMO_TRANSITION_LOCKED.load(Ordering::Relaxed)
        || DATA_MOVE_IN_PROGRESS.load(Ordering::SeqCst)
        || STORE_RELOADING.load(Ordering::SeqCst) > 0
        || DATA_DIR_READONLY.load(Ordering::Relaxed)
}

// The single choke point for save_prompts, save_prompts_and_trash, save_trash and
// write_settings_outcome: a real refusal that emits the same event with the same host name,
// whichever action triggered it.
pub(crate) fn data_dir_write_blocked(app: &AppHandle) -> bool {
    // No event here: the window is already on its way down for app.restart().
    if DEMO_TRANSITION_LOCKED.load(Ordering::Relaxed) || DATA_MOVE_IN_PROGRESS.load(Ordering::SeqCst) {
        return true;
    }
    // The store is being replaced after a takeover: a save now would come from the stale copy.
    // Over within moments, so no read-only event.
    if STORE_RELOADING.load(Ordering::SeqCst) > 0 {
        return true;
    }
    if !DATA_DIR_READONLY.load(Ordering::Relaxed) {
        return false;
    }
    let host = DATA_DIR_LOCK_HOST.lock().unwrap_or_else(|e| e.into_inner()).clone();
    let _ = app.emit("data-dir-readonly-write-blocked", (host, newer_database()));
    true
}

// Known synchronised-folder conventions: the environment variable a client publishes (more
// reliable than a folder name a tenant can rename), then the folder name. Returns the
// provider's display name, or None for a local folder.
pub(crate) fn sync_folder_hint(path: &Path) -> Option<&'static str> {
    let lower = path.to_string_lossy().to_lowercase();
    for var in ["OneDriveCommercial", "OneDriveConsumer", "OneDrive"] {
        if let Some(root) = std::env::var_os(var) {
            let root_lower = root.to_string_lossy().to_lowercase();
            if !root_lower.is_empty() && lower.starts_with(&root_lower) {
                return Some("OneDrive");
            }
        }
    }
    const MARKERS: &[(&str, &str)] = &[
        ("onedrive", "OneDrive"),
        ("dropbox", "Dropbox"),
        ("google drive", "Google Drive"),
        ("googledrive", "Google Drive"),
        ("icloud drive", "iCloud Drive"),
        ("icloud", "iCloud Drive"),
        ("nextcloud", "Nextcloud"),
    ];
    MARKERS.iter().find(|(marker, _)| lower.contains(marker)).map(|(_, name)| *name)
}

// Used when picking a new data folder (before set_data_dir commits) and at startup against
// the folder in use.
#[tauri::command]
pub(crate) fn path_sync_folder_hint(path: String) -> Option<String> {
    sync_folder_hint(Path::new(&path)).map(str::to_string)
}

#[tauri::command(async)]
pub(crate) fn current_data_dir_sync_hint(app: AppHandle) -> Option<String> {
    sync_folder_hint(&data_dir(&app)).map(str::to_string)
}
