use super::*;

// ---------- Prompt commands ----------

// Async: clones one prompt that may carry a large base64 image, off the UI thread. Callers
// expect the real editable text, so a confidential entry is decrypted with the session key,
// or refused while the vault is locked rather than handing back ciphertext a save could
// then overwrite.
#[tauri::command]
pub(crate) async fn get_prompt(state: State<'_, Db>, id: String) -> Result<Option<Prompt>, String> {
    let store = lock(&state);
    let Some(p) = store.prompts.iter().find(|p| p.id == id) else {
        return Ok(None);
    };
    if !p.secret {
        return Ok(Some(window_prompt(p.clone())));
    }
    let key = secret_session_key(secret_timeout_min(&store.settings));
    let (text, variants) = reveal_secret_text(p, key.as_deref())?;
    let (notes, caption) = reveal_secret_notes_caption(p, key.as_deref())?;
    let mut plain = p.clone();
    plain.text = text;
    plain.variants = variants;
    plain.notes = notes;
    plain.caption = caption;
    Ok(Some(window_prompt(plain)))
}

// A whole prompt as a window may see it. The recognized picture text is for the library
// search only and never leaves the backend (search_image_text is the one way it is read).
pub(crate) fn window_prompt(mut p: Prompt) -> Prompt {
    p.image_text = String::new();
    p
}

// What every window hears on the prompt-updated event: the prompt as a window may see it, minus the
// picture. The event goes to every webview (main, each pill, each folder), and a PNG data URL of
// up to a few MB parsed in all of them per edit is wasted work for the ones that never draw it.
// `has_image` + `image_rev` (the rev a grid refresh reports too) tell a window whether its copy
// of the picture is stale; the one that shows it fetches it with prompt_image.
#[derive(Serialize, Clone)]
pub(crate) struct PromptUpdate {
    #[serde(flatten)]
    pub(crate) prompt: Prompt,
    pub(crate) has_image: bool,
    pub(crate) image_rev: u64,
}

pub(crate) fn update_payload(p: Prompt) -> PromptUpdate {
    let has_image = !p.image.is_empty();
    let image_rev = if has_image { crate::settings_cmds::cached_image_rev(&p.id, &p.image) } else { 0 };
    let mut prompt = window_prompt(p);
    prompt.image = String::new();
    PromptUpdate { prompt, has_image, image_rev }
}

