use super::*;

// Export the prompt library only (incl. images/files): never app settings,
// views or grid layout, so importing elsewhere can't clobber the user's setup.
pub(crate) fn to_csv(prompts: &[Prompt]) -> String {
    let mut rows = vec![csv_head_row()];
    for p in prompts {
        rows.push(csv_record(p));
    }
    rows.join("\r\n")
}

fn csv_head_row() -> String {
    // pdfpage (like rotatemode) is appended at the END, not inserted among the columns: an
    // older export re-imported here has no such column, and row.get() on a short row returns
    // None (default 0) without shifting any other column's index.
    let head = [
        "name", "text", "positions", "color", "font", "size", "file", "icon", "show", "copy",
        "image", "caption", "capsize", "tags", "notes", "pdfpage", "rotatemode",
    ];
    csv_row(&head)
}

fn csv_record(p: &Prompt) -> String {
    // Entries 2..n ride along inside the text cell: the CSV writer quotes every cell, embedded
    // newlines included, so the join marker needs no escaping.
    let text = join_variants(&p.text, &p.variants);
    csv_row(&[
        &p.name,
        &text,
        "", // positions omitted (prompts-only export)
        &p.color,
        &p.font,
        &p.font_size.to_string(),
        &p.file_path,
        &p.icon_path,
        if p.show_image { "1" } else { "0" },
        if p.copy_image { "1" } else { "0" },
        &p.image,
        &p.caption,
        &p.caption_size.to_string(),
        &p.tags.join(","),
        // The CSV writer quotes every cell, so a multi-line note travels verbatim.
        &p.notes,
        &p.pdf_page.to_string(),
        &p.rotate_mode,
    ])
}

pub(crate) fn to_txt(prompts: &[Prompt]) -> String {
    let blocks: Vec<String> = prompts.iter().map(txt_block).collect();
    blocks.join(TXT_BLOCK_SEP)
}

const TXT_BLOCK_SEP: &str = "\n\n---\n\n";

fn txt_block(p: &Prompt) -> String {
    use std::fmt::Write;
    // Entries 2..n ride along inside the body, joined by the same marker as CSV/Markdown-sync,
    // never the bare "---" that separates blocks.
    let mut block = format!("### {}\n{}", p.name, txt_escape_body(&join_variants(&p.text, &p.variants)));
    if !p.color.is_empty() {
        let _ = write!(block, "\n@color {}", p.color);
    }
    if !p.notes.is_empty() {
        let _ = write!(block, "\n@notes {}", notes_escape(&p.notes));
    }
    if !p.tags.is_empty() {
        let _ = write!(block, "\n@tags {}", md_escape_line(&p.tags.join(",")));
    }
    // Per-tile style: "@style <font-key|-> <size>" ("-" = default font).
    if !p.font.is_empty() || p.font_size > 0 {
        let font = if p.font.is_empty() { "-" } else { &p.font };
        let _ = write!(block, "\n@style {} {}", font, p.font_size);
    }
    if !p.file_path.is_empty() {
        let _ = write!(block, "\n@file {}", p.file_path);
    }
    // Only a PDF attachment reads this and 0 (the first page) is the common case, so the line
    // is skipped then like other optional fields.
    if p.pdf_page > 0 {
        let _ = write!(block, "\n@pdfpage {}", p.pdf_page);
    }
    if !p.icon_path.is_empty() {
        let _ = write!(block, "\n@icon {}", p.icon_path);
    }
    if !p.caption.is_empty() {
        let _ = write!(block, "\n@caption {}", md_escape_line(&p.caption));
    }
    if p.caption_size > 0 {
        let _ = write!(block, "\n@capsize {}", p.caption_size);
    }
    if p.show_image || p.copy_image {
        let _ = write!(
            block,
            "\n@flags {} {}",
            p.show_image as u8, p.copy_image as u8
        );
    }
    if !p.image.is_empty() {
        let _ = write!(block, "\n@imagedata {}", p.image);
    }
    // Order/random preference: written sparsely like every other optional field.
    if !p.rotate_mode.is_empty() {
        let _ = write!(block, "\n@rotatemode {}", p.rotate_mode);
    }
    block
}

