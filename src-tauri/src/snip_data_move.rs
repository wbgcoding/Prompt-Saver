use super::*;

// Moving or deleting the data folder: copying the store, rebasing media paths, the guards.

// The exact folder the last set_data_dir moved AWAY from: the only directory
// delete_data_dir is allowed to clean, so the webview can never point that command
// at another app's folder full of same-named files (settings.json / data.db).
pub(crate) static LAST_OLD_DATA_DIR: Mutex<Option<PathBuf>> = Mutex::new(None);

// Whether two files hold the same bytes, read side by side (recordings are large).
pub(crate) fn same_content(a: &Path, b: &Path) -> std::io::Result<bool> {
    use std::io::BufRead;
    if fs::metadata(a)?.len() != fs::metadata(b)?.len() {
        return Ok(false);
    }
    let open = |p: &Path| fs::File::open(p).map(|f| std::io::BufReader::with_capacity(64 * 1024, f));
    let (mut a, mut b) = (open(a)?, open(b)?);
    loop {
        let (x, y) = (a.fill_buf()?, b.fill_buf()?);
        let n = x.len().min(y.len());
        if n == 0 {
            return Ok(x.len() == y.len());
        }
        if x[..n] != y[..n] {
            return Ok(false);
        }
        a.consume(n);
        b.consume(n);
    }
}

// Recursive copy that never overwrites, used for the folders a data-dir move or adopt brings
// along: a file already there with the same content is kept, one with other content stops the
// copy with AlreadyExists and is named.
pub(crate) fn copy_dir_all(src: &std::path::Path, dst: &std::path::Path) -> std::io::Result<()> {
    copy_dir_placing(src, dst, &mut Vec::new())
}

// `placed` collects what this run created, folders before their content.
fn copy_dir_placing(src: &Path, dst: &Path, placed: &mut Vec<PathBuf>) -> std::io::Result<()> {
    make_folder_placing(dst, placed)?;
    copy_entries_placing(fs::read_dir(src)?, dst, placed)
}

fn make_folder_placing(dst: &Path, placed: &mut Vec<PathBuf>) -> std::io::Result<()> {
    let new_folder = !dst.is_dir();
    fs::create_dir_all(dst)?;
    if new_folder {
        placed.push(dst.to_path_buf());
    }
    Ok(())
}

fn copy_entries_placing(
    entries: impl Iterator<Item = std::io::Result<fs::DirEntry>>,
    dst: &Path,
    placed: &mut Vec<PathBuf>,
) -> std::io::Result<()> {
    for entry in entries {
        let entry = entry?;
        let target = dst.join(entry.file_name());
        if entry.file_type()?.is_dir() {
            copy_dir_placing(&entry.path(), &target, placed)?;
        } else if !target.exists() {
            // Whole or not at all: a cut-off copy would read as other content and stop every retry.
            copy_file_atomic(&entry.path(), &target)?;
            placed.push(target);
        } else if !(target.is_file() && same_content(&entry.path(), &target)?) {
            let message = format!("{} is already there with other content", target.display());
            return Err(std::io::Error::new(std::io::ErrorKind::AlreadyExists, message));
        }
    }
    Ok(())
}

// A snapshot folder in the order that keeps a cut-off copy safe: the owner mark first, so no other
// library takes it for its own, and the database last, as it alone makes the folder a snapshot.
pub(crate) fn place_snapshot_files(src: &Path, dst: &Path, placed: &mut Vec<PathBuf>) -> std::io::Result<()> {
    make_folder_placing(dst, placed)?;
    let mut entries = fs::read_dir(src)?.collect::<std::io::Result<Vec<_>>>()?;
    entries.sort_by_key(|e| {
        let name = e.file_name();
        if name == BACKUP_OWNER_FILE {
            0
        } else if name == BACKUP_DB_GZ || name == "data.db" {
            2
        } else {
            1
        }
    });
    copy_entries_placing(entries.into_iter().map(Ok), dst, placed)
}

// Copies one snapshot folder into the backup folder. A failure takes back what this run placed
// and nothing else, as a second library may have finished its own snapshot in the same folder
// meanwhile. A `resumed` copy keeps everything for the next try.
pub(crate) fn copy_snapshot_dir(src: &Path, dst: &Path, resumed: bool) -> std::io::Result<()> {
    let mut placed = Vec::new();
    let copied = place_snapshot_files(src, dst, &mut placed);
    if copied.is_err() && !resumed {
        for path in placed.iter().rev() {
            if path.is_dir() {
                // Stays while anything else is in it.
                let _ = fs::remove_dir(path);
            } else {
                log_err("backups remove placed file", fs::remove_file(path));
            }
        }
    }
    copied
}

// Second pass over a folder already copied: brings along what was added or finished while the first
// pass ran, by name and size only, so it stays quick for a large library.
fn copy_late_files(src: &Path, dst: &Path) -> std::io::Result<()> {
    fs::create_dir_all(dst)?;
    for entry in fs::read_dir(src)? {
        let entry = entry?;
        let target = dst.join(entry.file_name());
        if entry.file_type()?.is_dir() {
            copy_late_files(&entry.path(), &target)?;
        } else if fs::metadata(&target).map(|m| m.len()).ok() != Some(entry.metadata()?.len()) {
            copy_file_atomic(&entry.path(), &target)?;
        }
    }
    Ok(())
}

