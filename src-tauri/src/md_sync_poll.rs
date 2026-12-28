use super::*;

// The inbound poll: scanning the folder and applying what changed.

pub(crate) fn sync_blank_prompt(id: String) -> Prompt {
    Prompt {
        id,
        trashed_at: 0,
        name: String::new(),
        text: String::new(),
        color: String::new(),
        image: String::new(),
        show_image: false,
        copy_image: false,
        file_path: String::new(),
        pdf_page: 0,
        icon_path: String::new(),
        caption: String::new(),
        caption_size: 0,
        font: String::new(),
        font_size: 0,
        favorite: false,
        tags: Vec::new(),
        notes: String::new(),
        hotkey: String::new(),
        hotkey_paste: String::new(),
        variants: Vec::new(),
        rotate_mode: String::new(),
        rotate_auto: false,
        media_duration_ms: 0,
        media_width: 0,
        media_height: 0,
        media_size_bytes: 0,
        image_text: String::new(),
        // The Markdown mirror never carries a confidential entry at all (see
        // sync_eligible), so a blank starting point is always non-confidential.
        secret: false,
    }
}

// The apply half of sync_poll_once, free of any window or file access so a test can
// drive it: takes the candidates the scan collected (stem, file content, is_new)
// and folds them into the store. `on_replace` sees a prompt right before a file
// replaces it (the caller keeps a restore point). The caller persists whichever
// changed flag is set, then notifies the main window with the affected IDs.
// A file or icon path a synced file names stays as written, but one this library did not trust
// before the round (not held already, not inside one of `roots`) is marked untrusted, so the
// folder cannot make this machine show or copy an arbitrary local file.
pub(crate) fn sync_poll_apply(
    store: &mut Store,
    candidates: Vec<(String, String, bool)>,
    roots: &[PathBuf],
    on_replace: &mut dyn FnMut(&Settings, &Prompt, &Prompt),
) -> (bool, bool, Vec<String>, bool) {
    let pre_import = crate::asset_scope::trusted_stored_keys(store);
    let mut applied: Vec<String> = Vec::new();
    let mut changed = false;
    let mut settings_changed = false;
    let mut placements_touched = false;
    let mut full = false;
    let mut views_before: Option<Vec<View>> = None;
    for (stem, content, is_new) in candidates {
        // parse_frontmatter is cheap string splitting and apply_md_to_prompt re-parses itself, so
        // threading one shared HashMap through it is not worth the signature change.
        let fields = parse_frontmatter(&content).filter(|(f, _)| md_is_ours(f)).map(|(f, _)| f);
        let mut is_new = is_new;
        if is_new && !store.prompts.iter().any(|p| p.id == stem) && store.trash.iter().any(|p| p.id == stem && !p.secret) {
            // Trashed here, and its file is written again with no delete marker beside it: the
            // other machine restored it (or edited it after the delete), which is newer than the
            // delete this machine acted on. It comes back out of the trash with the file's text;
            // a second row with the same id would break restore, delete and purge. A file with
            // no such evidence is the delete's own leftover and stays out.
            if !sync_restore_evidence(store, &stem, &content) {
                continue;
            }
            if crate::trash::restore_trashed_core(store, &stem, |_| true).is_err() {
                continue;
            }
            is_new = false;
            changed = true;
            settings_changed = true;
            full = true;
        }
        if is_new {
            if store.prompts.iter().any(|p| p.id == stem) {
                continue; // added by something else in the meantime
            }
            if store.trash.iter().any(|p| p.id == stem) {
                continue; // a confidential entry in the trash: never imported
            }
            let Some(np) = apply_md_with_tags(&sync_blank_prompt(stem), &content, &canonical_tags(&store.prompts)) else { continue };
            let id = np.id.clone();
            applied.push(id.clone());
            store.prompts.push(np);
            let (placed, folders_touched_here, _) = fields
                .as_ref()
                .map(|f| apply_md_placement(&mut store.settings, &id, f))
                .unwrap_or((false, false, false));
            if folders_touched_here {
                placements_touched = true;
            }
            // A placed file changed the settings itself; an unplaced one gets a
            // view membership below. Either way the settings are dirty.
            settings_changed = true;
            full = true;
            if !placed {
                seat_restored_in_active_view(&mut store.settings, &id);
            }
            changed = true;
        } else if let Some(idx) = store.prompts.iter().position(|p| p.id == stem) {
            if store.prompts[idx].secret {
                // A confidential entry never has a file of its own: its text here is
                // ciphertext, and a stray plaintext file with the same id (written by a
                // machine that does not know it is confidential) must not replace it.
                continue;
            }
            let placement = sync_placement_for(&store.prompts[idx], &store.settings);
            let unchanged = sync_md_matches(&store.prompts[idx], &placement, &content);
            if unchanged {
                continue; // a concurrent edit already made this file's content current
            }
            if let Some(updated) = apply_md_with_tags(&store.prompts[idx], &content, &canonical_tags(&store.prompts)) {
                // A file that only moved or recoloured a tile leaves the prompt itself
                // as it was: replacing it would count as a change, save the prompts and
                // write every file again for nothing.
                let blank = SyncPlacement::default();
                if prompt_to_md(&store.prompts[idx], &blank) != prompt_to_md(&updated, &blank) {
                    on_replace(&store.settings, &store.prompts[idx], &updated);
                    applied.push(updated.id.clone());
                    store.prompts[idx] = updated;
                    changed = true;
                }
            }
            if let Some(f) = fields.as_ref() {
                if !full {
                    views_before.get_or_insert_with(|| store.settings.views.clone());
                }
                let (placed, folders_touched_here, view_renamed) = apply_md_placement(&mut store.settings, &stem, f);
                if placed || view_renamed {
                    settings_changed = true;
                }
                if folders_touched_here {
                    placements_touched = true;
                    settings_changed = true;
                    full = true;
                }
            }
        } // else: deleted while we were reading files; nothing left to update
    }
    if !applied.is_empty() && crate::asset_scope::distrust_foreign_paths(store, &applied, &pre_import, roots) {
        settings_changed = true;
        full = true;
    }
    if placements_touched {
        let prompt_ids: Vec<String> = store.prompts.iter().map(|p| p.id.clone()).collect();
        let view_ids: Vec<String> = store.settings.views.iter().map(|v| v.id.clone()).collect();
        sync_normalize_tile_folders(&mut store.settings.tile_folders, &prompt_ids, &view_ids);
        sync_normalize_float_folders(&mut store.settings.float_folders, &prompt_ids);
    }
    // The placement writer reports a successful placement even when the file
    // repeated the tile's current cell. Only a change to the views needs a refetch.
    full |= views_before.is_some_and(|before| !same_sync_views(&before, &store.settings.views));
    (changed, settings_changed, applied, full)
}

