use super::*;

// Star / unstar a prompt in the library.
#[tauri::command(async)]
pub(crate) fn set_favorite(app: AppHandle, state: State<Db>, id: String, favorite: bool) -> Result<(), String> {
    let refusal = {
        let mut store = lock(&state);
        match store.prompts.iter_mut().find(|p| p.id == id) {
            Some(p) => {
                let previous = p.favorite;
                p.favorite = favorite;
                // A failed save must not leave the UI believing the star took:
                // roll the in-memory flag back so the next render shows the truth.
                if save_prompts(&app, &store) {
                    None
                } else {
                    if let Some(slot) = store.prompts.iter_mut().find(|x| x.id == id) {
                        slot.favorite = previous;
                    }
                    Some(save_refusal(&store))
                }
            }
            None => None, // nothing to persist
        }
    };
    if let Some(code) = refusal {
        return Err(code);
    }
    rebuild_tray(&app); // The favourites section follows the stars
    Ok(())
}

// Async: keeps the prompt-table rewrite off the UI thread.
#[tauri::command]
// "Delete" moves a prompt into the trash table: media files and version history stay
// untouched until a real purge (purge_prompt, empty_trash or the retention sweep). Views,
// floating, folders, hotkeys and tray are app-level associations released as before; a
// restored prompt gets a fresh placement.
pub(crate) async fn delete_prompt(app: AppHandle, state: State<'_, Db>, id: String) -> Result<bool, String> {
    let (changed, effects) = {
        let mut store = lock(&state);
        let effects = DeleteEffects::of(&store, &id);
        // A draft of the editor outlives its modal, so it must not outlive its prompt: it goes in
        // the transaction that moves the rows.
        let drop_draft = |conn: &Connection| discard_editor_draft_of(conn, &id);
        let changed = delete_prompt_core(&mut store, &id, now_secs(), |st, original| {
            save_settings_and_change(&app, st, original, RowChange::Trashed(&id), Some(&drop_draft))
        })?;
        (changed, effects)
    };
    // Only now: a failed save returned above with the prompt still in the library,
    // and its pill has to stay open then.
    close_floating_window(&app, &id);
    if changed {
        if effects.hotkey {
            rearm_hotkeys(&app); // A deleted prompt gives its accelerator back
        }
        rebuild_tray(&app);
        if effects.pill {
            sync_float_windows(&app); // A folder left with one member dissolves
        }
    }
    Ok(changed)
}

// What a delete has to refresh beyond the rows, read before the prompt leaves the list: the
// accelerators and the pill windows only change when this prompt held one. Everything else a
// delete touches is a table lookup, so the cost stays flat however many prompts there are.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct DeleteEffects {
    pub(crate) hotkey: bool,
    pub(crate) pill: bool,
}

impl DeleteEffects {
    pub(crate) fn of(store: &Store, id: &str) -> DeleteEffects {
        let hotkey = store.prompts.iter().find(|p| p.id == id).is_some_and(|p| !p.hotkey.is_empty());
        let pill = store.settings.floating.contains_key(id) || store.settings.float_folders.iter().any(|f| f.members.iter().any(|m| m == id));
        DeleteEffects { hotkey, pill }
    }
}

// Moves one prompt into the trash and lets go of its app-level associations (cells, membership,
// pill, scale, video prefs, folder). The settings row and the prompt/trash rows are written as one
// unit; on a failed write the prompt is back in the library and the associations are restored, so
// the disk never holds a view or pill naming an id that already sits in the trash. Returns whether
// a prompt moved.
pub(crate) fn delete_prompt_core(store: &mut Store, id: &str, now: u64, save: impl FnOnce(&Store, &Settings) -> bool) -> Result<bool, String> {
    let original_settings = store.settings.clone();
    let moved = match store.prompts.iter().position(|p| p.id == id) {
        Some(pos) => {
            let mut p = store.prompts.remove(pos);
            p.trashed_at = now;
            crate::md_sync::sync_owe_marker(&mut store.settings, &p);
            store.trash.insert(0, p); // newest-deleted first
            Some(pos)
        }
        None => None,
    };
    for view in &mut store.settings.views {
        for layout in view.layouts.values_mut() {
            layout.remove(id);
        }
        view.members.retain(|m| m != id);
    }
    store.settings.floating.remove(id);
    store.settings.float_scale.remove(id);
    store.settings.float_size.remove(id);
    store.settings.video_prefs.remove(id);
    // And out of whatever folder held it. The folders are kept valid after every change, so a
    // prompt no folder names leaves them as they are and the walk over every id is skipped.
    if in_any_folder(&store.settings, id) {
        store.normalize_folders();
    }
    if let Some(pos) = moved {
        if !save(store, &original_settings) {
            if !store.trash.is_empty() {
                let mut p = store.trash.remove(0);
                p.trashed_at = 0;
                let at = pos.min(store.prompts.len());
                store.prompts.insert(at, p);
            }
            store.settings = original_settings;
            return Err(save_refusal(store));
        }
    }
    Ok(moved.is_some())
}

