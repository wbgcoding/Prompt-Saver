use super::*;

// What an import would do, without touching the store. The file is picked here and its
// path travels back so the confirm step (import_prompts) re-reads the same file without a
// second dialog. `hash` lets the confirm step detect the file changing under the preview
// instead of importing something the user never saw.
#[derive(Serialize)]
pub(crate) struct ImportPreviewItem {
    pub(crate) name: String,
    pub(crate) duplicate: bool,
}
#[derive(Serialize)]
pub(crate) struct ImportPreview {
    pub(crate) path: String,
    pub(crate) hash: String,
    pub(crate) items: Vec<ImportPreviewItem>,
}
#[tauri::command]
pub(crate) async fn preview_import(app: AppHandle, state: State<'_, Db>) -> Result<ImportPreview, String> {
    let dialog_app = app.clone();
    let file = tauri::async_runtime::spawn_blocking(move || {
        crate::floating::on_dialog_thread(move || {
        file_dialog(&dialog_app).add_filter(title_case(brand::ITEM_PLURAL), &["csv", "txt", "json"]).pick_file()
        })
        .flatten()
    })
    .await
    .map_err(|e| e.to_string())?;
    let Some(path) = file else {
        return Err("canceled".to_string());
    };
    // The pick is the user's consent to read this file: the confirm step spends it, so it
    // cannot be pointed at a file nobody picked (a share included).
    grant_picked_dir(&path, "importFile");
    let bytes = read_file_capped(&path, MAX_IMPORT_BYTES)?;
    let hash = import_file_hash(&bytes);
    let data = parse_import_bytes(&bytes, &path)?;
    let store = lock(&state);
    let mut seen: std::collections::HashSet<String> = stored_sigs(&store.prompts);
    let items = data
        .prompts
        .into_iter()
        .map(|item| {
            let dup = !seen.insert(imported_sig(&item));
            ImportPreviewItem { name: item.name, duplicate: dup }
        })
        .collect();
    Ok(ImportPreview { path: path.to_string_lossy().to_string(), hash, items })
}

// A foreign file is an entry point like any other, but one bad tag must not cost the entry
// its other tags: invalid names are dropped one by one.
pub(crate) fn lenient_import_tags(raw: Vec<String>, known: &HashMap<String, String>) -> Vec<String> {
    let mut seen = std::collections::HashSet::new();
    let valid: Vec<String> = raw
        .into_iter()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty() && s.chars().count() <= MAX_TAG_LEN && tag_chars_ok(s))
        .filter(|s| seen.insert(tag_key(s)))
        .take(MAX_TAGS_PER_PROMPT)
        .collect();
    sanitize_tags(valid, known).unwrap_or_default()
}

// An over-long note is cut at the limit (on a character boundary) rather than
// dropped whole.
pub(crate) fn lenient_import_note(raw: &str) -> String {
    sanitize_notes(raw).unwrap_or_else(|_| {
        let text = raw.replace("\r\n", "\n").replace('\r', "\n");
        text.trim().chars().take(MAX_NOTES_LEN).collect()
    })
}

// Clears every network path an imported row carries; the row itself stays.
// Returns how many links were cut: every import (backup, JSON, CSV, text) reports that count.
pub(crate) fn clear_network_paths(p: &mut Prompt) -> usize {
    let mut n = 0;
    for f in [&mut p.file_path, &mut p.icon_path, &mut p.image] {
        if is_network_path(f) {
            f.clear();
            n += 1;
        }
    }
    n
}

// The signatures of the prompts already here. A confidential one also counts without its picture:
// its own JSON export leaves the picture out.
fn stored_sigs(prompts: &[Prompt]) -> std::collections::HashSet<String> {
    let sig = |p: &Prompt, image: &str| import_sig(&p.name, &p.text, &p.file_path, image, p.copy_image, &p.variants);
    let bare = prompts.iter().filter(|p| p.secret && !p.image.is_empty()).map(|p| sig(p, ""));
    prompts.iter().map(|p| sig(p, &p.image)).chain(bare).collect()
}

// The dedup signature of a parsed item as it will be stored: the cleaned one-line name, a
// network link already cut and the variants sanitized. Built from the raw values, a re-import of
// the same file would never match the rows the first import stored.
pub(crate) fn imported_sig(item: &ImportedPrompt) -> String {
    let local = |f: &str| if is_network_path(f) { String::new() } else { f.to_string() };
    let variants = sanitize_variants(item.variants.clone());
    import_sig(&crate::md_sync::sync_clean_name(&item.name), &item.text, &local(&item.file_path), &local(&item.image), item.copy_image, &variants)
}

