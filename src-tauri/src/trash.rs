use super::*;

// ---------- Trash ----------

// What one row of the trash dialog reads, and nothing more: the dialog draws no
// picture, so the stored images (hundreds of kilobytes each) never travel. `text`
// is a short preview; a confidential entry's preview stays empty, since its stored
// text is ciphertext.
#[derive(Serialize)]
pub(crate) struct TrashRow {
    pub(crate) id: String,
    pub(crate) name: String,
    pub(crate) text: String,
    pub(crate) file_path: String,
    pub(crate) icon_path: String,
    pub(crate) copy_image: bool,
    pub(crate) has_image: bool,
    pub(crate) trashed_at: u64,
}

pub(crate) const TRASH_PREVIEW_CHARS: usize = 400;

pub(crate) fn trash_rows(trash: &[Prompt]) -> Vec<TrashRow> {
    trash
        .iter()
        .map(|p| TrashRow {
            id: p.id.clone(),
            name: p.name.clone(),
            text: if p.secret { String::new() } else { p.text.chars().take(TRASH_PREVIEW_CHARS).collect() },
            file_path: p.file_path.clone(),
            icon_path: p.icon_path.clone(),
            copy_image: p.copy_image,
            has_image: !p.image.is_empty(),
            trashed_at: p.trashed_at,
        })
        .collect()
}

#[tauri::command]
pub(crate) async fn list_trash(state: State<'_, Db>) -> Result<Vec<TrashRow>, String> {
    Ok(trash_rows(&lock(&state).trash))
}

// Seats a restored prompt in the active view: a free cell when there is one, and
// membership either way (a member without a cell shows as overflow, never lost).
pub(crate) fn seat_restored_in_active_view(settings: &mut Settings, id: &str) {
    let folder_cells = active_view_folder_cells(settings);
    let view = settings.active_view_mut();
    if let Some(cell) = first_free_cell_excluding(view, &folder_cells) {
        let key = grid_key(view.cols, view.rows);
        view.layouts.entry(key).or_default().insert(id.to_string(), cell);
    }
    if !view.members.iter().any(|m| m == id) {
        view.members.push(id.to_string());
    }
}

// Moves a trashed prompt back onto the active view and persists it. On a failed
// write the store is put back exactly as it was: the rollback copy is the FULL
// settings (never the window copy, which lacks the sealed backup password), so a failed restore
// cannot strip it from the live store.
pub(crate) fn restore_trashed_core(store: &mut Store, id: &str, save: impl FnOnce(&Store) -> bool) -> Result<(), String> {
    let Some(pos) = store.trash.iter().position(|p| p.id == id) else {
        return Err("not-found".into());
    };
    let original_settings = store.settings.clone();
    let mut p = store.trash.remove(pos);
    let original_trashed_at = p.trashed_at;
    let original_id = p.id.clone();
    p.trashed_at = 0;
    crate::md_sync::sync_owe_unmark(&mut store.settings, id);
    store.settings.sync_off_deletes.retain(|x| x != id);
    // A live prompt with this id (an older import brought it back) would make the write refuse a
    // second row of that id for good: the restored copy takes a new one.
    if store.prompts.iter().any(|q| q.id == p.id) {
        p.id = gen_id();
    }
    // A trash entry from before the placeholder spelling changed comes back readable.
    upgrade_prompt_placeholders(&mut p);
    seat_restored_in_active_view(&mut store.settings, &p.id);
    store.prompts.push(p);
    // Same atomic prompts+trash write as delete_prompt - on failure, undo the
    // in-memory move (including the layout cell claimed above) instead of
    // reporting success for a restore that never reached disk.
    if !save(store) {
        if let Some(mut p) = store.prompts.pop() {
            p.trashed_at = original_trashed_at;
            p.id = original_id;
            let at = pos.min(store.trash.len());
            store.trash.insert(at, p);
        }
        store.settings = original_settings;
        return Err(save_refusal(store));
    }
    Ok(())
}

