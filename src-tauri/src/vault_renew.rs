use super::*;

// ---------- Renewing the vault key ----------
// Replacing the recovery file or resetting the password leaves the data key as it is: whoever
// kept an old password, an old recovery file or an old backup can still open what that backup
// holds, and a copy of this vault made before the change stays readable. Renewing the vault key
// draws a new data key, seals every confidential field again with it and installs fresh vault
// rows (salt, verifier, password wrap, recovery wrap, identity). All of it reaches the database
// in one transaction, so there is no state where some rows hold the old key and some the new.

// Everything a key change needs: both keys and the vault rows that go with the new one. The
// rows are applied as they are (None removes a row), which also makes the reverse change a plain
// swap of the two keys and the earlier rows.
pub(crate) struct KeyChange {
    pub(crate) from: SecretKey,
    pub(crate) to: SecretKey,
    pub(crate) rows: RowSnapshot,
}

// What a vault made from scratch is built from.
pub(crate) struct NewVault<'a> {
    pub(crate) data_key: &'a [u8; 32],
    pub(crate) kek: &'a [u8; 32],
    pub(crate) salt: &'a [u8],
    pub(crate) recovery: &'a [u8; 32],
    pub(crate) kdf: u32,
    pub(crate) id: &'a str,
}

// The full set of vault rows for the new vault: password verifier and wrap under the password's
// key, the recovery wrap under the recovery key, both bound to the new identity.
pub(crate) fn renewed_vault_rows(v: &NewVault) -> Result<RowSnapshot, String> {
    Ok(vec![
        (SECRET_SALT_KEY, Some(base64_encode(v.salt))),
        (SECRET_VERIFY_KEY, Some(secret_try_encrypt(SECRET_VERIFY_MARKER, v.kek)?)),
        (SECRET_WRAP_KEY, Some(key_wrap(v.data_key, v.kek, WRAP_ROLE_PASSWORD, v.id)?)),
        (SECRET_RECOVERY_KEY, Some(key_wrap(v.data_key, v.recovery, WRAP_ROLE_RECOVERY, v.id)?)),
        (SECRET_RECOVERY_ASKED_KEY, Some("1".to_string())),
        (SECRET_ID_KEY, Some(v.id.to_string())),
        (SECRET_KDF_KEY, Some(v.kdf.to_string())),
        (SECRET_RECOVERY_AT_KEY, Some(now_secs().to_string())),
    ])
}

// One stored value under another key. A value that does not have the sealed shape, or that the
// old key does not open (it was never this vault's), stays exactly as it is.
pub(crate) fn reseal_field(value: &str, from: &[u8; 32], to: &[u8; 32]) -> Result<String, String> {
    if !looks_sealed(value) {
        return Ok(value.to_string());
    }
    match secret_decrypt(value, from) {
        Ok(plain) => secret_try_encrypt(&plain, to),
        Err(_) => Ok(value.to_string()),
    }
}

// A prompt with every sealed field (text, variants, notes, caption, picture text) under the new
// key. Looks at every prompt, not only the ones marked confidential: an entry made plain again
// can keep sealed snapshots next to its text.
pub(crate) fn reseal_prompt(p: &Prompt, from: &[u8; 32], to: &[u8; 32]) -> Result<Prompt, String> {
    let mut out = p.clone();
    out.text = reseal_field(&p.text, from, to)?;
    out.variants = p.variants.iter().map(|v| reseal_field(v, from, to)).collect::<Result<_, _>>()?;
    out.notes = reseal_field(&p.notes, from, to)?;
    out.caption = reseal_field(&p.caption, from, to)?;
    out.image_text = reseal_field(&p.image_text, from, to)?;
    Ok(out)
}

// The in-memory side as it was before a key change, to put back when the write fails.
pub(crate) struct StoreBackup {
    prompts: Vec<Prompt>,
    trash: Vec<Prompt>,
    rows: RowSnapshot,
}

fn put_rows(settings: &mut Settings, rows: RowSnapshot) {
    for (k, v) in rows {
        match v {
            Some(v) => { settings.ui_texts.insert(k.to_string(), v); }
            None => { settings.ui_texts.remove(k); }
        }
    }
}

impl StoreBackup {
    pub(crate) fn restore(self, store: &mut Store) {
        store.prompts = self.prompts;
        store.trash = self.trash;
        put_rows(&mut store.settings, self.rows);
    }
}

