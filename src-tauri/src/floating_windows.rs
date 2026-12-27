use super::*;

// `taken` collects the box this pill actually lands in (real or parked) so
// the next call in the same sync_float_windows pass fans its own park spot
// out from this one instead of landing on top of it.
pub(crate) fn open_floating(app: &AppHandle, prompt: &Prompt, taken: &mut Vec<Rect>) {
    let label = flabel(&prompt.id);
    if defer_while_closing(app, &label) {
        return;
    }

    // Never call Tauri window APIs while holding the Db lock (deadlock risk).
    let (saved, scale, free_size, count, excluded) = {
        let state: State<Db> = app.state();
        let store = lock(&state);
        (
            store.settings.floating.get(&prompt.id).cloned(),
            float_scale_of(&store.settings, &prompt.id),
            float_size_of(&store.settings, &prompt.id),
            store.settings.floating.len(),
            capture_excluded(&store.settings),
        )
    };
    let is_new = saved.is_none();
    let pos = saved.unwrap_or_else(|| default_pos(app, count));
    if is_new {
        let state: State<Db> = app.state();
        let mut store = lock(&state);
        store.settings.floating.insert(prompt.id.clone(), pos.clone());
        save_settings(app, &store.settings);
    }

    note_spot_screen(&prompt.id, &pos.screen);

    let (pw, ph) = free_size.unwrap_or_else(|| pill_dims(is_image_prompt(prompt), scale));
    // Spots and `taken` are physical pixels, the window sizes logical ones.
    let dpi = main_scale_factor(app);
    let screens = screen_snapshot(app);
    let park_work = park_work_rect(app, &screens);
    let (x, y, parked) = resolve_float_spot(&pos, pw * dpi, ph * dpi, &screens, park_work, taken);
    taken.push(Rect { x, y, w: pw * dpi, h: ph * dpi });
    mark_parked(app, &prompt.id, parked);

    let win = crate::webview_profile::float_profile(app, WebviewWindowBuilder::new(app, &label, WebviewUrl::App("floating.html".into())))
        .title(&prompt.name)
        .inner_size(pw, ph)
        .decorations(false)
        .transparent(true)
        .always_on_top(true)
        .skip_taskbar(true)
        .resizable(false)
        .minimizable(false)
        .shadow(false)
        .visible(false)
        .on_page_load(reveal_when_loaded)
        .build();

    if let Ok(win) = win {
        // Transparent native backdrop so resizing never flashes an opaque rectangle behind the
        // rounded pill.
        let _ = win.set_background_color(Some(tauri::webview::Color(0, 0, 0, 0)));
        set_capture_exclusion(&win, excluded);
        let _ = win.set_position(PhysicalPosition::new(x.round() as i32, y.round() as i32));
        note_app_placement(&label, parked.then(|| (x.round() as i32, y.round() as i32)));
        spawn_reveal_fallback(app, label.clone());

        let app2 = app.clone();
        let pid = prompt.id.clone();
        let wlabel = label.clone();
        win.on_window_event(move |event| match event {
            WindowEvent::Moved(p) => {
                // Fires for every pixel of a drag, so never block on a busy store; the next event carries
                // the position. A drag is the user placing the pill, so it becomes the real position and
                // ends parking. The app's own placement of a parked pill is not a drag.
                if !keep_moved_spot(&app2, &pid, false, (p.x, p.y)) || !move_is_user_drag(&wlabel, (p.x, p.y)) {
                    return;
                }
                let screen = screen_id_at(&app2, p.x, p.y);
                record_float_pos(&app2, &pid, false, Pos { x: p.x, y: p.y, screen });
                mark_parked(&app2, &pid, false);
            }
            WindowEvent::Destroyed => {
                crate::rec_bar::rec_hid_forget(&wlabel);
                float_destroyed(&app2, &wlabel);
                save_settings_off_event_loop(&app2);
            }
            _ => {}
        });
    } else if let Err(e) = win {
        append_crash_log(&format!("floating button window could not be built: {e}"));
        // A pin saved a moment ago for a window that never came up would show the prompt as
        // pinned with nothing on screen; an older pin stays, so the next sync tries again.
        if is_new {
            let state: State<Db> = app.state();
            let mut store = lock(&state);
            if store.settings.floating.remove(&prompt.id).is_some() {
                save_settings(app, &store.settings);
            }
        }
    }
}

// Whether a Moved event is a position worth keeping. Windows reports a minimized window at -32000
// and moves the windows of a screen that went away onto another one: neither is where the user put
// it. A parked window already sits away from its missing screen, so moving it is a drag.
pub(crate) fn keeps_moved_spot(at: (i32, i32), stored_screen: Option<&str>, parked: bool, screens: &[ScreenRect]) -> bool {
    if at.0 <= -30000 || at.1 <= -30000 {
        return false;
    }
    // An empty probe must never look like "every screen is gone".
    parked
        || screens.is_empty()
        || stored_screen.is_none_or(|id| id.is_empty() || screens.iter().any(|s| s.0 == id))
}

