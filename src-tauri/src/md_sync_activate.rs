use super::*;

// Starting the poll and the first write when the feature is switched on.

// Guards start_sync_poll against a second loop: the feature can be switched on again before
// the previous loop noticed it was switched off, and only one timer may tick at once.
pub(crate) static SYNC_POLL_RUNNING: AtomicBool = AtomicBool::new(false);

// Claims the single poll slot. False means a loop already holds it and this
// caller must not start a second one.
pub(crate) fn sync_poll_try_claim() -> bool {
    !SYNC_POLL_RUNNING.swap(true, Ordering::SeqCst)
}

pub(crate) fn sync_poll_release() {
    SYNC_POLL_RUNNING.store(false, Ordering::SeqCst);
}

// Run once before the first save of a session: every file in the folder under the id of a
// library prompt is noted as known and its stamp recorded. One matching what this machine
// would write is handled; one that differs (edited while the app was closed, or by another
// machine) stays unhandled, so a save landing before the poll imported it keeps a copy
// instead of overwriting it. One that still holds the last agreed version of a prompt that has
// changed since is handled too: the library is ahead. Returns whether such a write is due, and
// what was found to agree.
pub(crate) fn sync_seed_seen(dir: &Path, prompts: &[Prompt], settings: &Settings) -> (bool, Vec<(String, u64, u64)>) {
    let mut ahead = false;
    let mut agreed = Vec::new();
    for p in prompts.iter().filter(|p| sync_eligible(p)) {
        let path = dir.join(format!("{}.md", p.id));
        if !path.is_file() {
            continue;
        }
        sync_known_note(&path);
        let key = sync_seen_key(&path);
        if sync_seen_lock().contains_key(&key) {
            continue;
        }
        let Some(stamp) = sync_stamp_of(&path) else { continue };
        let bytes = read_file_capped(&path, MAX_SYNC_MD_BYTES).ok();
        let hash = bytes.as_deref().map(sync_hash).unwrap_or(0);
        let handled = bytes
            .and_then(sync_decode_text)
            .is_some_and(|c| sync_md_matches(p, &sync_placement_for(p, settings), &c));
        // A restored library differs because it is old, not because it was edited since.
        let behind = !handled && !settings.sync_restore_owed && sync_library_ahead(settings, p, hash);
        ahead |= behind;
        if handled {
            let render = sync_render_hash(p, settings);
            sync_synced_note(&path, render);
            agreed.push((p.id.clone(), hash, render));
        }
        // A file that differs stays unhandled with no hash, so it counts as changed.
        let handled = handled || behind;
        let hash = if handled { hash } else { 0 };
        sync_seen_lock().entry(key).or_insert(SyncSeen { stamp, handled, hash });
    }
    // A prompt made confidential while sync was off (or while its sweep was postponed) left a
    // plaintext file of ours behind. It goes now, at seed time, instead of waiting for the next
    // library write; a file that is not ours stays untouched.
    for p in prompts.iter().filter(|p| p.secret && sync_safe_id(&p.id)) {
        let path = dir.join(format!("{}.md", p.id));
        if !path.is_file() {
            continue;
        }
        let Some(bytes) = read_file_capped(&path, MAX_SYNC_MD_BYTES).ok() else { continue };
        let ours = sync_decode_text(bytes).and_then(|c| parse_frontmatter(&c)).is_some_and(|(fields, _)| md_is_ours(&fields));
        if ours {
            log_err("md_sync_activate remove file path", fs::remove_file(&path));
        }
    }
    (ahead, agreed)
}