// How many links clear_network_paths would cut from these rows.
pub(crate) fn count_network_links(prompts: &[Prompt]) -> usize {
    prompts
        .iter()
        .map(|p| [&p.file_path, &p.icon_path, &p.image].into_iter().filter(|f| is_network_path(f)).count())
        .sum()
}

// Shared by import_prompts, import_folder_files and the command line import: builds a real
// Prompt for each parsed item and appends it, skipping an exact duplicate of one already present
// so the original is kept. A malformed tag or note on one item never aborts the whole batch.
// A file or icon path the file names stays as written, but one this machine does not already
// trust (not held by the store before, not inside one of `roots`) is marked untrusted in the
// settings: the caller saves them whenever `untrusted_paths` differs from before the call.
pub(crate) fn append_imported_prompts(store: &mut Store, items: Vec<ImportedPrompt>, roots: &[PathBuf]) -> usize {
    append_imported_counted(store, items, roots).count
}

// What a prompt-file import did: the prompts it added and the links to files on other machines
// it cut from them (a backup restore reports the same count). The page reads both fields.
#[derive(Serialize, Default, Debug, PartialEq)]
pub(crate) struct ImportOutcome {
    pub(crate) count: usize,
    pub(crate) network_links_removed: usize,
}

pub(crate) fn append_imported_counted(store: &mut Store, items: Vec<ImportedPrompt>, roots: &[PathBuf]) -> ImportOutcome {
    let pre_import = crate::asset_scope::trusted_stored_keys(store);
    let first_new = store.prompts.len();
    let counts = append_imported_rows(store, items);
    let ids: Vec<String> = store.prompts[first_new..].iter().map(|p| p.id.clone()).collect();
    crate::asset_scope::distrust_foreign_paths(store, &ids, &pre_import, roots);
    counts
}

// `append_imported_counted` for a caller that resolved the paths before taking the store lock:
// `trusted` holds the file and icon paths of `items` that passed the trust check, and every other
// non-empty path is marked untrusted. Touches no file.
pub(crate) fn append_imported_counted_with(store: &mut Store, items: Vec<ImportedPrompt>, trusted: &std::collections::HashSet<String>) -> ImportOutcome {
    let first_new = store.prompts.len();
    let counts = append_imported_rows(store, items);
    let ids: Vec<String> = store.prompts[first_new..].iter().map(|p| p.id.clone()).collect();
    crate::asset_scope::distrust_foreign_paths_by(store, &ids, &|raw| trusted.contains(raw));
    counts
}

pub(super) fn append_imported_rows(store: &mut Store, items: Vec<ImportedPrompt>) -> ImportOutcome {
    let mut seen: std::collections::HashSet<String> = stored_sigs(&store.prompts);
    let mut count = 0usize;
    let mut removed = 0usize;
    // Grows while importing so tags introduced by the file itself also settle on one casing.
    let mut known = canonical_tags(&store.prompts);
    for item in items {
        if !seen.insert(imported_sig(&item)) {
            continue; // duplicate of an existing (or earlier imported) prompt
        }
        let tags = lenient_import_tags(item.tags, &known);
        for t in &tags {
            known.entry(tag_key(t)).or_insert_with(|| t.clone());
        }
        // The same soft-editor-limit / hard-backend-floor split every other
        // entry point into a rotating prompt already goes through.
        let variants = sanitize_variants(item.variants.iter().map(|v| unix_line_breaks(v)).collect());
        let rotate_mode = sanitize_rotate_mode(item.rotate_mode, &variants);
        // A JSON file keeps an entry confidential when its text and every
        // variant are still sealed; anything else arrives as a plain entry.
        let secret = item.secret && looks_sealed(&item.text) && variants.iter().all(|v| looks_sealed(v));
        let prompt = Prompt {
            id: gen_id(),
            trashed_at: 0,
            // Trimmed and one line, as on every in-app save, so a later sync round trip finds
            // the name its file carries.
            name: crate::md_sync::sync_clean_name(&item.name),
            text: unix_line_breaks(&item.text),
            // A colour from a file is held to the same #rrggbb-or-empty rule as an editor save,
            // or every later edit of the prompt would be refused.
            color: crate::views::valid_tag_color(&item.color).unwrap_or_default(),
            image: item.image,
            show_image: item.show_image,
            copy_image: item.copy_image,
            file_path: item.file_path,
            pdf_page: item.pdf_page,
            icon_path: item.icon_path,
            caption: md_escape_line(&item.caption),
            caption_size: clamp_caption_size(item.caption_size),
            font: canonical_font(&item.font),
            font_size: clamp_font_size(item.font_size),
            // Only ever true for a JSON import: CSV/TXT never carry it.
            favorite: item.favorite,
            tags,
            // A note from a foreign file must not abort the import either. A sealed note of a
            // confidential entry is kept byte for byte: cutting it at the note limit would
            // make it unreadable for good.
            notes: if secret && looks_sealed(&item.notes) { item.notes } else { lenient_import_note(&item.notes) },
            // A CSV/TXT file carries prompt content, never machine-local bindings (hotkeys, or the
            // paste choice that belongs to one).
            hotkey: String::new(),
            hotkey_paste: String::new(),
            variants,
            rotate_mode,
            // A CSV/TXT file never carries the auto-session state either: it is a
            // per-machine live behaviour, not portable prompt content.
            rotate_auto: false,
            // Not measured here: an imported attachment path is often not reachable yet (different
            // machine). The library backfill measures it when the row is first shown.
            media_duration_ms: 0,
            media_width: 0,
            media_height: 0,
            media_size_bytes: 0,
            // Never exported, so never imported; the OCR backfill picks up any picture this entry
            // carries.
            image_text: String::new(),
            secret,
        };
        let mut prompt = prompt;
        removed += clear_network_paths(&mut prompt);
        store.prompts.push(prompt);
        count += 1;
    }
    ImportOutcome { count, network_links_removed: removed }
}

