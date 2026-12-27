use super::*;

// Argon2id takes a noticeable moment: run it on the blocking pool so an unlock never ties up an
// async worker other commands are waiting for. The password copy is wiped when the job ends.
pub(crate) async fn derive_off_thread<T, F>(password: &str, derive: F) -> Result<T, String>
where
    T: Send + 'static,
    F: FnOnce(&str) -> Result<T, String> + Send + 'static,
{
    let pw = zeroize::Zeroizing::new(password.to_string());
    tauri::async_runtime::spawn_blocking(move || derive(&pw))
        .await
        .map_err(|e| e.to_string())?
}

// The timeout is otherwise only noticed when something asks for the key. This wakes up when the
// session is due and drops it then, so an app left alone does not keep the key in memory for hours.
// It looks again at short intervals, because the timeout can be switched on or shortened while the
// session runs. `unlocked_at` names the session it watches; a newer one has its own watcher.
fn schedule_session_expiry(app: AppHandle, unlocked_at: std::time::Instant) {
    tauri::async_runtime::spawn(async move {
        loop {
            let timeout = secret_timeout_min(&lock(&app.state::<Db>()).settings);
            let live = SECRET_SESSION.lock().unwrap_or_else(|e| e.into_inner()).as_ref().map(|s| s.unlocked_at);
            match expiry_step(unlocked_at, live, timeout, unlocked_at.elapsed().as_secs()) {
                ExpiryStep::End => return,
                ExpiryStep::Drop => {
                    secret_session_key(timeout);
                    return;
                }
                ExpiryStep::Sleep(secs) => tokio::time::sleep(std::time::Duration::from_secs(secs)).await,
            }
        }
    });
}

#[derive(Debug, PartialEq)]
pub(crate) enum ExpiryStep {
    // The watched session is gone or another one took its place.
    End,
    Drop,
    Sleep(u64),
}

const EXPIRY_LOOK_SECS: u64 = 30;

pub(crate) fn expiry_step(mine: std::time::Instant, live: Option<std::time::Instant>, timeout_min: u32, elapsed_secs: u64) -> ExpiryStep {
    if live != Some(mine) {
        return ExpiryStep::End;
    }
    match secret_relock_in_secs(timeout_min, elapsed_secs) {
        Some(0) => ExpiryStep::Drop,
        Some(secs) => ExpiryStep::Sleep(secs.min(EXPIRY_LOOK_SECS)),
        None => ExpiryStep::Sleep(EXPIRY_LOOK_SECS),
    }
}

// The first call (no salt stored yet) sets the password up as the vault's password; every
// later call verifies against the stored salt and marker. It cannot be changed short of
// turning secretPrompts off, a deliberate consequence of "forgetting it means total loss".
#[tauri::command]
pub(crate) async fn secret_vault_unlock(app: AppHandle, state: State<'_, Db>, password: String) -> Result<AppState, String> {
    let password = zeroize::Zeroizing::new(password);
    if password.is_empty() {
        return Err("invalid-password".to_string());
    }
    check_password_length(&password)?;
    // The meta and the fingerprint of the vault they belong to are read in one go.
    let read_meta = || {
        let store = lock(&state);
        (VaultMeta::from_settings(&store.settings), vault_fingerprint(&store.settings))
    };
    let (mut meta, mut expected) = read_meta();
    let mut fresh_key: Option<SecretKey> = None;
    if meta.salt.is_empty() {
        check_new_vault_password(&password)?;
        let mut salt = [0u8; 16];
        os_random(&mut salt);
        let kek = derive_off_thread(&password, move |pw| secret_derive_key(pw, &salt, KDF_CURRENT)).await?;
        let mut data_key = SecretKey::new([0u8; 32]);
        os_random(&mut data_key[..]);
        let created = {
            let mut store = lock(&state);
            let made = secret_vault_setup_random(&mut store.settings, &salt, &data_key, &kek, KDF_CURRENT, |s| save_settings(&app, s))?;
            made.then(|| vault_fingerprint(&store.settings))
        };
        if let Some(fingerprint) = created {
            fresh_key = Some(data_key);
            expected = fingerprint;
        } else {
            // Another call set the vault up first: verify against what it stored instead of replacing its
            // salt.
            (meta, expected) = read_meta();
        }
    }
    let key = match fresh_key {
        Some(k) => k,
        None => {
            let old_wrap = meta.wrap.clone();
            let opened = derive_off_thread(&password, move |pw| secret_vault_open(pw, &meta)).await?;
            // A wrap in the first format is written again in the current one, so it is bound to its
            // role and vault from now on. A failed save leaves it for the next unlock.
            if let Some(kek) = &opened.upgrade {
                let mut store = lock(&state);
                ensure_vault_unchanged(&store.settings, &expected)?;
                let _ = upgrade_password_wrap(&mut store.settings, &opened.key, kek, &old_wrap, |s| save_settings(&app, s));
                // The wrap row is part of the fingerprint and may just have changed.
                expected = vault_fingerprint(&store.settings);
            }
            opened.key
        }
    };
    complete_unlock(&app, &state, key, &expected)
}

