use super::*;

// Bring the main window back from the tray at the saved size and position, validated by
// resolve_geometry() so a monitor unplugged meanwhile cannot restore it off every screen.
// A window that no longer exists is rebuilt first.
pub(crate) fn show_main(app: &AppHandle) {
    park_idle_snip_overlay(app);
    crate::rec_bar::rec_hid_forget("main");
    // A missing window is rebuilt off the calling thread: callers include synchronous commands
    // and the event loop itself, where a WebView2 window build waits on the very loop it blocks.
    // The rebuilt window then comes back through this function like an existing one.
    if app.get_webview_window("main").is_none() {
        let app2 = app.clone();
        tauri::async_runtime::spawn(async move {
            if show_main_seam(None, || build_main_window(&app2)).is_some() {
                show_main(&app2);
            }
        });
        return;
    }
    let win = show_main_seam(app.get_webview_window("main"), || build_main_window(app));
    let Some(win) = win else { return };
    // This runs on the event-loop thread (tray click, global shortcut): while a backup
    // or import holds the store, waiting here would freeze every window. The window
    // then simply comes back where it is.
    let geom = app
        .try_state::<Db>()
        .and_then(|state| try_lock_ignoring_poison(&state).map(|store| store.settings.window));
    if let Some(geom) = geom {
        let g = resolve_geometry(&win, geom);
        // A window that is still maximized (hidden to the tray) comes back as it is.
        if !(g.maximized && win.is_maximized().unwrap_or(false)) {
            let _ = win.set_size(tauri::LogicalSize::new(g.width, g.height));
            let _ = win.set_position(PhysicalPosition::new(g.x, g.y));
        }
    }
    // Read before the show (its own resize event reports "not maximized"), applied after it (a
    // maximize on the hidden window is lost when it appears).
    let maximized = geom.flatten().is_some_and(|g| g.maximized);
    // WebView2 counts a hidden window's page as visible, so the page is told.
    if !win.is_visible().unwrap_or(true) {
        let _ = app.emit_to("main", "main-showing", ());
    }
    let _ = win.show();
    if maximized && !win.is_maximized().unwrap_or(false) {
        let _ = win.maximize();
    }
    let _ = win.unminimize();
    let _ = win.set_focus();
    reapply_taskbar_state(app);
}

// The decision show_main runs on, split out so a test can pass a counter instead of a real
// window and prove a missing window triggers a build.
pub(crate) fn show_main_seam<W>(existing: Option<W>, build: impl FnOnce() -> tauri::Result<W>) -> Option<W> {
    match existing {
        Some(w) => Some(w),
        None => match build() {
            Ok(w) => Some(w),
            Err(e) => {
                append_crash_log(&format!("show_main: could not rebuild the main window: {e}"));
                None
            }
        },
    }
}