// Places the restored prompt in the active view via the same first_free_cell scan
// add_prompt uses: if the view is full, the prompt still comes back (reachable through the
// library) without a grid cell, never a hard failure or a dropped prompt. Floating and folder
// membership were let go at delete time and are not reconstructed; the hotkey comes back if free.
#[tauri::command]
pub(crate) async fn restore_prompt(app: AppHandle, state: State<'_, Db>, id: String) -> Result<RestoredPrompt, String> {
    let (restored, settings) = {
        let mut store = lock(&state);
        let original_settings = store.settings.clone();
        restore_trashed_core(&mut store, &id, |st| {
            match st.prompts.last() {
                Some(back) => save_settings_and_change(&app, st, &original_settings, RowChange::Restored { from: &id, id: &back.id }, None),
                None => save_settings_then_rows(&app, st, &original_settings, |s| save_prompts_and_trash(&app, s)),
            }
        })?;
        let secret_key = secret_session_key(secret_timeout_min(&store.settings));
        let back = store.prompts.last().cloned().ok_or_else(|| "not-found".to_string())?;
        let slim = slim_prompts(std::slice::from_ref(&back), secret_key.as_deref()).remove(0);
        (slim, webview_settings(&store.settings))
    };
    rebuild_tray(&app);
    // Only a restored hotkey changes what is armed; a prompt without one leaves every
    // accelerator as it is. The re-arm drops one the OS refuses, so the window is handed what
    // is stored after it.
    if !restore_rearms_hotkeys(&restored.hotkey) {
        return Ok(RestoredPrompt { prompt: restored, settings });
    }
    rearm_hotkeys(&app);
    let store = lock(&state);
    let secret_key = secret_session_key(secret_timeout_min(&store.settings));
    let prompt = match store.prompts.iter().rev().find(|p| p.id == restored.id) {
        Some(p) => slim_prompts(std::slice::from_ref(p), secret_key.as_deref()).remove(0),
        None => restored,
    };
    Ok(RestoredPrompt { prompt, settings })
}

// Whether a restore has to re-arm the accelerators: only a prompt that comes back with a hotkey
// changes what is registered.
pub(crate) fn restore_rearms_hotkeys(restored_hotkey: &str) -> bool {
    !restored_hotkey.is_empty()
}

// What a restore hands back: the prompt that came back (it can carry a new id when the old one
// was taken) and the settings with its place in the view, so the window patches its list instead
// of reloading every prompt.
#[derive(Serialize)]
pub(crate) struct RestoredPrompt {
    pub(crate) prompt: SlimPrompt,
    pub(crate) settings: Settings,
}

// Where a prompt sat when it was deleted, captured BEFORE the delete so an undo can put
// it back exactly: every view it belonged to with its position in the member list and
// its cell per grid size, its pill (position, scale), video prefs, and the grid and pill
// folder that held it. The trash row itself only keeps the prompt.
#[derive(Serialize, Deserialize, Clone, Default)]
pub(crate) struct ViewPlacement {
    pub(crate) view_id: String,
    pub(crate) index: usize,
    pub(crate) cells: HashMap<String, [u32; 2]>,
}

#[derive(Serialize, Deserialize, Clone, Default)]
pub(crate) struct PromptPlacement {
    pub(crate) id: String,
    #[serde(default)]
    pub(crate) views: Vec<ViewPlacement>,
    #[serde(default)]
    pub(crate) floating: Option<Pos>,
    #[serde(default)]
    pub(crate) float_scale: Option<f64>,
    #[serde(default)]
    pub(crate) float_size: Option<[f64; 2]>,
    #[serde(default)]
    pub(crate) video_prefs: Option<VideoPrefs>,
    #[serde(default)]
    pub(crate) tile_folder: Option<TileFolder>,
    #[serde(default)]
    pub(crate) float_folder: Option<FloatFolder>,
}

