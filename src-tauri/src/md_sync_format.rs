use super::*;

// The Markdown text of one prompt file: escaping, placement header, front matter.

// A synced prompt is typed text; 8 MB is far past any real one. A bigger file in the sync
// folder is not ours and is skipped instead of being read every cycle.
pub(crate) const MAX_SYNC_MD_BYTES: u64 = 8 * 1024 * 1024;

// Text as an editor may have saved it: plain UTF-8, UTF-8 with a byte order mark, or
// UTF-16 (Windows PowerShell's default for `>`). Anything else is not text.
pub(crate) fn sync_decode_text(bytes: Vec<u8>) -> Option<String> {
    if let Some(rest) = bytes.strip_prefix(&[0xFF, 0xFE]).or_else(|| bytes.strip_prefix(&[0xFE, 0xFF])) {
        if rest.len() % 2 != 0 {
            return None;
        }
        let little = bytes[0] == 0xFF;
        let units: Vec<u16> = rest
            .as_chunks::<2>()
            .0
            .iter()
            .map(|c| if little { u16::from_le_bytes([c[0], c[1]]) } else { u16::from_be_bytes([c[0], c[1]]) })
            .collect();
        return String::from_utf16(&units).ok();
    }
    let text = String::from_utf8(bytes).ok()?;
    Some(text.strip_prefix('\u{feff}').map(str::to_string).unwrap_or(text))
}

// Refused rather than escaped: the id is also how the inbound half finds the prompt again,
// so a rewritten name would orphan the file.
pub(crate) fn sync_safe_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 64
        && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

// Header fields are one line each: flattening a stray newline is simpler and safer
// than a real multi-line frontmatter parser for what are normally short values.
pub(crate) fn md_escape_line(s: &str) -> String {
    s.replace(['\n', '\r'], " ")
}

// A name as one header line: stray spaces around it carry no meaning, and a view or folder
// named "Work " must not become a second near-duplicate of "Work" on another machine.
pub(crate) fn md_name_line(s: &str) -> String {
    md_escape_line(s).trim().to_string()
}

// A name as the app stores it: one line, no stray spaces around it. Every in-app entry point
// uses this, so what is stored is what the file carries.
pub(crate) fn sync_clean_name(s: &str) -> String {
    md_name_line(s)
}

// Notes come from a multi-line box, so a line break is real content here. A note with one
// is written escaped (\n, \r, \\) and flagged with a notes_enc line; one without stays as
// is, so older files and single-line notes (which may hold backslashes) read back
// unchanged.
pub(crate) fn md_escape_notes(s: &str) -> Option<String> {
    if !s.contains(['\n', '\r']) {
        return None;
    }
    let mut out = String::with_capacity(s.len() + 8);
    for c in s.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            _ => out.push(c),
        }
    }
    Some(out)
}

pub(crate) fn md_unescape_notes(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match chars.next() {
            Some('n') => out.push('\n'),
            Some('r') => out.push('\r'),
            Some('\\') => out.push('\\'),
            Some(other) => {
                out.push('\\');
                out.push(other);
            }
            None => out.push('\\'),
        }
    }
    out
}

// What a prompt's synced .md file's placement header lines should say:
// derived from Settings (view.layouts / tile_folders / float_folders), never
// stored on Prompt itself. An empty field means "not applicable".
#[derive(Default)]
pub(crate) struct SyncPlacement {
    pub(crate) view: String,
    /// The id the view is known by across machines (see `sync_view_id_out`).
    pub(crate) view_id: String,
    pub(crate) grid: String,
    pub(crate) cell: String,
    pub(crate) tile_folder: String,
    pub(crate) tile_folder_color: String,
    pub(crate) float_folder: String,
    /// The prompt was in a pill folder on this machine and is not any more: the one case where an
    /// empty `float_folder` means "left it" and not just "has none here".
    pub(crate) float_removed: bool,
}

// Views have their own size on every machine, so a file can name a cell this machine does not
// have (or one that is taken here), and the tile lands on a stand-in cell. Writing the prompt
// back would then send the stand-in to the machine that chose the real cell and move its tile.
// This record keeps what the file said next to what this machine did with it: as long as the
// local tile still sits on the stand-in it was given, the file keeps the original grid and
// cell. A tile moved here, or a view resized here, ends the record, and the local placement is
// what travels from then on. The record lives in the settings (`sync_file_cells`), so it
// survives a restart.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct SyncFileCell {
    pub(crate) view: String,
    pub(crate) file_grid: String,
    pub(crate) file_cell: String,
    pub(crate) local_grid: String,
    pub(crate) local_cell: [u32; 2],
}