// The one place the main window is built and wired up: setup() builds it here at startup
// (tauri.conf.json only describes it, with `create: false`, so its WebView2 profile folder can be
// set per window), show_main() to replace a destroyed one. Same label, geometry, decorations
// and event handlers either way.
pub(crate) fn build_main_window(app: &AppHandle) -> tauri::Result<tauri::WebviewWindow> {
    let win = match app.get_webview_window("main") {
        Some(w) => w,
        None => crate::webview_profile::main_profile(WebviewWindowBuilder::new(app, "main", WebviewUrl::App("index.html".into())))
            .title(brand::DISPLAY_NAME)
            .inner_size(880.0, 600.0)
            .min_inner_size(f64::from(MAIN_WIN_MIN_W), f64::from(MAIN_WIN_MIN_H))
            .resizable(true)
            .decorations(false)
            .transparent(true)
            .visible(false)
            .build()?,
    };
    // show_main reaches this on the event-loop thread: a busy store (backup, import)
    // must not freeze every window, so the window is dressed from defaults and the
    // page applies the real settings once it loads.
    let settings = app
        .try_state::<Db>()
        .and_then(|s| try_lock_ignoring_poison(&s).map(|store| store.settings.clone()))
        .unwrap_or_default();
    set_capture_exclusion(&win, capture_excluded(&settings));
    if settings.always_on_top {
        let _ = win.set_always_on_top(true);
    }
    // The frameless, transparent window would show through until the frontend paints, so it is
    // dressed with the theme up front.
    {
        let eff = effective_theme(app, &theme_base_of(&settings, &settings.theme));
        let vars = theme_vars_of(&settings);
        apply_window_bg(app, &eff, vars.get("bg").map(|s| s.as_str()));
    }
    #[cfg(windows)]
    if let Ok(hwnd) = win.hwnd() {
        sessionend::hook(app, hwnd.0 as isize);
    }
    let handle2 = app.clone();
    win.on_window_event(move |event| match event {
        // Only a visible window's geometry is the user's: the size and position set on the hidden
        // window at start would otherwise clear the remembered maximized state before it is applied.
        WindowEvent::Moved(p) => {
            if p.x > -30000 && p.y > -30000 && main_is_visible(&handle2) {
                let maximized = main_is_maximized(&handle2);
                update_geom(&handle2, GeomEvent::Moved(p.x, p.y, maximized));
            }
        }
        WindowEvent::Resized(s) => {
            if s.width > 0 && s.height > 0 && main_is_visible(&handle2) {
                // Store LOGICAL pixels: physical values re-scaled
                // by the monitor factor on every start.
                let scale = handle2
                    .get_webview_window("main")
                    .and_then(|w| w.scale_factor().ok())
                    .unwrap_or(1.0);
                let logical = s.to_logical::<f64>(scale);
                let maximized = main_is_maximized(&handle2);
                update_geom(&handle2, GeomEvent::Resized(logical.width.round() as u32, logical.height.round() as u32, maximized));
            }
        }
        WindowEvent::ThemeChanged(_) => {
            // Only the "system" preference follows the OS; a custom theme always
            // inherits a fixed built-in base. The event loop never waits on the store:
            // when a backup or import holds it, a worker thread takes the turn.
            let apply = |app: &AppHandle, settings: &Settings| {
                if settings.theme == "system" {
                    push_theme(app, settings);
                }
            };
            if let Some(state) = handle2.try_state::<Db>() {
                match state.try_lock() {
                    Ok(guard) => {
                        let settings = guard.settings.clone();
                        drop(guard);
                        apply(&handle2, &settings);
                    }
                    Err(std::sync::TryLockError::Poisoned(e)) => {
                        let settings = e.into_inner().settings.clone();
                        apply(&handle2, &settings);
                    }
                    Err(std::sync::TryLockError::WouldBlock) => {
                        let app3 = handle2.clone();
                        std::thread::spawn(move || {
                            if let Some(state) = app3.try_state::<Db>() {
                                let settings = state.lock().unwrap_or_else(|e| e.into_inner()).settings.clone();
                                apply(&app3, &settings);
                            }
                        });
                    }
                }
            }
        }
        WindowEvent::CloseRequested { api, .. } => {
            // Portable always closes fully; installed honours the tray setting.
            let minimize = close_minimizes(is_portable());
            if minimize {
                api.prevent_close();
                // Hide instead of quitting; a hidden window never keeps listening.
                voice_shutdown(&handle2);
                // A hidden window never sends the end of a capture its focused field began.
                crate::shortcuts::end_hotkey_capture(&handle2);
                crate::rec_bar::rec_hid_forget("main");
                if let Some(w) = handle2.get_webview_window("main") {
                    let _ = w.hide();
                }
            } else {
                // Never vanish while an export, conversion, download, backup or import is running:
                // request_app_quit asks the main window once per quit attempt (QUIT_CONFIRMED lets the
                // answered quit through).
                api.prevent_close();
                request_app_quit(&handle2);
            }
        }
        // The operating system, not the page, names a dropped file: it is recorded here as the
        // user's pick, so the create dialog the drop opens may attach it.
        WindowEvent::DragDrop(tauri::DragDropEvent::Drop { paths, .. }) => {
            for path in paths {
                crate::asset_scope::grant_picked_file(&path.to_string_lossy());
            }
        }
        WindowEvent::Destroyed => {
            // No process without a main window: exit right away, with a watchdog in case exit() never
            // completes (a stuck shutdown handler). The watchdog starts before anything that can wait
            // on the store lock, so a backup or import holding it cannot delay it.
            let deadline = SystemTime::now() + WATCHDOG_GRACE;
            let hard_deadline = SystemTime::now() + WATCHDOG_JOB_GRACE;
            std::thread::spawn(move || loop {
                if watchdog_deadline_reached(SystemTime::now(), deadline) {
                    // A finishing export, conversion or backup gets the longer grace: killing it would leave
                    // a half-written file.
                    let busy = bg_ops_running_count() > 0
                        && !watchdog_deadline_reached(SystemTime::now(), hard_deadline);
                    if !busy {
                        append_crash_log("watchdog: forced the process to end after the main window closed");
                        std::process::exit(0);
                    }
                }
                std::thread::sleep(Duration::from_millis(200));
            });
            if let Some(state) = handle2.try_state::<Db>() {
                let mut store = state.lock().unwrap_or_else(|e| e.into_inner());
                merge_pending_geom(&mut store.settings);
                save_settings(&handle2, &store.settings);
            }
            voice_shutdown(&handle2);
            handle2.exit(0);
        }
        _ => {}
    });
    Ok(win)
}