// Re-seals every prompt and every trash entry in memory and installs the new vault rows. Nothing
// changes when one of them cannot be sealed. The returned backup undoes it; the caller persists
// the result and restores the backup when that fails.
pub(crate) fn apply_key_change(store: &mut Store, change: &KeyChange) -> Result<StoreBackup, String> {
    let prompts = store.prompts.iter().map(|p| reseal_prompt(p, &change.from, &change.to)).collect::<Result<Vec<_>, _>>()?;
    let trash = store.trash.iter().map(|p| reseal_prompt(p, &change.from, &change.to)).collect::<Result<Vec<_>, _>>()?;
    let backup = StoreBackup {
        prompts: std::mem::replace(&mut store.prompts, prompts),
        trash: std::mem::replace(&mut store.trash, trash),
        rows: vault_row_snapshot(&store.settings),
    };
    put_rows(&mut store.settings, change.rows.clone());
    Ok(backup)
}

// The version rows of every prompt, text and variants, under the new key. A row that cannot be
// decoded, and a value the old key does not open, stay untouched. Rows already under the new key
// are not rewritten. Meant to run inside the transaction that writes the prompts.
pub(crate) fn reseal_version_rows(conn: &Connection, from: &[u8; 32], to: &[u8; 32]) -> rusqlite::Result<usize> {
    let seal_err = |e: String| rusqlite::Error::ToSqlConversionFailure(e.into());
    let rows: Vec<(i64, String, String)> = {
        let mut stmt = conn.prepare("SELECT id, text, variants FROM prompt_versions")?;
        let mapped = stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?;
        mapped.flatten().collect()
    };
    let mut n = 0;
    let reader = RowReader::for_conn(conn);
    for (id, text, variants) in rows {
        let Some((t, v)) = reader.dec_strict(&text).zip(reader.dec_strict(&variants)) else {
            continue;
        };
        let new_text = reseal_field(&t, from, to).map_err(seal_err)?;
        let old_items = decode_variants(&v);
        let items = old_items.iter().map(|x| reseal_field(x, from, to)).collect::<Result<Vec<_>, _>>().map_err(seal_err)?;
        if new_text == t && items == old_items {
            continue;
        }
        conn.execute(
            "UPDATE prompt_versions SET text = ?1, variants = ?2 WHERE id = ?3",
            params![enc_row(conn, &new_text), enc_row(conn, &encode_variants(&items)), id],
        )?;
        n += 1;
    }
    Ok(n)
}

// What a key change writes: the prompts and the trash, and the settings with the vault rows.
pub(crate) const KEY_CHANGE_WRITES: (bool, bool, bool) = (true, true, false);

// The step that joins that write's transaction.
pub(crate) type KeyChangeStep = Box<dyn FnOnce(&rusqlite::Transaction<'_>) -> rusqlite::Result<()>>;

// Switches the store from one key to the other and persists it with `save`: the prompts, the
// trash, the settings and the version rows, in one transaction. secure_delete zeroes what the
// rewritten rows free, so the pages that held text under the old key do not stay behind. A failed
// write puts the in-memory side back exactly as it was. After a successful one the session ends,
// still under the caller's store lock: a command that sealed with the replaced key after this
// point would write what no key opens.
pub(crate) fn switch_keys_with(
    store: &mut Store,
    change: &KeyChange,
    save: impl FnOnce(&Store, (bool, bool, bool), KeyChangeStep) -> bool,
) -> Result<(), String> {
    let backup = apply_key_change(store, change)?;
    let (from, to) = (change.from.clone(), change.to.clone());
    let step: KeyChangeStep = Box::new(move |tx: &rusqlite::Transaction<'_>| {
        tx.pragma_update(None, "secure_delete", "ON")?;
        reseal_version_rows(tx, &from, &to).map(|_| ())
    });
    if !save(store, KEY_CHANGE_WRITES, step) {
        backup.restore(store);
        return Err("save-failed".to_string());
    }
    *SECRET_SESSION.lock().unwrap_or_else(|e| e.into_inner()) = None;
    Ok(())
}

// Switches the live store from one key to the other. The log is folded into the database
// afterwards, so no frame with the old key's ciphertext stays behind.
fn switch_keys(app: &AppHandle, store: &mut Store, change: &KeyChange) -> Result<(), String> {
    switch_keys_with(store, change, |store, what, step| save_import_with(app, store, what, step))?;
    // A busy checkpoint (a reader holds the log) leaves frames with the old key's ciphertext
    // behind: one more try, then the log says so.
    let folded = db_conn(app).is_some_and(|conn| {
        (0..2).any(|_| conn.query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |r| r.get::<_, i64>(0)).is_ok_and(|busy| busy == 0))
    });
    if !folded {
        append_crash_log("could not fold the database log after a vault key change");
    }
    Ok(())
}

