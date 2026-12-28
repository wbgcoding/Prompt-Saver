use super::*;

// Which folder the sync is looking at. What is owed for deleted and restored prompts belongs to
// one folder: each carries a random id in a small file of its own, so the same folder is known
// again at another path, and another folder at the same path is not taken for it.

pub(crate) const SYNC_FOLDER_ID_FILE: &str = ".prompt-saver-folder";

// Another folder was left, and nothing tells which one comes next.
const SYNC_FOLDER_UNKNOWN: &str = "?";

// The folders whose marks are kept while another one is in use, oldest dropped first.
const SYNC_FOLDERS_KEPT: usize = 8;

pub(crate) fn sync_folder_id_read(path: &Path) -> Option<String> {
    let text = read_text_capped(path, 64)?;
    let id = text.trim();
    (id.len() == 32 && id.bytes().all(|b| b.is_ascii_hexdigit())).then(|| id.to_string())
}

fn sync_new_folder_id() -> String {
    use std::hash::{BuildHasher, Hasher};
    let part = || std::collections::hash_map::RandomState::new().build_hasher().finish();
    format!("{:016x}{:016x}", part(), part())
}

// The folder's id, written once when it has none. Two machines doing so at once both end up with
// the one that got there first. None (a folder that cannot be read or written) decides nothing.
pub(crate) fn sync_folder_id(dir: &Path) -> Option<String> {
    let path = dir.join(SYNC_FOLDER_ID_FILE);
    if let Some(id) = sync_folder_id_read(&path) {
        return Some(id);
    }
    if path.exists() || !dir.is_dir() {
        return None;
    }
    let id = sync_new_folder_id();
    let tmp = dir.join(format!("{SYNC_FOLDER_ID_FILE}.{id}"));
    if write_bytes_atomic_strict(&tmp, id.as_bytes()).is_err() {
        return None;
    }
    // A link fails when the name is taken. A share without links gets a plain rename.
    if fs::hard_link(&tmp, &path).is_err() && !path.exists() {
        log_err("md_sync_folder rename tmp path", fs::rename(&tmp, &path));
    }
    if tmp.exists() {
        log_err("md_sync_folder remove file tmp", fs::remove_file(&tmp));
    }
    sync_folder_id_read(&path)
}

// Puts the current folder's marks aside and takes up those kept for `next`, if any.
fn sync_swap_folder(settings: &mut Settings, next: &str) {
    let left = SyncFolderMarks {
        id: std::mem::replace(&mut settings.sync_folder.id, next.to_string()),
        trash_marks: std::mem::take(&mut settings.sync_trash_marks),
        unmarks: std::mem::take(&mut settings.sync_unmarks),
        tomb_seen: std::mem::take(&mut settings.sync_tomb_seen),
    };
    let others = &mut settings.sync_folder.others;
    if let Some(pos) = others.iter().position(|f| f.id == next) {
        let back = others.remove(pos);
        settings.sync_trash_marks = back.trash_marks;
        settings.sync_unmarks = back.unmarks;
        settings.sync_tomb_seen = back.tomb_seen;
    }
    // Marks of a folder that was never identified cannot be given back to it.
    let owes = !(left.trash_marks.is_empty() && left.unmarks.is_empty());
    if owes && !left.id.is_empty() && left.id != SYNC_FOLDER_UNKNOWN {
        others.push(left);
        if others.len() > SYNC_FOLDERS_KEPT {
            others.remove(0);
        }
    }
}

// The sync was pointed somewhere else: nothing owed to the old folder is acted on in the new one.
pub(crate) fn sync_leave_folder(settings: &mut Settings) {
    sync_swap_folder(settings, SYNC_FOLDER_UNKNOWN);
}

// The folder gets its id for the first time, or the first time since the sync was pointed at it.
// The marks held now were made for this very folder and stay; older ones kept for it come back.
fn sync_name_folder(settings: &mut Settings, folder: &str) {
    settings.sync_folder.id = folder.to_string();
    let others = &mut settings.sync_folder.others;
    let Some(pos) = others.iter().position(|f| f.id == folder) else { return };
    let back = others.remove(pos);
    for (id, mark) in back.trash_marks {
        settings.sync_trash_marks.entry(id).or_insert(mark);
    }
    for (id, mark) in back.unmarks {
        settings.sync_unmarks.entry(id).or_insert(mark);
    }
    for (id, seen) in back.tomb_seen {
        settings.sync_tomb_seen.entry(id).or_insert(seen);
    }
}

