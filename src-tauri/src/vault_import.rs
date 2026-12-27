use super::*;

// Pure scope-branching core of import_all: split out so it is unit-testable
// without an AppHandle/State (the async command below owns the save/rollback/
// AppHandle-dependent side of the contract). Returns (prompt count, dropped
// hotkeys, whether the backup's own backup-password was dropped in favour of
// this machine's).
pub(crate) fn apply_import(store: &mut Store, backup: Backup, want_data: bool, want_settings: bool, roots: &[PathBuf]) -> (usize, usize, bool) {
    // What this machine trusted before the file was applied: the restored attachment paths are
    // judged against it, since a backup (also one sealed with the public fixed key) can name any path.
    let pre_import = crate::asset_scope::trusted_stored_keys(store);
    if want_data {
        store.prompts = backup.prompts;
        // A backup written by hand could miss ids; keep every prompt addressable.
        for p in store.prompts.iter_mut() {
            if p.id.is_empty() {
                p.id = gen_id();
            }
            clear_network_paths(p);
        }
        migrate_prompts(&mut store.prompts);
        // A prompt the import brings back must not also sit in the trash: restoring that entry or
        // deleting the prompt again would put a second one with the same id into a list, and every
        // save after that is refused.
        let live: std::collections::HashSet<&str> = store.prompts.iter().map(|p| p.id.as_str()).collect();
        store.trash.retain(|t| !live.contains(t.id.as_str()));
        store.prompts_locked = false; // a full import supersedes any decrypt lock
        // Deliberately NOT forget_written_rows() here: write_rows matches an
        // imported row against the disk by (id, content hash), never by trusting
        // `written` alone, so a reused id with different content is still
        // rewritten correctly. But write_rows ALSO only deletes a row that has
        // disappeared from the new set when THIS process already knew about it
        // (present in `written`): clearing the map here would silently make
        // every pre-import prompt un-deletable, since a wholesale replacement
        // with a smaller set would leave every old row orphaned on disk, back
        // after the next restart. The prompts this process already loaded are
        // exactly the ones `written` must keep so their removal still lands.
    }
    // The imported backupPw is DPAPI-sealed on a DIFFERENT machine: it
    // decrypts to "" here, and a following export_all would then silently write
    // UNPROTECTED with the fixed key, with nothing telling the user their
    // password stopped applying. Keep THIS machine's own password across the
    // import instead (reset_settings already does the identical rescue for the
    // identical reason). Only meaningful once settings are actually touched.
    let backup_pw_dropped = want_settings && backup.settings.ui_texts.contains_key(BACKUP_PW_KEY);
    // Vault keys follow the prompt set: confidential prompts are sealed with a
    // key derived from the salt that was in the settings they were saved with.
    let mut backup_vault = Settings::default();
    carry_vault_keys(&backup.settings, &mut backup_vault);
    let mut local_vault = Settings::default();
    carry_vault_keys(&store.settings, &mut local_vault);
    if want_settings {
        // A full backup can come from another machine, or be a hostile file the
        // user was talked into restoring: network exposure, credentials, folder
        // authority and OS registrations (see IMPORT_DENIED_FLAGS) stay as this
        // machine has them.
        let local = std::mem::replace(&mut store.settings, backup.settings);
        // migrate() fills defaults and guarantees at least one view: without it a
        // hand-edited backup with "views": [] makes active_view_mut index [0] panic
        // on the next mutation (and poisons the Db mutex).
        store.settings.migrate();
        keep_machine_settings(&local, &mut store.settings);
        // What this library owes its folder does not come from a file.
        store.settings.sync_restore_owed = local.sync_restore_owed;
        // The agreements with the folder and the deletes owed to it travel with the prompts.
        if !want_data {
            store.settings.sync_agreed.clone_from(&local.sync_agreed);
            store.settings.sync_off_deletes.clone_from(&local.sync_off_deletes);
            store.settings.sync_trash_marks.clone_from(&local.sync_trash_marks);
            store.settings.sync_unmarks.clone_from(&local.sync_unmarks);
            store.settings.sync_secret_files.clone_from(&local.sync_secret_files);
            store.settings.sync_folder.clone_from(&local.sync_folder);
        }
        // The backup's own vault keys belong to its own prompts: they travel
        // with them, unless it is the same vault as this machine's (an older state of its
        // password: the current rows keep working), and a backup without any keeps the local
        // ones. With the current prompts staying, the local ones stay whatever the file says.
        if want_data {
            vault_rows_for_restore(&local_vault, &backup_vault, &mut store.settings);
        } else {
            clear_vault_keys(&mut store.settings);
            carry_vault_keys(&local, &mut store.settings);
        }
        load_pick_history(&store.settings); // restore brings its own history mirror
    }
    if want_data && !want_settings {
        vault_rows_for_restore(&local_vault, &backup_vault, &mut store.settings);
        // What was agreed belongs to the prompts that were replaced.
        store.settings.sync_agreed.clear();
    }
    // A file from an earlier build can bring an agreed version of a confidential prompt.
    sync_forget_confidential(store);
    // A colliding or unusable accelerator must not fail the restore: drop
    // it and let the summary say so. Runs regardless of scope: an imported
    // app-level hotkey can collide with untouched prompts, and imported prompts
    // can collide with an untouched app-level hotkey.
    let app_hotkey = store.settings.hotkey.clone();
    let reserved = reserved_hotkeys(&store.settings);
    let reserved: Vec<&str> = reserved.iter().map(String::as_str).collect();
    let dropped = drop_colliding_hotkeys(&app_hotkey, &reserved, &mut store.prompts);
    // Folders index into prompts, so only re-normalize when prompts actually
    // changed: a settings-only import must not touch the current grid.
    if want_data {
        store.normalize_folders();
        let ids: Vec<String> = store.prompts.iter().map(|p| p.id.clone()).collect();
        crate::asset_scope::distrust_foreign_paths(store, &ids, &pre_import, roots);
    }
    (store.prompts.len(), dropped, backup_pw_dropped)
}