fn same_sync_views(before: &[View], after: &[View]) -> bool {
    before.len() == after.len()
        && before.iter().zip(after).all(|(a, b)| {
            a.id == b.id && a.name == b.name && a.cols == b.cols && a.rows == b.rows
                && a.layouts == b.layouts && a.color == b.color && a.members == b.members
                && a.sync_ids == b.sync_ids
        })
}

// Whether importing the file would change the prompt itself, not only where its tile sits.
fn sync_file_replaces(p: &Prompt, content: &str) -> bool {
    let blank = SyncPlacement::default();
    apply_md_with_tags(p, content, &HashMap::new()).is_some_and(|updated| prompt_to_md(p, &blank) != prompt_to_md(&updated, &blank))
}

// Puts the files of candidates that were never applied back to "noted, not read".
pub(crate) fn sync_requeue_candidates(dir: &Path, candidates: &[(String, String, bool)]) {
    let mut seen = sync_seen_lock();
    for (stem, _, _) in candidates {
        if let Some(entry) = seen.get_mut(&sync_seen_key(&dir.join(format!("{stem}.md")))) {
            entry.handled = false;
            entry.hash = 0;
        }
    }
}

// Whether a delete marker that still counts lies in the folder for this stem.
fn sync_tomb_live(dir: &Path, stem: &str) -> bool {
    let path = sync_tomb_path(dir, stem);
    sync_tomb_read(&path).is_some_and(|t| !sync_tomb_expired(&path, &t))
}

// A file skipped beside a live marker is read again once that marker is gone: a cloud client
// can deliver a restored file before it delivers the marker's removal.
fn sync_requeue_unmarked(dir: &Path) {
    let mut beside = sync_state().beside_marker.lock().unwrap_or_else(|e| e.into_inner());
    let gone: Vec<(String, String, bool)> =
        beside.iter().filter(|stem| !sync_tomb_live(dir, stem)).map(|stem| (stem.clone(), String::new(), false)).collect();
    for (stem, ..) in &gone {
        beside.remove(stem);
    }
    sync_requeue_candidates(dir, &gone);
}

// Queues the folder write again for a write the folder never took (it was away longer than the
// retries last) and for a file that is gone while its prompt is not. Only once every file present
// has been read, so a newer file is never written over; a folder that keeps refusing is asked
// ever less often.
fn sync_queue_owed_write(db: &Mutex<Store>, dir: &Path, host: &dyn SyncRoundHost, all: &[(String, String)]) {
    let present: HashMap<String, &str> = all.iter().map(|(stem, key)| (stem.to_ascii_lowercase(), key.as_str())).collect();
    let mut files: Vec<(String, String)> = Vec::new(); // (seen key, id)
    let mut missing = std::collections::HashSet::new();
    {
        let store = db.lock().unwrap_or_else(|e| e.into_inner());
        if store.prompts_locked || !sync_enabled(&store.settings) || store.settings.sync_restore_owed {
            return;
        }
        for p in store.prompts.iter().filter(|p| sync_eligible(p)) {
            match present.get(&p.id.to_ascii_lowercase()) {
                Some(key) => files.push((key.to_string(), p.id.clone())),
                None => {
                    missing.insert(p.id.clone());
                }
            }
        }
    }
    let mut owed = sync_state().owed.lock().unwrap_or_else(|e| e.into_inner());
    // Missing two rounds in a row: a client replacing a file may remove it for a moment.
    let gone = missing.iter().any(|id| owed.missing.contains(id));
    owed.missing = missing;
    if !gone && !sync_state().write_failed.load(Ordering::SeqCst) {
        (owed.wait, owed.tries) = (0, 0);
        return;
    }
    if owed.wait > 0 {
        owed.wait -= 1;
        return;
    }
    let unread = {
        let seen = sync_seen_lock();
        files.iter().any(|(key, id)| !seen.get(key).is_some_and(|s| s.handled && sync_stamp_of(&path_of(dir, id)) == Some(s.stamp)))
    };
    if unread {
        return;
    }
    owed.wait = 10 << owed.tries.min(6);
    owed.tries = owed.tries.saturating_add(1);
    drop(owed);
    host.write_due(&db.lock().unwrap_or_else(|e| e.into_inner()));
}

