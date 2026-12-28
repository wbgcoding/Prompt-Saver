use super::*;

// Writing the library into the folder: the run lock, the flush queue, the orphan sweep.

// One writer at a time into the sync folder: the background flush, activation write, folder
// change and the poll's file scan all take this around their file I/O, never the store
// lock. A slow share then only delays the next sync run instead of freezing every window.
pub(crate) static SYNC_RUN: Mutex<()> = Mutex::new(());

pub(crate) fn sync_run_lock() -> std::sync::MutexGuard<'static, ()> {
    SYNC_RUN.lock().unwrap_or_else(|e| e.into_inner())
}

// An oversized file is skipped on every write round; the log names it once per session.
static TOO_LARGE_LOGGED: Mutex<Option<std::collections::HashSet<String>>> = Mutex::new(None);

pub(crate) fn log_too_large_once(filename: &str) -> bool {
    let mut seen = TOO_LARGE_LOGGED.lock().unwrap_or_else(|e| e.into_inner());
    if !seen.get_or_insert_with(Default::default).insert(filename.to_string()) {
        return false;
    }
    append_crash_log(&format!("prompt-sync: {filename} is too large to compare, left untouched"));
    true
}

// Takes owned data rather than a &Store borrow: the per-prompt file I/O (a read to compare,
// sometimes a write, for every eligible prompt) scales with the library on every save, and
// the callers all hold the store mutex. spawn_sync_write_all clones what it needs and runs
// this on a blocking task after the lock is dropped; activating the feature calls it
// directly.
// Returns how many files could not be written. A sync folder that silently stays empty is
// the worst outcome here, so every failure is logged and the count lets the caller the user
// is waiting on say so.
pub(crate) fn sync_write_all_impl(app: &AppHandle, prompts: &[Prompt], settings: &Settings) -> usize {
    sync_write_all_with(app, prompts, settings, sync_write_all_core)
}

// The write an activation or a folder switch makes: it has just read the folder itself, so
// the hold on writes before the first read does not apply. Held back, it would report a
// failed write for a folder that was never tried.
pub(crate) fn sync_write_all_now(app: &AppHandle, prompts: &[Prompt], settings: &Settings) -> usize {
    sync_write_all_with(app, prompts, settings, sync_write_all_now_core)
}

// Told (id, file byte hash, render hash) for every file that holds what the library renders.
pub(crate) type SyncAgreedNote<'a> = dyn Fn(&str, u64, u64) + 'a;

type SyncWriteCore = fn(&Path, &[Prompt], &Settings, &dyn Fn(&str) -> bool, &dyn Fn() -> bool, &SyncAgreedNote) -> usize;

fn sync_write_all_with(
    app: &AppHandle,
    prompts: &[Prompt],
    settings: &Settings,
    core: SyncWriteCore,
) -> usize {
    if !sync_enabled(settings) {
        return 0;
    }
    // See strip_data_dir_prefix's own comment: an attachment reference written
    // to a synced .md file must never carry an absolute demo-dir path either.
    let sync_source_dir = data_dir(app);
    let prompts = strip_data_dir_prefix(&sync_source_dir, data_dir_is_demo(app, &sync_source_dir), prompts);
    let prompts = prompts.as_ref();
    // Remembered before the write, while a prompt that is in a pill folder still is: the file of
    // a prompt taken out of one later says so only for prompts noted here.
    if let Some(state) = app.try_state::<Db>() {
        if let Some(mut store) = try_lock_ignoring_poison(&state) {
            // The record only helps if it survives a restart: a removal made after one would
            // write no marker for an id that was lost with it.
            if note_float_members(&mut store.settings, prompts) {
                save_settings_soon();
            }
        }
    }
    let dir = sync_dir_path(app, settings);
    // `prompts` is a snapshot and the write can take a while: right before a file is
    // swept, ask whether the library holds that id by now (the poll may have imported
    // it meanwhile). A store that is busy right now counts as "maybe", which only
    // postpones the sweep to the next write.
    let live = |id: &str| match app.try_state::<Db>() {
        Some(state) => sync_live_in(&state, id),
        None => true,
    };
    // The folder was resolved from a snapshot, possibly before this write got its turn. Asked
    // again once the turn is here: a switch with "delete old" may have emptied and removed that
    // folder meanwhile, and this write would put every prompt back into it.
    let current = || match app.try_state::<Db>() {
        Some(state) => sync_target_current_in(&state, &dir, |s| sync_dir_path(app, s)),
        None => true,
    };
    let agreed = std::cell::RefCell::new(Vec::new());
    let failed = core(&dir, prompts, settings, &live, &current, &|id, file, render| {
        agreed.borrow_mut().push((id.to_string(), file, render))
    });
    if let Some(state) = app.try_state::<Db>() {
        if !persist_pending_prompt_data() && sync_note_agreed(&mut lock(&state), agreed.into_inner()) {
            save_settings_soon();
        }
    }
    failed
}

