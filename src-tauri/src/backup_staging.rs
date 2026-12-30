use super::*;

// The first half of a backup: the point-in-time copy, taken in the data folder while the store is
// locked, and the snapshot folder it is packed into once the lock is free again.

// The raw copy of a running backup beside the live store, followed by an id.
pub(crate) const STAGED_BACKUP_PREFIX: &str = "data.db.backing-up";

// The data folders a backup is under way for, one entry each.
static PENDING_BACKUPS: Mutex<Vec<PathBuf>> = Mutex::new(Vec::new());

fn pending_backups() -> std::sync::MutexGuard<'static, Vec<PathBuf>> {
    PENDING_BACKUPS.lock().unwrap_or_else(|e| e.into_inner())
}

// Whether a copy of this data folder's store has been taken that is not a finished snapshot yet.
pub(crate) fn backup_pending(dir: &Path) -> bool {
    pending_backups().iter().any(|d| d == dir)
}

// Counts as pending from before the copy starts until it is dropped, however the backup ends.
struct PendingMark(PathBuf);

impl PendingMark {
    fn new(dir: &Path) -> Self {
        pending_backups().push(dir.to_path_buf());
        PendingMark(dir.to_path_buf())
    }
}

impl Drop for PendingMark {
    fn drop(&mut self) {
        let mut dirs = pending_backups();
        if let Some(at) = dirs.iter().position(|d| *d == self.0) {
            dirs.swap_remove(at);
        }
    }
}

// The vacuumed, still unpacked copy. Dropping it removes the file.
pub(crate) struct PendingBackup {
    // The moment of the copy, which names the snapshot.
    pub(crate) stamp: String,
    pub(crate) tmp: PathBuf,
    owner: Option<String>,
    _mark: PendingMark,
}

impl Drop for PendingBackup {
    fn drop(&mut self) {
        log_err("backups remove file tmp", fs::remove_file(&self.tmp));
    }
}

// Phase one: take the point-in-time copy (VACUUM INTO reads one consistent state). Callers hold
// the store lock across this so no write lands mid-copy, so it touches the data folder only: a
// backup folder on a slow network drive must not keep the whole app waiting for the lock.
pub(crate) fn backup_snapshot(dir: &Path) -> Result<PendingBackup, String> {
    let src = dir.join("data.db");
    if !src.exists() {
        return Err("no-store".into());
    }
    // restore_backup refuses to inflate a snapshot past MAX_INFLATED (a defense against a hostile
    // crafted .gz). Without this check a store that grew past that ceiling would back up fine and
    // only reveal it can never be restored the day it is needed. Checked on the uncompressed size
    // (gzip only shrinks it). A cheap early exit only: data.db alone can under-report content in
    // an uncheckpointed data.db-wal, so the post-VACUUM check below is what gates the backup.
    if let Ok(meta) = fs::metadata(&src) {
        if too_large_to_restore(meta.len()) {
            return Err("store-too-large-for-backup".into());
        }
    }
    let pending = PendingBackup {
        stamp: local_stamp(),
        tmp: dir.join(format!("{STAGED_BACKUP_PREFIX}-{}", gen_id())),
        owner: ensure_backup_owner_id(dir),
        _mark: PendingMark::new(dir),
    };
    vacuum_and_check_size(&src, &pending.tmp)?;
    Ok(pending)
}

// Two snapshots inside the same second (two quick manual backups, or the hour a DST fallback
// repeats) must not share a folder: create_dir_all would reuse it and silently overwrite the
// earlier snapshot. create_dir fails on an existing directory, so claiming the name is the
// check, with no race. stamp_secs() reads only the first three time fields, so the suffix
// leaves the snapshot's age intact for rotation and the GFS tiers.
pub(crate) fn claim_backup_folder(pending: &PendingBackup, root: &Path) -> Result<(String, PathBuf), String> {
    fs::create_dir_all(root).map_err(|e| e.to_string())?;
    let mut name = pending.stamp.clone();
    let mut folder = root.join(&name);
    let mut n = 2;
    loop {
        match fs::create_dir(&folder) {
            Ok(()) => break,
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
                if n > 99 {
                    return Err("backup-name-taken".into());
                }
                name = format!("{}-{n}", pending.stamp);
                folder = root.join(&name);
                n += 1;
            }
            Err(e) => return Err(e.to_string()),
        }
    }
    mark_snapshot(&folder, pending.owner.as_deref());
    Ok((name, folder))
}