// Removes the markers that restores still owe the folder, before any marker is acted on, and
// returns the marker files the round may act on. A marker written after the restore is a newer
// delete and stays.
fn sync_settle_unmarks(db: &Mutex<Store>, dir: &Path, host: &dyn SyncRoundHost, mut tomb_files: Vec<PathBuf>) -> Vec<PathBuf> {
    let owed = {
        let store = db.lock().unwrap_or_else(|e| e.into_inner());
        if store.prompts_locked || !sync_enabled(&store.settings) {
            return tomb_files;
        }
        store.settings.sync_unmarks.clone()
    };
    let mut done = Vec::new();
    for (id, (seen, restored_at)) in owed {
        let path = sync_tomb_path(dir, &id);
        let settled = match sync_tomb_read(&path) {
            Some(content) if content == seen || content.parse::<u64>().is_ok_and(|at| at <= restored_at) => {
                tomb_files.retain(|f| f != &path);
                fs::remove_file(&path).map_or_else(|e| e.kind() == std::io::ErrorKind::NotFound, |()| true)
            }
            Some(_) => true,
            None => !path.exists(),
        };
        if settled {
            done.push(id);
        }
    }
    if !done.is_empty() {
        let mut store = db.lock().unwrap_or_else(|e| e.into_inner());
        for id in &done {
            store.settings.sync_unmarks.remove(id);
        }
        host.save(&store, false, true, false);
    }
    tomb_files
}

// A file the stat scan wants read this round.
pub(crate) struct SyncToRead {
    pub(crate) path: PathBuf,
    pub(crate) key: String,
    pub(crate) stem: String,
    pub(crate) name: String,
    pub(crate) stamp: SyncStamp,
}

// Metadata-only pass over the folder: decides which files changed and have settled, without
// reading a file or touching the store. An unchanged folder costs one directory read and no
// prompt or settings copy.
// Also returns (stem, key) of every file: the caller marks files of known prompts as known
// (SYNC_KNOWN) every round, changed or not, so the sweep's gate stays strict.
pub(crate) type SyncScanOut = (Vec<SyncToRead>, usize, Vec<(String, String)>);
#[cfg(test)]
pub(crate) fn sync_scan_folder(dir: &Path) -> std::io::Result<SyncScanOut> {
    sync_scan_round(dir).map(|(out, _)| out)
}

// The scan the poll runs: the files' result plus the paths of the folder's delete markers, seen
// in the same directory read.
pub(crate) fn sync_scan_round(dir: &Path) -> std::io::Result<(SyncScanOut, Vec<PathBuf>)> {
    sync_scan_folder_with(dir, sync_full_stat_due("scan", dir), &|_, listed| listed)
}

// The listing hands every entry's size and date over for free, but Windows refreshes them
// lazily for a file another program has open, so it can show an old stamp for a file that
// changed. A stamp is believed for the cheap "nothing happened" answer only: a file whose
// listing stamp equals the one remembered, and which was handled, is passed over. Every
// other file is stat-ed itself, and so is every file on a `full` round (due every
// SYNC_FULL_STAT_SECS), so a change the listing hides is found within that time. A file that
// is about to be read is always stat-ed first, so its stamp is its own. `view` lets a test
// replace what the listing says for a file.
pub(crate) fn sync_scan_folder_with(
    dir: &Path,
    full: bool,
    view: &dyn Fn(&Path, Option<SyncStamp>) -> Option<SyncStamp>,
) -> std::io::Result<(SyncScanOut, Vec<PathBuf>)> {
    let entries = fs::read_dir(dir)?;
    let mut to_read = Vec::new();
    let mut all: Vec<(String, String)> = Vec::new();
    let mut tombs: Vec<PathBuf> = Vec::new();
    let mut present: std::collections::HashSet<String> = std::collections::HashSet::new();
    let mut files = 0usize;
    for entry in entries {
        // Half a listing would pass every file it lacks for deleted, so the round fails instead.
        let entry = entry?;
        let path = entry.path();
        let ext = path.extension().and_then(|e| e.to_str());
        if ext == Some("deleted") {
            if path.file_stem().and_then(|s| s.to_str()).is_some_and(sync_safe_id) {
                tombs.push(path);
            }
            continue;
        }
        if ext != Some("md") {
            continue;
        }
        let Some(stem) = path.file_stem().and_then(|s| s.to_str()).map(str::to_string) else { continue };
        // The stem becomes a prompt id, and every id is written back out as a file
        // name: so it has to pass the same gate an outgoing id does.
        if !sync_safe_id(&stem) {
            continue;
        }
        let name = format!("{stem}.md");
        if name == "AGENTS.md" {
            continue; // the folder's own readme, never a prompt (the sweep skips it too)
        }
        files += 1;
        let key = sync_seen_key(&path);
        all.push((stem.clone(), key.clone()));
        present.insert(key.clone());
        if !full {
            let listed = match entry.file_type() {
                Ok(t) if !t.is_symlink() => entry.metadata().ok().map(|m| sync_stamp_from_meta(&m)),
                _ => None,
            };
            let listed = view(&path, listed);
            let unchanged = listed.is_some_and(|l| sync_seen_lock().get(&key).is_some_and(|p| p.handled && p.stamp == l));
            if unchanged {
                continue;
            }
        }
        let Some(stamp) = sync_stamp_of(&path) else { continue };
        // Metadata only, for every file in the folder: a folder whose files have not
        // changed since the last round costs not a single read.
        let decision = sync_scan_decision(sync_seen_lock().get(&key).copied(), stamp);
        if decision == SyncScan::Read {
            to_read.push(SyncToRead { path, key, stem, name, stamp });
        } else if decision == SyncScan::Settle {
            // The byte hash stays: a touch with the same bytes is then still no edit.
            let mut seen = sync_seen_lock();
            let hash = seen.get(&key).map_or(0, |p| p.hash);
            seen.insert(key, SyncSeen { stamp, handled: false, hash });
        }
    }
    // Files that are gone leave no entry behind: this map would otherwise grow for
    // the life of the process in a folder with a lot of coming and going. Only this
    // folder's entries: the map also holds other folders' files (the previous folder
    // after a switch), whose records a scan of this one has no business dropping.
    sync_seen_lock().retain(|key, _| Path::new(key).parent() != Some(dir) || present.contains(key));
    // A file that vanished is not known any more: if it comes back it is somebody's new file,
    // not one this instance may sweep.
    sync_known_lock().retain(|key| Path::new(key).parent() != Some(dir) || present.contains(key));
    Ok(((to_read, files, all), tombs))
}

