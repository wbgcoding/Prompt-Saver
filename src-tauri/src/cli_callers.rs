use super::*;

// ---------- Output ----------

// print! and eprint! panic when the reader of a pipe has gone (`list | head -1`, a parent that
// stopped reading): the process then dies with a panic message and exit 101, often after a change
// was already committed. A reader that left is not an error of the command, so a failed write is
// dropped and the real exit code stands.
pub(crate) fn write_ignoring_closed_pipe(w: &mut impl std::io::Write, args: std::fmt::Arguments) {
    let _ = w.write_fmt(args);
    let _ = w.flush();
}

pub(super) fn out(args: std::fmt::Arguments) {
    write_ignoring_closed_pipe(&mut std::io::stdout().lock(), args);
}

pub(super) fn err(args: std::fmt::Arguments) {
    write_ignoring_closed_pipe(&mut std::io::stderr().lock(), args);
}

pub(super) fn outln(args: std::fmt::Arguments) {
    out(format_args!("{args}\n"));
}

pub(super) fn errln(args: std::fmt::Arguments) {
    err(format_args!("{args}\n"));
}

// ---------- Standalone caller (nothing is running) ----------

// How much of the store a headless load could actually read. A store that is not fully readable
// must not answer a read with what is left of it: an empty list would read as "the library is
// empty" and a default setting as the user's choice.
pub(super) struct StoreHealth {
    pub(super) settings_ok: bool,
    // Rows that failed to decrypt, or a database that did not open. An unreadable settings row
    // alone is not this: the prompt reads still answer faithfully then, as in the app.
    pub(super) rows_unreadable: bool,
}

pub(crate) fn load_store_headless(dir: &Path) -> Store {
    load_store_headless_checked(dir).0
}

pub(super) fn load_store_headless_checked(dir: &Path) -> (Store, StoreHealth) {
    // A folder another machine holds is only read: opening it for writing would migrate its file.
    let foreign = crate::read_data_dir_lock(&crate::data_dir_lock_path(dir)).is_some_and(|l| l.host != crate::local_host_name());
    if let Some(conn) = crate::open_db_in(dir, foreign) {
        let mut written = WrittenRows::new();
        let (mut prompts, settings_opt, _needs_mig, prompt_fails, settings_unreadable) = db_load(&conn, &mut written);
        let (trash, trash_fails, _) = db_load_trash(&conn, &mut written);
        let decrypt_fails = prompt_fails + trash_fails;
        let mut settings = settings_opt.unwrap_or_default();
        settings.migrate();
        migrate_prompts(&mut prompts);
        let store = Store { prompts, trash, settings, prompts_locked: decrypt_fails > 0 || settings_unreadable, search_index: Default::default(), written: std::cell::RefCell::new(written) };
        (store, StoreHealth { settings_ok: !settings_unreadable, rows_unreadable: decrypt_fails > 0 })
    } else {
        let store = crate::unavailable_store();
        (store, StoreHealth { settings_ok: false, rows_unreadable: true })
    }
}

// The answer for a read the store cannot give faithfully (exit 3, like a refused write), or None
// when the read may go ahead. `prompts_locked` here means rows that failed to decrypt or a database
// that did not open (not the settings row); `settings_ok` is false when the settings row is unreadable.
pub(crate) fn unreadable_store_message(cmd: &Cmd, prompts_locked: bool, settings_ok: bool) -> Option<&'static str> {
    let unreadable = match cmd {
        Cmd::List { .. } | Cmd::Get { .. } | Cmd::Copy { .. } | Cmd::TagList { .. } | Cmd::Search { .. } | Cmd::Export { .. } => {
            prompts_locked
        }
        // The views live in the settings row, so they need it too.
        Cmd::ViewList { .. } => prompts_locked || !settings_ok,
        Cmd::SettingsGet { .. } => !settings_ok,
        _ => false,
    };
    unreadable.then_some("the store could not be read completely (the database did not open or a row failed to decrypt)\n")
}

