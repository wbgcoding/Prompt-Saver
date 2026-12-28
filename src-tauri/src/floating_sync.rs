use super::*;

pub(crate) fn folder_box(scale: f64) -> f64 {
    FOLDER_BOX * if scale.is_finite() { scale.clamp(0.5, 3.0) } else { 1.0 }
}

// One float pass at a time: the sync is asked for by many commands and by the sync poll, and two
// passes at once would both build the same missing window. A request during a pass makes it run
// once more; nobody waits, so the event loop never blocks here.
pub(crate) struct PassGate(Mutex<(bool, bool)>); // (running, asked again)

impl PassGate {
    pub(crate) const fn new() -> Self {
        PassGate(Mutex::new((false, false)))
    }

    fn state(&self) -> std::sync::MutexGuard<'_, (bool, bool)> {
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub(crate) fn run(&self, mut pass: impl FnMut()) {
        {
            let mut state = self.state();
            if state.0 {
                state.1 = true;
                return;
            }
            state.0 = true;
        }
        let open = OpenOnUnwind(self);
        loop {
            pass();
            let mut state = self.state();
            if !std::mem::take(&mut state.1) {
                state.0 = false;
                break;
            }
        }
        std::mem::forget(open);
    }
}

// A pass that panicked must not keep the gate shut for the rest of the run.
struct OpenOnUnwind<'a>(&'a PassGate);

impl Drop for OpenOnUnwind<'_> {
    fn drop(&mut self) {
        *self.0.state() = (false, false);
    }
}

static FLOAT_PASS: PassGate = PassGate::new();

// The pill ids and folder ids that should have a window right now. "Hide for now" drops an id
// from the plan, so an open window closes and stays closed until the next launch.
pub(crate) fn wanted_floats(settings: &Settings, prompt_ids: &[String], hidden: &std::collections::HashSet<String>) -> (Vec<String>, Vec<String>) {
    let (mut pills, mut folders) = float_window_plan(settings, prompt_ids);
    pills.retain(|id| !hidden.contains(id));
    folders.retain(|id| !hidden.contains(id));
    (pills, folders)
}

// wanted_floats of the live state. The caller holds the store lock.
pub(super) fn wanted_floats_now(app: &AppHandle, store: &Store) -> (Vec<String>, Vec<String>) {
    let ids: Vec<String> = store.prompts.iter().map(|p| p.id.clone()).collect();
    let hidden = app
        .try_state::<HiddenFloats>()
        .map(|h| {
            let set = h.0.lock().unwrap_or_else(|e| e.into_inner());
            set.clone()
        })
        .unwrap_or_default();
    wanted_floats(&store.settings, &ids, &hidden)
}

// Whether a pass has to hand this label to its builder: missing, or still closing. `closing` must
// be read before `live`, so a window destroyed between the two reads counts as gone.
pub(crate) fn float_needs_build(live: bool, closing: bool) -> bool {
    reopen_step(live, closing) != ReopenStep::Keep
}

