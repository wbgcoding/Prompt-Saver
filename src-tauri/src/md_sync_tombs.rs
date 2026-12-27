use super::*;

// Delete markers (`<id>.deleted`) and the trash debt that backs them.

// ---- Tombstones ----
//
// A file that simply vanishes tells another instance nothing: it still holds the prompt and
// writes the file again, and the delete is undone. So the delete leaves `<id>.deleted` behind
// (the time as text), written before the prompt's file is removed. An instance that sees one
// for a prompt it holds moves its copy to its own trash and does not write the file; one that
// has acted on a tombstone and later holds the prompt again (a restore from the trash) removes
// it with its next write.

pub(crate) fn sync_tomb_path(dir: &Path, stem: &str) -> PathBuf {
    dir.join(format!("{stem}.deleted"))
}

pub(super) fn sync_tomb_read(path: &Path) -> Option<String> {
    let key = sync_seen_key(path);
    let stamp = sync_stamp_of(path);
    let Some(stamp) = stamp else {
        sync_state().tomb_text.lock().unwrap_or_else(|e| e.into_inner()).remove(&key);
        return None;
    };
    // A stamp that is still within the trust window may be a rewrite in the same tick, so
    // only a settled one stands in for the file's text.
    if sync_stamp_is_settled(&stamp) {
        let cache = sync_state().tomb_text.lock().unwrap_or_else(|e| e.into_inner());
        if let Some((cached, text)) = cache.get(&key) {
            if *cached == stamp {
                return Some(text.clone());
            }
        }
    }
    #[cfg(test)]
    sync_state().tomb_reads.fetch_add(1, Ordering::SeqCst);
    let bytes = read_file_capped(path, 256).ok()?;
    let text = String::from_utf8_lossy(&bytes).trim().to_string();
    sync_state().tomb_text.lock().unwrap_or_else(|e| e.into_inner()).insert(key, (stamp, text.clone()));
    Some(text)
}

pub(super) fn sync_tomb_handled(path: &Path, content: &str) -> bool {
    sync_state().tombs.lock().unwrap_or_else(|e| e.into_inner()).get(&sync_seen_key(path)).is_some_and(|c| c == content)
}

pub(super) fn sync_tomb_note(path: &Path, content: &str) {
    sync_state().tombs.lock().unwrap_or_else(|e| e.into_inner()).insert(sync_seen_key(path), content.to_string());
    sync_tomb_first_seen(path, content);
}

// When this instance first saw this text in this tombstone file (now, if it just did).
pub(super) fn sync_tomb_first_seen(path: &Path, content: &str) -> u64 {
    let mut seen = sync_state().tomb_seen.lock().unwrap_or_else(|e| e.into_inner());
    let entry = seen.entry(sync_seen_key(path)).or_insert_with(|| (content.to_string(), sync_now_secs()));
    if entry.0 != content {
        *entry = (content.to_string(), sync_now_secs());
    }
    entry.1
}

// Leaves the tombstone of a prompt this instance is about to remove from the folder. False
// when it could not be written: the file then stays, and the next sweep tries again.
pub(super) fn sync_tomb_put(dir: &Path, stem: &str) -> bool {
    let path = sync_tomb_path(dir, stem);
    let content = sync_now_secs().to_string();
    if write_bytes_atomic_strict(&path, content.as_bytes()).is_err() {
        append_crash_log(&format!("prompt-sync: the delete marker of {stem} could not be written"));
        return false;
    }
    sync_tomb_note(&path, &content);
    true
}

// Whether the prompt's file may be written. A tombstone this instance has not acted on yet
// blocks it (the poll trashes the copy first); one it has acted on is a prompt that came back
// and is removed here.
pub(super) fn sync_tomb_allows_write(dir: &Path, stem: &str) -> TombWrite {
    let path = sync_tomb_path(dir, stem);
    let Some(content) = sync_tomb_read(&path) else { return TombWrite::Allowed };
    if sync_tomb_handled(&path, &content) {
        // A marker that cannot be removed keeps refusing the write; the next round retries.
        return if fs::remove_file(&path).is_ok() || !path.exists() { TombWrite::Allowed } else { TombWrite::RemovalFailed };
    }
    TombWrite::Refused
}

#[derive(PartialEq)]
pub(super) enum TombWrite {
    Allowed,
    // Another instance deleted the prompt: the poll moves our copy to the trash.
    Refused,
    // The old marker is handled but still in the folder: counted as a failed write.
    RemovalFailed,
}

// The tombstones among the given delete marker files: (prompt id, path, content). The poll's
// directory read names the files, so the folder is not listed a second time.
pub(crate) fn sync_tombs_from(files: &[PathBuf]) -> Vec<(String, PathBuf, String)> {
    let mut out = Vec::new();
    for path in files {
        let Some(stem) = path.file_stem().and_then(|x| x.to_str()).filter(|s| sync_safe_id(s)).map(str::to_string) else { continue };
        if let Some(content) = sync_tomb_read(path) {
            out.push((stem, path.clone(), content));
        }
    }
    out
}

