use super::*;

// The video editor window (own label, one instance): decorations(false), transparent and
// resizable, with a custom HTML titlebar drawn by video.html, unlike the fixed-size
// borderless-pill satellite windows.
pub(crate) const VIDEO_WIN_LABEL: &str = "video-editor";
// Counts the editor pages that booted, so a finished export knows whether its page is still there.
pub(crate) static VE_PAGE_SEQ: AtomicU64 = AtomicU64::new(0);
pub(crate) const VIDEO_WIN_W: u32 = 1100;
pub(crate) const VIDEO_WIN_H: u32 = 720;
pub(crate) const VIDEO_WIN_MIN_W: u32 = 920;
pub(crate) const VIDEO_WIN_MIN_H: u32 = 600;

// Holds the recording path the single editor window should show, the origin folder to
// suggest on save when that path is a working copy of a file opened from elsewhere (empty
// otherwise), and overlay_path. Pull pattern as VarPrompt/var_window_payload: a push at
// window-build time would race the webview's first frame, so the window asks for its target
// once booted (video_editor_source) and again on "video-editor-load" for an already-open
// window.
// overlay_path is the camera dual-open: a camera recording whose companion screen recording
// has finished, so the editor can add it as a video overlay itself. Its alignment offset
// lives in the camera sidecar (camera::CamSidecar::overlay_start_ms), which ui/videoOverlays.js's
// addAlignedCameraOverlay reads directly.
pub(crate) struct VideoEditorPending(pub(crate) Mutex<(String, String, String)>);
impl VideoEditorPending {
    pub(crate) fn new() -> Self {
        Self(Mutex::new((String::new(), String::new(), String::new())))
    }
    pub(crate) fn lock(&self) -> std::sync::MutexGuard<'_, (String, String, String)> {
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }
}

// Whether an open request brings nothing the editor does not already show. A camera overlay that
// was not part of the first request still has to reach it, although the recording is the same.
pub(crate) fn same_file_again(open: &(String, String, String), request: &(String, String, String)) -> bool {
    open.0 == request.0 && (request.2.is_empty() || request.2 == open.2)
}

#[derive(Serialize, Clone)]
pub(crate) struct VideoEditorSource {
    pub(crate) path: String,
    pub(crate) origin_dir: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) overlay_path: Option<String>,
    // Set on a "video-editor-load" for an open editor: it answers with
    // video_editor_load_ack so the caller learns whether the switch happened.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) request_id: Option<u64>,
}

// A source offered to an already-open editor. It becomes the pending source only once the
// editor takes it; until then the old source stays protected and a page still booting pulls
// this one.
pub(crate) static VE_PENDING_REQUEST: Mutex<Option<(String, String, String)>> = Mutex::new(None);
pub(super) static VE_LOAD_REQUEST_SEQ: AtomicU64 = AtomicU64::new(1);
pub(crate) static VE_LOAD_ACKS: Mutex<Option<HashMap<u64, std::sync::mpsc::Sender<String>>>> = Mutex::new(None);

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum EditorLoadDecision {
    Accepted,
    Refused,
    NoAnswer,
    // The window was destroyed while the request waited: nobody is left to answer, so the
    // opener builds a fresh window instead of giving up.
    Gone,
}

// What the opener does once the open editor has answered (or not): keep the re-target result,
// or fall through to building a new window. A window that is gone after the wait (destroyed
// before it could answer, or between the lookup and the ack registration) builds anew.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum RetargetOutcome {
    Done(bool),
    BuildNew,
}

pub(crate) fn retarget_outcome(decision: &EditorLoadDecision, window_present: bool) -> RetargetOutcome {
    match decision {
        EditorLoadDecision::Gone => RetargetOutcome::BuildNew,
        _ if !window_present => RetargetOutcome::BuildNew,
        EditorLoadDecision::Refused => RetargetOutcome::Done(false),
        EditorLoadDecision::Accepted | EditorLoadDecision::NoAnswer => RetargetOutcome::Done(true),
    }
}

// How long the editor page gets for its first answer. A page whose listeners are up always
// answers, if late on a loaded PC; only one that is still booting may stay silent.
pub(crate) fn first_answer_wait(page_ready: bool) -> Duration {
    Duration::from_secs(if page_ready { 30 } else { 2 })
}

