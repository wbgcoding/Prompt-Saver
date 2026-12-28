use super::*;

// ---- Automatic backups & restore ----
// Name + size/kind, so the expanded backup list can show a real per-prompt row. `kind` reuses
// prompt_stat_type()'s categories (text/image/video/pdf/file) as one shared classifier.
#[derive(Serialize, Deserialize)]
pub(crate) struct BackupPrompt {
    pub(crate) name: String,
    #[serde(default)]
    pub(crate) chars: usize,
    #[serde(default = "default_backup_kind")]
    pub(crate) kind: String,
}
pub(crate) fn default_backup_kind() -> String {
    "text".into()
}

// One entry in a snapshot's full content list: the fuller sibling of BackupPrompt, read on
// demand through the staged and validated file a restore uses rather than the small cached
// preview.
#[derive(Serialize)]
pub(crate) struct BackupContentItem {
    pub(crate) id: String,
    pub(crate) name: String,
    // Its most recent edit, from prompt_versions; None for a prompt only ever created (no
    // version row is written for that).
    pub(crate) date: Option<i64>,
    pub(crate) chars: usize,
    pub(crate) kind: String,
}

// The full picture of one snapshot, read on open rather than kept around: unlike
// BackupInfo's cached header numbers, it is fetched only while the content viewer for that
// row is showing.
#[derive(Serialize)]
pub(crate) struct BackupContents {
    pub(crate) entries: usize,
    pub(crate) views: usize,
    pub(crate) tags: usize,
    // The newest prompt_versions timestamp in the snapshot; None when nothing in it was ever
    // edited (promptHistory off the whole time, or untouched prompts).
    pub(crate) last_change: Option<i64>,
    // None for a snapshot made before this note existed.
    pub(crate) program_version: Option<String>,
    // Whether every row decrypted through the normal DPAPI seal. False only on the rare machine
    // where Windows refused to encrypt while the snapshot was made (see enc_str's plaintext
    // fallback); never about a password, since a local snapshot has none.
    pub(crate) encrypted: bool,
    // Prompts and trash entries this account cannot open; a restore leaves them out.
    pub(crate) unreadable: usize,
    pub(crate) items: Vec<BackupContentItem>,
    // The vault the snapshot holds (None without one); only used to fill `vault_other`.
    #[serde(skip)]
    pub(crate) vault_id: Option<String>,
    // The snapshot holds a different vault than this PC has now (a renewed vault, or another
    // PC's): restoring it brings its password, key and recovery file back.
    pub(crate) vault_other: bool,
}

#[derive(Serialize)]
pub(crate) struct BackupInfo {
    pub(crate) name: String,
    // Made by another library that uses the same backup folder.
    pub(crate) foreign: bool,
    pub(crate) size: u64,
    // How many prompts the snapshot holds. Written next to the snapshot when it is made (exact
    // and free to read back); a backup from an older build has no note, so its count is read from
    // the snapshot once.
    pub(crate) prompts: Option<usize>,
    // The prompt names, with the same "written once, cheap to read back" treatment as `prompts`.
    // The snapshot beside it has every row DPAPI-sealed, so this cache is sealed too: plaintext
    // would hand anyone copying the data folder to another Windows account the full list of
    // prompt names while the snapshot stayed unreadable.
    pub(crate) items: Vec<BackupPrompt>,
}

// Where an unpacked copy of a snapshot goes while it is read: beside it, unless the data folder
// is one this instance may not write to (another machine owns it), then the local temp folder,
// so a read-only view never leaves a file in a folder that is not ours.
pub(crate) fn unpack_dir(home: &std::path::Path, blocked: bool) -> PathBuf {
    if blocked {
        std::env::temp_dir()
    } else {
        home.to_path_buf()
    }
}

pub(crate) const BACKUP_COUNT_FILE: &str = "prompts.count";
pub(crate) const BACKUP_NAMES_FILE: &str = "prompts.names.json";
// The app version that made a snapshot; missing for one made before this note existed, read
// back as "unknown" rather than guessed from the running build.
pub(crate) const BACKUP_VERSION_FILE: &str = "version.txt";

// Count the prompts in a snapshot folder: the note if there is one, otherwise the snapshot is
// unpacked to a temp file and counted (and the note written). None only when the folder
// holds no readable snapshot.
pub(crate) fn backup_prompt_count(folder: &std::path::Path) -> Option<usize> {
    if let Ok(text) = fs::read_to_string(folder.join(BACKUP_COUNT_FILE)) {
        if let Ok(n) = text.trim().parse::<usize>() {
            return Some(n);
        }
    }
    let db = backup_db_file(folder)?;
    // A name of its own per call: two lists running at once must not truncate or remove each
    // other's unpacked copy.
    let tmp = unpack_dir(folder, data_dir_write_blocked_quiet()).join(format!("count.tmp-{}", gen_id()));
    let path = if db.extension().map(|e| e == "gz").unwrap_or(false) {
        if gunzip_to(&db, &tmp).is_err() {
            log_err("backups remove file tmp", fs::remove_file(&tmp));
            return None;
        }
        tmp.clone()
    } else {
        db
    };
    let n = open_db_readonly(&path)
        .ok()
        .and_then(|c| c.query_row("SELECT COUNT(*) FROM prompts", [], |r| r.get::<_, i64>(0)).ok())
        .map(|n| n.max(0) as usize);
    log_err("backups remove file tmp", fs::remove_file(&tmp));
    // The note is a cache in the snapshot folder: not written into a folder another machine owns.
    if let (Some(n), false) = (n, data_dir_write_blocked_quiet()) {
        log_err("backups write BACKUP_COUNT_FILE", fs::write(folder.join(BACKUP_COUNT_FILE), n.to_string()));
    }
    n
}

// Total characters across a rotating prompt's entry 1 (`text`) and every variant: what the
// version history diff and the auto-advance treat as "the whole prompt".
pub(crate) fn prompt_char_count(p: &Prompt) -> usize {
    p.text.chars().count() + p.variants.iter().map(|v| v.chars().count()).sum::<usize>()
}

// Decrypt each row (the DPAPI seal `db_load` uses) and pull out name/size/kind. Best-effort:
// a row that fails to decrypt or parse is skipped rather than failing the list.
pub(crate) fn read_prompt_names(path: &std::path::Path) -> Vec<BackupPrompt> {
    let Ok(conn) = open_db_readonly(path) else { return Vec::new() };
    let _ = load_row_key(&conn);
    let Ok(mut stmt) = conn.prepare("SELECT data FROM prompts ORDER BY ord") else { return Vec::new() };
    let Ok(rows) = stmt.query_map([], |r| r.get::<_, String>(0)) else { return Vec::new() };
    rows.flatten()
        .filter_map(|data| serde_json::from_str::<Prompt>(&dec_str(&data)).ok())
        .map(|p| BackupPrompt { name: p.name.clone(), chars: prompt_char_count(&p), kind: prompt_stat_type(&p).to_string() })
        .collect()
}

// The names cache carries real prompt titles, so it is DPAPI-sealed like every row in the
// snapshot beside it. `dec_str` passes an un-prefixed value through, so a plaintext cache
// from an earlier build still reads and is re-sealed on the next write.
pub(crate) fn write_prompt_names(cache: &std::path::Path, items: &[BackupPrompt]) {
    if let Ok(json) = serde_json::to_string(items) {
        log_err("backups write cache", fs::write(cache, enc_str(&json)));
    }
}
// An older build's cache is a plain Vec<String>: try the current shape first, then fall back
// to strings with zero chars. The bool says whether the fallback fired, so the caller
// upgrades the cache file once instead of rewriting it on every read.
pub(crate) fn read_prompt_names_cache(cache: &std::path::Path) -> (Vec<BackupPrompt>, bool) {
    let Some(text) = fs::read_to_string(cache).ok().map(|raw| dec_str(&raw)) else { return (Vec::new(), false) };
    if let Ok(items) = serde_json::from_str::<Vec<BackupPrompt>>(&text) {
        return (items, false);
    }
    // Neither shape parses (sealed for another account, truncated): report no fallback, so the
    // caller leaves the file alone instead of overwriting it with an empty list.
    match serde_json::from_str::<Vec<String>>(&text) {
        Ok(names) => (
            names.into_iter().map(|name| BackupPrompt { name, chars: 0, kind: default_backup_kind() }).collect(),
            true,
        ),
        Err(_) => (Vec::new(), false),
    }
}

// Same cached-note treatment as `backup_prompt_count`: computed once (here, or at creation
// time in `do_backup`) and read back after.
pub(crate) fn backup_prompt_names(folder: &std::path::Path) -> Vec<BackupPrompt> {
    let cache = folder.join(BACKUP_NAMES_FILE);
    if cache.exists() {
        let (items, legacy) = read_prompt_names_cache(&cache);
        if legacy && !data_dir_write_blocked_quiet() {
            write_prompt_names(&cache, &items);
        }
        return items;
    }
    let Some(db) = backup_db_file(folder) else { return Vec::new() };
    let tmp = unpack_dir(folder, data_dir_write_blocked_quiet()).join(format!("names.tmp-{}", gen_id()));
    let path = if db.extension().map(|e| e == "gz").unwrap_or(false) {
        if gunzip_to(&db, &tmp).is_err() {
            log_err("backups remove file tmp", fs::remove_file(&tmp));
            return Vec::new();
        }
        tmp.clone()
    } else {
        db
    };
    let items = read_prompt_names(&path);
    log_err("backups remove file tmp", fs::remove_file(&tmp));
    // An empty list is cached only when the snapshot really holds no prompt: a failed read looks
    // the same and must not be pinned. Never into a folder another machine owns.
    if data_dir_write_blocked_quiet() {
        return items;
    }
    if !items.is_empty() || backup_prompt_count(folder) == Some(0) {
        write_prompt_names(&cache, &items);
    }
    items
}
// The snapshot folder the user chose (ui_texts "backupDir"), kept beside the store so the
// folder lookup never takes the store lock: backups run with that lock held. Refreshed by
// every store load and by set_backup_dir.
static BACKUP_DIR_CHOICE: Mutex<String> = Mutex::new(String::new());

pub(crate) fn remember_backup_dir_choice(settings: &Settings) {
    let text = settings.ui_texts.get("backupDir").cloned().unwrap_or_default();
    *BACKUP_DIR_CHOICE.lock().unwrap_or_else(|e| e.into_inner()) = text;
}

pub(crate) fn backup_dir_choice() -> String {
    BACKUP_DIR_CHOICE.lock().unwrap_or_else(|e| e.into_inner()).clone()
}