// Starts the session with the data key and does what every unlock does: seals plain rows of
// confidential prompts and returns the state the window shows.
// `expected` is the vault the key was opened for; when an import, a restore or a folder switch
// replaced it meanwhile, no session starts (vault-changed): the key would sit over another vault's data.
fn complete_unlock(app: &AppHandle, state: &State<'_, Db>, key: SecretKey, expected: &VaultFingerprint) -> Result<AppState, String> {
    let mut store = lock(state);
    ensure_vault_unchanged(&store.settings, expected)?;
    let unlocked_at = std::time::Instant::now();
    *SECRET_SESSION.lock().unwrap_or_else(|e| e.into_inner()) = Some(SecretSession { key: key.clone(), unlocked_at });
    schedule_session_expiry(app.clone(), unlocked_at);
    // A vault from before identities gets its one at the first unlock, from its current salt. A
    // failed save only leaves it to the next unlock: the same value is derived until then.
    if let Some(row) = id_row_if_missing(&store.settings) {
        let _ = set_vault_rows(&mut store.settings, &[row], |s| save_settings(app, s));
    }
    // Sealing rewrites (and drops undecodable) version rows: not in a folder another machine owns.
    if let Some(mut conn) = db_conn_write(app) {
        let all: Vec<Prompt> = store.prompts.iter().chain(store.trash.iter()).filter(|p| p.secret).cloned().collect();
        seal_confidential_versions(&mut conn, &all, &key);
    }
    // Notes, caption and picture text stored plain before they were sealed are sealed now. The
    // save is skipped when the store is write-blocked; reads accept both forms, so the next
    // unlock simply tries again.
    {
        let st = &mut *store;
        let a = seal_confidential_aux(&mut st.prompts, &key);
        let b = seal_confidential_aux(&mut st.trash, &key);
        if (a || b) && !save_prompts_and_trash(app, st) {
            append_crash_log("could not save sealed notes of confidential prompts");
        }
    }
    let secret_key = secret_session_key(secret_timeout_min(&store.settings));
    Ok(AppState {
        prompts: slim_prompts(&store.prompts, secret_key.as_deref()),
        settings: webview_settings(&store.settings),
    })
}

// Writes a fresh recovery key to a file the user picks and records the wrap of the data key
// under it. The key goes to the file only: it never reaches the window, a log or the settings,
// and the buffers holding it are wiped when this returns. Saving again replaces the key stored
// here, so an earlier file no longer opens this vault (older backups keep their own wrap). The
// row is recorded only once the file is on disk.
#[tauri::command]
pub(crate) async fn secret_recovery_save(app: AppHandle, state: State<'_, Db>, password: String) -> Result<(), String> {
    let password = zeroize::Zeroizing::new(password);
    if password.is_empty() {
        return Err("wrong-password".to_string());
    }
    check_password_length(&password)?;
    // One lock for everything the password check and the store step compare against: a password
    // reset between the two would otherwise let the old password through.
    let (key, meta, expected, before) = {
        let store = lock(&state);
        let Some(key) = secret_session_key(secret_timeout_min(&store.settings)) else {
            return Err("locked".to_string());
        };
        (key, VaultMeta::from_settings(&store.settings), vault_fingerprint(&store.settings), vault_row_snapshot(&store.settings))
    };
    let vault_id = meta.id.clone();
    // An unlocked app is not enough to mint a file that opens the vault for good: the vault
    // password is asked again, and it must open the very key this session holds.
    let session = key.clone();
    derive_off_thread(&password, move |pw| secret_reauth(pw, &meta, &session)).await?;
    let mut recovery = SecretKey::new([0u8; 32]);
    os_random(&mut recovery[..]);
    let bytes = recovery_file_bytes(&recovery, &vault_id);
    let dialog_app = app.clone();
    let file = tauri::async_runtime::spawn_blocking(move || {
        crate::floating::on_dialog_thread(move || {
            file_dialog(&dialog_app)
                .set_file_name(format!("{}-recovery-key.txt", brand::SLUG))
                .add_filter("Text", &["txt"])
                .save_file()
        })
        .flatten()
    })
    .await
    .map_err(|e| e.to_string())?;
    let Some(path) = file else {
        return Err("canceled".to_string());
    };
    commit_recovery_file(
        &path,
        &bytes,
        || {
            // The dialog may have stayed open while another window swapped the vault or ended
            // the session: the wrap is only stored for the vault and key this call started with.
            let mut store = lock(&state);
            let live = secret_session_key(secret_timeout_min(&store.settings));
            secret_recovery_store_checked(&mut store.settings, &expected, live.as_deref(), &key, &recovery, |s| save_settings(&app, s))
        },
        || {
            let mut store = lock(&state);
            restore_vault_rows(&mut store.settings, before, |s| save_settings(&app, s))
        },
    )
}