// A grid-folder member has no view.layouts entry (save_tile_folder drops it on joining),
// so its view/grid/cell describe the folder's placement and every member's file says the
// same; they are all rewritten when the folder moves. Float-folder membership is a
// separate axis: only membership syncs, never the folder's desktop pixel position or
// scale, which is per-machine.
pub(crate) fn sync_placement_for(p: &Prompt, settings: &Settings) -> SyncPlacement {
    let float_folder = settings
        .float_folders
        .iter()
        .find(|f| f.members.iter().any(|m| m == &p.id))
        .map(|f| f.name.clone())
        .unwrap_or_default();
    let float_removed = float_folder.is_empty() && settings.sync_float_members.contains(&p.id);
    if let Some(tf) = settings.tile_folders.iter().find(|f| f.members.iter().any(|m| m == &p.id)) {
        let view = settings.views.iter().find(|v| v.id == tf.view_id);
        return SyncPlacement {
            view: view.map(|v| v.name.clone()).unwrap_or_default(),
            view_id: view.map(|v| sync_view_id_out(settings, &v.id)).unwrap_or_default(),
            grid: view.map(|v| grid_key(v.cols, v.rows)).unwrap_or_default(),
            cell: format!("{},{}", tf.cell[0], tf.cell[1]),
            tile_folder: tf.name.clone(),
            tile_folder_color: tf.color.clone(),
            float_folder,
            float_removed,
        };
    }
    // Only the CURRENT grid size's saved layout: a view can hold one placement
    // per size it has ever been resized to, but only the one matching its live
    // cols/rows is "where the user sees it right now."
    for view in &settings.views {
        let key = grid_key(view.cols, view.rows);
        if let Some(cell) = view.layouts.get(&key).and_then(|m| m.get(&p.id)) {
            let kept = settings
                .sync_file_cells
                .get(&p.id)
                .filter(|r| r.view == view.name.trim() && r.local_grid == key && r.local_cell == *cell)
                .cloned();
            if let Some(r) = kept {
                return SyncPlacement {
                    view: view.name.clone(),
                    view_id: sync_view_id_out(settings, &view.id),
                    grid: r.file_grid,
                    cell: r.file_cell,
                    tile_folder: String::new(),
                    tile_folder_color: String::new(),
                    float_folder,
                    float_removed,
                };
            }
            return SyncPlacement {
                view: view.name.clone(),
                view_id: sync_view_id_out(settings, &view.id),
                grid: key,
                cell: format!("{},{}", cell[0], cell[1]),
                tile_folder: String::new(),
                tile_folder_color: String::new(),
                float_folder,
                float_removed,
            };
        }
    }
    SyncPlacement {
        view: String::new(),
        view_id: String::new(),
        grid: String::new(),
        cell: String::new(),
        tile_folder: String::new(),
        tile_folder_color: String::new(),
        float_folder,
        float_removed,
    }
}

pub(crate) fn prompt_to_md(p: &Prompt, placement: &SyncPlacement) -> String {
    prompt_to_md_impl(p, placement, false)
}

// The id a view carries in a file. A view this machine matched by name to another machine's
// id writes the smallest of the two, so both machines settle on the same one instead of each
// adopting the other's; any other view writes its own.
pub(crate) fn sync_view_id_out(settings: &Settings, local: &str) -> String {
    settings
        .views
        .iter()
        .find(|v| v.id == local)
        .and_then(|v| {
            v.sync_ids.iter().filter(|foreign| !settings.views.iter().any(|o| &o.id == *foreign)).chain(std::iter::once(&v.id)).min().cloned()
        })
        .unwrap_or_else(|| local.to_string())
}

// Whether a file's content is what this machine would write for the prompt, in today's
// format or the one before notes and a trailing newline round-tripped. Without the second
// form every file an older version wrote would read as an edit by someone else after the
// update.
pub(crate) fn sync_md_matches(p: &Prompt, placement: &SyncPlacement, content: &str) -> bool {
    prompt_to_md_form(p, placement, false, true) == content
        || prompt_to_md_form(p, placement, true, false) == content
        || prompt_to_md_form(p, placement, false, false) == content
}