// Where snapshots live: the chosen folder while it is an existing absolute folder, otherwise
// `backups` inside the data folder. A choice that vanished (unplugged drive) falls back
// instead of failing, so backups keep being made.
pub(crate) fn resolve_backups_dir(data: &std::path::Path, chosen: &str) -> std::path::PathBuf {
    let text = chosen.trim();
    if !text.is_empty() {
        let path = std::path::Path::new(text);
        if path.is_absolute() && path.is_dir() {
            return path.to_path_buf();
        }
    }
    data.join("backups")
}

// The command line has no running app: it reads the choice from the settings it loaded.
pub(crate) fn backups_dir_for(data: &std::path::Path, settings: &Settings) -> std::path::PathBuf {
    resolve_backups_dir(data, settings.ui_texts.get("backupDir").map(String::as_str).unwrap_or(""))
}

pub(crate) fn backups_dir(app: &AppHandle) -> std::path::PathBuf {
    resolve_backups_dir(&data_dir(app), &backup_dir_choice())
}

// The drive (letter, or server and share) a path sits on, lower-cased; None for a form that
// names neither.
fn drive_key(path: &std::path::Path) -> Option<String> {
    let text = path.to_string_lossy().replace('/', "\\");
    let text = text.strip_prefix("\\\\?\\").unwrap_or(&text);
    let bytes = text.as_bytes();
    if bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':' {
        return Some(text[..2].to_lowercase());
    }
    let rest = text.strip_prefix("\\\\")?;
    let mut parts = rest.split('\\').filter(|p| !p.is_empty());
    let host = parts.next()?;
    let share = parts.next().unwrap_or("");
    Some(format!("\\\\{host}\\{share}").to_lowercase())
}

// True when both folders are on one drive, where a drive failure takes the data and its
// snapshots together.
pub(crate) fn same_drive(a: &std::path::Path, b: &std::path::Path) -> bool {
    matches!((drive_key(a), drive_key(b)), (Some(x), Some(y)) if x == y)
}

// A snapshot folder is never moved into itself: the new folder must not be the old one or
// lie inside it.
pub(crate) fn backup_dir_change_allowed(old: &std::path::Path, new: &std::path::Path) -> bool {
    !path_is_inside_dir(new, old)
}

#[derive(Serialize, Default, Debug, PartialEq)]
pub(crate) struct SnapshotMove {
    pub(crate) moved: usize,
    pub(crate) left: usize,
}

// Only a folder that is certainly not there holds nothing: a dropped share answers with a
// "network not found" code, which reads as NotFound too.
pub(crate) fn folder_is_missing(e: &std::io::Error) -> bool {
    e.kind() == std::io::ErrorKind::NotFound && !matches!(e.raw_os_error(), Some(53 | 67))
}

// A copy into the new folder that a quit cut off: no database there yet, no writer at work, and
// nothing in it that this snapshot does not bring. Any doubt says no.
fn is_cut_off_copy(src: &std::path::Path, dest: &std::path::Path, owner: Option<&str>) -> bool {
    let databases = [BACKUP_DB_GZ, "data.db", "data.db.tmp"];
    let unfinished = databases.iter().all(|f| matches!(snapshot_file_exists(&dest.join(f)), Ok(false)));
    let Ok(mut entries) = fs::read_dir(dest) else { return false };
    unfinished
        && snapshot_owner(dest, owner) == SnapshotOwner::Own
        && entries.all(|entry| {
            entry.is_ok_and(|e| {
                let name = e.file_name().to_string_lossy().into_owned();
                // The listing may show a database the query above could not see.
                !databases.contains(&name.as_str()) && src.join(name.strip_suffix(".copying").unwrap_or(&name)).is_file()
            })
        })
}

// Carries every snapshot folder of `old` into `new`. A rename, or a copy then delete when the
// drives differ. A snapshot whose name already exists in `new` stays in `old` untouched (unless
// that is the cut-off copy of an earlier try, which is taken up again), as does one that could
// not be copied; nothing else in `old` is touched. Only the snapshots of the
// library `owner` go along, and one still being packed counts as left: the next round fetches it.
// So does whatever cannot be read, the old folder itself included: it may hold snapshots.
pub(crate) fn move_snapshots(old: &std::path::Path, new: &std::path::Path, owner: Option<&str>) -> SnapshotMove {
    let mut out = SnapshotMove::default();
    let entries = match fs::read_dir(old) {
        Ok(entries) => entries,
        Err(e) => {
            out.left = usize::from(!folder_is_missing(&e));
            return out;
        }
    };
    log_err("backups create dir all new", fs::create_dir_all(new));
    for entry in entries {
        let Ok(entry) = entry else {
            out.left += 1;
            continue;
        };
        let name = entry.file_name().to_string_lossy().into_owned();
        let src = entry.path();
        let stamped = valid_backup_name(&name) && stamp_secs(&name).is_some();
        match snapshot_owner(&src, owner) {
            SnapshotOwner::Own => {}
            SnapshotOwner::Foreign => continue,
            // It stays, and the folder stays on the list until the mark can be read.
            SnapshotOwner::Unknown => {
                out.left += usize::from(stamped);
                continue;
            }
        }
        if !is_snapshot_dir(&entry) {
            if stamped && probe_snapshot(&src, &snapshot_file_exists) != SnapshotProbe::None {
                out.left += 1;
            }
            continue;
        }
        let dest = new.join(&name);
        let resumed = match dest.try_exists() {
            Ok(false) => false,
            Ok(true) if is_cut_off_copy(&src, &dest, owner) => true,
            _ => {
                out.left += 1;
                continue;
            }
        };
        let landed = (!resumed && fs::rename(&src, &dest).is_ok())
            || match copy_snapshot_dir(&src, &dest, resumed) {
                // The whole copy is in the new folder, so the snapshot counts as moved even when
                // the old one cannot be removed (a scanner or Explorer holds a file): counting it
                // as left behind would show a snapshot that exists twice as not moved. The
                // leftover goes to the error log.
                Ok(()) => {
                    log_err("backups remove dir all src", fs::remove_dir_all(&src));
                    true
                }
                Err(_) => false,
            };
        if landed {
            out.moved += 1;
        } else {
            out.left += 1;
        }
    }
    out
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct BackupDirStatus {
    path: String,
    custom: bool,
    same_drive: bool,
    // The chosen folder while it is out of reach; `path` is the stand-in then.
    unreachable: Option<String>,
}

// What the backup page shows next to the folder row: the folder in use, whether it is a
// chosen one, and whether it shares a drive with the data.
#[tauri::command(async)]
pub(crate) fn backup_dir_status(app: AppHandle) -> BackupDirStatus {
    let data = data_dir(&app);
    let dir = backups_dir(&app);
    let unreachable = unreachable_backup_dir(&data, &backup_dir_choice());
    let elsewhere = !path_matches_configured_dir(&dir, &data.join("backups"));
    BackupDirStatus {
        path: dir.to_string_lossy().into_owned(),
        custom: elsewhere || unreachable.is_some(),
        same_drive: elsewhere && same_drive(&data, &dir),
        unreachable,
    }
}

// Dedicated setter for the snapshot folder, like the capture folder setters: the page's
// "Change" button calls pick_folder first. An empty value or the built-in folder goes back to
// the default. The new folder takes effect at once, then the snapshots already made are moved
// over, so a backup that starts meanwhile lands in the new folder.
#[tauri::command]
pub(crate) async fn set_backup_dir(app: AppHandle, dir: String) -> Result<SnapshotMove, String> {
    let data = data_dir(&app);
    let value = accept_dir_setting(&dir, &data.join("backups"), "backups")?;
    tauri::async_runtime::spawn_blocking(move || {
        let old = backups_dir(&app);
        let new = resolve_backups_dir(&data, &value);
        let same = path_matches_configured_dir(&old, &new);
        if !same && !backup_dir_change_allowed(&old, &new) {
            return Err("backup-dir-inside".to_string());
        }
        // Listed before the choice changes: a quit during the move leaves the rest to the next
        // round, and the attachments named by the snapshots over there stay protected.
        let away = unreachable_backup_dir(&data, &backup_dir_choice()).map(std::path::PathBuf::from);
        for dir in away.iter().chain((!same).then_some(&old)) {
            if !set_earlier_backup_dir(&data, dir, true) {
                return Err("save-failed".to_string());
            }
        }
        {
            let state = app.state::<Db>();
            let mut store = lock(&state);
            let previous = if value.is_empty() {
                store.settings.ui_texts.remove("backupDir")
            } else {
                store.settings.ui_texts.insert("backupDir".to_string(), value)
            };
            // Unsaved, the next start would look in the old folder again: the snapshots stay
            // where they are and so does the setting.
            if !save_settings(&app, &store.settings) {
                match previous {
                    Some(v) => store.settings.ui_texts.insert("backupDir".to_string(), v),
                    None => store.settings.ui_texts.remove("backupDir"),
                };
                // Still the current folder: the next round drops it from the list by itself.
                return Err("save-failed".to_string());
            }
            remember_backup_dir_choice(&store.settings);
        }
        Ok(if same { SnapshotMove::default() } else { move_snapshots_listed(&data, &old, &new) })
    })
    .await
    .map_err(|e| e.to_string())?
}
// A folder the listing, the rotation and the age check count as a snapshot: a stamp name
// (local_stamp(), maybe with a same-second counter) holding a database. The backup folder
// can be any folder the user picks, so a folder of their own that happens to hold a
// data.db must never be listed, let alone dropped by the rotation.
pub(crate) fn is_snapshot_dir(e: &fs::DirEntry) -> bool {
    is_snapshot_path(&e.path())
}
fn is_snapshot_path(folder: &std::path::Path) -> bool {
    let name = folder.file_name().unwrap_or_default().to_string_lossy();
    valid_backup_name(&name) && stamp_secs(&name).is_some() && folder.is_dir() && backup_db_file(folder).is_some()
}
// A backup folder name is a local_stamp() (digits, '-', '_'): reject path separators or
// traversal so a crafted name can never escape the backups dir.
pub(crate) fn valid_backup_name(name: &str) -> bool {
    !name.is_empty()
        && !name.contains('/')
        && !name.contains('\\')
        && !name.contains("..")
        && name.chars().all(|c| c.is_ascii_digit() || c == '-' || c == '_')
}
pub(crate) fn list_backups_impl(app: &AppHandle) -> Vec<BackupInfo> {
    let owner = backup_owner_id(&data_dir(app));
    let dir = backups_dir(app);
    let mut list = list_backups_impl_at(&dir);
    for item in &mut list {
        item.foreign = snapshot_owner(&dir.join(&item.name), owner.as_deref()) == SnapshotOwner::Foreign;
    }
    list
}

// Split out of list_backups_impl() for the command line's headless path, which has a folder
// to list but no AppHandle.
pub(crate) fn list_backups_impl_at(dir: &std::path::Path) -> Vec<BackupInfo> {
    let mut out: Vec<BackupInfo> = fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter(is_snapshot_dir)
        .map(|e| {
            let name = e.file_name().to_string_lossy().to_string();
            let size = backup_db_file(&e.path())
                .and_then(|p| fs::metadata(p).ok())
                .map(|m| m.len())
                .unwrap_or(0);
            let prompts = backup_prompt_count(&e.path());
            let items = backup_prompt_names(&e.path());
            BackupInfo { name, size, prompts, items, foreign: false }
        })
        .collect();
    out.sort_by(|a, b| b.name.cmp(&a.name)); // newest first (stamp sorts chronologically)
    out
}
// Grandfather-father-son retention: keep the newest N backups per time tier.
pub(crate) struct GfsConfig {
    pub(crate) daily: usize,
    pub(crate) weekly: usize,
    pub(crate) monthly: usize,
    pub(crate) yearly: usize,
}
pub(crate) fn gfs_from_settings(s: &Settings) -> Option<GfsConfig> {
    if s.ui_flags.get("backupGfs") != Some(&true) {
        return None;
    }
    let g = |k: &str| ui_value(s, k) as usize;
    Some(GfsConfig {
        daily: g("backupDaily"),
        weekly: g("backupWeekly"),
        monthly: g("backupMonthly"),
        yearly: g("backupYearly"),
    })
}
// Calendar date (year, month, day) of a day count since 1970-01-01.
pub(crate) fn civil_from_days(z: i64) -> (i32, u8, u8) {
    let z = z + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u8;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u8;
    let y = yoe + era * 400 + if m <= 2 { 1 } else { 0 };
    (y as i32, m, d)
}

// Days since 1970-01-01 for a proleptic Gregorian date (Hinnant's algorithm).
pub(crate) fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = (if y >= 0 { y } else { y - 399 }) / 400;
    let yoe = y - era * 400;
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146097 + doe - 719468
}
// (day, week, month, year) tier keys from a backup folder name "YYYY-MM-DD_HH-MM-SS".
pub(crate) fn backup_date_keys(name: &str) -> Option<(i64, i64, i64, i64)> {
    let date = name.split('_').next()?;
    let mut it = date.split('-');
    let y: i64 = it.next()?.parse().ok()?;
    let m: i64 = it.next()?.parse().ok()?;
    let d: i64 = it.next()?.parse().ok()?;
    let days = days_from_civil(y, m, d);
    // Weeks run Monday to Sunday: day 0 (1970-01-01) is a Thursday, hence the shift of three.
    Some((days, (days + 3).div_euclid(7), y * 12 + m, y))
}
// Which of `names` (sorted oldest first) rotation throws away. Pure, so the retention rules
// are testable without a disk full of folders.
pub(crate) fn backups_to_drop(names: &[String], keep: usize, gfs: Option<&GfsConfig>) -> Vec<String> {
    use std::collections::HashSet;
    let keep = keep.max(1); // a caller passing 0 must never mean "delete everything"
    let Some(g) = gfs else {
        let drop = names.len().saturating_sub(keep);
        return names[..drop].to_vec();
    };
    // Newest-first walk; for each tier keep the newest backup per distinct
    // day / week / month / year up to that tier's count.
    let pick = |count: usize, idx: usize| -> Vec<String> {
        let mut seen: HashSet<i64> = HashSet::new();
        let mut out = Vec::new();
        if count == 0 {
            return out;
        }
        for n in names.iter().rev() {
            if let Some(keys) = backup_date_keys(n) {
                let k = [keys.0, keys.1, keys.2, keys.3][idx];
                if seen.insert(k) {
                    out.push(n.clone());
                    if seen.len() >= count {
                        break;
                    }
                }
            }
        }
        out
    };
    // The newest `keep` snapshots survive whatever the tiers say. A tier keeps one backup per
    // distinct day, so without this a second backup made the same day would delete the first.
    let mut keep_set: HashSet<String> = names.iter().rev().take(keep).cloned().collect();
    for (count, idx) in [(g.daily, 0), (g.weekly, 1), (g.monthly, 2), (g.yearly, 3)] {
        for n in pick(count, idx) {
            keep_set.insert(n);
        }
    }
    // Every tier at zero would wipe the lot: keep the newest one instead.
    if keep_set.is_empty() {
        if let Some(newest) = names.last() {
            keep_set.insert(newest.clone());
        }
    }
    names.iter().filter(|n| !keep_set.contains(*n)).cloned().collect()
}