// The late pass over every media folder. All of them are tried; the error names those that failed.
fn copy_late_media(src: &Path, dst: &Path) -> Result<(), String> {
    let mut failed = Vec::new();
    for sub in MEDIA_SUBDIRS {
        let from = src.join(sub);
        if !from.is_dir() {
            continue;
        }
        if let Err(e) = copy_late_files(&from, &dst.join(sub)) {
            failed.push(format!("late files in {sub}/ not copied: {e}"));
        }
    }
    if failed.is_empty() {
        Ok(())
    } else {
        Err(failed.join("; "))
    }
}

// What was added to the folder being taken over while the first pass ran comes along before any
// path is changed to point here: the database copied afterwards may already name it.
pub(crate) fn late_media_then_paths(src: &Path, dst: &Path, paths: impl FnOnce() -> Result<(), String>) -> Result<(), String> {
    copy_late_media(src, dst)?;
    paths()
}

// Copy every file a store can consist of into another folder, stopping at the
// first failure. `landed` is set as soon as ANY of them arrived: a half-copied
// destination is no longer the store the caller has in memory, and a caller that
// keeps using the old one would write it straight over the files that did arrive.
#[cfg(test)]
pub(crate) fn copy_store_files(src: &Path, dst: &Path, landed: &mut bool) -> Result<(), String> {
    copy_store_files_from(src, dst, landed, false, &mut Vec::new())
}

// The same for a store another process may be writing to (the installed app running in the
// tray): data.db is read through a connection with VACUUM INTO, a consistent snapshot that holds
// the rows still in its -wal file, instead of a file copy that can be torn or miss them.
pub(crate) fn copy_live_store_files(src: &Path, dst: &Path, landed: &mut bool) -> Result<(), String> {
    copy_store_files_from(src, dst, landed, true, &mut Vec::new())
}

// Copies `from` to `to` through a sibling temp name and renames it into place, so `to` is
// either the old file or the whole new one, never a truncated copy a later run could take for
// a library. The temp is removed on every failure.
fn copy_file_atomic(from: &Path, to: &Path) -> std::io::Result<()> {
    let mut name = to.file_name().unwrap_or_default().to_os_string();
    name.push(".copying");
    let tmp = to.with_file_name(name);
    let _ = fs::remove_file(&tmp);
    // Flushed before the rename: the old folder may be cleaned up right after, so the name must
    // never stand for content still on its way to the disk.
    let placed = fs::copy(from, &tmp).and_then(|_| flush_to_disk(&tmp)).and_then(|_| fs::rename(&tmp, to));
    if placed.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    placed
}

// Flushing needs write access, which a copy of a read-only file does not give.
#[allow(clippy::permissions_set_readonly_false)]
fn flush_to_disk(path: &Path) -> std::io::Result<()> {
    let perms = fs::metadata(path)?.permissions();
    if perms.readonly() {
        let mut writable = perms.clone();
        writable.set_readonly(false);
        fs::set_permissions(path, writable)?;
    }
    let synced = fs::OpenOptions::new().write(true).open(path).and_then(|f| f.sync_all());
    if perms.readonly() {
        fs::set_permissions(path, perms)?;
    }
    synced
}

// Which store files go along, settled before anything is written. A foreign prompts.json or
// settings.json is not part of the store, and one already in the target is never replaced. One of
// the app's own there would be read over the arriving library at the next start, so it stops the
// copy unless it is the very file being brought.
fn store_files_to_copy(src: &Path, dst: &Path) -> Result<Vec<&'static str>, String> {
    // SQLite would replay the journal of a database that is gone into the one that arrives.
    let journal = dst.join("data.db-wal");
    if !dst.join("data.db").exists() && fs::metadata(&journal).is_ok_and(|m| m.len() > 0) {
        return Err("data.db-wal in the target folder belongs to another library".to_string());
    }
    let mut todo = Vec::new();
    for f in STORE_FILES {
        let (from, to) = (src.join(f), dst.join(f));
        if f == "data.db" {
            if from.exists() {
                todo.push(f);
            }
            continue;
        }
        // One already saved into the database is old by now and would undo later changes.
        let brings = from.exists()
            && crate::fallback_file(&from) != crate::FallbackFile::Foreign
            && !crate::leftover_is_owed_removal(&from)
            && !crate::leftover_superseded(&from);
        if !to.exists() {
            if brings {
                todo.push(f);
            }
        } else if brings {
            if !(to.is_file() && same_content(&from, &to).map_err(|e| format!("{f}: {e}"))?) {
                return Err(format!("{f} in the target folder is a different file"));
            }
        } else if crate::fallback_pending(&to) {
            return Err(format!("{f} in the target folder belongs to another library"));
        }
    }
    Ok(todo)
}