// The inbound half: files into the DB. Runs on a timer (see start_sync_poll) rather than a
// filesystem watcher.
//
// The store mutex is held only briefly: once to check the guards and clone the prompt list,
// and once to apply what was found. All file I/O runs against that snapshot with no lock,
// so a slow or unreachable path (network share, unmounted drive) cannot block the app.
// apply_md_to_prompt is deliberately not computed during the unlocked scan: it would
// discard a UI edit made meanwhile. Only the cheap "does this file differ from the
// snapshot" check and the file-level lock happen unlocked; the merge runs under the store
// lock against each prompt's current state.
// What the round needs from the app around it. The round itself (scan, read, apply) is
// window-free so a test can run two instances against one folder; this is the part that
// keeps restore points, saves what changed and tells the open windows.
pub(crate) trait SyncRoundHost {
    /// A prompt is about to be replaced by the file's version.
    fn on_replace(&self, settings: &Settings, old: &Prompt, updated: &Prompt);
    /// Persist what the round changed (settings first, as `save_settings` and
    /// `save_prompts` are separate writes).
    fn save(&self, store: &Store, prompts_changed: bool, settings_changed: bool, trash_changed: bool);
    /// Prompts the round moved to the trash (their pills, hotkeys and windows let go).
    fn on_trashed(&self, ids: &[String]);
    /// The library is ahead of a file: a write has to follow.
    fn write_due(&self, store: &Store);
    /// Every open window still holds what it fetched last.
    fn notify(&self, refresh: StoreSyncRefresh<'_>);
    /// The folders an attachment path named by a synced file may point into and stay trusted.
    /// Empty by default: then only a path the library already held is trusted.
    fn attachment_roots(&self, _settings: &Settings) -> Vec<PathBuf> {
        Vec::new()
    }
    /// Prompt rows the database has not taken: nothing new counts as agreed meanwhile.
    fn rows_owed(&self) -> bool {
        persist_pending_prompt_data()
    }
    /// The files are read and nothing is applied yet: the library may still change here.
    fn before_apply(&self) {}
}

// An agreement is stored only after the prompt rows are: one that reaches the disk before its
// text makes the next start take the older row for the newer side and write it over the file.
pub(crate) fn sync_keep_agreed(host: &dyn SyncRoundHost, store: &mut Store, agreed: Vec<(String, u64, u64)>) {
    if !host.rows_owed() && sync_note_agreed(store, agreed) {
        host.save(store, false, true, false);
    }
}

// The file wins this round, so whatever the prompt said before is about to be gone. If both
// sides changed since the last sync this is the losing side of a conflict, so keep it as a
// restore point instead of dropping it, the same way an edit in the app keeps one. `open` is
// only asked for a database when there is something to keep.
pub(crate) fn sync_keep_replaced<C: std::borrow::Borrow<Connection>>(open: impl FnOnce() -> Option<C>, settings: &Settings, old: &Prompt, updated: &Prompt) {
    if !history_enabled(settings)
        || (old.name == updated.name && old.text == updated.text && old.variants == updated.variants)
    {
        return;
    }
    let cap = history_cap(settings);
    match open() {
        Some(c) => {
            if let Err(e) = db_add_version(std::borrow::Borrow::<Connection>::borrow(&c), &old.id, now_secs(), &old.name, &old.text, &old.variants, cap) {
                append_crash_log(&format!("prompt-sync: no restore point kept for {}: {e}", old.id));
            }
        }
        None => append_crash_log(&format!("prompt-sync: no restore point kept for {}: no DB connection", old.id)),
    }
}

pub(super) struct AppRoundHost<'a>(pub(super) &'a AppHandle);

impl SyncRoundHost for AppRoundHost<'_> {
    fn on_replace(&self, settings: &Settings, old: &Prompt, updated: &Prompt) {
        // A read-only instance keeps no restore point in the owner's database (host.save is
        // refused as well).
        if data_dir_write_blocked_quiet() {
            return;
        }
        sync_keep_replaced(|| db_conn_write(self.0), settings, old, updated);
    }

    fn write_due(&self, store: &Store) {
        spawn_sync_write_all(self.0, store);
    }

    fn on_trashed(&self, ids: &[String]) {
        for id in ids {
            close_floating_window(self.0, id);
            if let Some(conn) = db_conn_write(self.0) {
                discard_editor_draft_if(&conn, |t| t == id);
            }
        }
        rearm_hotkeys(self.0);
        sync_float_windows(self.0);
    }

    fn save(&self, store: &Store, prompts_changed: bool, settings_changed: bool, trash_changed: bool) {
        // Prompts and Settings are saved separately (save_prompts never touches settings): without
        // this a placement-only change would be echoed back out by save_prompts'
        // spawn_sync_write_all and then lost on restart while the file kept claiming the new
        // placement.
        if settings_changed {
            save_settings(self.0, &store.settings);
        }
        if trash_changed {
            save_prompts_and_trash(self.0, store);
        } else if prompts_changed {
            save_prompts(self.0, store);
        }
    }

    fn attachment_roots(&self, settings: &Settings) -> Vec<PathBuf> {
        crate::asset_scope::attachment_source_roots(self.0, settings)
    }

    fn notify(&self, refresh: StoreSyncRefresh<'_>) {
        let app = self.0;
        let _ = app.emit_to("main", "store-synced", refresh);
        notify_float_settings(app);
        rebuild_tray(app);
        // The float buttons read their own prompt again: a synced file may have changed it.
        let _ = app.emit("prompts-reloaded", ());
    }
}