// Sort key of a snapshot folder name, oldest first: the timestamp, then the number a second
// snapshot within the same second gets ("..._12-00-00-10" comes after "..._12-00-00-2").
pub(crate) fn backup_order_key(name: &str) -> (&str, u32) {
    match name.get(19..).and_then(|rest| rest.strip_prefix('-')).and_then(|n| n.parse().ok()) {
        Some(n) => (&name[..19], n),
        None => (name, 0),
    }
}

// Split out of do_backup() so the command line's headless path can drop old snapshots the
// same way from an already-resolved folder. A snapshot named in `exempt` survives whatever
// the retention says: the one just packed, and the one a restore is about to read (its safety
// snapshot is taken first). A snapshot stamped later than the clock reads (the clock was set
// back) takes no keep place and is left alone, or each new backup would push out the one
// before it. In a folder several libraries share only the snapshots of one count: the one the first
// name in `exempt` belongs to.
pub(crate) fn rotate_backups_at(dir: &std::path::Path, keep: usize, gfs: Option<GfsConfig>, exempt: &[&str]) {
    let now = stamp_secs(&local_stamp()).unwrap_or(i64::MAX);
    let owner = exempt.first().and_then(|name| fs::read_to_string(dir.join(name).join(BACKUP_OWNER_FILE)).ok());
    let owner = owner.as_deref().map(str::trim);
    // Only folders holding a snapshot count: one still being packed (or left half-made by a
    // quit) must neither use up a slot nor push a good one out.
    let mut names: Vec<String> = fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| is_snapshot_dir(e) && is_own_snapshot(&e.path(), owner))
        .map(|e| e.file_name().to_string_lossy().to_string())
        .filter(|name| stamp_secs(name).is_some_and(|stamp| stamp <= now))
        .collect();
    names.sort_by(|a, b| backup_order_key(a).cmp(&backup_order_key(b))); // oldest first
    for name in backups_to_drop(&names, keep, gfs.as_ref()) {
        if exempt.contains(&name.as_str()) {
            continue;
        }
        log_err("backups remove dir all name", fs::remove_dir_all(dir.join(name)));
    }
}
// What the retained snapshots hold of the attachment folder. Snapshots keep data.db only, so the
// orphan sweep must not delete a file a snapshot still names: a restore would bring back prompts
// with dead attachments. `unreadable_after` is the newest unreadable snapshot's time (unpacking
// failed, or a row did not open, e.g. sealed for another account); its references are unknown,
// so the sweep keeps every file older than it. `all_unknown`: a backup folder could not be read
// at all, so the sweep deletes nothing.
#[derive(Default)]
pub(crate) struct SnapshotRefs {
    pub(crate) files: std::collections::HashSet<String>,
    pub(crate) unreadable_after: Option<std::time::SystemTime>,
    pub(crate) all_unknown: bool,
}

type SnapshotCache = std::collections::HashMap<PathBuf, (u64, std::time::SystemTime, std::collections::HashSet<String>)>;
// A packed snapshot never changes, so its references are read once per (size, time) and not on
// every sweep.
static SNAPSHOT_REFS_CACHE: Mutex<Option<SnapshotCache>> = Mutex::new(None);

fn snapshot_db_refs(db: &std::path::Path, data: &std::path::Path) -> Option<std::collections::HashSet<String>> {
    let conn = open_db_readonly(db).ok()?;
    let _ = load_row_key(&conn);
    let mut out = std::collections::HashSet::new();
    for (table, required) in [("prompts", true), ("trash", false)] {
        let Ok(mut stmt) = conn.prepare(&format!("SELECT data FROM {table}")) else {
            if required {
                return None;
            }
            continue;
        };
        let mut rows: Vec<Prompt> = Vec::new();
        for cell in stmt.query_map([], |r| r.get::<_, String>(0)).ok()? {
            rows.push(serde_json::from_str::<Prompt>(&dec_str_strict(&cell.ok()?)?).ok()?);
        }
        resolve_relative_file_paths(data, &mut rows);
        out.extend(rows.iter().flat_map(|p| [&p.file_path, &p.icon_path]).filter(|s| !s.is_empty()).map(|s| pending_key(s)));
    }
    Some(out)
}

pub(crate) fn snapshot_file_refs(backups: &std::path::Path, data: &std::path::Path) -> SnapshotRefs {
    let mut out = SnapshotRefs::default();
    let mut seen: Vec<PathBuf> = Vec::new();
    let entries = match fs::read_dir(backups) {
        Ok(entries) => entries,
        Err(e) => {
            out.all_unknown = !folder_is_missing(&e);
            return out;
        }
    };
    for entry in entries {
        let Ok(entry) = entry else {
            out.all_unknown = true;
            continue;
        };
        let folder = entry.path();
        let db = match probe_snapshot(&folder, &snapshot_file_exists) {
            SnapshotProbe::Packed(db) => db,
            SnapshotProbe::None => continue,
            // It may name any attachment: a backup being packed, or a drive that dropped.
            SnapshotProbe::Unknown => {
                out.all_unknown = true;
                continue;
            }
        };
        let meta = match fs::metadata(&db) {
            Ok(meta) => meta,
            Err(e) => {
                out.all_unknown |= !folder_is_missing(&e);
                continue;
            }
        };
        let stamp = meta.modified().unwrap_or(std::time::UNIX_EPOCH);
        seen.push(db.clone());
        let cached = {
            let guard = SNAPSHOT_REFS_CACHE.lock().unwrap_or_else(|e| e.into_inner());
            guard.as_ref().and_then(|c| c.get(&db)).filter(|(len, t, _)| *len == meta.len() && *t == stamp).map(|(_, _, refs)| refs.clone())
        };
        let refs = cached.or_else(|| {
            let gz = db.extension().is_some_and(|e| e == "gz");
            if !gz {
                return snapshot_db_refs(&db, data);
            }
            let tmp = unpack_dir(&folder, data_dir_write_blocked_quiet()).join(format!("refs.tmp-{}", gen_id()));
            let read = gunzip_to(&db, &tmp).ok().and_then(|_| snapshot_db_refs(&tmp, data));
            log_err("backups remove file tmp", fs::remove_file(&tmp));
            read
        });
        match refs {
            Some(refs) => {
                // A snapshot from before a data folder move names the old place of its files.
                out.files.extend(refs.iter().filter_map(|r| moved_media_path(r, data)).map(|p| pending_key(&p.to_string_lossy())));
                out.files.extend(refs.iter().cloned());
                let mut guard = SNAPSHOT_REFS_CACHE.lock().unwrap_or_else(|e| e.into_inner());
                guard.get_or_insert_with(Default::default).insert(db, (meta.len(), stamp, refs));
            }
            None => out.unreadable_after = out.unreadable_after.max(Some(stamp)),
        }
    }
    if let Some(c) = SNAPSHOT_REFS_CACHE.lock().unwrap_or_else(|e| e.into_inner()).as_mut() {
        // Only this folder's entries: a second backup folder keeps its own.
        c.retain(|k, _| k.parent().and_then(|p| p.parent()) != Some(backups) || seen.contains(k));
    }
    out
}

