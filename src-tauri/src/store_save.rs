use super::*;

// load_store()'s half of the relative to absolute file_path round trip (the other half is
// strip_data_dir_prefix), run over both prompts and trash and unit-testable without an
// AppHandle.
pub(crate) fn resolve_relative_file_paths(dir: &Path, rows: &mut [Prompt]) {
    for p in rows.iter_mut() {
        if !p.file_path.is_empty() && Path::new(&p.file_path).is_relative() {
            // Only a bare file name is meant here (demo rows). A path with a parent or sub
            // folder would resolve outside the data folder, so that row loses the path.
            let mut parts = Path::new(&p.file_path).components();
            let bare = matches!(
                (parts.next(), parts.next()),
                (Some(std::path::Component::Normal(_)), None)
            );
            if bare {
                p.file_path = dir.join(&p.file_path).to_string_lossy().to_string();
            } else {
                p.file_path.clear();
            }
        }
        // A row from a backup made before the data folder moved still names the old folder, which
        // may be cleaned up by now. The move brought the file along under the same unique name.
        for field in [&mut p.file_path, &mut p.icon_path] {
            if let Some(here) = moved_media_path(field, dir).filter(|h| h.is_file()) {
                if !Path::new(field.as_str()).exists() {
                    *field = here.to_string_lossy().to_string();
                }
            }
        }
    }
}

// Where a file the app stored in another data folder lies if it was moved to `dir`: the same
// subfolder and name. None for a path that is not such a file or already lies in `dir`.
pub(crate) fn moved_media_path(path: &str, dir: &Path) -> Option<PathBuf> {
    let from = Path::new(path);
    let name = from.file_name()?.to_str()?;
    let sub = match from.parent()?.file_name()?.to_str()?.to_ascii_lowercase().as_str() {
        "files" if is_attachment_copy_name(name) => "files",
        "recordings" if is_app_recording_name(name) => "recordings",
        _ => return None,
    };
    let here = dir.join(sub).join(name);
    (pending_key(&here.to_string_lossy()) != pending_key(path)).then_some(here)
}

// True when dir is exactly where demo mode's redirect points: an exact path comparison,
// never a folder-name guess.
pub(crate) fn data_dir_is_demo(app: &AppHandle, dir: &Path) -> bool {
    dir == default_data_dir(app).join(DEMO_SUBFOLDER)
}

// The other half of load_store()'s relative to absolute file_path resolution, reversed
// right before anything is persisted or exported, so a demo prompt's attachment is never
// saved as an absolute path containing the Windows account name. It only touches a path
// whose parent is exactly the live data dir. Every caller of db_write_prompts,
// db_write_prompts_and_trash, sync_write_all_impl and export_prompts must run its prompts
// through this first.
// Only in demo mode (is_demo, an exact path check made by the caller): in portable mode the
// data dir is the exe folder and custom data dirs are common, so a real attachment picked
// from directly inside it would otherwise be stripped to a bare filename that breaks after
// a data-dir move.
pub(crate) fn strip_data_dir_prefix<'a>(dir: &Path, is_demo: bool, prompts: &'a [Prompt]) -> std::borrow::Cow<'a, [Prompt]> {
    if !is_demo {
        return std::borrow::Cow::Borrowed(prompts);
    }
    if !prompts.iter().any(|p| !p.file_path.is_empty() && Path::new(&p.file_path).parent() == Some(dir)) {
        return std::borrow::Cow::Borrowed(prompts);
    }
    let mut out = prompts.to_vec();
    for p in out.iter_mut() {
        if Path::new(&p.file_path).parent() == Some(dir) {
            if let Some(name) = Path::new(&p.file_path).file_name() {
                p.file_path = name.to_string_lossy().to_string();
            }
        }
    }
    std::borrow::Cow::Owned(out)
}