// Records which prompts sit in a pill folder right now (and forgets prompts that are gone).
// Returns whether the record changed, so the caller knows a settings save is owed.
pub(crate) fn note_float_members(settings: &mut Settings, prompts: &[Prompt]) -> bool {
    let live: std::collections::HashSet<&str> = prompts.iter().map(|p| p.id.as_str()).collect();
    let mut changed = false;
    for folder in &settings.float_folders {
        for id in folder.members.iter().filter(|id| live.contains(id.as_str())) {
            changed |= settings.sync_float_members.insert(id.clone());
        }
    }
    let with_new = settings.sync_float_members.len();
    settings.sync_float_members.retain(|id| live.contains(id.as_str()));
    changed || settings.sync_float_members.len() != with_new
}

// Whether the sync target is still `dir`. Runs while SYNC_RUN is held, so it never waits on the
// store: a store held by a long operation counts as "unchanged" and the write goes ahead.
pub(crate) fn sync_target_current_in(db: &Mutex<Store>, dir: &Path, dir_of: impl Fn(&Settings) -> PathBuf) -> bool {
    let check = |store: &Store| sync_enabled(&store.settings) && dir_of(&store.settings) == dir;
    match db.try_lock() {
        Ok(store) => check(&store),
        Err(std::sync::TryLockError::Poisoned(e)) => check(&e.into_inner()),
        Err(std::sync::TryLockError::WouldBlock) => true,
    }
}

pub(crate) fn sync_live_in(db: &Mutex<Store>, id: &str) -> bool {
    match db.try_lock() {
        Ok(store) => sync_id_is_live(&store.prompts, id),
        Err(std::sync::TryLockError::Poisoned(e)) => sync_id_is_live(&e.into_inner().prompts, id),
        Err(std::sync::TryLockError::WouldBlock) => true,
    }
}

// The window-free half of sync_write_all_impl: what the background flush runs.
pub(crate) fn sync_write_all_core(
    dir: &Path,
    prompts: &[Prompt],
    settings: &Settings,
    is_live: &dyn Fn(&str) -> bool,
    current: &dyn Fn() -> bool,
    agreed: &SyncAgreedNote,
) -> usize {
    // Counted as a failed write, so the queue tries again after a poll interval.
    if sync_state().booting.load(Ordering::SeqCst) {
        return 1;
    }
    // A folder that was away at the start and is back may hold newer texts: it is read first.
    if sync_state().learn_due.load(Ordering::SeqCst) && dir.is_dir() {
        sync_state().write_failed.store(true, Ordering::SeqCst);
        SYNC_WAKE.notify_one();
        return 1;
    }
    sync_write_all_now_core(dir, prompts, settings, is_live, current, agreed)
}

pub(crate) fn sync_write_all_now_core(
    dir: &Path,
    prompts: &[Prompt],
    settings: &Settings,
    is_live: &dyn Fn(&str) -> bool,
    current: &dyn Fn() -> bool,
    agreed: &SyncAgreedNote,
) -> usize {
    let _run = sync_run_lock();
    if !current() {
        return 0; // the folder was switched or the feature turned off while this waited
    }
    let failed = sync_write_dir_noting(dir, prompts, settings, is_live, agreed);
    sync_state().write_failed.store(failed > 0, Ordering::SeqCst);
    failed
}

// A library entry that still owns its file. A confidential one does not: its
// plaintext file must be swept once the entry turned confidential.
pub(crate) fn sync_id_is_live(prompts: &[Prompt], id: &str) -> bool {
    prompts.iter().any(|p| p.id.eq_ignore_ascii_case(id) && sync_eligible(p))
}

