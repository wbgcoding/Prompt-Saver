use super::*;

// Export the prompt library only (incl. images/files): never app settings,
// views or grid layout, so importing elsewhere can't clobber the user's setup.
pub(crate) fn to_csv(prompts: &[Prompt]) -> String {
    // pdfpage (like rotatemode) is appended at the END, not inserted among the columns: an
    // older export re-imported here has no such column, and row.get() on a short row returns
    // None (default 0) without shifting any other column's index.
    let head = [
        "name", "text", "positions", "color", "font", "size", "file", "icon", "show", "copy",
        "image", "caption", "capsize", "tags", "notes", "pdfpage", "rotatemode",
    ];
    let mut rows = vec![csv_row(&head)];
    for p in prompts {
        // Entries 2..n ride along inside the text cell: the CSV writer quotes every cell, embedded
        // newlines included, so the join marker needs no escaping.
        let text = join_variants(&p.text, &p.variants);
        rows.push(csv_row(&[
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
        ]));
    }
    rows.join("\r\n")
}

pub(crate) fn to_txt(prompts: &[Prompt]) -> String {
    use std::fmt::Write;
    let blocks: Vec<String> = prompts.iter().map(|p| {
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
            let _ = write!(block, "\n@tags {}", p.tags.join(","));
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
            let _ = write!(block, "\n@caption {}", p.caption);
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
    }).collect();
    blocks.join("\n\n---\n\n")
}

// The JSON export format: unlike CSV/TXT (prompt content only, see import_prompts) it is
// the lossless round trip, so it also keeps `favorite`. `id`, `hotkey`, `hotkey_paste`,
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

pub(crate) fn to_json(prompts: &[Prompt]) -> String {
    let items: Vec<ExportPrompt> = prompts
        .iter()
        .map(|p| ExportPrompt {
            name: p.name.clone(),
            text: p.text.clone(),
            color: p.color.clone(),
            image: p.image.clone(),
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
        })
        .collect();
    // Every field is a String/bool/u32/Vec<String>, so serialization cannot fail and the
    // default on the unreachable error path is safe.
    serde_json::to_string_pretty(&items).unwrap_or_default()
}

pub(crate) fn parse_json_data(content: &str) -> Result<ImportData, String> {
    let items: Vec<ExportPrompt> = serde_json::from_str(content)
        .map_err(|_| "the file is not valid JSON".to_string())?;
    let mut data = ImportData::default();
    for item in items {
        // Mirrors parse_csv_data's `row[0].trim().is_empty()` skip: an
        // entry with neither a name nor any text is not a real prompt.
        if item.name.trim().is_empty() && item.text.trim().is_empty() {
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
    let mut path = file.ok_or_else(|| "canceled".to_string())?;
    let format = match export_format_for_path(&path) {
        Some(f) => f,
        None => {
            let mut name = path.into_os_string();
            name.push(".json");
            path = PathBuf::from(name);
            "json"
        }
    };
    *PICKED_EXPORT.lock().unwrap_or_else(|e| e.into_inner()) = Some(path);
    Ok(format.to_string())
}

// Async: building the export (base64 images) + writing it stays off the UI thread.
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
    let (content, count) = {
        let store = lock(&state);
        // An explicit id list exports only the selection; otherwise everything.
        let selected: Vec<Prompt> = match &ids {
            Some(list) if !list.is_empty() => {
                let set: std::collections::HashSet<&str> = list.iter().map(|s| s.as_str()).collect();
                store.prompts.iter().filter(|p| set.contains(p.id.as_str())).cloned().collect()
            }
            _ => store.prompts.clone(),
        };
        let selected = filter_export_secrets(selected, secrets_exportable(&format, include_secrets.unwrap_or(false)));
        // A placeholder is filled at copy time and an export has no such moment, so it is resolved
        // here instead of leaving raw {?...} syntax in the file. Each source is consulted only
        // while its own flag is on, as in the fill-in dialog (varDefaults ships on).
        let remembered = if store.settings.ui_flags.get("varDefaults") != Some(&false) {
            parse_ui_text_map(&store.settings, "varDefaults")
        } else {
            HashMap::new()
        };
        let resolved: Vec<Prompt> = selected.iter().map(|p| resolved_for_export(p, &remembered)).collect();
        // An exported file must never carry an absolute demo-dir path (see strip_data_dir_prefix).
        let export_dir = data_dir(&app);
        let resolved = strip_data_dir_prefix(&export_dir, data_dir_is_demo(&app, &export_dir), &resolved).into_owned();
        let content = match format.as_str() {
            "csv" => to_csv(&resolved),
            "txt" => to_txt(&resolved),
            "json" => to_json(&resolved),
            _ => return Err("unsupported-export-format".to_string()),
        };
        (content, resolved.len())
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
    match file {
        Some(path) => {
            write_bytes_atomic(&path, content.as_bytes()).map_err(|e| e.to_string())?;
            Ok(count)
        }
        None => Err("canceled".to_string()),
    }
}