// The file dialog may have stayed open while the vault was swapped or the session ended: the
// renewal goes on only for the vault it was prepared for, with that vault's key still unlocked.
pub(crate) fn ensure_renewal_still_valid(
    settings: &Settings,
    expected: &VaultFingerprint,
    live: Option<&[u8; 32]>,
    old: &[u8; 32],
) -> Result<(), String> {
    ensure_vault_unchanged(settings, expected)?;
    if !live.is_some_and(|k| same_key(k, old)) {
        return Err("vault-changed".to_string());
    }
    Ok(())
}

// Renews the vault key. The vault password is asked again (and must open the key this session
// holds). `new_password` chooses the password of the renewed vault; without it the current one
// is kept, which a password under the minimum length cannot be (password-too-short: the window
// asks for a new one). A new recovery file is saved first; only when it is on disk is the old
// key replaced. The session ends afterwards: the vault is opened again with the password.
#[tauri::command]
pub(crate) async fn secret_vault_renew(app: AppHandle, state: State<'_, Db>, password: String, new_password: Option<String>) -> Result<(), String> {
    let password = zeroize::Zeroizing::new(password);
    if password.is_empty() {
        return Err("wrong-password".to_string());
    }
    check_password_length(&password)?;
    let new_password = new_password.map(zeroize::Zeroizing::new);
    let chosen: &str = new_password.as_ref().map_or(password.as_str(), |p| p.as_str());
    if chosen.is_empty() {
        return Err("invalid-password".to_string());
    }
    check_password_length(chosen)?;
    check_new_vault_password(chosen)?;
    // One lock for everything the password check and the later steps compare against.
    let (old_key, meta, expected, before) = {
        let store = lock(&state);
        let Some(key) = secret_session_key(secret_timeout_min(&store.settings)) else {
            return Err("locked".to_string());
        };
        (key, VaultMeta::from_settings(&store.settings), vault_fingerprint(&store.settings), vault_row_snapshot(&store.settings))
    };
    let session = old_key.clone();
    derive_off_thread(&password, move |pw| secret_reauth(pw, &meta, &session)).await?;

    let mut salt = [0u8; 16];
    os_random(&mut salt);
    let kek = derive_off_thread(chosen, move |pw| secret_derive_key(pw, &salt, KDF_CURRENT)).await?;
    let mut new_key = SecretKey::new([0u8; 32]);
    os_random(&mut new_key[..]);
    let mut recovery = SecretKey::new([0u8; 32]);
    os_random(&mut recovery[..]);
    let id = new_vault_id();
    let fresh = NewVault { data_key: &new_key, kek: &kek, salt: &salt, recovery: &recovery, kdf: KDF_CURRENT, id: &id };
    let rows = renewed_vault_rows(&fresh)?;
    let bytes = recovery_file_bytes(&recovery, &id);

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

    let forward = KeyChange { from: old_key.clone(), to: new_key.clone(), rows };
    let result = commit_recovery_file(
        &path,
        &bytes,
        || {
            let mut store = lock(&state);
            let live = secret_session_key(secret_timeout_min(&store.settings));
            ensure_renewal_still_valid(&store.settings, &expected, live.as_deref(), &old_key)?;
            switch_keys(&app, &mut store, &forward)
        },
        || {
            // The file could not be put in place after the vault was renewed: go back to the
            // old key, so the vault and the file the user still holds agree.
            let back = KeyChange { from: new_key.clone(), to: old_key.clone(), rows: before };
            let mut store = lock(&state);
            let undone = switch_keys(&app, &mut store, &back).is_ok();
            if !undone {
                append_crash_log("could not undo a vault key renewal after its recovery file failed");
            }
            undone
        },
    )
    // Error codes and the kept-file notice pass through; anything else is the operating system's
    // text about the file.
    .map_err(|e| {
        if e.starts_with(RECOVERY_FILE_KEPT) || e.chars().all(|c| c.is_ascii_lowercase() || c == '-') {
            e
        } else {
            "renew-file-failed".to_string()
        }
    });
    // The session has ended, so open floating windows drop what they show of a confidential entry.
    notify_float_settings(&app);
    result
}