// Waits for the editor's answer. No message within `first` means the page is
// not up yet (it pulls its source on boot); "asking" means the person is
// answering an unsaved-edits question, which gets the longer `asked` window,
// and running out of it counts as a refusal.
pub(crate) fn wait_for_editor_decision(rx: &std::sync::mpsc::Receiver<String>, first: Duration, asked: Duration) -> EditorLoadDecision {
    let mut wait = first;
    let mut asking = false;
    loop {
        match rx.recv_timeout(wait) {
            Ok(s) => match s.as_str() {
                "accepted" => return EditorLoadDecision::Accepted,
                "refused" => return EditorLoadDecision::Refused,
                "gone" => return EditorLoadDecision::Gone,
                "asking" => {
                    wait = asked;
                    asking = true;
                }
                _ => {}
            },
            Err(_) => return if asking { EditorLoadDecision::Refused } else { EditorLoadDecision::NoAnswer },
        }
    }
}

#[tauri::command]
pub(crate) fn video_editor_load_ack(request_id: u64, state: String) {
    if let Some(tx) = VE_LOAD_ACKS.lock().unwrap_or_else(|e| e.into_inner()).as_ref().and_then(|m| m.get(&request_id)) {
        let _ = tx.send(state);
    }
}

// The editor window is gone (closed while an unsaved-edits question was open, or crashed):
// every caller still waiting for its answer gets "gone" at once instead of hanging for the
// long window, and builds a fresh window for its file. The offered-but-never-taken source is
// dropped so a freshly opened editor boots on the newly requested file, not the stale offer.
pub(crate) fn release_pending_editor_requests() {
    let waiting = VE_LOAD_ACKS.lock().unwrap_or_else(|e| e.into_inner()).take();
    for tx in waiting.into_iter().flat_map(|m| m.into_values()) {
        let _ = tx.send("gone".to_string());
    }
    *VE_PENDING_REQUEST.lock().unwrap_or_else(|e| e.into_inner()) = None;
}

// Close handling. A close the page cannot see coming (Alt+F4, the taskbar entry, the main
// window quitting) is held back and handed to the page, which asks about unsaved edits and
// then allows the close. VE_CLOSE_READY is set once the page listens for the request (before
// that nobody could answer, so a close just goes through); VE_CLOSING_OK is the page's one-shot
// permission; VE_QUIT_AFTER_CLOSE remembers that the app was on its way out when the editor was
// asked, so the quit goes on once the editor is gone.
pub(super) static VE_CLOSE_READY: AtomicBool = AtomicBool::new(false);
pub(super) static VE_CLOSING_OK: AtomicBool = AtomicBool::new(false);
pub(super) static VE_QUIT_AFTER_CLOSE: AtomicBool = AtomicBool::new(false);
// Milliseconds since the UNIX epoch when the close question went to the page (0 = none
// outstanding). A page that has not confirmed seeing it after 3 s is hung: the close goes through.
pub(super) static VE_ASK_SENT_MS: AtomicU64 = AtomicU64::new(0);
// Counts built editor windows; only the newest one may reset the shared close state.
pub(super) static VE_WIN_GEN: AtomicU64 = AtomicU64::new(0);
// Serializes "is there an editor window" with "the new window is registered".
pub(super) static VE_OPEN_LOCK: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum EditorCloseAction {
    Allow,
    AskPage,
}

// Stamps the first unanswered question only: asking again must not restart the hung-page clock.
pub(super) fn mark_close_asked() {
    let _ = VE_ASK_SENT_MS.compare_exchange(0, crate::bg_ops::now_ms().max(1), Ordering::SeqCst, Ordering::SeqCst);
}

pub(crate) fn editor_close_action(page_ready: bool, allowed: bool, unanswered_ms: Option<u64>) -> EditorCloseAction {
    if allowed || !page_ready || unanswered_ms.is_some_and(|ms| ms >= 3000) {
        EditorCloseAction::Allow
    } else {
        EditorCloseAction::AskPage
    }
}

pub(crate) fn editor_is_open(app: &AppHandle) -> bool {
    app.get_webview_window(VIDEO_WIN_LABEL).is_some()
}

