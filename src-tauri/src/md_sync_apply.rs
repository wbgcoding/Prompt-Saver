use super::*;

// Reading a file back: front matter onto a prompt, plus placing it in views and folders.

#[cfg(test)]
pub(crate) fn apply_md_to_prompt(base: &Prompt, content: &str) -> Option<Prompt> {
    apply_md_with_tags(base, content, &HashMap::new())
}

// `known` is the library's tag casing, so a tag spelled differently in the file lands
// on the casing the library already uses.
pub(crate) fn apply_md_with_tags(base: &Prompt, content: &str, known: &HashMap<String, String>) -> Option<Prompt> {
    let (fields, body) = parse_frontmatter(content)?;
    if !md_is_ours(&fields) {
        return None;
    }
    let mut p = base.clone();
    if let Some(v) = fields.get("name") {
        p.name.clone_from(v);
    }
    if let Some(v) = fields.get("color") {
        // Same rule as every in-app entry point: #rrggbb or empty. A hand-typed colour that is
        // neither leaves the prompt's colour as it was instead of storing junk.
        if let Ok(c) = valid_tag_color(v) {
            p.color = c;
        }
    }
    if let Some(v) = fields.get("tags") {
        // A hand-written file is an entry point like any other: a bad tag is dropped,
        // it never costs the whole file its text.
        p.tags = lenient_import_tags(v.split(',').map(str::to_string).collect(), known);
    }
    if let Some(v) = fields.get("notes") {
        p.notes = if fields.contains_key("notes_enc") { md_unescape_notes(v) } else { v.clone() };
    }
    // Media by reference. An absent field (older or hand-written file) leaves what the prompt
    // has; present but empty means "no file" and clears it. Embedded image data cannot be
    // expressed here.
    // The strings are kept as written, a network spelling included: the synced file is the
    // user's own, and blanking one would drop it from the prompt on the next export. Every
    // place that opens, copies or probes a path asks the network gate itself.
    if let Some(v) = fields.get("file") {
        p.file_path = v.clone();
    }
    if let Some(v) = fields.get("icon") {
        p.icon_path = v.clone();
    }
    if let Some(v) = fields.get("pdf_page") {
        // A garbled page number is ignored rather than reset to 0: page 0 is a valid
        // value, so guessing it would silently move the reader to the front page.
        if let Ok(n) = v.trim().parse::<u32>() {
            p.pdf_page = n;
        }
    }
    // The writer closes the body with a newline; keeping it out of the stored text is
    // what stops every round trip through the folder from adding another blank line.
    let body = body.strip_suffix('\n').unwrap_or(&body);
    // Entries 2..n ride along in the body and are split out here; the variants: header count is
    // never consulted, so a stale count after a hand-edit is harmless. rotate_mode is not part
    // of this sync (like favorite, hotkey and font).
    let (text, variants) = split_variants(body);
    // A file written by an older version holds another placeholder spelling. {{x}} is what the user
    // typed and stays: turning it into a placeholder here would change the prompt on every device.
    p.text = upgrade_placeholders(&text);
    p.variants = sanitize_variants(variants.iter().map(|v| upgrade_placeholders(v)).collect());
    // A hand-edit that removed every `<!-- next -->` marker must not leave a
    // "random" mode stranded on an empty list: the same invariant
    // sanitize_rotate_mode already enforces for every other entry point.
    p.rotate_mode = sanitize_rotate_mode(p.rotate_mode.clone(), &p.variants);
    p.rotate_auto = sanitize_rotate_auto(p.rotate_auto, &p.variants);
    Some(p)
}