// The file half of sync_write_all_impl: one call writes every eligible prompt into
// `dir`, then sweeps what this process knows to be orphaned. Free of any window or
// state access so a test can run it against a temp folder.
#[cfg(test)]
pub(crate) fn sync_write_dir(dir: &Path, prompts: &[Prompt], settings: &Settings) -> usize {
    sync_write_dir_checked(dir, prompts, settings, &|_| false)
}

// A synced file's bytes for the compare before a write, never more than `MAX_SYNC_MD_BYTES`: the
// folder is the user's and other programs write to it, so a huge file under a prompt's name must
// not be loaded whole. A file past the cap reads as `FileTooLarge`.
pub(crate) fn read_sync_file_capped(path: &Path) -> std::io::Result<Vec<u8>> {
    use std::io::Read;
    let mut buf = Vec::new();
    fs::File::open(path)?.take(MAX_SYNC_MD_BYTES + 1).read_to_end(&mut buf)?;
    if buf.len() as u64 > MAX_SYNC_MD_BYTES {
        return Err(std::io::ErrorKind::FileTooLarge.into());
    }
    Ok(buf)
}

// `is_live` is asked right before a file would be swept: true means the library holds
// that id now, so the file is not an orphan after all.
#[cfg(test)]
pub(crate) fn sync_write_dir_checked(dir: &Path, prompts: &[Prompt], settings: &Settings, is_live: &dyn Fn(&str) -> bool) -> usize {
    sync_write_dir_noting(dir, prompts, settings, is_live, &|_, _, _| {})
}

fn sync_write_dir_noting(
    dir: &Path,
    prompts: &[Prompt],
    settings: &Settings,
    is_live: &dyn Fn(&str) -> bool,
    agreed: &SyncAgreedNote,
) -> usize {
    let dir = dir.to_path_buf();
    if let Err(e) = fs::create_dir_all(&dir) {
        append_crash_log(&format!("prompt-sync: the sync folder could not be created: {e}"));
        return prompts.iter().filter(|p| sync_eligible(p)).count().max(1);
    }
    sync_write_agents_md(&dir);
    // One read of the folder tells every file's stamp, instead of one stat per prompt. Every
    // SYNC_FULL_STAT_SECS the files are stat-ed one by one anyway (see SYNC_FULL_STAT_SECS).
    let listing = SyncListing::read(&dir);
    let full = sync_full_stat_due("write", &dir);
    sync_write_dir_listed(&dir, prompts, settings, is_live, listing.as_ref(), full, agreed)
}

// A file's stamp for the "is it already current" question: its own stat on a full round or
// when the listing has no stamp for it, else the listing's. A listing stamp that is stale
// (an editor holds the file open) can only make the writer skip a file whose render did not
// change; the poll reads what the editor saved. It never makes the writer write over one:
// a changed render never matches the remembered hash, and then the file is read and compared.
fn sync_write_stamp(path: &Path, name: &str, listing: Option<&SyncListing>, full: bool) -> Option<SyncStamp> {
    if !full {
        if let Some(stamp) = listing.and_then(|l| l.stamp(name)) {
            return Some(stamp);
        }
    }
    sync_stamp_of(path)
}

// `listing` is the folder as one directory read showed it just before (None: it could not be
// read); `full` forces a stat of every file itself.
pub(crate) fn sync_write_dir_listed(
    dir: &Path,
    prompts: &[Prompt],
    settings: &Settings,
    is_live: &dyn Fn(&str) -> bool,
    listing: Option<&SyncListing>,
    full: bool,
    agreed: &SyncAgreedNote,
) -> usize {
    sync_write_dir_hooked(dir, prompts, settings, is_live, listing, full, agreed, &|_| {})
}

