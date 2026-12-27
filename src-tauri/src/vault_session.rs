use super::*;

// One derived key for the whole running session, forgotten on quit (never written anywhere)
// and when the session lifetime since unlock ends (secretTimeoutMin, 15 minutes by default, 0 = only on quit). Every
// confidential entry shares it; "own salt, own verification value" is per feature, not per
// prompt.
pub(crate) struct SecretSession {
    pub(crate) key: SecretKey,
    pub(crate) unlocked_at: std::time::Instant,
}
pub(crate) static SECRET_SESSION: Mutex<Option<SecretSession>> = Mutex::new(None);

pub(crate) fn secret_timeout_min(settings: &Settings) -> u32 {
    ui_value(settings, "secretTimeoutMin") as u32
}

// None means locked: no session yet, or the session lifetime elapsed. A timeout of 0 means "until
// quit" and is never checked here.
pub(crate) fn secret_session_key(timeout_min: u32) -> Option<SecretKey> {
    let mut guard = SECRET_SESSION.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(sess) = guard.as_ref() {
        if timeout_min > 0 && sess.unlocked_at.elapsed().as_secs() >= (timeout_min as u64) * 60 {
            *guard = None;
            return None;
        }
        return Some(sess.key.clone());
    }
    None
}

// Seconds until the session lifetime since unlock ends and locks the session again; None = never (timeout 0). Pure, so
// the arithmetic is testable without a clock.
pub(crate) fn secret_relock_in_secs(timeout_min: u32, elapsed_secs: u64) -> Option<u64> {
    (timeout_min > 0).then(|| (timeout_min as u64 * 60).saturating_sub(elapsed_secs))
}

#[derive(Serialize)]
pub(crate) struct SecretVaultStatus {
    pub(crate) configured: bool,
    pub(crate) unlocked: bool,
    // While unlocked with a timeout: how long until the key is dropped. The window schedules a
    // refetch for then, since the backend notices the expiry only when asked.
    pub(crate) remaining_secs: Option<u64>,
    // A recovery file was saved for this vault / the offer to save one was already shown.
    pub(crate) recovery: bool,
    pub(crate) recovery_offered: bool,
    // When the recovery file was last saved (seconds since the epoch); None when never recorded.
    pub(crate) recovery_at: Option<u64>,
}

#[tauri::command(async)]
pub(crate) fn secret_vault_status(state: State<Db>) -> SecretVaultStatus {
    let store = lock(&state);
    let configured = !store
        .settings
        .ui_texts
        .get(SECRET_SALT_KEY)
        .map(|s| s.is_empty())
        .unwrap_or(true);
    let timeout = secret_timeout_min(&store.settings);
    let unlocked = secret_session_key(timeout).is_some();
    let remaining_secs = if unlocked {
        let guard = SECRET_SESSION.lock().unwrap_or_else(|e| e.into_inner());
        guard.as_ref().and_then(|s| secret_relock_in_secs(timeout, s.unlocked_at.elapsed().as_secs()))
    } else {
        None
    };
    let has_text = |k: &str| store.settings.ui_texts.get(k).map(|v| !v.is_empty()).unwrap_or(false);
    SecretVaultStatus {
        configured,
        unlocked,
        remaining_secs,
        recovery: has_text(SECRET_RECOVERY_KEY),
        recovery_offered: has_text(SECRET_RECOVERY_ASKED_KEY),
        recovery_at: store
            .settings
            .ui_texts
            .get(SECRET_RECOVERY_AT_KEY)
            .and_then(|v| v.parse().ok())
            .filter(|_| has_text(SECRET_RECOVERY_KEY)),
    }
}

// Verifies a password against the stored salt and verifier and returns the key.
pub(crate) fn secret_vault_verify(password: &str, salt_b64: &str, verify_b64: &str, kdf: u32) -> Result<SecretKey, String> {
    let salt = base64_decode(salt_b64);
    if salt.is_empty() {
        return Err("corrupt-vault".to_string());
    }
    let key = secret_derive_key(password, &salt, kdf)?;
    secret_decrypt(verify_b64, &key).map_err(|_| "wrong-password".to_string())?;
    Ok(key)
}