// The error code of a command whose prompt save did not land. With rows the load could not read,
// every prompt write is refused, and the disk is not the reason.
pub(crate) fn save_refusal(store: &Store) -> String {
    let unreadable = store.prompts_locked && UNREADABLE_ROWS.load(Ordering::Relaxed) > 0;
    String::from(if unreadable { "prompts-locked" } else { "save-failed" })
}

// Returns whether the prompts made it to the database: callers that follow a save with a
// destructive step (deleting an orphaned attachment file) must skip that step when this is
// false, or the deletion can outlive the very change that made the file orphaned. A failed
// write is retried, then reported to the window; the data stays in memory.
pub(crate) fn save_prompts(app: &AppHandle, store: &Store) -> bool {
    if data_dir_write_blocked(app) {
        return false;
    }
    // Safety valve: if some rows failed to decrypt at load, the in-memory list is a subset of
    // what is on disk, and rewriting the table would delete the unreadable rows. Prompt
    // changes are not persisted until that is resolved.
    if store.prompts_locked {
        return false;
    }
    // A move that failed to reach the trash table is still pending: writing `prompts` alone now
    // would drop the moved row from both tables, so the pair is written together.
    if prompts_write_needs_trash() {
        return save_prompts_and_trash(app, store);
    }
    let dir = data_dir(app);
    let prompts = strip_data_dir_prefix(&dir, data_dir_is_demo(app, &dir), &store.prompts);
    // The map only advances on a committed write, so a failed attempt leaves it describing what
    // the rolled-back table holds and the next attempt starts from the same state.
    let written = persist(app, "prompts", |conn| db_write_prompts_delta(conn, &prompts, &mut store.written.borrow_mut()));
    let Some(delta) = written else {
        return false;
    };
    store.sync_search_index_delta(&delta);
    crate::asset_scope::allow_store_files(app, store);
    spawn_sync_write_all(app, store); // Prompt-folders-as-Markdown: no-op unless the feature is on
    true
}

// The save of one prompt command (see RowChange): only that prompt's rows are written, which
// does not depend on how many other prompts there are. Anything the narrow write cannot vouch
// for (a write still owed, a table that is not what the map describes) takes the full save.
pub(crate) fn save_prompt_change(app: &AppHandle, store: &Store, change: RowChange) -> bool {
    save_change(app, store, change, None)
}

// The same with a write that belongs to the change (the version snapshot of an edit): it runs in
// the transaction of the rows, so it costs no connection and no commit of its own, and lands only
// if the rows do. `also` handles its own errors; a lost snapshot never fails the edit.
pub(crate) fn save_prompt_change_also(app: &AppHandle, store: &Store, change: RowChange, also: &dyn Fn(&Connection)) -> bool {
    save_change(app, store, change, Some(also))
}

