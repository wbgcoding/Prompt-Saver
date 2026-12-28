// Where the snapshots of this library lie and which ones are its own. A backup folder may be shared
// (two computers on one NAS folder, an installed and a portable copy), so every snapshot carries the
// id of the library it was made from. Schedule, retention and moving count the own ones only.
use super::*;

pub(crate) const BACKUP_OWNER_FILE: &str = "owner.txt";
const OWNER_META: &str = "backup_owner";
// Folders that still hold own snapshots after a change of the backup folder: a JSON object, path to
// the time (seconds) it was listed or last reached.
const EARLIER_META: &str = "backup_dirs_earlier";
// An earlier folder nobody could reach for this long is given up: a drive lost for good must not
// keep the attachment clean-up waiting for ever.
const EARLIER_GIVE_UP_SECS: i64 = 180 * 86_400;

fn meta_read(conn: &Connection, key: &str) -> Option<String> {
    conn.query_row("SELECT value FROM meta WHERE key = ?1", params![key], |r| r.get(0)).ok()
}

// The library's id, None while it never made a snapshot with one.
pub(crate) fn backup_owner_id(data: &Path) -> Option<String> {
    let conn = open_db_readonly(&data.join("data.db")).ok()?;
    meta_read(&conn, OWNER_META).filter(|id| !id.is_empty())
}

pub(crate) fn ensure_backup_owner_id(data: &Path) -> Option<String> {
    if let Some(id) = backup_owner_id(data) {
        return Some(id);
    }
    let conn = db_conn_at(data)?;
    // A second process (the command line) may do the same: the first id wins for both.
    if let Err(e) = conn.execute("INSERT OR IGNORE INTO meta(key, value) VALUES(?1, ?2)", params![OWNER_META, random_library_id()]) {
        append_crash_log(&format!("backups_places owner: {e}"));
    }
    meta_read(&conn, OWNER_META)
}

fn random_library_id() -> String {
    let mut raw = [0u8; 16];
    os_random(&mut raw);
    raw.iter().map(|b| format!("{b:02x}")).collect()
}

#[derive(Debug, PartialEq)]
pub(crate) enum SnapshotOwner {
    Own,
    Foreign,
    // A mark is there but cannot be read just now (a placeholder while offline, a flaky share).
    Unknown,
}

// Whose snapshot it is. One without a mark comes from an older version and counts as own.
pub(crate) fn snapshot_owner(folder: &Path, owner: Option<&str>) -> SnapshotOwner {
    match fs::read_to_string(folder.join(BACKUP_OWNER_FILE)) {
        Ok(mark) if Some(mark.trim()) == owner => SnapshotOwner::Own,
        Ok(_) => SnapshotOwner::Foreign,
        Err(e) if folder_is_missing(&e) => SnapshotOwner::Own,
        Err(_) => SnapshotOwner::Unknown,
    }
}

// Certainly this library's: what may be counted, moved or thinned.
pub(crate) fn is_own_snapshot(folder: &Path, owner: Option<&str>) -> bool {
    snapshot_owner(folder, owner) == SnapshotOwner::Own
}

pub(crate) fn mark_snapshot(folder: &Path, owner: Option<&str>) {
    if let Some(owner) = owner {
        log_err("backups_places mark", fs::write(folder.join(BACKUP_OWNER_FILE), owner));
    }
}

// An adopted library is a second one from here on: it gets an id of its own.
pub(crate) fn forget_backup_owner(data: &Path) {
    if let Some(conn) = db_conn_at(data) {
        if let Err(e) = conn.execute("DELETE FROM meta WHERE key IN (?1, ?2)", params![OWNER_META, EARLIER_META]) {
            append_crash_log(&format!("backups_places new history: {e}"));
        }
    }
}

// The snapshots copied along belong to the adopted library.
pub(crate) fn claim_copied_snapshots(backups: &Path) {
    for entry in fs::read_dir(backups).into_iter().flatten().flatten().filter(is_snapshot_dir) {
        let mark = entry.path().join(BACKUP_OWNER_FILE);
        if mark.is_file() {
            log_err("backups_places unmark", fs::remove_file(mark));
        }
    }
}

// A restore puts another database in place; whose snapshots are whose stays as it is here.
pub(crate) fn keep_backup_places(local: Option<&Connection>, staged: &Connection) -> rusqlite::Result<()> {
    for key in [OWNER_META, EARLIER_META] {
        match local.and_then(|conn| meta_read(conn, key)) {
            Some(value) => staged.execute("INSERT OR REPLACE INTO meta(key, value) VALUES(?1, ?2)", params![key, value])?,
            None => staged.execute("DELETE FROM meta WHERE key = ?1", params![key])?,
        };
    }
    Ok(())
}

fn read_earlier(data: &Path) -> std::collections::BTreeMap<String, i64> {
    let Ok(conn) = open_db_readonly(&data.join("data.db")) else { return Default::default() };
    meta_read(&conn, EARLIER_META).and_then(|text| serde_json::from_str(&text).ok()).unwrap_or_default()
}

pub(crate) fn earlier_backup_dirs(data: &Path) -> Vec<PathBuf> {
    read_earlier(data).into_keys().map(PathBuf::from).collect()
}

// Adds or drops one folder of that list. False when it could not be saved.
pub(crate) fn set_earlier_backup_dir(data: &Path, dir: &Path, listed: bool) -> bool {
    let mut dirs = read_earlier(data);
    if dirs.keys().any(|d| path_matches_configured_dir(Path::new(d), dir)) == listed {
        return true;
    }
    if listed {
        dirs.insert(dir.to_string_lossy().into_owned(), now_secs() as i64);
    } else {
        dirs.retain(|d, _| !path_matches_configured_dir(Path::new(d), dir));
    }
    write_earlier(data, &dirs)
}