/// Why a write to a locked store is refused: failed rows or an unreadable database, or only a
// settings row that could not be read.
pub(crate) fn locked_write_message(rows_unreadable: bool) -> &'static str {
    if rows_unreadable {
        "the store has rows that failed to decrypt; writes are refused until that is resolved\n"
    } else {
        "the settings could not be read; writes are refused until that is resolved\n"
    }
}

const LEFTOVER_FILES_MESSAGE: &str = "start the app once so it can take in prompts.json/settings.json; writes are refused until then\n";

pub(crate) fn leftover_files_beside(dir: &Path) -> bool {
    crate::fallback_pending(&dir.join("prompts.json")) || crate::fallback_pending(&dir.join("settings.json"))
}

// Gives back the data-folder claim a standalone run made, so the folder is free for the app or
// another machine the moment the command is done. Only a lock that still carries this
// process's claim id is removed.
struct OwnedLockRelease(PathBuf);

impl Drop for OwnedLockRelease {
    fn drop(&mut self) {
        if !crate::DATA_DIR_LOCK_OWNED.load(Ordering::Relaxed) {
            return;
        }
        let path = crate::store::data_dir_lock_path(&self.0);
        if crate::store::read_data_dir_lock(&path).is_some_and(|l| l.id == crate::store::lock_claim_id()) {
            let _ = std::fs::remove_file(&path);
            // A run that took over a dead claim never lives to the second beat that clears the
            // takeover markers, so they would stay in the data folder for good.
            crate::store::remove_takeover_markers(&path);
        }
    }
}

pub(crate) fn run_standalone(argv: &[String], cwd: &Path, forward_again: impl FnOnce() -> Option<i32>) -> i32 {
    run_standalone_forwarding(data_dir_headless, argv, cwd, forward_again)
}

// run_standalone with the folder supplied by the caller (asked only once the command needs a
// store), so a test can point it at a folder of its own.
#[cfg(test)]
pub(crate) fn run_standalone_with(resolve_dir: impl FnOnce() -> PathBuf, argv: &[String], cwd: &Path) -> i32 {
    run_standalone_forwarding(resolve_dir, argv, cwd, || None)
}