// An add, a delete or a restore, which change the settings (the cell, the view) along with the
// rows: both go in one transaction on one connection, so there is one open and one commit, and
// the pair lands whole or not at all. A situation the combined write does not cover (the settings
// row locked, a write still owed, a table the row map does not describe) takes the two writes one
// after the other, settings first, as before.
//
// `also` is a write that belongs to the change (see save_prompt_change_also).
pub(crate) fn save_settings_and_change(app: &AppHandle, store: &Store, original: &Settings, change: RowChange, also: Option<&dyn Fn(&Connection)>) -> bool {
    let apart = || {
        let saved = save_settings_then_rows(app, store, original, |s| save_prompt_change(app, s, change));
        run_also(saved, also, || db_conn(app))
    };
    if settings_go_apart(SETTINGS_LOCKED.load(Ordering::Relaxed), persist_pending("settings")) {
        return apart();
    }
    match write_change(app, store, change, Some(&store.settings), also) {
        Saved::Done => true,
        Saved::Failed => false,
        Saved::Apart => apart(),
    }
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Saved {
    Done,
    Failed,
    // Nothing was written; the caller takes the two-step path.
    Apart,
}

// The settings row cannot join the rows' transaction while it is locked or owes a write: the two
// are then saved one after the other.
pub(crate) fn settings_go_apart(settings_locked: bool, settings_owed: bool) -> bool {
    settings_locked || settings_owed
}

// What is settled before anything is written. A blocked data folder or locked prompt rows fail a
// rows-only save; a save that carries the settings takes the two-step path, which reports that
// itself. A change whose prompt is not where it should be, or rows still owed, also take the
// full save.
pub(crate) fn precheck(blocked: bool, with_settings: bool, row_found: bool, rows_owed: bool) -> Option<Saved> {
    if blocked {
        return Some(if with_settings { Saved::Apart } else { Saved::Failed });
    }
    if !row_found || rows_owed {
        return Some(Saved::Apart);
    }
    None
}

// persist_all answers None when the write failed for good, Some(None) when the narrow write
// declined (nothing written), Some(Some(_)) when it landed.
pub(crate) fn saved_of<T>(outcome: &Option<Option<T>>) -> Saved {
    match outcome {
        None => Saved::Failed,
        Some(None) => Saved::Apart,
        Some(Some(_)) => Saved::Done,
    }
}

// What the settings write of a combined save reports to the delayed writer: only a save that
// carried the settings and went through or failed settles it; one that was handed on writes them
// itself.
pub(crate) fn settle_of(with_settings: bool, saved: &Saved) -> Option<SettingsWrite> {
    match (with_settings, saved) {
        (true, Saved::Done) => Some(SettingsWrite::Written),
        (true, Saved::Failed) => Some(SettingsWrite::Failed),
        _ => None,
    }
}

// Runs the write that belongs to a saved change on a connection of its own, for a save that did
// not go through the change's transaction. A change that did not save runs nothing.
pub(crate) fn run_also(saved: bool, also: Option<&dyn Fn(&Connection)>, open: impl FnOnce() -> Option<Connection>) -> bool {
    if let (true, Some(also)) = (saved, also) {
        match open() {
            Some(conn) => also(&conn),
            None => append_crash_log("a write that belongs to a saved change was skipped: no DB connection"),
        }
    }
    saved
}

fn save_change(app: &AppHandle, store: &Store, change: RowChange, also: Option<&dyn Fn(&Connection)>) -> bool {
    match write_change(app, store, change, None, also) {
        Saved::Done => true,
        Saved::Failed => false,
        Saved::Apart => {
            let saved = match change {
                RowChange::Edited(_) | RowChange::Added(_) => save_prompts(app, store),
                RowChange::Trashed(_) | RowChange::Restored { .. } => save_prompts_and_trash(app, store),
            };
            run_also(saved, also, || db_conn(app))
        }
    }
}

fn write_change(app: &AppHandle, store: &Store, change: RowChange, settings: Option<&Settings>, also: Option<&dyn Fn(&Connection)>) -> Saved {
    let row = change.row(store);
    if let Some(early) = precheck(data_dir_write_blocked(app) || store.prompts_locked, settings.is_some(), row.is_some(), persist_pending_prompt_data()) {
        return early;
    }
    let Some(row) = row else {
        return Saved::Apart;
    };
    let dir = data_dir(app);
    let stripped = strip_data_dir_prefix(&dir, data_dir_is_demo(app, &dir), std::slice::from_ref(row));
    let alongside = |conn: &Connection| {
        if let Some(also) = also {
            also(conn);
        }
        match settings {
            Some(s) => db_write_settings(conn, s),
            None => Ok(()),
        }
    };
    // The settings write lock is held across the write the way save_settings holds it.
    let writing = settings.map(|s| {
        mirror_minimize_to_tray(s);
        settings_write_lock()
    });
    let kinds = if settings.is_some() { change.kinds_with_settings() } else { change.kinds() };
    let outcome = persist_all(app, kinds, |conn| {
        db_write_row_change_with(conn, change, &stripped[0], store.prompts.len(), store.trash.len(), &mut store.written.borrow_mut(), &alongside)
    });
    let saved = saved_of(&outcome);
    if let Some(write) = settle_of(settings.is_some(), &saved) {
        SETTINGS_DELAY.settle_immediate(write);
    }
    if saved == Saved::Done {
        if let Some(s) = settings {
            crate::asset_scope::allow_app_dirs(app, s);
        }
        drop(writing);
        store.sync_search_index_change(change);
        if !matches!(change, RowChange::Trashed(_)) {
            crate::asset_scope::allow_row_files(app, store, row);
        }
        spawn_sync_write_all(app, store);
    }
    saved
}

pub(crate) fn save_trash(app: &AppHandle, store: &Store) -> bool {
    if data_dir_write_blocked(app) {
        return false;
    }
    // Same lock as save_prompts: an unreadable-row situation must never trigger a
    // destructive rewrite of a second table either.
    if store.prompts_locked {
        return false;
    }
    let dir = data_dir(app);
    let trash = strip_data_dir_prefix(&dir, data_dir_is_demo(app, &dir), &store.trash);
    persist(app, "trash", |conn| db_write_trash(conn, &trash, &mut store.written.borrow_mut())).is_some()
}

// The atomic counterpart to save_prompts + save_trash for delete_prompt/restore_prompt
// (see db_write_prompts_and_trash).
pub(crate) fn save_prompts_and_trash(app: &AppHandle, store: &Store) -> bool {
    write_prompts_and_trash(app, store, &DB_WRITE_BACKOFF_MS, true)
}

// One quiet attempt at the prompt and trash rows that are still owed, for the background tick and
// the exit: no back-off, no toast on a failure, and the store lock only tried for `budget` so a
// busy store never stalls the caller. False when nothing was owed or the attempt did not land.
pub(crate) fn retry_pending_prompt_data(app: &AppHandle, budget: Duration) -> bool {
    if !persist_pending_prompt_data() || data_dir_write_blocked_quiet() {
        return false;
    }
    let Some(state) = app.try_state::<Db>() else { return false };
    let Some(store) = try_lock_within(&state, budget) else { return false };
    write_prompts_and_trash(app, &store, &[], false)
}

fn write_prompts_and_trash(app: &AppHandle, store: &Store, backoff_ms: &[u64], announce: bool) -> bool {
    if data_dir_write_blocked(app) {
        return false;
    }
    if store.prompts_locked {
        return false;
    }
    let dir = data_dir(app);
    let demo = data_dir_is_demo(app, &dir);
    let prompts = strip_data_dir_prefix(&dir, demo, &store.prompts);
    let trash = strip_data_dir_prefix(&dir, demo, &store.trash);
    let written = persist_all_with(app, &["prompts", "trash"], backoff_ms, announce, |conn| {
        db_write_prompts_and_trash_delta(conn, &prompts, &trash, &mut store.written.borrow_mut())
    });
    let Some(delta) = written else {
        return false;
    };
    store.sync_search_index_delta(&delta);
    crate::asset_scope::allow_store_files(app, store);
    spawn_sync_write_all(app, store); // Prompt-folders-as-Markdown mirrors prompts, same as save_prompts
    true
}

// The choke point for every settings mutation. Returning bool plus the persist-failed event
// lets the frontend listener cover all callers.
pub(crate) fn save_settings(app: &AppHandle, settings: &Settings) -> bool {
    let _writing = settings_write_lock();
    if !data_dir_write_blocked_quiet() {
        crate::prompts::keep_saved_takes(&data_dir(app), settings);
    }
    let outcome = write_settings_outcome(app, settings);
    crate::whisper_keep::sync_from(settings);
    crate::whisper_move::remember(settings);
    SETTINGS_DELAY.settle_immediate(outcome);
    outcome == SettingsWrite::Written
}

// A settings write that accompanies a prompt/trash write. A locked settings row (present but
// unreadable) refuses every settings write by design and has its own notice, so it counts as
// written here: rolling the prompt side back would block adding and deleting prompts for the whole
// session. Only a real write failure returns false and makes the caller undo the pair.
pub(crate) fn save_settings_paired(app: &AppHandle, settings: &Settings) -> bool {
    settings_pair_written(save_settings(app, settings), SETTINGS_LOCKED.load(Ordering::Relaxed))
}

pub(crate) fn settings_pair_written(written: bool, locked: bool) -> bool {
    written || locked
}

// What a settings write did. Refused is a by-design no-op (read-only data folder, demo
// transition, locked settings row) that a retry cannot change; only Failed is worth owing again.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SettingsWrite {
    Written,
    Refused,
    Failed,
}