// Backups go to the chosen folder, or to `backups` in the data folder while that one is away, and
// older ones stay there after a switch, so the two are read together. A chosen folder out of
// reach, or a choice that cannot be read (None), leaves the references unknown.
pub(crate) fn retained_snapshot_refs(data: &std::path::Path, chosen: Option<&str>) -> SnapshotRefs {
    let unknown = || SnapshotRefs { all_unknown: true, ..Default::default() };
    let Some(chosen) = chosen.map(str::trim) else { return unknown() };
    let own = data.join("backups");
    let current = resolve_backups_dir(data, chosen);
    if !chosen.is_empty() && current == own && std::path::Path::new(chosen) != own {
        return unknown();
    }
    let Some(_still) = snapshots_still() else { return unknown() };
    let mut refs = snapshot_file_refs(&own, data);
    let earlier = earlier_backup_dirs(data);
    // An earlier folder still holds snapshots; out of reach, what they name is unknown.
    refs.all_unknown |= earlier.iter().any(|dir| !dir.is_dir());
    let elsewhere = (current != own).then_some(current);
    for dir in elsewhere.into_iter().chain(earlier) {
        let more = snapshot_file_refs(&dir, data);
        refs.files.extend(more.files);
        refs.unreadable_after = refs.unreadable_after.max(more.unreadable_after);
        refs.all_unknown |= more.all_unknown;
    }
    refs
}

// A snapshot is stored gzipped: a vacuumed store is mostly JSON text, so this shrinks it to a
// fraction, and ten are kept by default. An uncompressed `data.db` is still accepted so older
// backups keep working.
pub(crate) const BACKUP_DB_GZ: &str = "data.db.gz";
// How often the auto-backup job looks at the clock. The shortest interval the UI
// offers is 6 h, so a quarter of an hour is precise enough and costs nothing.
pub(crate) const BACKUP_CHECK_SECS: u64 = 900;
// Wait after start before the first auto-backup check, so the window and the store settle first.
pub(crate) const BACKUP_START_DELAY_SECS: u64 = 20;

// No backup on disk at all is always due; otherwise due once the newest is at least a full
// interval old. Pulled out of auto_backup_tick so both cases are unit-testable without an
// AppHandle. The second case also keeps two app starts shortly after each other from both
// taking a backup: the later one sees the first as fresh and skips.
pub(crate) fn backup_is_due(newest_age_secs: Option<u64>, interval_h: u64) -> bool {
    newest_age_secs.is_none_or(|age| age >= interval_h.saturating_mul(3600))
}

// With the settings or some prompt rows unreadable, the retention values are only defaults and a
// new snapshot holds the damaged state: none is taken by itself, and an asked-for one is kept
// beside the older ones instead of pushing one out.
pub(crate) fn backup_rotation_allowed(settings_locked: bool, prompts_locked: bool) -> bool {
    !settings_locked && !prompts_locked
}

pub(crate) fn rotation_allowed_for(store: &Store) -> bool {
    backup_rotation_allowed(SETTINGS_LOCKED.load(Ordering::Relaxed), store.prompts_locked)
}

pub(crate) fn auto_backup_is_due(readable: bool, newest_age_secs: Option<u64>, interval_h: u64) -> bool {
    readable && backup_is_due(newest_age_secs, interval_h)
}

// One round of the auto-backup job. Due-ness comes from the age of the newest backup on
// disk, never a counter this process keeps, so a restart neither skips a due backup nor
// takes an extra one.
pub(crate) fn auto_backup_tick(app: &AppHandle) {
    // A snapshot and its rotation would land in a folder another machine owns. Quiet: this runs
    // every few minutes and the banner already says the folder is read-only.
    if data_dir_write_blocked_quiet() {
        return;
    }
    // Off the store lock: snapshots may cross drives here.
    gather_snapshots(&data_dir(app), &backups_dir(app));
    // The lock is held across the point-in-time copy, like the manual "backup now" command, so no
    // write races with the VACUUM read.
    let state = app.state::<Db>();
    let mut store = lock(&state);
    let on = store.settings.ui_flags.get("autoBackup") != Some(&false);
    let keep = ui_value(&store.settings, "backupKeep") as usize;
    let interval_h = ui_value(&store.settings, "backupIntervalH") as u64;
    let due = auto_backup_is_due(rotation_allowed_for(&store), newest_backup_age(app), interval_h);
    if on && due {
        // A snapshot copies data.db, so anything still collected has to be in it.
        merge_pending_float_pos(&mut store.settings);
        flush_settings(app, &store.settings);
        // The manual "backup now" toast fires from the frontend's own success path; the automatic
        // one has no such call site, so it needs its own signal here.
        let gfs = gfs_from_settings(&store.settings);
        // Point-in-time copy under the lock, packing after it is released.
        match backup_released(store, &data_dir(app), &backups_dir(app), keep, gfs, true, || {}) {
            Ok(_) => {
                let _ = app.emit_to("main", "backup-done", ());
            }
            // Failing silently would let automatic protection stay broken (disk full, permissions, a
            // locked folder) with nothing telling the user, so log it for the settings/backup screen.
            Err(e) => {
                append_crash_log(&format!("automatic backup failed: {e}"));
                let _ = app.emit_to("main", "backup-failed", e);
            }
        }
    }
}

// Names a snapshot folder may be left with by an interrupted run: the unpacked copies made to
// count rows, list names or purge the clip inbox hold a whole library and must not stay.
const BACKUP_STRAY_FILES: [&str; 6] = ["data.db.tmp", "data.db.gz.part", "count.tmp", "names.tmp", "purge.tmp", "refs.tmp"];

// The unpacked copies carry a per-call suffix (`count.tmp-<id>`), the older ones none.
pub(crate) fn is_backup_stray(name: &str) -> bool {
    BACKUP_STRAY_FILES.iter().any(|s| name == *s || name.strip_prefix(s).is_some_and(|rest| rest.starts_with('-')))
}

// Everything a snapshot folder holds before its database copy is complete: the stray temp files
// and the small side files written next to them.
fn is_own_backup_entry(name: &str) -> bool {
    is_backup_stray(name) || [BACKUP_COUNT_FILE, BACKUP_NAMES_FILE, BACKUP_VERSION_FILE, BACKUP_OWNER_FILE].contains(&name)
}

// Start-up sweep of what a quit or crash mid-pack leaves behind: the raw copy, the
// half-written archive, and folders that never got a snapshot. Anything newer than `min_age`
// may belong to a running backup and is left alone, and a folder that holds a snapshot is
// never removed (only its stray temp files). What another library left in a shared folder is its
// own to clean: it may be packing there right now.
pub(crate) fn cleanup_incomplete_backups(root: &std::path::Path, min_age: Duration, owner: Option<&str>) {
    let old_enough = |p: &std::path::Path| {
        fs::metadata(p)
            .and_then(|m| m.modified())
            .ok()
            .and_then(|t| t.elapsed().ok())
            .is_some_and(|age| age >= min_age)
    };
    for entry in fs::read_dir(root).into_iter().flatten().flatten() {
        let folder = entry.path();
        // Only stamp-named folders are ours; an all-digit folder the user keeps in the chosen
        // backup folder ("2024") is never swept.
        let name = entry.file_name().to_string_lossy().into_owned();
        if !folder.is_dir() || !valid_backup_name(&name) || stamp_secs(&name).is_none() || !is_own_snapshot(&folder, owner) {
            continue;
        }
        if backup_db_file(&folder).is_some() {
            for inner in fs::read_dir(&folder).into_iter().flatten().flatten() {
                let f = inner.path();
                if is_backup_stray(&inner.file_name().to_string_lossy()) && old_enough(&f) {
                    log_err("backups remove file f", fs::remove_file(&f));
                }
            }
            continue;
        }
        let newest_inside_is_old = fs::read_dir(&folder).into_iter().flatten().flatten().all(|e| old_enough(&e.path()));
        // A folder holding anything this app does not write before a snapshot is complete is not
        // ours, whatever its name looks like.
        let only_ours = fs::read_dir(&folder)
            .into_iter()
            .flatten()
            .flatten()
            .all(|e| is_own_backup_entry(&e.file_name().to_string_lossy()));
        if only_ours && old_enough(&folder) && newest_inside_is_old {
            log_err("backups remove dir all folder", fs::remove_dir_all(&folder));
        }
    }
}

pub(crate) fn backup_db_file(folder: &std::path::Path) -> Option<PathBuf> {
    let gz = folder.join(BACKUP_DB_GZ);
    if gz.exists() {
        return Some(gz);
    }
    let plain = folder.join("data.db");
    plain.exists().then_some(plain)
}

pub(crate) fn gzip_to(src: &std::path::Path, dest: &std::path::Path) -> Result<(), String> {
    use flate2::{write::GzEncoder, Compression};
    // Temp + rename: a snapshot half-written when the machine goes down would still be picked up
    // by backup_db_file and only fail at restore time.
    let tmp = dest.with_extension("gz.part");
    // Streamed file to file: the library is never held in memory, raw or packed.
    let packed = (|| -> std::io::Result<()> {
        let mut input = fs::File::open(src)?;
        let mut enc = GzEncoder::new(fs::File::create(&tmp)?, Compression::default());
        std::io::copy(&mut input, &mut enc)?;
        // finish() writes the gzip trailer; sync so a reported success is on disk.
        enc.finish()?.sync_all()
    })();
    if let Err(e) = packed {
        log_err("backups remove file tmp", fs::remove_file(&tmp));
        return Err(e.to_string());
    }
    fs::rename(&tmp, dest).map_err(|e| {
        log_err("backups remove file tmp", fs::remove_file(&tmp));
        e.to_string()
    })
}

// VACUUM src into tmp, then reject the result if it is past the ceiling restore_backup could
// inflate. The path-based core of do_backup's size gate, split out so it is testable without
// an AppHandle. VACUUM INTO folds in every committed row, data.db-wal included, so tmp's size
// is the true figure restore_backup would inflate; checking data.db alone (do_backup's cheap
// early exit) under-reports when committed data sits in an uncheckpointed WAL file.
pub(crate) fn vacuum_and_check_size(src: &std::path::Path, tmp: &std::path::Path) -> Result<(), String> {
    let conn = open_db_readonly(src).map_err(|e| e.to_string())?;
    conn.execute("VACUUM INTO ?1", params![tmp.to_string_lossy()]).map_err(|e| e.to_string())?;
    if let Ok(meta) = fs::metadata(tmp) {
        if too_large_to_restore(meta.len()) {
            log_err("backups remove file tmp", fs::remove_file(tmp));
            return Err("store-too-large-for-backup".into());
        }
    }
    Ok(())
}