pub(crate) fn capture_placements(settings: &Settings, ids: &[String]) -> Vec<PromptPlacement> {
    ids.iter()
        .map(|id| PromptPlacement {
            id: id.clone(),
            views: settings
                .views
                .iter()
                .filter_map(|v| {
                    let index = v.members.iter().position(|m| m == id)?;
                    let cells = v
                        .layouts
                        .iter()
                        .filter_map(|(k, layout)| layout.get(id).map(|c| (k.clone(), *c)))
                        .collect();
                    Some(ViewPlacement { view_id: v.id.clone(), index, cells })
                })
                .collect(),
            floating: settings.floating.get(id).cloned(),
            float_scale: settings.float_scale.get(id).copied(),
            float_size: settings.float_size.get(id).copied(),
            video_prefs: settings.video_prefs.get(id).copied(),
            tile_folder: settings.tile_folders.iter().find(|f| f.members.contains(id)).cloned(),
            float_folder: settings.float_folders.iter().find(|f| f.members.contains(id)).cloned(),
        })
        .collect()
}

// Puts `id` on `cell` of the view's `key` grid; a cell that is taken (another tile, a
// grid folder) or lies outside the grid falls back to the first free cell of that grid.
pub(crate) fn place_on_cell_or_first_free(view: &mut View, key: &str, id: &str, cell: [u32; 2], folder_cells: &[[u32; 2]]) {
    let Some((cols, rows)) = key.split_once('x').and_then(|(c, r)| Some((c.parse::<u32>().ok()?, r.parse::<u32>().ok()?))) else {
        return;
    };
    let layout = view.layouts.entry(key.to_string()).or_default();
    let taken = |layout: &HashMap<String, [u32; 2]>, c: [u32; 2]| layout.values().any(|v| *v == c) || folder_cells.contains(&c);
    if cell[0] < cols && cell[1] < rows && !taken(layout, cell) {
        layout.insert(id.to_string(), cell);
        return;
    }
    for row in 0..rows {
        for col in 0..cols {
            if !taken(layout, [col, row]) {
                layout.insert(id.to_string(), [col, row]);
                return;
            }
        }
    }
}