// The incoming half of the six placement fields. Unlike apply_md_to_prompt these land on
// Settings: a view or folder is found by name (ids mean nothing across machines) and
// created if unseen. Every part is best-effort, so one malformed field never aborts the
// file. Returns (grid_placed, folders_touched, view_renamed): grid_placed tells the caller to skip the
// "active view, first free cell" fallback (it is set unless the grid fields were absent or
// unusable); folders_touched says a tile or float folder was created, joined or left and
// needs a normalize pass; view_renamed says only a known view took a new name, which dirties the
// settings without placing the prompt. They are independent, since a float_folder join or leave carries
// no grid fields.
//
// A field that is present but empty ("tile_folder: ") is a deliberate "not in a folder any
// more": prompt_to_md always writes all six, so empty never means "file predates the
// feature". It must actively leave the folder this machine still has the prompt in, or the
// stale membership would be re-asserted by this machine's next write and re-joined by the
// other on the next poll.
pub(crate) fn apply_md_placement(settings: &mut Settings, prompt_id: &str, fields: &HashMap<String, String>) -> (bool, bool, bool) {
    settings.sync_file_cells.remove(prompt_id);
    let mut folders_touched = false;
    if let Some(raw) = fields.get("float_folder") {
        let name = raw.trim();
        // An empty value alone only says the other machine has the prompt in no folder (a machine
        // that never had one writes that too, and so does a version from before the marker), so it
        // changes nothing here. Only the marker carries a real removal.
        let touched = if !name.is_empty() {
            let joined = sync_join_float_folder(settings, prompt_id, name);
            if joined {
                settings.sync_float_members.insert(prompt_id.to_string());
            }
            joined
        } else if fields.contains_key("float_folder_removed") {
            settings.sync_float_members.remove(prompt_id);
            sync_leave_float_folder(settings, prompt_id)
        } else {
            false
        };
        if touched {
            folders_touched = true;
        }
    }
    let (view_name, cols, rows, cell) = sync_parse_view_grid_cell(fields);
    let file_view_id = fields.get("view_id").map(|s| s.trim()).unwrap_or("");
    let mut renamed = false;
    if let Some(raw) = fields.get("tile_folder") {
        let name = raw.trim();
        if name.is_empty() {
            if sync_leave_tile_folder(settings, prompt_id) {
                folders_touched = true;
            }
        } else {
            let color = fields.get("tile_folder_color").map(|s| s.as_str()).unwrap_or("");
            let view_id = if view_name.trim().is_empty() {
                settings.active_view.clone()
            } else {
                let (id, r) = sync_resolve_view(settings, file_view_id, view_name, cols, rows);
                renamed |= r;
                id
            };
            if sync_join_tile_folder(settings, prompt_id, name, color, &view_id, cell) {
                folders_touched = true;
                // The key is always written, so an empty value means the folder has no
                // colour on that machine: a cleared colour has to spread as well.
                if fields.get("tile_folder_color").is_some_and(|c| c.trim().is_empty()) {
                    if let Some(f) = settings.tile_folders.iter_mut().find(|f| f.members.iter().any(|m| m == prompt_id)) {
                        f.color.clear();
                    }
                }
                return (true, folders_touched, renamed);
            }
            // An unusable folder name (too long, control characters only) falls
            // through to plain grid placement below instead of leaving a
            // brand-new prompt with nowhere to land at all.
        }
    }
    if view_name.trim().is_empty() || cell.is_none() {
        if !view_name.trim().is_empty() && !file_view_id.is_empty() {
            // No tile to seat, but the file may still carry the view's new name.
            renamed |= sync_rename_known_view(settings, file_view_id, view_name);
        }
        return (false, folders_touched, renamed);
    }
    let (view_id, _) = sync_resolve_view(settings, file_view_id, view_name, cols, rows);
    let wanted = cell.unwrap();
    sync_place_in_view(settings, prompt_id, &view_id, wanted);
    sync_note_file_cell(settings, prompt_id, &view_id, fields, wanted);
    (true, folders_touched, renamed)
}

// Keeps the file's grid and cell when this machine could not use them as written.
fn sync_note_file_cell(settings: &mut Settings, prompt_id: &str, view_id: &str, fields: &HashMap<String, String>, wanted: [u32; 2]) {
    let Some(view) = settings.views.iter().find(|v| v.id == view_id) else { return };
    let key = grid_key(view.cols, view.rows);
    let Some(local) = view.layouts.get(&key).and_then(|m| m.get(prompt_id)).copied() else { return };
    let file_grid = fields.get("grid").map(|g| g.trim().to_string()).filter(|g| !g.is_empty()).unwrap_or_else(|| key.clone());
    if file_grid == key && local == wanted {
        return;
    }
    let record = SyncFileCell {
        view: view.name.trim().to_string(),
        file_grid,
        file_cell: format!("{},{}", wanted[0], wanted[1]),
        local_grid: key,
        local_cell: local,
    };
    settings.sync_file_cells.insert(prompt_id.to_string(), record);
}