// `before_reread` runs between the first read of a file and the last look before its replace, so a
// test can save into it there the way another program would.
#[allow(clippy::too_many_arguments)]
pub(crate) fn sync_write_dir_hooked(
    dir: &Path,
    prompts: &[Prompt],
    settings: &Settings,
    is_live: &dyn Fn(&str) -> bool,
    listing: Option<&SyncListing>,
    full: bool,
    agreed: &SyncAgreedNote,
    before_reread: &dyn Fn(&Path),
) -> usize {
    let dir = dir.to_path_buf();
    let mut failed = 0usize;
    let mut wanted: std::collections::HashSet<String> = std::collections::HashSet::new();
    for p in prompts {
        if !sync_eligible(p) {
            continue;
        }
        let filename = format!("{}.md", p.id);
        let path = dir.join(&filename);
        let placement = sync_placement_for(p, settings);
        let content = prompt_to_md(p, &placement);
        let hash = sync_content_hash(&content);
        if sync_file_known_current_at(&path, hash, sync_write_stamp(&path, &filename, listing, full)) {
            sync_synced_note(&path, hash);
            agreed(&p.id, sync_hash(content.as_bytes()), hash);
            sync_known_note(&path);
            wanted.insert(filename);
            continue; // unchanged since it was last written: no read, no compare
        }
        // Raw bytes, never decoded text: a UTF-16 or ANSI file would read as empty
        // through read_to_string and be overwritten without a trace.
        // Only a file that is not there reads as empty. A read that failed for any other reason
        // (a cloud placeholder that did not download, a handle held for a moment) says nothing
        // about the file: writing over it would replace a newer version that was never seen.
        let on_disk = match read_sync_file_capped(&path) {
            Ok(bytes) => bytes,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Vec::new(),
            Err(e) if e.kind() == std::io::ErrorKind::FileTooLarge => {
                failed += 1;
                log_too_large_once(&filename);
                sync_known_note(&path);
                wanted.insert(filename);
                continue;
            }
            Err(e) => {
                failed += 1;
                append_crash_log(&format!("prompt-sync: {filename} could not be read before writing, trying again: {e}"));
                sync_known_note(&path);
                wanted.insert(filename);
                continue;
            }
        };
        if on_disk.is_empty() {
            match sync_tomb_allows_write(&dir, &p.id) {
                TombWrite::Allowed => {}
                TombWrite::Refused => continue,
                TombWrite::RemovalFailed => {
                    failed += 1;
                    continue;
                }
            }
        }
        if on_disk == content.as_bytes() {
            sync_file_note_current(&path, hash);
            sync_synced_note(&path, hash);
            agreed(&p.id, sync_hash(content.as_bytes()), hash);
        } else if sync_synced_is(&path, hash) && sync_disk_is_one_of_ours(&on_disk) {
            // This library has not changed since the file and it agreed; the file did, so it holds
            // another instance's newer version that the poll has not imported yet. Writing the old
            // render over it would undo that edit.
        } else if sync_lock_acquire(&path) {
            // Both sides changed: the file was edited outside the app and the prompt in the app changed
            // too. The app's version wins the file, and the replaced one is kept beside it. The copy's
            // name carries a dot, so it is neither a valid prompt id (the poll skips it) nor something
            // the orphan sweep may touch.
            // A file that is not ours (a broken header) is never imported, so it is kept too.
            let foreign = !on_disk.is_empty() && !sync_disk_is_one_of_ours(&on_disk);
            if foreign || sync_edit_unsaved(&path, &on_disk, p, &placement) {
                if let Some(copy) = sync_keep_conflict_copy(&dir, &p.id, &on_disk) {
                    append_crash_log(&format!(
                        "prompt-sync: {filename} was edited outside the app and in the app at the same time; the outside version was kept as {}",
                        copy.file_name().unwrap_or_default().to_string_lossy()
                    ));
                } else {
                    // The outside version would exist nowhere once the file is replaced.
                    sync_lock_release(&path);
                    failed += 1;
                    append_crash_log(&format!("prompt-sync: {filename} was edited outside the app and its copy could not be written, trying again"));
                    sync_known_note(&path);
                    wanted.insert(filename);
                    continue;
                }
            }
            // One more look right before the replace: the lock file is only ours, an
            // external editor never honors it, so a save that landed after the first
            // read has to end up in the conflict copy as well, not be overwritten.
            before_reread(&path);
            let latest = match read_sync_file_capped(&path) {
                Ok(bytes) => bytes,
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => Vec::new(),
                Err(e) if e.kind() == std::io::ErrorKind::FileTooLarge => {
                    sync_lock_release(&path);
                    failed += 1;
                    log_too_large_once(&filename);
                    sync_known_note(&path);
                    wanted.insert(filename);
                    continue;
                }
                Err(e) => {
                    // Cannot tell whether the file changed since the first read: leave it.
                    sync_lock_release(&path);
                    failed += 1;
                    append_crash_log(&format!("prompt-sync: {filename} could not be read before the replace, trying again: {e}"));
                    sync_known_note(&path);
                    wanted.insert(filename);
                    continue;
                }
            };
            if latest != on_disk && latest != content.as_bytes() && !latest.is_empty() {
                if let Some(late_copy) = sync_write_conflict_copy(&dir, &p.id, "-late", &latest) {
                    append_crash_log(&format!(
                        "prompt-sync: {filename} was edited outside the app while it was being written; the outside version was kept as {}",
                        late_copy.file_name().unwrap_or_default().to_string_lossy()
                    ));
                } else {
                    sync_lock_release(&path);
                    failed += 1;
                    append_crash_log(&format!("prompt-sync: {filename} was edited outside the app while it was being written and its copy could not be written, trying again"));
                    sync_known_note(&path);
                    wanted.insert(filename);
                    continue;
                }
            }
            // Never in place: a write cut short there would leave a half file the other instances
            // take for a newer version. When the swap is refused the file stays as it was and the
            // write is tried again.
            let ok = write_bytes_atomic_strict(&path, content.as_bytes()).is_ok();
            sync_lock_release(&path);
            if ok {
                sync_seen_record_own_write_of(&path, sync_hash(content.as_bytes()));
                sync_file_note_current(&path, hash);
                sync_synced_note(&path, hash);
                agreed(&p.id, sync_hash(content.as_bytes()), hash);
            } else {
                failed += 1;
                append_crash_log(&format!("prompt-sync: writing {filename} failed"));
            }
        } else {
            // Another writer holds the file's lock. Counted, so the write is tried again.
            failed += 1;
            append_crash_log(&format!("prompt-sync: {filename} is locked by another writer, trying again"));
        }
        sync_known_note(&path);
        wanted.insert(filename);
    }
    sync_sweep_orphans_checked(&dir, &wanted, is_live);
    sync_recycle_secret_conflicts(&dir, prompts, &crate::recycle::recycle_file);
    // Entries for files that are gone (deleted prompts, swept orphans) go too. A file of this
    // folder is looked up in a fresh listing (the files written above are in it); any other
    // folder's entry (the one left behind by a folder switch) is asked of the disk.
    let after = SyncListing::read(&dir);
    let still_there = |key: &str| {
        let path = Path::new(key);
        match (&after, path.parent() == Some(dir.as_path()), path.file_name()) {
            (Some(l), true, Some(name)) => l.contains(&name.to_string_lossy()),
            _ => path.exists(),
        }
    };
    sync_written_lock().retain(|key, _| still_there(key));
    sync_synced_lock().retain(|key, _| still_there(key));
    failed
}

