use super::*;

// With no prompt left, nothing may still be placed: a leftover view member or layout
// cell would keep a grid cell taken for a prompt that does not exist, so the first
// new prompt would land behind a hole. The views themselves (names, sizes) stay.
// What is kept per prompt id goes too: nothing would ever drop it once the prompt is gone.
pub(crate) fn clear_prompt_placements(settings: &mut Settings) {
    for view in settings.views.iter_mut() {
        view.members.clear();
        view.layouts.clear();
    }
    settings.floating.clear();
    settings.float_scale.clear();
    settings.float_size.clear();
    settings.video_prefs.clear();
    settings.rotate_pos.clear();
    settings.rotate_bag.clear();
    settings.usage.clear();
    settings.last_used.clear();
}

// Removes the old copies of the library from the data folder: every side file of the store, and
// a leftover prompts.json or settings.json of the app's, which the next start would read back.
// The settings one only goes once the current settings are saved. False when something stays.
pub(crate) fn remove_store_copies(dir: &Path, settings_saved: bool) -> bool {
    let Ok(rd) = std::fs::read_dir(dir) else { return false };
    let mut ok = true;
    for e in rd.flatten() {
        if !e.file_type().is_ok_and(|t| t.is_file()) {
            continue;
        }
        let name = e.file_name().to_string_lossy().to_string();
        let fallback = match name.to_ascii_lowercase().as_str() {
            "prompts.json" => true,
            "settings.json" => settings_saved,
            _ => false,
        };
        let remove = if fallback {
            // Another program's file of that name stays.
            match crate::fallback_file(&e.path()) {
                crate::FallbackFile::Own => true,
                crate::FallbackFile::Unread => {
                    ok = false;
                    false
                }
                _ => false,
            }
        } else {
            crate::snip::is_store_side_file(&name)
        };
        if remove {
            if let Err(err) = std::fs::remove_file(e.path()) {
                ok = false;
                append_crash_log(&format!("delete_all_data: could not remove {name}: {err}"));
            }
        }
    }
    ok
}

// Empties the library and the trash in memory. With prompt sync on, the files in the folder are
// now leftovers of deletes: every prompt owes its delete marker first, so neither the next poll
// nor the next start takes them in as new prompts. A trashed prompt keeps the entry it has.
pub(crate) fn wipe_store_prompts(store: &mut Store) {
    for p in &store.prompts {
        crate::md_sync::sync_owe_marker(&mut store.settings, p);
    }
    for p in &store.trash {
        if !store.settings.sync_trash_marks.contains_key(&p.id) {
            crate::md_sync::sync_owe_marker(&mut store.settings, p);
        }
    }
    store.prompts.clear();
    store.trash.clear(); // a data wipe must not leave trashed prompts behind
    store.prompts_locked = false; // explicit wipe overrides the decrypt-failure lock
    store.normalize_folders(); // No prompts left, so no folder survives
    clear_prompt_placements(&mut store.settings);
}

// Every table a data wipe empties with a raw DELETE. The prompts and trash
// tables are in the list although the two saves just emptied them: a save only
// removes rows this process had loaded, so a row it could not decrypt (the very
// reason a store can be locked) would otherwise survive the wipe.
pub(crate) const DATA_WIPE_TABLES: [&str; 8] =
    ["prompts", "trash", "prompt_versions", "copy_log", "usage_daily", "clip_inbox", "edit_state", "editor_drafts"];

// A repack that meets another connection mid-write answers SQLITE_BUSY; it is tried again this
// far apart, and the whole wait is capped by a budget (a connection's own lock wait is 3 s per
// statement, so counting tries would let a held lock stall the wipe for minutes).
const SCRUB_PAUSE_MS: u64 = 120;
const SCRUB_BUDGET_MS: u64 = 10_000;
// The longest a single try may wait on the lock.
const SCRUB_TRY_WAIT_MS: u64 = 1_000;

// This marker in the data folder stands for a repack that is owed; the next start finishes one
// that a quit, a crash or a busy file cut short.
pub(crate) const SCRUB_PENDING_FILE: &str = "scrub.pending";

// After a wipe the deleted rows still sit in SQLite's free pages and in the write-ahead log.
// Repacks the file, then folds the log back and truncates it, so the old bytes are overwritten.
// A busy file is retried for a few seconds; each step is only repeated until it has worked once.
pub(crate) fn scrub_freed_pages(conn: &Connection) -> bool {
    scrub_freed_pages_within(conn, std::time::Duration::from_millis(SCRUB_BUDGET_MS))
}