// The write itself, without the "cancel a collected write" step: the collecting
// path below calls this one so it does not clear its own mark twice.
pub(crate) fn write_settings_outcome(app: &AppHandle, settings: &Settings) -> SettingsWrite {
    write_settings_outcome_with(app, settings, &DB_WRITE_BACKOFF_MS)
}

// The same with an own back-off; `&[]` is one attempt, for the exit and the session end.
pub(crate) fn write_settings_outcome_with(app: &AppHandle, settings: &Settings, backoff_ms: &[u64]) -> SettingsWrite {
    mirror_minimize_to_tray(settings);
    if data_dir_write_blocked(app) {
        return SettingsWrite::Refused;
    }
    // Safety valve: the row on disk is present but unreadable, so the in-memory Settings are
    // defaults. Rewriting would destroy the real row.
    if SETTINGS_LOCKED.load(Ordering::Relaxed) {
        return SettingsWrite::Refused;
    }
    if persist_all_with(app, &["settings"], backoff_ms, true, |conn| db_write_settings(conn, settings)).is_none() {
        return SettingsWrite::Failed;
    }
    crate::asset_scope::allow_app_dirs(app, settings);
    SettingsWrite::Written
}

// Counter writes are collected instead of going to disk one at a time. save_settings
// re-encrypts and rewrites the whole settings block, but rotation pointers, usage counters
// and "last used" stamps change on every copy. They mark the block dirty instead, and the
// shared timer thread writes it once the marking has been quiet for a moment.
//
// Only the disk write waits: callers update store.settings under the store lock before
// marking. If the process is killed outright, up to one second of counter state is lost (a
// rotation pointer, a use count, a "last used" stamp), never a prompt, text or a setting
// the user changed. User edits write through at once, and orderly exit, session end,
// backup, export, import, reset and data-folder move flush what is owed first.
pub(crate) const SETTINGS_QUIET_MS: u64 = 1000;
// How often the timer thread checks the mark: finer than the quiet window so the write
// lands just behind it. A round with nothing owed costs one uncontended mutex.
pub(crate) const SETTINGS_FLUSH_TICK_MS: u64 = 250;
// After a collected write failed, the timer thread waits this long before trying again, so a
// broken disk is not hit (and logged) every tick. Exit and backup flushes ignore it.
pub(crate) const SETTINGS_RETRY_MS: u64 = 30_000;

