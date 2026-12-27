use super::*;

// Reverses csv_cell's formula-injection guard: a field that is a leading `'` plus text
// starting (after any further apostrophes) with =, +, -, @, tab or CR gets that one quote
// stripped, so a round trip never gains or loses a character.
pub(crate) fn strip_formula_guard(s: String) -> String {
    match s.strip_prefix('\'') {
        Some(rest) if starts_with_guarded_char(rest) => rest.to_string(),
        _ => s,
    }
}

// Minimal CSV reader for our own export format (quoted fields, ';' delimiter).
pub(crate) fn parse_csv(content: &str) -> Vec<Vec<String>> {
    let mut rows = Vec::new();
    let mut row = Vec::new();
    let mut field = String::new();
    let mut in_quotes = false;
    let mut chars = content.chars().peekable();
    while let Some(c) = chars.next() {
        if in_quotes {
            match c {
                '"' if chars.peek() == Some(&'"') => {
                    chars.next();
                    field.push('"');
                }
                '"' => in_quotes = false,
                _ => field.push(c),
            }
        } else {
            match c {
                '"' => in_quotes = true,
                ';' => row.push(strip_formula_guard(std::mem::take(&mut field))),
                // Half of a Windows break; alone it ends the row, as old Mac programs write it.
                '\r' if chars.peek() == Some(&'\n') => {}
                '\n' | '\r' => {
                    row.push(strip_formula_guard(std::mem::take(&mut field)));
                    rows.push(std::mem::take(&mut row));
                }
                _ => field.push(c),
            }
        }
    }
    if !field.is_empty() || !row.is_empty() {
        row.push(strip_formula_guard(field));
        rows.push(row);
    }
    rows
}

pub(crate) struct ImportedPrompt {
    pub(crate) name: String,
    pub(crate) text: String,
    pub(crate) color: String,
    pub(crate) font: String,
    pub(crate) font_size: u32,
    pub(crate) file_path: String,
    pub(crate) pdf_page: u32,
    pub(crate) icon_path: String,
    pub(crate) caption: String,
    pub(crate) caption_size: u32,
    pub(crate) show_image: bool,
    pub(crate) copy_image: bool,
    pub(crate) image: String,
    pub(crate) tags: Vec<String>,
    pub(crate) notes: String,
    pub(crate) variants: Vec<String>,
    pub(crate) rotate_mode: String,
    // True only from a JSON file (the one format that exports it).
    pub(crate) favorite: bool,
    // Only ever true coming from a JSON file; honoured for sealed text only.
    pub(crate) secret: bool,
}

// "a,b , c" -> ["a", "b", "c"]. Used by both import parsers; empty parts drop out.
pub(crate) fn split_tag_list(raw: &str) -> Vec<String> {
    raw.split(',')
        .map(|t| t.trim().to_string())
        .filter(|t| !t.is_empty())
        .collect()
}

// 0 = follow settings, 1 = auto-fit, otherwise a fixed pixel size.
pub(crate) fn clamp_font_size(size: u32) -> u32 {
    if size <= 1 { size } else { size.clamp(10, 40) }
}

pub(crate) fn clamp_caption_size(size: u32) -> u32 {
    clamp_font_size(size)
}

#[derive(Default)]
pub(crate) struct ImportData {
    pub(crate) language: Option<String>,
    pub(crate) theme: Option<String>,
    pub(crate) tile_font: Option<String>,
    pub(crate) tile_size: Option<u32>,
    pub(crate) minimize_to_tray: Option<bool>,
    pub(crate) auto_update: Option<bool>,
    pub(crate) show_header: Option<bool>,
    pub(crate) show_composer: Option<bool>,
    pub(crate) view_defs: Vec<String>,
    pub(crate) prompts: Vec<ImportedPrompt>,
}