// `placed` collects the names of the files that arrived, so a caller that owns the whole
// destination can take them back out again after a later failure.
fn copy_store_files_from(
    src: &Path,
    dst: &Path,
    landed: &mut bool,
    live: bool,
    placed: &mut Vec<&'static str>,
) -> Result<(), String> {
    for f in store_files_to_copy(src, dst)? {
        let from = src.join(f);
        if live && f == "data.db" {
            let tmp = dst.join("data.db.adopting");
            let _ = fs::remove_file(&tmp);
            // The running copy may be mid-write: wait for its lock like the app's own connections.
            let snap = open_db_readonly(&from)
                .and_then(|c| c.execute("VACUUM INTO ?1", params![tmp.to_string_lossy()]).map(|_| ()))
                .map_err(|e| e.to_string());
            let copied = snap.and_then(|_| copy_file_atomic(&tmp, &dst.join(f)).map_err(|e| e.to_string()));
            let _ = fs::remove_file(&tmp);
            copied?;
        } else {
            copy_file_atomic(&from, &dst.join(f)).map_err(|e| e.to_string())?;
        }
        *landed = true;
        placed.push(f);
    }
    Ok(())
}

// The store copy of a data folder move. The target held no data.db (otherwise the move adopts
// it), so on a failure everything that arrived is taken back out: a leftover data.db would be
// adopted by the retry as the user's library.
fn copy_store_files_or_undo(src: &Path, dst: &Path) -> Result<Vec<&'static str>, String> {
    let mut landed = false;
    let mut placed = Vec::new();
    let copied = copy_store_files_from(src, dst, &mut landed, false, &mut placed);
    if copied.is_err() {
        remove_placed(dst, &placed);
    }
    copied.map(|_| placed)
}