// The same with an explicit total budget. Returns false when the budget ran out first.
pub(crate) fn scrub_freed_pages_within(conn: &Connection, budget: std::time::Duration) -> bool {
    let deadline = std::time::Instant::now() + budget;
    let mut packed = false;
    let mut folded = false;
    let mut first = true;
    loop {
        let left = deadline.saturating_duration_since(std::time::Instant::now());
        if !first && left.is_zero() {
            break;
        }
        // One try never waits on the lock longer than what is left of the budget.
        let wait = left.min(std::time::Duration::from_millis(SCRUB_TRY_WAIT_MS));
        let _ = conn.busy_timeout(wait);
        packed = packed || conn.execute("VACUUM", []).is_ok();
        // The first column is 1 when a reader kept the log from being truncated.
        folded = folded || conn.query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |r| r.get::<_, i64>(0)).is_ok_and(|busy| busy == 0);
        if packed && folded {
            let _ = conn.busy_timeout(std::time::Duration::from_millis(3000));
            return true;
        }
        first = false;
        let pause = std::time::Duration::from_millis(SCRUB_PAUSE_MS).min(deadline.saturating_duration_since(std::time::Instant::now()));
        std::thread::sleep(pause);
    }
    let _ = conn.busy_timeout(std::time::Duration::from_millis(3000));
    false
}

pub(crate) fn scrub_pending_marker(dir: &Path) -> PathBuf {
    dir.join(SCRUB_PENDING_FILE)
}

// Notes a repack as owed. Written before the repack starts, each time with its own token.
pub(crate) fn mark_scrub_pending(dir: &Path) {
    let _ = std::fs::write(scrub_pending_marker(dir), gen_id());
}

// Repacks and, once that worked, clears the marker. A debt noted while this ran may name rows
// the repack did not see, so its marker stays for its own repack.
pub(crate) fn scrub_and_settle(dir: &Path, conn: &Connection) -> bool {
    let marker = scrub_pending_marker(dir);
    let owed = std::fs::read(&marker).ok();
    if !scrub_freed_pages(conn) {
        return false;
    }
    if owed.is_some() && std::fs::read(&marker).ok() == owed {
        let _ = std::fs::remove_file(&marker);
    }
    true
}

// Finishes a repack an earlier run owes. False when nothing was pending or it still does not
// work (the marker stays then).
pub(crate) fn finish_pending_scrub_in(dir: &Path, conn: &Connection) -> bool {
    scrub_pending_marker(dir).exists() && scrub_and_settle(dir, conn)
}

pub(crate) fn finish_pending_scrub(app: &AppHandle) {
    let dir = data_dir(app);
    if !scrub_pending_marker(&dir).exists() {
        return;
    }
    let _held = ConnectionHold::new();
    if let Some(conn) = db_conn_write(app) {
        if finish_pending_scrub_in(&dir, &conn) {
            append_crash_log("start-up: finished the database repack an earlier run had left open");
        }
    }
}

// True while any wiped table still holds a row; a table that cannot be counted counts as
// holding one, so a failed read never reports a wipe as done.
pub(crate) fn data_wipe_rows_left(c: &Connection) -> bool {
    DATA_WIPE_TABLES.iter().any(|table| {
        c.query_row(&format!("SELECT EXISTS(SELECT 1 FROM {table})"), [], |r| r.get::<_, i64>(0)).ok() != Some(0)
    })
}

// Empties every table in DATA_WIPE_TABLES; returns the ones that failed with their error.
pub(crate) fn wipe_data_tables(c: &Connection) -> Vec<(&'static str, rusqlite::Error)> {
    let mut failed = Vec::new();
    for table in DATA_WIPE_TABLES {
        if let Err(e) = c.execute(&format!("DELETE FROM {table}"), []) {
            failed.push((table, e));
        }
    }
    failed
}