// Marked = a settings write is owed since that instant. Each mark inside the quiet window
// pushes the write out, so a burst of copies becomes one write.
pub(crate) struct SettingsDelay {
    pub(crate) marked: Mutex<Option<Instant>>,
    pub(crate) quiet: Mutex<Duration>,
    // Earliest instant the timer thread may retry after a failed write.
    pub(crate) retry_at: Mutex<Option<Instant>>,
}

impl SettingsDelay {
    pub(crate) const fn new(quiet_ms: u64) -> Self {
        SettingsDelay {
            marked: Mutex::new(None),
            quiet: Mutex::new(Duration::from_millis(quiet_ms)),
            retry_at: Mutex::new(None),
        }
    }

    pub(crate) fn mark(&self) {
        *self.marked.lock().unwrap_or_else(|e| e.into_inner()) = Some(Instant::now());
    }

    // Is anything owed at all? Cheap enough for the idle tick to ask every round.
    pub(crate) fn owed(&self) -> bool {
        self.marked.lock().unwrap_or_else(|e| e.into_inner()).is_some()
    }

    // Owed and past the retry backoff: the idle tick asks this before taking any lock, so a
    // debt waiting out its backoff costs nothing. `take(false)` still decides.
    pub(crate) fn due(&self) -> bool {
        if !self.owed() {
            return false;
        }
        let retry_at = self.retry_at.lock().unwrap_or_else(|e| e.into_inner());
        !retry_at.is_some_and(|t| Instant::now() < t)
    }