// Undo for a delete: moves the trashed prompts back and re-applies what the snapshot
// holds. A failed write puts the store back exactly as it was (same full-settings
// rollback copy as restore_trashed_core). Ids that are no longer in the trash are
// skipped; none found at all is an error.
pub(crate) fn restore_placed_core(store: &mut Store, placements: &[PromptPlacement], save: impl FnOnce(&Store) -> bool) -> Result<usize, String> {
    let original_settings = store.settings.clone();
    let original_trash = store.trash.clone();
    let original_prompts = store.prompts.len();
    let mut restored: Vec<&PromptPlacement> = Vec::new();
    let mut renamed = 0usize;
    for pl in placements {
        if restored.iter().any(|r| r.id == pl.id) {
            continue;
        }
        let Some(pos) = store.trash.iter().position(|p| p.id == pl.id) else { continue };
        let mut p = store.trash.remove(pos);
        p.trashed_at = 0;
        upgrade_prompt_placeholders(&mut p);
        // A live prompt with this id (an older import brought it back) would make the write
        // refuse a second row of that id for good: the restored copy takes a new id and comes
        // back as a plain tile, since the old placement belongs to the id the live prompt holds.
        if store.prompts.iter().any(|q| q.id == p.id) {
            p.id = gen_id();
            seat_restored_in_active_view(&mut store.settings, &p.id);
            store.prompts.push(p);
            renamed += 1;
            continue;
        }
        store.prompts.push(p);
        restored.push(pl);
    }
    if restored.is_empty() && renamed == 0 {
        return Err("not-found".into());
    }
    let restored_ids: std::collections::HashSet<String> = restored.iter().map(|r| r.id.clone()).collect();
    store.settings.sync_off_deletes.retain(|id| !restored_ids.contains(id));
    for id in &restored_ids {
        crate::md_sync::sync_owe_unmark(&mut store.settings, id);
    }
    // Folders first: a rebuilt grid folder takes its old cell back before any tile is
    // placed, so a tile never lands on the cell the folder is about to need.
    let live_ids: Vec<String> = store.prompts.iter().map(|p| p.id.clone()).collect();
    for pl in &restored {
        if let Some(snap) = &pl.tile_folder {
            restore_tile_folder(&mut store.settings, snap, &restored_ids, &live_ids);
        }
        if let Some(snap) = &pl.float_folder {
            restore_float_folder(&mut store.settings, snap, &restored_ids, &live_ids);
        }
    }
    for pl in &restored {
        for vp in &pl.views {
            let folder_cells: Vec<[u32; 2]> =
                store.settings.tile_folders.iter().filter(|f| f.view_id == vp.view_id).map(|f| f.cell).collect();
            let in_folder = store.settings.tile_folders.iter().any(|f| f.view_id == vp.view_id && f.members.contains(&pl.id));
            let Some(view) = store.settings.views.iter_mut().find(|v| v.id == vp.view_id) else { continue };
            if !view.members.contains(&pl.id) {
                let at = vp.index.min(view.members.len());
                view.members.insert(at, pl.id.clone());
            }
            if in_folder {
                continue; // a folder member owns no cell
            }
            for (key, cell) in &vp.cells {
                place_on_cell_or_first_free(view, key, &pl.id, *cell, &folder_cells);
            }
        }
        if let Some(pos) = &pl.floating {
            store.settings.floating.insert(pl.id.clone(), pos.clone());
        }
        if let Some(scale) = pl.float_scale {
            store.settings.float_scale.insert(pl.id.clone(), scale);
        }
        if let Some(size) = pl.float_size {
            store.settings.float_size.insert(pl.id.clone(), size);
        }
        if let Some(prefs) = pl.video_prefs {
            store.settings.video_prefs.insert(pl.id.clone(), prefs);
        }
    }
    store.normalize_folders();
    if !save(store) {
        store.prompts.truncate(original_prompts);
        store.trash = original_trash;
        store.settings = original_settings;
        return Err(save_refusal(store));
    }
    Ok(restored.len() + renamed)
}

// A grid folder the delete dissolved (fewer than two members left) is rebuilt from its
// snapshot; one that survived just takes its members back at their old spots. A member
// inside a folder owns no cell, so its layout entries in that view are dropped again.
pub(crate) fn restore_tile_folder(settings: &mut Settings, snap: &TileFolder, restored: &std::collections::HashSet<String>, live_ids: &[String]) {
    if let Some(folder) = settings.tile_folders.iter_mut().find(|f| f.id == snap.id) {
        for (i, m) in snap.members.iter().enumerate() {
            if restored.contains(m) && !folder.members.contains(m) {
                let at = i.min(folder.members.len());
                folder.members.insert(at, m.clone());
            }
        }
    } else {
        let members: Vec<String> = snap
            .members
            .iter()
            .filter(|m| live_ids.contains(m) && !settings.tile_folders.iter().any(|f| f.members.contains(m)))
            .cloned()
            .collect();
        if members.len() < 2 {
            return;
        }
        let mut folder = snap.clone();
        folder.members = members;
        if let Some(view) = settings.views.iter().find(|v| v.id == folder.view_id) {
            let key = grid_key(view.cols, view.rows);
            let on_tile = view.layouts.get(&key).is_some_and(|l| l.iter().any(|(id, c)| *c == folder.cell && !folder.members.contains(id)));
            let on_folder = settings.tile_folders.iter().any(|f| f.view_id == folder.view_id && f.cell == folder.cell);
            if on_tile || on_folder {
                let others: Vec<[u32; 2]> = settings.tile_folders.iter().filter(|f| f.view_id == folder.view_id).map(|f| f.cell).collect();
                if let Some(c) = first_free_cell_excluding(view, &others) {
                    folder.cell = c;
                }
            }
        }
        settings.tile_folders.push(folder);
    }
    let Some(folder) = settings.tile_folders.iter().find(|f| f.id == snap.id) else { return };
    let (view_id, members) = (folder.view_id.clone(), folder.members.clone());
    if let Some(view) = settings.views.iter_mut().find(|v| v.id == view_id) {
        for layout in view.layouts.values_mut() {
            layout.retain(|id, _| !members.contains(id));
        }
    }
}