fn remove_placed(dst: &Path, placed: &[&'static str]) {
    for f in placed {
        let _ = fs::remove_file(dst.join(f));
    }
}

// Folds the WAL into data.db. A busy answer (another connection still reads an old
// snapshot) means rows may remain only in the -wal file, which the single-file copy
// of the move would miss and the later cleanup would delete: retried briefly, then
// the move is aborted.
pub(crate) fn checkpoint_wal(c: &Connection, tries: u32) -> Result<(), String> {
    for attempt in 0..tries.max(1) {
        let busy: i64 = c
            .query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |r| r.get(0))
            .map_err(|e| e.to_string())?;
        if busy == 0 {
            return Ok(());
        }
        if attempt + 1 < tries {
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
    }
    Err("the data folder is still in use".to_string())
}

// The final checkpoint of a move. A database that cannot be opened for it ends the move too.
pub(crate) fn checkpoint_dir(dir: &Path) -> Result<(), String> {
    let conn = db_conn_at(dir).ok_or("the data folder is still in use")?;
    checkpoint_wal(&conn, 10)
}

// Whether delete_data_dir may clean `dir`: only the folder the last move came from, and
// never the folder the app is using right now, whatever the remembered one says.
pub(crate) fn data_dir_cleanup_allowed(dir: &Path, last_old: Option<&Path>, live: &Path) -> bool {
    if path_matches_configured_dir(dir, live) {
        return false;
    }
    last_old.is_some_and(|p| p == dir)
}

// Subfolders of the data folder that hold files stored rows refer to by absolute path:
// attachments (files/) and raw recordings not saved elsewhere yet (recordings/).
const MEDIA_SUBDIRS: [&str; 2] = ["files", "recordings"];

// Attachments and recordings of `current` into `new`, for a folder move and for adopting another
// library. In place before the store goes live, so a failure leaves the store in use as it was.
// Returns what it placed, for a caller whose later step fails; a failure here takes it back itself:
// a file caught while still growing would stop every retry as other content.
pub(crate) fn copy_media_subdirs(current: &Path, new: &Path) -> Result<Vec<PathBuf>, String> {
    let mut placed = Vec::new();
    for sub in MEDIA_SUBDIRS {
        let from = current.join(sub);
        if !from.is_dir() {
            continue;
        }
        // Copying a directory into its own descendant would recurse forever, and a later
        // cleanup of the old folder would delete the new one along with it.
        if path_is_inside_dir(new, &from) {
            remove_placed_media(&placed);
            return Err(format!("the new folder lies inside {sub}/, which has to be copied"));
        }
        if let Err(e) = copy_dir_placing(&from, &new.join(sub), &mut placed) {
            remove_placed_media(&placed);
            return Err(format!("copy {sub}/: {e}"));
        }
    }
    Ok(placed)
}

// Takes back what copy_media_subdirs placed; a folder goes only once it is empty.
pub(crate) fn remove_placed_media(placed: &[PathBuf]) {
    for path in placed.iter().rev() {
        let _ = if path.is_dir() { fs::remove_dir(path) } else { fs::remove_file(path) };
    }
}

// Points what the live store names below `old` at the same files in `new`, and saves it.
pub(crate) fn rebase_live_store_media(app: &AppHandle, store: &mut Store, old: &Path, new: &Path) -> Result<(), String> {
    if store.prompts_locked {
        return Err("the stored prompts are unreadable and cannot be rewritten".to_string());
    }
    let changed = rebase_store_media(&mut store.prompts, &mut store.trash, &mut store.settings, old, new);
    if (changed.prompts && !save_prompts(app, store))
        || (changed.trash && !save_trash(app, store))
        || (changed.settings && !save_settings(app, &store.settings))
    {
        return Err("the updated paths could not be saved".to_string());
    }
    Ok(())
}

// A path split into its components for comparison: either separator, no empty or "." parts, and
// a leading verbatim marker dropped. Case is kept; callers compare it folded, like Windows does.
pub(crate) fn split_path_parts(p: &str) -> Vec<String> {
    let s = p.replace('\\', "/");
    let s = s.strip_prefix("//?/").unwrap_or(&s);
    // The verbatim spelling of a share names the same host and share as the plain one, so its
    // parts start at the server too.
    let s = match s.get(..4) {
        Some(head) if head.eq_ignore_ascii_case("unc/") => &s[4..],
        _ => s,
    };
    s.split('/').filter(|c| !c.is_empty() && *c != ".").map(str::to_string).collect()
}

fn parts_start_with(path: &[String], prefix: &[String]) -> bool {
    path.len() >= prefix.len() && path.iter().zip(prefix).all(|(a, b)| a.to_lowercase() == b.to_lowercase())
}

// Whether `child` is `parent` or lies below it, compared on spelling only (case and separators
// ignored), for folders that may not exist.
pub(crate) fn path_is_inside_dir(child: &Path, parent: &Path) -> bool {
    let p = split_path_parts(&parent.to_string_lossy());
    !p.is_empty() && parts_start_with(&split_path_parts(&child.to_string_lossy()), &p)
}

// Moves a stored absolute path from `<old>/files` or `<old>/recordings` onto the same place
// below `new`. None when the path is somewhere else (a foreign file stays where it is), or when
// it climbs out with ".." (it would resolve to another file under the new root).
pub(crate) fn rebase_media_path(path: &str, old: &Path, new: &Path) -> Option<String> {
    let old_parts = split_path_parts(&old.to_string_lossy());
    if old_parts.is_empty() {
        return None;
    }
    let parts = split_path_parts(path);
    for sub in MEDIA_SUBDIRS {
        let mut prefix = old_parts.clone();
        prefix.push(sub.to_string());
        if !parts_start_with(&parts, &prefix) {
            continue;
        }
        let rest = &parts[prefix.len()..];
        if rest.iter().any(|c| c == "..") {
            return None;
        }
        let mut out = new.join(sub);
        for c in rest {
            out.push(c);
        }
        return Some(out.to_string_lossy().to_string());
    }
    None
}

// Which parts of the store a rebase changed, so only those are written again.
#[derive(Default, Debug, PartialEq, Eq)]
pub(crate) struct MediaRebase {
    pub(crate) prompts: bool,
    pub(crate) trash: bool,
    pub(crate) settings: bool,
}

fn rebase_field(field: &mut String, old: &Path, new: &Path) -> bool {
    match rebase_media_path(field, old, new) {
        Some(moved) if moved != *field => {
            *field = moved;
            true
        }
        _ => false,
    }
}

fn rebase_prompt_rows(rows: &mut [Prompt], old: &Path, new: &Path) -> bool {
    let mut changed = false;
    for p in rows.iter_mut() {
        changed |= rebase_field(&mut p.file_path, old, new);
        changed |= rebase_field(&mut p.icon_path, old, new);
    }
    changed
}

// Every persisted field that can name a file below the old data folder: the attachment and
// icon paths of prompts and trash, and the settings' free-text options (a custom recording or
// screenshot folder can be one of the app's own subfolders). Pure, so a test can run it
// without an AppHandle.
pub(crate) fn rebase_store_media(
    prompts: &mut [Prompt],
    trash: &mut [Prompt],
    settings: &mut Settings,
    old: &Path,
    new: &Path,
) -> MediaRebase {
    let mut out = MediaRebase {
        prompts: rebase_prompt_rows(prompts, old, new),
        trash: rebase_prompt_rows(trash, old, new),
        settings: false,
    };
    for v in settings.ui_texts.values_mut() {
        out.settings |= rebase_field(v, old, new);
    }
    out
}

// The disk half of a data-folder move, free of the AppHandle so the order of its steps is
// testable: flush the live state into the folder being left, copy the store across, point
// future launches at the new folder, and only then mark the old folder as the one
// delete_data_dir may clean. Any failed step aborts the move with that permission unset,
// since until the copy is complete the old folder may hold the only copy. flush persists the
// live store into `current`; rebind runs once the process writes to a different file and
// is told whether the target's own library is adopted, while saves are still refused.
// Returns whether the target already held a store that was adopted as is; the in-memory
// store then describes the other library and must be reloaded. After a copy (not an adoption)
// rebase repoints the stored attachment paths at the new folder; if it fails, the old folder
// is not offered for cleanup, since files/ and recordings/ there are what those rows still name.
pub(crate) fn move_store_dir(
    current: &Path,
    new: &Path,
    pointer_dir: &Path,
    flush: &mut dyn FnMut() -> Result<(), String>,
    rebind: &mut dyn FnMut(bool),
    rebase: &mut dyn FnMut() -> Result<(), String>,
) -> Result<bool, String> {
    // The same folder under another spelling (casing, a trailing separator) is no
    // move: treating it as one would mark the live folder as the redundant old copy.
    if path_matches_configured_dir(new, current) {
        return Ok(false);
    }
    // delete_data_dir removes backups/ of the old folder whole, so a store inside it would be
    // wiped with it (adopted or copied alike).
    if path_is_inside_dir(new, &current.join("backups")) {
        return Err("the new folder lies inside backups/, which the cleanup deletes".to_string());
    }
    // The cleanup also removes the old media folders, so a target inside one of them is refused
    // too, also when it already holds a library that would be adopted (no copy step checks it then).
    for sub in MEDIA_SUBDIRS {
        if path_is_inside_dir(new, &current.join(sub)) {
            return Err(format!("the new folder lies inside {sub}/, which has to be copied"));
        }
    }
    // From the end of the flush to the pointer write no database write may reach the folder
    // being left (see DATA_MOVE_IN_PROGRESS). The gate clears itself on every way out; the
    // success path releases it right after the pointer write, before the rebase needs to save.
    let gate = DataMoveWriteGate;
    flush()?;
    DATA_MOVE_IN_PROGRESS.store(true, Ordering::SeqCst);
    // Adopt an existing store in the target, otherwise copy ours across, aborting before the
    // redirect pointer is written so a launch is never pointed at a truncated store. All store
    // files are copied, a legacy prompts.json or settings.json that was never imported included,
    // because delete_data_dir removes the app's data from the old folder right after.
    let adopted = new.join("data.db").exists();
    let mut all_copied = true;
    let mut placed = Vec::new();
    let mut media = Vec::new();
    if !adopted {
        // Checked before the large folders are copied; the store copy below checks again.
        store_files_to_copy(current, new).map_err(|e| format!("copy store: {e}"))?;
        // Attachments and unsaved recordings come first and are critical: stored rows name them
        // by absolute path and the cleanup deletes the old copies. Copying them before the store
        // also means a failure leaves no data.db behind that a retry would take for a library
        // to adopt.
        media = copy_media_subdirs(current, new)?;
        // Bring the local backup history along, or the Backup panel shows no snapshots at the new
        // location while the old backups/ folder is offered for deletion. A copy that fails does not
        // stop the move, but then the old folder keeps the only copy and is not offered. Another file
        // in the way does stop it: before the store, so the target holds no library yet.
        let old_backups = current.join("backups");
        // A target inside old_backups is refused above, so the copy cannot recurse into itself.
        if old_backups.is_dir() {
            if let Err(e) = copy_dir_all(&old_backups, &new.join("backups")) {
                if e.kind() == std::io::ErrorKind::AlreadyExists {
                    remove_placed_media(&media);
                    return Err(format!("copy backups/: {e}"));
                }
                append_crash_log(&format!("data dir move: could not copy backups/, old folder kept ({e})"));
                all_copied = false;
            }
        }
        // The copies of an unreadable database may hold the only rows from before, and the cleanup
        // deletes them, so they come along or the old folder stays.
        for (_, from) in crate::locked_backups(current) {
            let to = new.join(from.file_name().unwrap_or_default());
            let there = if to.exists() { same_content(&from, &to) } else { copy_file_atomic(&from, &to).map(|_| true) };
            if !matches!(there, Ok(true)) {
                append_crash_log(&format!("data dir move: {} not copied, old folder kept", from.display()));
                all_copied = false;
            }
        }
        placed = copy_store_files_or_undo(current, new).map_err(|e| {
            remove_placed_media(&media);
            format!("copy store: {}", e)
        })?;
    }
    rebind(adopted);
    // Point future launches at the new folder (pointer lives in the canonical dir).
    let pointer_written = write_bytes_atomic(&pointer_dir.join("datapath"), new.to_string_lossy().as_bytes());
    drop(gate);
    if let Err(e) = pointer_written {
        // The app stays in the old folder: the copy would be adopted by a retry in place of
        // whatever is changed until then.
        remove_placed(new, &placed);
        remove_placed_media(&media);
        return Err(e.to_string());
    }
    // A record left over from a demo would send a later `--demo-off` back to the folder of then.
    if let Err(e) = fs::remove_file(pointer_dir.join(DEMO_POINTER_BACKUP)) {
        if e.kind() != std::io::ErrorKind::NotFound {
            append_crash_log(&format!("data dir move: old demo record not removed ({e})"));
        }
    }
    // The app went on running during the copy: a picture attached in that time lies only in the old
    // folder. From here on every new file goes to the new one.
    if !adopted {
        if let Err(e) = copy_late_media(current, new) {
            append_crash_log(&format!("data dir move: old folder kept ({e})"));
            all_copied = false;
        }
    }
    // Everything the move consists of has landed, so the folder we came from is now
    // a redundant copy: and the only one delete_data_dir is allowed to clean. An adopted
    // library took nothing along, so the old folder stays the only copy of what is in it.
    *LAST_OLD_DATA_DIR.lock().unwrap_or_else(|e| e.into_inner()) = (!adopted && all_copied).then(|| current.to_path_buf());
    if !adopted {
        if let Err(e) = rebase() {
            // The rows could not be repointed (save failed, or a locked store cannot be rewritten),
            // so they still name files/ and recordings/ in the old folder: refuse its cleanup.
            *LAST_OLD_DATA_DIR.lock().unwrap_or_else(|e| e.into_inner()) = None;
            append_crash_log(&format!("data dir move: attachment paths not updated, old folder kept ({e})"));
        }
    }
    Ok(adopted)
}

// Redirect the store to a new folder (applies on next launch). Adopts an existing
// store in the target if present, otherwise copies the current one across. The old
// data is left untouched; the caller may offer to delete it. Returns the old path.
#[tauri::command]
pub(crate) async fn set_data_dir(app: AppHandle, dir: String) -> Result<String, String> {
    let trimmed = dir.trim();
    if trimmed.is_empty() {
        return Err("empty path".to_string());
    }
    refuse_during_demo(&default_data_dir(&app))?;
    // One move at a time: a second pick while the first still copies would race it on the same files.
    // Claimed before the capture check: a take that starts now announces itself first and looks for
    // this claim second, so one of the two sides always sees the other.
    if DATA_MOVE_BUSY.compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst).is_err() {
        return Err("data-move-busy".to_string());
    }
    let guard = DataMoveGuard;
    // A live capture writes into the folder being left: moving it under the encoder would lose
    // the take. Checked before the pick is consumed, so the user can retry after stopping.
    // The state is read twice: a start publishes its session before it drops REC_STARTING.
    if recording_active(&app) || REC_STARTING.load(Ordering::SeqCst) || recording_active(&app)
        || crate::camera::take_running(&app)
    {
        return Err("data-move-recording".to_string());
    }
    // A video still being processed lands in the folder being left, after the copy.
    // So does a recording on its way to another drive, and a prompt still being saved has its
    // attachment there while the rebase cannot see it yet.
    if prompt_save_running() || bg_ops_running_count() > 0 || video_jobs_running() > 0 || take_moves_running() > 0 {
        return Err("data-move-jobs".to_string());
    }
    if !consume_granted_dir(Path::new(trimmed), "data") {
        return Err("dir-not-picked".to_string());
    }
    let new = PathBuf::from(trimmed);
    // The copy of a large library, the checkpoint and the rebase block for as long as the disk
    // takes, so they run off the async runtime. The guard moves along and is released when the
    // work ends, whichever way it ends.
    tauri::async_runtime::spawn_blocking(move || {
        let _guard = guard;
        move_data_dir_blocking(&app, new)
    })
    .await
    .map_err(|e| e.to_string())?
}