// The JSON export format: unlike CSV/TXT (prompt content only, see import_prompts) it also keeps
// `favorite`. Placeholders are filled in here as in every export format (see export_snapshot). `id`, `hotkey`, `hotkey_paste`,
// `trashed_at` and `rotate_auto` stay out: they are machine-local or per-session state, and
// a re-import grabbing an existing hotkey binding or resurrecting a trashed_at would be a
// footgun. Rotating entries ride as a real JSON array, so no VARIANT_SEP is needed.
#[derive(Serialize, Deserialize, Default)]
pub(crate) struct ExportPrompt {
    #[serde(default)]
    pub(crate) name: String,
    #[serde(default)]
    pub(crate) text: String,
    #[serde(default)]
    pub(crate) color: String,
    #[serde(default)]
    pub(crate) image: String,
    #[serde(default)]
    pub(crate) show_image: bool,
    #[serde(default)]
    pub(crate) copy_image: bool,
    #[serde(default)]
    pub(crate) file_path: String,
    #[serde(default)]
    pub(crate) pdf_page: u32,
    #[serde(default)]
    pub(crate) icon_path: String,
    #[serde(default)]
    pub(crate) caption: String,
    #[serde(default)]
    pub(crate) caption_size: u32,
    #[serde(default)]
    pub(crate) font: String,
    #[serde(default)]
    pub(crate) font_size: u32,
    #[serde(default)]
    pub(crate) favorite: bool,
    // Written only for a confidential entry, which then carries its sealed
    // text and variants as they are.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub(crate) secret: bool,
    #[serde(default)]
    pub(crate) tags: Vec<String>,
    #[serde(default)]
    pub(crate) notes: String,
    #[serde(default)]
    pub(crate) variants: Vec<String>,
    #[serde(default)]
    pub(crate) rotate_mode: String,
}

// A confidential entry's notes and caption leave only sealed, like its text. A value that is
// still plain (stored before those fields were sealed and not yet migrated) is left out, never
// written readable into a file.
pub(super) fn export_aux_field(p: &Prompt, value: &str) -> String {
    if !p.secret || looks_sealed(value) {
        value.to_string()
    } else {
        String::new()
    }
}

fn export_item(p: &Prompt) -> ExportPrompt {
    ExportPrompt {
        name: p.name.clone(),
        text: p.text.clone(),
        color: p.color.clone(),
        // The tile picture has no sealed form, and a picture is as private as the text.
        image: if p.secret { String::new() } else { p.image.clone() },
        show_image: p.show_image,
        copy_image: p.copy_image,
        file_path: p.file_path.clone(),
        pdf_page: p.pdf_page,
        icon_path: p.icon_path.clone(),
        caption: export_aux_field(p, &p.caption),
        caption_size: p.caption_size,
        font: p.font.clone(),
        font_size: p.font_size,
        favorite: p.favorite,
        secret: p.secret,
        tags: p.tags.clone(),
        notes: export_aux_field(p, &p.notes),
        variants: p.variants.clone(),
        rotate_mode: p.rotate_mode.clone(),
    }
}

pub(crate) fn to_json(prompts: &[Prompt]) -> String {
    let items: Vec<ExportPrompt> = prompts.iter().map(export_item).collect();
    // Every field is a String/bool/u32/Vec<String>, so serialization cannot fail and the
    // default on the unreachable error path is safe.
    serde_json::to_string_pretty(&items).unwrap_or_default()
}

pub(crate) fn parse_json_data(content: &str) -> Result<ImportData, String> {
    let items: Vec<ExportPrompt> = serde_json::from_str(content)
        .map_err(|_| "the file is not valid JSON".to_string())?;
    let mut data = ImportData::default();
    for item in items {
        if !holds_a_prompt([&item.name, &item.text, &item.file_path, &item.image]) {
            continue;
        }
        data.prompts.push(ImportedPrompt {
            name: item.name,
            text: item.text,
            color: item.color,
            font: item.font,
            font_size: item.font_size,
            file_path: item.file_path,
            pdf_page: item.pdf_page,
            icon_path: item.icon_path,
            caption: item.caption,
            caption_size: item.caption_size,
            show_image: item.show_image,
            copy_image: item.copy_image,
            image: item.image,
            tags: item.tags,
            notes: item.notes,
            variants: item.variants,
            rotate_mode: item.rotate_mode,
            favorite: item.favorite,
            secret: item.secret,
        });
    }
    Ok(data)
}