pub(crate) fn restore_float_folder(settings: &mut Settings, snap: &FloatFolder, restored: &std::collections::HashSet<String>, live_ids: &[String]) {
    if let Some(folder) = settings.float_folders.iter_mut().find(|f| f.id == snap.id) {
        for (i, m) in snap.members.iter().enumerate() {
            if restored.contains(m) && !folder.members.contains(m) {
                let at = i.min(folder.members.len());
                folder.members.insert(at, m.clone());
            }
        }
        return;
    }
    let members: Vec<String> = snap
        .members
        .iter()
        .filter(|m| live_ids.contains(m) && !settings.float_folders.iter().any(|f| f.members.contains(m)))
        .cloned()
        .collect();
    if members.len() >= 2 {
        let mut folder = snap.clone();
        folder.members = members;
        settings.float_folders.push(folder);
    }
}

// Read-only: the placement snapshot an undo needs, taken just before a batch delete.
#[tauri::command]
pub(crate) async fn placement_snapshot(state: State<'_, Db>, ids: Vec<String>) -> Result<Vec<PromptPlacement>, String> {
    Ok(capture_placements(&lock(&state).settings, &ids))
}

// Two writes that must both land: the first, then the second. When the first fails
// nothing is written; when the second fails the first is taken back, so the disk
// never holds placements for prompts that are still in the trash while the call
// reports an error.
pub(crate) fn save_pair_or_undo_first(first: impl FnOnce() -> bool, second: impl FnOnce() -> bool, undo_first: impl FnOnce()) -> bool {
    if !first() {
        return false;
    }
    if second() {
        return true;
    }
    undo_first();
    false
}

// The settings row and the prompt/trash rows of one change, written as a unit: settings first (a
// locked row counts as written, see save_settings_paired), then the rows; when the rows fail, the
// original settings go back. A failure of the settings write leaves the rows untouched on disk.
pub(crate) fn save_settings_then_rows(app: &AppHandle, st: &Store, original: &Settings, rows: impl FnOnce(&Store) -> bool) -> bool {
    save_pair_or_undo_first(
        || save_settings_paired(app, &st.settings),
        || rows(st),
        || {
            save_settings_paired(app, original);
        },
    )
}

// Undo of a batch delete with the snapshot taken before it: the placements and
// the prompts are written together or not at all.
#[tauri::command]
pub(crate) async fn restore_prompts_batch(app: AppHandle, state: State<'_, Db>, placements: Vec<PromptPlacement>) -> Result<AppState, String> {
    let app_state = {
        let mut store = lock(&state);
        let original_settings = store.settings.clone();
        restore_placed_core(&mut store, &placements, |st| {
            save_settings_then_rows(&app, st, &original_settings, |s| save_prompts_and_trash(&app, s))
        })?;
        let secret_key = secret_session_key(secret_timeout_min(&store.settings));
        AppState { prompts: slim_prompts(&store.prompts, secret_key.as_deref()), settings: webview_settings(&store.settings) }
    };
    rearm_hotkeys(&app);
    rebuild_tray(&app);
    sync_float_windows(&app); // pills and folders that came back
    Ok(app_state)
}

// The ids of `ids` whose rotation state and version history a purge may erase: they sit in the
// trash and no live prompt holds them. A stale row (the prompt came back before the click) or a
// legacy trash entry sharing its id with a live prompt must not wipe the live prompt's history.
pub(crate) fn ids_gone_for_good(trash: &[Prompt], live: &[Prompt], ids: &[String]) -> Vec<String> {
    ids.iter()
        .filter(|id| trash.iter().any(|p| &p.id == *id) && !live.iter().any(|p| &p.id == *id))
        .cloned()
        .collect()
}