// The screen of a pill's or folder's spot: the queued one when a spot still waits for the store. A
// busy store is not waited for: the screen noted last stands in for it.
pub(crate) fn spot_screen(store: &Mutex<Store>, id: &str, is_folder: bool) -> Option<String> {
    let queued = PENDING_FLOAT_POS
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .as_ref()
        .and_then(|m| m.get(id))
        .map(|(_, pos)| pos.screen.clone());
    if queued.is_some() {
        return queued;
    }
    let Ok(store) = store.try_lock() else { return noted_spot_screen(id) };
    let settings = &store.settings;
    let screen = if is_folder {
        settings.float_folders.iter().find(|f| f.id == id).map(|f| f.pos.screen.clone())
    } else {
        settings.floating.get(id).map(|pos| pos.screen.clone())
    };
    if let Some(screen) = &screen {
        note_spot_screen(id, screen);
    }
    screen
}

// keeps_moved_spot for a live window; runs on the event loop.
pub(super) fn keep_moved_spot(app: &AppHandle, id: &str, is_folder: bool, at: (i32, i32)) -> bool {
    let stored = app.try_state::<Db>().and_then(|state| spot_screen(&state, id, is_folder));
    // A new resolution also changes the screen's id. With a mouse button down it is the user moving
    // the window, so the spot counts although the stored screen is no longer there.
    // The arrow keys move it with no button down and say so beforehand.
    let nudged = nudged_by_hand(&if is_folder { folder_label(id) } else { flabel(id) });
    let placed_by_hand = nudged || float_parked(app, id) || mouse_button_down();
    keeps_moved_spot(at, stored.as_deref(), placed_by_hand, &screen_snapshot(app))
}

// The screen each pill and folder was last placed on, readable while the store is busy: a screen
// that goes away in that moment must not pass its windows off as moved by hand.
static SPOT_SCREENS: Mutex<Option<HashMap<String, String>>> = Mutex::new(None);

pub(crate) fn note_spot_screen(id: &str, screen: &str) {
    let mut noted = SPOT_SCREENS.lock().unwrap_or_else(|e| e.into_inner());
    noted.get_or_insert_with(HashMap::new).insert(id.to_string(), screen.to_string());
}

pub(crate) fn noted_spot_screen(id: &str) -> Option<String> {
    SPOT_SCREENS.lock().unwrap_or_else(|e| e.into_inner()).as_ref()?.get(id).cloned()
}

#[cfg(windows)]
fn mouse_button_down() -> bool {
    use ::windows::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_LBUTTON, VK_RBUTTON};
    // Physical buttons: with swapped buttons the main one is the right one.
    unsafe { GetAsyncKeyState(VK_LBUTTON.0 as i32) < 0 || GetAsyncKeyState(VK_RBUTTON.0 as i32) < 0 }
}

#[cfg(not(windows))]
fn mouse_button_down() -> bool {
    false
}

// Positions a drag produced while the store was busy, waiting for a worker thread to store them:
// id -> (is a folder, position). Only the latest position of an id is kept.
pub(super) static PENDING_FLOAT_POS: Mutex<Option<HashMap<String, (bool, Pos)>>> = Mutex::new(None);
pub(super) static FLOAT_POS_WORKER: AtomicBool = AtomicBool::new(false);

// Writes a pill's or folder's dragged position into the store. Fires for every pixel of a drag, so
// it never waits on the store here: when a backup or index run holds it, the position is queued and
// a worker thread stores the latest one as soon as the store frees up. Without that the last spot
// of a drag could be lost and the pill would jump back on the next start.
pub(super) fn record_float_pos(app: &AppHandle, id: &str, is_folder: bool, pos: Pos) {
    let Some(state) = app.try_state::<Db>() else { return };
    note_spot_screen(id, &pos.screen);
    match state.try_lock() {
        Ok(mut store) => {
            // Under the store lock: a queued older spot of this id must not land after this one.
            if let Some(map) = PENDING_FLOAT_POS.lock().unwrap_or_else(|e| e.into_inner()).as_mut() {
                map.remove(id);
            }
            apply_float_pos(&mut store.settings, id, is_folder, pos);
            // Only marks the debounce: a sign-out, shutdown or crash right after a drag still
            // finds the spot owed to disk.
            crate::store::save_settings_soon();
        }
        Err(std::sync::TryLockError::Poisoned(e)) => {
            apply_float_pos(&mut e.into_inner().settings, id, is_folder, pos);
            crate::store::save_settings_soon();
        }
        Err(std::sync::TryLockError::WouldBlock) => {
            if queue_float_pos(id, is_folder, pos) {
                let app2 = app.clone();
                std::thread::spawn(move || drain_pending_float_pos(&app2));
            }
        }
    };
}