// A confidential entry's fate in a one-shot export: `true` keeps it, ciphertext and all
// (the receiving end needs the same vault password), `false` (the default) drops it rather
// than silently shipping ciphertext nobody asked for. Only the JSON export carries the
// confidential flag, so CSV and TXT never ship sealed text (an import would read it back as
// a plain entry). Pure, apart from export_prompts' file-dialog and format side effects.
pub(crate) fn secrets_exportable(format: &str, include_secrets: bool) -> bool {
    include_secrets && format == "json"
}

pub(crate) fn filter_export_secrets(prompts: Vec<Prompt>, include_secrets: bool) -> Vec<Prompt> {
    if include_secrets {
        prompts
    } else {
        prompts.into_iter().filter(|p| !p.secret).collect()
    }
}

// The export format a file name asks for: its extension, any letter case.
pub(crate) fn export_format_for_path(path: &Path) -> Option<&'static str> {
    let ext = path.extension()?.to_str()?.to_ascii_lowercase();
    match ext.as_str() {
        "json" => Some("json"),
        "csv" => Some("csv"),
        "txt" => Some("txt"),
        _ => None,
    }
}

// The file the user picked in the save dialog, kept until export_prompts writes to it. The
// renderer never names a path itself: it only learns the format and then asks for that file.
pub(super) static PICKED_EXPORT: Mutex<Option<PathBuf>> = Mutex::new(None);

// One save dialog for the settings export: JSON, CSV and TXT filters, the format follows
// the picked extension. A name without one of the three extensions becomes a JSON file.
// Returns the format so the caller can ask about confidential entries before writing.
#[tauri::command]
pub(crate) async fn pick_export_file(app: AppHandle) -> Result<String, String> {
    // Refused before the dialog, not after a file was chosen.
    export_guard(&lock(&app.state::<Db>()))?;
    let dialog_app = app.clone();
    let file = tauri::async_runtime::spawn_blocking(move || {
        crate::floating::on_dialog_thread(move || {
            file_dialog(&dialog_app)
                .set_file_name(format!("{}.json", brand::ITEM_PLURAL))
                .add_filter("JSON", &["json"])
                .add_filter("CSV", &["csv"])
                .add_filter("TXT", &["txt"])
                .save_file()
        })
        .flatten()
    })
    .await
    .map_err(|e| e.to_string())?;
    let path = file.ok_or_else(|| "canceled".to_string())?;
    let (path, format) = named_export_target(path);
    *PICKED_EXPORT.lock().unwrap_or_else(|e| e.into_inner()) = Some(path);
    Ok(format.to_string())
}

// The file an export writes for the picked name, and its format.
pub(crate) fn named_export_target(path: PathBuf) -> (PathBuf, &'static str) {
    if let Some(format) = export_format_for_path(&path) {
        return (path, format);
    }
    let typed = path.into_os_string();
    let with_tail = |tail: String| {
        let mut name = typed.clone();
        name.push(tail);
        PathBuf::from(name)
    };
    // The dialog asked only about the typed name: a file already under the longer one is kept.
    let mut target = with_tail(".json".to_string());
    let mut n = 2;
    while target.exists() {
        target = with_tail(format!(" ({n}).json"));
        n += 1;
    }
    (target, "json")
}

// The three one-shot export formats a file name or the dialog can ask for.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum ExportKind {
    Csv,
    Txt,
    Json,
}

// What export_prompts copies while it holds the store lock: the selected rows (confidential ones
// only when the format carries them) and the remembered fill-in values. Everything else, the
// placeholder resolution and the encoding, runs on this copy after the lock is released, so a
// save or a search never waits for a big export.
pub(crate) struct ExportSnapshot {
    pub(crate) rows: Vec<Prompt>,
    pub(crate) remembered: HashMap<String, String>,
}

// An export built while rows are unreadable would silently lack them.
pub(crate) fn export_guard(store: &Store) -> Result<(), String> {
    if store.prompts_locked {
        return Err("export-prompts-locked".to_string());
    }
    Ok(())
}