// The close handler's decision, read from the mirrored flag so the event-loop
// thread never waits on the store lock.
pub(crate) fn close_minimizes(portable: bool) -> bool {
    !portable && crate::store::MINIMIZE_TO_TRAY.load(std::sync::atomic::Ordering::Relaxed)
}

// How long the Destroyed-event watchdog gives handle.exit(0) to actually end
// the process before forcing it.
pub(crate) const WATCHDOG_GRACE: Duration = Duration::from_secs(5);

// The longer ceiling used while a background job is still finishing, so the
// forced exit never truncates an export, conversion or backup mid-write.
pub(crate) const WATCHDOG_JOB_GRACE: Duration = Duration::from_secs(120);

// Pure decision for the watchdog thread, split out so a test can use fixed instants.
pub(crate) fn watchdog_deadline_reached(now: SystemTime, deadline: SystemTime) -> bool {
    now >= deadline
}

// Global-hotkey action: open the standalone quick-launcher instead of raising the main
// window. Replaces any launcher already open so a second press never leaves two fighting
// over the focus.
pub(crate) fn summon_launcher(app: &AppHandle) {
    LAUNCHER_PREFILL.lock().unwrap_or_else(|e| e.into_inner()).clear();
    open_launcher_window(app, false);
}

// Counts the requests to open the launcher: a rebuild still waiting for the old window to go gives up
// once a newer request has been made, or it would open the launcher again after it was closed.
pub(crate) struct LaunchRequests(AtomicU64);

impl LaunchRequests {
    pub(crate) const fn new() -> Self {
        Self(AtomicU64::new(0))
    }

    pub(crate) fn next(&self) -> u64 {
        self.0.fetch_add(1, Ordering::SeqCst) + 1
    }

    pub(crate) fn is_latest(&self, request: u64) -> bool {
        self.0.load(Ordering::SeqCst) == request
    }
}

static LAUNCHER_REQUESTS: LaunchRequests = LaunchRequests::new();

