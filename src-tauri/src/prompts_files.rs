use super::*;

// "Store files" opt-in flag (off by default).
pub(crate) fn store_files_enabled(store: &Store) -> bool {
    store.settings.ui_flags.get("storeFiles").copied().unwrap_or(false)
}

// Staged copies that are on disk (or about to be) but not yet referenced by any
// prompt in the store. sweep_orphan_files treats them as referenced.
pub(crate) static PENDING_ATTACHMENTS: Mutex<Option<std::collections::HashSet<String>>> = Mutex::new(None);

// The one way two spellings of a Windows path are compared: extended-length prefix dropped,
// forward slashes turned into backslashes, case folded.
pub(crate) fn fold_path(path: &str) -> String {
    path.trim_start_matches(r"\\?\").replace('/', "\\").to_lowercase()
}

// Whether a path sits inside a folder, judged the way Windows does: case and slash spelling
// never matter, and "files-old" is not inside "files".
pub(crate) fn path_is_inside(path: &str, dir: &std::path::Path) -> bool {
    let mut base = fold_path(&dir.to_string_lossy());
    if !base.ends_with('\\') {
        base.push('\\');
    }
    fold_path(path).starts_with(&base)
}

pub(crate) fn pending_key(path: &str) -> String {
    fold_path(path)
}

pub(crate) fn pending_attachments_contain(path: &str) -> bool {
    let guard = PENDING_ATTACHMENTS.lock().unwrap_or_else(|e| e.into_inner());
    guard.as_ref().is_some_and(|s| s.contains(&pending_key(path)))
}

// Adds and updates that have started and not ended yet, whether or not they staged a copy.
static RUNNING_SAVES: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

pub(crate) struct SaveRunning;

impl SaveRunning {
    pub(crate) fn begin() -> Self {
        RUNNING_SAVES.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        SaveRunning
    }
}

impl Drop for SaveRunning {
    fn drop(&mut self) {
        RUNNING_SAVES.fetch_sub(1, std::sync::atomic::Ordering::SeqCst);
    }
}

pub(crate) fn prompt_save_running() -> bool {
    RUNNING_SAVES.load(std::sync::atomic::Ordering::SeqCst) > 0
}

// Owns the copies one add/update made before the store lock. While alive they are
// "pending" (never swept). Dropped: pending entries are released, and unless
// `commit` ran, the copies are removed again (validation failure, vanished id).
pub(crate) struct StagedCopies {
    pub(crate) paths: Vec<String>,
    pub(crate) committed: bool,
    // A copy that was asked for could not be made; the window is told after the save.
    pub(crate) copy_failed: bool,
}

impl StagedCopies {
    pub(crate) fn new() -> Self {
        StagedCopies { paths: Vec::new(), committed: false, copy_failed: false }
    }
    pub(crate) fn commit(&mut self) {
        self.committed = true;
    }
    pub(crate) fn stage(&mut self, files_dir: &std::path::Path, path: &str) -> String {
        store_attached_file_in(files_dir, path, Some(self))
    }
}

impl Drop for StagedCopies {
    fn drop(&mut self) {
        // While unwinding, the in-memory prompt may already point at the staged path;
        // keep the file and let a later sweep collect a true orphan.
        if !self.committed && !std::thread::panicking() {
            for p in &self.paths {
                log_err("prompts_files remove file p", fs::remove_file(p));
            }
        }
        let mut guard = PENDING_ATTACHMENTS.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(set) = guard.as_mut() {
            for p in &self.paths {
                set.remove(&pending_key(p));
            }
        }
    }
}

// The original path stays in use, so the reference survives; the failure is logged and remembered.
fn keep_original(path: &str, staged: Option<&mut StagedCopies>, error: std::io::Error) -> String {
    log_err::<()>("prompts_files copy attachment", Err(error));
    if let Some(st) = staged {
        st.copy_failed = true;
    }
    path.to_string()
}

// Copy an attached file into <data>/files so the prompt keeps working even if the
// original is moved or deleted. Returns the stored path, or the original unchanged
// on any problem or if it is already inside the store (never loses the reference).
pub(crate) fn store_attached_file_in(files_dir: &std::path::Path, path: &str, mut staged: Option<&mut StagedCopies>) -> String {
    if path.is_empty() {
        return String::new();
    }
    let src = std::path::Path::new(path);
    if path_is_inside(path, files_dir) || !src.is_file() {
        return path.to_string();
    }
    if let Err(e) = fs::create_dir_all(files_dir) {
        return keep_original(path, staged, e);
    }
    let name = src
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_else(|| "file".to_string());
    let dest = files_dir.join(format!("{}_{}", gen_id(), name));
    let dest_str = dest.to_string_lossy().to_string();
    // Registered BEFORE the copy so a sweep can never see the file unprotected.
    if let Some(st) = staged.as_deref_mut() {
        PENDING_ATTACHMENTS
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get_or_insert_with(Default::default)
            .insert(pending_key(&dest_str));
        st.paths.push(dest_str.clone());
    }
    match fs::copy(src, &dest) {
        Ok(_) => dest_str,
        Err(e) => {
            log_err("prompts_files remove file dest", fs::remove_file(&dest));
            keep_original(path, staged, e)
        }
    }
}

// Remove copies in <data>/files that no prompt references any more. Gated by the
// cleanupFiles flag (default on) and only touches files in our own store folder. Split into
// a cheap in-memory step (the referenced set, computed under the store lock) and this slow
// filesystem sweep, which must run after the lock is released so a large attachments folder
// cannot freeze other windows. Callers build the set with orphan_cleanup_enabled +
// orphan_referenced_set inside their locked block, then call this once the lock is dropped.
pub(crate) fn sweep_orphan_files(app: &AppHandle, referenced: &std::collections::HashSet<String>) {
    sweep_files(app, referenced, true);
}

// The data wipe: every attachment goes, retained snapshots or not.
pub(crate) fn sweep_all_files(app: &AppHandle) {
    sweep_files(app, &std::collections::HashSet::new(), false);
}

fn sweep_files(app: &AppHandle, referenced: &std::collections::HashSet<String>, keep_for_snapshots: bool) {
    let data = data_dir(app);
    let live_now = || {
        app.try_state::<Db>().map(|state| {
            let store = lock(&state);
            orphan_referenced_set(&store)
        })
    };
    if !keep_for_snapshots {
        sweep_orphan_files_in(&data.join("files"), referenced, live_now, SnapshotRefs::default);
        return;
    }
    // With unreadable settings the stored choice of the backup folder is unknown.
    let chosen = (!SETTINGS_LOCKED.load(Ordering::Relaxed)).then(backup_dir_choice);
    sweep_attachments_in(&data, chosen.as_deref(), referenced, live_now);
}

// The sweep that spares what the retained snapshots name. `chosen` is the backup folder from
// the settings, None while they cannot be read.
pub(crate) fn sweep_attachments_in(
    data: &std::path::Path,
    chosen: Option<&str>,
    referenced: &std::collections::HashSet<String>,
    live_now: impl FnOnce() -> Option<std::collections::HashSet<String>>,
) {
    sweep_orphan_files_in(&data.join("files"), referenced, live_now, || retained_snapshot_refs(data, chosen));
}

// Backup snapshots hold data.db only, so a file a retained snapshot references is not an orphan
// (a restore would bring back dead attachments); it is swept once that snapshot is gone. If a
// snapshot cannot be read, files older than it stay; if a whole backup folder cannot, all of
// them stay. Snapshots are read after the candidates are known and before the short store lock
// of the live check, never under it.
pub(crate) fn sweep_orphan_files_in(
    files_dir: &std::path::Path,
    referenced: &std::collections::HashSet<String>,
    live_now: impl FnOnce() -> Option<std::collections::HashSet<String>>,
    snapshots: impl FnOnce() -> SnapshotRefs,
) {
    let entries = match fs::read_dir(files_dir) {
        Ok(e) => e,
        Err(_) => return, // no store folder yet -> nothing to clean
    };
    // Compare case-insensitively with normalized separators (Windows) so a still
    // referenced file is never mistaken for an orphan and deleted.
    let norm = pending_key;
    let mut candidates: Vec<std::path::PathBuf> = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        if !is_attachment_copy_name(&entry.file_name().to_string_lossy()) {
            continue;
        }
        if path.is_file() && !referenced.contains(&norm(&path.to_string_lossy())) && !pending_attachments_contain(&path.to_string_lossy()) {
            candidates.push(path);
        }
    }
    if candidates.is_empty() {
        return;
    }
    let snap = snapshots();
    if snap.all_unknown {
        return;
    }
    // referenced is a snapshot from before the lock was released, and add/update copy a new
    // attachment into this folder before its prompt is in the store (StagedCopies registers
    // those as pending). Re-check every candidate against the store's current state and the
    // pending set right before deleting: one more in-memory HashSet build, no filesystem work
    // under the lock.
    let Some(live) = live_now() else { return };
    for path in candidates {
        let key = norm(&path.to_string_lossy());
        if live.contains(&key) || snap.files.contains(&key) || pending_attachments_contain(&path.to_string_lossy()) {
            continue;
        }
        if let Some(cut) = snap.unreadable_after {
            // The earlier of created/modified: a copy keeps its source's modified time.
            let meta = fs::metadata(&path).ok();
            let born = meta.as_ref().and_then(|m| [m.created().ok(), m.modified().ok()].into_iter().flatten().min());
            if born.is_none_or(|t| t < cut) {
                continue;
            }
        }
        log_err("prompts_files remove file path", fs::remove_file(&path));
    }
}

pub(crate) fn orphan_cleanup_enabled(store: &Store) -> bool {
    store.settings.ui_flags.get("cleanupFiles").copied().unwrap_or(true)
}
