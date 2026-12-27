use super::*;

// First free [col,row] in row-major order; None if the grid is full.
pub(crate) fn first_free_cell(view: &View) -> Option<[u32; 2]> {
    first_free_cell_excluding(view, &[])
}

// The active view's grid-folder cells. Every caller that hands out a free cell in
// the active view needs these: they live outside view.layouts, so first_free_cell()
// alone cannot see them.
pub(crate) fn active_view_folder_cells(settings: &Settings) -> Vec<[u32; 2]> {
    let Some(vid) = settings.views.get(settings.active_index()).map(|v| v.id.clone()) else {
        return Vec::new();
    };
    folder_cells_in_view(settings, &vid)
}

// The cells and member ids of one view's grid folders, read once. Both live outside
// view.layouts, so every layout rebuild or batch placement has to exclude them.
pub(crate) fn view_folder_sets(
    settings: &Settings,
    view_id: &str,
) -> (std::collections::HashSet<(u32, u32)>, std::collections::HashSet<String>) {
    let cells = folder_cells_in_view(settings, view_id).into_iter().map(|c| (c[0], c[1])).collect();
    (cells, folder_members_in_view(settings, view_id))
}

// Same, but also treats `extra` cells (e.g. another grid folder's own cell, which
// lives outside view.layouts) as taken. Without this, a cell handed out here could
// coincide with a folder's cell: the tile would save fine but never draw, since
// the renderer gives a folder priority over whatever else sits on its cell.
pub(crate) fn first_free_cell_excluding(view: &View, extra: &[[u32; 2]]) -> Option<[u32; 2]> {
    let key = grid_key(view.cols, view.rows);
    let empty = HashMap::new();
    let layout = view.layouts.get(&key).unwrap_or(&empty);
    let mut occupied: std::collections::HashSet<[u32; 2]> = layout.values().cloned().collect();
    occupied.extend(extra.iter().cloned());
    for row in 0..view.rows {
        for col in 0..view.cols {
            if !occupied.contains(&[col, row]) {
                return Some([col, row]);
            }
        }
    }
    None
}

// Places every id from ids not already in layout into a free cell, counting extra_occupied
// (e.g. a grid folder's own cell) as taken. All-or-nothing: if there is no room for every
// id, nothing is placed and layout is unchanged, so a caller that already removed the ids
// elsewhere can react. folder_members are ids already inside a grid folder of this view:
// they need no cell and never get a layout entry, and a stray entry for one is dropped once
// the batch fits, so an inconsistent old save heals.
pub(crate) fn place_ids_in_view(
    layout: &mut std::collections::HashMap<String, [u32; 2]>,
    ids: &[String],
    cols: u32,
    rows: u32,
    extra_occupied: &std::collections::HashSet<(u32, u32)>,
    folder_members: &std::collections::HashSet<String>,
) -> bool {
    let mut occupied: std::collections::HashSet<(u32, u32)> =
        layout.values().map(|c| (c[0], c[1])).collect();
    occupied.extend(extra_occupied.iter().copied());
    let (need, free) = view_capacity(layout, ids, cols, rows, extra_occupied, folder_members);
    if need > free {
        return false;
    }
    for id in ids {
        if folder_members.contains(id.as_str()) {
            layout.remove(id.as_str());
            continue;
        }
        if layout.contains_key(id) {
            continue;
        }
        'find: for row in 0..rows {
            for col in 0..cols {
                if !occupied.contains(&(col, row)) {
                    layout.insert(id.clone(), [col, row]);
                    occupied.insert((col, row));
                    break 'find;
                }
            }
        }
    }
    true
}

// The one capacity accounting for a placement: how many of ids still need a cell, and how
// many cells are free once the layout and extra_occupied are counted.
fn view_capacity(
    layout: &std::collections::HashMap<String, [u32; 2]>,
    ids: &[String],
    cols: u32,
    rows: u32,
    extra_occupied: &std::collections::HashSet<(u32, u32)>,
    folder_members: &std::collections::HashSet<String>,
) -> (usize, usize) {
    let mut occupied: std::collections::HashSet<(u32, u32)> =
        layout.values().map(|c| (c[0], c[1])).collect();
    occupied.extend(extra_occupied.iter().copied());
    let need = ids
        .iter()
        .filter(|id| !folder_members.contains(id.as_str()) && !layout.contains_key(id.as_str()))
        .count();
    let free = (cols as usize * rows as usize).saturating_sub(occupied.len());
    (need, free)
}

// Same accounting `place_ids_in_view` does internally, so a caller that just got
// `false` back can tell the user how many cells are still missing.
pub(crate) fn view_capacity_deficit(
    layout: &std::collections::HashMap<String, [u32; 2]>,
    ids: &[String],
    cols: u32,
    rows: u32,
    extra_occupied: &std::collections::HashSet<(u32, u32)>,
    folder_members: &std::collections::HashSet<String>,
) -> usize {
    let (need, free) = view_capacity(layout, ids, cols, rows, extra_occupied, folder_members);
    need.saturating_sub(free)
}

// Drops ids from every layout size a view has had and from its members list: the source
// side of a cross-view move (batch_prompts "moveView") once the target accepted the ids.
pub(crate) fn strip_ids_from_view(view: &mut View, ids: &[String]) {
    for layout in view.layouts.values_mut() {
        for id in ids {
            layout.remove(id);
        }
    }
    view.members.retain(|m| !ids.contains(m));
}

