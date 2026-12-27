use super::*;

pub(crate) fn versions_of(conn: &Connection, prompt_id: &str) -> Result<Vec<PromptVersion>, String> {
    // The list reader drops a failed query, which would read as "no versions": asked first, so the
    // history panel can say why instead.
    conn.query_row("SELECT COUNT(*) FROM prompt_versions WHERE prompt_id = ?1", [prompt_id], |r| r.get::<_, i64>(0))
        .map_err(|e| e.to_string())?;
    Ok(db_list_versions(conn, prompt_id))
}

// List a prompt's version snapshots (newest first).
#[tauri::command]
pub(crate) async fn list_versions(app: AppHandle, state: State<'_, Db>, prompt_id: String) -> Result<Vec<PromptVersion>, String> {
    // Snapshots taken while the entry was confidential hold ciphertext and stay that way after
    // it is made plain. The history panel shows and restores plain text, so every sealed one is
    // opened here, or refused while the vault is locked.
    let (key, secret) = {
        let store = lock(&state);
        let secret = store.prompts.iter().find(|p| p.id == prompt_id).is_some_and(|p| p.secret);
        (secret_session_key(secret_timeout_min(&store.settings)), secret)
    };
    if secret && key.is_none() {
        return Err("secret-locked".to_string());
    }
    let list = versions_of(&db_conn(&app).ok_or("db unavailable")?, &prompt_id)?;
    let mut opened = Vec::with_capacity(list.len());
    for mut v in list {
        match open_snapshot(&v.text, &v.variants, key.as_deref()) {
            Ok((text, variants)) => {
                (v.text, v.variants) = (text, variants);
                opened.push(v);
            }
            // A snapshot sealed under another vault's key cannot be shown; it must not take the
            // whole history down with it.
            Err(e) if e == "secret-wrong-key" => {}
            Err(e) => return Err(e),
        }
    }
    Ok(opened)
}

// The library's "last edited" sort mode. A prompt missing from the map has
// never had a version row (see db_last_edited): the frontend sorts those last.
#[tauri::command]
pub(crate) async fn last_edited_map(app: AppHandle) -> Result<std::collections::HashMap<String, u64>, String> {
    Ok(db_conn(&app).map(|c| db_last_edited(&c)).unwrap_or_default())
}

// Removes the newest version row of a prompt: the undo snapshot a restore took before its
// save failed.
pub(crate) fn db_drop_latest_version(conn: &Connection, prompt_id: &str) {
    if let Err(e) = conn.execute(
        "DELETE FROM prompt_versions WHERE id = (SELECT MAX(id) FROM prompt_versions WHERE prompt_id = ?1)",
        params![prompt_id],
    ) {
        append_crash_log(&format!("could not drop the undo snapshot of prompt {prompt_id}: {e}"));
    }
}