pub(crate) fn export_snapshot(store: &Store, ids: Option<&[String]>, keep_secrets: bool) -> ExportSnapshot {
    // An explicit id list exports only the selection; otherwise everything.
    let wanted: Option<std::collections::HashSet<&str>> = match ids {
        Some(list) if !list.is_empty() => Some(list.iter().map(|s| s.as_str()).collect()),
        _ => None,
    };
    let mut rows: Vec<Prompt> = Vec::with_capacity(if wanted.is_some() { 0 } else { store.prompts.len() });
    rows.extend(
        store
            .prompts
            .iter()
            .filter(|p| keep_secrets || !p.secret)
            .filter(|p| wanted.as_ref().is_none_or(|set| set.contains(p.id.as_str())))
            .cloned(),
    );
    // A placeholder is filled at copy time and an export has no such moment, so it is resolved
    // when the file is written instead of leaving raw {?...} syntax in it. Each source is
    // consulted only while its own flag is on, as in the fill-in dialog (varDefaults ships on).
    let remembered = if store.settings.ui_flags.get("varDefaults") != Some(&false) {
        parse_ui_text_map(&store.settings, "varDefaults")
    } else {
        HashMap::new()
    };
    ExportSnapshot { rows, remembered }
}

// Rows are resolved, encoded and written this many at a time, so the file never exists as one
// string in memory.
pub(crate) const EXPORT_CHUNK: usize = 512;

pub(crate) fn write_export<W: std::io::Write>(
    out: &mut W,
    kind: ExportKind,
    snapshot: ExportSnapshot,
    data_dir: &Path,
    is_demo: bool,
) -> std::io::Result<usize> {
    write_export_chunked(out, kind, snapshot, data_dir, is_demo, EXPORT_CHUNK)
}

// The bytes match to_csv / to_txt / to_json over the same resolved rows (a test pins that).
pub(crate) fn write_export_chunked<W: std::io::Write>(
    out: &mut W,
    kind: ExportKind,
    snapshot: ExportSnapshot,
    data_dir: &Path,
    is_demo: bool,
    chunk: usize,
) -> std::io::Result<usize> {
    let ExportSnapshot { rows, remembered } = snapshot;
    let total = rows.len();
    match kind {
        ExportKind::Csv => out.write_all(csv_head_row().as_bytes())?,
        ExportKind::Json if total == 0 => out.write_all(b"[]")?,
        ExportKind::Json => out.write_all(b"[\n")?,
        ExportKind::Txt => {}
    }
    let mut first = true;
    let mut rest = rows.into_iter();
    loop {
        let mut part: Vec<Prompt> = rest.by_ref().take(chunk.max(1)).collect();
        if part.is_empty() {
            break;
        }
        for p in part.iter_mut() {
            p.text = resolve_static_vars(&p.text, &remembered);
            for v in p.variants.iter_mut() {
                *v = resolve_static_vars(v, &remembered);
            }
        }
        // An exported file must never carry an absolute demo-dir path (see strip_data_dir_prefix).
        let part = strip_data_dir_prefix(data_dir, is_demo, &part);
        match kind {
            ExportKind::Csv => {
                for p in part.iter() {
                    out.write_all(b"\r\n")?;
                    out.write_all(csv_record(p).as_bytes())?;
                }
            }
            ExportKind::Txt => {
                for p in part.iter() {
                    if !first {
                        out.write_all(TXT_BLOCK_SEP.as_bytes())?;
                    }
                    first = false;
                    out.write_all(txt_block(p).as_bytes())?;
                }
            }
            ExportKind::Json => {
                let items: Vec<ExportPrompt> = part.iter().map(export_item).collect();
                // The same pretty layout as to_json: the elements of one chunk, without the
                // surrounding brackets, so chunks join with a comma and a line break.
                let bytes = serde_json::to_vec_pretty(&items).map_err(std::io::Error::other)?;
                if !first {
                    out.write_all(b",\n")?;
                }
                first = false;
                out.write_all(&bytes[2..bytes.len() - 2])?;
            }
        }
    }
    if kind == ExportKind::Json && total > 0 {
        out.write_all(b"\n]")?;
    }
    Ok(total)
}