// "key=value" lines from an @settings block.
pub(crate) fn parse_settings_lines(lines: &str, data: &mut ImportData) {
    let flag = |v: &str| Some(v.trim() == "1");
    for line in lines.lines() {
        let line = line.trim();
        if let Some(v) = line.strip_prefix("language=") {
            data.language = Some(v.trim().to_string());
        } else if let Some(v) = line.strip_prefix("theme=") {
            data.theme = Some(v.trim().to_string());
        } else if let Some(v) = line.strip_prefix("tile_font=") {
            data.tile_font = Some(v.trim().to_string());
        } else if let Some(v) = line.strip_prefix("tile_size=") {
            data.tile_size = v.trim().parse().ok();
        } else if let Some(v) = line.strip_prefix("minimize_to_tray=") {
            data.minimize_to_tray = flag(v);
        } else if let Some(v) = line.strip_prefix("auto_update=") {
            data.auto_update = flag(v);
        } else if let Some(v) = line.strip_prefix("show_header=") {
            data.show_header = flag(v);
        } else if let Some(v) = line.strip_prefix("show_composer=") {
            data.show_composer = flag(v);
        }
    }
}

// The metadata keys a TXT block may end with (see to_txt).
pub(crate) const TXT_META_KEYS: [&str; 12] = [
    "rotatemode", "imagedata", "flags", "capsize", "caption", "icon", "pdfpage", "file", "style", "tags", "notes", "color",
];

// True for a body line that would read as metadata or as the block rule once
// written out: "@..." or a bare "---", behind any number of escaping backslashes.
pub(crate) fn txt_line_needs_escape(line: &str) -> bool {
    let bare = line.trim_start_matches('\\').trim_end_matches('\r');
    bare.starts_with('@') || bare == "---"
}

// A body line that could be mistaken for metadata or for the block separator gets
// one extra leading backslash; every other line, including one that merely starts
// with a backslash, is written as it is.
pub(crate) fn txt_escape_body(body: &str) -> String {
    body.split('\n')
        .map(|l| if txt_line_needs_escape(l) { format!("\\{l}") } else { l.to_string() })
        .collect::<Vec<_>>()
        .join("\n")
}

pub(crate) fn txt_unescape_body(body: &str) -> String {
    body.split('\n')
        .map(|l| match l.strip_prefix('\\') {
            Some(rest) if txt_line_needs_escape(l) => rest,
            _ => l,
        })
        .collect::<Vec<_>>()
        .join("\n")
}

// Splits a block body into its text and the trailing run of "@key value" lines
// (known keys only, each at most once, the run ends at the first other line).
pub(crate) fn split_txt_meta(body: &str) -> (String, HashMap<&'static str, String>) {
    let mut lines: Vec<&str> = body.split('\n').collect();
    let mut meta: HashMap<&'static str, String> = HashMap::new();
    while let Some(last) = lines.last() {
        let Some((key, value)) = last.strip_prefix('@').and_then(|r| r.split_once(' ')) else { break };
        let Some(known) = TXT_META_KEYS.iter().find(|k| **k == key) else { break };
        if meta.contains_key(known) {
            break;
        }
        meta.insert(known, value.to_string());
        lines.pop();
    }
    (lines.join("\n"), meta)
}