pub(crate) fn sync_poll_once(app: &AppHandle) {
    let Some(state) = app.try_state::<Db>() else { return };
    let dir = {
        let store = lock(&state);
        if store.prompts_locked || !sync_enabled(&store.settings) {
            return;
        }
        sync_dir_path(app, &store.settings)
    };
    sync_poll_core(&state, &dir, &AppRoundHost(app));
}

// A file name can carry prompt text, so the log names a file by a short hash instead.
fn sync_file_tag(name: &str) -> String {
    format!("#{:08x}", sync_hash(name.as_bytes()) as u32)
}

fn path_of(dir: &Path, stem: &str) -> PathBuf {
    dir.join(format!("{stem}.md"))
}

// Gives a file's stem the spelling of the prompt it belongs to. The file system ignores case, so
// a file renamed only in case is still that prompt's file, not a second one.
fn sync_respell<'a>(stems: impl Iterator<Item = &'a mut String>, store: &Store) {
    // The library last: it wins over the trash.
    let ids: HashMap<String, &str> =
        store.trash.iter().chain(store.prompts.iter()).map(|p| (p.id.to_ascii_lowercase(), p.id.as_str())).collect();
    for stem in stems {
        if let Some(&id) = ids.get(&stem.to_ascii_lowercase()) {
            if id != stem.as_str() {
                *stem = id.to_string();
            }
        }
    }
}

// Acts on the folder's delete markers: a prompt the library still holds is moved to its trash
// (never dropped, so a local edit made meanwhile stays recoverable). Called with the folder
// lock held.
fn sync_poll_tombstones(db: &Mutex<Store>, dir: &Path, host: &dyn SyncRoundHost, tomb_files: &[PathBuf]) {
    let mut tombs = sync_tombs_from(tomb_files);
    let mut trashed: Vec<String> = Vec::new();
    let mut marks_changed = false;
    {
        let mut store = db.lock().unwrap_or_else(|e| e.into_inner());
        if store.prompts_locked || !sync_enabled(&store.settings) {
            return;
        }
        let now = sync_now_secs().max(1);
        // Which marker stems name a prompt or a trashed prompt, from one pass over each list
        // instead of a search of both per marker. A stem is looked at once and only its own
        // deletion changes its row, so the answers hold for the whole loop.
        sync_respell(tombs.iter_mut().map(|(stem, _, _)| stem), &store);
        let stems: std::collections::HashSet<&str> = tombs.iter().map(|(stem, _, _)| stem.as_str()).collect();
        let in_trash_plain: std::collections::HashSet<String> =
            store.trash.iter().filter(|p| !p.secret && stems.contains(p.id.as_str())).map(|p| p.id.clone()).collect();
        let in_library_plain: std::collections::HashSet<String> =
            store.prompts.iter().filter(|p| !p.secret && stems.contains(p.id.as_str())).map(|p| p.id.clone()).collect();
        for (stem, path, content) in &tombs {
            // A marker seen beside a trashed prompt: from here on its disappearance is evidence
            // that another machine restored the prompt.
            if in_trash_plain.contains(stem) && store.settings.sync_trash_marks.get(stem).is_none_or(|&m| m == 0) {
                store.settings.sync_trash_marks.insert(stem.clone(), now);
                marks_changed = true;
            }
            if sync_tomb_handled(path, content) {
                continue;
            }
            sync_tomb_note(path, content);
            if sync_tomb_expired(path, content) {
                continue;
            }
            // A confidential prompt is not part of the folder, so a delete there is not its.
            if in_library_plain.contains(stem)
                && matches!(crate::prompts::delete_prompt_core(&mut store, stem, now_secs(), |_, _| true), Ok(true))
            {
                store.settings.sync_trash_marks.insert(stem.clone(), now);
                trashed.push(stem.clone());
            }
        }
        // Marks of prompts that left the trash (restored, purged) are let go, except an owed one
        // (0) of a prompt that is gone from the library: its marker is still not in the folder,
        // and without the debt the next start would import the leftover file as a new prompt.
        // That debt ends when the marker is in the folder, or when there is no file left to
        // mark.
        // Only the ids the marks name matter, so the lists are filtered down to those.
        let before = store.settings.sync_trash_marks.len();
        let mut marks = std::mem::take(&mut store.settings.sync_trash_marks);
        let named: std::collections::HashSet<&str> = marks.keys().map(String::as_str).collect();
        let in_trash: std::collections::HashSet<String> =
            store.trash.iter().filter(|p| named.contains(p.id.as_str())).map(|p| p.id.clone()).collect();
        let live: std::collections::HashSet<String> =
            store.prompts.iter().filter(|p| named.contains(p.id.as_str())).map(|p| p.id.clone()).collect();
        let marked = &stems;
        marks.retain(|id, &mut m| {
            in_trash.contains(id)
                || (m == 0 && !live.contains(id) && !marked.contains(id.as_str()) && path_of(dir, id).exists())
        });
        marks_changed |= marks.len() != before;
        store.settings.sync_trash_marks = marks;
        // First sightings of the markers that are in the folder now are kept with the settings;
        // those of markers that are gone are let go.
        let mut seen: HashMap<String, (String, u64)> = HashMap::new();
        for (stem, path, content) in &tombs {
            seen.insert(stem.clone(), (content.clone(), sync_tomb_first_seen(path, content)));
        }
        if seen != store.settings.sync_tomb_seen {
            store.settings.sync_tomb_seen = seen;
            marks_changed = true;
        }
        if trashed.is_empty() && !marks_changed {
            return;
        }
        let moved = !trashed.is_empty();
        host.save(&store, moved, true, moved);
    }
    if trashed.is_empty() {
        return;
    }
    host.on_trashed(&trashed);
    host.notify(StoreSyncRefresh::FULL);
}