// First-time vault setup: stores the salt and verifier and reports whether they reached disk.
// Ok(false) means metadata already exists and nothing was touched (never replace an existing
// salt: it would orphan every ciphertext). On a failed save both slots return to what they
// held, so no unlocked state rests on a salt that is not durable.
#[cfg(test)]
pub(crate) fn secret_vault_first_setup(
    settings: &mut Settings,
    salt: &[u8],
    verify: String,
    kdf: u32,
    mut save: impl FnMut(&Settings) -> bool,
) -> Result<bool, String> {
    if settings.ui_texts.get(SECRET_SALT_KEY).map(|s| !s.is_empty()).unwrap_or(false) {
        return Ok(false);
    }
    let old_salt = settings.ui_texts.get(SECRET_SALT_KEY).cloned();
    let old_verify = settings.ui_texts.get(SECRET_VERIFY_KEY).cloned();
    let old_id = settings.ui_texts.get(SECRET_ID_KEY).cloned();
    let old_kdf = settings.ui_texts.get(SECRET_KDF_KEY).cloned();
    settings.ui_texts.insert(SECRET_SALT_KEY.to_string(), base64_encode(salt));
    settings.ui_texts.insert(SECRET_VERIFY_KEY.to_string(), verify);
    settings.ui_texts.insert(SECRET_ID_KEY.to_string(), new_vault_id());
    settings.ui_texts.insert(SECRET_KDF_KEY.to_string(), kdf.to_string());
    if !save(settings) {
        for (k, old) in [(SECRET_SALT_KEY, old_salt), (SECRET_VERIFY_KEY, old_verify), (SECRET_ID_KEY, old_id), (SECRET_KDF_KEY, old_kdf)] {
            match old {
                Some(v) => { settings.ui_texts.insert(k.to_string(), v); }
                None => { settings.ui_texts.remove(k); }
            }
        }
        return Err("save-failed".to_string());
    }
    Ok(true)
}

// First-time setup of a vault with a random data key: the password only wraps it. The password's
// own key proves the password (verifier) and opens the wrap, so changing or renewing the password
// never touches the data key's relation to the sealed fields, and the data key is never derived
// from anything a person chose. Ok(false) and nothing written when a vault exists already.
pub(crate) fn secret_vault_setup_random(
    settings: &mut Settings,
    salt: &[u8],
    data_key: &[u8; 32],
    kek: &[u8; 32],
    kdf: u32,
    save: impl FnOnce(&Settings) -> bool,
) -> Result<bool, String> {
    if settings.ui_texts.get(SECRET_SALT_KEY).is_some_and(|s| !s.is_empty()) {
        return Ok(false);
    }
    let id = new_vault_id();
    let rows = [
        (SECRET_SALT_KEY, base64_encode(salt)),
        (SECRET_VERIFY_KEY, secret_try_encrypt(SECRET_VERIFY_MARKER, kek)?),
        (SECRET_WRAP_KEY, key_wrap(data_key, kek, WRAP_ROLE_PASSWORD, &id)?),
        (SECRET_ID_KEY, id),
        (SECRET_KDF_KEY, kdf.to_string()),
    ];
    set_vault_rows(settings, &rows, save).map(|_| true)
}

// Puts `values` into the vault slots, runs `save`, and puts every slot back to what it held when
// the save fails: no unlocked state may rest on rows that never reached disk.
pub(crate) fn set_vault_rows(settings: &mut Settings, values: &[(&str, String)], save: impl FnOnce(&Settings) -> bool) -> Result<(), String> {
    let old: Vec<(&str, Option<String>)> = values.iter().map(|(k, _)| (*k, settings.ui_texts.get(*k).cloned())).collect();
    for (k, v) in values {
        settings.ui_texts.insert((*k).to_string(), v.clone());
    }
    if save(settings) {
        return Ok(());
    }
    for (k, prev) in old {
        match prev {
            Some(v) => { settings.ui_texts.insert(k.to_string(), v); }
            None => { settings.ui_texts.remove(k); }
        }
    }
    Err("save-failed".to_string())
}