// Asks the open editor before the app quits. True means the quit waits for the editor's
// answer (the quit is re-issued once the editor is gone); false means nothing stands in the
// way. The page brings its window forward only when it has a question. Runs inside the main
// window's close handler, so it only flags and emits: it never creates or destroys a window.
pub(crate) fn ask_editor_before_quit(app: &AppHandle) -> bool {
    if app.get_webview_window(VIDEO_WIN_LABEL).is_none() || !VE_CLOSE_READY.load(Ordering::SeqCst) {
        return false;
    }
    // A page that never confirmed an earlier question is hung: the quit goes through.
    let asked_at = VE_ASK_SENT_MS.load(Ordering::SeqCst);
    let unanswered_ms = (asked_at != 0).then(|| crate::bg_ops::now_ms().saturating_sub(asked_at));
    if editor_close_action(true, false, unanswered_ms) == EditorCloseAction::Allow {
        return false;
    }
    VE_QUIT_AFTER_CLOSE.store(true, Ordering::SeqCst);
    mark_close_asked();
    let _ = app.emit_to(VIDEO_WIN_LABEL, "ve-close-requested", true);
    true
}

// The page's side of the close handshake: "ready" (it listens), "seen" (the question arrived), "allow" (it asked and the
// person agreed, or nothing needed asking: the next close goes through), "cancel" (the person
// kept the editor open, so a pending quit is dropped).
#[tauri::command]
pub(crate) fn video_editor_close_ack(app: AppHandle, state: String) {
    match state.as_str() {
        "ready" => {
            VE_PAGE_SEQ.fetch_add(1, Ordering::SeqCst);
            VE_CLOSE_READY.store(true, Ordering::SeqCst);
        }
        // The page saw the question (it may now show a dialog for as long as the person needs).
        "seen" => VE_ASK_SENT_MS.store(0, Ordering::SeqCst),
        "allow" => {
            VE_ASK_SENT_MS.store(0, Ordering::SeqCst);
            VE_CLOSING_OK.store(true, Ordering::SeqCst);
            if VE_QUIT_AFTER_CLOSE.swap(false, Ordering::SeqCst) {
                // The quit goes on from a plain thread once the window is really gone, never
                // from inside a window event.
                std::thread::spawn(move || {
                    for _ in 0..200 {
                        if app.get_webview_window(VIDEO_WIN_LABEL).is_none() {
                            request_app_quit(&app);
                            return;
                        }
                        std::thread::sleep(Duration::from_millis(50));
                    }
                });
            }
        }
        "cancel" => {
            VE_ASK_SENT_MS.store(0, Ordering::SeqCst);
            VE_QUIT_AFTER_CLOSE.store(false, Ordering::SeqCst);
        }
        _ => {}
    }
}

// The title of the tile an export is filed under: the file name without its extension.
pub(crate) fn export_tile_name(path: &Path) -> String {
    let stem = path.file_stem().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
    if stem.is_empty() {
        path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default()
    } else {
        stem
    }
}

// Whether the active view has a cell for one more tile. A grid folder owns its cell outside the
// layout, so those cells count as taken.
pub(crate) fn export_tile_has_room(settings: &Settings) -> bool {
    let Some(view) = settings.views.get(settings.active_index()) else { return false };
    first_free_cell_excluding(view, &active_view_folder_cells(settings)).is_some()
}

// "Add to a tile after saving": files the finished export as a new tile in the active view's
// first free cell, holding the file the way a dropped file does. A full grid answers
// "view-full" and creates nothing.
pub(crate) async fn add_export_tile(app: AppHandle, file: PathBuf) -> Result<(), String> {
    if !file.is_file() {
        return Err("source-not-allowed".to_string());
    }
    let state = app.state::<Db>();
    {
        let store = lock(&state);
        if !export_tile_has_room(&store.settings) {
            return Err("view-full".to_string());
        }
    }
    let name = export_tile_name(&file);
    crate::prompts::add_prompt(
        app.clone(),
        state.clone(),
        name.clone(),
        name,
        String::new(),
        None,
        // Shows the clip's player on the tile, as a dropped video does.
        Some(true),
        Some(false),
        Some(file.to_string_lossy().to_string()),
        None,
        None,
        None,
        None,
        None,
        None,
        None,
        None,
        None,
        None,
        None,
        None,
        None,
        None,
        None,
    )
    .await?;
    // The main window holds its own copy of the grid.
    let _ = app.emit_to("main", "store-synced", StoreSyncRefresh::FULL);
    Ok(())
}