// Restore a snapshot. The current state is snapshotted first, so a restore is
// itself undoable and nothing is ever lost.
#[tauri::command]
pub(crate) async fn restore_version(app: AppHandle, state: State<'_, Db>, version_id: i64) -> Result<Option<Prompt>, String> {
    // Refused before the undo snapshot below is written into a folder another machine owns.
    if data_dir_write_blocked(&app) {
        return Err("readonly".into());
    }
    let restored = {
        let mut store = lock(&state);
        let record = match db_conn(&app).and_then(|c| db_get_version(&c, version_id)) {
            Some(r) => r,
            None => return Ok(None),
        };
        let (pid, name, text, variants) = record;
        let cap = history_cap(&store.settings);
        // Same "read before the mutable prompt borrow" rule as update_prompt.
        let secret_key = secret_session_key(secret_timeout_min(&store.settings));
        // Plain from here on: a sealed snapshot is opened (or refused while locked)
        // whatever the entry's flag says now, so ciphertext can never be written
        // into an entry that is not confidential.
        let (text, variants) = open_snapshot(&text, &variants, secret_key.as_deref())?;
        if let Some(p) = store.prompts.iter_mut().find(|p| p.id == pid) {
            let original = p.clone();
            // A locked vault refuses before anything is written, so no snapshot row exists for a
            // restore that never happens.
            if p.secret && secret_key.is_none() {
                return Err("secret-locked".to_string());
            }
            // The undo snapshot of the current state must itself succeed before overwriting it, or a
            // restore could not be undone and "nothing is ever lost" would break. Inserted without
            // trimming: the history is cut to its cap only once the restore has saved, so a failed
            // one never evicts a real version.
            let snapshot_ok = db_conn_write(&app)
                .map(|c| db_insert_version(&c, &pid, now_secs(), &p.name, &p.text, &p.variants).is_ok())
                .unwrap_or(false);
            if !snapshot_ok {
                return Err("snapshot-failed".into());
            }
            // A snapshot from before the entry became confidential holds plain text; a later one holds
            // ciphertext readable with the current vault key. The entry stays confidential after a
            // restore, so plain text is encrypted here and ciphertext is kept as is.
            let (text, variants) = if p.secret {
                let Some(key) = secret_key.as_deref() else {
                    return Err("secret-locked".to_string());
                };
                let variants = variants.iter().map(|v| secret_encrypt_if_plain(v, key)).collect();
                (secret_encrypt_if_plain(&text, key), variants)
            } else {
                (text, variants)
            };
            p.name = crate::md_sync::sync_clean_name(&name);
            p.text = text;
            // Re-validate the restored list anyway (a version predating MAX_ROTATE_VARIANTS must not
            // slip a too-long list past the shared floor).
            p.variants = sanitize_variants(variants);
            // A restore landing on zero entries must not leave "random" mode on an empty list.
            p.rotate_mode = sanitize_rotate_mode(p.rotate_mode.clone(), &p.variants);
            p.rotate_auto = sanitize_rotate_auto(p.rotate_auto, &p.variants);
            // What the stored entry holds (sealed for a confidential one) is what the
            // windows are told; only the caller of this command gets the opened copy.
            let stored = p.clone();
            let clone = opened_copy(&stored, secret_key.as_deref());
            // A failed save rolls the live entry back, as in update_prompt, or the UI shows a restored
            // prompt that reverts on the next launch.
            if !save_prompts(&app, &store) {
                if let Some(slot) = store.prompts.iter_mut().find(|x| x.id == pid) {
                    *slot = original;
                }
                // The restore did not happen: take its untrimmed undo snapshot back out, so the
                // history is exactly as it was.
                if let Some(c) = db_conn(&app) {
                    db_drop_latest_version(&c, &pid);
                }
                return Err(save_refusal(&store));
            }
            if let Some(c) = db_conn(&app) {
                let _ = db_trim_versions(&c, &pid, cap);
            }
            Some((clone, stored))
        } else {
            None
        }
    };
    if let Some((_, stored)) = &restored {
        let _ = app.emit("prompt-updated", update_payload(stored.clone()));
        rebuild_tray(&app);
    }
    Ok(restored.map(|(opened, _)| window_prompt(opened)))
}

// The copy of a restored prompt its caller gets: the editor and the tiles show and re-save plain
// text, so everything a confidential entry keeps sealed is opened. The stored prompt keeps its
// ciphertext.
pub(crate) fn opened_copy(stored: &Prompt, key: Option<&[u8; 32]>) -> Prompt {
    let mut copy = stored.clone();
    let Some(key) = key.filter(|_| stored.secret) else {
        return copy;
    };
    // Text and variants were sealed with this key a moment ago, so they open; the fallback only
    // keeps the type honest. Notes or a caption this key does not open stay blank, never
    // ciphertext: a save keeps the stored value of a field it cannot open.
    copy.text = reveal_if_sealed(&stored.text, key).unwrap_or_else(|_| stored.text.clone());
    copy.variants = stored.variants.iter().map(|v| reveal_if_sealed(v, key).unwrap_or_else(|_| v.clone())).collect();
    copy.notes = open_aux(&stored.notes, key).unwrap_or_default();
    copy.caption = open_aux(&stored.caption, key).unwrap_or_default();
    copy
}