// Wipes the data: prompts, versions, trash, copy history and clip inbox, with their files. Every
// setting stays, the autostart entry too.
// Async: window closes + a full prompts/settings rewrite stay off the UI thread.
#[tauri::command]
pub(crate) async fn delete_all_data(app: AppHandle, state: State<'_, Db>) -> Result<(), String> {
    // A read-only instance (the folder is held by another machine) must not reach
    // the raw table wipe below: the saves are refused there, the DELETEs are not.
    if data_dir_write_blocked(&app) {
        return Err("readonly".into());
    }
    let labels: Vec<String> = app
        .webview_windows()
        .keys()
        .filter(|l| l.starts_with("float-") || l.starts_with("folder-"))
        .cloned()
        .collect();
    for label in labels {
        if let Some(win) = app.get_webview_window(&label) {
            let _ = win.close();
        }
    }
    let mut incomplete = false;
    let settings_saved;
    // Owed before the first row goes: a quit anywhere in here must not leave the old text behind.
    mark_scrub_pending(&data_dir(&app));
    {
        let mut store = lock(&state);
        wipe_store_prompts(&mut store);
        // Settings first: the owed delete markers are on disk before the rows go, and no view or
        // folder there keeps naming a deleted id.
        settings_saved = save_settings_paired(&app, &store.settings);
        if !settings_saved {
            incomplete = true;
        }
        if !save_prompts(&app, &store) {
            incomplete = true;
        }
        if !save_trash(&app, &store) {
            incomplete = true;
        }
        // Data-only wipe: keep every setting, drop the derived data tables. Each failure is logged
        // and reported, so a locked file or mid-wipe I/O error cannot leave private rows on disk
        // while the user is told everything is gone.
        match db_conn(&app) {
            Some(c) => {
                for (table, e) in wipe_data_tables(&c) {
                    incomplete = true;
                    append_crash_log(&format!("delete_all_data: could not clear {table}: {e}"));
                }
            }
            None => {
                incomplete = true;
                append_crash_log("delete_all_data: no DB connection, auxiliary tables not cleared");
            }
        }
        // The wipe above went straight to the tables: nothing is on disk for the
        // next write to skip.
        store.forget_written_rows();
    }
    // With the lock dropped: every picture and attachment the deleted prompts named is an orphan
    // now (the sweep re-checks the live store and keeps pending captures), and the freed
    // database pages and the log must not keep the old rows.
    if !remove_store_copies(&data_dir(&app), settings_saved) {
        incomplete = true;
    }
    let sweep_app = app.clone();
    let swept = tauri::async_runtime::spawn_blocking(move || {
        sweep_all_files(&sweep_app);
        match db_conn(&sweep_app) {
            Some(c) => (scrub_and_settle(&data_dir(&sweep_app), &c), data_wipe_rows_left(&c)),
            None => (false, true),
        }
    })
    .await;
    match swept {
        Ok((scrubbed, rows_left)) => {
            if !scrubbed {
                append_crash_log("delete_all_data: could not repack the database, it is finished on the next start");
            }
            // A busy repack leaves the rows deleted; only rows still in a table make the wipe incomplete.
            if rows_left {
                incomplete = true;
            }
        }
        Err(e) => {
            incomplete = true;
            append_crash_log(&format!("delete_all_data: the clean-up did not finish: {e}"));
        }
    }
    rearm_hotkeys(&app); // No prompts left to keep accelerators bound
    rebuild_tray(&app); // Nothing left to offer in the tray either
    if incomplete {
        return Err("delete-incomplete".into());
    }
    Ok(())
}

// The answer is kept per SOURCE FOLDER (never a single global flag), so a
// genuinely different old location is offered again even after an earlier one
// was settled. Stored in the same free-form map the expert menu's own text
// settings use, under a key namespace of its own.
pub(crate) const TAKEOVER_DECISION_PREFIX: &str = "takeoverDecision:";

pub(crate) fn takeover_decision_key(src: &std::path::Path) -> String {
    format!("{TAKEOVER_DECISION_PREFIX}{}", src.display())
}

// Whether this exact old location was already settled, whichever way. Pulled
// out of takeover_offer() (which needs an AppHandle) so the three answer paths
// (adopt, keep separate, never answered) are testable without one.
pub(crate) fn takeover_already_decided(ui_texts: &HashMap<String, String>, src: &std::path::Path) -> bool {
    ui_texts.contains_key(&takeover_decision_key(src))
}

// Records the answer only if asked to remember it. Skipping the record on
// `remember == false` is deliberate: closing the dialog without ticking that
// box must leave nothing behind, so the same folder is offered again next
// launch rather than being silently treated as settled.
pub(crate) fn takeover_record_decision(ui_texts: &mut HashMap<String, String>, src: &std::path::Path, adopt: bool, remember: bool) {
    if remember {
        ui_texts.insert(takeover_decision_key(src), if adopt { "adopt" } else { "skip" }.to_string());
    }
}

// The three things the offer dialog needs to say before anything is copied:
// where the old data is, how big it is, and roughly how much is in it.
#[derive(Serialize)]
pub(crate) struct TakeoverOffer {
    pub(crate) path: String,
    pub(crate) size: u64,
    // None when the database could not be opened (e.g. the other copy of the
    // app still has it open): the dialog falls back to naming it unknown
    // rather than blocking the offer on a count that is not essential to it.
    pub(crate) prompts: Option<usize>,
}

