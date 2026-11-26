use super::*;

// ---- Import from a folder of .md/.txt files ----
// Read-only: nothing here moves or deletes a source file. `importFolderDepth` (ui_values,
// 1-5, default 3) counts the picked folder as depth 1, so 1 means this folder only; a
// subfolder past the limit is left out entirely, never partially. A file past
// `importFolderMax` (ui_values, default 500) stops the scan rather than filtering
// afterwards, so nothing skipped this way could later be picked by name and still get in.
pub(crate) const IMPORT_FOLDER_EXTS: [&str; 2] = ["md", "txt"];
// A file bigger than this is almost certainly not a hand-written note; treated
// the same as an unreadable one (grayed out with a reason, never imported).
pub(crate) const MAX_IMPORT_FOLDER_FILE_BYTES: u64 = 2 * 1024 * 1024;
// The first line becomes the standalone note only while it stays this short --
// past this length it clearly already IS the body, not a one-line summary.
pub(crate) const IMPORT_FOLDER_NOTE_MAX_CHARS: usize = 120;

pub(crate) fn import_folder_depth_setting(store: &Store) -> u32 {
    ui_value(&store.settings, "importFolderDepth") as u32
}

pub(crate) fn import_folder_max_setting(store: &Store) -> usize {
    ui_value(&store.settings, "importFolderMax") as usize
}

pub(crate) fn has_import_folder_ext(path: &Path) -> bool {
    path.extension()
        .map(|e| IMPORT_FOLDER_EXTS.contains(&e.to_string_lossy().to_lowercase().as_str()))
        .unwrap_or(false)
}

pub(crate) fn is_import_folder_file(path: &Path) -> bool {
    path.is_file() && has_import_folder_ext(path)
}

// One file the scan found, already saying whether it can be imported and why not; the same
// read measures its size, so preview and confirm cannot disagree.
#[derive(Serialize, Clone)]
pub(crate) struct FolderImportEntry {
    pub(crate) rel_path: String,
    pub(crate) name: String,
    pub(crate) tags: Vec<String>,
    pub(crate) size: u64,
    pub(crate) readable: bool,
    pub(crate) skip_reason: String,
}

#[derive(Serialize)]
pub(crate) struct FolderImportPreview {
    pub(crate) dir: String,
    pub(crate) items: Vec<FolderImportEntry>,
    pub(crate) truncated: bool,
}

// Depth-first and alphabetical so a folder always previews in the same order. `depth`
// counts `dir` itself as 0; recursion into a child happens only while the child's own depth
// fits inside `max_depth`, so a folder past the limit contributes no file at all.
pub(crate) fn walk_import_folder(dir: &Path, depth: u32, max_depth: u32, max_files: usize, out: &mut Vec<PathBuf>) {
    if out.len() >= max_files {
        return;
    }
    let Ok(read) = fs::read_dir(dir) else { return };
    let mut entries: Vec<_> = read.flatten().collect();
    entries.sort_by_key(|e| e.file_name());
    for entry in entries {
        if out.len() >= max_files {
            return;
        }
        let path = entry.path();
        if path.is_dir() {
            if depth + 1 >= max_depth {
                continue; // too deep -- left out whole, not just truncated
            }
            walk_import_folder(&path, depth + 1, max_depth, max_files, out);
        } else if is_import_folder_file(&path) {
            out.push(path);
        }
    }
}

// One tag per subfolder level between `base` and the file, in order --
// `base` itself never becomes a tag.
pub(crate) fn import_folder_tags(base: &Path, path: &Path) -> Vec<String> {
    path.parent()
        .and_then(|p| p.strip_prefix(base).ok())
        .map(|rel| rel.components().filter_map(|c| c.as_os_str().to_str()).map(|s| s.to_string()).collect())
        .unwrap_or_default()
}

pub(crate) fn import_folder_rel_path(base: &Path, path: &Path) -> String {
    path.strip_prefix(base).unwrap_or(path).to_string_lossy().replace('\\', "/")
}