// Clears DATA_MOVE_IN_PROGRESS when move_store_dir ends, whichever way it ends.
pub(crate) struct DataMoveWriteGate;

impl Drop for DataMoveWriteGate {
    fn drop(&mut self) {
        DATA_MOVE_IN_PROGRESS.store(false, Ordering::SeqCst);
    }
}

// Closes the write gate for a move unless a prompt save is on its way. Order: a save counts itself
// first and reads the gate second, the move closes the gate first and reads the count second, so one
// of the two always sees the other. Neither waits for the other, so holding the store lock here
// cannot deadlock.
pub(crate) fn close_gate_unless_saving(gate: &AtomicBool) -> Result<(), String> {
    gate.store(true, Ordering::SeqCst);
    if prompt_save_running() {
        gate.store(false, Ordering::SeqCst);
        return Err("data-move-jobs".to_string());
    }
    Ok(())
}

// Lets exactly one data folder move run at a time; set by set_data_dir, cleared on drop.
pub(crate) static DATA_MOVE_BUSY: AtomicBool = AtomicBool::new(false);

pub(crate) struct DataMoveGuard;

impl Drop for DataMoveGuard {
    fn drop(&mut self) {
        DATA_MOVE_BUSY.store(false, Ordering::SeqCst);
    }
}