// Size and prompt count of a store folder, read without staging or copying it
//: unlike a backup, a live store is a plain uncompressed data.db, so a
// direct read-only COUNT(*) is enough and never touches restore's read rail.
pub(crate) fn takeover_offer_info(src: &std::path::Path) -> TakeoverOffer {
    let size = STORE_FILES.iter().filter_map(|f| fs::metadata(src.join(f)).ok()).map(|m| m.len()).sum();
    // Read-only: a plain open would create an empty data.db in a folder that only holds legacy files.
    let prompts = Connection::open_with_flags(src.join("data.db"), rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)
        .ok()
        .and_then(|c| c.query_row("SELECT COUNT(*) FROM prompts", [], |r| r.get::<_, i64>(0)).ok())
        .map(|n| n as usize);
    TakeoverOffer { path: src.display().to_string(), size, prompts }
}

// Whether the store has nothing an adoption offer would overwrite: no prompts at
// all, or only the ones seed_example_prompts put there itself. Kept separate from
// takeover_offer() (which needs an AppHandle) so the condition itself is testable.
pub(crate) fn store_has_no_real_prompts(prompts: &[Prompt], example_prompt_ids: &[String]) -> bool {
    prompts.iter().all(|p| example_prompt_ids.contains(&p.id))
}

// The store an adoption may replace. A store whose rows could not be read (database unavailable,
// decrypt failures) has an empty list too, but its rows are on disk and every save is refused
// while it is locked: it is never empty. A prompt in the trash is the user's own and counts as
// a real one: adopting replaces the database and would drop it.
pub(crate) fn takeover_store_empty(store: &Store) -> bool {
    let examples = &store.settings.example_prompt_ids;
    !store.prompts_locked && store_has_no_real_prompts(&store.prompts, examples) && store_has_no_real_prompts(&store.trash, examples)
}

// Portable run, own store still empty (or seeded-examples-only), an installed store
// present elsewhere → the UI offers to adopt it, naming its size and prompt count
// so the question is answerable without opening the app twice. Nothing here
// copies or moves anything: see takeover_apply for that, after an answer.
#[tauri::command(async)]
pub(crate) fn takeover_offer(app: AppHandle, state: State<Db>) -> Option<TakeoverOffer> {
    // Adopting copies a database over the folder another machine has open: not offered at all.
    // Quiet, since an offer is not a refused action.
    if !is_portable() || data_dir_write_blocked_quiet() || demo_active(&default_data_dir(&app)) {
        return None;
    }
    {
        let store = lock(&state);
        if !takeover_store_empty(&store) {
            return None;
        }
    }
    let dir = data_dir(&app);
    let src = appdata_store_dir(&app, &dir)?;
    if takeover_already_decided(&lock(&state).settings.ui_texts, &src) {
        return None;
    }
    Some(takeover_offer_info(&src))
}

// The old folder after an adoption that could not bring everything along: the adopted rows still
// name the files in it, or only the backups stayed behind.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct TakeoverKept {
    path: String,
    backups_only: bool,
}

// The part of a takeover from the store copy to the reload. Whatever arrived is the store on disk
// now, while the one in memory (and its row bookkeeping) still describes the empty one it
// replaced, so the next save would delete every adopted row as gone. The source in %APPDATA% is
// untouched either way; `reload` runs for what landed, also when the copy failed halfway, and only
// a copy that brought nothing takes the attachments back. Answers with the copy's result and
// whether `reload` ran.
pub(crate) fn copy_then_swap(src: &Path, dst: &Path, media: &[PathBuf], reload: impl FnOnce()) -> (Result<(), String>, bool) {
    let mut landed = false;
    // The installed app may be running in the tray and writing to this store.
    wait_for_closes(CLOSE_WAIT); // the copy replaces data.db, which a connection still closing holds
    let copied = copy_live_store_files(src, dst, &mut landed);
    let swapped = copied.is_ok() || landed;
    if !swapped {
        remove_placed_media(media);
    } else {
        // The freshly copied database supersedes whatever the empty one wrote, so its write-ahead
        // files must not survive into the new one.
        let _ = fs::remove_file(dst.join("data.db-wal"));
        let _ = fs::remove_file(dst.join("data.db-shm"));
        reload();
    }
    (copied, swapped)
}