// Whether a pill folder or a grid folder lists `id` as a member.
pub(crate) fn in_any_folder(settings: &Settings, id: &str) -> bool {
    settings.float_folders.iter().any(|f| f.members.iter().any(|m| m == id))
        || settings.tile_folders.iter().any(|f| f.members.iter().any(|m| m == id))
}

// The in-memory half of a batch delete: the prompts move to the trash (newest-deleted
// first, keeping the batch's own order) and every app-level association is let go:
// view membership and cells, pills, scale, video prefs, folders. Returns the untouched
// originals so the caller can undo the move if the write fails.
pub(crate) fn move_batch_to_trash(store: &mut Store, ids: &[String], now: u64) -> Vec<Prompt> {
    let idset: std::collections::HashSet<&str> = ids.iter().map(|s| s.as_str()).collect();
    let mut moved: Vec<Prompt> = Vec::new();
    store.prompts.retain(|p| {
        if idset.contains(p.id.as_str()) {
            moved.push(p.clone());
            false
        } else {
            true
        }
    });
    if moved.is_empty() {
        return moved;
    }
    // .cloned() (not .into_iter()) so `moved` still holds the untouched
    // (trashed_at: 0) originals if the save fails.
    for mut p in moved.iter().cloned().rev() {
        p.trashed_at = now;
        crate::md_sync::sync_owe_marker(&mut store.settings, &p);
        store.trash.insert(0, p);
    }
    for view in &mut store.settings.views {
        for layout in view.layouts.values_mut() {
            layout.retain(|k, _| !idset.contains(k.as_str()));
        }
        view.members.retain(|m| !idset.contains(m.as_str()));
    }
    for id in ids {
        store.settings.floating.remove(id);
        store.settings.float_scale.remove(id);
        store.settings.float_size.remove(id);
        store.settings.video_prefs.remove(id);
    }
    store.normalize_folders();
    moved
}

// Batch counterpart of delete_prompt_core: the same unit of writes, and on failure the whole
// selection is back in the library. The prompts return at the end of store.prompts, not their
// original indices: this is a recovery path, and the visible grid position lives in view.layouts.
// Returns whether anything moved.
pub(crate) fn delete_batch_core(store: &mut Store, ids: &[String], now: u64, save: impl FnOnce(&Store, &Settings) -> bool) -> Result<bool, String> {
    let original_settings = store.settings.clone();
    let moved = move_batch_to_trash(store, ids, now);
    if moved.is_empty() {
        return Ok(false);
    }
    if !save(store, &original_settings) {
        store.trash.drain(0..moved.len());
        store.prompts.extend(moved);
        store.settings = original_settings;
        return Err(save_refusal(store));
    }
    Ok(true)
}