// Persists an import that appended prompts after `before_len`: the settings first when the
// untrusted marks changed, then the prompts. Whatever fails, the appended tail and the marks go
// back to what they were and false is returned.
pub(super) fn save_imported(app: &AppHandle, store: &mut Store, before_len: usize, marks_before: std::collections::BTreeSet<String>) -> bool {
    let marks_changed = store.settings.untrusted_paths != marks_before;
    let settings_ok = !marks_changed || save_settings_paired(app, &store.settings);
    if settings_ok && save_prompts(app, store) {
        return true;
    }
    store.prompts.truncate(before_len);
    if marks_changed {
        store.settings.untrusted_paths = marks_before;
        // The marks already written stay as a harmless superset until the next prune.
    }
    false
}

// Spends the grant preview_import recorded for this file. Decided before the path is opened,
// so a renderer-made path (a UNC spelling included) never reaches the file system; the error
// is the one a changed file gets, which the page already words.
pub(crate) fn take_import_file_grant(path: &std::path::Path) -> Result<(), String> {
    if consume_granted_dir(path, "importFile") {
        Ok(())
    } else {
        Err("import-changed".to_string())
    }
}

// Async: parsing + persisting stays off the UI thread. `path` comes from a prior
// preview_import call, never a fresh dialog, so confirming cannot import a different file.
// `hash` is that preview's digest of the file; a mismatch means it changed after the
// preview and the import is refused.
#[tauri::command]
pub(crate) async fn import_prompts(app: AppHandle, state: State<'_, Db>, path: String, hash: String) -> Result<ImportOutcome, String> {
    take_import_file_grant(std::path::Path::new(&path))?;
    let bytes = read_file_capped(std::path::Path::new(&path), MAX_IMPORT_BYTES)?;
    if import_file_hash(&bytes) != hash {
        return Err("import-changed".to_string());
    }
    let data = parse_import_bytes(&bytes, std::path::Path::new(&path))?;

    // The trust check resolves every attachment path on disk, which can block on a slow share or
    // a sleeping drive: it runs before the store lock is taken, on what the store holds now.
    let (roots, pre_import) = {
        let store = lock(&state);
        (crate::asset_scope::attachment_source_roots(&app, &store.settings), crate::asset_scope::trusted_stored_keys(&store))
    };
    let paths: Vec<String> = data.prompts.iter().flat_map(|p| [p.file_path.clone(), p.icon_path.clone()]).collect();
    let trusted = tauri::async_runtime::spawn_blocking(move || {
        crate::asset_scope::imported_trusted_set(paths.iter().map(String::as_str), &roots, &pre_import)
    })
    .await
    .map_err(|e| e.to_string())?;

    // Prompts-only import: settings, views and layout are never touched, even if an older
    // export still carries those blocks (parsed but ignored).
    let mut store = lock(&state);
    let before_len = store.prompts.len(); // everything imported is appended after this
    let marks_before = store.settings.untrusted_paths.clone();
    let outcome = append_imported_counted_with(&mut store, data.prompts, &trusted);
    // A failed save must not report N prompts imported for a write that never
    // reached disk: an appended tail is trivial to roll back exactly. The marks go first, so a
    // restart can never find an imported path without its mark.
    if !save_imported(&app, &mut store, before_len, marks_before) {
        return Err(save_refusal(&store));
    }
    let settings = store.settings.clone();
    drop(store);
    push_theme(&app, &settings);
    rebuild_tray(&app);
    Ok(outcome)
}