    // The ONE place that decides whether a collected write happens, so the number
    // of `true` answers is exactly the number of disk writes on this path.
    // `force` skips the quiet window and the retry backoff: an exit or a backup cannot wait
    // them out. A `true` answer clears the backoff; the caller reports a failed write
    // through `failed`.
    pub(crate) fn take(&self, force: bool) -> bool {
        let quiet = *self.quiet.lock().unwrap_or_else(|e| e.into_inner());
        let mut marked = self.marked.lock().unwrap_or_else(|e| e.into_inner());
        let mut retry_at = self.retry_at.lock().unwrap_or_else(|e| e.into_inner());
        if !force && retry_at.is_some_and(|t| Instant::now() < t) {
            return false;
        }
        match *marked {
            Some(at) if force || at.elapsed() >= quiet => {
                *marked = None;
                *retry_at = None;
                true
            }
            _ => false,
        }
    }

    // The write that `take` approved did not land: it is owed again, but not before the
    // backoff has passed. A newer mark that arrived during the write is kept as it is.
    pub(crate) fn failed(&self) {
        let mut marked = self.marked.lock().unwrap_or_else(|e| e.into_inner());
        if marked.is_none() {
            *marked = Some(Instant::now());
        }
        *self.retry_at.lock().unwrap_or_else(|e| e.into_inner()) =
            Some(Instant::now() + Duration::from_millis(SETTINGS_RETRY_MS));
    }

    // After a write that `take` approved: only a real failure is owed again. A refusal by
    // design would refuse every retry too (and toast each time), so its debt stays dropped.
    pub(crate) fn settle_collected(&self, outcome: SettingsWrite) {
        if outcome == SettingsWrite::Failed {
            self.failed();
        }
    }

    // After an immediate write of the whole block: written or refused leaves nothing owed; a
    // failed one is owed and retried like a collected write.
    pub(crate) fn settle_immediate(&self, outcome: SettingsWrite) {
        if outcome == SettingsWrite::Failed {
            self.failed();
        } else {
            self.discard();
        }
    }

    // Owed because a write failed, not merely collected and waiting for its quiet moment.
    pub(crate) fn failing(&self) -> bool {
        self.owed() && self.retry_at.lock().unwrap_or_else(|e| e.into_inner()).is_some()
    }

    // An immediate write of the same block has just happened: nothing left owed.
    pub(crate) fn discard(&self) {
        *self.marked.lock().unwrap_or_else(|e| e.into_inner()) = None;
        *self.retry_at.lock().unwrap_or_else(|e| e.into_inner()) = None;
    }
}

pub(crate) static SETTINGS_DELAY: SettingsDelay = SettingsDelay::new(SETTINGS_QUIET_MS);

// Serializes the writes, so a collected write on the timer thread cannot land on a newer
// immediate one. Lock order: store lock first, this one second.
pub(crate) static SETTINGS_WRITE: Mutex<()> = Mutex::new(());

pub(crate) fn settings_write_lock() -> std::sync::MutexGuard<'static, ()> {
    SETTINGS_WRITE.lock().unwrap_or_else(|e| e.into_inner())
}

// A counter or pointer change, already correct in memory: one disk write per quiet second
// instead of one per copy. The caller must update store.settings first.
pub(crate) fn save_settings_soon() {
    SETTINGS_DELAY.mark();
}