// A delete whose marker never reached the folder (the app closed, or the folder was away, before
// the sweep ran) left its file behind. The file is this machine's own and unchanged, so it is
// noted like any file of the library: the next write's sweep then leaves the marker and removes
// it, and the poll does not mistake it for a restore. A file somebody edited, and one whose
// marker was seen and has vanished (a restore elsewhere), is left to the poll. True when a
// write is needed.
pub(crate) fn sync_seed_owed(dir: &Path, prompts: &[Prompt], trash: &[Prompt], settings: &Settings) -> bool {
    let mut any = false;
    let mut seed = |id: &str, row: Option<&Prompt>| {
        let Some(&mark) = settings.sync_trash_marks.get(id) else { return };
        let path = dir.join(format!("{id}.md"));
        if !path.is_file() {
            return;
        }
        if mark > 0 && sync_tomb_read(&sync_tomb_path(dir, id)).is_none() {
            return;
        }
        let Some(stamp) = sync_stamp_of(&path) else { return };
        let Some(bytes) = read_file_capped(&path, MAX_SYNC_MD_BYTES).ok() else { return };
        let hash = sync_hash(&bytes);
        let Some(content) = sync_decode_text(bytes.clone()) else { return };
        let ours = parse_frontmatter(&content).is_some_and(|(fields, _)| md_is_ours(&fields));
        // A file still as last agreed was edited nowhere, so a row that differs from it is this
        // machine's own later edit.
        let agreed = settings.sync_agreed.get(id).map(|&(file, _)| file);
        let untouched = agreed == Some(hash);
        if !ours || (!untouched && row.is_some_and(|row| sync_file_differs_from_row(row, &content, prompts))) {
            return;
        }
        // Edited since, and no row here takes the edit: a copy keeps it when the file goes.
        if row.is_none() && !untouched && agreed.is_some() && sync_keep_conflict_copy(dir, id, &bytes).is_none() {
            return;
        }
        sync_known_note(&path);
        sync_seen_lock().insert(sync_seen_key(&path), SyncSeen { stamp, handled: true, hash });
        any = true;
    };
    for row in trash.iter().filter(|p| !p.secret && sync_safe_id(&p.id)) {
        seed(&row.id, Some(row));
    }
    // A purged prompt has no row to compare the file with. Only an owed mark counts: a prompt
    // that was purged while its marker was still owed. A file somebody edited meanwhile is swept
    // along with a marker, and a copy of it stays beside the marker.
    let gone = |id: &String| {
        sync_safe_id(id) && !prompts.iter().any(|p| &p.id == id) && !trash.iter().any(|p| &p.id == id)
    };
    for id in settings.sync_trash_marks.iter().filter(|(id, &m)| m == 0 && gone(id)).map(|(id, _)| id) {
        seed(id, None);
    }
    any
}

// Turns the deletes made while the feature was off into owed delete markers, for the files the
// folder still holds. Runs before the folder is read, or those files would be imported as new
// prompts. A folder that is not there keeps the list for a later try.
fn sync_owe_off_deletes(db: &Mutex<Store>, dir: &Path, host: &dyn SyncRoundHost) {
    let ids = {
        let s = db.lock().unwrap_or_else(|e| e.into_inner());
        if s.prompts_locked || !sync_enabled(&s.settings) {
            return;
        }
        s.settings.sync_off_deletes.clone()
    };
    // The folder is asked without the store lock: a network share can take long to answer.
    if ids.is_empty() || !dir.is_dir() {
        return;
    }
    let left: Vec<&String> =
        ids.iter().filter(|id| sync_safe_id(id) && dir.join(format!("{id}.md")).is_file()).collect();
    let mut guard = db.lock().unwrap_or_else(|e| e.into_inner());
    let store = &mut *guard;
    // An id that is back in the library (an import brought it) is no delete any more.
    let live: std::collections::HashSet<&str> = store.prompts.iter().map(|p| p.id.as_str()).collect();
    for id in left {
        if !live.contains(id.as_str()) {
            store.settings.sync_trash_marks.insert(id.clone(), 0);
        }
    }
    // Only what was looked at: a delete made meanwhile stays remembered.
    store.settings.sync_off_deletes.retain(|id| !ids.contains(id));
    host.save(store, false, true, false);
}

// The plain file of a confidential prompt that is in the trash, or was purged from it, goes too:
// the library's own are handled with the rest of its files (sync_seed_seen).
fn sync_remove_secret_files(db: &Mutex<Store>, dir: &Path, host: &dyn SyncRoundHost) {
    let ids: Vec<String> = {
        let s = db.lock().unwrap_or_else(|e| e.into_inner());
        if s.prompts_locked || !sync_enabled(&s.settings) {
            return;
        }
        // An id that is a plain prompt again (a restore or an import brought it) is left alone.
        let plain: std::collections::HashSet<&str> =
            s.prompts.iter().chain(&s.trash).filter(|p| !p.secret).map(|p| p.id.as_str()).collect();
        s.trash
            .iter()
            .filter(|p| p.secret)
            .map(|p| &p.id)
            .chain(&s.settings.sync_secret_files)
            .filter(|id| sync_safe_id(id) && !plain.contains(id.as_str()))
            .cloned()
            .collect()
    };
    if !dir.is_dir() {
        return;
    }
    let kept: std::collections::HashSet<&String> = ids
        .iter()
        .filter(|id| {
            let path = dir.join(format!("{id}.md"));
            if !path.is_file() {
                return false;
            }
            // A file that cannot be read or removed now is tried again.
            let Ok(bytes) = read_file_capped(&path, MAX_SYNC_MD_BYTES) else { return true };
            let ours = sync_decode_text(bytes).and_then(|c| parse_frontmatter(&c)).is_some_and(|(fields, _)| md_is_ours(&fields));
            ours && fs::remove_file(&path).is_err()
        })
        .collect();
    let mut guard = db.lock().unwrap_or_else(|e| e.into_inner());
    let store = &mut *guard;
    let before = store.settings.sync_secret_files.len();
    store.settings.sync_secret_files.retain(|id| kept.contains(id));
    if store.settings.sync_secret_files.len() != before {
        host.save(store, false, true, false);
    }
}