// Parses the "view" / "grid" / "cell" trio out of an incoming file's header. An
// unparsable `grid` falls back to the app's own default size (only matters when
// the view has to be created); an unparsable `cell` is None, not a wrong guess.
pub(crate) fn sync_parse_view_grid_cell(fields: &HashMap<String, String>) -> (&str, u32, u32, Option<[u32; 2]>) {
    let view = fields.get("view").map(|s| s.as_str()).unwrap_or("");
    let (cols, rows) = fields
        .get("grid")
        .and_then(|g| g.split_once('x'))
        .and_then(|(c, r)| Some((c.trim().parse().ok()?, r.trim().parse().ok()?)))
        .unwrap_or((default_cols(), default_rows()));
    let cell = fields
        .get("cell")
        .and_then(|c| c.split_once(','))
        .and_then(|(x, y)| Some([x.trim().parse().ok()?, y.trim().parse().ok()?]));
    (view, cols, rows, cell)
}

pub(crate) fn folder_cells_in_view(settings: &Settings, view_id: &str) -> Vec<[u32; 2]> {
    settings.tile_folders.iter().filter(|f| f.view_id == view_id).map(|f| f.cell).collect()
}

// Every id already inside one of this view's grid folders. These sit on the folder's cell
// (see folder_cells_in_view), not in the view's layout, so place_ids_in_view and
// view_capacity_deficit must not count them.
pub(crate) fn folder_members_in_view(settings: &Settings, view_id: &str) -> std::collections::HashSet<String> {
    settings
        .tile_folders
        .iter()
        .filter(|f| f.view_id == view_id)
        .flat_map(|f| f.members.iter().cloned())
        .collect()
}

// The exact incoming cell wins when nothing else sits there on this machine; otherwise the
// first free cell stands in, as for a new tile. The prompt's own existing entry at that cell
// is not a collision, or re-importing a matching placement (only the text changed
// elsewhere) would bounce the tile to another cell on every edit. Bounds-checked against
// the view's own size, which may differ from the sender's: a view takes its incoming grid
// size only at creation (sync_find_or_create_view).
pub(crate) fn sync_resolve_cell(settings: &Settings, view_id: &str, prompt_id: &str, wanted: [u32; 2]) -> Option<[u32; 2]> {
    let view = settings.views.iter().find(|v| v.id == view_id)?;
    let folder_cells = folder_cells_in_view(settings, view_id);
    let key = grid_key(view.cols, view.rows);
    let fits = wanted[0] < view.cols
        && wanted[1] < view.rows
        && !folder_cells.contains(&wanted)
        && !view
            .layouts
            .get(&key)
            .map(|m| m.iter().any(|(pid, c)| pid != prompt_id && *c == wanted))
            .unwrap_or(false);
    if fits { Some(wanted) } else { first_free_cell_excluding(view, &folder_cells) }
}

// Mirrors the frontend's placeTile(): with multiViewPrompt off (default) a prompt lives in
// exactly one view. Without stripping the others, re-importing a matching placement
// duplicated the prompt across every view it was ever placed in on any machine. With the
// flag on, multiple placements are legitimate and left alone.
pub(crate) fn sync_place_in_view(settings: &mut Settings, prompt_id: &str, view_id: &str, wanted: [u32; 2]) {
    let Some(cell) = sync_resolve_cell(settings, view_id, prompt_id, wanted) else {
        // No free cell in a full view: the prompt still joins it as a member without a cell
        // (shown as overflow), or it would belong to no view and never show.
        if !settings.views.iter().any(|v| v.members.iter().any(|m| m == prompt_id)) {
            if let Some(view) = settings.views.iter_mut().find(|v| v.id == view_id) {
                view.members.push(prompt_id.to_string());
            }
        }
        return;
    };
    let multi_view = settings.ui_flags.get("multiViewPrompt") == Some(&true);
    if !multi_view {
        for v in settings.views.iter_mut() {
            if v.id != view_id {
                for layout in v.layouts.values_mut() {
                    layout.remove(prompt_id);
                }
                v.members.retain(|m| m != prompt_id);
            }
        }
    }
    let Some(view) = settings.views.iter_mut().find(|v| v.id == view_id) else { return };
    let key = grid_key(view.cols, view.rows);
    view.layouts.entry(key).or_default().insert(prompt_id.to_string(), cell);
    if !view.members.iter().any(|m| m == prompt_id) {
        view.members.push(prompt_id.to_string());
    }
}