pub(crate) fn prompt_to_md_impl(p: &Prompt, placement: &SyncPlacement, legacy: bool) -> String {
    prompt_to_md_form(p, placement, legacy, !legacy)
}

// `view_id_line`: files written before the view id existed have no such line.
pub(crate) fn prompt_to_md_form(p: &Prompt, placement: &SyncPlacement, legacy: bool, view_id_line: bool) -> String {
    let view_id = if view_id_line && !placement.view_id.is_empty() { format!("view_id: {}\n", md_escape_line(&placement.view_id)) } else { String::new() };
    let (notes, notes_enc) = match (legacy, md_escape_notes(&p.notes)) {
        (false, Some(escaped)) => (escaped, "notes_enc: escaped\n"),
        _ => (md_escape_line(&p.notes), ""),
    };
    let tags = p.tags.iter().map(|t| md_escape_line(t)).collect::<Vec<_>>().join(", ");
    // variants is informational only and never read back: apply_md_to_prompt re-derives the
    // list from the body's VARIANT_SEP markers. The four required fields (name/color/tags/notes,
    // md_is_ours()) are fixed; variants and the six placement fields are additive, which
    // md_is_ours() tolerates.
    let mut out = format!(
        "---\nname: {}\ncolor: {}\ntags: {}\nnotes: {}\n{}variants: {}\nview: {}\n{}grid: {}\ncell: {}\ntile_folder: {}\ntile_folder_color: {}\nfloat_folder: {}\n{}file: {}\nicon: {}\npdf_page: {}\n---\n",
        md_name_line(&p.name),
        md_escape_line(&p.color),
        tags,
        notes,
        notes_enc,
        p.variants.len(),
        md_name_line(&placement.view),
        view_id,
        placement.grid,
        placement.cell,
        md_name_line(&placement.tile_folder),
        placement.tile_folder_color,
        md_name_line(&placement.float_folder),
        if placement.float_removed { "float_folder_removed: 1\n" } else { "" },
        md_escape_line(&p.file_path),
        md_escape_line(&p.icon_path),
        p.pdf_page,
    );
    let text = join_variants(&p.text, &p.variants);
    out.push_str(&text);
    // The newline closing the body always belongs to the file: a text that ends with
    // one gets a second, and apply_md_to_prompt takes exactly one off again.
    if !text.is_empty() && (!legacy || !text.ends_with('\n')) {
        out.push('\n');
    }
    out
}

// `None` means "not a file this feature wrote" (no opening `---` header): the
// caller leaves such files alone rather than guessing at a malformed one.
pub(crate) fn parse_frontmatter(content: &str) -> Option<(HashMap<String, String>, String)> {
    let content = content.strip_prefix('\u{feff}').unwrap_or(content);
    // An editor or Git may have converted the line endings: the text is read as if it had not.
    let content = content.replace("\r\n", "\n");
    let mut lines = content.split('\n');
    if lines.next()? != "---" {
        return None;
    }
    let mut fields = HashMap::new();
    let mut body_lines: Vec<&str> = Vec::new();
    let mut in_header = true;
    for line in lines {
        if in_header {
            if line == "---" {
                in_header = false;
                continue;
            }
            if let Some(idx) = line.find(':') {
                let (key, raw) = (line[..idx].trim(), &line[idx + 1..]);
                // Only the one space the writer puts after the colon goes from the notes: the
                // spaces a note starts or ends with belong to it, and the machines would
                // disagree about the text for good if the reader dropped them.
                let value = if key == "notes" { raw.strip_prefix(' ').unwrap_or(raw) } else { raw.trim() };
                fields.insert(key.to_string(), value.to_string());
            }
        } else {
            body_lines.push(line);
        }
    }
    if in_header {
        return None; // closing --- never found
    }
    Some((fields, body_lines.join("\n")))
}

// A file only counts as ours when it carries the FULL header this feature writes.
// A user's own note (Obsidian, Jekyll, …) also opens with `---`; importing one and
// then rewriting it would destroy their own frontmatter fields.
pub(crate) fn md_is_ours(fields: &HashMap<String, String>) -> bool {
    ["name", "color", "tags", "notes"].iter().all(|k| fields.contains_key(*k))
}