// Async: persisting all prompts (base64 images) to SQLite must not block the UI thread.
// Every field the editor form can set arrives as its own parameter, mirroring update_prompt
// one to one.
#[allow(clippy::too_many_arguments)]
#[tauri::command]
pub(crate) async fn add_prompt(
    app: AppHandle,
    state: State<'_, Db>,
    name: String,
    text: String,
    color: String,
    image: Option<String>,
    show_image: Option<bool>,
    copy_image: Option<bool>,
    file_path: Option<String>,
    pdf_page: Option<u32>,
    icon_path: Option<String>,
    caption: Option<String>,
    caption_size: Option<u32>,
    font: Option<String>,
    font_size: Option<u32>,
    favorite: Option<bool>,
    tags: Option<Vec<String>>,
    notes: Option<String>,
    hotkey: Option<String>,
    hotkey_paste: Option<String>,
    variants: Option<Vec<String>>,
    rotate_mode: Option<String>,
    rotate_auto: Option<bool>,
    // Create the entry already confidential: sealed before its first write, so the
    // plain text never reaches the database, a backup or the Markdown sync folder.
    secret: Option<bool>,
) -> Result<Prompt, String> {
    // Text from outside (a pasted prompt, an old client) may still use the retired
    // placeholder spelling; the stored prompt never does.
    let text = unix_line_breaks(&upgrade_placeholders(&text));
    let variants = variants.map(|v| v.iter().map(|s| unix_line_breaks(&upgrade_placeholders(s))).collect::<Vec<String>>());
    // The slow steps (copying a large attachment, ffmpeg, OCR) run before the store lock is
    // taken so other windows keep working; the lock is retaken only to validate and insert.
    let (store_files, ocr_index_on, max_chars) = {
        let store = lock(&state);
        (
            store_files_enabled(&store),
            store.settings.ui_flags.get("ocrIndex").copied().unwrap_or(false),
            OCR_INDEX_MAX_CHARS,
        )
    };
    // A path naming another machine or the app's own store files is refused before any copy
    // or probe touches it (the editor's pickers never produce one).
    let store_dir = data_dir(&app);
    let own_dirs = own_storage_dirs(&app, &state);
    for p in [file_path.as_deref(), icon_path.as_deref()].into_iter().flatten() {
        if attachment_path_refused(&own_dirs, &store_dir, p) || !crate::asset_scope::source_trusted_now(&app, &state, p) {
            return Err("source-not-allowed".to_string());
        }
    }
    let mut fp = file_path.unwrap_or_default();
    let mut ip = icon_path.unwrap_or_default();
    // Before a byte is copied into the data folder: in a read-only instance the folder belongs to
    // another machine, and the save would refuse after the copy had already landed there.
    if data_dir_write_blocked(&app) {
        return Err("readonly".into());
    }
    // Copying the attachment (possibly many GB), ffmpeg and OCR run on a blocking worker, never
    // on an async one; the staged copies come back with the results and stay owned here.
    let files_dir = data_dir(&app).join("files");
    let ffmpeg = ffmpeg_search_path();
    let image_value = image.unwrap_or_default();
    let (mut staged_copies, fp, ip, (media_duration_ms, media_width, media_height, media_size_bytes), image_value, image_text) =
        tauri::async_runtime::spawn_blocking(move || {
            let mut staged_copies = StagedCopies::new();
            if store_files {
                fp = staged_copies.stage(&files_dir, &fp);
                ip = staged_copies.stage(&files_dir, &ip);
            }
            // Measured once, right here, never again on a render.
            let media_source = if !fp.is_empty() { Some(fp.as_str()) } else if !ip.is_empty() { Some(ip.as_str()) } else { None };
            let media = match media_source {
                Some(p) => probe_media_meta(ffmpeg.as_deref(), Path::new(p)),
                None => (0, 0, 0, 0),
            };
            // Read and indexed once, here: an OCR pass on every render would defeat the search index.
            let image_text = resolved_image_text(&image_value, ocr_index_on, |img| ocr_index_text(img, max_chars));
            (staged_copies, fp, ip, media, image_value, image_text)
        })
        .await
        .map_err(|e| e.to_string())?;
    let prompt = {
        let mut store = lock(&state);
        let tags = tags.unwrap_or_default();
        let tags = sanitize_tags(tags.clone(), &canonical_tags_for(&store.prompts, &tags))?;
        let notes = sanitize_notes(&notes.unwrap_or_default())?;
        // The OCR above ran against a flag snapshot: text only exists while the index is on.
        let image_text = if ocr_index_flag_on(&store) { image_text } else { String::new() };
        let variants = sanitize_variants(variants.unwrap_or_default());
        let rotate_mode = sanitize_rotate_mode(rotate_mode.unwrap_or_default(), &variants);
        let rotate_auto = sanitize_rotate_auto(rotate_auto.unwrap_or(false), &variants);
        let hotkey = hotkey.unwrap_or_default();
        // The conflict list is only read for a non-empty binding; walking every prompt for none is wasted.
        let others: Vec<&Prompt> = if hotkey.trim().is_empty() { Vec::new() } else { store.prompts.iter().collect() };
        let rec_stop_hk = active_rec_hotkey(&store.settings.rec_stop_hotkey, "recStopHotkey", &store.settings.ui_flags);
        let rec_pause_hk = active_rec_hotkey(&store.settings.rec_pause_hotkey, "recPauseHotkey", &store.settings.ui_flags);
        let voice_hk = active_voice_hotkey(&store.settings.voice_hotkey, &store.settings.ui_flags);
        let hotkey = sanitize_hotkey(&hotkey, &store.settings.hotkey, voice_hk, rec_stop_hk, rec_pause_hk, &others)?;
        let hotkey_paste = if hotkey.is_empty() {
            String::new() // no binding, no action to remember for it
        } else {
            sanitize_hotkey_mode(&hotkey_paste.unwrap_or_default())
        };
        let color = valid_tag_color(&color)?;
        let prompt = Prompt {
            id: gen_id(),
            trashed_at: 0,
            name: crate::md_sync::sync_clean_name(&name),
            text,
            color,
            image: image_value,
            show_image: show_image.unwrap_or(false),
            copy_image: copy_image.unwrap_or(false),
            file_path: fp,
            pdf_page: pdf_page.unwrap_or(0),
            icon_path: ip,
            caption: caption.unwrap_or_default(),
            caption_size: clamp_caption_size(caption_size.unwrap_or(0)),
            font: font.unwrap_or_default(),
            font_size: clamp_font_size(font_size.unwrap_or(0)),
            favorite: favorite.unwrap_or(false),
            tags,
            notes,
            hotkey,
            hotkey_paste,
            variants,
            rotate_mode,
            rotate_auto,
            media_duration_ms,
            media_width,
            media_height,
            media_size_bytes,
            image_text,
            secret: false,
        };
        let prompt = if secret == Some(true) {
            let Some(key) = secret_session_key(secret_timeout_min(&store.settings)) else {
                return Err("secret-locked".to_string());
            };
            secret_convert_prompt(&prompt, true, &key)?.unwrap_or(prompt)
        } else {
            prompt
        };
        add_placed_prompt_core(&mut store, &prompt, |st, original| {
            save_settings_and_change(&app, st, original, RowChange::Added(&prompt.id), None)
        })?;
        // After the pair landed: an early return above drops the staged copies uncommitted, which
        // removes them again.
        staged_copies.commit();
        // The same file picked again clears the mark an import left on that path.
        if crate::asset_scope::trust_picked_paths(&mut store.settings, &[prompt.file_path.as_str(), prompt.icon_path.as_str()]) {
            save_settings(&app, &store.settings);
        }
        prompt
    };
    rebuild_tray(&app);
    // Arm the new accelerator. The re-arm drops one the OS refuses, so the
    // caller is handed the stored state, not the state before arming.
    if !prompt.hotkey.is_empty() {
        rearm_hotkeys(&app);
        let store = lock(&state);
        if let Some(fresh) = store.prompts.iter().find(|p| p.id == prompt.id) {
            return Ok(window_prompt(fresh.clone()));
        }
    }
    Ok(window_prompt(prompt))
}