// The launcher window, shared by the hotkey and the tray filter row. `deferred` builds it
// hidden without taking focus: the tray keeps the typist's field until the launcher page has
// loaded and calls launcher_ready, since keystrokes sent earlier are lost. A launcher that
// never reports in is revealed after LAUNCHER_REVEAL_FALLBACK anyway.
pub(crate) fn open_launcher_window(app: &AppHandle, deferred: bool) {
    let request = LAUNCHER_REQUESTS.next();
    crate::rec_bar::rec_hid_forget(LAUNCHER_WIN_LABEL);
    if let Some(win) = app.get_webview_window(LAUNCHER_WIN_LABEL) {
        let _ = win.close();
        // close() only queues the teardown, and building under the same label before
        // it ran fails, which would leave no launcher at all. The rebuild waits for
        // the label off this thread: it may be the event loop that runs the teardown.
        let app2 = app.clone();
        tauri::async_runtime::spawn(async move {
            for _ in 0..50 {
                if !LAUNCHER_REQUESTS.is_latest(request) || app2.get_webview_window(LAUNCHER_WIN_LABEL).is_none() {
                    break;
                }
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
            if LAUNCHER_REQUESTS.is_latest(request) {
                build_launcher_window(&app2, deferred);
            }
        });
        return;
    }
    build_launcher_window(app, deferred);
}

fn build_launcher_window(app: &AppHandle, deferred: bool) {
    let gen = LAUNCHER_GEN.fetch_add(1, Ordering::SeqCst) + 1;
    // Event-loop thread: never wait on the store. Busy means "keep it out of screen
    // captures", the cautious default.
    let excluded = {
        let state: State<Db> = app.state();
        try_lock_ignoring_poison(&state).map(|store| capture_excluded(&store.settings)).unwrap_or(true)
    };
    let rect = launcher_rect(app);
    let win = match crate::webview_profile::main_profile(WebviewWindowBuilder::new(app, LAUNCHER_WIN_LABEL, WebviewUrl::App("launcher.html".into())))
        .title(brand::DISPLAY_NAME)
        .inner_size(LAUNCHER_WIN_W, LAUNCHER_WIN_H) // placeholder: set_bounds_phys owns the real box
        .decorations(false)
        .transparent(true)
        .always_on_top(true)
        .skip_taskbar(true)
        .resizable(false)
        .shadow(false)
        .focused(!deferred) // a hidden window built focused still takes the focus from the tray
        .visible(false) // sized in physical pixels first, so nothing flashes at the wrong size
        .build()
    {
        Ok(w) => w,
        Err(_) => return,
    };
    let _ = win.set_background_color(Some(tauri::webview::Color(0, 0, 0, 0)));
    set_capture_exclusion(&win, excluded);
    set_bounds_phys(&win, rect);
    if !deferred {
        let _ = win.show();
        let _ = win.set_focus();
        return;
    }
    let handle = app.clone();
    let _ = std::thread::Builder::new().name("launcher-reveal".into()).spawn(move || {
        std::thread::sleep(LAUNCHER_REVEAL_FALLBACK);
        if LAUNCHER_GEN.load(Ordering::SeqCst) == gen {
            reveal_launcher(&handle);
        }
    });
}

// Shows the launcher and gives it the focus, unless it already is on screen.
pub(crate) fn reveal_launcher(app: &AppHandle) {
    crate::rec_bar::rec_hid_forget(LAUNCHER_WIN_LABEL);
    if let Some(win) = app.get_webview_window(LAUNCHER_WIN_LABEL) {
        if !win.is_visible().unwrap_or(false) {
            let _ = win.show();
            let _ = win.set_focus();
        }
    }
}

// Open the project's GitHub page in the default browser. The URLs are hardcoded so the
// webview can never open an arbitrary address.
#[tauri::command(async)]
pub(crate) fn open_repo(page: Option<String>, model: Option<String>) -> Result<(), String> {
    let url = match page.as_deref() {
        // A model's page on the model host, from the catalog only.
        Some("whisper-model") => {
            let m = model.as_deref().and_then(crate::whisper::whisper_model).ok_or("whisper-unknown-model")?;
            m.page_url.to_string()
        }
        Some("releases") => format!("{}/releases", repo_url()),
        Some("privacy") => format!("{}/blob/main/PRIVACY.md", repo_url()),
        _ => repo_url(),
    };
    let mut cmd = std::process::Command::new(crate::webview2::system_exe("cmd.exe"));
    cmd.args(["/C", "start", "", &url]);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    cmd.spawn().map_err(|e| e.to_string())?;
    Ok(())
}

// Generated at build time (build.rs) from the real dependency manifests and embedded as a
// JSON string for the frontend; build.rs writes THIRD-PARTY-NOTICES.md from the same source.
pub(crate) static THIRD_PARTY_LICENSES_JSON: &str =
    include_str!(concat!(env!("OUT_DIR"), "/third_party_licenses.json"));

#[tauri::command]
pub(crate) fn third_party_notices() -> &'static str {
    THIRD_PARTY_LICENSES_JSON
}