// Looks at which folder this is before anything in it is acted on.
pub(crate) fn sync_note_folder(db: &Mutex<Store>, dir: &Path, host: &dyn SyncRoundHost) {
    let ready = |s: &Store| !s.prompts_locked && sync_enabled(&s.settings);
    if !ready(&db.lock().unwrap_or_else(|e| e.into_inner())) {
        return;
    }
    let Some(folder) = sync_folder_id(dir) else { return };
    let _run = sync_run_lock();
    let (trashed, prompts) = {
        let mut guard = db.lock().unwrap_or_else(|e| e.into_inner());
        let store = &mut *guard;
        if !ready(store) || store.settings.sync_folder.id == folder {
            return;
        }
        let switched = !store.settings.sync_folder.id.is_empty();
        if switched && store.settings.sync_folder.id != SYNC_FOLDER_UNKNOWN {
            sync_swap_folder(&mut store.settings, &folder);
        } else {
            sync_name_folder(&mut store.settings, &folder);
        }
        if switched {
            store.settings.sync_folder.since = sync_now_secs();
        }
        host.save(store, false, true, false);
        if !switched {
            return;
        }
        (sync_slim_prompts(&store.trash), sync_slim_prompts(&store.prompts))
    };
    let marks = db.lock().unwrap_or_else(|e| e.into_inner()).settings.sync_trash_marks.clone();
    let owed = sync_judge_trashed(dir, &trashed, &prompts, &marks);
    if owed.is_empty() {
        return;
    }
    let mut guard = db.lock().unwrap_or_else(|e| e.into_inner());
    let store = &mut *guard;
    let still: Vec<String> = owed.into_iter().filter(|id| store.trash.iter().any(|p| &p.id == id)).collect();
    for id in still {
        store.settings.sync_trash_marks.insert(id, 0);
    }
    host.save(store, false, true, false);
}

// A cloud client may deliver the old copy only after the switch: a file that turns up then, last
// edited before a delete made ahead of the switch, is judged like those that were already there.
// True when the file is such a copy and so no restore.
pub(crate) fn sync_judge_arrived(db: &Mutex<Store>, dir: &Path, stem: &str, prompts: &[Prompt], host: &dyn SyncRoundHost) -> bool {
    let path = dir.join(format!("{stem}.md"));
    let (row, marks) = {
        let store = db.lock().unwrap_or_else(|e| e.into_inner());
        let since = store.settings.sync_folder.since;
        let Some(row) = store.trash.iter().find(|p| p.id == stem && !p.secret && p.trashed_at <= since) else { return false };
        let older = sync_stamp_of(&path).is_some_and(|s| s.mtime_ns / 1_000_000_000 <= u128::from(row.trashed_at));
        if !older || store.settings.sync_trash_marks.contains_key(stem) {
            return false;
        }
        (sync_slim_prompts(std::slice::from_ref(row)), store.settings.sync_trash_marks.clone())
    };
    if sync_judge_trashed(dir, &row, prompts, &marks).is_empty() {
        // The text could not be kept beside it: read again next round.
        sync_requeue_candidates(dir, &[(stem.to_string(), String::new(), false)]);
        return true;
    }
    let mut store = db.lock().unwrap_or_else(|e| e.into_inner());
    if store.trash.iter().any(|p| p.id == stem) {
        store.settings.sync_trash_marks.insert(stem.to_string(), 0);
        host.save(&store, false, true, false);
    }
    true
}

// A folder that knows nothing of a delete made here may hold an older copy of the prompt. A file
// last edited before the delete is that copy: the prompt stays in the trash, the folder gets the
// marker, and text that differs from the trashed row is kept beside it. A newer file is left to
// the poll, which takes it for a restore. Returns the ids that owe the folder a marker.
fn sync_judge_trashed(dir: &Path, trash: &[Prompt], prompts: &[Prompt], marks: &HashMap<String, u64>) -> Vec<String> {
    let mut owed = Vec::new();
    for row in trash.iter().filter(|p| !p.secret && sync_safe_id(&p.id) && !marks.contains_key(&p.id)) {
        let path = dir.join(format!("{}.md", row.id));
        let Some(stamp) = sync_stamp_of(&path) else { continue };
        if stamp.mtime_ns / 1_000_000_000 > u128::from(row.trashed_at) {
            continue;
        }
        let Ok(bytes) = read_file_capped(&path, MAX_SYNC_MD_BYTES) else { continue };
        let Some(content) = sync_decode_text(bytes.clone()) else { continue };
        if !parse_frontmatter(&content).is_some_and(|(fields, _)| md_is_ours(&fields)) {
            continue;
        }
        let key = sync_seen_key(&path);
        sync_known_note(&path);
        sync_seen_lock().insert(key, SyncSeen { stamp, handled: true, hash: sync_hash(&bytes) });
        // Without the copy the file stays where it is, unread and unmarked.
        if sync_file_differs_from_row(row, &content, prompts) && sync_keep_conflict_copy(dir, &row.id, &bytes).is_none() {
            continue;
        }
        if sync_tomb_put(dir, &row.id) {
            log_err("md_sync_folder remove file path", fs::remove_file(&path));
        }
        owed.push(row.id.clone());
    }
    owed
}