// Applies an import to the in-memory store and persists it through `persist`,
// which gets the store and whether the prompt rows and the settings row have
// to be written. A failed write puts the ENTIRE previous state back (prompts,
// settings and both lock flags), so memory never holds an import the disk does
// not, and the caller reports a failure only for an import that is not active.
pub(crate) fn run_import(
    store: &mut Store,
    backup: Backup,
    want_data: bool,
    want_settings: bool,
    roots: &[PathBuf],
    persist: impl FnOnce(&Store, bool, bool) -> bool,
) -> Result<(usize, usize, bool, bool), String> {
    let original_prompts = store.prompts.clone();
    let original_settings = store.settings.clone();
    let original_prompts_locked = store.prompts_locked;
    let original_trash = store.trash.clone();
    let original_settings_locked = SETTINGS_LOCKED.load(Ordering::Relaxed);
    let ocr_was_on = ocr_index_flag_on(store);
    let (count, dropped, backup_pw_dropped) = apply_import(store, backup, want_data, want_settings, roots);
    // Imported settings may switch the picture-text index off while the prompts
    // (and the trash) still carry its text.
    let ocr_cleared = want_settings && clear_ocr_text_if_switched_off(ocr_was_on, store);
    // The trash is not part of an import: confidential entries in it stay sealed
    // with the key that was in use, which a replaced vault no longer matches.
    let vault_mismatch = want_data && store.trash.iter().any(|p| p.secret) && vault_identity(&original_settings) != vault_identity(&store.settings);
    if want_settings {
        SETTINGS_LOCKED.store(false, Ordering::Relaxed); // a full settings import supersedes any corrupt-row lock
    }
    // Colliding accelerators are dropped from the prompts whatever the scope, so
    // a settings-only import that dropped one has changed prompt rows too.
    let write_prompts = want_data || dropped > 0 || ocr_cleared;
    // A data-only import still carries the backup's vault salt and verifier into the
    // settings (the imported confidential prompts are sealed with them): leaving them
    // out of the write would restart with the old keys against the new prompts.
    let write_settings = want_settings
        || vault_keys_differ(&original_settings, &store.settings)
        || store.settings.untrusted_paths != original_settings.untrusted_paths
        || store.settings.sync_agreed != original_settings.sync_agreed;
    if !persist(store, write_prompts, write_settings) {
        store.prompts = original_prompts;
        store.trash = original_trash;
        store.settings = original_settings;
        store.prompts_locked = original_prompts_locked;
        SETTINGS_LOCKED.store(original_settings_locked, Ordering::Relaxed);
        mirror_minimize_to_tray(&store.settings);
        load_pick_history(&store.settings); // the import replaced the colour-history mirror too
        // Put back a set the disk was never told about, so nothing may be
        // skipped as "already written" on the next save either.
        store.forget_written_rows();
        return Err("save-failed".into());
    }
    // An import replaces the settings without going through the settings writer,
    // so the window-close handler's copy of the tray setting is refreshed here.
    if want_settings {
        mirror_minimize_to_tray(&store.settings);
    }
    // The session key belongs to the salt it was derived from: once the import
    // installed another salt, the old key would decrypt nothing and would seal
    // new confidential prompts against a verifier that no longer matches.
    end_session_if_vault_changed(&original_settings, &store.settings);
    Ok((count, dropped, backup_pw_dropped, vault_mismatch))
}