// Whether something in the folder could still undo a restore: it cannot be listed, a marker of a
// restored prompt is left, or a file holds other text than the library. A file the poll refuses
// anyway (too large, not text) or a missing one undoes nothing.
fn sync_restore_undoable(dir: &Path, prompts: &[Prompt], settings: &Settings) -> bool {
    if fs::read_dir(dir).is_err() {
        return true;
    }
    prompts.iter().filter(|p| sync_eligible(p)).any(|p| {
        if sync_tomb_path(dir, &p.id).exists() {
            return true;
        }
        match read_sync_file_capped(&path_of(dir, &p.id)) {
            Ok(bytes) => sync_decode_text(bytes).is_some_and(|c| !sync_md_matches(p, &sync_placement_for(p, settings), &c)),
            Err(e) => !matches!(e.kind(), std::io::ErrorKind::NotFound | std::io::ErrorKind::FileTooLarge),
        }
    })
}

// A file that could not be replaced, but whose text already has its conflict copy, counts as
// seen: the next try then replaces it without keeping the same text once more.
fn sync_note_kept_copies(dir: &Path, prompts: &[Prompt]) {
    let names: Vec<String> = fs::read_dir(dir)
        .map(|entries| entries.flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect())
        .unwrap_or_default();
    for p in prompts.iter().filter(|p| sync_eligible(p)) {
        let mut copies = names.iter().filter(|n| sync_is_conflict_copy_of(n, &p.id)).peekable();
        if copies.peek().is_none() {
            continue;
        }
        let path = path_of(dir, &p.id);
        let Ok(bytes) = read_sync_file_capped(&path) else { continue };
        if copies.any(|n| read_sync_file_capped(&dir.join(n)).is_ok_and(|copy| copy == bytes)) {
            sync_seen_record_own_write_of(&path, sync_hash(&bytes));
        }
    }
}

// Whether a restored library has been refused by the folder often enough to tell the user.
pub(crate) fn sync_restore_stuck(settings: &Settings) -> bool {
    settings.sync_restore_owed && sync_enabled(settings) && sync_state().restore_rounds.load(Ordering::SeqCst) >= SYNC_FAIL_MAX
}

// A restored backup wins over the folder once: the delete markers of the restored prompts go and
// the library is written over the folder, replaced text kept as a conflict copy. The debt stays
// while the folder could still undo the restore, and the poll applies nothing until then.
fn sync_settle_restore(db: &Mutex<Store>, dir: &Path, host: &dyn SyncRoundHost) {
    let store_lock = || db.lock().unwrap_or_else(|e| e.into_inner());
    let owed = |s: &Store| s.settings.sync_restore_owed && !s.prompts_locked && sync_enabled(&s.settings);
    let folder_set = {
        let store = store_lock();
        if !owed(&store) {
            return;
        }
        store.settings.ui_texts.get("syncDir").cloned()
    };
    // A folder that cannot be listed is left to the scan, which pauses the poll over it. Asked
    // without the store lock: a dead network share answers only after many seconds.
    if fs::read_dir(dir).is_err() {
        return;
    }
    let round;
    let (prompts, settings) = {
        let mut store = store_lock();
        if !owed(&store) || store.settings.ui_texts.get("syncDir") != folder_set.as_ref() {
            return;
        }
        // A folder that keeps refusing the write (read-only, full) is tried less often: each
        // try copies the library and logs every file it could not write.
        round = sync_state().restore_rounds.fetch_add(1, Ordering::SeqCst);
        if round >= SYNC_FAIL_MAX && u64::from(round) % SYNC_PAUSED_FACTOR != 0 {
            return;
        }
        let ids: Vec<String> = store.prompts.iter().filter(|p| sync_eligible(p)).map(|p| p.id.clone()).collect();
        for id in &ids {
            store.settings.sync_trash_marks.remove(id);
            store.settings.sync_tomb_seen.remove(id);
        }
        (sync_slim_prompts(&store.prompts), store.settings.clone())
    };
    for p in prompts.iter().filter(|p| sync_eligible(p)) {
        let marker = sync_tomb_path(dir, &p.id);
        if marker.exists() {
            log_err("md_sync_poll remove file marker", fs::remove_file(&marker));
        }
        // An earlier try may have written this file: what it holds now counts as unsaved.
        sync_synced_lock().remove(&sync_seen_key(&path_of(dir, &p.id)));
    }
    let same_folder = |s: &Settings| {
        if s.ui_texts.get("syncDir") == settings.ui_texts.get("syncDir") { dir.to_path_buf() } else { PathBuf::new() }
    };
    let agreed = std::cell::RefCell::new(Vec::new());
    sync_write_all_now_core(
        dir,
        &prompts,
        &settings,
        &|id| sync_live_in(db, id),
        &|| sync_target_current_in(db, dir, same_folder),
        &|id, file, render| agreed.borrow_mut().push((id.to_string(), file, render)),
    );
    {
        let mut store = db.lock().unwrap_or_else(|e| e.into_inner());
        sync_keep_agreed(host, &mut store, agreed.into_inner());
    }
    if sync_restore_undoable(dir, &prompts, &settings) {
        sync_note_kept_copies(dir, &prompts);
        if round + 1 == SYNC_FAIL_MAX {
            append_crash_log("prompt-sync: the restored library could not be written to the folder yet; changes from the folder wait until it is");
        }
        return;
    }
    sync_state().restore_rounds.store(0, Ordering::SeqCst);
    let mut store = store_lock();
    store.settings.sync_restore_owed = false;
    host.save(&store, false, true, false);
}