// One folder window, built exactly like a pill: frameless, transparent, always on top,
// out of the taskbar and out of other apps' screen captures.
pub(crate) fn open_folder_window(app: &AppHandle, folder: &FloatFolder, taken: &mut Vec<Rect>) {
    let label = folder_label(&folder.id);
    if defer_while_closing(app, &label) {
        return;
    }
    // Never call Tauri window APIs while holding the Db lock (deadlock risk).
    // The pass planned this window a while ago: a folder dissolved or hidden since stays away,
    // and a changed one is built from what it is now.
    let wanted = {
        let state: State<Db> = app.state();
        let store = lock(&state);
        let current = store.settings.float_folders.iter().find(|f| f.id == folder.id);
        current
            .filter(|_| wanted_floats_now(app, &store).1.contains(&folder.id))
            .map(|f| (f.clone(), capture_excluded(&store.settings)))
    };
    let Some((folder, excluded)) = wanted else { return };
    let side = folder_box(folder.scale);
    let dpi = main_scale_factor(app); // physical spots, logical size
    let screens = screen_snapshot(app);
    let park_work = park_work_rect(app, &screens);
    let (x, y, parked) = resolve_float_spot(&folder.pos, side * dpi, side * dpi, &screens, park_work, taken);
    taken.push(Rect { x, y, w: side * dpi, h: side * dpi });
    mark_parked(app, &folder.id, parked);
    note_spot_screen(&folder.id, &folder.pos.screen);

    let win = crate::webview_profile::float_profile(app, WebviewWindowBuilder::new(app, &label, WebviewUrl::App("folder.html".into())))
        .title(&folder.name)
        .inner_size(side, side)
        .decorations(false)
        .transparent(true)
        .always_on_top(true)
        .skip_taskbar(true)
        .resizable(false)
        .minimizable(false)
        .shadow(false)
        .visible(false)
        .focused(false)
        .on_page_load(reveal_when_loaded)
        .build();

    if let Ok(win) = win {
        let _ = win.set_background_color(Some(tauri::webview::Color(0, 0, 0, 0)));
        set_capture_exclusion(&win, excluded);
        let _ = win.set_position(PhysicalPosition::new(x.round() as i32, y.round() as i32));
        note_app_placement(&label, parked.then(|| (x.round() as i32, y.round() as i32)));
        spawn_reveal_fallback(app, label.clone());

        let app2 = app.clone();
        let fid = folder.id.clone();
        let wlabel = label.clone();
        win.on_window_event(move |event| match event {
            WindowEvent::Moved(p) => {
                // While the folder is open the window origin is not the icon, so the stored position
                // follows the icon. A drag is the user placing the folder, so it becomes the real position
                // and ends parking. The app's own placement of a parked folder is not a drag.
                if !keep_moved_spot(&app2, &fid, true, (p.x, p.y)) || !move_is_user_drag(&wlabel, (p.x, p.y)) {
                    return;
                }
                let off = folder_expansion(&app2, &fid).unwrap_or(Rect { x: 0.0, y: 0.0, w: 0.0, h: 0.0 });
                let icon_x = p.x + off.x.round() as i32;
                let icon_y = p.y + off.y.round() as i32;
                let screen = screen_id_at(&app2, icon_x, icon_y);
                record_float_pos(&app2, &fid, true, Pos { x: icon_x, y: icon_y, screen });
                mark_parked(&app2, &fid, false);
            }
            WindowEvent::Destroyed => {
                crate::rec_bar::rec_hid_forget(&wlabel);
                float_destroyed(&app2, &wlabel);
                set_folder_expansion(&app2, &fid, None);
                save_settings_off_event_loop(&app2);
            }
            _ => {}
        });
    } else if let Err(e) = win {
        append_crash_log(&format!("floating folder window could not be built: {e}"));
    }
}

// Open/close pill and folder windows until the desktop matches the stored plan. The
// single place that turns settings into windows, so every mutation just calls it.
// MUST NOT run while the store mutex is held: it creates and closes windows.
pub(crate) fn sync_float_windows(app: &AppHandle) {
    FLOAT_PASS.run(|| float_pass(app));
}

fn float_pass(app: &AppHandle) {
    // Window queries before the store lock (never call window APIs while holding it).
    let closing = closing_labels();
    let live: std::collections::HashSet<String> = app.webview_windows().keys().cloned().collect();
    let (want_pills, want_folders, pills, folders) = {
        let state: State<Db> = app.state();
        let mut store = lock(&state);
        // A window built below must open where it was last dragged to.
        merge_pending_float_pos(&mut store.settings);
        let (want_pills, want_folders) = wanted_floats_now(app, &store);
        let pills: Vec<Prompt> = store
            .prompts
            .iter()
            .filter(|p| want_pills.contains(&p.id))
            // open_floating would return at once for a pill whose window is up and not closing;
            // skipping it here keeps its (possibly large) picture from being cloned on every sync.
            .filter(|p| {
                let label = flabel(&p.id);
                float_needs_build(live.contains(&label), closing.contains(&label))
            })
            .cloned()
            .collect();
        let folders: Vec<FloatFolder> = store
            .settings
            .float_folders
            .iter()
            .filter(|f| want_folders.contains(&f.id))
            .cloned()
            .collect();
        (want_pills, want_folders, pills, folders)
    };
    for (label, win) in app.webview_windows() {
        let stale = match (label.strip_prefix("float-"), label.strip_prefix("folder-")) {
            (Some(id), _) => !want_pills.iter().any(|w| w == id),
            (_, Some(id)) => !want_folders.iter().any(|w| w == id),
            _ => false,
        };
        if stale {
            close_tracked(&label, &win);
        }
    }
    // Every box already on screen, so a pill/folder opened below (parked or
    // not) fans out around what is already there instead of landing on it.
    let mut taken: Vec<Rect> = app.webview_windows().values().filter_map(window_rect).collect();
    for prompt in &pills {
        open_floating(app, prompt, &mut taken); // returns early when the window already exists
    }
    for folder in &folders {
        open_folder_window(app, folder, &mut taken);
    }
    // Whatever changed the plan also changed what an open folder shows.
    for label in app.webview_windows().keys() {
        if label.starts_with("folder-") {
            let _ = app.emit_to(label.as_str(), "folder-changed", ());
        }
    }
}