// A folder in reach that keeps snapshots behind starts its waiting time again. Written once a
// day at most, not on every round.
fn renew_earlier_backup_dir(data: &Path, key: &str) {
    let mut dirs = read_earlier(data);
    let now = now_secs() as i64;
    let Some(since) = dirs.get_mut(key).filter(|since| now - **since > 86_400) else { return };
    *since = now;
    if !write_earlier(data, &dirs) {
        append_crash_log("backups_places renew: not saved");
    }
}

fn write_earlier(data: &Path, dirs: &std::collections::BTreeMap<String, i64>) -> bool {
    let Ok(json) = serde_json::to_string(dirs) else { return false };
    db_conn_at(data).is_some_and(|conn| {
        conn.execute("INSERT OR REPLACE INTO meta(key, value) VALUES(?1, ?2)", params![EARLIER_META, json]).is_ok()
    })
}

// One mover at a time: the change of the folder, the start and the schedule may all want to.
static MOVING: Mutex<()> = Mutex::new(());

// Holds off a move while the folders are read (a snapshot on its way could be missed in both), or
// waits for such a read before moving. None while a long move is running.
pub(crate) fn snapshots_still() -> Option<std::sync::MutexGuard<'static, ()>> {
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(2);
    loop {
        match MOVING.try_lock() {
            Ok(guard) => return Some(guard),
            Err(std::sync::TryLockError::Poisoned(e)) => return Some(e.into_inner()),
            Err(_) if std::time::Instant::now() >= deadline => return None,
            Err(_) => std::thread::sleep(std::time::Duration::from_millis(20)),
        }
    }
}

// The move of a folder change: listed first, so a quit in the middle is finished by the next start.
pub(crate) fn move_snapshots_listed(data: &Path, old: &Path, new: &Path) -> SnapshotMove {
    let _one = MOVING.lock().unwrap_or_else(|e| e.into_inner());
    let out = move_snapshots(old, new, backup_owner_id(data).as_deref());
    if out.left == 0 {
        set_earlier_backup_dir(data, old, false);
    }
    out
}

// Brings own snapshots that lie elsewhere into `current`: what an interrupted or refused move left,
// and what was made in the data folder while the chosen folder was out of reach. A folder out of
// reach stays on the list.
pub(crate) fn gather_snapshots(data: &Path, current: &Path) {
    let Some(_one) = snapshots_still() else { return };
    let own = data.join("backups");
    let owner = backup_owner_id(data);
    if !path_matches_configured_dir(current, &own) && own.is_dir() {
        move_snapshots(&own, current, owner.as_deref());
    }
    for (key, since) in read_earlier(data) {
        let dir = PathBuf::from(&key);
        if !dir.is_dir() {
            if now_secs() as i64 - since > EARLIER_GIVE_UP_SECS {
                set_earlier_backup_dir(data, &dir, false);
            }
            continue;
        }
        let left = if path_matches_configured_dir(&dir, current) { 0 } else { move_snapshots(&dir, current, owner.as_deref()).left };
        if left == 0 {
            set_earlier_backup_dir(data, &dir, false);
        } else {
            renew_earlier_backup_dir(data, &key);
        }
    }
}

// The chosen folder while it is out of reach; the snapshots go to the data folder meanwhile.
pub(crate) fn unreachable_backup_dir(data: &Path, chosen: &str) -> Option<String> {
    let chosen = chosen.trim();
    let current = resolve_backups_dir(data, chosen);
    let away = !chosen.is_empty() && !path_matches_configured_dir(Path::new(chosen), &current);
    away.then(|| chosen.to_string())
}

#[derive(Debug, PartialEq)]
pub(crate) enum SnapshotProbe {
    None,
    Packed(PathBuf),
    // Being written, or not readable just now: what it names is unknown.
    Unknown,
}

// The "network not found" codes of a dropped share read as NotFound, so `try_exists` answers "no"
// for them: only what is certainly not there counts as missing.
pub(crate) fn presence_from<T>(asked: std::io::Result<T>) -> std::io::Result<bool> {
    match asked {
        Ok(_) => Ok(true),
        Err(e) if folder_is_missing(&e) => Ok(false),
        Err(e) => Err(e),
    }
}

pub(crate) fn snapshot_file_exists(path: &Path) -> std::io::Result<bool> {
    presence_from(fs::metadata(path))
}

// What the attachment clean-up may take a folder in the backup folder for. `exists` answers with an
// error when the place cannot be asked (a share that dropped), which is not the same as "no file".
pub(crate) fn probe_snapshot(folder: &Path, exists: &dyn Fn(&Path) -> std::io::Result<bool>) -> SnapshotProbe {
    let name = folder.file_name().unwrap_or_default().to_string_lossy();
    let ours = valid_backup_name(&name) && stamp_secs(&name).is_some();
    for file in [BACKUP_DB_GZ, "data.db"] {
        let path = folder.join(file);
        match exists(&path) {
            Ok(true) => return SnapshotProbe::Packed(path),
            Ok(false) => {}
            Err(_) if ours => return SnapshotProbe::Unknown,
            Err(_) => return SnapshotProbe::None,
        }
    }
    if ours && !matches!(exists(&folder.join("data.db.tmp")), Ok(false)) {
        return SnapshotProbe::Unknown;
    }
    SnapshotProbe::None
}

// The stamps of this library's own snapshots in `dir`.
pub(crate) fn own_snapshot_stamps(dir: &Path, owner: Option<&str>) -> Vec<i64> {
    let entries = fs::read_dir(dir).into_iter().flatten().flatten().filter(is_snapshot_dir);
    entries.filter(|e| is_own_snapshot(&e.path(), owner)).filter_map(|e| stamp_secs(&e.file_name().to_string_lossy())).collect()
}