// The one error for a snapshot past MAX_INFLATED, whether a gzip that inflates that far or a
// plain file that already is that big.
const BACKUP_TOO_LARGE_MSG: &str = "backup expands to more than 512 MB";

pub(crate) fn gunzip_to(src: &std::path::Path, dest: &std::path::Path) -> Result<(), String> {
    gunzip_to_capped(src, dest, MAX_INFLATED)
}

// Streams the snapshot through the decoder straight into dest, never holding it in memory.
// Capped like every decompression here: a snapshot file sits on disk where anything could
// have replaced it, and an unbounded inflate is a free crash. Any failure (truncated or
// corrupt stream, cap exceeded, full disk) removes the partial output, so a half-inflated
// file is never mistaken for a database.
pub(crate) fn gunzip_to_capped(src: &std::path::Path, dest: &std::path::Path, cap: u64) -> Result<(), String> {
    use flate2::read::GzDecoder;
    use std::io::Read;
    let input = fs::File::open(src).map_err(|e| e.to_string())?;
    let out = fs::File::create(dest).map_err(|e| e.to_string())?;
    let result = (|| -> Result<(), String> {
        let mut out = out;
        // cap + 1 byte: reaching the extra byte is what proves the stream was too big.
        let n = std::io::copy(&mut GzDecoder::new(input).take(cap.saturating_add(1)), &mut out)
            .map_err(|_| "corrupt backup".to_string())?;
        if n > cap {
            return Err(BACKUP_TOO_LARGE_MSG.to_string());
        }
        out.sync_all().map_err(|e| e.to_string())
    })();
    if result.is_err() {
        log_err("backups remove file dest", fs::remove_file(dest));
    }
    result
}

pub(crate) fn do_backup(app: &AppHandle, keep: usize, gfs: Option<GfsConfig>, rotate: bool) -> Result<String, String> {
    do_backup_at(&data_dir(app), &backups_dir(app), keep, gfs, rotate)
}

// The restore's safety snapshot: rotation never drops `protect`, the snapshot about to be
// restored.
pub(crate) fn do_backup_protecting_at(dir: &std::path::Path, root: &std::path::Path, keep: usize, gfs: Option<GfsConfig>, protect: &str, rotate: bool) -> Result<String, String> {
    let pending = backup_snapshot(dir, root)?;
    backup_pack_protecting(pending, root, keep, gfs, Some(protect), rotate)
}

// Split out of do_backup() for the command line's headless path: the same snapshot, naming
// and rotation logic from two already-resolved folders instead of an AppHandle.
pub(crate) fn do_backup_at(dir: &std::path::Path, root: &std::path::Path, keep: usize, gfs: Option<GfsConfig>, rotate: bool) -> Result<String, String> {
    let pending = backup_snapshot(dir, root)?;
    backup_pack(pending, root, keep, gfs, rotate)
}

// A claimed snapshot folder holding the vacuumed, still unpacked copy.
pub(crate) struct PendingBackup {
    pub(crate) name: String,
    pub(crate) folder: PathBuf,
    pub(crate) tmp: PathBuf,
}

// Phase one: claim the folder and take the point-in-time copy (VACUUM INTO reads one
// consistent state). Callers hold the store lock across this so no write lands mid-copy;
// everything after (compression, names, rotation) touches only the copy and runs without it.
pub(crate) fn backup_snapshot(dir: &std::path::Path, root: &std::path::Path) -> Result<PendingBackup, String> {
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
    // Two snapshots inside the same second (two quick manual backups, or the hour a DST fallback
    // repeats) must not share a folder: create_dir_all would reuse it and silently overwrite the
    // earlier snapshot. create_dir fails on an existing directory, so claiming the name is the
    // check, with no race. stamp_secs() reads only the first three time fields, so the suffix
    // leaves the snapshot's age intact for rotation and the GFS tiers.
    fs::create_dir_all(root).map_err(|e| e.to_string())?;
    let base = local_stamp();
    let mut name = base.clone();
    let mut folder = root.join(&name);
    let mut n = 2;
    loop {
        match fs::create_dir(&folder) {
            Ok(()) => break,
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
                if n > 99 {
                    return Err("backup-name-taken".into());
                }
                name = format!("{base}-{n}");
                folder = root.join(&name);
                n += 1;
            }
            Err(e) => return Err(e.to_string()),
        }
    }
    mark_snapshot(&folder, ensure_backup_owner_id(dir).as_deref());
    let tmp = folder.join("data.db.tmp");
    log_err("backups remove file tmp", fs::remove_file(&tmp));
    // As with the packed-copy failure below: a folder was already claimed, so any failure before
    // a real snapshot exists must remove it, or the list offers a restore from one never written.
    if let Err(e) = vacuum_and_check_size(&src, &tmp) {
        log_err("backups remove dir all folder", fs::remove_dir_all(&folder));
        return Err(e);
    }
    Ok(PendingBackup { name, folder, tmp })
}

// Phase two: compress the copy, record count and names, rotate. Works on files only, so it
// needs no store lock. On any failure the claimed folder is removed.
pub(crate) fn backup_pack(pending: PendingBackup, root: &std::path::Path, keep: usize, gfs: Option<GfsConfig>, rotate: bool) -> Result<String, String> {
    backup_pack_protecting(pending, root, keep, gfs, None, rotate)
}

pub(crate) fn backup_pack_protecting(pending: PendingBackup, root: &std::path::Path, keep: usize, gfs: Option<GfsConfig>, protect: Option<&str>, rotate: bool) -> Result<String, String> {
    let PendingBackup { name, folder, tmp } = pending;
    let dest = folder.join(BACKUP_DB_GZ);
    // Compress the vacuumed copy, then drop the raw one: never leave both behind.
    let packed = gzip_to(&tmp, &dest);
    // The count and names are taken from the vacuumed copy while it is unpacked, so the list
    // never has to decompress a snapshot for either.
    let mut counted = None;
    if let Ok(conn) = Connection::open(&tmp) {
        if let Ok(n) = conn.query_row("SELECT COUNT(*) FROM prompts", [], |r| r.get::<_, i64>(0)) {
            log_err("backups write BACKUP_COUNT_FILE", fs::write(folder.join(BACKUP_COUNT_FILE), n.max(0).to_string()));
            counted = Some(n);
        }
    }
    let items = read_prompt_names(&tmp);
    // An empty list is cached only for a snapshot that really holds no prompt: a failed read
    // looks the same and must not be pinned.
    if !items.is_empty() || counted == Some(0) {
        write_prompt_names(&folder.join(BACKUP_NAMES_FILE), &items);
    }
    // The app version that made this snapshot, so the content viewer can show it without
    // guessing from the running build. Plain text like the count file: a version is not sensitive.
    log_err("backups write BACKUP_VERSION_FILE", fs::write(folder.join(BACKUP_VERSION_FILE), APP_VERSION));
    log_err("backups remove file tmp", fs::remove_file(&tmp));
    if let Err(e) = packed {
        // No snapshot is better than a folder that looks like one: the list reads folders, and an
        // empty one would offer a restore that cannot work.
        log_err("backups remove dir all folder", fs::remove_dir_all(&folder));
        return Err(e);
    }
    if rotate {
        let mut exempt = vec![name.as_str()];
        exempt.extend(protect);
        rotate_backups_at(root, keep.clamp(1, 50), gfs, &exempt);
    }
    Ok(name)
}

// Snapshot under the caller's store lock, then release it before the slow part. `between`
// runs right after the release (tests use it to prove the lock is free).
pub(crate) fn backup_released<G>(
    guard: G,
    dir: &std::path::Path,
    root: &std::path::Path,
    keep: usize,
    gfs: Option<GfsConfig>,
    rotate: bool,
    between: impl FnOnce(),
) -> Result<String, String> {
    let pending = backup_snapshot(dir, root);
    drop(guard);
    let pending = pending?;
    between();
    backup_pack(pending, root, keep, gfs, rotate)
}
// A folder name "YYYY-MM-DD_HH-MM-SS" as seconds on a local civil timeline. Two of these
// subtract cleanly (the zone offset cancels), which is all the schedule needs, and it avoids
// a modification time that any sync or antivirus tool may reset.
pub(crate) fn stamp_secs(name: &str) -> Option<i64> {
    let (date, time) = name.split_once('_')?;
    let mut d = date.split('-');
    let y: i64 = d.next()?.parse().ok()?;
    let mo: i64 = d.next()?.parse().ok()?;
    let da: i64 = d.next()?.parse().ok()?;
    let mut t = time.split('-');
    let h: i64 = t.next()?.parse().ok()?;
    let mi: i64 = t.next()?.parse().ok()?;
    let s: i64 = t.next().unwrap_or("0").parse().ok()?;
    Some(days_from_civil(y, mo, da) * 86_400 + h * 3_600 + mi * 60 + s)
}

// Seconds since this library's newest snapshot, or None when there is none yet. Those in the data
// folder count too: they are made there while the chosen folder is out of reach.
pub(crate) fn newest_backup_age(app: &AppHandle) -> Option<u64> {
    let now = stamp_secs(&local_stamp())?;
    let data = data_dir(app);
    let owner = backup_owner_id(&data);
    let mut stamps = own_snapshot_stamps(&backups_dir(app), owner.as_deref());
    stamps.extend(own_snapshot_stamps(&data.join("backups"), owner.as_deref()));
    newest_stamp_age(now, &stamps)
}

// Age of the newest stamp that can be real. A snapshot named for a time more than a day ahead
// (the clock was set forward once and corrected) would otherwise read as age 0 until that date
// and keep the automatic backup from ever running; such stamps are skipped, a day of slack
// covers daylight saving shifts in the local stamps.
pub(crate) fn newest_stamp_age(now: i64, stamps: &[i64]) -> Option<u64> {
    let newest = stamps.iter().copied().filter(|s| *s <= now + 86_400).max()?;
    Some((now - newest).max(0) as u64)
}

#[tauri::command]
pub(crate) async fn list_backups(app: AppHandle) -> Result<Vec<BackupInfo>, String> {
    // Lists the snapshot folder and opens each snapshot database for its prompt names: off the runtime.
    tauri::async_runtime::spawn_blocking(move || list_backups_impl(&app)).await.map_err(|e| e.to_string())
}