// The disk part of set_data_dir, in its fixed order: flush, copy, pointer write, rebase.
fn move_data_dir_blocking(app: &AppHandle, new: PathBuf) -> Result<String, String> {
    let state = app.state::<Db>();
    fs::create_dir_all(&new).map_err(|e| e.to_string())?;
    let current = data_dir(app);
    let old = current.to_string_lossy().to_string();
    if path_matches_configured_dir(&new, &current) {
        return Ok(old);
    }
    // Flush the live state into the folder being left; a failure fails the whole move, since
    // the copy would otherwise carry a stale store while the cleanup deletes the only place the
    // newer state existed.
    let mut flush = || -> Result<(), String> {
        {
            let store = lock(&state);
            // A locked store refuses prompt writes on purpose; its unreadable rows are still in the
            // file and the copy brings them along. That is not a failed flush.
            if !store.prompts_locked && !save_prompts(app, &store) {
                return Err("the prompts could not be saved to the folder being left".to_string());
            }
            if !save_settings(app, &store.settings) {
                return Err("the settings could not be saved to the folder being left".to_string());
            }
            // Set while the store lock is still held, so no save can slip in between the flush and
            // the gate. From here no other writer may touch the folder; move_store_dir clears this
            // on every way out. The checkpoint opens its own connection, as db_conn now refuses.
            close_gate_unless_saving(&DATA_MOVE_IN_PROGRESS)?;
        }
        // A job that already holds a connection would go on writing into the file being copied.
        if !wait_for_closes(CLOSE_WAIT) {
            return Err("the data folder is still in use".to_string());
        }
        // Fold the WAL back into data.db so the single-file copy is complete
        // (recent copy_log appends can otherwise still live in data.db-wal).
        checkpoint_dir(&data_dir(app))
    };
    // From the next db_conn on, "the database" is a different file (just copied or already
    // there), which the old folder's row hashes do not describe.
    // An adopted library is not the one in memory: no save may reach it until the swap below.
    let mut refuse_saves = None;
    let mut rebind = |adopted: bool| {
        refuse_saves = adopted.then(crate::ReloadSaveBlock::raise);
        lock(&state).forget_written_rows();
    };
    // After the pointer write data_dir() answers with the new folder, so these saves land there.
    let mut rebase = || -> Result<(), String> {
        rebase_live_store_media(app, &mut lock(&state), &current, &new)?;
        // Saved editor work names its source file too. Losing it only costs the saved edits, so a
        // failure here does not keep the old folder.
        if let Some(c) = db_conn(app) {
            if let Err(e) = rebase_edit_state(&c, &current, &new) {
                append_crash_log(&format!("data dir move: saved editor state not updated ({e})"));
            }
        }
        Ok(())
    };
    let adopted = move_store_dir(&current, &new, &default_data_dir(app), &mut flush, &mut rebind, &mut rebase)?;
    if adopted {
        // The folder already held a library, and data_dir() points here: the in-memory store from
        // the folder just left would be written over it (or merge both libraries). Load what is
        // really in the new folder. Saves stay refused while it is read, as for a takeover reload.
        swap_in_fresh_store(&state, || load_store(app));
        drop(refuse_saves);
        crate::search_index::warm_up_in_background(app);
        crate::apply_capture_tools_state(app);
        crate::store::refresh_after_store_swap(app);
    }
    // Re-run the lock decision for the folder just entered, like a fresh load_store(), so a
    // move into or out of a folder someone else holds takes effect at once.
    acquire_data_dir_lock(&new);
    Ok(old)
}