// Permanent delete: the trash entry, its media files and its whole version history are gone
// for good. Returns the orphan-file set to sweep instead of sweeping itself, so the caller
// can drop the store lock first and a big attachments folder does not lock out every other
// window during the fs scan.
pub(crate) fn purge_ids(app: &AppHandle, store: &mut Store, ids: &[String]) -> Result<Option<std::collections::HashSet<String>>, String> {
    purge_core(store, ids, |st, original| save_settings_then_rows(app, st, original, |s| save_trash(app, s)), || db_conn(app))?;
    Ok(orphan_cleanup_enabled(store).then(|| orphan_referenced_set(store)))
}

// The window-free half of purge_ids. `save` writes the settings (with the ones from before, for
// the undo) and the trash; `history` opens the version history once that write went through.
pub(crate) fn purge_core<C: std::borrow::Borrow<Connection>>(
    store: &mut Store,
    ids: &[String],
    save: impl FnOnce(&Store, &Settings) -> bool,
    history: impl FnOnce() -> Option<C>,
) -> Result<(), String> {
    let idset: std::collections::HashSet<&str> = ids.iter().map(|s| s.as_str()).collect();
    let gone = ids_gone_for_good(&store.trash, &store.prompts, ids);
    let before = store.trash.clone();
    let original_settings = store.settings.clone();
    store.trash.retain(|p| !idset.contains(p.id.as_str()));
    rotation_forget(&mut store.settings, &gone); // no orphaned pointer/bag left behind

    // A failed write means the purged prompt comes back on the next restart (trash has no JSON
    // fallback like save_prompts), so its rotation position and version history must come back
    // with it rather than vanish for a purge that never persisted. The settings row goes first:
    // a purge reported as done must not leave a rotation pointer on a deleted id.
    if save(store, &original_settings) {
        // save_trash above returns true only through a working connection, so losing it between
        // the two calls is a narrow window, but a purge that leaves the prompt's text in
        // prompt_versions must not pass unrecorded.
        match history() {
            Some(c) => {
                for id in &gone {
                    db_delete_versions(c.borrow(), id);
                }
            }
            None => append_crash_log(
                "purge: no database connection, version history of the purged prompts was left in place",
            ),
        }
        Ok(())
    } else {
        // The disk-side trash still has these rows and they reappear on restart: restore the
        // in-memory copy so this session's trash view does not show them as gone.
        store.trash = before;
        store.settings = original_settings;
        Err(save_refusal(store))
    }
}

#[tauri::command]
pub(crate) async fn purge_prompt(app: AppHandle, state: State<'_, Db>, id: String) -> Result<Vec<TrashRow>, String> {
    let (trash, orphan_scan) = {
        let mut store = lock(&state);
        let orphan_scan = purge_ids(&app, &mut store, std::slice::from_ref(&id))?;
        (trash_rows(&store.trash), orphan_scan)
    };
    if let Some(referenced) = orphan_scan {
        sweep_orphan_files(&app, &referenced);
    }
    Ok(trash)
}

#[tauri::command]
pub(crate) async fn empty_trash(app: AppHandle, state: State<'_, Db>) -> Result<Vec<TrashRow>, String> {
    let (trash, orphan_scan) = {
        let mut store = lock(&state);
        let ids: Vec<String> = store.trash.iter().map(|p| p.id.clone()).collect();
        let orphan_scan = purge_ids(&app, &mut store, &ids)?;
        (trash_rows(&store.trash), orphan_scan)
    };
    if let Some(referenced) = orphan_scan {
        sweep_orphan_files(&app, &referenced);
    }
    Ok(trash)
}

// The trash retention window in seconds, None when off (0 = forever, like historyDays).
pub(crate) fn trash_retention_secs(settings: &Settings) -> Option<u64> {
    let days = ui_value(settings, "trashRetentionDays");
    if days <= 0.0 {
        None
    } else {
        Some((days as u64).saturating_mul(86_400))
    }
}