// The library as the folder writer needs it: every prompt, every field, except the picture
// (`image`, `image_text`). A Markdown file never carries picture bytes, and a library of
// thousands of screenshots is hundreds of megabytes to copy while the store lock is held.
// Every field is named here, so a field added to `Prompt` does not compile until it is placed.
pub(crate) fn sync_slim_prompts(prompts: &[Prompt]) -> Vec<Prompt> {
    prompts.iter().map(sync_slim_prompt).collect()
}

fn sync_slim_prompt(p: &Prompt) -> Prompt {
    let Prompt {
        id,
        name,
        text,
        color,
        image: _,
        show_image,
        copy_image,
        file_path,
        pdf_page,
        icon_path,
        caption,
        caption_size,
        font,
        font_size,
        favorite,
        tags,
        notes,
        hotkey,
        hotkey_paste,
        trashed_at,
        variants,
        rotate_mode,
        rotate_auto,
        media_duration_ms,
        media_width,
        media_height,
        media_size_bytes,
        image_text: _,
        secret,
    } = p;
    Prompt {
        id: id.clone(),
        name: name.clone(),
        text: text.clone(),
        color: color.clone(),
        image: String::new(),
        show_image: *show_image,
        copy_image: *copy_image,
        file_path: file_path.clone(),
        pdf_page: *pdf_page,
        icon_path: icon_path.clone(),
        caption: caption.clone(),
        caption_size: *caption_size,
        font: font.clone(),
        font_size: *font_size,
        favorite: *favorite,
        tags: tags.clone(),
        notes: notes.clone(),
        hotkey: hotkey.clone(),
        hotkey_paste: hotkey_paste.clone(),
        trashed_at: *trashed_at,
        variants: variants.clone(),
        rotate_mode: rotate_mode.clone(),
        rotate_auto: *rotate_auto,
        media_duration_ms: *media_duration_ms,
        media_width: *media_width,
        media_height: *media_height,
        media_size_bytes: *media_size_bytes,
        image_text: String::new(),
        secret: *secret,
    }
}