// Seats a new prompt in the next free cell of the active view and persists the settings row and
// the prompt rows as one unit (`save` gets the store and the settings from before the call). When
// either write fails the store is put back exactly as it was and nothing is left half-saved: no
// prompt without its cell, no cell for a prompt that is not on disk.
pub(crate) fn add_placed_prompt_core(store: &mut Store, prompt: &Prompt, save: impl FnOnce(&Store, &Settings) -> bool) -> Result<(), String> {
    let original_settings = store.settings.clone();
    // A grid folder owns its cell outside view.layouts and the renderer prefers the folder, so a
    // cell handed out without excluding folder cells saves fine and never draws.
    let folder_cells = active_view_folder_cells(&store.settings);
    let view = store.settings.active_view_mut();
    if let Some(cell) = first_free_cell_excluding(view, &folder_cells) {
        let key = grid_key(view.cols, view.rows);
        view.layouts.entry(key).or_default().insert(prompt.id.clone(), cell);
    }
    view.members.push(prompt.id.clone());
    store.prompts.push(prompt.clone());
    if !save(store, &original_settings) {
        // Reported instead of handing back an id the editor believes is saved.
        store.prompts.pop();
        store.settings = original_settings;
        return Err("save-failed".into());
    }
    Ok(())
}

// A save carries the image only when the user touched it: no field means leave the stored
// picture alone, and the editor's remove button sends an explicit empty string. Images do
// not ride along with every read of the list, so a save must not mistake "not loaded here"
// for "deleted".
pub(crate) fn merge_image(stored: &str, incoming: Option<String>) -> String {
    match incoming {
        Some(img) => img,
        None => stored.to_string(),
    }
}