// The window's minimum logical size at a webview zoom factor: the 680x460 floor grown by the
// factor keeps that many CSS pixels visible, capped to the monitor.
pub(crate) fn zoom_min_size(factor: f64, cap: (u32, u32)) -> (u32, u32) {
    scaled_min_size((MAIN_WIN_MIN_W, MAIN_WIN_MIN_H), factor, cap)
}

// The same rule for any window's minimum.
pub(crate) fn scaled_min_size(base: (u32, u32), factor: f64, cap: (u32, u32)) -> (u32, u32) {
    let min_w = ((base.0 as f64 * factor).round() as u32).min(cap.0);
    let min_h = ((base.1 as f64 * factor).round() as u32).min(cap.1);
    (min_w, min_h)
}

// The minimum of a window without an interface zoom of its own: it grows with the Windows text
// size only.
pub(crate) fn text_min_size(base: (u32, u32), monitor: Option<tauri::window::Monitor>) -> (u32, u32) {
    scaled_min_size(base, composed_zoom(1.0, current_text_scale()), monitor_cap(monitor))
}

// Sets that minimum on an open window and grows the window when it is below it.
pub(crate) fn hold_text_min_size(win: &tauri::WebviewWindow, base: (u32, u32)) {
    let monitor = win.current_monitor().ok().flatten().or_else(|| win.primary_monitor().ok().flatten());
    set_min_and_grow(win, text_min_size(base, monitor));
}

fn set_min_and_grow(win: &tauri::WebviewWindow, (min_w, min_h): (u32, u32)) {
    let _ = win.set_min_size(Some(tauri::LogicalSize::new(min_w, min_h)));
    if let Ok(size) = win.outer_size() {
        let scale = win.scale_factor().unwrap_or(1.0);
        // Round like scaled_min_size, not truncate: a size right at the new minimum could otherwise
        // read 1px under it and shave the other, already fine dimension too.
        let cur_w = (size.width as f64 / scale).round() as u32;
        let cur_h = (size.height as f64 / scale).round() as u32;
        if cur_w < min_w || cur_h < min_h {
            let _ = win.set_size(tauri::LogicalSize::new(cur_w.max(min_w), cur_h.max(min_h)));
        }
    }
}

// The zoom a screen can hold: past it the page would show fewer CSS pixels than the smallest
// window. 100 % always stays allowed.
pub(crate) fn zoom_fit(factor: f64, area: (u32, u32)) -> f64 {
    let room = (area.0 as f64 / MAIN_WIN_MIN_W as f64).min(area.1 as f64 / MAIN_WIN_MIN_H as f64);
    factor.clamp(0.75, 3.0).min(room.max(1.0))
}

// A monitor's work area (the screen minus the taskbar) in logical pixels, or effectively no
// limit when no monitor is known.
fn work_area_logical(monitor: Option<tauri::window::Monitor>) -> (u32, u32) {
    monitor
        .map(|m| {
            let s = m.work_area().size;
            (
                (s.width as f64 / m.scale_factor()) as u32,
                (s.height as f64 / m.scale_factor()) as u32,
            )
        })
        .unwrap_or((u32::MAX, u32::MAX))
}

// Scale the main-window UI with the webview's native zoom (like Ctrl +/-). Unlike a CSS
// `zoom` on <body>, it keeps event coordinates and getBoundingClientRect in one space, so
// popup placement and grid hit-testing stay correct. Clamped to the slider's 75-300% range
// and to what the monitor's work area can hold.
#[tauri::command]
pub(crate) fn set_ui_zoom(app: AppHandle, factor: f64) -> Result<(), String> {
    UI_ZOOM_BITS.store(factor.to_bits(), Ordering::Relaxed);
    apply_ui_zoom(&app, factor)
}

// The last interface-size zoom asked for, so a change of the Windows text size can size the window
// again without the page asking.
static UI_ZOOM_BITS: AtomicU64 = AtomicU64::new(0x3FF0_0000_0000_0000); // 1.0

// Size the main window again after the Windows text size changed.
pub(crate) fn refit_main_window(app: &AppHandle) {
    let _ = apply_ui_zoom(app, f64::from_bits(UI_ZOOM_BITS.load(Ordering::Relaxed)));
}