pub(crate) fn parse_txt(content: &str) -> ImportData {
    let mut data = ImportData::default();
    // Without any line feed the file has old Mac breaks. Beside line feeds a lone CR belongs to
    // the text of its line.
    let content = if content.contains('\n') { content.replace("\r\n", "\n") } else { content.replace('\r', "\n") };
    for block in content.split("\n\n---\n\n") {
        let block = block.trim();
        if let Some(s) = block.strip_prefix("@settings") {
            parse_settings_lines(s, &mut data);
            continue;
        }
        if let Some(defs) = block.strip_prefix("@views") {
            data.view_defs.extend(
                defs.lines().map(|l| l.trim().to_string()).filter(|l| !l.is_empty()),
            );
            continue;
        }
        let Some(rest) = block.strip_prefix("### ") else { continue };
        let (name, body) = rest.split_once('\n').unwrap_or((rest, ""));
        // A legacy export may still carry an @positions block; the import is
        // prompts-only, so it is dropped here rather than parsed.
        let body = match body.split_once("\n@positions\n") {
            Some((t, _)) => t,
            None => body,
        };
        // The metadata is the trailing run of "@key value" lines in any order; everything above is
        // the body, whose own lines were escaped on export when they could pass for one.
        let (body, mut meta) = split_txt_meta(body);
        let body = txt_unescape_body(&body);
        let rotate_mode = meta.remove("rotatemode").map(|v| v.trim().to_string()).unwrap_or_default();
        let image = meta.remove("imagedata").map(|v| v.trim().to_string()).unwrap_or_default();
        let (show_image, copy_image) = match meta.remove("flags") {
            Some(v) => {
                let mut parts = v.split_whitespace();
                let show = parts.next() == Some("1");
                let copy = parts.next() == Some("1");
                (show, copy)
            }
            None => (false, false),
        };
        let caption_size = meta.remove("capsize").and_then(|v| v.trim().parse().ok()).unwrap_or(0);
        let caption = meta.remove("caption").map(|v| v.trim().to_string()).unwrap_or_default();
        let icon_path = meta.remove("icon").map(|v| v.trim().to_string()).unwrap_or_default();
        let pdf_page = meta.remove("pdfpage").and_then(|v| v.trim().parse().ok()).unwrap_or(0);
        let file_path = meta.remove("file").map(|v| v.trim().to_string()).unwrap_or_default();
        let (font, font_size) = match meta.remove("style") {
            Some(v) => {
                let mut parts = v.split_whitespace();
                let font = parts.next().filter(|f| *f != "-").unwrap_or("").to_string();
                let size = parts.next().and_then(|v| v.parse().ok()).unwrap_or(0);
                (font, size)
            }
            None => (String::new(), 0),
        };
        let tags = meta.remove("tags").map(|v| split_tag_list(&v)).unwrap_or_default();
        let notes = meta.remove("notes").map(|v| notes_unescape(v.trim())).unwrap_or_default();
        let color = meta.remove("color").map(|v| v.trim().to_string()).unwrap_or_default();
        let text = body;
        // Entries 2..n still ride inside `text`: split them out now that the trailing @key lines
        // are gone.
        let (text, variants) = split_variants(&text);
        data.prompts.push(ImportedPrompt {
            name: name.trim().to_string(),
            text,
            color,
            font,
            font_size,
            file_path,
            pdf_page,
            icon_path,
            caption,
            caption_size,
            show_image,
            copy_image,
            image,
            tags,
            notes,
            variants,
            rotate_mode,
            favorite: false,
            secret: false,
        });
    }
    data
}

// A prompt is anything with a name, a text, an attached file or a picture; both readers ask this.
pub(crate) fn holds_a_prompt(fields: [&str; 4]) -> bool {
    fields.iter().any(|f| !f.trim().is_empty())
}

// Our own CSV export format back into import data.
pub(crate) fn parse_csv_data(content: &str) -> ImportData {
    let mut data = ImportData::default();
    for row in parse_csv(content).into_iter().skip(1) {
            // Only a row with neither a name, a text nor an attached file or picture is no prompt.
            if !holds_a_prompt([0, 1, 6, 10].map(|i| row.get(i).map_or("", |c| c.as_str()))) {
                continue;
            }
            // A legacy block row has two cells, or empty ones behind them after a spreadsheet saved
            // it; the row of a prompt that merely carries such a name always holds its image flags.
            let legacy = if row.len() >= 2 && row[2..].iter().all(|c| c.trim().is_empty()) { row[0].trim() } else { "" };
            match legacy {
                "@settings" => {
                    if let Some(s) = row.get(1) {
                        parse_settings_lines(s, &mut data);
                    }
                    continue;
                }
                "@views" => {
                    if let Some(d) = row.get(1) {
                        data.view_defs.extend(
                            d.lines().map(|l| l.trim().to_string()).filter(|l| !l.is_empty()),
                        );
                    }
                    continue;
                }
                _ => {}
            }
            if row.len() < 2 {
                continue;
            }
            // Entries 2..n ride along inside the text cell (column 1).
            let (text, variants) = split_variants(&unix_line_breaks(&row[1]));
            data.prompts.push(ImportedPrompt {
                name: row[0].trim().to_string(),
                text,
                color: row.get(3).map(|c| c.trim().to_string()).unwrap_or_default(),
                font: row.get(4).map(|f| f.trim().to_string()).unwrap_or_default(),
                font_size: row
                    .get(5)
                    .and_then(|s| s.trim().parse().ok())
                    .unwrap_or(0),
                file_path: row.get(6).map(|f| f.trim().to_string()).unwrap_or_default(),
                pdf_page: row.get(15).and_then(|v| v.trim().parse().ok()).unwrap_or(0),
                icon_path: row.get(7).map(|f| f.trim().to_string()).unwrap_or_default(),
                show_image: row.get(8).map(|v| v.trim() == "1").unwrap_or(false),
                copy_image: row.get(9).map(|v| v.trim() == "1").unwrap_or(false),
                image: row.get(10).map(|v| v.trim().to_string()).unwrap_or_default(),
                caption: row.get(11).map(|v| v.trim().to_string()).unwrap_or_default(),
                caption_size: row.get(12).and_then(|v| v.trim().parse().ok()).unwrap_or(0),
                tags: row.get(13).map(|v| split_tag_list(v)).unwrap_or_default(),
                notes: row.get(14).cloned().unwrap_or_default(),
                variants,
                rotate_mode: row.get(16).map(|v| v.trim().to_string()).unwrap_or_default(),
                favorite: false,
                secret: false,
            });
    }
    data
}