// A file holding a prompt of this feature (our header), whatever its text says. Anything else
// in a prompt's file name (cut off, empty, another program's text) is not somebody's newer
// version and is repaired by the next write, which keeps a copy of whatever it held.
fn sync_disk_is_one_of_ours(bytes: &[u8]) -> bool {
    sync_decode_text(bytes.to_vec())
        .and_then(|c| parse_frontmatter(&c))
        .is_some_and(|(fields, _)| md_is_ours(&fields))
}

// A queue instead of one spawn_blocking task per call: two rapid saves raced as unrelated
// tasks, and whichever finished last won even from the older snapshot, reverting the newer
// save's files. Only a dirty flag is queued, not a snapshot; the worker re-fetches prompts
// and settings right before every write, so a queued write cannot land after the feature
// was disabled and the content is never staler than needed.
pub(crate) struct SyncWriteQueue(pub(crate) Mutex<SyncWriteState>);
#[derive(Default)]
pub(crate) struct SyncWriteState {
    pub(crate) pending: bool,
    pub(crate) active: bool,
}

// Called from save_prompts()/save_prompts_and_trash() after every successful persist, all
// under the store mutex. It only sets two bools under a brief lock, so a large or slow sync
// folder never holds that mutex.
pub(crate) fn spawn_sync_write_all(app: &AppHandle, store: &Store) {
    if !sync_enabled(&store.settings) {
        return; // common case (feature off): nothing to queue
    }
    let Some(q) = app.try_state::<SyncWriteQueue>() else { return };
    let should_spawn = {
        let mut s = q.0.lock().unwrap_or_else(|e| e.into_inner());
        s.pending = true;
        if s.active {
            false // a worker is already draining the queue and will pick this up
        } else {
            s.active = true;
            true
        }
    };
    if !should_spawn {
        return;
    }
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        // Fetch the queue state once for the task's lifetime: a try_state miss mid-loop used to
        // return without clearing active, which latches should_spawn to false and disables
        // Markdown sync writes for the rest of the process. Db state is refetched per iteration on
        // purpose.
        let Some(q) = app.try_state::<SyncWriteQueue>() else { return };
        let mut retries = 0u32;
        let mut boot_waited = 0u64;
        loop {
            {
                // Check-and-clear (or go inactive) in one critical section, or a deposit between "queue
                // looked empty" and "mark inactive" would sit unprocessed until a later save.
                let mut s = q.0.lock().unwrap_or_else(|e| e.into_inner());
                if !s.pending {
                    s.active = false;
                    return;
                }
                s.pending = false;
            }
            let Some(state) = app.try_state::<Db>() else { continue };
            let job = {
                let store = lock(&state);
                if !sync_enabled(&store.settings) {
                    None // disabled since this was queued - nothing to write
                } else {
                    Some((sync_slim_prompts(&store.prompts), store.settings.clone()))
                }
            };
            if let Some((prompts, settings)) = job {
                let app2 = app.clone();
                let failed = tauri::async_runtime::spawn_blocking(move || {
                    // Background flush: no one is waiting on it, so a failure goes
                    // to the crash log inside.
                    sync_write_all_impl(&app2, &prompts, &settings)
                })
                .await
                .unwrap_or(0);
                // A file that could not be written (locked by another writer, a busy folder) is
                // tried again after a poll interval, a few times, instead of waiting for the next
                // save to come along.
                let booting = sync_state().booting.load(Ordering::SeqCst);
                if sync_write_again(failed, booting, &mut retries, &mut boot_waited) {
                    // Queued before the wait, not after: an app that closes during it still owes
                    // this write (see sync_flush_on_exit).
                    q.0.lock().unwrap_or_else(|e| e.into_inner()).pending = true;
                    tokio::time::sleep(std::time::Duration::from_secs(SYNC_POLL_SECS)).await;
                }
            }
        }
    });
}