// Pure decision, kept apart from sweep_trash's side effects (save/file-cleanup need
// an AppHandle, which cannot be constructed in a unit test) so the actual "what
// counts as stale" rule is directly testable.
pub(crate) fn stale_trash_ids(trash: &[Prompt], max_age: u64, now: u64) -> Vec<String> {
    trash
        .iter()
        .filter(|p| p.trashed_at > 0 && now.saturating_sub(p.trashed_at) > max_age)
        .map(|p| p.id.clone())
        .collect()
}

// Drop anything past the retention window. Runs once at startup, like prune_history, never
// on a timer, so a long-idle app does not surprise-purge something the user only just
// noticed in the trash.
pub(crate) fn sweep_trash(app: &AppHandle, store: &mut Store) {
    if !startup_sweeps_allowed() || age_purges_paused() {
        return;
    }
    let Some(max_age) = trash_retention_secs(&store.settings) else {
        return;
    };
    let stale = stale_trash_ids(&store.trash, max_age, now_secs());
    if !stale.is_empty() {
        // Startup-only, before the store is behind its mutex: nothing else can
        // be waiting on the lock yet, so sweeping inline here is fine.
        if let Ok(Some(referenced)) = purge_ids(app, store, &stale) {
            sweep_orphan_files(app, &referenced);
        }
    }
}

// The trash row's on-demand trigger: the rule sweep_trash applies at startup, but explicit
// and always answered (even "nothing to clean up"), like sweep_discarded_recordings_now. A live click
// carries none of the surprise-purge risk of the startup-only sweep: the user asked for it
// now.
#[tauri::command(async)]
pub(crate) fn sweep_trash_now(app: AppHandle, state: State<'_, Db>) -> Result<(u32, u64), String> {
    // The orphan sweep locks the store itself, so it runs only after this guard is
    // gone (same shape as empty_trash): holding both froze the whole app.
    let own_dirs = own_storage_dirs(&app, &state);
    let swept = {
        let mut store = lock(&state);
        sweep_trash_core(&mut store, now_secs(), |store, ids| purge_ids(&app, store, ids))?
    };
    let Some(swept) = swept else {
        return Ok((0, 0));
    };
    // Sized after the lock is gone (stat calls on a slow share must not hold it) and before the
    // orphan sweep removes the files.
    let (_, bytes) = attachments_bytes(&swept.file_paths, &own_dirs);
    if let Some(referenced) = swept.orphan_scan {
        sweep_orphan_files(&app, &referenced);
    }
    Ok((swept.count, bytes))
}

// What a stale-trash purge removed, for the work that follows it outside the store lock.
pub(crate) struct TrashSwept {
    pub(crate) count: u32,
    pub(crate) file_paths: Vec<String>,
    pub(crate) orphan_scan: Option<std::collections::HashSet<String>>,
}

// The stale-trash rule of the on-demand cleanup with the purge handed in: Ok(None) when nothing is
// due (retention off, or no entry old enough), Err when the purge could not be saved, so a failed
// save is reported as a failure and not as "nothing to clean up".
pub(crate) fn sweep_trash_core(
    store: &mut Store,
    now: u64,
    purge: impl FnOnce(&mut Store, &[String]) -> Result<Option<std::collections::HashSet<String>>, String>,
) -> Result<Option<TrashSwept>, String> {
    let Some(max_age) = trash_retention_secs(&store.settings) else {
        return Ok(None);
    };
    let stale = stale_trash_ids(&store.trash, max_age, now);
    if stale.is_empty() {
        return Ok(None);
    }
    let file_paths: Vec<String> = store.trash.iter().filter(|p| stale.contains(&p.id)).map(|p| p.file_path.clone()).collect();
    let orphan_scan = purge(store, &stale)?;
    Ok(Some(TrashSwept { count: stale.len() as u32, file_paths, orphan_scan }))
}