// The first line becomes the standalone note when it is short and something follows; the
// rest is the prompt text. A long first line, or a file with nothing after it, stays the
// whole text with no note.
pub(crate) fn split_folder_note(content: &str) -> (String, String) {
    let content = content.replace("\r\n", "\n");
    let mut lines = content.splitn(2, '\n');
    let first = lines.next().unwrap_or("");
    let rest = lines.next();
    match rest {
        Some(rest) if !rest.trim().is_empty() && first.chars().count() <= IMPORT_FOLDER_NOTE_MAX_CHARS => {
            (rest.to_string(), first.trim().to_string())
        }
        _ => (content, String::new()),
    }
}

// Checks readability the way the confirm step will read the file (size cap, then UTF-8), so
// a file shown as importable can never turn out unreadable at confirm time on an unchanged
// disk.
pub(crate) fn read_import_folder_file(path: &Path) -> Result<String, &'static str> {
    use std::io::Read;
    // One open and one read, one byte past the cap: no separate stat, and a file that grew since
    // the scan is still held to the cap.
    let file = fs::File::open(path).map_err(|_| "read-error")?;
    let mut bytes = Vec::new();
    file.take(MAX_IMPORT_FOLDER_FILE_BYTES + 1).read_to_end(&mut bytes).map_err(|_| "read-error")?;
    if bytes.len() as u64 > MAX_IMPORT_FOLDER_FILE_BYTES {
        return Err("too-large");
    }
    let text = String::from_utf8(bytes).map_err(|_| "bad-encoding")?;
    Ok(strip_bom(&text).to_string())
}

pub(crate) fn scan_import_folder(base: &Path, max_depth: u32, max_files: usize) -> (Vec<FolderImportEntry>, bool) {
    let mut paths = Vec::new();
    // One extra slot so the scan can tell "exactly max_files" and "more than
    // max_files" apart; the extra entry is dropped again right below.
    walk_import_folder(base, 0, max_depth, max_files.saturating_add(1), &mut paths);
    let truncated = paths.len() > max_files;
    paths.truncate(max_files);
    let items = paths
        .into_iter()
        .map(|path| {
            let rel_path = import_folder_rel_path(base, &path);
            let name = path.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_else(|| rel_path.clone());
            let tags = import_folder_tags(base, &path);
            let size = fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
            let (readable, skip_reason) = match read_import_folder_file(&path) {
                Ok(_) => (true, String::new()),
                Err(reason) => (false, reason.to_string()),
            };
            FolderImportEntry { rel_path, name, tags, size, readable, skip_reason }
        })
        .collect();
    (items, truncated)
}

// Opens the folder picker itself (like preview_import's file picker) and scans it
// read-only with the current importFolderDepth/importFolderMax. Never touches the store;
// what gets imported is decided by which checkboxes import_folder_files receives.
#[tauri::command]
pub(crate) async fn preview_import_folder(app: AppHandle, state: State<'_, Db>, title: String) -> Result<FolderImportPreview, String> {
    let dialog_app = app.clone();
    let picked = tauri::async_runtime::spawn_blocking(move || crate::floating::on_dialog_thread(move || file_dialog(&dialog_app).set_title(&title).pick_folder()).flatten())
        .await
        .map_err(|e| e.to_string())?;
    let Some(dir) = picked else {
        return Err("canceled".to_string());
    };
    let (max_depth, max_files) = {
        let store = lock(&state);
        (import_folder_depth_setting(&store), import_folder_max_setting(&store))
    };
    // The pick is the user's consent to read this folder: the confirm step below
    // spends it, so it cannot be pointed at a folder nobody picked.
    grant_picked_dir(&dir, "importFolder");
    // Up to max_files files are listed and read: off the async runtime.
    let scan_dir = dir.clone();
    let (items, truncated) = tauri::async_runtime::spawn_blocking(move || scan_import_folder(&scan_dir, max_depth, max_files))
        .await
        .map_err(|e| e.to_string())?;
    Ok(FolderImportPreview { dir: dir.to_string_lossy().to_string(), items, truncated })
}