// Writes the halves an import touched in one database transaction. No JSON
// fallback: that file pair cannot be replaced atomically, so an import that
// cannot reach the database fails and changes nothing.
// `replace_prompts` makes the prompts write a wholesale replacement: every row the
// table holds is treated as known, so rows this process could not read (the ones that
// locked the store) go too instead of surviving next to the imported set.
// The trash rows go in the same transaction as the prompt rows: an import takes back trash
// entries that return as live prompts, and the two tables must never both hold one id.
#[cfg(test)]
pub(crate) fn db_write_import(
    conn: &mut Connection, store: &Store, prompts: &[Prompt], trash: &[Prompt], write_prompts: bool, write_settings: bool, replace_prompts: bool,
) -> rusqlite::Result<()> {
    db_write_import_with(conn, store, prompts, trash, (write_prompts, write_settings, replace_prompts), |_| Ok(()))
}

// `extra` runs inside the same transaction as the prompt rows (so it commits with them or not at
// all); it only runs when the prompts are written. `what` = (write_prompts, write_settings,
// replace_prompts).
pub(crate) fn db_write_import_with(
    conn: &mut Connection,
    store: &Store,
    prompts: &[Prompt],
    trash: &[Prompt],
    what: (bool, bool, bool),
    extra: impl FnOnce(&rusqlite::Transaction<'_>) -> rusqlite::Result<()>,
) -> rusqlite::Result<()> {
    let (write_prompts, write_settings, replace_prompts) = what;
    // Worked on as a copy and adopted only after the write succeeded, so a failed
    // import never leaves the map claiming rows this process never loaded.
    let mut written = store.written.borrow().clone();
    if replace_prompts && write_prompts {
        claim_present_rows(conn, "prompts", &mut written)?;
    }
    if write_prompts {
        let tx = conn.transaction()?;
        extra(&tx)?;
        let fresh_prompts = write_rows(&tx, "prompts", prompts, &written)?;
        let fresh_trash = write_rows(&tx, "trash", trash, &written)?;
        if write_settings {
            db_write_settings(&tx, &store.settings)?;
        }
        tx.commit()?;
        adopt_written_rows(&mut written, "prompts", fresh_prompts);
        adopt_written_rows(&mut written, "trash", fresh_trash);
    } else if write_settings {
        db_write_settings(conn, &store.settings)?;
    }
    *store.written.borrow_mut() = written;
    Ok(())
}

pub(crate) fn save_import(app: &AppHandle, store: &Store, write_prompts: bool, write_settings: bool, replace_prompts: bool) -> bool {
    save_import_with(app, store, (write_prompts, write_settings, replace_prompts), |_| Ok(()))
}

// The import replaced the rows of the halves it wrote, so a leftover file whose startup write was
// refused is stale now: left behind, the next launch would reconcile it over the imported rows.
pub(crate) fn drop_imported_leftovers(dir: &Path, write_prompts: bool, write_settings: bool) {
    if write_prompts {
        drop_saved_leftovers(dir, &["prompts", "trash"]);
    }
    if write_settings {
        drop_saved_leftovers(dir, &["settings"]);
    }
}

// `save_import` with a step that joins the prompt-rows transaction (see `db_write_import_with`).
pub(crate) fn save_import_with(
    app: &AppHandle,
    store: &Store,
    what: (bool, bool, bool),
    extra: impl FnOnce(&rusqlite::Transaction<'_>) -> rusqlite::Result<()>,
) -> bool {
    let (write_prompts, write_settings, _) = what;
    if data_dir_write_blocked(app) || (store.prompts_locked && write_prompts) {
        return false;
    }
    if write_settings && SETTINGS_LOCKED.load(Ordering::Relaxed) {
        return false;
    }
    let _writing = write_settings.then(settings_write_lock);
    let dir = data_dir(app);
    let demo = data_dir_is_demo(app, &dir);
    let prompts = strip_data_dir_prefix(&dir, demo, &store.prompts);
    let trash = strip_data_dir_prefix(&dir, demo, &store.trash);
    let Some(mut conn) = db_conn(app) else {
        append_crash_log("persist failed: the import could not open the database");
        return false;
    };
    if db_write_import_with(&mut conn, store, &prompts, &trash, what, extra).is_err() {
        append_crash_log("persist failed: the import could not be written to the database");
        return false;
    }
    if write_prompts {
        persist_report_ok(app, "prompts");
        persist_report_ok(app, "trash");
    }
    if write_settings {
        SETTINGS_DELAY.discard();
        persist_report_ok(app, "settings");
    }
    drop_imported_leftovers(&dir, write_prompts, write_settings);
    if write_prompts {
        // The same follow-up every other prompt save runs: without it the search would keep
        // answering from the rows before the import (and keep the words of a prompt that is
        // confidential now), and imported attachments would stay outside the asset scope.
        store.sync_search_index();
        crate::asset_scope::allow_store_files(app, store);
        spawn_sync_write_all(app, store); // Prompt-folders-as-Markdown, only once the rows are committed
    }
    true
}

// The file is picked separately so a wrong password can be retried on the SAME
// file instead of sending the user back through the picker.
#[tauri::command]
pub(crate) async fn import_all(
    app: AppHandle,
    state: State<'_, Db>,
    path: String,
    password: Option<String>,
    // "all" (default) | "data" | "settings": same three values and the same
    // restore_selective-style "only touch/roll back what that scope owns" contract
    // as restore_backup, just applied to a file import instead of a stored snapshot.
    scope: String,
) -> Result<ImportSummary, String> {
    // An import replaces the store wholesale and rolls the whole thing back if a
    // write fails, so the disk has to hold the exact state it is replacing first:
    // otherwise a rollback lands on a store missing the last collected counters.
    valid_scope(&scope)?;
    // Refused before the picked file is used up, so it stays picked for the next try.
    if let Some(restore_password) = password.as_deref() {
        check_password_length(restore_password)?;
    }
    flush_settings_now(&app);
    let path = PathBuf::from(path);
    if !consume_granted_dir(&path, BACKUP_IMPORT_GRANT) {
        return Err("backup-not-picked".to_string());
    }
    // Try the caller-supplied password first, else the one stored for this machine. Resolved
    // here: the store lock never moves into the worker below.
    let pw = password.filter(|p| !p.is_empty()).or_else(|| {
        let store = lock(&state);
        stored_backup_password(&store)
    });
    // Reading the file and the password key derivation plus inflate run on a blocking worker.
    // Encrypted (PSB1) or a legacy plaintext .json backup.
    let read_path = path.clone();
    let (raw, decrypted) = tauri::async_runtime::spawn_blocking(move || {
        let raw = read_file_capped(&read_path, MAX_IMPORT_BYTES)?;
        let decrypted = backup_decrypt(&raw, pw.as_deref());
        Ok::<_, String>((raw, decrypted))
    })
    .await
    .map_err(|e| e.to_string())??;
    let decrypted = decrypted.inspect_err(|e| {
        if keeps_backup_grant(e) {
            grant_picked_dir(&path, BACKUP_IMPORT_GRANT);
        }
    })?;
    let content = match decrypted {
        Some(plain) => String::from_utf8(plain).map_err(|_| "corrupt backup".to_string())?,
        None => legacy_backup_text(raw)?,
    };
    let backup: Backup =
        serde_json::from_str(&content).map_err(|_| format!("not a {} backup", brand::DISPLAY_NAME))?;
    let want_data = scope != "settings";
    let want_settings = scope != "data";
    let network_links_removed = if want_data { count_network_links(&backup.prompts) } else { 0 };

    let (settings, count, dropped_hotkeys, backup_pw_dropped, vault_mismatch) = {
        let mut store = lock(&state);
        let ocr_was_on = ocr_index_flag_on(&store);
        // An import that overrides the decrypt lock replaces the table: the rows
        // that caused the lock are unknown to this process and would stay behind.
        let replace_prompts = want_data && store.prompts_locked;
        // The folders of this machine's own settings, never the ones the file brings.
        let roots = crate::asset_scope::attachment_source_roots(&app, &store.settings);
        let (count, dropped, backup_pw_dropped, vault_mismatch) = run_import(&mut store, backup, want_data, want_settings, &roots, |st, prompts, settings| {
            save_import(&app, st, prompts, settings, replace_prompts)
        })?;
        if want_settings && ocr_was_on && !ocr_index_flag_on(&store) {
            write_ocr_wipe(&app, &store, "import");
        }
        (store.settings.clone(), count, dropped, backup_pw_dropped, vault_mismatch)
    };
    // Re-apply the imported state without a restart, the same way a settings-only
    // import does.
    refresh_after_import(&app, &settings);
    Ok(ImportSummary {
        name: path
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_default(),
        count,
        dropped_hotkeys,
        backup_pw_dropped,
        vault_mismatch,
        network_links_removed,
    })
}