// `forward_again` asks for the running app once more after the wait for the write turn: one started
// meanwhile holds the store in memory and would write over what this command changes.
pub(crate) fn run_standalone_forwarding(
    resolve_dir: impl FnOnce() -> PathBuf,
    argv: &[String],
    cwd: &Path,
    forward_again: impl FnOnce() -> Option<i32>,
) -> i32 {
    let parsed = match parse(argv) {
        Ok(p) => p,
        Err(e) => {
            errln(format_args!("{e}"));
            return 1;
        }
    };
    let cmd = match parsed {
        Parsed::Help(text) => {
            outln(format_args!("{text}"));
            return 0;
        }
        Parsed::Run(cmd) => cmd,
    };
    if matches!(cmd, Cmd::Version) {
        print_version();
        return 0;
    }
    if matches!(cmd, Cmd::Describe) {
        outln(format_args!("{}", describe_json()));
        return 0;
    }
    let dir = resolve_dir();
    // Declared first, so it is given back last: after the write and the folder claim.
    let _turn = if writes_data_folder(&cmd) {
        let Some(turn) = crate::cli::take_write_turn(&dir, crate::cli::WRITE_TURN_WAIT) else {
            errln(format_args!("another command is still changing the data, try again"));
            return 3;
        };
        if let Some(code) = forward_again() {
            return code;
        }
        Some(turn)
    } else {
        None
    };
    if writes_data_folder(&cmd) && crate::db_schema_is_newer(&dir.join("data.db")) {
        errln(format_args!("{}", crate::newer_db_message()));
        return 3;
    }
    // Only a command that writes claims the folder, and before it opens the database. A read claimed
    // it too and left a lock naming a process that was gone a moment later, which held the app's
    // next start read-only on this machine until the stale limit ran out. A claim this run made is
    // given back when it ends.
    let _lock_release = writes_data_folder(&cmd).then(|| {
        acquire_data_dir_lock(&dir);
        OwnedLockRelease(dir.clone())
    });

    // Before the restore arm: a restore replaces the whole database, so a store another machine
    // holds locked must be refused for it like for every other change.
    if writes_data_folder(&cmd) && crate::DATA_DIR_READONLY.load(Ordering::Relaxed) {
        err(format_args!("the data folder is locked by another machine right now\n"));
        return 3;
    }
    let (store, health) = load_store_headless_checked(&dir);

    if let Cmd::BackupRestore { name, keep, scope, confirmed, json } = &cmd {
        if !confirmed {
            errln(format_args!("refused: {}. Pass --yes to actually do it.", dry_run_description(&cmd)));
            return 4;
        }
        let keep = keep.unwrap_or_else(|| default_keep(&store.settings));
        return match restore_backup_standalone(&dir, name, keep, scope, &store) {
            Ok(dropped) => {
                out(format_args!("{}", restore_answer(name, dropped, *json)));
                0
            }
            Err(e) => {
                errln(format_args!("{e}"));
                map_restore_err_code(&e)
            }
        };
    }

    if is_mutating(&cmd) && store.prompts_locked {
        err(format_args!("{}", locked_write_message(health.rows_unreadable)));
        return 3;
    }
    // The rows loaded here are the database's: a prompts.json / settings.json beside it is taken in
    // only by the app at its next start, and would then be reconciled over this change.
    if is_mutating(&cmd) && leftover_files_beside(&dir) {
        err(format_args!("{LEFTOVER_FILES_MESSAGE}"));
        return 3;
    }
    if let Some(msg) = unreadable_store_message(&cmd, health.rows_unreadable, health.settings_ok) {
        err(format_args!("{msg}"));
        return 3;
    }

    let mut store = store;
    // What an autostart change has to put back if the Windows entry cannot follow.
    let prior_autostart = store.settings.autostart;
    let prior_entry = match os_backed_toggle(&cmd) {
        Some(("autostart", Ok(_))) => match crate::autostart_command() {
            Ok(entry) => Some(entry),
            Err(e) => {
                err(format_args!("the Windows entry could not be read: {e}\n"));
                return 3;
            }
        },
        _ => None,
    };
    let outcome = exec(&mut store, &dir, &cmd, cwd);
    if outcome.mutated_prompts || outcome.mutated_trash || outcome.mutated_settings {
        let Some(mut conn) = db_conn_at(&dir) else {
            err(format_args!("could not open the store to save the change\n"));
            return 3;
        };
        // Reuses the map load_store_headless() populated from the table, not an empty one:
        // write_rows deletes a row only if it is missing from the new list and already known to this
        // map, so a process that never saw a row does not erase it. Starting empty would make every
        // deletion a no-op on disk.
        let write_ok = if outcome.mutated_trash {
            db_write_prompts_and_trash(&mut conn, &store.prompts, &store.trash, &mut store.written.borrow_mut()).is_ok()
        } else if outcome.mutated_prompts {
            db_write_prompts(&mut conn, &store.prompts, &mut store.written.borrow_mut()).is_ok()
        } else {
            true
        };
        // Not written after a failed row write: the pair lands together or not at all.
        let settings_ok = if write_ok && outcome.mutated_settings { db_write_settings(&conn, &store.settings).is_ok() } else { true };
        if !write_ok || !settings_ok {
            err(format_args!("the write did not reach the database\n"));
            return 3;
        }
        keep_restore_point(&conn, &outcome, &store.settings);
        // Nothing is running to do it, so the Run entry is brought in line here.
        if let Some(("autostart", Ok(on))) = os_backed_toggle(&cmd) {
            if outcome.code == 0 {
                // Same gate as the app's switch: turning it off leaves another copy's entry alone.
                let skip = prior_entry
                    .as_ref()
                    .map(|entry| crate::skip_registry_removal(on, crate::current_registry_owner(entry.as_deref())))
                    .unwrap_or(false);
                let applied = if skip { Ok(()) } else { crate::apply_autostart(on, store.settings.start_minimized, true) };
                if let Err(e) = applied {
                    // Same as the app's own switch: neither side keeps the change.
                    if let Some(entry) = prior_entry {
                        let _ = crate::autostart_restore(entry);
                    }
                    store.settings.autostart = prior_autostart;
                    let restored = db_write_settings(&conn, &store.settings).is_ok();
                    err(format_args!(
                        "the Windows entry could not be changed{}: {e}\n",
                        if restored { "" } else { " and the setting could not be put back" }
                    ));
                    return 3;
                }
            }
        }
    }
    if !outcome.stdout.is_empty() {
        out(format_args!("{}", outcome.stdout));
    }
    if !outcome.stderr.is_empty() {
        err(format_args!("{}", outcome.stderr));
    }
    outcome.code
}