// Hands the user to the snapshot folder. The path is always the app's own backups_dir(),
// never taken from the frontend, so a crafted argument cannot redirect it; `explorer` gets
// exactly one argument, no shell involved.
#[tauri::command(async)]
pub(crate) fn open_backups_folder(app: AppHandle) -> Result<(), String> {
    let dir = backups_dir(&app);
    let opened = fs::create_dir_all(&dir).and_then(|_| {
        crate::bg_ops::explorer_folder_command(&dir).spawn().map(|_| ())
    });
    opened.map_err(|e| {
        append_crash_log(&format!("backup folder could not be opened: {e}"));
        "backup-folder-open-failed".to_string()
    })
}

// The stable error text for a backup folder that could not be removed: a folder another program
// holds open (Explorer, a virus scan) is told apart from any other failure, because only the
// first one is cured by closing things and trying again.
pub(crate) fn backup_io_error_key(e: &std::io::Error) -> &'static str {
    // 5 access denied, 32 sharing violation, 33 lock violation.
    if e.kind() == std::io::ErrorKind::PermissionDenied || matches!(e.raw_os_error(), Some(5 | 32 | 33)) {
        "backup-in-use"
    } else {
        "backup-delete-failed"
    }
}

#[tauri::command]
pub(crate) async fn create_backup(app: AppHandle, keep: usize) -> Result<String, String> {
    if data_dir_write_blocked(&app) {
        return Err("readonly".into());
    }
    // Off the async runtime: the lock wait, the VACUUM and the compression all block. The store
    // lock is held only across the point-in-time copy.
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<Db>();
        let mut store = lock(&state); // no writes race with the VACUUM read
        let gfs = gfs_from_settings(&store.settings);
        // The snapshot copies data.db: a collected counter write belongs in it.
        merge_pending_float_pos(&mut store.settings);
        flush_settings(&app, &store.settings);
        let rotate = rotation_allowed_for(&store);
        backup_released(store, &data_dir(&app), &backups_dir(&app), keep, gfs, rotate, || {})
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub(crate) async fn delete_backup(app: AppHandle, name: String) -> Result<(), String> {
    if !valid_backup_name(&name) {
        return Err("bad-name".into());
    }
    if data_dir_write_blocked(&app) {
        return Err("readonly".into());
    }
    delete_backup_in(&backups_dir(&app), &name)
}

// Removes one snapshot. The folder can be any the user picked, so a stamp-like name alone is not
// proof: only what the list shows as a snapshot goes (a damaged one still holds its database file).
pub(crate) fn delete_backup_in(dir: &std::path::Path, name: &str) -> Result<(), String> {
    let folder = dir.join(name);
    if !valid_backup_name(name) || (folder.exists() && !is_snapshot_path(&folder)) {
        return Err("bad-name".into());
    }
    match fs::remove_dir_all(folder) {
        Ok(()) => Ok(()),
        // Already gone: what the user wanted.
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => {
            append_crash_log(&format!("backup could not be deleted: {e}"));
            Err(backup_io_error_key(&e).to_string())
        }
    }
}

pub(crate) const STAGED_RESTORE_PREFIX: &str = "data.db.restoring";

// Start-up sweep of staged backup copies a quit or crash left beside the live store (the
// copy, its -wal/-shm and the older fixed name). Anything younger than `min_age` is left.
pub(crate) fn remove_stale_staged_restores(dir: &std::path::Path, min_age: Duration) {
    for entry in fs::read_dir(dir).into_iter().flatten().flatten() {
        if !entry.file_name().to_string_lossy().starts_with(STAGED_RESTORE_PREFIX) {
            continue;
        }
        let old_enough = entry
            .metadata()
            .and_then(|m| m.modified())
            .ok()
            .and_then(|t| t.elapsed().ok())
            .is_some_and(|age| age >= min_age);
        if old_enough && entry.path().is_file() {
            log_err("backups remove file path", fs::remove_file(entry.path()));
        }
    }
}

// Unpack (gunzip if needed) a backup file beside the live store, then prove it is an openable
// SQLite file. Shared by every restore scope: a snapshot failing either step must never
// touch the live database.
pub(crate) fn stage_and_validate_backup(backup_db: &std::path::Path, dir: &std::path::Path) -> Result<PathBuf, String> {
    // A name of its own per call: two "view contents" clicks, or a view still unpacking while a
    // restore runs, must not share (and overwrite) one file.
    let staged = dir.join(format!("{STAGED_RESTORE_PREFIX}-{}", gen_id()));
    log_err("backups remove file staged", fs::remove_file(&staged));
    let unpack = if backup_db.extension().is_some_and(|e| e == "gz") {
        gunzip_to(backup_db, &staged)
    } else {
        // Pre-2.6 snapshot: copied as is, so it gets the same ceiling an inflated one does, checked
        // before a byte is copied.
        match fs::metadata(backup_db) {
            Ok(meta) if meta.len() > MAX_INFLATED => Err(BACKUP_TOO_LARGE_MSG.to_string()),
            Ok(_) => fs::copy(backup_db, &staged).map(|_| ()).map_err(|e| e.to_string()),
            Err(e) => Err(e.to_string()),
        }
    };
    if let Err(e) = unpack {
        log_err("backups remove file staged", fs::remove_file(&staged));
        return Err(e);
    }
    // fs::copy keeps the source's modified time, which would make a fresh copy look old to
    // another instance's stale-file sweep: stamp it with now.
    if let Ok(f) = fs::OpenOptions::new().write(true).open(&staged) {
        let _ = f.set_modified(SystemTime::now());
    }
    // A readable SQLite file is not necessarily one of this app's backups: any valid but
    // unrelated .db (empty, wrong schema, a stray file the user picked) would pass a bare "can I
    // query it" check and, for scope "all", be renamed onto the live data.db, where
    // the first migration would recreate the missing tables empty,
    // a restore that "succeeds" into an empty library. So the two tables every real backup has
    // (prompts, meta) are required with the exact columns every read and write assumes (a table
    // that is merely called "prompts" but has another shape would fail confusingly mid-restore),
    // plus a quick SQLite integrity pass, before the live database is touched.
    let has_expected_schema = Connection::open(&staged).is_ok_and(|c| {
        let has_columns = |table: &str, cols: &[&str]| {
            cols.iter().all(|col| {
                c.query_row(
                    "SELECT count(*) FROM pragma_table_info(?1) WHERE name = ?2",
                    params![table, col],
                    |r| r.get::<_, i64>(0),
                ) == Ok(1)
            })
        };
        has_columns("prompts", &["id", "ord", "data"])
            && has_columns("meta", &["key", "value"])
            && c.query_row("PRAGMA quick_check", [], |r| r.get::<_, String>(0)).as_deref() == Ok("ok")
    });
    if !has_expected_schema {
        log_err("backups remove file staged", fs::remove_file(&staged));
        return Err("backup-schema-mismatch".to_string());
    }
    Ok(staged)
}

// The column names of one table, in the live database ("main") or in the attached backup.
// Empty means the table is not there.
pub(crate) fn table_columns(tx: &Transaction, schema: &str, table: &str) -> rusqlite::Result<Vec<String>> {
    let mut stmt = tx.prepare("SELECT name FROM pragma_table_info(?1, ?2)")?;
    let names = stmt.query_map(params![table, schema], |r| r.get::<_, String>(0))?;
    names.collect()
}

// The three scopes a restore or an import may run in. Both commands parse the string through
// here so an unrecognised value cannot mean "everything" to one and "nothing, but report
// success" to the other.
pub(crate) fn valid_scope(scope: &str) -> Result<&str, String> {
    match scope {
        "all" | "data" | "settings" => Ok(scope),
        _ => Err(format!("unknown scope {scope:?}, expected all, data or settings")),
    }
}

// Every prompt and trash row of a database: how many this account can open, and which ones it
// cannot (those would lock a store that loads them). Without a trash table there are no rows there.
pub(crate) fn sort_prompt_rows(conn: &Connection) -> rusqlite::Result<(usize, Vec<(&'static str, i64)>)> {
    let reader = RowReader::for_conn(conn);
    let mut readable = 0;
    let mut unreadable = Vec::new();
    for table in ["prompts", "trash"] {
        if conn.prepare(&format!("SELECT data FROM {table}")).is_err() {
            continue;
        }
        let mut stmt = conn.prepare(&format!("SELECT rowid, data FROM {table}"))?;
        let mut rows = stmt.query([])?;
        while let Some(row) = rows.next()? {
            match row.get::<_, String>(1) {
                Ok(data) if serde_json::from_str::<Prompt>(&reader.dec(&data)).is_ok() => readable += 1,
                // A plain row that does not parse is merely damaged: a load passes over it.
                Ok(data) if !is_sealed(&data) => {}
                _ => unreadable.push((table, row.get(0)?)),
            }
        }
    }
    Ok((readable, unreadable))
}

// The staged copy of a backup, ready to go live for `scope`. A backup with nothing in that scope
// this account can open (another Windows account or installation) is refused. Rows it cannot open
// are taken out of the copy, so the restored store does not start locked, and counted: the second
// value is how many entries the restore leaves out. The backup file itself is never written.
pub(crate) fn stage_restorable_backup(backup_db: &std::path::Path, dir: &std::path::Path, scope: &str) -> Result<(PathBuf, usize), String> {
    let staged = stage_and_validate_backup(backup_db, dir)?;
    match drop_unreadable_rows(&staged, scope) {
        Ok(dropped) => Ok((staged, dropped)),
        Err(e) => {
            log_err("backups remove file staged", fs::remove_file(&staged));
            Err(e)
        }
    }
}

fn drop_unreadable_rows(staged: &std::path::Path, scope: &str) -> Result<usize, String> {
    if db_schema_is_newer(staged) {
        return Err(NEWER_DB_ERROR.to_string());
    }
    let mut conn = Connection::open(staged).map_err(|e| e.to_string())?;
    let (readable, unreadable) = sort_prompt_rows(&conn).map_err(|e| e.to_string())?;
    let (settings, _, settings_unreadable) = read_db_settings(&conn);
    // Without a single row there is nothing to judge by: the settings row then tells whose backup it is.
    let data_opens = readable > 0 || (unreadable.is_empty() && !settings_unreadable);
    let opens = match scope {
        "settings" => !settings_unreadable,
        "data" => data_opens,
        // Entries of which not one opens would replace the library with an empty one.
        _ => (readable > 0 || unreadable.is_empty()) && (data_opens || settings.is_some()),
    };
    if !opens {
        return Err("backup-other-account".to_string());
    }
    // A settings restore takes no entries, so it leaves none out.
    let dropped = if scope == "settings" { 0 } else { unreadable.len() };
    let tx = conn.transaction().map_err(|e| e.to_string())?;
    for (table, rowid) in unreadable {
        tx.execute(&format!("DELETE FROM {table} WHERE rowid = ?1"), [rowid]).map_err(|e| e.to_string())?;
    }
    tx.commit().map_err(|e| e.to_string())?;
    Ok(dropped)
}

// The live settings row, or None when absent or unreadable (an unreadable row has no vault
// keys to carry).
pub(crate) fn read_settings_row(conn: &Connection, schema: &str) -> Option<Settings> {
    let schema = if schema == "backup" { "backup" } else { "main" };
    let _ = load_row_key_schema(conn, schema);
    let raw: String = conn.query_row(&format!("SELECT value FROM {schema}.meta WHERE key = 'settings'"), [], |r| r.get(0)).ok()?;
    serde_json::from_str(&dec_str(&raw)).ok()
}

// Before a whole snapshot replaces the database: the settings row in the staged copy gets
// this machine's network, credential and registration values back, so an old snapshot cannot
// bring back an old receiver password or switch. The vault rows follow the vault: the same
// vault in an older state keeps this machine's rows, a different vault (a renewed one, another
// PC's) brings its own along with the prompts sealed under it.
pub(crate) fn keep_machine_in_staged(target: &std::path::Path, staged: &std::path::Path) -> Result<(), String> {
    // The caller renames the staged file over the target next: no connection may still hold it.
    wait_for_closes(CLOSE_WAIT);
    if db_schema_is_newer(staged) {
        return Err(NEWER_DB_ERROR.to_string());
    }
    let ours = Connection::open(target).ok();
    let local = ours.as_ref().and_then(|conn| read_settings_row(conn, "main"));
    // No settings on this machine yet: the snapshot still must not bring the denied switches or
    // its autostart registration along, so it gets a fresh install's values.
    let local = local.unwrap_or_default();
    let conn = Connection::open(staged).map_err(|e| e.to_string())?;
    migrate_db(&conn).map_err(|e| e.to_string())?;
    keep_backup_places(ours.as_ref(), &conn).map_err(|e| e.to_string())?;
    drop(ours);
    // A backup's settings row this account cannot open would lock the restored store: this
    // machine's settings stay instead.
    let restored = if read_db_settings(&conn).2 { Some(local.clone()) } else { read_settings_row(&conn, "main") };
    if let Some(mut restored) = restored {
        keep_machine_settings(&local, &mut restored);
        // The same vault in an older state keeps the rows that work now.
        let mut ours = Settings::default();
        carry_vault_keys(&local, &mut ours);
        let mut theirs = Settings::default();
        carry_vault_keys(&restored, &mut theirs);
        vault_rows_for_restore(&ours, &theirs, &mut restored);
        // The restored prompts still have to win over the sync folder.
        restored.sync_restore_owed = sync_enabled(&restored);
        // Readable files of confidential prompts deleted since the snapshot still have to go.
        restored.sync_secret_files.clone_from(&local.sync_secret_files);
        db_write_settings(&conn, &restored).map_err(|e| e.to_string())?;
    }
    Ok(())
}

// Merge only the tables `scope` asks for from `staged` into the live `target` database,
// inside one transaction: any failure leaves `target` untouched. "data" mirrors the tables
// delete_all_data treats as data; "settings" touches only the meta['settings'] row, never
// any other meta row. A table missing from an older backup (e.g. "trash")
// is skipped rather than failing the restore: its live rows stay put.
pub(crate) fn restore_selective(target: &std::path::Path, staged: &std::path::Path, scope: &str) -> Result<(), String> {
    if db_schema_is_newer(target) || db_schema_is_newer(staged) {
        return Err(NEWER_DB_ERROR.to_string());
    }
    let prepare_backup = || -> rusqlite::Result<Vec<String>> {
        let conn = Connection::open(staged)?;
        // An absent table means the backup has no opinion about those live rows.
        let tables = {
            let mut stmt = conn.prepare("SELECT lower(name) FROM sqlite_schema WHERE type = 'table'")?;
            let rows = stmt.query_map([], |r| r.get(0))?;
            rows.collect::<rusqlite::Result<Vec<_>>>()?
        };
        migrate_db(&conn)?;
        Ok(tables)
    };
    let backup_tables = prepare_backup().map_err(|e| e.to_string())?;
    let mut conn = Connection::open(target).map_err(|e| e.to_string())?;
    conn.execute("ATTACH DATABASE ?1 AS backup", [staged.to_string_lossy().to_string()])
        .map_err(|e| e.to_string())?;
    let result: rusqlite::Result<()> = (|| {
        let tx = conn.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
        migrate_db_in_transaction(&tx)?;
        // The backup's rows may be sealed under the backup's own key. They are sealed again under
        // this database's key inside this transaction, so every restored row stays readable here
        // after the backup file is gone. A live database without a key gets one first.
        create_key_in_tx(&tx)?;
        let live_key = load_row_key(&tx);
        let backup_key = load_row_key_schema(&tx, "backup");
        if scope == "data" {
            let backup_has = |table: &str| backup_tables.iter().any(|name| name == table);
            for table in ["prompts", "trash", "prompt_versions", "copy_log", "usage_daily", "clip_inbox"] {
                if !backup_has(table) {
                    // Old snapshots with only copy_log need daily usage to be counted again from it.
                    if table == "usage_daily" && backup_has("copy_log") {
                        tx.execute("DELETE FROM usage_daily", [])?;
                        tx.execute("DELETE FROM meta WHERE key = 'usage_daily_seeded'", [])?;
                    }
                    continue;
                }
                // Use the live table's own column names so a backup cannot supply SQL text.
                let backup_cols = table_columns(&tx, "backup", table)?;
                let shared: Vec<String> = table_columns(&tx, "main", table)?
                    .into_iter()
                    .filter(|c| backup_cols.iter().any(|b| b.eq_ignore_ascii_case(c)))
                    .collect();
                if shared.is_empty() {
                    continue;
                }
                let cols = shared.join(", ");
                tx.execute(&format!("DELETE FROM {table}"), [])?;
                tx.execute(
                    &format!("INSERT INTO {table}({cols}) SELECT {cols} FROM backup.{table}"),
                    [],
                )?;
                // A backup taken before any copy was counted brings an empty daily table. The live
                // seeded marker would then keep the restored copy_log from ever being counted, so it
                // goes and the next read reseeds (an empty copy_log just sets the marker again).
                if SEALED_COLUMNS.iter().any(|(sealed, _)| *sealed == table) {
                    reseal_restored(&tx, &[table], backup_key.as_ref(), live_key.as_ref())?;
                }
                if table == "usage_daily" && tx.query_row("SELECT NOT EXISTS(SELECT 1 FROM usage_daily)", [], |r| r.get::<_, bool>(0))? {
                    tx.execute("DELETE FROM meta WHERE key = 'usage_daily_seeded'", [])?;
                }
            }
            // The vault keys follow the prompts: confidential prompts are sealed with the key derived
            // from the salt of the settings they came with.
            // The same vault in an older state (before a password reset) keeps the rows that work now.
            if let Some(mut local) = read_settings_row(&tx, "main") {
                let theirs = read_settings_row(&tx, "backup").filter(has_vault_keys);
                if let Some(theirs) = &theirs {
                    let mut ours = Settings::default();
                    carry_vault_keys(&local, &mut ours);
                    let mut theirs_vault = Settings::default();
                    carry_vault_keys(theirs, &mut theirs_vault);
                    vault_rows_for_restore(&ours, &theirs_vault, &mut local);
                }
                // The restored prompts still have to win over the sync folder.
                let owed = sync_enabled(&local);
                local.sync_restore_owed |= owed;
                // What was agreed with the folder belongs to the prompts that were replaced.
                let agreed = !std::mem::take(&mut local.sync_agreed).is_empty();
                if owed || agreed || theirs.is_some() {
                    db_write_settings(&tx, &local)?;
                }
            }
        } else if scope == "settings" {
            // The prompts stay, so the vault keys they are sealed with stay too, and so do this machine's
            // network, credential and registration values.
            let local = read_settings_row(&tx, "main");
            // A snapshot row that cannot be read would replace a readable local one and drop the vault
            // keys the kept prompts are sealed with: refuse, the transaction rolls back.
            let backup_has_row: bool =
                tx.query_row("SELECT EXISTS(SELECT 1 FROM backup.meta WHERE key = 'settings')", [], |r| r.get(0))?;
            if backup_has_row && read_settings_row(&tx, "backup").is_none() {
                return Err(rusqlite::Error::InvalidQuery);
            }
            tx.execute(
                "INSERT INTO meta(key, value) SELECT key, value FROM backup.meta WHERE key = 'settings'
                 ON CONFLICT(key) DO UPDATE SET value = excluded.value",
                [],
            )?;
            reseal_restored_settings(&tx, backup_key.as_ref(), live_key.as_ref())?;
            if let Some(mut restored) = read_settings_row(&tx, "main") {
                match local {
                    Some(local) => {
                        keep_machine_settings(&local, &mut restored);
                        // What this library owes its folder does not come from a snapshot.
                        restored.sync_restore_owed = local.sync_restore_owed;
                        restored.sync_unmarks.clone_from(&local.sync_unmarks);
                        restored.sync_secret_files.clone_from(&local.sync_secret_files);
                        restored.sync_folder.clone_from(&local.sync_folder);
                        // The agreements and the deletes owed to the folder travel with the
                        // prompts, which stay.
                        restored.sync_agreed.clone_from(&local.sync_agreed);
                        restored.sync_off_deletes.clone_from(&local.sync_off_deletes);
                        restored.sync_trash_marks.clone_from(&local.sync_trash_marks);
                        clear_vault_keys(&mut restored);
                        carry_vault_keys(&local, &mut restored);
                    }
                    // No settings on this machine yet: the denied rows, the autostart registration and the vault
                    // keys get a fresh install's values.
                    None => {
                        keep_machine_settings(&Settings::default(), &mut restored);
                        restored.sync_restore_owed = false;
                        restored.sync_agreed.clear();
                        restored.sync_off_deletes.clear();
                        restored.sync_trash_marks.clear();
                        restored.sync_unmarks.clear();
                        restored.sync_secret_files.clear();
                        restored.sync_folder = Default::default();
                        clear_vault_keys(&mut restored);
                    }
                }
                db_write_settings(&tx, &restored)?;
            }
        }
        tx.commit()
    })();
    let _ = conn.execute("DETACH DATABASE backup", []);
    if result.is_ok() {
        // Another connection to data.db may still be open when this one closes; its committed pages
        // must reach the main file, because the caller never touches the WAL of a selective restore.
        let _ = conn.query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |_| Ok(()));
    }
    result.map_err(|e| match e {
        rusqlite::Error::InvalidQuery => "backup-schema-mismatch".to_string(),
        e => e.to_string(),
    })
}

// Pure core of backup_contents: everything a snapshot holds, read from an open connection on
// the staged file. Split out so it is testable against a plain fixture database, without an
// AppHandle or a real .gz (as apply_import from import_all, and vacuum_and_check_size from
// do_backup).
pub(crate) fn backup_contents_from(conn: &Connection, folder: &std::path::Path) -> BackupContents {
    let mut written = WrittenRows::new();
    let (prompts, settings, plaintext, failures, _settings_unreadable) = db_load(conn, &mut written);
    // An old snapshot has no trash table, which is not a row that failed to open.
    let trash_failures = match conn.prepare("SELECT data FROM trash") {
        Ok(_) => db_load_trash(conn, &mut written).1,
        Err(_) => 0,
    };
    // Each prompt's most recent edit, from the table the library's "last edited" sort reads,
    // grouped per prompt rather than a single MAX across everything.
    let mut dates: HashMap<String, i64> = HashMap::new();
    if let Ok(mut stmt) = conn.prepare("SELECT prompt_id, MAX(ts) FROM prompt_versions GROUP BY prompt_id") {
        if let Ok(rows) = stmt.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?))) {
            for row in rows.flatten() {
                dates.insert(row.0, row.1);
            }
        }
    }
    let last_change = conn
        .query_row("SELECT MAX(ts) FROM prompt_versions", [], |r| r.get::<_, Option<i64>>(0))
        .unwrap_or(None);
    let mut tag_keys: std::collections::HashSet<String> = std::collections::HashSet::new();
    for p in &prompts {
        for tag in &p.tags {
            tag_keys.insert(tag_key(tag));
        }
    }
    let items = prompts
        .iter()
        .map(|p| BackupContentItem {
            id: p.id.clone(),
            name: p.name.clone(),
            date: dates.get(&p.id).copied(),
            chars: prompt_char_count(p),
            kind: prompt_stat_type(p).to_string(),
        })
        .collect();
    BackupContents {
        entries: prompts.len(),
        views: settings.as_ref().map(|s| s.views.len()).unwrap_or(0),
        tags: tag_keys.len(),
        last_change,
        program_version: fs::read_to_string(folder.join(BACKUP_VERSION_FILE))
            .ok()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty()),
        encrypted: !plaintext,
        unreadable: failures + trash_failures,
        items,
        vault_id: settings.as_ref().and_then(vault_identity),
        vault_other: false,
    }
}