// The local view a file's view id stands for: a view with that very id, or the one an earlier
// file's name matched it to.
fn sync_known_view(settings: &Settings, file_view_id: &str) -> Option<String> {
    if settings.views.iter().any(|v| v.id == file_view_id) {
        return Some(file_view_id.to_string());
    }
    settings.views.iter().find(|v| v.sync_ids.iter().any(|s| s == file_view_id)).map(|v| v.id.clone())
}

// A view whose id is known here takes the name the file carries (a rename on the other
// machine). Not when another view already has that name: two views of one name would be
// matched wrongly from then on.
fn sync_rename_known_view(settings: &mut Settings, file_view_id: &str, name: &str) -> bool {
    let name = name.trim();
    let Some(local) = sync_known_view(settings, file_view_id) else { return false };
    if name.is_empty() || settings.views.iter().any(|v| v.id != local && v.name.trim() == name) {
        return false;
    }
    match settings.views.iter_mut().find(|v| v.id == local) {
        Some(v) if v.name.trim() != name => {
            v.name = name.to_string();
            true
        }
        _ => false,
    }
}

// The local view for an incoming file's view: by id first (renaming it when the name moved),
// by name for a file without an id or an id this machine has not met, else a new view that
// takes the file's id so a later rename finds it. The flag says a rename happened.
pub(crate) fn sync_resolve_view(settings: &mut Settings, file_view_id: &str, name: &str, cols: u32, rows: u32) -> (String, bool) {
    if !file_view_id.is_empty() && sync_safe_id(file_view_id) {
        if let Some(local) = sync_known_view(settings, file_view_id) {
            let renamed = sync_rename_known_view(settings, file_view_id, name);
            return (local, renamed);
        }
        if let Some(v) = settings.views.iter_mut().find(|v| v.name.trim() == name.trim()) {
            if v.sync_ids.len() < 16 {
                v.sync_ids.push(file_view_id.to_string());
            }
            return (v.id.clone(), false);
        }
        if settings.views.len() < MAX_VIEWS {
            let id = sync_find_or_create_view(settings, name, cols, rows);
            if let Some(v) = settings.views.iter_mut().find(|v| v.id == id) {
                v.id = file_view_id.to_string();
            }
            return (file_view_id.to_string(), false);
        }
    }
    (sync_find_or_create_view(settings, name, cols, rows), false)
}

// Finds a view by NAME or creates one at the incoming grid size (clamped like
// every other view creation). Used for a file without a view id; with one,
// `sync_resolve_view` goes by id first.
pub(crate) fn sync_find_or_create_view(settings: &mut Settings, name: &str, cols: u32, rows: u32) -> String {
    if let Some(v) = settings.views.iter().find(|v| v.name.trim() == name.trim()) {
        return v.id.clone();
    }
    if settings.views.len() >= MAX_VIEWS {
        return settings.active_view.clone();
    }
    let id = gen_id();
    settings.views.push(View {
        id: id.clone(),
        name: name.trim().to_string(),
        cols: cols.clamp(GRID_MIN, GRID_MAX),
        rows: rows.clamp(GRID_MIN, GRID_MAX),
        layouts: HashMap::new(),
        color: String::new(),
        members: Vec::new(),
        sync_ids: Vec::new(),
    });
    id
}

// Removes a prompt from every grid folder it is in: the leave half of an explicit-empty
// tile_folder field, and the first step of a re-join (moving folders is leave then join).
// Returns whether it removed anything, so a no-op leave is not persisted as a change.
pub(crate) fn sync_leave_tile_folder(settings: &mut Settings, prompt_id: &str) -> bool {
    let mut removed = false;
    for folder in settings.tile_folders.iter_mut() {
        let before = folder.members.len();
        folder.members.retain(|m| m != prompt_id);
        if folder.members.len() != before {
            removed = true;
        }
    }
    removed
}

pub(crate) fn sync_leave_float_folder(settings: &mut Settings, prompt_id: &str) -> bool {
    let mut removed = false;
    for folder in settings.float_folders.iter_mut() {
        let before = folder.members.len();
        folder.members.retain(|m| m != prompt_id);
        if folder.members.len() != before {
            removed = true;
        }
    }
    removed
}