// The signature a prompt is de-duplicated by, on preview and real import alike; the two
// must agree or the preview's "new"/"duplicate" label could lie. The text counts without its
// trailing whitespace: a block of a TXT file ends at the next separator, so the line breaks a
// prompt text ended with are not part of what it reads back as.
pub(crate) fn import_sig(name: &str, text: &str, file: &str, image: &str, copy: bool, variants: &[String]) -> String {
    // Line breaks count alike: a stored Windows break comes back from its export as a plain one.
    let text = unix_line_breaks(text);
    let text = text.trim_end();
    let variants = unix_line_breaks(&variants.join(VARIANT_SEP));
    let variants = variants.trim_end();
    // One digest per field: the set is built under the store lock and must not hold a second copy
    // of every picture.
    let parts = [name, text, file, image, if copy { "1" } else { "0" }, variants];
    let digests: Vec<u8> = parts.iter().flat_map(|p| crate::ffmpeg::sha256(p.as_bytes())).collect();
    import_file_hash(&digests)
}

// An editor's UTF-8 byte-order mark is not part of the text: left in, it sticks to the first
// line (and changes the dedup signature) or makes serde_json refuse the file.
pub(crate) fn strip_bom(text: &str) -> &str {
    text.strip_prefix('\u{feff}').unwrap_or(text)
}

// Whether a CSV or JSON file was written by this app, told by columns and keys only its own export
// has. A TXT file looks the same wherever it comes from.
fn is_own_export(ext: &str, content: &str) -> bool {
    match ext {
        "csv" => {
            let head = content.lines().next().unwrap_or_default();
            ["positions", "capsize"].iter().all(|column| head.contains(column))
        }
        "json" => ["\"show_image\"", "\"copy_image\"", "\"caption_size\""].iter().all(|key| content.contains(key)),
        _ => false,
    }
}

// Parses already-read bytes: the caller reads once and hashes those same bytes for the
// changed-since-preview check, so the file is never read twice.
pub(crate) fn parse_import_bytes(bytes: &[u8], path: &std::path::Path) -> Result<ImportData, String> {
    let content = String::from_utf8(bytes.to_vec()).map_err(|_| "the file is not valid UTF-8 text".to_string())?;
    // An editor's byte-order mark would otherwise stick to the first heading or break the JSON.
    let content = strip_bom(&content);
    let ext = path.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    let mut data = match ext.as_str() {
        "csv" => parse_csv_data(content),
        "json" => parse_json_data(content)?,
        _ => parse_txt(content),
    };
    // A file from an older version or another tool spells placeholders another way. In an export of
    // this app {{x}} is what the user typed, template code for example, and comes back unchanged.
    let respell = if is_own_export(&ext, content) { upgrade_placeholders } else { upgrade_imported_placeholders };
    for p in &mut data.prompts {
        p.text = respell(&p.text);
        for v in &mut p.variants {
            *v = respell(v);
        }
    }
    if data.prompts.is_empty() {
        return Err(format!("no {} found", brand::ITEM_PLURAL));
    }
    Ok(data)
}

pub(crate) fn import_file_hash(bytes: &[u8]) -> String {
    crate::ffmpeg::hex_lower(&crate::ffmpeg::sha256(bytes))
}