// The boxes float_recall spreads out, in physical pixels: every pill (in a stable
// id order) and then every folder, each sized by its own scale and the screen's
// scale factor. Returns the pill ids in the same order as their boxes.
pub(crate) fn recall_wishes(settings: &Settings, prompts: &[Prompt], work: Rect, dpi: f64) -> (Vec<String>, Vec<Rect>) {
    let mut wishes: Vec<Rect> = Vec::new();
    let mut pill_ids: Vec<String> = settings.floating.keys().cloned().collect();
    pill_ids.sort(); // stable fan-out order across runs
    for id in &pill_ids {
        let scale = float_scale_of(settings, id);
        let (w, h) = float_size_of(settings, id).unwrap_or_else(|| match prompts.iter().find(|p| &p.id == id) {
            Some(p) => pill_dims(is_image_prompt(p), scale),
            None => pill_dims(false, scale),
        });
        wishes.push(Rect { x: work.x, y: work.y, w: w * dpi, h: h * dpi });
    }
    for folder in &settings.float_folders {
        let side = folder_box(folder.scale) * dpi;
        wishes.push(Rect { x: work.x, y: work.y, w: side, h: side });
    }
    (pill_ids, wishes)
}

// Expert action "Bring every floating window back to the main screen": the emergency exit
// when monitor changes have left positions not worth untangling. Every pill and folder,
// parked or not, gets a fresh spread-out spot on the main screen and forgets its old
// screen identity.
#[tauri::command]
pub(crate) async fn float_recall(app: AppHandle, state: State<'_, Db>) -> Result<(), String> {
    // Monitor and window queries wait for the main thread, so they run before
    // the store lock is taken: the main thread may be waiting on that lock.
    let screens = screen_snapshot(&app);
    let main_id = screens.first().map(|s| s.0.clone()).unwrap_or_default();
    let work = park_work_rect(&app, &screens).unwrap_or(Rect { x: 0.0, y: 0.0, w: 1920.0, h: 1080.0 });
    // The work area is in physical pixels, the box sizes in logical ones: scale
    // them by the main screen's own factor, as the folder dissolve does.
    let dpi = main_scale_factor(&app);
    let mut moves: Vec<(String, i32, i32)> = Vec::new();
    {
        let mut store = lock(&state);
        // A drag still waiting for the store must not land after the recall.
        merge_pending_float_pos(&mut store.settings);
        let (pill_ids, wishes) = recall_wishes(&store.settings, &store.prompts, work, dpi);
        let spots = spread_free_positions(&wishes, &[], work);
        for (id, (x, y)) in pill_ids.iter().zip(spots.iter()) {
            moves.push((flabel(id), x.round() as i32, y.round() as i32));
        }
        for (folder, (x, y)) in store.settings.float_folders.iter().zip(spots.iter().skip(pill_ids.len())) {
            moves.push((folder_label(&folder.id), x.round() as i32, y.round() as i32));
        }

        for (id, (x, y)) in pill_ids.iter().zip(spots.iter()) {
            store.settings.floating.insert(
                id.clone(),
                Pos { x: x.round() as i32, y: y.round() as i32, screen: main_id.clone() },
            );
        }
        for (folder, (x, y)) in store.settings.float_folders.iter_mut().zip(spots.iter().skip(pill_ids.len())) {
            folder.pos = Pos { x: x.round() as i32, y: y.round() as i32, screen: main_id.clone() };
        }

        save_settings(&app, &store.settings);
    }
    if let Some(state) = app.try_state::<ParkedFloats>() {
        state.0.lock().unwrap_or_else(|e| e.into_inner()).clear();
    }
    // A window that is already open keeps its place through sync_float_windows, so it
    // is moved here; an open folder's origin sits off its icon by the grown box.
    for (label, x, y) in moves {
        if let Some(win) = app.get_webview_window(&label) {
            let off = label
                .strip_prefix("folder-")
                .and_then(|id| folder_expansion(&app, id))
                .unwrap_or(Rect { x: 0.0, y: 0.0, w: 0.0, h: 0.0 });
            let _ = win.set_position(PhysicalPosition::new(x - off.x.round() as i32, y - off.y.round() as i32));
        }
    }
    sync_float_windows(&app);
    notify_float_settings(&app);
    Ok(())
}