pub(super) fn print_version() {
    outln(format_args!("{} {}", crate::brand::DISPLAY_NAME, env!("CARGO_PKG_VERSION")));
}

// ---------- Already-running caller ----------

// The restore point of an edit, written once the edit itself is saved. A failure loses one
// snapshot, not the edit, so it is logged and never turned into a failed command.
fn keep_restore_point(conn: &rusqlite::Connection, outcome: &Outcome, settings: &crate::Settings) {
    if outcome.code != 0 {
        return;
    }
    let Some((id, name, text, variants)) = &outcome.version_before else { return };
    if let Err(e) = db_add_version(conn, id, crate::now_secs(), name, text, variants, history_cap(settings)) {
        append_crash_log(&format!("version history insert failed for prompt {id}: {e}"));
    }
}

// Runs a forwarded command on the live store. A restore does not relaunch the app itself: the
// last element says a relaunch is due and the caller does it once its answer is written. A
// relaunch inside the call drops the connection before any answer goes out, which a script
// reads as a failed restore.
pub(crate) async fn run_in_process_deferred(app: &AppHandle, argv: Vec<String>, cwd: PathBuf) -> (i32, String, String, bool) {
    let mut restart = false;
    let (code, stdout, stderr) = run_in_process_inner(app, argv, cwd, &mut restart).await;
    (code, stdout, stderr, restart)
}

// Runs `after` once `answer` has finished: the answer must be on the wire before the relaunch
// tears the connection down.
pub(crate) async fn answer_then_restart(answer: impl std::future::Future<Output = ()>, restart_due: bool, restart: impl FnOnce()) {
    answer.await;
    if restart_due {
        restart();
    }
}

// A confirmed `settings set autostart|alwaysOnTop` with its value read as a switch.
pub(crate) fn os_backed_toggle(cmd: &Cmd) -> Option<(&'static str, Result<bool, ()>)> {
    let Cmd::SettingsSet { key, value, confirmed: true } = cmd else { return None };
    let key = match key.as_str() {
        "autostart" => "autostart",
        "alwaysOnTop" => "alwaysOnTop",
        _ => return None,
    };
    Some((key, value.parse::<bool>().map_err(|_| ())))
}

// The settings a window shows without reading the store again: a changed value has to be pushed to
// the open windows the way the app's own theme and language switches do.
#[derive(Debug, PartialEq, Clone, Copy)]
pub(crate) enum SettingRepaint {
    Theme,
    Language,
}

pub(crate) fn setting_repaint(key: &str) -> Option<SettingRepaint> {
    match key {
        "theme" => Some(SettingRepaint::Theme),
        "language" => Some(SettingRepaint::Language),
        _ => None,
    }
}