// Notes that the offer to save a recovery file was shown, so an existing vault is asked once.
#[tauri::command(async)]
pub(crate) fn secret_recovery_offered(app: AppHandle, state: State<Db>) -> Result<(), String> {
    let mut store = lock(&state);
    set_vault_rows(&mut store.settings, &[(SECRET_RECOVERY_ASKED_KEY, "1".to_string())], |s| save_settings(&app, s))
}

// Opens the vault with a recovery file and sets `new_password` as its password. The file is
// picked here, so its path and content never pass through the window. The old password no longer
// opens this vault; the data key, and with it every sealed field, is unchanged, so an older
// backup still opens with the password it was made with.
#[tauri::command]
pub(crate) async fn secret_recovery_unlock(app: AppHandle, state: State<'_, Db>, new_password: String) -> Result<AppState, String> {
    let new_password = zeroize::Zeroizing::new(new_password);
    if new_password.is_empty() {
        return Err("invalid-password".to_string());
    }
    check_password_length(&new_password)?;
    check_new_vault_password(&new_password)?;
    let dialog_app = app.clone();
    let picked = tauri::async_runtime::spawn_blocking(move || {
        crate::floating::on_dialog_thread(move || file_dialog(&dialog_app).add_filter("Text", &["txt"]).pick_file()).flatten()
    })
    .await
    .map_err(|e| e.to_string())?;
    let Some(path) = picked else {
        return Err("canceled".to_string());
    };
    let raw = read_recovery_file(Path::new(&path))?;
    let file = recovery_from_file(&raw)?;
    drop(raw);
    let (data_key, expected) = {
        let store = lock(&state);
        (secret_recovery_open(&store.settings, &file)?, vault_fingerprint(&store.settings))
    };
    let recovery_key = file.key;
    let mut salt = [0u8; 16];
    os_random(&mut salt);
    let kek = derive_off_thread(&new_password, move |pw| secret_derive_key(pw, &salt, KDF_CURRENT)).await?;
    let after = {
        let mut store = lock(&state);
        let reset = PasswordReset { data_key: &data_key, recovery: &recovery_key, salt: &salt, kek: &kek, kdf: KDF_CURRENT };
        secret_recovery_reset(&mut store.settings, &expected, &reset, |s| save_settings(&app, s))?;
        vault_fingerprint(&store.settings)
    };
    drop(recovery_key);
    complete_unlock(&app, &state, data_key, &after)
}

// Turns one prompt's confidential flag on or off, encrypting or decrypting its text and every
// variant with the session key. Both directions need an unlocked session (turning it off
// needs the key to recover the plain text), so the `secret` flag never lies about what the
// text field holds.
#[tauri::command]
pub(crate) async fn set_prompt_secret(app: AppHandle, state: State<'_, Db>, id: String, secret: bool) -> Result<AppState, String> {
    // The key is read under the store lock: a renewal swaps keys and ends the session inside it,
    // so a key read before the lock could seal with the key that was just replaced.
    let mut store = lock(&state);
    let timeout = secret_timeout_min(&store.settings);
    let Some(key) = secret_session_key(timeout) else {
        return Err("locked".to_string());
    };
    let agreed = store.settings.sync_agreed.get(&id).copied().filter(|_| secret);
    apply_prompt_secret(&mut store, &id, secret, &key, |st| {
        let saved = save_prompts(&app, st);
        // The dropped agreement is in the settings row. A failed write of it is caught at the next load.
        if saved && agreed.is_some() {
            save_settings(&app, &st.settings);
        }
        saved
    })?;
    if secret {
        if let Some(agreed) = agreed {
            sync_remove_forgotten(&sync_dir_path(&app, &store.settings), &[(id.clone(), agreed)]);
        }
        // The rewritten rows leave their plain text in SQLite's free pages and the log, under
        // the per-machine seal only. The repack is owed from here on, so a quit before it is
        // through leaves it to the next start.
        mark_scrub_pending(&data_dir(&app));
        // A draft written before the entry turned confidential holds its plain text.
        // Older versions of the entry hold its plain text as well. A busy database says nothing about
        // them: they stay, and are sealed before the repack below or at the next unlock.
        let mut versions_owed = true;
        if let Some(mut conn) = db_conn(&app) {
            discard_editor_draft_if(&conn, |t| t == id);
            versions_owed = seal_versions_logged(&mut conn, &id, &key).is_none();
        }
        // The repack runs off the store lock.
        let app = app.clone();
        let id = id.clone();
        std::thread::spawn(move || {
            if let Some(mut conn) = db_conn_write(&app) {
                if versions_owed {
                    seal_versions_logged(&mut conn, &id, &key);
                }
                scrub_and_settle(&data_dir(&app), &conn);
            }
        });
    }
    let secret_key = secret_session_key(timeout);
    let stored = store.prompts.iter().find(|p| p.id == id).cloned();
    let after = AppState {
        prompts: slim_prompts(&store.prompts, secret_key.as_deref()),
        settings: webview_settings(&store.settings),
    };
    drop(store);
    // Open pills and folder windows keep their own copy of the text, so both directions reach them.
    if let Some(p) = stored {
        let _ = app.emit("prompt-updated", update_payload(p));
    }
    Ok(after)
}