// Whether a background write that just ended is tried again after a poll interval. A write the
// first read of the folder held back (`booting`) is waited for without using up a retry, for
// SYNC_BOOT_WAIT_SECS at most, however long that read takes; any other failure gets
// SYNC_WRITE_RETRIES tries. A write that went through starts the counts over.
pub(crate) fn sync_write_again(failed: usize, booting: bool, retries: &mut u32, boot_waited: &mut u64) -> bool {
    if failed == 0 {
        *retries = 0;
        *boot_waited = 0;
        return false;
    }
    if booting && *boot_waited < SYNC_BOOT_WAIT_SECS {
        *boot_waited += SYNC_POLL_SECS;
        return true;
    }
    if *retries < SYNC_WRITE_RETRIES {
        *retries += 1;
        return true;
    }
    false
}

// Whether the closing app owes the folder one more write. A queued write (including one
// waiting for its retry) does. A write that is running right now (the queue is active but
// nothing is queued) is waited for, up to `wait`, because the process must not exit in the
// middle of it; if another save queued a write meanwhile, that one is owed too.
pub(crate) fn sync_exit_flush_owed(state: &Mutex<SyncWriteState>, wait: std::time::Duration) -> bool {
    let deadline = std::time::Instant::now() + wait;
    loop {
        {
            let s = state.lock().unwrap_or_else(|e| e.into_inner());
            if s.pending {
                return true;
            }
            if !s.active || std::time::Instant::now() >= deadline {
                return false;
            }
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
}

// The app is closing with a folder write still queued or running (a delete made a moment ago,
// say): a running one is waited for, a queued one runs once more here, on its own thread, all
// within a few seconds at most, so the folder does not keep what the library no longer has.
// Whatever it cannot finish is picked up by the next start.
pub(crate) fn sync_flush_on_exit(app: &AppHandle) {
    const EXIT_BUDGET: std::time::Duration = std::time::Duration::from_secs(3);
    let started = std::time::Instant::now();
    let Some(q) = app.try_state::<SyncWriteQueue>() else { return };
    if !sync_exit_flush_owed(&q.0, EXIT_BUDGET) {
        return;
    }
    let Some(state) = app.try_state::<Db>() else { return };
    let (prompts, settings) = {
        let store = lock(&state);
        if !sync_enabled(&store.settings) {
            return;
        }
        (sync_slim_prompts(&store.prompts), store.settings.clone())
    };
    let (tx, rx) = std::sync::mpsc::channel();
    let app2 = app.clone();
    std::thread::spawn(move || {
        sync_write_all_impl(&app2, &prompts, &settings);
        let _ = tx.send(());
    });
    let _ = rx.recv_timeout(EXIT_BUDGET.saturating_sub(started.elapsed()).max(std::time::Duration::from_millis(500)));
}

// A prompt that left the library (deleted, trashed, or given an id this feature refuses)
// takes its file with it, or the stale file would come back as a new prompt on the next
// poll. Only files this feature could have written are swept: the sync folder is
// user-picked and may hold their own documents, and one without our --- frontmatter is
// never imported, so deleting it would destroy data the app does not own.
#[cfg(test)]
pub(crate) fn sync_sweep_orphans(dir: &Path, wanted: &std::collections::HashSet<String>) {
    sync_sweep_orphans_checked(dir, wanted, &|_| false);
}

pub(crate) fn sync_sweep_orphans_checked(dir: &Path, wanted: &std::collections::HashSet<String>, is_live: &dyn Fn(&str) -> bool) {
    let Ok(entries) = fs::read_dir(dir) else { return };
    // Compared as the file system does: a file renamed only in case is still wanted.
    let wanted: std::collections::HashSet<String> = wanted.iter().map(|n| n.to_ascii_lowercase()).collect();
    // A share that drops out repeats its error without end: the listing stops at the first one.
    for e in entries.map_while(Result::ok) {
        let name = e.file_name().to_string_lossy().to_string();
        if name.strip_suffix(".deleted").is_some_and(sync_safe_id) {
            let path = e.path();
            // Ours hold a time, or nothing after a cut-off write; other text is the user's file.
            let marker = |c: &str| c.is_empty() || c.parse::<u64>().is_ok();
            if sync_tomb_read(&path).is_some_and(|c| marker(&c) && sync_tomb_expired(&path, &c)) {
                log_err("md_sync_write remove file path", fs::remove_file(&path));
            }
            continue;
        }
        if !name.ends_with(".md") || name == "AGENTS.md" || wanted.contains(&name.to_ascii_lowercase()) {
            continue;
        }
        // Only a name this feature could have written, i.e. a valid prompt id. A user's copy of one
        // of our files ("notes copy.md", "plan (1).md") carries our header too; deleting it as an
        // orphan would destroy a file the user put there deliberately.
        if !Path::new(&name).file_stem().and_then(|s| s.to_str()).is_some_and(sync_safe_id) {
            continue;
        }
        let path = e.path();
        // Never a file the app has not known before (see SYNC_KNOWN).
        let key = sync_seen_key(&path);
        if !sync_known_lock().contains(&key) {
            continue;
        }
        // Nor one with an edit the app has noted but not read back: it changed since
        // the app last wrote or read it, so it is somebody's work, and the poll will
        // read it first.
        let seen = sync_seen_lock().get(&key).copied();
        if !matches!((seen, sync_stamp_of(&path)), (Some(s), Some(now)) if s.handled && s.stamp == now) {
            continue;
        }
        let ours = read_text_capped(&path, MAX_SYNC_MD_BYTES)
            .and_then(|c| parse_frontmatter(&c))
            .is_some_and(|(fields, _)| md_is_ours(&fields));
        let stem = name.trim_end_matches(".md");
        if ours && !is_live(stem) {
            if !sync_tomb_put(dir, stem) {
                continue;
            }
            let removed = fs::remove_file(&path);
            // A file held open by another program stays known, so the next write tries again.
            if removed.is_ok() {
                sync_known_lock().remove(&key);
            }
            log_err("md_sync_write remove file path", removed);
        }
    }
}

// Whether `name` is a conflict copy of the prompt `id`, exactly as sync_write_conflict_copy
// names one: `<id>.conflict-<secs>[-<n>][-late].md`. Anything else is the user's own file.
pub(crate) fn sync_is_conflict_copy_of(name: &str, id: &str) -> bool {
    let Some(middle) = name
        .strip_prefix(id)
        .and_then(|rest| rest.strip_prefix(".conflict-"))
        .and_then(|rest| rest.strip_suffix(".md"))
    else {
        return false;
    };
    let middle = middle.strip_suffix("-late").unwrap_or(middle);
    let number = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
    match middle.split_once('-') {
        Some((secs, n)) => number(secs) && number(n),
        None => number(middle),
    }
}

// A conflict copy is plain text, so one of a prompt that is confidential now leaves the folder.
// It may be the only place an outside edit exists, so it goes to the recycle bin and is never
// deleted: when `recycle` fails the file stays.
pub(crate) fn sync_recycle_secret_conflicts(dir: &Path, prompts: &[Prompt], recycle: &dyn Fn(&Path) -> Result<(), String>) {
    let secret: Vec<&str> = prompts.iter().filter(|p| p.secret && sync_safe_id(&p.id)).map(|p| p.id.as_str()).collect();
    if secret.is_empty() {
        return;
    }
    let Ok(entries) = fs::read_dir(dir) else { return };
    for e in entries.flatten() {
        let name = e.file_name().to_string_lossy().to_string();
        if !e.file_type().is_ok_and(|t| t.is_file()) || !secret.iter().any(|id| sync_is_conflict_copy_of(&name, id)) {
            continue;
        }
        let path = e.path();
        if let Err(error) = recycle(&path) {
            log_recycle_failed_once(&path, &error);
        }
    }
}

// Tried again with every write; the log names each file once per session.
static RECYCLE_FAILED_LOGGED: Mutex<Option<std::collections::HashSet<PathBuf>>> = Mutex::new(None);

pub(crate) fn log_recycle_failed_once(path: &Path, error: &str) -> bool {
    let mut seen = RECYCLE_FAILED_LOGGED.lock().unwrap_or_else(|e| e.into_inner());
    if !seen.get_or_insert_with(Default::default).insert(path.to_path_buf()) {
        return false;
    }
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    append_crash_log(&format!("prompt-sync: {name} belongs to a confidential prompt but could not be moved to the recycle bin, left in place: {error}"));
    true
}