pub(super) async fn run_in_process_inner(app: &AppHandle, argv: Vec<String>, cwd: PathBuf, restart: &mut bool) -> (i32, String, String) {
    let parsed = match parse(&argv) {
        Ok(p) => p,
        Err(e) => return (1, String::new(), format!("{e}\n")),
    };
    let cmd = match parsed {
        Parsed::Help(text) => return (0, format!("{text}\n"), String::new()),
        Parsed::Run(cmd) => cmd,
    };
    if writes_data_folder(&cmd) && crate::newer_database() {
        return (3, String::new(), format!("{}\n", crate::newer_db_message()));
    }
    if matches!(cmd, Cmd::Version) {
        return (0, format!("{} {}\n", crate::brand::DISPLAY_NAME, env!("CARGO_PKG_VERSION")), String::new());
    }
    if matches!(cmd, Cmd::Describe) {
        return (0, format!("{}\n", describe_json()), String::new());
    }
    if matches!(cmd, Cmd::Screenshot | Cmd::EditImage { .. }) && crate::require_capture_tools_for(app).is_err() {
        return capture_tools_refusal();
    }
    // The same entry the screenshot button uses; it returns once the capture is under way.
    if matches!(cmd, Cmd::Screenshot) {
        return screenshot_answer(crate::snip::open_snip(app.clone(), app.state(), app.state()).await);
    }
    // The image goes to the main window, which loads it the way the "Edit image" menu entry does.
    if let Cmd::EditImage { path } = &cmd {
        return match check_image_arg(&cwd, path) {
            Ok(file) => {
                set_pending_edit_image(file.to_string_lossy().to_string());
                match tauri::Emitter::emit_to(app, "main", "edit-image-request", ()) {
                    Ok(()) => (0, String::new(), String::new()),
                    Err(e) => (3, String::new(), format!("could not hand the image to the app: {e}\n")),
                }
            }
            Err((code, line)) => (code, String::new(), format!("{line}\n")),
        };
    }

    // Backup restore reuses the real, tested restore end to end (safety snapshot, staged swap)
    // instead of a second implementation that would have to fake what only a running app can do;
    // the relaunch is left to the caller (see run_in_process_deferred).
    if let Cmd::BackupRestore { name, keep, scope, confirmed, json } = &cmd {
        if !confirmed {
            return (4, String::new(), format!("refused: {}. Pass --yes to actually do it.\n", dry_run_description(&cmd)));
        }
        let (worker, name_c, scope_c, keep_c) = (app.clone(), name.clone(), scope.clone(), *keep);
        // Off the async runtime: the store-lock wait, the safety snapshot and the inflate block.
        let outcome = tauri::async_runtime::spawn_blocking(move || {
            let state: tauri::State<Db> = worker.state();
            let keep = keep_c.unwrap_or_else(|| default_keep(&lock(&state).settings));
            crate::restore_backup_core(worker.clone(), state, name_c, keep, scope_c)
        })
        .await
        .unwrap_or_else(|e| Err(e.to_string()));
        return match outcome {
            Ok(dropped) => {
                *restart = true;
                (0, restore_answer(name, dropped, *json), String::new())
            }
            Err(e) => {
                let code = if e == "missing" { 2 } else { 3 };
                (code, String::new(), format!("{e}\n"))
            }
        };
    }

    // Both reach files the running app may be using, and the measurements are probed without the
    // store lock, so they run here rather than inside exec().
    if matches!(cmd, Cmd::SweepRecordings { .. } | Cmd::BackfillMediaMeta { .. }) {
        return housekeeping_in_process(app, &cmd).await;
    }

    // Autostart and always-on-top live partly outside the store (the Run entry, the
    // window flag): they go through the app's own handlers, which change both.
    if let Some((key, parsed)) = os_backed_toggle(&cmd) {
        let Ok(on) = parsed else {
            return (4, String::new(), format!("{key} takes true or false\n"));
        };
        if crate::DATA_DIR_READONLY.load(Ordering::Relaxed) || crate::SETTINGS_LOCKED.load(Ordering::Relaxed) {
            return (3, String::new(), "the store refused the write (locked or unavailable)\n".to_string());
        }
        // Both handlers take the store lock and write files and the registry: off the async runtime.
        let worker = app.clone();
        let done = tauri::async_runtime::spawn_blocking(move || {
            let state: tauri::State<Db> = worker.state();
            if key == "autostart" {
                crate::set_autostart(worker.clone(), state, on).map(|_| ())
            } else {
                crate::set_always_on_top(worker.clone(), state, on)
            }
        })
        .await
        .unwrap_or_else(|e| Err(e.to_string()));
        return match done {
            Ok(()) => {
                let _ = tauri::Emitter::emit_to(app, "main", "store-synced", crate::StoreSyncRefresh::FULL);
                (0, String::new(), String::new())
            }
            Err(e) => (3, String::new(), format!("{e}\n")),
        };
    }

    // The store lock, the command and its save all block (file reads, VACUUM, compression), so the
    // whole run happens on a blocking worker, never on an async one.
    let repaint = match &cmd {
        Cmd::SettingsSet { key, .. } => setting_repaint(key),
        _ => None,
    };
    let worker = app.clone();
    let ran = tauri::async_runtime::spawn_blocking(move || {
        let app = &worker;
        let state: tauri::State<Db> = app.state();
        let dir = data_dir(app);
        // Read before the store is locked: the file may lie on a share that does not answer.
        let incoming = match &cmd {
            Cmd::Import { path, confirmed: true, .. } => Some(super::commands::read_import(&cwd, path)),
            _ => None,
        };
        let backup_root = matches!(cmd, Cmd::BackupCreate { .. }).then(|| crate::backups_dir(app));
        let mut store = lock(&state);
        if let (Cmd::BackupCreate { keep, json }, Some(root)) = (&cmd, backup_root) {
            if crate::DATA_DIR_READONLY.load(Ordering::Relaxed) {
                return (Outcome::err(3, "the store refused the write (locked or unavailable)\n"), None);
            }
            // Same sequence as the app's own backup: pending counter writes land in data.db
            // first, and the lock is released after the point-in-time copy, before compression.
            let keep = keep.unwrap_or_else(|| default_keep(&store.settings));
            let gfs = gfs_from_settings(&store.settings);
            crate::merge_pending_float_pos(&mut store.settings);
            crate::flush_settings(app, &store.settings);
            let rotate = crate::rotation_allowed_for(&store);
            let done = crate::backup_released(store, &dir, &root, keep, gfs, rotate, || {});
            return match done {
                Ok(name) => (Outcome::ok(if *json { format!("{{\"name\":\"{name}\"}}\n") } else { format!("{name}\n") }), None),
                Err(e) => (Outcome::err(3, format!("{e}\n")), None),
            };
        }
        // The same refusal the standalone caller gives, up front: a store that is read-only, locked
        // after a failed decrypt or settings-locked must not even be changed in memory, or the next
        // save that succeeds would write it. (This also refuses a prompt-only command while only the
        // settings are locked; the standalone caller does not look at SETTINGS_LOCKED.)
        if is_mutating(&cmd)
            && (crate::DATA_DIR_READONLY.load(Ordering::Relaxed) || store.prompts_locked || crate::SETTINGS_LOCKED.load(Ordering::Relaxed))
        {
            return (Outcome::err(3, "the store refused the write (locked or unavailable)\n"), None);
        }
        if let Some(msg) = unreadable_store_message(&cmd, store.prompts_locked, !crate::SETTINGS_LOCKED.load(Ordering::Relaxed)) {
            return (Outcome::err(3, msg), None);
        }
        // `copy` reads under the lock but writes the clipboard after releasing it: the clipboard
        // watcher's window thread can wait for the store while this write waits for that thread.
        if let Cmd::Copy { id } = &cmd {
            let source = super::commands::copy_source(&store, id);
            drop(store);
            let outcome = match source {
                Ok(text) => super::commands::copy_to_clipboard(&text),
                Err(refusal) => *refusal,
            };
            return (outcome, None);
        }
        // The same for the folder a listing opens and the file an export writes.
        if let Cmd::BackupList { json } = &cmd {
            let root = crate::backups_dir_for(&dir, &store.settings);
            drop(store);
            return (super::commands::cmd_backup_list_at(&root, *json), None);
        }
        if let Cmd::Export { path, format, ids, confirmed } = &cmd {
            let picked = super::commands::export_selection(&store, ids.as_deref());
            drop(store);
            let outcome = match picked {
                Ok(resolved) => super::commands::cmd_export_file(&resolved, &cwd, path, format, *confirmed),
                Err(refusal) => *refusal,
            };
            return (outcome, None);
        }
        let run = |st: &mut Store| match incoming {
            Some(Ok(prompts)) => super::commands::apply_import(st, &dir, prompts),
            Some(Err(refusal)) => *refusal,
            None => exec(st, &dir, &cmd, &cwd),
        };
        let outcome = exec_persisted_with(&mut store, &cmd, run, |st, o| {
            let persisted = if o.mutated_trash {
                crate::save_prompts_and_trash(app, st)
            } else if o.mutated_prompts {
                crate::save_prompts(app, st)
            } else {
                true
            };
            let settings_persisted = if persisted && o.mutated_settings { crate::save_settings(app, &st.settings) } else { true };
            persisted && settings_persisted
        });
        if outcome.code == 0 && outcome.version_before.is_some() {
            match crate::db_conn(app) {
                Some(conn) => keep_restore_point(&conn, &outcome, &store.settings),
                None => append_crash_log("version history insert skipped for a command line edit: no DB connection"),
            }
        }
        // A switch set from here needs the same live effects the settings window gives it
        // (capture exclusion, the error list, a running auto-advance session).
        let flag_set = match &cmd {
            Cmd::SettingsSet { key, .. } if outcome.code == 0 && outcome.mutated_settings => {
                store.settings.ui_flags.get(key.as_str()).map(|on| (key.clone(), *on))
            }
            _ => None,
        };
        drop(store);
        (outcome, flag_set)
    })
    .await;
    let (outcome, flag_set) = match ran {
        Ok(v) => v,
        Err(e) => (Outcome::err(3, format!("{e}\n")), None),
    };
    if let Some((key, on)) = flag_set {
        crate::apply_flag_effects(app, &key, on);
    }
    if let (Some(what), 0, true) = (repaint, outcome.code, outcome.mutated_settings) {
        let settings = lock(&app.state::<Db>()).settings.clone();
        match what {
            SettingRepaint::Theme => {
                crate::theme::push_theme(app, &settings);
            }
            SettingRepaint::Language => crate::settings_cmds::announce_language(app, crate::resolve_lang(&settings.language)),
        }
    }
    if outcome.code == 0 && (outcome.mutated_prompts || outcome.mutated_trash || outcome.mutated_settings) {
        // The windows, armed hotkeys and tray still hold what they read before this command: tell
        // them, or a stale grid keeps a deleted tile and its next layout write restores the cell.
        crate::store::refresh_after_store_swap(app);
    }
    (outcome.code, outcome.stdout, outcome.stderr)
}