// Opens the editor for one recording; a second call re-targets the open window instead of
// stacking another. origin_dir is Some only for a copy of an externally opened file (see
// open_file_in_editor).
#[tauri::command]
pub(crate) async fn open_video_editor(
    app: AppHandle,
    state: State<'_, Db>,
    pending: State<'_, VideoEditorPending>,
    src_path: String,
    origin_dir: Option<String>,
    overlay_path: Option<String>,
) -> Result<bool, String> {
    crate::require_capture_tools(&lock(&state).settings.ui_flags)?;
    // Opening makes the path an allowed export source, so only files the app knows may be
    // opened: its own recordings, an editor work copy, or a prompt's attached file. A network
    // spelling is refused on its text and the disk work (canonicalizing every attachment) runs on
    // a blocking worker, so a slow share never stalls the async runtime or gets contacted.
    let own_dirs = own_storage_dirs(&app, &state);
    if is_foreign_network_path(&src_path, &own_dirs) || overlay_path.as_deref().is_some_and(|o| is_foreign_network_path(o, &own_dirs)) {
        return Err("source-not-allowed".to_string());
    }
    let attached = attached_media_paths(&lock(&state).prompts);
    let dirs = recording_source_dirs(&app, &state);
    let own_temp_dir = std::env::temp_dir().join(brand::TEMP_DIR);
    let (vet_src, vet_overlay) = (src_path.clone(), overlay_path.clone());
    // An overlay path that no longer exists is dropped rather than shown as a broken overlay op.
    let overlay_path = tauri::async_runtime::spawn_blocking(move || {
        vet_editor_open(&dirs, &own_dirs, &own_temp_dir, &attached, Path::new(&vet_src), vet_overlay.as_deref())
    })
    .await
    .map_err(|e| e.to_string())?
    .map_err(|e| e.to_string())?;
    crate::require_capture_tools_for(&app)?;
    let origin_dir = origin_dir.unwrap_or_default();
    let request = (src_path, origin_dir, overlay_path);
    // The editor opens now: a recording that hid it earlier no longer owns its state.
    crate::rec_bar::rec_hid_forget(VIDEO_WIN_LABEL);
    // Two rounds at most: the second one only happens when the first found its window gone and
    // another call built a new one in the meantime.
    for _attempt in 0..2 {
        // One call at a time between "is there a window" and "the window is registered": Tauri
        // registers a new window only after the native one exists, so two calls in flight would
        // both see none and build two.
        let guard = VE_OPEN_LOCK.lock().await;
        let Some(win) = app.get_webview_window(VIDEO_WIN_LABEL) else {
            return build_video_editor(&app, &pending, request, guard).await;
        };
        if same_file_again(&pending.lock(), &request) {
            // The same file again: bring the open editor forward, no reload and no question.
            let _ = win.show();
            let _ = win.set_focus();
            return Ok(true);
        }
        // The retarget may wait up to an hour for the person's answer: never under the lock.
        drop(guard);
        let overlay_opt = if request.2.is_empty() { None } else { Some(request.2.clone()) };
        // The open editor may still refuse (unsaved edits kept), so the source is only offered here
        // and becomes pending once taken.
        let id = VE_LOAD_REQUEST_SEQ.fetch_add(1, Ordering::SeqCst);
        let (tx, rx) = std::sync::mpsc::channel::<String>();
        VE_LOAD_ACKS.lock().unwrap_or_else(|e| e.into_inner()).get_or_insert_with(HashMap::new).insert(id, tx);
        *VE_PENDING_REQUEST.lock().unwrap_or_else(|e| e.into_inner()) = Some(request.clone());
        let _ = app.emit_to(
            VIDEO_WIN_LABEL,
            "video-editor-load",
            &VideoEditorSource { path: request.0.clone(), origin_dir: request.1.clone(), overlay_path: overlay_opt, request_id: Some(id) },
        );
        let _ = win.show();
        let _ = win.set_focus();
        let first = first_answer_wait(VE_CLOSE_READY.load(Ordering::SeqCst));
        let decision = tauri::async_runtime::spawn_blocking(move || {
            wait_for_editor_decision(&rx, first, Duration::from_secs(3600))
        })
        .await
        .unwrap_or(EditorLoadDecision::Refused);
        if let Some(m) = VE_LOAD_ACKS.lock().unwrap_or_else(|e| e.into_inner()).as_mut() {
            m.remove(&id);
        }
        let mut slot = VE_PENDING_REQUEST.lock().unwrap_or_else(|e| e.into_inner());
        // A newer request replaced this one while it waited: that one decides.
        let still_mine = slot.as_ref() == Some(&request);
        if still_mine {
            *slot = None;
        }
        drop(slot);
        let outcome = retarget_outcome(&decision, app.get_webview_window(VIDEO_WIN_LABEL).is_some());
        match outcome {
            RetargetOutcome::Done(false) => return Ok(false),
            RetargetOutcome::Done(true) => {
                match decision {
                    EditorLoadDecision::Accepted => *pending.lock() = request,
                    // No answer: the page was still booting and pulled the request itself.
                    _ => {
                        if still_mine {
                            *pending.lock() = request;
                        }
                    }
                }
                return Ok(true);
            }
            // The window closed under the request: open a fresh one for this file.
            RetargetOutcome::BuildNew => {}
        }
    }
    Err("editor-busy".to_string())
}