// Queues a spot for the worker; true when no worker runs yet and the caller starts one. The flag
// changes under the queue's lock, see drain_pending_float_pos.
pub(crate) fn queue_float_pos(id: &str, is_folder: bool, pos: Pos) -> bool {
    let mut pending = PENDING_FLOAT_POS.lock().unwrap_or_else(|e| e.into_inner());
    pending.get_or_insert_with(HashMap::new).insert(id.to_string(), (is_folder, pos));
    !FLOAT_POS_WORKER.swap(true, Ordering::SeqCst)
}

// The worker behind record_float_pos: waits for the store, stores every queued position, and
// ends once nothing is queued. The emptiness check and the worker flag change under one lock, so
// a position queued meanwhile always finds a worker.
pub(super) fn drain_pending_float_pos(app: &AppHandle) {
    loop {
        {
            let pending = PENDING_FLOAT_POS.lock().unwrap_or_else(|e| e.into_inner());
            if pending.as_ref().is_none_or(|m| m.is_empty()) {
                FLOAT_POS_WORKER.store(false, Ordering::SeqCst);
                return;
            }
        }
        let Some(state) = app.try_state::<Db>() else {
            FLOAT_POS_WORKER.store(false, Ordering::SeqCst);
            return;
        };
        let mut store = state.lock().unwrap_or_else(|e| e.into_inner());
        merge_pending_float_pos(&mut store.settings);
    }
}

// True while a dragged spot still waits for the store.
pub(crate) fn float_pos_waiting() -> bool {
    PENDING_FLOAT_POS.lock().unwrap_or_else(|e| e.into_inner()).as_ref().is_some_and(|m| !m.is_empty())
}

// Puts every waiting spot into the live settings block, for the worker and for each save that must
// not go out without them. The caller holds the store lock.
pub(crate) fn merge_pending_float_pos(settings: &mut Settings) {
    let batch = PENDING_FLOAT_POS.lock().unwrap_or_else(|e| e.into_inner()).as_mut().map(std::mem::take).unwrap_or_default();
    for (id, (is_folder, pos)) in batch {
        apply_float_pos(settings, &id, is_folder, pos);
        crate::store::save_settings_soon();
    }
}

// Stores one dragged position for a pill or folder that still exists.
pub(crate) fn apply_float_pos(settings: &mut Settings, id: &str, is_folder: bool, pos: Pos) {
    if is_folder {
        if let Some(f) = settings.float_folders.iter_mut().find(|f| f.id == id) {
            f.pos = pos;
        }
    } else if settings.floating.contains_key(id) {
        settings.floating.insert(id.to_string(), pos);
    }
}

// Saves the settings from a window-destroyed event. The event loop must not wait on
// the store: when a backup or import holds it, a worker thread takes the turn instead
// and every window that closes meanwhile stays responsive.
pub(crate) fn save_settings_off_event_loop(app: &AppHandle) {
    let Some(state) = app.try_state::<Db>() else { return };
    match state.try_lock() {
        Ok(mut store) => {
            merge_pending_float_pos(&mut store.settings);
            save_settings(app, &store.settings);
        }
        Err(std::sync::TryLockError::Poisoned(e)) => {
            let mut store = e.into_inner();
            merge_pending_float_pos(&mut store.settings);
            save_settings(app, &store.settings);
        }
        Err(std::sync::TryLockError::WouldBlock) => {
            let app2 = app.clone();
            std::thread::spawn(move || {
                if let Some(state) = app2.try_state::<Db>() {
                    let mut store = state.lock().unwrap_or_else(|e| e.into_inner());
                    merge_pending_float_pos(&mut store.settings);
                    save_settings(&app2, &store.settings);
                }
            });
        }
    };
}

pub(crate) fn close_floating_window(app: &AppHandle, id: &str) {
    let label = flabel(id);
    if let Some(win) = app.get_webview_window(&label) {
        close_tracked(&label, &win);
    }
}

// ---------- floating pill folders ----------

pub(crate) fn folder_label(id: &str) -> String {
    format!("folder-{}", id)
}

// Expert settings the backend needs. The feature ships ON; the two parameters use
// the same defaults and ranges as their sliders in the expert menu.
pub(crate) fn folders_on(settings: &Settings) -> bool {
    settings.ui_flags.get("folders") != Some(&false)
}

// Every window beside the main one reads the settings once, when it opens; this tells the
// open ones to re-read after a change.
pub(crate) fn notify_float_settings(app: &AppHandle) {
    for label in app.webview_windows().keys() {
        if label != "main" {
            let _ = app.emit_to(label.as_str(), "settings-changed", ());
        }
    }
}