// Gives this run the first sightings of delete markers an earlier run kept, so the 30 days of a
// marker are counted across restarts. A time in the future (a clock that was set back) counts as
// now: a marker never lives shorter than it would have without the memory.
fn sync_seed_tomb_seen(dir: &Path, settings: &Settings) {
    let now = sync_now_secs();
    let mut seen = sync_state().tomb_seen.lock().unwrap_or_else(|e| e.into_inner());
    for (stem, (content, at)) in &settings.sync_tomb_seen {
        if sync_safe_id(stem) {
            seen.entry(sync_seen_key(&sync_tomb_path(dir, stem))).or_insert_with(|| (content.clone(), (*at).min(now)));
        }
    }
}

// Learns the folder and settles what an earlier run left unfinished in it. A folder that is
// away is learned by the poll that finds it again. True when a write is due.
fn sync_learn_folder(db: &Mutex<Store>, dir: &Path, host: &dyn SyncRoundHost) -> bool {
    sync_state().learn_due.store(!dir.is_dir(), Ordering::SeqCst);
    sync_note_folder(db, dir, host);
    sync_owe_off_deletes(db, dir, host);
    sync_remove_secret_files(db, dir, host);
    let (prompts, trash, settings) = {
        let s = db.lock().unwrap_or_else(|e| e.into_inner());
        (sync_slim_prompts(&s.prompts), sync_slim_prompts(&s.trash), s.settings.clone())
    };
    let (ahead, agreed) = sync_seed_seen(dir, &prompts, &settings);
    sync_seed_tomb_seen(dir, &settings);
    let due = sync_seed_owed(dir, &prompts, &trash, &settings) || ahead;
    {
        let mut s = db.lock().unwrap_or_else(|e| e.into_inner());
        sync_keep_agreed(host, &mut s, agreed);
    }
    due
}

fn sync_ready(db: &Mutex<Store>) -> bool {
    let s = db.lock().unwrap_or_else(|e| e.into_inner());
    !s.prompts_locked && sync_enabled(&s.settings)
}

// A folder that was away at the start is back: without this its files of deleted prompts would
// be read as new ones.
pub(crate) fn sync_learn_returned_folder(db: &Mutex<Store>, dir: &Path, host: &dyn SyncRoundHost) {
    if !sync_state().learn_due.load(Ordering::SeqCst) || !dir.is_dir() || !sync_ready(db) {
        return;
    }
    if sync_learn_folder(db, dir, host) {
        host.write_due(&db.lock().unwrap_or_else(|e| e.into_inner()));
    }
}

// The work of a start: learn the folder and read it once, so a save in the first seconds meets
// the folder's current text instead of the state the library was closed with. True when a write
// is due.
pub(crate) fn sync_start_core(db: &Mutex<Store>, dir: &Path, host: &dyn SyncRoundHost) -> bool {
    let due = sync_learn_folder(db, dir, host);
    if sync_ready(db) {
        sync_poll_core(db, dir, host);
    }
    due
}

// Switching the feature on, or pointing it at another folder, with a library that may be
// older than what the folder holds (another machine has been writing there). The folder is
// learned and imported first, and only then is the library written: a write first would put
// this library's older prompts over the folder's newer ones.
pub(crate) fn sync_activate_core(db: &Mutex<Store>, dir: &Path, host: &dyn SyncRoundHost, write: &dyn Fn(&[Prompt], &Settings) -> usize) -> usize {
    let snapshot = |db: &Mutex<Store>| {
        let s = db.lock().unwrap_or_else(|e| e.into_inner());
        (sync_slim_prompts(&s.prompts), s.settings.clone())
    };
    sync_start_core(db, dir, host);
    let (prompts, settings) = snapshot(db);
    write(&prompts, &settings)
}