fn apply_ui_zoom(app: &AppHandle, factor: f64) -> Result<(), String> {
    if let Some(win) = app.get_webview_window("main") {
        let area = work_area_logical(win.current_monitor().ok().flatten().or_else(|| win.primary_monitor().ok().flatten()));
        let f = zoom_fit(factor, area);
        set_wanted_zoom(&win, f)?;
        // Grow the window's minimum by the zoom factor, and the window itself if it is smaller, so
        // the header and composer stay reachable (the fixed OS minimum shows fewer CSS pixels as
        // zoom climbs). Capped against the monitor the window is on now, falling back to primary.
        let cap = monitor_cap(win.current_monitor().ok().flatten().or_else(|| win.primary_monitor().ok().flatten()));
        set_min_and_grow(&win, zoom_min_size(composed_zoom(f, current_text_scale()), cap));
    }
    Ok(())
}

// ---------- Window geometry ----------

pub(crate) fn point_on_monitor(monitors: &[tauri::Monitor], x: i32, y: i32) -> bool {
    monitors.iter().any(|m| {
        let p = m.position();
        let s = m.size();
        x >= p.x && x < p.x + s.width as i32 && y >= p.y && y < p.y + s.height as i32
    })
}

// The screen a window with its corner at (x, y) can be reached on: the one under its title bar
// point, else one that still shows a grabbable piece of the title bar. `width` is logical,
// `screens` carry their scale factor.
pub(crate) fn home_screen(x: i32, y: i32, width: u32, screens: &[(Rect, f64)]) -> Option<usize> {
    let (px, py) = (f64::from(x + 40), f64::from(y + 20));
    let in_row = |m: &Rect| py >= m.y && py < m.bottom();
    screens.iter().position(|(m, _)| in_row(m) && px >= m.x && px < m.right()).or_else(|| {
        screens.iter().position(|(m, s)| {
            let right = f64::from(x) + f64::from(width) * s;
            in_row(m) && right.min(m.right()) - f64::from(x).max(m.x) >= TITLE_GRAB_W
        })
    })
}

const TITLE_GRAB_W: f64 = 40.0;

fn monitor_boxes(monitors: &[tauri::Monitor]) -> Vec<(Rect, f64)> {
    monitors
        .iter()
        .map(|m| {
            let (p, s) = (m.position(), m.size());
            let rect = Rect { x: f64::from(p.x), y: f64::from(p.y), w: f64::from(s.width), h: f64::from(s.height) };
            (rect, m.scale_factor())
        })
        .collect()
}

// Keep in sync with tauri.conf.json's main-window minWidth/minHeight. The OS/WebView2
// minSize constraint only guards interactive resize-dragging, not a programmatic
// set_size() call: resolve_geometry's first-start branch has to floor itself.
pub(crate) const MAIN_WIN_MIN_W: u32 = 680;
pub(crate) const MAIN_WIN_MIN_H: u32 = 460;

// Center a window of the given LOGICAL size on the primary monitor.
pub(crate) fn centered_on_primary(main: &tauri::WebviewWindow, width: u32, height: u32) -> WindowGeom {
    if let Some(m) = main.primary_monitor().ok().flatten() {
        let p = m.position();
        let s = m.size();
        let pw = (width as f64 * m.scale_factor()) as u32;
        let ph = (height as f64 * m.scale_factor()) as u32;
        let x = p.x + (s.width.saturating_sub(pw) / 2) as i32;
        let y = p.y + (s.height.saturating_sub(ph) / 2) as i32;
        return WindowGeom { x, y, width, height, maximized: false };
    }
    WindowGeom { x: 100, y: 100, width, height, maximized: false }
}

// A monitor's usable size in logical pixels, or effectively no cap when none is given
// (lookup failed). The zoom clamp already bounds the multiplication fed to zoom_min_size.
pub(crate) fn monitor_cap(monitor: Option<tauri::window::Monitor>) -> (u32, u32) {
    monitor
        .map(|m| {
            let s = m.size();
            (
                (s.width as f64 / m.scale_factor()) as u32,
                (s.height as f64 / m.scale_factor()) as u32,
            )
        })
        .unwrap_or((u32::MAX, u32::MAX))
}