// The vault rows as they are now, to put back when a later step fails.
pub(crate) type RowSnapshot = Vec<(&'static str, Option<String>)>;

pub(crate) fn vault_row_snapshot(settings: &Settings) -> RowSnapshot {
    SECRET_VAULT_KEYS.iter().map(|k| (*k, settings.ui_texts.get(*k).cloned())).collect()
}

// Puts a snapshot back and saves it; whether the saved state is the snapshot.
pub(crate) fn restore_vault_rows(settings: &mut Settings, snapshot: RowSnapshot, save: impl FnOnce(&Settings) -> bool) -> bool {
    for (k, v) in snapshot {
        match v {
            Some(v) => { settings.ui_texts.insert(k.to_string(), v); }
            None => { settings.ui_texts.remove(k); }
        }
    }
    save(settings)
}

// Replaces the vault's password: a new salt and verifier for the new password's key (derived with
// settings version `kdf`, which is recorded), and the unchanged data key wrapped under it. Every sealed field keeps reading with the same key, and
// the recovery wrap stays valid; the old password no longer verifies.
pub(crate) fn secret_vault_set_password(
    settings: &mut Settings,
    data_key: &[u8; 32],
    salt: &[u8],
    kek: &[u8; 32],
    kdf: u32,
    save: impl FnOnce(&Settings) -> bool,
) -> Result<(), String> {
    let verify = secret_try_encrypt(SECRET_VERIFY_MARKER, kek)?;
    let wrap = key_wrap(data_key, kek, WRAP_ROLE_PASSWORD, &vault_identity(settings).unwrap_or_default())?;
    // A vault from before identities gets its one now, from the salt it is about to lose.
    let mut rows = vec![
        (SECRET_SALT_KEY, base64_encode(salt)),
        (SECRET_VERIFY_KEY, verify),
        (SECRET_WRAP_KEY, wrap),
        (SECRET_KDF_KEY, kdf.to_string()),
    ];
    rows.extend(id_row_if_missing(settings));
    set_vault_rows(settings, &rows, save)
}

// Records a new recovery key for the vault: the data key sealed under it. An earlier recovery
// file no longer matches the wrap stored here; the data key itself is the same, so a copy of the
// vault made earlier still opens with that file (renewing the vault key is what ends that).
pub(crate) fn secret_recovery_store(
    settings: &mut Settings,
    data_key: &[u8; 32],
    recovery: &[u8; 32],
    save: impl FnOnce(&Settings) -> bool,
) -> Result<(), String> {
    let wrap = key_wrap(data_key, recovery, WRAP_ROLE_RECOVERY, &vault_identity(settings).unwrap_or_default())?;
    let mut rows = vec![
        (SECRET_RECOVERY_KEY, wrap),
        (SECRET_RECOVERY_ASKED_KEY, "1".to_string()),
        (SECRET_RECOVERY_AT_KEY, now_secs().to_string()),
    ];
    rows.extend(id_row_if_missing(settings));
    set_vault_rows(settings, &rows, save)
}

// The data key a recovery key opens. no-recovery: the vault has none stored; wrong-recovery: the
// key does not open this vault's wrap, which for a file of this vault means an earlier file.
pub(crate) fn secret_recovery_data_key(settings: &Settings, recovery: &[u8; 32]) -> Result<SecretKey, String> {
    let wrap = settings.ui_texts.get(SECRET_RECOVERY_KEY).filter(|w| !w.is_empty()).ok_or_else(|| "no-recovery".to_string())?;
    let id = vault_identity(settings).unwrap_or_default();
    key_unwrap(wrap, recovery, WRAP_ROLE_RECOVERY, &id).map(|u| u.key).ok_or_else(|| "wrong-recovery".to_string())
}

// Converts a copy of one prompt to the requested confidential state, every field encrypted
// or authenticated before anything is returned. None = already in that state. The live prompt
// is never touched here.
pub(crate) fn secret_convert_prompt(p: &Prompt, secret: bool, key: &[u8; 32]) -> Result<Option<Prompt>, String> {
    if secret == p.secret {
        return Ok(None);
    }
    let mut out = p.clone();
    if secret {
        out.text = secret_try_encrypt(&p.text, key)?;
        out.variants = p.variants.iter().map(|v| secret_try_encrypt(v, key)).collect::<Result<_, _>>()?;
        out.notes = seal_aux(&p.notes, key)?;
        out.caption = seal_aux(&p.caption, key)?;
        out.image_text = seal_aux(&p.image_text, key)?;
        out.secret = true;
    } else {
        let (text, variants) = reveal_secret_text(p, Some(key))?;
        out.text = text;
        out.variants = variants;
        out.notes = open_aux(&p.notes, key)?;
        out.caption = open_aux(&p.caption, key)?;
        out.image_text = open_aux(&p.image_text, key)?;
        out.secret = false;
    }
    Ok(Some(out))
}

// Swaps the converted prompt in, persists, and puts the original back when the save fails, so
// a failed conversion cannot ride along on a later save.
pub(crate) fn apply_prompt_secret(
    store: &mut Store,
    id: &str,
    secret: bool,
    key: &[u8; 32],
    save: impl FnOnce(&Store) -> bool,
) -> Result<(), String> {
    let Some(idx) = store.prompts.iter().position(|p| p.id == id) else {
        return Err("not-found".to_string());
    };
    let converted = secret_convert_prompt(&store.prompts[idx], secret, key)?;
    let original = converted.map(|new| std::mem::replace(&mut store.prompts[idx], new));
    let forgotten = sync_forget_confidential(store);
    if !save(store) {
        if let Some(orig) = original {
            store.prompts[idx] = orig;
        }
        store.settings.sync_agreed.extend(forgotten);
        return Err("save-failed".to_string());
    }
    Ok(())
}

// Earlier version rows of a prompt that turns confidential still hold its plain text (only the
// per-machine seal on top). Re-seals text and variants of every row with the vault key, in one
// transaction; a row that cannot be read is deleted rather than left readable. Returns the
// number of rows touched.
// The version name stays unsealed on purpose: like the prompt's own name it is what the tiles
// and the history list show. secure_delete zeroes the pages the plain rows leave behind; the
// setting belongs to this short-lived connection.
pub(crate) fn db_seal_versions(conn: &mut Connection, prompt_id: &str, key: &[u8; 32]) -> rusqlite::Result<usize> {
    conn.pragma_update(None, "secure_delete", "ON")?;
    let tx = conn.transaction()?;
    let rows: Vec<(i64, String, String)> = {
        let mut stmt = tx.prepare("SELECT id, text, variants FROM prompt_versions WHERE prompt_id = ?1")?;
        let mapped = stmt.query_map(params![prompt_id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?;
        mapped.flatten().collect()
    };
    let mut n = 0;
    let reader = RowReader::for_conn(&tx);
    for (id, text, variants) in rows {
        let plain = reader.dec_strict(&text).zip(reader.dec_strict(&variants));
        let Some((t, v)) = plain else {
            // A row sealed under a key this process cannot read is not known to be foreign: keep it.
            if !reader.has_key() && (text.starts_with(ENC_PREFIX_V2) || variants.starts_with(ENC_PREFIX_V2)) {
                continue;
            }
            // Only a row that cannot be decoded at all is dropped.
            tx.execute("DELETE FROM prompt_versions WHERE id = ?1", params![id])?;
            n += 1;
            continue;
        };
        let sealed_text = secret_encrypt_if_plain(&t, key);
        let old_items = decode_variants(&v);
        let items: Vec<String> = old_items.iter().map(|x| secret_encrypt_if_plain(x, key)).collect();
        if sealed_text == t && items == old_items {
            continue; // already sealed: no rewrite
        }
        tx.execute(
            "UPDATE prompt_versions SET text = ?1, variants = ?2 WHERE id = ?3",
            params![enc_row(&tx, &sealed_text), enc_row(&tx, &encode_variants(&items)), id],
        )?;
        n += 1;
    }
    tx.commit()?;
    Ok(n)
}

// Seals one prompt's versions; None when the write failed, which leaves every row in place.
pub(crate) fn seal_versions_logged(conn: &mut Connection, prompt_id: &str, key: &[u8; 32]) -> Option<usize> {
    db_seal_versions(conn, prompt_id, key)
        .map_err(|e| append_crash_log(&format!("could not seal version history of a confidential prompt: {e}")))
        .ok()
}

// A prompt can turn confidential while no session is open (an import, a sync folder, an older
// build), leaving plain version rows behind. Every unlock re-checks all of them; sealing a row
// that is already sealed is a no-op, so this is safe to repeat. Returns the number of prompts
// whose rows were processed.
pub(crate) fn seal_confidential_versions(conn: &mut Connection, prompts: &[Prompt], key: &[u8; 32]) -> usize {
    let mut n = 0;
    for p in prompts.iter().filter(|p| p.secret) {
        // Busy or a failed write says nothing about the rows: they stay for the next unlock.
        // Rows that cannot be decoded are dropped one by one inside the seal.
        if seal_versions_logged(conn, &p.id, key).is_some_and(|rows| rows > 0) {
            n += 1;
        }
    }
    n
}