// Batch operations: apply one action to many prompts in a single store pass (no per-item
// save loop, so 100+ selected prompts never stall the UI). Returns the fresh state so the
// caller re-renders once. Actions: delete, favorite, color, addView, removeView, tag-add,
// tag-remove.
// One flag per independent batch action the library toolbar can trigger; splitting into
// several commands would only move the argument count to the call sites.
#[allow(clippy::too_many_arguments)]
#[tauri::command]
pub(crate) async fn batch_prompts(
    app: AppHandle,
    state: State<'_, Db>,
    ids: Vec<String>,
    action: String,
    color: Option<String>,
    favorite: Option<bool>,
    view_id: Option<String>,
    from_view_id: Option<String>,
    tag: Option<String>,
) -> Result<Settings, String> {
    let idset: std::collections::HashSet<&str> = ids.iter().map(|s| s.as_str()).collect();
    let mut store = lock(&state);
    let mut recoloured: Vec<Prompt> = Vec::new();
    match action.as_str() {
        "delete" => {
            // Move to trash, same as the single-prompt delete_prompt command:
            // media files and version history stay untouched until a real purge.
            let deleted = delete_batch_core(&mut store, &ids, now_secs(), |st, original| {
                save_settings_then_rows(&app, st, original, |s| save_prompts_and_trash(&app, s))
            })?;
            if deleted {
                if let Some(conn) = db_conn(&app) {
                    discard_editor_draft_if(&conn, |t| idset.contains(t));
                }
            }
        }
        "favorite" => {
            let fav = favorite.unwrap_or(true);
            let previous: Vec<(String, bool)> = store
                .prompts
                .iter()
                .filter(|p| idset.contains(p.id.as_str()))
                .map(|p| (p.id.clone(), p.favorite))
                .collect();
            for p in store.prompts.iter_mut() {
                if idset.contains(p.id.as_str()) {
                    p.favorite = fav;
                }
            }
            // A failed save must roll every touched prompt back, same pattern as
            // the "delete" branch above: otherwise the UI shows a batch-favorite that
            // silently reverts for some or all of the selection on the next launch.
            if !save_prompts(&app, &store) {
                for (id, was) in previous {
                    if let Some(p) = store.prompts.iter_mut().find(|p| p.id == id) {
                        p.favorite = was;
                    }
                }
                return Err(save_refusal(&store));
            }
        }
        "color" => {
            let c = valid_tag_color(&color.unwrap_or_default())?;
            let previous: Vec<(String, String)> = store
                .prompts
                .iter()
                .filter(|p| idset.contains(p.id.as_str()))
                .map(|p| (p.id.clone(), p.color.clone()))
                .collect();
            for p in store.prompts.iter_mut() {
                if idset.contains(p.id.as_str()) {
                    p.color.clone_from(&c);
                }
            }
            if !save_prompts(&app, &store) {
                for (id, was) in previous {
                    if let Some(p) = store.prompts.iter_mut().find(|p| p.id == id) {
                        p.color = was;
                    }
                }
                return Err(save_refusal(&store));
            }
            recoloured = store.prompts.iter().filter(|p| idset.contains(p.id.as_str())).cloned().collect();
        }
        "addView" | "removeView" => {
            let vid = view_id.unwrap_or_default();
            // A stale selection (a prompt deleted meanwhile) must not become a member that holds
            // a grid cell for good; a removal of a stale id is harmless and stays as asked.
            let view_ids = if action == "addView" { known_prompt_ids(&store.prompts, &ids) } else { ids.clone() };
            apply_view_batch_action(&mut store.settings, &action, &view_ids, &vid, "", |s| save_settings(&app, s))?;
            spawn_sync_write_all(&app, &store);
        }
        // Both layouts change in the same in-memory settings before the single save, so a failure
        // or crash is seen only before or after the whole move, never midway.
        "moveView" => {
            let to_id = view_id.unwrap_or_default();
            let from_id = from_view_id.unwrap_or_default();
            let view_ids = known_prompt_ids(&store.prompts, &ids);
            apply_view_batch_action(&mut store.settings, &action, &view_ids, &to_id, &from_id, |s| save_settings(&app, s))?;
            spawn_sync_write_all(&app, &store);
        }
        // Adding a tag a prompt already carries, or removing one it never had, just leaves that
        // prompt untouched. Casing follows the library's existing tag (canonical_tags), like the
        // single-prompt editor.
        "tag-add" | "tag-remove" => {
            let name = valid_tag_name(&tag.unwrap_or_default())?;
            let known = canonical_tags(&store.prompts);
            let previous: Vec<(String, Vec<String>)> = store
                .prompts
                .iter()
                .filter(|p| idset.contains(p.id.as_str()))
                .map(|p| (p.id.clone(), p.tags.clone()))
                .collect();
            let result = if action == "tag-add" {
                add_tag_to_ids(&mut store.prompts, &idset, &name, &known)
            } else {
                remove_tag_from_ids(&mut store.prompts, &idset, &tag_key(&name));
                Ok(())
            };
            if let Err(e) = result {
                for (id, tags) in previous {
                    if let Some(p) = store.prompts.iter_mut().find(|p| p.id == id) {
                        p.tags = tags;
                    }
                }
                return Err(e);
            }
            if !save_prompts(&app, &store) {
                for (id, tags) in previous {
                    if let Some(p) = store.prompts.iter_mut().find(|p| p.id == id) {
                        p.tags = tags;
                    }
                }
                return Err(save_refusal(&store));
            }
        }
        _ => return Err("bad-action".into()),
    }
    // Return only the (small) settings: the caller mutates its local prompt list
    // in place, so we never re-serialise every prompt's base64 image over IPC.
    let settings = webview_settings(&store.settings);
    drop(store); // never re-arm shortcuts while the store mutex is held
    // Open pills and folder windows show the prompt colour too.
    for p in recoloured {
        let _ = app.emit("prompt-updated", update_payload(p));
    }
    if action == "delete" {
        // Tauri window calls stay outside the store mutex (deadlock trap), and only
        // after the save succeeded: a failed one returned above with the prompts still
        // in the library, and their pills have to stay open then.
        for id in &ids {
            close_floating_window(&app, id);
        }
        rearm_hotkeys(&app); // The deleted prompts give their accelerators back
        sync_float_windows(&app); // Folders left too small dissolve
    }
    // A floating pill or folder window reads view membership too (pill folders group by view),
    // so moving or copying a prompt between views must reach it like any other settings change.
    if matches!(action.as_str(), "addView" | "removeView" | "moveView") {
        notify_float_settings(&app);
    }
    rebuild_tray(&app); // One rebuild for the whole batch, not one per prompt
    Ok(settings)
}

// The ids of a batch that still name a prompt of the library, in their given order.
pub(crate) fn known_prompt_ids(prompts: &[Prompt], ids: &[String]) -> Vec<String> {
    let live: std::collections::HashSet<&str> = prompts.iter().map(|p| p.id.as_str()).collect();
    ids.iter().filter(|id| live.contains(id.as_str())).cloned().collect()
}