// Copies and leftovers the app makes of its store files: locked and pre-restore copies, files it
// set aside, staging files of a restore, takeover or move, and atomic-write temps. One list for
// the folder clean-up and the data wipe; a name it does not match may be the user's.
pub(crate) fn is_store_side_file(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    let digits = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
    if lower == "data.db.locked.bak" || lower.strip_prefix("data.db.locked.").and_then(|r| r.strip_suffix(".bak")).is_some_and(digits) {
        return true;
    }
    if lower == "data.db.adopting" || lower == "data.db.adopting-journal" {
        return true;
    }
    // A staged restore: the fixed name of older builds or the one with an id, and its companions.
    // A backup's raw copy is named the same way.
    if let Some(rest) = lower.strip_prefix(STAGED_BACKUP_PREFIX).or_else(|| lower.strip_prefix(crate::backups::STAGED_RESTORE_PREFIX)) {
        let rest = ["-wal", "-shm", "-journal"].iter().find_map(|s| rest.strip_suffix(s)).unwrap_or(rest);
        return rest.is_empty()
            || rest.strip_prefix("-p").and_then(|id| id.split_once('_')).is_some_and(|(a, b)| digits(a) && digits(b));
    }
    STORE_FILES.iter().any(|store| {
        let Some(rest) = lower.strip_prefix(store) else { return false };
        rest == ".tmp"
            || rest == ".copying"
            || (rest.starts_with(".tmp-") && is_atomic_temp_name(name))
            || (*store != "data.db" && rest == ".superseded")
            || (*store != "data.db" && [".superseded-", ".pre-restore-", ".unreadable-"].iter().any(|p| rest.strip_prefix(p).is_some_and(digits)))
    })
}

// Whether a file name is something the app itself wrote into its data folder: the store
// files and their side files, the export journal, the folder lock, an owed repack, the redirect
// pointer and vault backups. Anything else is the user's.
pub(crate) fn is_app_data_file(name: &str, keep_pointer: bool) -> bool {
    let lower = name.to_lowercase();
    if lower == "datapath" {
        return !keep_pointer;
    }
    if lower.ends_with(".psb") {
        return true;
    }
    let known = [
        "data.db", "data.db-wal", "data.db-shm", "prompts.json", "settings.json", "export-staging.txt", DATA_DIR_LOCK_FILE,
        crate::data_cmds::SCRUB_PENDING_FILE,
    ];
    known.iter().any(|k| lower == *k) || crate::store::is_takeover_marker_name(&lower) || is_store_side_file(name)
}