// The write_bytes_atomic guarantees for a file that is produced piece by piece: written to a
// temp file next to the target, flushed, then renamed over it in one step; an error leaves the
// old file and removes the temp. A symlink target is followed, a dangling one is written through. Where the replace is not allowed
// (no right to create files there, a file held open without delete sharing) the content goes
// into the target directly.
pub(crate) fn write_file_streamed<T>(
    path: &Path,
    fill: impl FnOnce(&mut std::io::BufWriter<fs::File>) -> std::io::Result<T>,
) -> std::io::Result<T> {
    use std::io::Write;
    let is_link = fs::symlink_metadata(path).is_ok_and(|m| m.file_type().is_symlink());
    let target = if is_link {
        match fs::canonicalize(path) {
            Ok(real) => real,
            // A dangling link: nothing to replace, write through it so the link stays.
            Err(_) => {
                let mut w = std::io::BufWriter::with_capacity(1 << 20, fs::File::create(path)?);
                let value = fill(&mut w)?;
                w.flush()?;
                return Ok(value);
            }
        }
    } else {
        path.to_path_buf()
    };
    let refused = |e: &std::io::Error| {
        matches!(e.kind(), std::io::ErrorKind::PermissionDenied | std::io::ErrorKind::Unsupported | std::io::ErrorKind::ResourceBusy)
    };
    let mut name = target.file_name().unwrap_or_default().to_os_string();
    name.push(format!(".tmp-{}", gen_id()));
    let tmp = target.with_file_name(name);
    let file = match fs::File::create(&tmp) {
        Ok(f) => f,
        Err(e) if refused(&e) => {
            let mut w = std::io::BufWriter::with_capacity(1 << 20, fs::File::create(&target)?);
            let value = fill(&mut w)?;
            w.flush()?;
            return Ok(value);
        }
        Err(e) => return Err(e),
    };
    let result = (|| {
        let mut w = std::io::BufWriter::with_capacity(1 << 20, file);
        let value = fill(&mut w)?;
        w.flush()?;
        let file = w.into_inner().map_err(|e| e.into_error())?;
        file.sync_all()?;
        drop(file);
        match fs::rename(&tmp, &target) {
            Err(e) if refused(&e) => fs::copy(&tmp, &target).map(|_| value),
            other => other.map(|_| value),
        }
    })();
    // Gone after a rename; left behind by an error or the copy fallback.
    if tmp.exists() {
        log_err("import_export remove export tmp", fs::remove_file(&tmp));
    }
    result
}

// Async: resolving and writing the export (base64 images) stays off the UI thread and off the
// store lock.
// `picked` writes to the file pick_export_file just returned instead of opening a dialog;
// the format then follows that file's extension.
#[tauri::command]
pub(crate) async fn export_prompts(
    app: AppHandle,
    state: State<'_, Db>,
    format: String,
    ids: Option<Vec<String>>,
    include_secrets: Option<bool>,
    picked: Option<bool>,
) -> Result<usize, String> {
    let picked_path = if picked == Some(true) {
        Some(PICKED_EXPORT.lock().unwrap_or_else(|e| e.into_inner()).take().ok_or_else(|| "canceled".to_string())?)
    } else {
        None
    };
    let format = match &picked_path {
        Some(p) => export_format_for_path(p).unwrap_or("json").to_string(),
        None => format,
    };
    let kind = match format.as_str() {
        "csv" => ExportKind::Csv,
        "txt" => ExportKind::Txt,
        "json" => ExportKind::Json,
        _ => return Err("unsupported-export-format".to_string()),
    };
    // The lock covers only the copy of the selected rows; resolving and encoding happen below.
    let snapshot = {
        let store = lock(&state);
        export_guard(&store)?;
        export_snapshot(&store, ids.as_deref(), secrets_exportable(&format, include_secrets.unwrap_or(false)))
    };
    let file = match picked_path {
        Some(p) => Some(p),
        // The save dialog is modal: it waits on a blocking thread, not on an async worker.
        None => {
            let dialog_app = app.clone();
            let dialog_format = format.clone();
            tauri::async_runtime::spawn_blocking(move || {
                crate::floating::on_dialog_thread(move || {
                    file_dialog(&dialog_app)
                        .set_file_name(format!("{}.{}", brand::ITEM_PLURAL, dialog_format))
                        .add_filter(dialog_format.to_uppercase(), &[dialog_format.as_str()])
                        .save_file()
                })
                .flatten()
            })
            .await
            .map_err(|e| e.to_string())?
        }
    };
    let Some(path) = file else {
        return Err("canceled".to_string());
    };
    let export_dir = data_dir(&app);
    let is_demo = data_dir_is_demo(&app, &export_dir);
    tauri::async_runtime::spawn_blocking(move || {
        write_file_streamed(&path, |w| write_export(w, kind, snapshot, &export_dir, is_demo))
    })
    .await
    .map_err(|e| e.to_string())?
    .map_err(|e| e.to_string())
}