// Write a collected change out now. `settings` is the live block, which the
// caller already holds under the store lock.
pub(crate) fn flush_settings(app: &AppHandle, settings: &Settings) {
    let _writing = settings_write_lock();
    if SETTINGS_DELAY.take(true) {
        SETTINGS_DELAY.settle_collected(write_settings_outcome(app, settings));
    }
}

// flush_settings with a single write attempt: the exit and the Windows session end have seconds,
// not a back-off schedule, and a failing disk must not hold the store lock for long.
pub(crate) fn flush_settings_once(app: &AppHandle, settings: &Settings) {
    let _writing = settings_write_lock();
    if SETTINGS_DELAY.take(true) {
        SETTINGS_DELAY.settle_collected(write_settings_outcome_with(app, settings, &[]));
    }
}

// A dragged spot still waiting for the store is owed too: a save of the busy moment itself clears
// the mark without carrying that spot.
fn settings_owed() -> bool {
    SETTINGS_DELAY.owed() || float_pos_waiting()
}

// One quiet attempt at settings whose write failed, before a quit is allowed to go on. True when
// they are still not on disk. A busy store is not waited for beyond `budget`.
pub(crate) fn settings_still_unsaved(app: &AppHandle, budget: Duration) -> bool {
    if !SETTINGS_DELAY.failing() || data_dir_write_blocked_quiet() {
        return false;
    }
    if let Some(state) = app.try_state::<Db>() {
        if let Some(store) = try_lock_within(&state, budget) {
            flush_settings_once(app, &store.settings);
        }
    }
    SETTINGS_DELAY.failing()
}

// The orderly exit's backstop: what is still owed goes out in one attempt.
pub(crate) fn flush_settings_at_exit(app: &AppHandle) {
    if !settings_owed() {
        return;
    }
    if let Some(state) = app.try_state::<Db>() {
        let mut store = state.lock().unwrap_or_else(|e| e.into_inner());
        merge_pending_float_pos(&mut store.settings);
        flush_settings_once(app, &store.settings);
    }
}

// Same, for a caller that does not hold the store lock itself.
pub(crate) fn flush_settings_now(app: &AppHandle) {
    if !settings_owed() {
        return;
    }
    if let Some(state) = app.try_state::<Db>() {
        let mut store = state.lock().unwrap_or_else(|e| e.into_inner());
        merge_pending_float_pos(&mut store.settings);
        flush_settings(app, &store.settings);
    }
}

// The flush for a Windows session end: the system waits only a few seconds for the answer, so
// the store lock is tried for a bounded time instead of waited on. A store still busy after that
// (a backup or import holding it) is left alone; its own save writes the settings when it ends.
// Geometry the window handler had to hold back is merged first so the write carries it.
pub(crate) fn flush_settings_for_session_end(app: &AppHandle) {
    if !settings_owed() {
        return;
    }
    if let Some(state) = app.try_state::<Db>() {
        if let Some(mut store) = try_lock_within(&state, Duration::from_millis(1500)) {
            merge_pending_geom(&mut store.settings);
            merge_pending_float_pos(&mut store.settings);
            flush_settings_once(app, &store.settings);
        }
    }
}

// try_lock polled until the budget runs out; None when the mutex stayed held.
pub(crate) fn try_lock_within<T>(m: &Mutex<T>, budget: Duration) -> Option<std::sync::MutexGuard<'_, T>> {
    let start = Instant::now();
    loop {
        if let Some(g) = try_lock_ignoring_poison(m) {
            return Some(g);
        }
        if start.elapsed() >= budget {
            return None;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
}

// One round of the timer thread's flush job.
pub(crate) fn settings_flush_tick(app: &AppHandle) {
    if !SETTINGS_DELAY.due() {
        return;
    }
    let Some(state) = app.try_state::<Db>() else {
        return;
    };
    let store = state.lock().unwrap_or_else(|e| e.into_inner());
    let _writing = settings_write_lock();
    if SETTINGS_DELAY.take(false) {
        SETTINGS_DELAY.settle_collected(write_settings_outcome(app, &store.settings));
    }
}