// Switching the feature on. A restore still owed to the folder belongs to the sync that was
// switched off: this one reads the folder first like any other.
pub(crate) fn sync_switch_on_core(db: &Mutex<Store>, dir: &Path, host: &dyn SyncRoundHost, write: &dyn Fn(&[Prompt], &Settings) -> usize) -> usize {
    {
        let mut store = db.lock().unwrap_or_else(|e| e.into_inner());
        if store.settings.sync_restore_owed {
            store.settings.sync_restore_owed = false;
            // What was agreed says nothing about a restored library.
            store.settings.sync_agreed.clear();
            sync_state().restore_rounds.store(0, Ordering::SeqCst);
            host.save(&store, false, true, false);
        }
    }
    sync_activate_core(db, dir, host, write)
}

type SyncActivateFn = fn(&Mutex<Store>, &Path, &dyn SyncRoundHost, &dyn Fn(&[Prompt], &Settings) -> usize) -> usize;

fn sync_activate_on_app(app: &AppHandle, core: SyncActivateFn) -> usize {
    let Some(state) = app.try_state::<Db>() else { return 0 };
    let dir = {
        let s = lock(&state);
        sync_dir_path(app, &s.settings)
    };
    core(&state, &dir, &AppRoundHost(app), &|prompts, settings| sync_write_all_now(app, prompts, settings))
}

pub(crate) fn sync_activate_impl(app: &AppHandle) -> usize {
    sync_activate_on_app(app, sync_switch_on_core)
}

// A folder picked while the feature is on. The same folder picked again keeps what is still
// owed to it; another folder has had it cleared already (see set_sync_dir_core).
pub(crate) fn sync_repoint_impl(app: &AppHandle) -> usize {
    sync_activate_on_app(app, sync_activate_core)
}

// Holds the folder writes back (SyncState.booting) until the first read of the folder is done,
// however that ends.
struct SyncBootGuard(&'static SyncState);

// Held while a switch-on is under way, from before the flag is saved until the folder is
// learned and written: a save in between would queue a write of this library over a folder
// another machine filled. Does nothing when the first read of the session already holds the
// writes back, since that one ends them on its own.
pub(crate) struct SyncActivationHold(#[allow(dead_code)] Option<SyncBootGuard>);

pub(crate) fn sync_hold_writes_for_activation() -> SyncActivationHold {
    let state = sync_state();
    SyncActivationHold((!state.booting.swap(true, Ordering::SeqCst)).then(|| SyncBootGuard(state)))
}

impl Drop for SyncBootGuard {
    fn drop(&mut self) {
        self.0.booting.store(false, Ordering::SeqCst);
    }
}

pub(crate) fn start_sync_poll(app: AppHandle) {
    if !sync_poll_try_claim() {
        return; // already running - set_ui_flag calls this again on every activation
    }
    sync_state().booting.store(true, Ordering::SeqCst);
    tauri::async_runtime::spawn(async move {
        // Learn which files on disk belong to prompts we already have before the
        // first save can sweep anything: a prompt deleted in the first seconds of a
        // session must still take its file along.
        if let Some(state) = app.try_state::<Db>() {
            let dir = {
                let s = lock(&state);
                sync_dir_path(&app, &s.settings)
            };
            let app2 = app.clone();
            let due = tauri::async_runtime::spawn_blocking(move || {
                let state = app2.state::<Db>();
                let _open = SyncBootGuard(sync_state());
                sync_start_core(&state, &dir, &AppRoundHost(&app2))
            })
            .await
            .unwrap_or(false);
            if due {
                spawn_sync_write_all(&app, &lock(&state));
            }
        } else {
            sync_state().booting.store(false, Ordering::SeqCst);
        }
        loop {
            let Some(state) = app.try_state::<Db>() else {
                sync_poll_release();
                return;
            };
            // Read fresh each round (not once at spawn time) so the switch is
            // honoured on the very next wait, no scheduler restart needed.
            let (enabled, secs) = {
                let s = lock(&state);
                (sync_enabled(&s.settings), SYNC_POLL_SECS)
            };
            // The feature is off: end the task instead of waking up forever for
            // nothing. Whoever switches it back on (set_ui_flag) starts a fresh
            // loop, guarded by the claim above against ever running two at once.
            if !enabled {
                sync_poll_release();
                return;
            }
            // A paused poll (an unreachable folder) keeps the same one task and only
            // slows down: never a second timer, and never a thread that has to be
            // stopped and started again when the interval changes.
            let paused = sync_health_lock().paused;
            tokio::select! {
                _ = tokio::time::sleep(std::time::Duration::from_secs(sync_wait_secs(paused, secs))) => {}
                _ = SYNC_WAKE.notified() => {}
            }
            // File reads on a share that does not answer can take the OS timeout; that wait
            // belongs on a thread of its own, not on a worker the other async tasks share.
            let app2 = app.clone();
            let _ = tauri::async_runtime::spawn_blocking(move || sync_poll_once(&app2)).await;
        }
    });
}