// Everything a snapshot holds, read through the same staged and schema-checked file
// restore_backup/restore_selective open, never a second path onto the raw .gz. Nothing here
// writes: the staged copy is removed once the query is done, success or not.
#[tauri::command]
pub(crate) async fn backup_contents(app: AppHandle, state: State<'_, Db>, name: String) -> Result<BackupContents, String> {
    if !valid_backup_name(&name) {
        return Err("bad-name".into());
    }
    let folder = backups_dir(&app).join(&name);
    let Some(backup_db) = backup_db_file(&folder) else {
        return Err("missing".into());
    };
    let dir = unpack_dir(&data_dir(&app), data_dir_write_blocked_quiet());
    // Off the async runtime: inflating the snapshot (up to its size cap) blocks.
    let mut contents = tauri::async_runtime::spawn_blocking(move || {
        let staged = stage_and_validate_backup(&backup_db, &dir)?;
        let result = Connection::open(&staged)
            .map(|conn| backup_contents_from(&conn, &folder))
            .map_err(|e| e.to_string());
        log_err("backups remove file staged", fs::remove_file(&staged));
        result
    })
    .await
    .map_err(|e| e.to_string())??;
    let live = vault_identity(&lock(&state).settings);
    contents.vault_other = vault_ids_differ(live.as_deref(), contents.vault_id.as_deref());
    Ok(contents)
}