fn triple(o: Outcome) -> (i32, String, String) {
    (o.code, o.stdout, o.stderr)
}

// `sweep-recordings` and `backfill-media-meta` on the live store. The sweep spares what the app
// is recording or editing right now; the backfill probes the files with the lock released, as the
// window's own backfill does, and writes each result only to the entry state it measured.
async fn housekeeping_in_process(app: &AppHandle, cmd: &Cmd) -> (i32, String, String) {
    if !confirmed_of(cmd) {
        return (4, String::new(), format!("refused: {}. Pass --yes to actually do it.\n", dry_run_description(cmd)));
    }
    let refused = crate::DATA_DIR_READONLY.load(Ordering::Relaxed)
        || crate::SETTINGS_LOCKED.load(Ordering::Relaxed)
        || lock(&app.state::<Db>()).prompts_locked;
    if refused {
        return (3, String::new(), "the store refused the write (locked or unavailable)\n".to_string());
    }
    let worker = app.clone();
    match cmd {
        Cmd::SweepRecordings { json, .. } => {
            let json = *json;
            let done = tauri::async_runtime::spawn_blocking(move || crate::prompts::sweep_recordings_now_result(&worker)).await;
            match done {
                Ok((count, bytes)) => triple(sweep_outcome(count, bytes, json)),
                Err(e) => (3, String::new(), format!("{e}\n")),
            }
        }
        Cmd::BackfillMediaMeta { json, .. } => {
            let json = *json;
            let done = tauri::async_runtime::spawn_blocking(move || {
                let state: tauri::State<Db> = worker.state();
                let jobs = crate::video_editor::media_backfill_jobs(&lock(&state));
                let ffmpeg = crate::ffmpeg::find_ffmpeg();
                let mut updated = 0usize;
                for (id, path) in jobs {
                    let meta = crate::video_editor::probe_media_meta(ffmpeg.as_deref(), Path::new(&path));
                    if crate::video_editor::apply_media_backfill(&mut lock(&state), &id, &path, meta).is_some() {
                        updated += 1;
                    }
                }
                let saved = updated == 0 || crate::save_prompts(&worker, &lock(&state));
                (updated, saved)
            })
            .await;
            match done {
                Ok((_, false)) => (3, String::new(), "the store refused the write (locked or unavailable)\n".to_string()),
                Ok((updated, true)) => {
                    if updated > 0 {
                        crate::store::refresh_after_store_swap(app);
                    }
                    triple(backfill_outcome(updated, json))
                }
                Err(e) => (3, String::new(), format!("{e}\n")),
            }
        }
        _ => (1, String::new(), "not a housekeeping command\n".to_string()),
    }
}