// A box in physical desktop pixels (the space every monitor shares).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct PhysBox {
    pub(crate) x: i32,
    pub(crate) y: i32,
    pub(crate) w: u32,
    pub(crate) h: u32,
}

// One monitor's work area (the screen minus the taskbar) and its scale factor.
#[derive(Clone, Copy, Debug)]
pub(crate) struct MonitorArea {
    pub(crate) work: PhysBox,
    pub(crate) scale: f64,
}

// Where the editor opens: centered on the main window, on the monitor that holds the main
// window's center, and kept inside that monitor's work area (the size shrinks when the default
// does not fit). The default size is logical and converts with that monitor's scale. None when
// no monitor holds the main window's center, so the caller falls back to the primary screen.
pub(crate) fn editor_box_over_main(main: PhysBox, monitors: &[MonitorArea], logical_w: u32, logical_h: u32) -> Option<PhysBox> {
    let cx = main.x as i64 + (main.w / 2) as i64;
    let cy = main.y as i64 + (main.h / 2) as i64;
    let area = monitors.iter().find(|m| {
        let w = m.work;
        cx >= w.x as i64 && cx < w.x as i64 + w.w as i64 && cy >= w.y as i64 && cy < w.y as i64 + w.h as i64
    })?;
    let w = area.work;
    let width = ((logical_w as f64 * area.scale).round() as u32).min(w.w);
    let height = ((logical_h as f64 * area.scale).round() as u32).min(w.h);
    let max_x = w.x as i64 + (w.w - width) as i64;
    let max_y = w.y as i64 + (w.h - height) as i64;
    let x = (cx - (width / 2) as i64).clamp(w.x as i64, max_x);
    let y = (cy - (height / 2) as i64).clamp(w.y as i64, max_y);
    Some(PhysBox { x: x as i32, y: y as i32, w: width, h: height })
}

// The main window's current box when it is on screen: None while it is hidden, minimized or
// missing (a tray-parked window sits outside every monitor).
fn visible_main_box(app: &AppHandle) -> Option<PhysBox> {
    let main = app.get_webview_window("main")?;
    if !main.is_visible().unwrap_or(false) || main.is_minimized().unwrap_or(false) {
        return None;
    }
    let (pos, size) = (main.outer_position().ok()?, main.outer_size().ok()?);
    Some(PhysBox { x: pos.x, y: pos.y, w: size.width, h: size.height })
}

// Opens the editor over the main window when that is on screen, else centered on the primary monitor.
fn place_video_editor(app: &AppHandle, win: &tauri::WebviewWindow) {
    // Large Windows text raises the minimum above the design size; place the size it will have.
    let min = text_min_size((VIDEO_WIN_MIN_W, VIDEO_WIN_MIN_H), win.primary_monitor().ok().flatten());
    let (width, height) = (VIDEO_WIN_W.max(min.0), VIDEO_WIN_H.max(min.1));
    let over_main = visible_main_box(app).and_then(|main| {
        let monitors: Vec<MonitorArea> = win
            .available_monitors()
            .unwrap_or_default()
            .iter()
            .map(|m| {
                let a = m.work_area();
                MonitorArea { work: PhysBox { x: a.position.x, y: a.position.y, w: a.size.width, h: a.size.height }, scale: m.scale_factor() }
            })
            .collect();
        editor_box_over_main(main, &monitors, width, height)
    });
    match over_main {
        Some(b) => {
            // The box is in the target monitor's pixels: move first, so a monitor with another
            // scale has already rescaled the window, then set the size, which is final.
            let _ = win.set_position(PhysicalPosition::new(b.x, b.y));
            let _ = win.set_size(PhysicalSize::new(b.w, b.h));
        }
        None => {
            let geom = centered_on_primary(win, width, height);
            let _ = win.set_position(PhysicalPosition::new(geom.x, geom.y));
        }
    }
}