// Confirm step: re-reads exactly the checked files, by the preview's relPath resolved
// against `dir`, and imports each as its own prompt. A file gone or unreadable since the
// preview is skipped silently instead of failing the batch; with no single hash for a
// folder of files, "reviewed, then acted on" is enforced per file.
#[tauri::command]
pub(crate) async fn import_folder_files(app: AppHandle, state: State<'_, Db>, dir: String, rel_paths: Vec<String>) -> Result<ImportOutcome, String> {
    let base = Path::new(&dir);
    if !consume_granted_dir(base, "importFolder") {
        return Err("dir-not-picked".to_string());
    }
    let (max_depth, max_files) = {
        let store = lock(&state);
        (import_folder_depth_setting(&store), import_folder_max_setting(&store))
    };
    // The walk and the reads of every checked file run off the async runtime; the store merge below
    // stays here.
    let base = base.to_path_buf();
    let items = tauri::async_runtime::spawn_blocking(move || {
        let mut items = Vec::new();
        for rel in listed_folder_rel_paths(&base, max_depth, max_files, rel_paths) {
            let path = base.join(&rel);
            let Ok(content) = read_import_folder_file(&path) else { continue };
            let name = path.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
            if name.is_empty() {
                continue;
            }
            let tags = import_folder_tags(&base, &path);
            items.push(folder_file_item(name, tags, &content));
        }
        items
    })
    .await
    .map_err(|e| e.to_string())?;
    let mut store = lock(&state);
    let before_len = store.prompts.len();
    let marks_before = store.settings.untrusted_paths.clone();
    let roots = crate::asset_scope::attachment_source_roots(&app, &store.settings);
    let outcome = append_imported_counted(&mut store, items, &roots);
    if !save_imported(&app, &mut store, before_len, marks_before) {
        return Err("save-failed".into());
    }
    let settings = store.settings.clone();
    drop(store);
    push_theme(&app, &settings);
    rebuild_tray(&app);
    Ok(outcome)
}

// Of the paths the renderer sends back, only those the scan itself lists with the same
// depth and file limits; a made-up path to a deeper or later file never gets in.
pub(crate) fn listed_folder_rel_paths(base: &Path, max_depth: u32, max_files: usize, rel_paths: Vec<String>) -> Vec<String> {
    let mut walked = Vec::new();
    walk_import_folder(base, 0, max_depth, max_files, &mut walked);
    let listed: std::collections::HashSet<String> = walked.iter().map(|p| import_folder_rel_path(base, p)).collect();
    rel_paths.into_iter().filter(|rel| folder_rel_path_is_safe(rel) && has_import_folder_ext(Path::new(rel)) && listed.contains(&rel.replace('\\', "/"))).collect()
}

// A path from the frontend is only ever joined onto the chosen folder when it stays
// inside it: no absolute path, drive prefix, root or `..` step.
pub(crate) fn folder_rel_path_is_safe(rel: &str) -> bool {
    let path = Path::new(rel);
    path.components().next().is_some() && path.components().all(|c| matches!(c, std::path::Component::Normal(_)))
}

// One note file of an imported folder as a prompt; placeholders in the old spelling are
// upgraded like on every other inbound path.
pub(crate) fn folder_file_item(name: String, tags: Vec<String>, content: &str) -> ImportedPrompt {
    // The rotation split runs FIRST, on the whole file: the note is only
    // ever pulled off entry 0 (the plain text), never off a later variant,
    // so a short line right after the separator is never mistaken for it.
    let content = content.replace("\r\n", "\n");
    let (raw_text, variants) = split_variants(&content);
    let (text, note) = split_folder_note(&raw_text);
    ImportedPrompt {
        name,
        text: upgrade_imported_placeholders(&text),
        color: String::new(),
        font: String::new(),
        font_size: 0,
        file_path: String::new(),
        pdf_page: 0,
        icon_path: String::new(),
        caption: String::new(),
        caption_size: 0,
        show_image: false,
        copy_image: false,
        image: String::new(),
        tags,
        notes: note,
        variants: variants.iter().map(|v| upgrade_imported_placeholders(v)).collect(),
        rotate_mode: String::new(),
        favorite: false,
        secret: false,
    }
}