// What an edit does to a prompt's text and rotation entries. `None` keeps what is
// stored, a confidential entry's ciphertext included (so it needs no key and a
// caller that never held the real text cannot wipe it); `Some` is new plain
// content, sealed here for a confidential entry and refused while it is locked.
pub(crate) fn edited_text_and_variants(
    p: &Prompt,
    text: Option<String>,
    variants: Option<Vec<String>>,
    secret_key: Option<&[u8; 32]>,
) -> Result<(String, Vec<String>), String> {
    if text.is_none() && variants.is_none() {
        return Ok((p.text.clone(), p.variants.clone()));
    }
    if !p.secret {
        return Ok((text.unwrap_or_else(|| p.text.clone()), variants.unwrap_or_else(|| p.variants.clone())));
    }
    // The editor's plain value is re-encrypted before it touches the entry; while
    // locked there is no key, so the whole save is refused rather than silently
    // discarding the real ciphertext.
    let Some(key) = secret_key else {
        return Err("secret-locked".to_string());
    };
    // The stored ciphertext must open with this key: a different vault's entry would
    // otherwise be replaced for good by whatever the editor shows.
    if reveal_secret_text(p, Some(key)).is_err() {
        return Err("secret-wrong-key".to_string());
    }
    // Every seal draws a new nonce, so an unchanged value keeps its stored ciphertext: the caller
    // tells a real change (and takes a version snapshot) by comparing what is stored.
    let seal = |plain: &str, stored: Option<&String>| match stored {
        Some(old) if secret_decrypt(old, key).is_ok_and(|opened| opened == plain) => old.clone(),
        _ => secret_encrypt(plain, key),
    };
    Ok((
        text.map_or_else(|| p.text.clone(), |t| seal(&t, Some(&p.text))),
        variants.map_or_else(|| p.variants.clone(), |v| v.iter().enumerate().map(|(i, s)| seal(s, p.variants.get(i))).collect()),
    ))
}

// Stores a sent shortcut and its paste action; true when the shortcut itself changed. Only a
// real change re-arms: every save would otherwise churn through unregister/register for nothing.
pub(crate) fn apply_hotkey_fields(p: &mut Prompt, hotkey: Option<String>, hotkey_paste: Option<String>) -> bool {
    if let Some(hp) = &hotkey_paste { p.hotkey_paste = sanitize_hotkey_mode(hp); }
    let rebind = matches!(&hotkey, Some(h) if *h != p.hotkey);
    if let Some(h) = hotkey { p.hotkey = h; }
    if p.hotkey.is_empty() { p.hotkey_paste.clear(); } // no binding, no action
    rebind
}

// Whether saving `text`/`variants` over `p` would drop content the caller never saw: what is
// stored differs both from what the caller started from and from what it saves now. A caller
// that names no starting point is not checked.
pub(crate) fn edit_conflicts(
    p: &Prompt,
    base_text: Option<&str>,
    base_variants: Option<&[String]>,
    text: Option<&str>,
    variants: Option<&[String]>,
    secret_key: Option<&[u8; 32]>,
) -> bool {
    let Some(base_text) = base_text else { return false };
    if text.is_none() && variants.is_none() {
        return false;
    }
    // A confidential entry that cannot be read is refused by the write itself.
    let Ok((stored, stored_variants)) = reveal_secret_text(p, secret_key) else { return false };
    let untouched = stored == base_text && stored_variants == base_variants.unwrap_or_default();
    let agreed = text.is_none_or(|t| t == stored) && variants.is_none_or(|v| v == stored_variants);
    !untouched && !agreed
}

// What an edit does to a prompt's notes or caption. A confidential entry keeps both sealed, and
// the window only ever holds them in the clear while the vault is open, so a write that arrives
// while it is locked (a hotkey or rotate toggle sends the window's blank copy) must not replace
// the stored value: it is kept. The same when the stored value does not open with this key.
pub(crate) fn edited_aux_field(p: &Prompt, stored: &str, incoming: Option<String>, secret_key: Option<&[u8; 32]>) -> String {
    let Some(new) = incoming else {
        return stored.to_string();
    };
    if !p.secret {
        return new;
    }
    let Some(key) = secret_key else {
        return stored.to_string();
    };
    if open_aux(stored, key).is_err() {
        return stored.to_string();
    }
    // The sealed text itself sent back (a copy of the stored row) is not sealed a second time.
    if new == stored && looks_sealed(stored) {
        return stored.to_string();
    }
    seal_aux_new(&new, key).unwrap_or_else(|_| stored.to_string())
}

// The recognized picture text of a replaced image, as the entry stores it: sealed for a
// confidential one, dropped while the vault is locked (it is only a search index and is rebuilt
// by the backfill once the vault is open).
pub(crate) fn stored_image_text(p: &Prompt, text: String, secret_key: Option<&[u8; 32]>) -> String {
    if !p.secret {
        return text;
    }
    match secret_key {
        Some(key) => seal_aux_new(&text, key).unwrap_or_default(),
        None => String::new(),
    }
}