// Runs a command on the live store and keeps its change only when `persist` accepts it. A
// refused write puts prompts, trash and settings back as they were, so the caller's
// "refused" answer is true of the running app too.
#[cfg(test)]
pub(crate) fn exec_persisted(store: &mut Store, dir: &Path, cmd: &Cmd, cwd: &Path, persist: impl FnOnce(&Store, &Outcome) -> bool) -> Outcome {
    exec_persisted_with(store, cmd, |st| exec(st, dir, cmd, cwd), persist)
}

// exec_persisted for a command whose input was already read: `run` changes the store.
fn exec_persisted_with(store: &mut Store, cmd: &Cmd, run: impl FnOnce(&mut Store) -> Outcome, persist: impl FnOnce(&Store, &Outcome) -> bool) -> Outcome {
    // Only a command that can change something needs the copy; a read over a
    // large library stays free of it.
    let before = is_mutating(cmd).then(|| (store.prompts.clone(), store.trash.clone(), store.settings.clone()));
    let outcome = run(store);
    if !(outcome.mutated_prompts || outcome.mutated_trash || outcome.mutated_settings) {
        return outcome;
    }
    if persist(store, &outcome) {
        return outcome;
    }
    if let Some(before) = before {
        (store.prompts, store.trash, store.settings) = before;
    }
    // If the prompts write went through and only the settings write failed, memory is back but
    // the disk keeps the prompt change until the next save, which rewrites everything. The row
    // bookkeeping may have moved with the failed write, so start it over to avoid skipping rows
    // as already written.
    store.forget_written_rows();
    Outcome::err(3, "the store refused the write (locked or unavailable)\n")
}

// The main window asks for the image an `edit-image` call left for it, at boot (cold start) and on
// the "edit-image-request" event. Handing it over brings the window up, so a launch that stays in
// the tray shows itself only once there is something to show.
#[tauri::command]
pub(crate) fn take_pending_edit_image(app: AppHandle) -> Option<String> {
    let path = take_pending_edit_image_path()?;
    crate::require_capture_tools_for(&app).ok()?;
    crate::snip::reveal_main_for_result(&app);
    Some(path)
}