// An old tombstone goes; so does one nobody can read the time from, once its file is as old.
// The time written in it is the writer's clock, which may be off by any amount: it counts only
// together with this instance's own sighting, so a clock that runs behind or ahead cannot make
// a fresh delete look expired.
pub(super) fn sync_tomb_expired(path: &Path, content: &str) -> bool {
    match content.parse::<u64>() {
        Ok(at) => {
            let now = sync_now_secs();
            now.saturating_sub(at) > SYNC_TOMB_SECS && now.saturating_sub(sync_tomb_first_seen(path, content)) > SYNC_TOMB_SECS
        }
        Err(_) => fs::metadata(path)
            .and_then(|m| m.modified())
            .ok()
            .and_then(|t| t.elapsed().ok())
            .is_some_and(|d| d.as_secs() > SYNC_TOMB_SECS),
    }
}

// How many deletes made while the feature is off are remembered; the oldest drop out first.
const SYNC_OFF_DELETES_MAX: usize = 2000;

// A prompt that goes to the trash while the feature is on owes the folder a delete marker. The
// sweep writes it later and in the background, so the debt is kept with the settings: a restart
// before the sweep ran must still know the file left in the folder is this delete's leftover.
// While the feature is off only the id is kept; switching it on turns it into that debt when the
// folder still holds the file.
pub(crate) fn sync_owe_marker(settings: &mut Settings, p: &Prompt) {
    // Deleted again: the marker of this delete is wanted.
    settings.sync_unmarks.remove(&p.id);
    for folder in &mut settings.sync_folder.others {
        folder.unmarks.remove(&p.id);
    }
    if !sync_safe_id(&p.id) {
        return;
    }
    if p.secret {
        // No marker: only the plain file it may have left behind is owed.
        if !settings.sync_secret_files.contains(&p.id) {
            settings.sync_secret_files.push(p.id.clone());
            if settings.sync_secret_files.len() > SYNC_OFF_DELETES_MAX {
                settings.sync_secret_files.remove(0);
            }
        }
        return;
    }
    if sync_enabled(settings) {
        settings.sync_trash_marks.insert(p.id.clone(), 0);
    } else if !settings.sync_off_deletes.contains(&p.id) {
        settings.sync_off_deletes.push(p.id.clone());
        if settings.sync_off_deletes.len() > SYNC_OFF_DELETES_MAX {
            settings.sync_off_deletes.remove(0);
        }
    }
}

// A restore drops what is owed for the delete. The marker that may already lie in the folder has
// to go as well, even when the folder is away now or the app restarts first.
pub(crate) fn sync_owe_unmark(settings: &mut Settings, id: &str) {
    let marked = settings.sync_trash_marks.remove(id).is_some();
    let seen = settings.sync_tomb_seen.get(id).map(|(content, _)| content.clone());
    if marked || seen.is_some() {
        settings.sync_unmarks.insert(id.to_string(), (seen.unwrap_or_default(), sync_now_secs()));
    }
    for folder in &mut settings.sync_folder.others {
        let marked = folder.trash_marks.remove(id).is_some();
        let seen = folder.tomb_seen.get(id).map(|(content, _)| content.clone());
        if marked || seen.is_some() {
            folder.unmarks.insert(id.to_string(), (seen.unwrap_or_default(), sync_now_secs()));
        }
    }
}

// Whether a file's text is a different prompt from the trashed row it shares an id with
// (someone edited it), as against a copy of what the row already says.
pub(super) fn sync_file_differs_from_row(row: &Prompt, content: &str, prompts: &[Prompt]) -> bool {
    let blank = SyncPlacement::default();
    match apply_md_with_tags(row, content, &canonical_tags(prompts)) {
        Some(updated) => prompt_to_md(row, &blank) != prompt_to_md(&updated, &blank),
        None => false,
    }
}

// Whether a file that shows up for an id sitting in this library's trash is a newer state than
// the delete (a restore or an edit made elsewhere) and not the delete's own leftover or a stale
// copy. The evidence: this machine saw the delete marker and it has since gone, or the text
// differs from the trashed prompt.
pub(super) fn sync_restore_evidence(store: &Store, stem: &str, content: &str) -> bool {
    // A marker seen long ago and gone now is as likely to have expired as to have been removed
    // by a restore, so only a recent sighting counts.
    let now = sync_now_secs();
    if store.settings.sync_trash_marks.get(stem).is_some_and(|&seen| seen > 0 && now.saturating_sub(seen) <= SYNC_TOMB_SECS) {
        return true;
    }
    store.trash.iter().find(|p| p.id == stem).is_some_and(|row| sync_file_differs_from_row(row, content, &store.prompts))
}