// Restore: snapshot the current store first (safety), then either swap the whole data.db
// (scope "all") or merge just the requested tables in place (scope "data"/"settings"). Either
// way the app relaunches after, so nothing can half-apply.
#[tauri::command]
pub(crate) async fn restore_backup(app: AppHandle, name: String, keep: usize, scope: String) -> Result<(), String> {
    // Off the async runtime: the store-lock wait, the safety snapshot and the inflate all block.
    let worker = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let state = worker.state::<Db>();
        restore_backup_core(worker.clone(), state, name, keep, scope)
    })
    .await
    .map_err(|e| e.to_string())??;
    app.restart();
}

// A prompts.json / settings.json beside the database holds edits from before the restore. Left
// there, the next launch would reconcile it over the restored rows (and the text-recognition
// reload inside the restore would already), so the file of each restored half is renamed aside,
// never deleted, and is no longer owed a removal.
pub(crate) fn set_aside_restored_leftovers(dir: &Path, scope: &str) {
    for (kind, file, restored) in [
        ("prompts", "prompts.json", scope != "settings"),
        ("settings", "settings.json", scope != "data"),
    ] {
        let path = dir.join(file);
        if restored {
            // A file that is held and cannot be renamed now is marked, so no later load reads it
            // over the restored rows.
            match fallback_file_settled(&path) {
                FallbackFile::Own => {
                    let aside = dir.join(format!("{file}.pre-restore-{}", now_ms()));
                    match fs::rename(&path, aside) {
                        Ok(()) => clear_leftover_marks(&path),
                        Err(e) => {
                            append_crash_log(&format!("backups set aside leftover {file}: {e}"));
                            supersede_leftover(&path);
                        }
                    }
                }
                FallbackFile::Unread => supersede_leftover(&path),
                FallbackFile::Absent | FallbackFile::Foreign => {}
            }
            drop_saved_leftovers(dir, &[kind]);
            if kind == "prompts" {
                drop_saved_leftovers(dir, &["trash"]);
            }
        }
    }
}

// The part of a restore the window and the command line share: the undo snapshot of the current
// library, then the staged backup takes its place ("all") or has its tables merged in, and the
// leftover files of the restored halves are set aside. A restore without its own undo point is
// one-way: if the snapshot cannot be written (disk full, permissions, locked file), nothing is
// overwritten. The staged file is gone afterwards either way.
#[allow(clippy::too_many_arguments)]
pub(crate) fn snapshot_and_swap(
    dir: &Path,
    backups_root: &Path,
    keep: usize,
    gfs: Option<GfsConfig>,
    name: &str,
    rotate: bool,
    scope: &str,
    staged: &Path,
) -> Result<(), String> {
    if let Err(e) = do_backup_protecting_at(dir, backups_root, keep, gfs, name, rotate) {
        log_err("backups remove file staged", fs::remove_file(staged));
        return Err(format!("safety-snapshot-failed: {e}"));
    }
    let target = dir.join("data.db");
    if scope == "all" {
        // Writing straight onto data.db truncates it first, so a disk that fills up halfway would
        // leave neither the old nor the restored database: swap via rename instead.
        if let Err(e) = keep_machine_in_staged(&target, staged) {
            log_err("backups remove file staged", fs::remove_file(staged));
            return Err(e);
        }
        if let Err(e) = fs::rename(staged, &target) {
            log_err("backups remove file staged", fs::remove_file(staged));
            return Err(e.to_string());
        }
        // The renamed-in file must not pair with the old database's journal; a selective restore
        // keeps the live database, so its journal may hold committed rows and stays.
        log_err("backups remove file wal", fs::remove_file(dir.join("data.db-wal")));
        log_err("backups remove file shm", fs::remove_file(dir.join("data.db-shm")));
    } else {
        let result = restore_selective(&target, staged, scope);
        log_err("backups remove file staged", fs::remove_file(staged));
        result?;
    }
    set_aside_restored_leftovers(dir, scope);
    Ok(())
}

// The relaunch that follows a restore would cut a running take short, abandon an export or a
// conversion, and close an open editor without the question it asks about unsaved edits.
pub(crate) fn restore_blocker(recording: bool, switching: bool, jobs: usize, editor: bool) -> Option<&'static str> {
    update_blocker(recording, switching, jobs, editor).map(|why| match why {
        "recording-active" => "restore-recording-active",
        "jobs-running" => "restore-jobs-running",
        _ => "restore-editor-open",
    })
}

// Everything a restore does except the relaunch. The command line and the receiver call this,
// answer their caller, and only then restart: a restart inside the call drops the connection
// before any answer is written, and a script would read a working restore as a failure.
pub(crate) fn restore_backup_core(app: AppHandle, state: State<'_, Db>, name: String, keep: usize, scope: String) -> Result<usize, String> {
    if !valid_backup_name(&name) {
        return Err("bad-name".into());
    }
    valid_scope(&scope)?;
    let recording = recording_active(&app) || crate::camera::take_running(&app);
    let jobs = bg_ops_running_besides("restore") + take_moves_running();
    let editor = crate::video_editor::editor_is_open(&app) || crate::snip::snip_editor_has_edits();
    if let Some(why) = restore_blocker(recording, REC_STARTING.load(Ordering::SeqCst), jobs, editor) {
        return Err(why.into());
    }
    // A store another machine holds locked is not ours to overwrite.
    if data_dir_write_blocked(&app) {
        return Err(if newer_database() { NEWER_DB_ERROR } else { "readonly" }.into());
    }
    let Some(backup_db) = backup_db_file(&backups_dir(&app).join(&name)) else {
        return Err("missing".into());
    };
    let dropped;
    {
        let mut store = lock(&state);
        let dir = data_dir(&app);
        // Before anything is written: a refused backup leaves the store and the backup list as they are.
        let (staged, dropped_rows) = stage_restorable_backup(&backup_db, &dir, &scope)?;
        dropped = dropped_rows;
        let ocr_was_on = ocr_index_flag_on(&store);
        let gfs = gfs_from_settings(&store.settings);
        // The safety snapshot is the fallback if the restore goes wrong, so it must carry the
        // collected counters too.
        merge_pending_float_pos(&mut store.settings);
        flush_settings(&app, &store.settings);
        // A restore without its own undo point is one-way: if the snapshot could not be written (disk
        // full, permissions, locked file), stop rather than overwrite the live database with nothing
        // to fall back to.
        let rotate = rotation_allowed_for(&store);
        snapshot_and_swap(&dir, &backups_dir(&app), keep, gfs, &name, rotate, &scope, &staged)?;
        // Every prompt row on disk now comes from the backup. The relaunch rebuilds the store anyway,
        // but a write slipping in before it must not trust any of the old hashes.
        store.forget_written_rows();
        // A restore that brings settings with it may have switched the picture-text
        // index off while the prompts that stay still carry its text.
        if ocr_was_on && scope != "data" {
            // Loaded under the store guard, so without the sweeps that lock the store again.
            let mut fresh = load_store_without_sweeps(&app);
            if clear_ocr_text_if_switched_off(true, &mut fresh) {
                write_ocr_wipe(&app, &fresh, "restore");
            }
        }
        // The store still holds the pre-restore prompts and settings until the relaunch every caller
        // does right after Ok. Writing them back (the exit flush, a hotkey counter, any prompt save)
        // would undo the restore, so every write is refused from here on. Set before the store lock is
        // released.
        DEMO_TRANSITION_LOCKED.store(true, Ordering::Relaxed);
    }
    Ok(dropped)
}