pub(crate) fn sync_poll_core(db: &Mutex<Store>, dir: &Path, host: &dyn SyncRoundHost) {
    let store_lock = || db.lock().unwrap_or_else(|e| e.into_inner());
    let dir = dir.to_path_buf();
    // A folder that is back is read whole before a save may write into it.
    let _hold = (sync_state().learn_due.load(Ordering::SeqCst) && dir.is_dir()).then(sync_hold_writes_for_activation);
    sync_learn_returned_folder(db, &dir, host);
    sync_note_folder(db, &dir, host);
    // Ahead of the run lock: the write takes it itself.
    sync_settle_restore(db, &dir, host);
    let run = sync_run_lock();
    sync_requeue_unmarked(&dir);
    let ((mut to_read, files, mut all), tomb_files) = match sync_scan_round(&dir) {
        Ok(r) => r,
        Err(e) => {
            // An unreachable folder (a network share that is not mounted, a removed
            // drive) must not turn into a failure every few seconds for the rest of
            // the session. After enough failed rounds the poll pauses and says so.
            // A write that is owed is queued in the first round that finds the folder again.
            *sync_state().owed.lock().unwrap_or_else(|e| e.into_inner()) = SyncOwed::default();
            let max = SYNC_FAIL_MAX;
            let just_paused = {
                let mut h = sync_health_lock();
                sync_health_note_fail(&mut h, max, &e.to_string())
            };
            if just_paused {
                append_crash_log(&format!(
                    "prompt-sync: paused after {max} rounds that could not read {}: {e}",
                    dir.display()
                ));
            }
            return;
        }
    };
    {
        let mut h = sync_health_lock();
        sync_health_note_ok(&mut h, files, sync_now_secs());
    }
    {
        // The files of known prompts count as known (SYNC_KNOWN) every round, changed or not,
        // taken against the library's ids. The scan is stat-only with no snapshot, so the step
        // lives here; the guards are rechecked under the same lock.
        let store = store_lock();
        if store.prompts_locked || !sync_enabled(&store.settings) || store.settings.sync_restore_owed {
            return;
        }
        sync_respell(all.iter_mut().map(|(stem, _)| stem).chain(to_read.iter_mut().map(|r| &mut r.stem)), &store);
        let ids: std::collections::HashSet<&str> = store.prompts.iter().map(|p| p.id.as_str()).collect();
        let mut known = sync_known_lock();
        for (stem, key) in &all {
            if ids.contains(stem.as_str()) && !known.contains(key) {
                known.insert(key.clone());
            }
        }
    }
    let tomb_files = sync_settle_unmarks(db, &dir, host, tomb_files);
    sync_poll_tombstones(db, &dir, host, &tomb_files);
    if to_read.is_empty() {
        sync_queue_owed_write(db, &dir, host, &all);
        return; // nothing changed: no prompt or settings copy is made
    }
    // Only now, with at least one file to read, is the library copied for the
    // comparison against what each file would be written as.
    let (snapshot, settings_snapshot) = {
        let store = store_lock();
        if store.prompts_locked || !sync_enabled(&store.settings) {
            return;
        }
        (sync_slim_prompts(&store.prompts), store.settings.clone())
    };
    let mut candidates: Vec<(String, String, bool)> = Vec::new(); // (stem, content, is_new)
    let mut agreed: Vec<(String, u64, u64)> = Vec::new();
    let mut read_hashes: Vec<(String, u64, SyncStamp)> = Vec::new(); // of the candidates
    let mut write_due = false;
    // What the library's prompts rendered to when their files were judged.
    let mut read_renders: HashMap<String, u64> = HashMap::new();
    for SyncToRead { path, key, stem, name, stamp } in to_read {
        // Acquire the file lock before reading, so it actually protects the read from a concurrent
        // writer.
        // A folder that does not let this user create files (a read-only share handed out for
        // reading) can never take the lock, and nobody here writes into it either: read as is.
        let locked = sync_lock_acquire(&path);
        if !locked && !sync_lock_refused_by_folder(&path) {
            continue; // someone else is mid-write; retry next cycle
        }
        let read = read_file_capped(&path, MAX_SYNC_MD_BYTES);
        if locked {
            sync_lock_release(&path);
        }
        // A failed read (a cloud placeholder that did not download, a handle held for a moment)
        // says nothing about the file: it stays unhandled and is read again next round. Only
        // a too-big file is refused for good.
        if matches!(&read, Err(e) if *e != size_error(MAX_SYNC_MD_BYTES)) {
            continue;
        }
        let bytes = read.ok();
        let hash = bytes.as_deref().map(sync_hash).unwrap_or(0);
        let content = bytes.and_then(sync_decode_text);
        // The same bytes as last time: only the file's time changed.
        let touched = hash != 0 && sync_seen_lock().get(&key).is_some_and(|s| s.hash == hash);
        // Whatever the read said, this stamp has now been dealt with: a file that
        // is too big or unreadable must not be retried (and re-logged) every round.
        sync_seen_lock().insert(key, SyncSeen { stamp, handled: true, hash });
        let Some(content) = content else {
            // Refused, never truncated: a half file would be imported as the whole
            // prompt. The user only ever learns why from the error log, so say it.
            if stamp.len > MAX_SYNC_MD_BYTES {
                append_crash_log(&format!(
                    "prompt-sync: file {} is {} bytes, past the {} byte limit, skipped and not truncated",
                    sync_file_tag(&name),
                    stamp.len, MAX_SYNC_MD_BYTES
                ));
            } else {
                append_crash_log(&format!("prompt-sync: file {} could not be read as UTF-8 text, skipped", sync_file_tag(&name)));
            }
            continue;
        };
        if let Some(idx) = snapshot.iter().position(|p| p.id == stem) {
            if snapshot[idx].secret {
                append_crash_log(&format!("prompt-sync: file {} belongs to a confidential prompt, skipped", sync_file_tag(&name)));
                continue;
            }
            // A broken header: nothing to import and nothing agreed. The next write keeps a copy
            // before it replaces the file.
            if !content.is_empty() && !parse_frontmatter(&content).is_some_and(|(fields, _)| md_is_ours(&fields)) {
                append_crash_log(&format!("prompt-sync: file {} has no readable header, not imported", sync_file_tag(&name)));
                continue;
            }
            let placement = sync_placement_for(&snapshot[idx], &settings_snapshot);
            if sync_md_matches(&snapshot[idx], &placement, &content) {
                let render = sync_render_hash(&snapshot[idx], &settings_snapshot);
                sync_synced_note(&path_of(&dir, &stem), render);
                agreed.push((stem, hash, render));
                continue; // matches what we would write ourselves: not a real change
            }
            // Nothing new in the file, so the difference is the library's: it is written, not
            // replaced by the old version.
            if touched || sync_library_ahead(&settings_snapshot, &snapshot[idx], hash) {
                write_due = true;
                continue;
            }
            // The file is about to replace the prompt. Text the folder never had is kept first,
            // with or without history; without that copy nothing is imported.
            let render = sync_render_hash(&snapshot[idx], &settings_snapshot);
            let unsaved = settings_snapshot.sync_agreed.get(&stem).is_none_or(|&(_, agreed)| agreed != render);
            if unsaved && sync_file_replaces(&snapshot[idx], &content) {
                let own = prompt_to_md(&snapshot[idx], &placement);
                if sync_keep_conflict_copy(&dir, &stem, own.as_bytes()).is_none() {
                    append_crash_log(&format!(
                        "prompt-sync: the text in the app for file {} could not be kept as a copy, trying again",
                        sync_file_tag(&name)
                    ));
                    sync_requeue_candidates(&dir, &[(stem, content, false)]);
                    continue;
                }
            }
            read_renders.insert(stem.clone(), render);
            read_hashes.push((stem.clone(), hash, stamp));
            candidates.push((stem, content, false));
        } else if sync_tomb_live(&dir, &stem) {
            // A file beside a live delete marker is the delete's own leftover, not a newer
            // state: a machine that never had the prompt must not import it either.
            sync_state().beside_marker.lock().unwrap_or_else(|e| e.into_inner()).insert(stem);
            continue;
        } else if sync_judge_arrived(db, &dir, &stem, &snapshot, host) {
            continue;
        } else {
            read_hashes.push((stem.clone(), hash, stamp));
            candidates.push((stem, content, true));
        }
    }
    // The file reads are done; applying touches only the in-memory library. Until it has, these
    // files count as unread: a folder write that gets in between keeps a copy of their text.
    sync_requeue_candidates(&dir, &candidates);
    drop(run);
    if candidates.is_empty() && agreed.is_empty() && !write_due {
        return;
    }
    host.before_apply();
    let mut store = store_lock();
    if store.prompts_locked || !sync_enabled(&store.settings) {
        // Not applied, so not dealt with: the files are read again once the library is
        // free, instead of being dropped and later overwritten without a copy.
        sync_requeue_candidates(&dir, &candidates);
        return;
    }
    // A prompt that changed, appeared or went since the files were judged is judged again next round.
    let (candidates, stale): (Vec<_>, Vec<_>) = candidates.into_iter().partition(|(stem, _, is_new)| {
        store
            .prompts
            .iter()
            .find(|p| &p.id == stem)
            .map_or(*is_new, |p| !*is_new && read_renders.get(stem) == Some(&sync_render_hash(p, &store.settings)))
    });
    sync_requeue_candidates(&dir, &stale);
    if candidates.is_empty() {
        sync_keep_agreed(host, &mut store, agreed);
        if write_due {
            host.write_due(&store);
        }
        return;
    }
    let stems: Vec<String> = candidates.iter().map(|(stem, _, _)| stem.clone()).collect();
    let trash_before = store.trash.len();
    let roots = host.attachment_roots(&store.settings);
    let (changed, settings_changed, ids, full) =
        sync_poll_apply(&mut store, candidates, &roots, &mut |settings, old, updated| host.on_replace(settings, old, updated));
    // The library now agrees with these files (or the file was refused): from here on a save
    // that renders the same is not a newer state than the file's.
    for stem in &stems {
        if let Some(p) = store.prompts.iter().find(|p| &p.id == stem && sync_eligible(p)) {
            let render = sync_render_hash(p, &store.settings);
            sync_synced_note(&path_of(&dir, stem), render);
            if let Some((_, hash, _)) = read_hashes.iter().find(|(id, ..)| id == stem) {
                agreed.push((stem.clone(), *hash, render));
            }
        }
    }
    {
        let mut seen = sync_seen_lock();
        for (stem, hash, stamp) in read_hashes.iter().filter(|(id, ..)| stems.contains(id)) {
            let Some(entry) = seen.get_mut(&sync_seen_key(&path_of(&dir, stem))) else { continue };
            if !entry.handled && entry.stamp == *stamp {
                *entry = SyncSeen { stamp: *stamp, handled: true, hash: *hash };
            } else if entry.hash != *hash {
                // Written in between: the file gets what the library holds now.
                write_due = true;
            }
        }
    }
    let trash_changed = store.trash.len() != trash_before;
    host.save(&store, changed, settings_changed, trash_changed);
    sync_keep_agreed(host, &mut store, agreed);
    if write_due {
        host.write_due(&store);
    }
    drop(store);
    if changed || settings_changed {
        host.notify(StoreSyncRefresh { full: full || ids.is_empty(), ids: &ids });
    }
}