// The one prompt as the window's list holds it (see slim_prompts): a confidential
// entry arrives decrypted while the vault is open and empty while it is locked,
// never as the sealed text the store keeps.
fn slim_one(state: &State<'_, Db>, p: &Prompt) -> SlimPrompt {
    let key = {
        let store = lock(state);
        secret_session_key(secret_timeout_min(&store.settings))
    };
    slim_prompts(std::slice::from_ref(p), key.as_deref()).remove(0)
}

// Async: same reason as add_prompt, and one parameter per editable field.
#[allow(clippy::too_many_arguments)]
#[tauri::command]
pub(crate) async fn update_prompt(
    app: AppHandle,
    state: State<'_, Db>,
    id: String,
    // Absent name, text, colour, entries or rotate mode keeps what is stored: the editor sends
    // only what was changed in it, and a write that changes one flag (a hotkey, auto-rotate)
    // cannot replace a confidential entry's real text with a cache.
    name: Option<String>,
    text: Option<String>,
    color: Option<String>,
    // Absent keeps the stored image. The editor sends it only when the picture changed, so an
    // image that never loaded cannot erase the stored one; an explicit Some("") is the
    // remove-image click.
    image: Option<String>,
    show_image: Option<bool>,
    copy_image: Option<bool>,
    file_path: Option<String>,
    pdf_page: Option<u32>,
    icon_path: Option<String>,
    caption: Option<String>,
    caption_size: Option<u32>,
    font: Option<String>,
    font_size: Option<u32>,
    favorite: Option<bool>,
    tags: Option<Vec<String>>,
    notes: Option<String>,
    hotkey: Option<String>,
    hotkey_paste: Option<String>,
    variants: Option<Vec<String>>,
    rotate_mode: Option<String>,
    rotate_auto: Option<bool>,
    // The text and entries the editor started from. When the stored ones differ from these and
    // from what is being saved, nothing is written and the call fails with "edit-conflict".
    base_text: Option<String>,
    base_variants: Option<Vec<String>>,
) -> Result<Option<SlimPrompt>, String> {
    // Upgraded before anything below (the version snapshot included) sees the text.
    let text = text.map(|t| unix_line_breaks(&upgrade_placeholders(&t)));
    let variants = variants.map(|v| sanitize_variants(v.iter().map(|s| unix_line_breaks(&upgrade_placeholders(s))).collect()));
    // Copying an attachment, probing it and OCR-ing a new picture happen before the store lock,
    // against a short snapshot of what the prompt holds. The locked section uses those results
    // only if the prompt still holds exactly that; a concurrent edit falls back to doing the
    // work inline.
    let (store_files, staged_ocr_on, staged_ocr_max, staged_cur, marked_paths) = {
        let store = lock(&state);
        let cur = store.prompts.iter().find(|p| p.id == id).map(|p| (p.image.clone(), p.file_path.clone(), p.icon_path.clone()));
        (
            store_files_enabled(&store),
            store.settings.ui_flags.get("ocrIndex").copied().unwrap_or(false),
            OCR_INDEX_MAX_CHARS,
            cur,
            store.settings.untrusted_paths.clone(),
        )
    };
    // A path naming another machine or the app's own store files is refused before any copy
    // or probe touches it (the editor's pickers never produce one). A value the prompt already
    // holds is not asked again: an unrelated edit sends the stored path back unchanged, and
    // that must not fail because the file has since moved to a place the gate refuses.
    let store_dir = data_dir(&app);
    let own_dirs = own_storage_dirs(&app, &state);
    let held_fp = staged_cur.as_ref().map(|c| c.1.as_str());
    let held_ip = staged_cur.as_ref().map(|c| c.2.as_str());
    // Per path: true = unchanged but now refused (kept as stored, never copied or probed).
    let mut keep_as_is = [false, false];
    for (i, (p, held)) in [(file_path.as_deref(), held_fp), (icon_path.as_deref(), held_ip)].into_iter().enumerate() {
        let Some(p) = p else { continue };
        if attachment_path_refused(&own_dirs, &store_dir, p) {
            if held != Some(p) {
                return Err("source-not-allowed".to_string());
            }
            keep_as_is[i] = true;
        } else if held != Some(p) && !crate::asset_scope::source_trusted_now(&app, &state, p) {
            // A new source must be an app folder or a file the user picked; the value the prompt
            // already holds is never asked again.
            return Err("source-not-allowed".to_string());
        } else if held == Some(p) && crate::asset_scope::held_untrusted(&marked_paths, p) {
            // Named by an imported or synced file and not picked since: kept as written, but an
            // unrelated edit must not copy that file into the data folder (which would make it
            // trusted) or probe it.
            keep_as_is[i] = true;
        }
    }
    // Same gate as add_prompt: nothing is copied into a folder this instance may not write to.
    if data_dir_write_blocked(&app) {
        return Err("readonly".into());
    }
    let files_dir = store_dir.join("files");
    let ffmpeg = ffmpeg_search_path();
    // The copy, the probe and the OCR read run on a blocking worker, never on an async one. What
    // the closure needs moves in as owned values and comes back with its results; the staged
    // copies return too, so they stay owned here until the save has landed.
    let (mut staged_copies, file_path, icon_path, image, staged_cur, staged_image_text, staged_media) = {
        let (ffmpeg, own_dirs, store_dir, marked_paths) = (ffmpeg.clone(), own_dirs.clone(), store_dir.clone(), marked_paths.clone());
        tauri::async_runtime::spawn_blocking(move || {
            let mut staged_copies = StagedCopies::new();
            let file_path = file_path.map(|p| if store_files && !keep_as_is[0] { staged_copies.stage(&files_dir, &p) } else { p });
            let icon_path = icon_path.map(|p| if store_files && !keep_as_is[1] { staged_copies.stage(&files_dir, &p) } else { p });
            let staged_image_text = staged_cur.as_ref().and_then(|(cur_img, _, _)| {
                image.as_deref().is_some_and(|v| v != cur_img).then(|| {
                    resolved_image_text(&merge_image(cur_img, image.clone()), staged_ocr_on, |img| ocr_index_text(img, staged_ocr_max))
                })
            });
            let staged_media = staged_cur.as_ref().and_then(|(_, cur_fp, cur_ip)| {
                let changed = file_path.as_deref().is_some_and(|v| v != cur_fp) || icon_path.as_deref().is_some_and(|v| v != cur_ip);
                if !changed {
                    return None;
                }
                let fp_now = file_path.clone().unwrap_or_else(|| cur_fp.clone());
                let ip_now = icon_path.clone().unwrap_or_else(|| cur_ip.clone());
                // A kept refused value is never probed either (a share would be contacted).
                let usable = |p: &String| {
                    !p.is_empty() && !attachment_path_refused(&own_dirs, &store_dir, p) && !crate::asset_scope::held_untrusted(&marked_paths, p)
                };
                let source = if usable(&fp_now) { Some(fp_now) } else if usable(&ip_now) { Some(ip_now) } else { None };
                Some(match source {
                    Some(mp) => probe_media_meta(ffmpeg.as_deref(), Path::new(&mp)),
                    None => (0, 0, 0, 0),
                })
            });
            (staged_copies, file_path, icon_path, image, staged_cur, staged_image_text, staged_media)
        })
        .await
        .map_err(|e| e.to_string())?
    };
    let updated = {
        let mut store = lock(&state);
        let tags = match tags {
            Some(list) => {
                let known = canonical_tags_for(&store.prompts, &list);
                Some(sanitize_tags(list, &known)?)
            }
            None => None,
        };
        let notes = match notes {
            Some(text) => Some(sanitize_notes(&text)?),
            None => None,
        };
        let hotkey = match hotkey {
            Some(raw) => {
                let others: Vec<&Prompt> = if raw.trim().is_empty() { Vec::new() } else { store.prompts.iter().filter(|p| p.id != id).collect() };
                let rec_stop_hk = active_rec_hotkey(&store.settings.rec_stop_hotkey, "recStopHotkey", &store.settings.ui_flags);
                let rec_pause_hk = active_rec_hotkey(&store.settings.rec_pause_hotkey, "recPauseHotkey", &store.settings.ui_flags);
                let voice_hk = active_voice_hotkey(&store.settings.voice_hotkey, &store.settings.ui_flags);
                Some(sanitize_hotkey(&raw, &store.settings.hotkey, voice_hk, rec_stop_hk, rec_pause_hk, &others)?)
            }
            None => None,
        };
        // Read before the mutable prompt borrow (a MutexGuard cannot be split into disjoint field
        // borrows); only run if the attachment changed.
        let ocr_index_on = store.settings.ui_flags.get("ocrIndex").copied().unwrap_or(false);
        let ocr_max_chars = OCR_INDEX_MAX_CHARS;
        // Read before the mutable prompt borrow, same reason.
        let hist_on = history_enabled(&store.settings);
        let hist_cap = history_cap(&store.settings);
        // Read before the mutable prompt borrow too: needed to re-encrypt a confidential entry's
        // edited text instead of overwriting its ciphertext.
        let secret_key = secret_session_key(secret_timeout_min(&store.settings));
        // The colour lands in a CSS property in every window: only #rrggbb (or empty) is stored.
        let color = color.as_deref().map(valid_tag_color).transpose()?;
        let found = store.prompts.iter_mut().find(|p| p.id == id);
        match found {
            Some(p) => {
                // Full pre-edit snapshot, so a failed save can roll the live entry back instead of leaving
                // unsaved changes on screen that revert on restart. Also the version-history source.
                let original = p.clone();
                // The staged results are valid only for the state they were computed against.
                let staged_valid = staged_cur.as_ref().is_some_and(|(i, f, c)| *i == p.image && *f == p.file_path && *c == p.icon_path);
                // A confidential entry's text/variants must never land in storage
                // as whatever the editor sent (see edited_text_and_variants).
                if edit_conflicts(p, base_text.as_deref(), base_variants.as_deref(), text.as_deref(), variants.as_deref(), secret_key.as_deref()) {
                    return Err("edit-conflict".into());
                }
                let (text, variants) = edited_text_and_variants(p, text, variants, secret_key.as_deref())?;
                if let Some(name) = &name { p.name = crate::md_sync::sync_clean_name(name); }
                p.text = text;
                if let Some(color) = color { p.color = color; }
                p.variants = variants;
                p.rotate_mode = sanitize_rotate_mode(rotate_mode.unwrap_or_else(|| original.rotate_mode.clone()), &p.variants);
                p.rotate_auto = sanitize_rotate_auto(rotate_auto.unwrap_or(original.rotate_auto), &p.variants);
                // Only a real change to the picture re-indexes it: cleared when the picture is gone, read
                // (while ocrIndex is on) when replaced, so an old picture's text never survives under a new
                // one. The read happened before the lock; when it no longer fits (the switch or the picture
                // changed in between) the text stays empty, since recognising here would block every
                // command that needs the store. The picture-text backfill fills it in later.
                let image_changed = image.as_deref().is_some_and(|v| v != p.image);
                p.image = merge_image(&p.image, image);
                if image_changed {
                    let fresh = match &staged_image_text {
                        Some(t) if staged_valid && staged_ocr_on == ocr_index_on && staged_ocr_max == ocr_max_chars => t.clone(),
                        _ => String::new(),
                    };
                    p.image_text = stored_image_text(p, fresh, secret_key.as_deref());
                }
                if let Some(si) = show_image { p.show_image = si; }
                if let Some(ci) = copy_image { p.copy_image = ci; }
                // A real change to either path re-measures the attachment; a save that never touched it
                // must not re-run ffmpeg on every save.
                let attachment_changed = file_path.as_deref().is_some_and(|v| v != p.file_path)
                    || icon_path.as_deref().is_some_and(|v| v != p.icon_path);
                if let Some(fp) = file_path { p.file_path = fp; }
                if let Some(pp) = pdf_page { p.pdf_page = pp; }
                if let Some(ip) = icon_path { p.icon_path = ip; }
                if attachment_changed {
                    let (d, w, h, sz) = match staged_media {
                        Some(m) if staged_valid => m,
                        // Stays under the lock: the attachment changed between staging and here, a
                        // rare race where a re-probe off the lock plus a retry loop is not worth it.
                        _ => {
                            let open = |v: &str| {
                                !v.is_empty() && !attachment_path_refused(&own_dirs, &store_dir, v) && !crate::asset_scope::held_untrusted(&marked_paths, v)
                            };
                            let media_source = if open(&p.file_path) { Some(p.file_path.as_str()) } else if open(&p.icon_path) { Some(p.icon_path.as_str()) } else { None };
                            match media_source {
                                Some(mp) => probe_media_meta(ffmpeg.as_deref(), Path::new(mp)),
                                None => (0, 0, 0, 0),
                            }
                        }
                    };
                    p.media_duration_ms = d;
                    p.media_width = w;
                    p.media_height = h;
                    p.media_size_bytes = sz;
                }
                p.caption = edited_aux_field(p, &original.caption, caption, secret_key.as_deref());
                if let Some(cs) = caption_size { p.caption_size = clamp_caption_size(cs); }
                if let Some(f) = font { p.font = canonical_font(&f); }
                if let Some(fs) = font_size {
                    p.font_size = clamp_font_size(fs);
                }
                if let Some(fav) = favorite { p.favorite = fav; }
                if let Some(t) = tags { p.tags = t; }
                p.notes = edited_aux_field(p, &original.notes, notes, secret_key.as_deref());
                let rebind = apply_hotkey_fields(p, hotkey, hotkey_paste);
                let clone = p.clone();
                // Nothing reached the database - restore the pre-edit
                // snapshot instead of handing back an id the editor will believe is
                // safely saved.
                // The pre-edit name/text/variants are snapshotted in the transaction of the saved
                // row, so the snapshot lands with the edit or not at all: inserting earlier left a
                // version row for an edit that never happened when the save failed, and could push
                // real history past hist_cap. Entries are content, so editing only entry 2 of a
                // rotating prompt still gets a row. rotate_mode is excluded (order/random is a setting).
                let snapshot = hist_on && (original.name != clone.name || original.text != clone.text || original.variants != clone.variants);
                let add_version = |conn: &Connection| {
                    if let Err(e) = db_add_version(conn, &id, now_secs(), &original.name, &original.text, &original.variants, hist_cap) {
                        // A failure loses one version snapshot, not the saved edit; logged so a
                        // missing restore point is traceable.
                        append_crash_log(&format!("version history insert failed for prompt {id}: {e}"));
                    }
                };
                let saved = if snapshot {
                    save_prompt_change_also(&app, &store, RowChange::Edited(&id), &add_version)
                } else {
                    save_prompt_change(&app, &store, RowChange::Edited(&id))
                };
                if !saved {
                    if let Some(slot) = store.prompts.iter_mut().find(|x| x.id == id) {
                        *slot = original;
                    }
                    return Err("save-failed".into());
                }
                staged_copies.commit();
                // A file the user picked again is theirs now: the mark an import left on its path goes.
                if crate::asset_scope::trust_picked_paths(&mut store.settings, &[clone.file_path.as_str(), clone.icon_path.as_str()]) {
                    save_settings(&app, &store.settings);
                }
                // Sweep the old attachment only once the new reference is durably saved, or a failed save
                // leaves the DB pointing at a deleted file. Only the cheap in-memory part runs under the
                // lock; a save that touched neither attachment nor picture skips the directory scan.
                let orphan_scan = (attachment_changed || image_changed)
                    .then(|| orphan_cleanup_enabled(&store).then(|| orphan_referenced_set(&store)))
                    .flatten();
                let pill_box = pill_box_of(&store.settings, &clone);
                Some((clone, pill_box, rebind, orphan_scan))
            }
            None => None,
        }
    };
    let (updated, pill_box, rebind, orphan_scan) = match updated {
        Some((p, s, r, o)) => (Some(p), s, r, o),
        None => (None, (0.0, 0.0), false, None),
    };
    // The actual filesystem sweep, deferred until the store lock (dropped
    // when the block above ended) is no longer held.
    if let Some(referenced) = orphan_scan {
        sweep_orphan_files(&app, &referenced);
    }
    // Re-arm outside the lock, then hand back what is actually stored: the re-arm
    // clears an accelerator the OS refused.
    let updated = match updated {
        Some(p) if rebind => {
            rearm_hotkeys(&app);
            let store = lock(&state);
            Some(store.prompts.iter().find(|x| x.id == p.id).cloned().unwrap_or(p))
        }
        other => other,
    };
    let slim = updated.as_ref().map(|p| slim_one(&state, p));
    if let Some(p) = &updated {
        let _ = app.emit("prompt-updated", update_payload(p.clone()));
        rebuild_tray(&app); // A rename shows up in the tray entries
        // An open pill switches between text pill and image box live.
        if let Some(win) = app.get_webview_window(&flabel(&p.id)) {
            let (w, h) = pill_box;
            let _ = win.set_size(tauri::LogicalSize::new(w, h));
        }
    }
    Ok(slim)
}