// "Hide for now": a pill or folder id (separate id spaces, never colliding), dismissed
// until restart. Not the permanent unpin (toggle_floating/dissolve_float_folder):
// settings.floating / float_folders stay untouched.
#[tauri::command]
pub(crate) async fn hide_float_for_now(app: AppHandle, id: String) {
    if let Some(state) = app.try_state::<HiddenFloats>() {
        state.0.lock().unwrap_or_else(|e| e.into_inner()).insert(id);
    }
    sync_float_windows(&app);
}

// Must stay async: window creation from a sync command deadlocks on Windows
// (sync commands run on the main thread, which WebView2 needs free).
#[tauri::command]
pub(crate) async fn toggle_floating(app: AppHandle, state: State<'_, Db>, id: String) -> Result<bool, String> {
    // "Pinned" is what `settings.floating` says, never whether a window is open: a pill inside
    // a folder has no window, and one hidden until restart is still pinned. Deciding from the
    // window would reopen such a pill on a click the menu labelled "remove". The folder check
    // also takes a member out of its folder.
    let pinned = {
        let store = lock(&state);
        store.settings.floating.contains_key(&id)
            || (folders_on(&store.settings)
                && store.settings.float_folders.iter().any(|f| f.members.contains(&id)))
    };
    if pinned {
        {
            let mut store = lock(&state);
            store.settings.floating.remove(&id);
            store.settings.float_scale.remove(&id);
            store.settings.float_size.remove(&id);
            for folder in store.settings.float_folders.iter_mut() {
                folder.members.retain(|m| m != &id);
            }
            let ids: Vec<String> = store.prompts.iter().map(|p| p.id.clone()).collect();
            normalize_float_folders(&mut store.settings.float_folders, &ids);
            save_placement(&app, &store);
        }
        close_floating_window(&app, &id);
        sync_float_windows(&app); // a folder left with one member dissolves
        // The main window keeps its own settings.floating mirror for the tile menu's pin/unpin
        // label (cacheFloatingState in gridFolders.js); notify_float_settings excludes it, so
        // without this event the mirror would show "Remove" on a tile whose pill is gone.
        let _ = app.emit_to("main", "floating-pin-changed", serde_json::json!({ "id": id, "pinned": false }));
        Ok(false)
    } else {
        if !lock(&state).prompts.iter().any(|p| p.id == id) {
            return Ok(false);
        }
        // HiddenFloats is cleared nowhere else: re-pinning must take the id out, or the next
        // sync_float_windows (any settings change) closes the pill again.
        if let Some(hs) = app.try_state::<HiddenFloats>() {
            hs.0.lock().unwrap_or_else(|e| e.into_inner()).remove(&id);
        }
        // An unpin just before closes the window asynchronously: build only once its label is free.
        wait_label_gone(&app, &flabel(&id)).await;
        // Record the pin before building: the pass builds only what settings.floating lists.
        // The monitor probe in default_pos runs before the store lock is taken.
        let count = lock(&state).settings.floating.len();
        let spot = default_pos(&app, count);
        {
            let mut store = lock(&state);
            if !store.settings.floating.contains_key(&id) {
                store.settings.floating.insert(id.clone(), spot);
                save_settings(&app, &store.settings);
            }
        }
        // Through the sync, never a direct build: a pass already running would build it too.
        sync_float_windows(&app);
        let _ = app.emit_to("main", "floating-pin-changed", serde_json::json!({ "id": id, "pinned": true }));
        Ok(true)
    }
}