// Builds the editor window for `request` while the caller holds the open lock; the lock drops
// when the window is registered and placed.
pub(super) async fn build_video_editor(
    app: &AppHandle,
    pending: &State<'_, VideoEditorPending>,
    request: (String, String, String),
    _guard: tokio::sync::MutexGuard<'static, ()>,
) -> Result<bool, String> {
    // The closed window's label may be released a moment after its destroy event; building too
    // early would be refused as a duplicate label.
    for _ in 0..40 {
        if app.get_webview_window(VIDEO_WIN_LABEL).is_none() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
    crate::require_capture_tools_for(app)?;
    *pending.lock() = request;
    // Never call Tauri window APIs while holding the Db lock (deadlock risk).
    let excluded = {
        let state: State<Db> = app.state();
        let store = lock(&state);
        capture_excluded(&store.settings)
    };
    let win = crate::webview_profile::main_profile(WebviewWindowBuilder::new(app, VIDEO_WIN_LABEL, WebviewUrl::App("video.html".into())))
        .title(brand::DISPLAY_NAME)
        .inner_size(VIDEO_WIN_W as f64, VIDEO_WIN_H as f64)
        .min_inner_size(VIDEO_WIN_MIN_W as f64, VIDEO_WIN_MIN_H as f64)
        .decorations(false)
        .transparent(true)
        .resizable(true)
        .visible(false)
        // Shown once the page has loaded: a window shown at creation sits on screen as an empty
        // transparent frame while WebView2 loads the scripts and styles.
        .on_page_load(|win, payload| {
            if matches!(payload.event(), tauri::webview::PageLoadEvent::Finished) {
                let win = win.clone();
                tauri::async_runtime::spawn(async move {
                    if crate::require_capture_tools_for(win.app_handle()).is_ok() {
                        let _ = win.show();
                        let _ = win.set_focus();
                    }
                });
            }
        })
        .build()
        .map_err(|e| e.to_string())?;
    let _ = win.set_background_color(Some(tauri::webview::Color(0, 0, 0, 0)));
    let my_gen = VE_WIN_GEN.fetch_add(1, Ordering::SeqCst) + 1;
    let close_app = app.clone();
    win.on_window_event(move |event| match event {
        tauri::WindowEvent::CloseRequested { api, .. } => {
            let allowed = VE_CLOSING_OK.swap(false, Ordering::SeqCst);
            let asked_at = VE_ASK_SENT_MS.load(Ordering::SeqCst);
            let unanswered_ms = (asked_at != 0).then(|| crate::bg_ops::now_ms().saturating_sub(asked_at));
            if editor_close_action(VE_CLOSE_READY.load(Ordering::SeqCst), allowed, unanswered_ms) == EditorCloseAction::AskPage {
                api.prevent_close();
                mark_close_asked();
                let _ = close_app.emit_to(VIDEO_WIN_LABEL, "ve-close-requested", false);
            }
        }
        tauri::WindowEvent::Destroyed => {
            crate::rec_bar::rec_hid_forget(VIDEO_WIN_LABEL);
            // A window that lost the label race to a newer one must not reset the live one's state.
            if VE_WIN_GEN.load(Ordering::SeqCst) == my_gen {
                VE_CLOSE_READY.store(false, Ordering::SeqCst);
                VE_CLOSING_OK.store(false, Ordering::SeqCst);
                VE_ASK_SENT_MS.store(0, Ordering::SeqCst);
                // A quit that was waiting on the editor must not outlive it and close the next one.
                VE_QUIT_AFTER_CLOSE.store(false, Ordering::SeqCst);
                release_pending_editor_requests();
            }
            FILMSTRIP_GEN.fetch_add(1, Ordering::SeqCst);
        }
        _ => {}
    });
    set_capture_exclusion(&win, excluded);
    place_video_editor(app, &win);
    // A failed page load must never leave an invisible window.
    let fallback = win.clone();
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(Duration::from_millis(2000)).await;
        if matches!(fallback.is_visible(), Ok(false)) && crate::require_capture_tools_for(fallback.app_handle()).is_ok() {
            let _ = fallback.show();
            let _ = fallback.set_focus();
        }
    });
    Ok(true)
}