// First start: 50% of the primary monitor, centered. Afterwards the saved size
// is kept (capped at the monitor); if its monitor is gone, re-center.
pub(crate) fn resolve_geometry(main: &tauri::WebviewWindow, saved: Option<WindowGeom>) -> WindowGeom {
    // Hard cap: the window can never start larger than the monitor it comes back on (the
    // primary one when the saved spot is on no monitor any more).
    let cap = monitor_cap(main.primary_monitor().ok().flatten());
    if let Some(mut g) = saved {
        if g.width > 0 && g.height > 0 {
            let monitors = main.available_monitors().unwrap_or_default();
            if let Some(home) = home_screen(g.x, g.y, g.width, &monitor_boxes(&monitors)).map(|i| &monitors[i]) {
                let home_cap = monitor_cap(Some(home.clone()));
                g.width = g.width.min(home_cap.0);
                g.height = g.height.min(home_cap.1);
                return g;
            }
            g.width = g.width.min(cap.0);
            g.height = g.height.min(cap.1);
            let mut c = centered_on_primary(main, g.width, g.height);
            c.maximized = g.maximized;
            return c;
        }
    }
    // First start: 50% x 50% of the primary screen (logical), centered.
    let (width, height) = (
        (cap.0 / 2).max(MAIN_WIN_MIN_W).min(cap.0),
        (cap.1 / 2).max(MAIN_WIN_MIN_H).min(cap.1),
    );
    centered_on_primary(main, width, height)
}

// A main window that stays hidden at start (tray start, capture or editor launch) waits beside
// its saved monitor instead of on it: a hidden transparent window parked on a screen can leave
// its last web view frame there as a white field that nothing can click. tray_wake_rect picks a
// spot outside every monitor whose nearest monitor has the same scale, so the page lays out at
// the right zoom and the later show crosses no DPI boundary.
pub(crate) fn park_hidden_main(app: &AppHandle, win: &tauri::WebviewWindow, geom: &WindowGeom) {
    let spot = parked_main_rect(geom, &crate::tray::monitor_scales(app));
    let _ = win.set_position(PhysicalPosition::new(spot.x.round() as i32, spot.y.round() as i32));
}

// The parking spot for park_hidden_main. `geom` holds a physical position and a logical size,
// scaled here by the monitor the saved position is on; `monitors` as for tray_wake_rect.
pub(crate) fn parked_main_rect(geom: &WindowGeom, monitors: &[(Rect, f64)]) -> Rect {
    let scale = home_screen(geom.x, geom.y, geom.width, monitors).map_or(1.0, |i| monitors[i].1);
    let r = Rect {
        x: f64::from(geom.x),
        y: f64::from(geom.y),
        w: f64::from(geom.width) * scale,
        h: f64::from(geom.height) * scale,
    };
    crate::tray::tray_wake_rect(r, monitors)
}

// Puts a parked main window back at its saved place. Paths that show the main window directly
// (a capture result, the editor) call this first; show_main applies the geometry itself.
pub(crate) fn unpark_main(app: &AppHandle, win: &tauri::WebviewWindow) {
    let Ok(pos) = win.outer_position() else { return };
    let monitors = win.available_monitors().unwrap_or_default();
    let width = win.outer_size().map_or(0.0, |s| f64::from(s.width) / win.scale_factor().unwrap_or(1.0));
    if home_screen(pos.x, pos.y, width.round() as u32, &monitor_boxes(&monitors)).is_some() {
        return;
    }
    let saved = app
        .try_state::<Db>()
        .and_then(|state| try_lock_ignoring_poison(&state).map(|store| store.settings.window))
        .flatten();
    let g = resolve_geometry(win, saved);
    let _ = win.set_size(tauri::LogicalSize::new(g.width, g.height));
    let _ = win.set_position(PhysicalPosition::new(g.x, g.y));
}

// Whether the main window is visible right now (false when it cannot be asked).
fn main_is_visible(handle: &AppHandle) -> bool {
    handle.get_webview_window("main").and_then(|w| w.is_visible().ok()).unwrap_or(false)
}

// Whether the main window is maximized right now (false when it cannot be asked).
fn main_is_maximized(handle: &AppHandle) -> bool {
    handle.get_webview_window("main").and_then(|w| w.is_maximized().ok()).unwrap_or(false)
}