// The folder half of leaving a view: the ids come out of that view's grid folders. A folder left
// with one member dissolves and that member gets a cell, so this runs after the ids gave up theirs.
pub(crate) fn take_ids_out_of_view_folders(settings: &mut Settings, view_id: &str, ids: &[String]) {
    let mut touched: Vec<String> = Vec::new();
    for folder in settings.tile_folders.iter_mut().filter(|f| f.view_id == view_id) {
        let had = folder.members.len();
        folder.members.retain(|m| !ids.contains(m));
        if folder.members.len() < had {
            touched.push(folder.id.clone());
        }
    }
    if touched.is_empty() {
        return;
    }
    // Only folders this action shrank are settled; any other keeps its members as they are.
    let settling: Vec<TileFolder> =
        settings.tile_folders.iter().filter(|f| f.members.len() >= 2 || touched.contains(&f.id)).cloned().collect();
    settle_lone_folder_members(&mut settings.views, &settling);
    settings.tile_folders.retain(|f| f.members.len() >= 2 || !touched.contains(&f.id));
}

// Mutation and save core for batch_prompts' addView, removeView and moveView, free of
// AppHandle so the rollback is unit-testable. save commits settings like save_settings does
// and reports whether it landed; on false this restores the views and grid folders and reports
// "save-failed", the contract batch_prompts gives its other actions. A missing view is a
// silent no-op. An empty source on a move means "out of every other view", for a caller that
// keeps one placement per prompt and does not know where the ids sit.
pub(crate) fn apply_view_batch_action(
    settings: &mut Settings,
    action: &str,
    ids: &[String],
    view_id: &str,
    from_view_id: &str,
    mut save: impl FnMut(&Settings) -> bool,
) -> Result<(), String> {
    // A grid folder occupies a cell via tile_folders, outside view.layouts. Read both sets before
    // views is borrowed mutably.
    let (folder_cells, folder_members) = view_folder_sets(settings, view_id);
    match action {
        "addView" | "removeView" => {
            let Some(vidx) = settings.views.iter().position(|v| v.id == view_id) else {
                return Ok(());
            };
            let before = settings.views.clone();
            let before_folders = settings.tile_folders.clone();
            if action == "removeView" {
                // Every grid size the view has had, like the source side of a move: a placement
                // left in another size would come back when the grid is switched. No empty layout
                // entry is created for a size that never had one.
                strip_ids_from_view(&mut settings.views[vidx], ids);
                take_ids_out_of_view_folders(settings, view_id, ids);
            } else {
                let (cols, rows) = (settings.views[vidx].cols, settings.views[vidx].rows);
                let key = grid_key(cols, rows);
                let layout = settings.views[vidx].layouts.entry(key).or_default();
                if !place_ids_in_view(layout, ids, cols, rows, &folder_cells, &folder_members) {
                    let deficit = view_capacity_deficit(layout, ids, cols, rows, &folder_cells, &folder_members);
                    // The empty layout entry created above must not linger to be saved later.
                    settings.views = before;
                    return Err(format!("view-full:{deficit}"));
                }
                for id in ids {
                    if !settings.views[vidx].members.iter().any(|m| m == id) {
                        settings.views[vidx].members.push(id.clone());
                    }
                }
            }
            if !save(settings) {
                settings.views = before;
                settings.tile_folders = before_folders;
                return Err("save-failed".into());
            }
            Ok(())
        }
        // Both layouts change in the same in-memory settings before the single save, so a failure
        // or crash is seen only before or after the whole move, never midway.
        "moveView" => {
            let to_idx = settings.views.iter().position(|v| v.id == view_id);
            let known = from_view_id.is_empty() || settings.views.iter().any(|v| v.id == from_view_id);
            let (Some(to_idx), true) = (to_idx, known) else {
                return Ok(());
            };
            let sources: Vec<(usize, String)> = settings
                .views
                .iter()
                .enumerate()
                .filter(|(i, v)| *i != to_idx && (from_view_id.is_empty() || v.id == from_view_id))
                .map(|(i, v)| (i, v.id.clone()))
                .collect();
            let before = settings.views.clone();
            let before_folders = settings.tile_folders.clone();
            let (cols, rows) = (settings.views[to_idx].cols, settings.views[to_idx].rows);
            let key = grid_key(cols, rows);
            let layout = settings.views[to_idx].layouts.entry(key).or_default();
            // All-or-nothing - only drop the source placement once the
            // target has durably accepted every id.
            if !place_ids_in_view(layout, ids, cols, rows, &folder_cells, &folder_members) {
                let deficit = view_capacity_deficit(layout, ids, cols, rows, &folder_cells, &folder_members);
                settings.views = before;
                return Err(format!("view-full:{deficit}"));
            }
            for id in ids {
                if !settings.views[to_idx].members.iter().any(|m| m == id) {
                    settings.views[to_idx].members.push(id.clone());
                }
            }
            for (idx, source) in &sources {
                strip_ids_from_view(&mut settings.views[*idx], ids);
                take_ids_out_of_view_folders(settings, source, ids);
            }
            if !save(settings) {
                settings.views = before;
                settings.tile_folders = before_folders;
                return Err("save-failed".into());
            }
            Ok(())
        }
        _ => Ok(()),
    }
}