// Finds a grid folder by name or creates one: every member's file carries the same name,
// colour and place, so any one can recreate it. Mirrors save_tile_folder: the prompt
// leaves other folders first, and a folder member's own layout entry is dropped on joining.
pub(crate) fn sync_join_tile_folder(settings: &mut Settings, prompt_id: &str, name: &str, color: &str, view_id: &str, cell: Option<[u32; 2]>) -> bool {
    let Ok(name) = folder_name_of(name) else { return false };
    if name.is_empty() {
        return false;
    }
    let color = valid_tag_color(color).unwrap_or_default();
    // Match on (name, view_id): a bare name match merges same-named folders
    // from DIFFERENT views into whichever one the scan happens to find first.
    let exists = settings.tile_folders.iter().any(|f| f.name == name && f.view_id == view_id);
    let incoming = cell;
    let wanted = cell.unwrap_or([0, 0]);
    let cell = if exists { wanted } else { sync_resolve_cell(settings, view_id, prompt_id, wanted).unwrap_or(wanted) };
    sync_leave_tile_folder(settings, prompt_id);
    // A plain join neither moves nor recolours an existing folder, so two machines disagreeing
    // about its cell or colour would rewrite every member file forever. Adopt what the file
    // says when valid: the cell only if free in that view (the folder's own cell excluded), the
    // colour only if valid.
    let mut adopt_cell = None;
    if let (true, Some(want)) = (exists, incoming) {
        let idx = settings.tile_folders.iter().position(|f| f.name == name && f.view_id == view_id);
        if let Some(i) = idx.filter(|&i| settings.tile_folders[i].cell != want) {
            let own = std::mem::replace(&mut settings.tile_folders[i].cell, [u32::MAX, u32::MAX]);
            if sync_resolve_cell(settings, view_id, prompt_id, want) == Some(want) {
                adopt_cell = Some(want);
            }
            settings.tile_folders[i].cell = own;
        }
    }
    match settings.tile_folders.iter_mut().find(|f| f.name == name && f.view_id == view_id) {
        Some(folder) => {
            folder.members.push(prompt_id.to_string());
            if let Some(c) = adopt_cell {
                folder.cell = c;
            }
            if !color.is_empty() {
                folder.color.clone_from(&color);
            }
        }
        None => settings.tile_folders.push(TileFolder {
            id: gen_id(),
            name,
            color,
            view_id: view_id.to_string(),
            cell,
            members: vec![prompt_id.to_string()],
        }),
    }
    let inside: Vec<String> = settings.tile_folders.iter().flat_map(|f| f.members.iter().cloned()).collect();
    for view in settings.views.iter_mut() {
        for layout in view.layouts.values_mut() {
            layout.retain(|pid, _| !inside.contains(pid));
        }
    }
    true
}

// Same for pill folders, but only joins a prompt that is already a floating pill on this
// machine: creating an OS pill window from a background sync poll is a machine-specific
// side effect the sync keeps out of scope (position and monitor layout differ per machine).
pub(crate) fn sync_join_float_folder(settings: &mut Settings, prompt_id: &str, name: &str) -> bool {
    if !settings.floating.contains_key(prompt_id) {
        return false;
    }
    let Ok(name) = folder_name_of(name) else { return false };
    if name.is_empty() {
        return false;
    }
    sync_leave_float_folder(settings, prompt_id);
    match settings.float_folders.iter_mut().find(|f| f.name == name) {
        Some(folder) => folder.members.push(prompt_id.to_string()),
        None => settings.float_folders.push(FloatFolder {
            id: gen_id(),
            name,
            pos: Pos { x: 100, y: 100, ..Default::default() },
            scale: default_folder_scale(),
            members: vec![prompt_id.to_string()],
        }),
    }
    true
}

// The general normalize_tile_folders/normalize_float_folders dissolve folders under 2
// members, which is wrong right after an incoming sync batch: members can arrive across
// separate poll cycles (a cloud provider gives no ordering between file writes), and
// dissolving a still-forming 1-member folder means the next member's file creates its own
// and loses it too, forever. These variants keep every other invariant (drop unknown or
// duplicate members, drop a folder whose view is gone, resolve cell collisions, cap the
// count) but dissolve only at 0 members. A folder that never grows is cleaned up when a
// non-sync path touches it.
pub(crate) fn sync_normalize_tile_folders(folders: &mut Vec<TileFolder>, prompt_ids: &[String], view_ids: &[String]) {
    crate::views::normalize_tile_folders_min(folders, prompt_ids, view_ids, 1);
}

pub(crate) fn sync_normalize_float_folders(folders: &mut Vec<FloatFolder>, prompt_ids: &[String]) {
    crate::floating::normalize_float_folders_min(folders, prompt_ids, 1);
}