// A maximized window only sets the flag: its bounds are the work area, not the user's size, so the
// stored normal bounds stay for the next un-maximize or start.
pub(crate) fn geom_after_move(g: &mut WindowGeom, x: i32, y: i32, maximized: bool) {
    g.maximized = maximized;
    if !maximized {
        g.x = x;
        g.y = y;
    }
}

pub(crate) fn geom_after_resize(g: &mut WindowGeom, width: u32, height: u32, maximized: bool) {
    g.maximized = maximized;
    if !maximized {
        g.width = width;
        g.height = height;
    }
}

// One move or resize of the main window, as the event reported it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum GeomEvent {
    Moved(i32, i32, bool),
    Resized(u32, u32, bool),
}

fn apply_geom_event(g: &mut WindowGeom, ev: GeomEvent) {
    match ev {
        GeomEvent::Moved(x, y, maximized) => geom_after_move(g, x, y, maximized),
        GeomEvent::Resized(w, h, maximized) => geom_after_resize(g, w, h, maximized),
    }
}

// The latest move and the latest resize that found the store busy, waiting for the next event or
// the final save to carry them in.
static PENDING_GEOM: Mutex<(Option<GeomEvent>, Option<GeomEvent>)> = Mutex::new((None, None));

// Applies what a busy store made update_geom hold back. Call with the store held.
pub(crate) fn merge_pending_geom(settings: &mut Settings) {
    let (moved, resized) = std::mem::take(&mut *PENDING_GEOM.lock().unwrap_or_else(|e| e.into_inner()));
    for ev in [moved, resized].into_iter().flatten() {
        let mut g = settings.window.unwrap_or(WindowGeom { x: 0, y: 0, width: 0, height: 0, maximized: false });
        apply_geom_event(&mut g, ev);
        settings.window = Some(g);
    }
}

// Persist a partial geometry update in memory (flushed to disk on close).
pub(crate) fn update_geom(handle: &AppHandle, ev: GeomEvent) {
    if let Some(state) = handle.try_state::<Db>() {
        // try_lock, never block: this runs on the event-loop thread for every move/
        // resize tick. If the store is busy (e.g. a backup VACUUM holds the lock), the event
        // is kept aside and merged by the next update or the save when the window closes, so
        // the last geometry of a drag is not lost.
        let mut store = match state.try_lock() {
            Ok(g) => g,
            Err(std::sync::TryLockError::Poisoned(e)) => e.into_inner(),
            Err(std::sync::TryLockError::WouldBlock) => {
                hold_geom_event(ev);
                settle_held_geom(handle);
                return;
            }
        };
        merge_pending_geom(&mut store.settings);
        let mut g = store.settings.window.unwrap_or(WindowGeom { x: 0, y: 0, width: 0, height: 0, maximized: false });
        apply_geom_event(&mut g, ev);
        store.settings.window = Some(g);
        // Only marks the debounce: a sign-out, shutdown or crash finds the geometry owed to disk.
        crate::store::save_settings_soon();
    }
}

// A held event is owed to disk as well; a worker applies it once the store is free, so it does not
// wait for a next move that may never come.
static GEOM_WORKER: AtomicBool = AtomicBool::new(false);

fn settle_held_geom(app: &AppHandle) {
    crate::store::save_settings_soon();
    if GEOM_WORKER.swap(true, Ordering::SeqCst) {
        return;
    }
    let app = app.clone();
    std::thread::spawn(move || {
        if let Some(state) = app.try_state::<Db>() {
            let mut store = lock(&state);
            // Cleared before the merge: an event held from here on starts its own worker.
            GEOM_WORKER.store(false, Ordering::SeqCst);
            merge_pending_geom(&mut store.settings);
            crate::store::save_settings_soon();
        }
    });
}

pub(crate) fn hold_geom_event(ev: GeomEvent) {
    let mut slot = PENDING_GEOM.lock().unwrap_or_else(|e| e.into_inner());
    match ev {
        GeomEvent::Moved(..) => slot.0 = Some(ev),
        GeomEvent::Resized(..) => slot.1 = Some(ev),
    }
}