// Removes what the app created inside a data folder and nothing else: the store files and
// their leftovers, vault backups, the pointer (unless it is the live redirect), and the
// snapshots in backups/ and the app's own files in files/ and recordings/. Vault files (.psb) and
// whatever else the app did not create stay, and a folder goes only when it is empty afterwards.
// True when everything of the app's went.
pub(crate) fn remove_app_data_in(dir: &Path, keep_pointer: bool) -> bool {
    wait_for_closes(CLOSE_WAIT); // a connection still closing holds data.db
    let Ok(rd) = fs::read_dir(dir) else { return false };
    let mut ok = true;
    for e in rd.flatten() {
        let name = e.file_name().to_string_lossy().to_string();
        let path = e.path();
        let is_dir = e.file_type().map(|t| t.is_dir()).unwrap_or(false);
        if is_dir {
            ok &= match name.to_lowercase().as_str() {
                "backups" => remove_snapshots_in(&path),
                "files" => remove_own_files_in(&path, is_attachment_copy_name),
                "recordings" => {
                    let discarded = path.join(crate::stats::DISCARD_SUBDIR);
                    let trash = !discarded.is_dir() || remove_own_files_in(&discarded, is_app_recording_name);
                    remove_own_files_in(&path, is_app_recording_name) && trash
                }
                _ => true,
            };
        } else if matches!(name.to_ascii_lowercase().as_str(), "prompts.json" | "settings.json") {
            // Another program's file of that name stays.
            match crate::fallback_file(&path) {
                crate::FallbackFile::Own => ok &= fs::remove_file(&path).is_ok(),
                crate::FallbackFile::Unread => ok = false,
                _ => {}
            }
        } else if is_app_data_file(&name, keep_pointer) && !name.to_ascii_lowercase().ends_with(".psb") {
            ok &= fs::remove_file(&path).is_ok();
        }
    }
    if ok && fs::read_dir(dir).map(|mut r| r.next().is_none()).unwrap_or(false) {
        let _ = fs::remove_dir(dir);
    }
    ok
}

// Removes the files `own` names, then the folder itself if that left it empty. Folders and links
// inside stay.
fn remove_own_files_in(dir: &Path, own: fn(&str) -> bool) -> bool {
    let Ok(rd) = fs::read_dir(dir) else { return false };
    let mut ok = true;
    for e in rd.flatten() {
        if e.file_type().is_ok_and(|t| t.is_file()) && own(&e.file_name().to_string_lossy()) {
            ok &= fs::remove_file(e.path()).is_ok();
        }
    }
    let _ = fs::remove_dir(dir); // fails while something of the user is in it
    ok
}

// The same for the backup folder, where only real snapshots are the app's to remove.
fn remove_snapshots_in(dir: &Path) -> bool {
    let Ok(rd) = fs::read_dir(dir) else { return false };
    let mut ok = true;
    for e in rd.flatten() {
        if e.file_type().is_ok_and(|t| t.is_dir()) && is_snapshot_dir(&e) {
            ok &= fs::remove_dir_all(e.path()).is_ok();
        }
    }
    let _ = fs::remove_dir(dir);
    ok
}

// Whether the folder the last move came from holds nothing but copies, so the window may offer
// to delete it.
#[tauri::command]
pub(crate) fn old_data_deletable(path: String) -> bool {
    LAST_OLD_DATA_DIR.lock().unwrap_or_else(|e| e.into_inner()).as_deref() == Some(Path::new(&path))
}

// Delete what the app stored in a folder (old location after a move). Only ever the folder
// the last move came from, and only entries the app created there (see remove_app_data_in).
#[tauri::command]
pub(crate) async fn delete_data_dir(app: AppHandle, path: String) -> bool {
    let dir = PathBuf::from(&path);
    let last_old = LAST_OLD_DATA_DIR.lock().unwrap_or_else(|e| e.into_inner()).clone();
    // A share spelling that is not the remembered old folder is refused on its text, before
    // anything asks the file system about it.
    if crate::paths::is_network_path(&path) && last_old.as_deref() != Some(dir.as_path()) {
        return false;
    }
    // Only ever clean the folder set_data_dir just moved away from: never an
    // arbitrary webview-supplied directory that happens to hold same-named files.
    if !data_dir_cleanup_allowed(&dir, last_old.as_deref(), &data_dir(&app)) {
        return false;
    }
    if !dir.is_dir() {
        return false;
    }
    // The pointer in the canonical folder is what sends the next launch to the new location.
    let keep_pointer = path_matches_configured_dir(&dir, &default_data_dir(&app));
    remove_app_data_in(&dir, keep_pointer)
}