// Answer to that question. `adopt` copies the installed store beside the exe (the
// original stays untouched) and reloads it; either way, `remember` decides whether
// this exact old location is settled for future launches or asked about again --
// closing the dialog without ticking "do not ask again" must leave nothing decided.
// Answers with the old folder when it is still needed.
#[tauri::command(async)]
pub(crate) fn takeover_apply(app: AppHandle, state: State<'_, Db>, adopt: bool, remember: bool) -> Result<Option<TakeoverKept>, String> {
    if data_dir_write_blocked(&app) {
        return Err("readonly".to_string());
    }
    if adopt {
        refuse_during_demo(&default_data_dir(&app))?;
    }
    // Shares the claim of a data folder move: the two never run at once, and no recording starts
    // into the folder while files are copied in.
    let _busy = match adopt {
        true if crate::snip::DATA_MOVE_BUSY.compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst).is_err() => {
            return Err("data-move-busy".to_string());
        }
        true => Some(crate::snip::DataMoveGuard),
        false => None,
    };
    // A recording on its way to another drive would be copied half way, or twice.
    if adopt && take_moves_running() > 0 {
        return Err("data-move-jobs".to_string());
    }
    let dir = data_dir(&app);
    let src = appdata_store_dir(&app, &dir);
    let mut kept = None;
    if adopt {
        let src = src.clone().ok_or("no-source")?;
        if !takeover_store_empty(&lock(&state)) {
            return Err("this library already has prompts".to_string());
        }
        // Attachments and recordings first: a copy that fails there leaves this library as it was.
        // A large library takes minutes, so the store stays unlocked for the window, tray and
        // hotkey handlers, and saves are refused as during a data folder move.
        let gate = DataMoveWriteGate;
        DATA_MOVE_IN_PROGRESS.store(true, Ordering::SeqCst);
        // The adopted settings replace these without a settings write, so takes saved here are
        // marked now, before the other library's files arrive.
        crate::prompts::keep_saved_takes(&dir, &lock(&state).settings);
        let media = copy_media_subdirs(&src, &dir)?;
        // One lock from the second empty-library check to the swap: a prompt added in between would
        // be replaced by the adopted database and lost.
        let mut store = lock(&state);
        drop(gate);
        if !takeover_store_empty(&store) {
            remove_placed_media(&media);
            return Err("this library already has prompts".to_string());
        }
        let (copied, swapped) = copy_then_swap(&src, &dir, &media, || {
            // Loaded under the guard, so without the sweeps that lock the store again.
            let fresh = load_store_without_sweeps(&app);
            end_session_if_vault_changed(&store.settings, &fresh.settings);
            *store = fresh;
            forget_backup_owner(&dir);
            // The rows still name the installed app's folders, which its uninstall empties.
            if let Err(e) = late_media_then_paths(&src, &dir, || rebase_live_store_media(&app, &mut store, &src, &dir)) {
                append_crash_log(&format!("takeover: attachment paths not updated ({e})"));
                kept = Some(TakeoverKept { path: src.to_string_lossy().to_string(), backups_only: false });
            }
            mirror_minimize_to_tray(&store.settings);
        });
        drop(store);
        crate::search_index::warm_up_in_background(&app);
        // Also after a partial copy: the adopted prompts are live then, with their hotkeys, tray
        // entries, floating buttons and saved editor work.
        if swapped {
            // Saved editor work follows the rows: it stays while they name the old folder.
            if let Some(c) = db_conn(&app).filter(|_| kept.is_none()) {
                if let Err(e) = rebase_edit_state(&c, &src, &dir) {
                    append_crash_log(&format!("takeover: saved editor state not updated ({e})"));
                }
            }
            crate::apply_capture_tools_state(&app);
            crate::store::refresh_after_store_swap(&app);
        }
        if let Err(e) = copied {
            if kept.is_none() {
                return Err(e);
            }
            append_crash_log(&format!("takeover: not everything was copied ({e})"));
        }
        // An adopted store must bring its backup history along too (as set_data_dir does), or the
        // Backup panel shows 0 snapshots.
        let src_backups = src.join("backups");
        if src_backups.is_dir() {
            if let Err(e) = copy_dir_all(&src_backups, &dir.join("backups")) {
                append_crash_log(&format!("takeover: could not copy backups/ ({e})"));
                if kept.is_none() {
                    kept = Some(TakeoverKept { path: src.to_string_lossy().to_string(), backups_only: true });
                }
            }
            claim_copied_snapshots(&dir.join("backups"));
        }
    }
    if remember && kept.is_none() {
        if let Some(src) = src {
            let mut store = lock(&state);
            takeover_record_decision(&mut store.settings.ui_texts, &src, adopt, remember);
            save_settings(&app, &store.settings);
        }
    }
    Ok(kept)
}