// The prompt "restore as new" builds from a version snapshot. Name and text/variants come
// from the version; colour, image and tags from the current prompt, since prompt_versions
// never stored them. Everything else starts fresh as for any new entry.
pub(crate) fn build_restored_prompt(source: &Prompt, version_name: &str, version_text: String, version_variants: Vec<String>, suffix: &str) -> Prompt {
    let variants = sanitize_variants(version_variants.iter().map(|s| upgrade_placeholders(s)).collect());
    let rotate_mode = sanitize_rotate_mode(String::new(), &variants);
    let name = if suffix.is_empty() { version_name.to_string() } else { format!("{version_name} {suffix}") };
    let name = crate::md_sync::sync_clean_name(&name);
    Prompt {
        id: gen_id(),
        trashed_at: 0,
        name,
        text: upgrade_placeholders(&version_text),
        color: source.color.clone(),
        image: source.image.clone(),
        show_image: source.show_image,
        copy_image: source.copy_image,
        file_path: String::new(),
        pdf_page: 0,
        icon_path: String::new(),
        caption: String::new(),
        caption_size: 0,
        font: String::new(),
        font_size: 0,
        favorite: false,
        tags: source.tags.clone(),
        notes: String::new(),
        hotkey: String::new(),
        hotkey_paste: String::new(),
        variants,
        rotate_mode,
        rotate_auto: false,
        // No attachment is carried over either (file_path/icon_path above), so
        // there is nothing for any of these to describe.
        media_duration_ms: 0,
        media_width: 0,
        media_height: 0,
        media_size_bytes: 0,
        image_text: String::new(),
        // Starts non-confidential; restore_version_as_new seals the copy and marks it
        // confidential when its source is, once the snapshot is open as plain text.
        secret: false,
    }
}

// A copy restored from a confidential entry is confidential too: its (plain) text and
// entries are sealed with the vault key before it is stored.
pub(crate) fn seal_restored_prompt(prompt: &mut Prompt, key: &[u8; 32]) {
    prompt.secret = true;
    prompt.text = secret_encrypt(&prompt.text, key);
    prompt.variants = prompt.variants.iter().map(|v| secret_encrypt(v, key)).collect();
}

// Keeps a version snapshot and the current entry: unlike restore_version this adds a new
// entry so the two can be compared side by side. One backend command (not a form the
// frontend prefills), reusing add_prompt's grid-placement path and firing no event
// add_prompt would not.
#[tauri::command]
pub(crate) async fn restore_version_as_new(app: AppHandle, state: State<'_, Db>, version_id: i64, suffix: String) -> Result<Option<Prompt>, String> {
    let created = {
        let mut store = lock(&state);
        let record = match db_conn(&app).and_then(|c| db_get_version(&c, version_id)) {
            Some(r) => r,
            None => return Ok(None),
        };
        let (pid, name, text, variants) = record;
        let Some(source) = store.prompts.iter().find(|p| p.id == pid).cloned() else {
            return Ok(None);
        };
        // A snapshot of a confidential entry may hold ciphertext. It is opened with the
        // session key (refused while locked) and the copy stays confidential, sealed again,
        // so the text never lands in a plain-looking entry.
        let key = secret_session_key(secret_timeout_min(&store.settings));
        if source.secret && key.is_none() {
            return Err("secret-locked".to_string());
        }
        let (text, variants) = open_snapshot(&text, &variants, key.as_deref())?;
        let mut prompt = build_restored_prompt(&source, &name, text, variants, &suffix);
        if source.secret {
            if let Some(k) = key {
                seal_restored_prompt(&mut prompt, &k);
            }
        }
        // Same placement as add_prompt: next free cell of the active view, normally the view whose
        // history was open.
        add_placed_prompt_core(&mut store, &prompt, |st, original| {
            save_settings_then_rows(&app, st, original, |s| save_prompts(&app, s))
        })?;
        prompt
    };
    rebuild_tray(&app);
    Ok(Some(created))
}
