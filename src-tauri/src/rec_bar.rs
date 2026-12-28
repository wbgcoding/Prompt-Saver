use super::*;

// ---- Recording control bar: a small always-on-top window with its own
// WDA_EXCLUDEFROMCAPTURE (unconditional, unlike the pill windows' privacy setting: the bar
// must never appear in the recording), pinned top-centre of the recorded monitor or to the
// top-right corner of the recorded window, following it while it moves. ----

#[cfg(windows)]
pub(crate) fn monitor_bounds(hmonitor: isize) -> Option<(i32, i32, i32, i32)> {
    monitor_rects(hmonitor).map(|(full, _)| full)
}

// The display without the taskbar and other docked bars.
#[cfg(windows)]
pub(crate) fn monitor_work_area(hmonitor: isize) -> Option<(i32, i32, i32, i32)> {
    monitor_rects(hmonitor).map(|(_, work)| work)
}

// A display's full rectangle and its work area, each (left, top, right, bottom).
#[cfg(windows)]
#[allow(clippy::type_complexity)]
fn monitor_rects(hmonitor: isize) -> Option<((i32, i32, i32, i32), (i32, i32, i32, i32))> {
    #[repr(C)]
    struct RectI { left: i32, top: i32, right: i32, bottom: i32 }
    #[repr(C)]
    struct MonitorInfoW { size: u32, monitor: RectI, work: RectI, flags: u32 }
    #[link(name = "user32")]
    extern "system" {
        fn GetMonitorInfoW(hmonitor: isize, info: *mut MonitorInfoW) -> i32;
    }
    let mut info = MonitorInfoW {
        size: std::mem::size_of::<MonitorInfoW>() as u32,
        monitor: RectI { left: 0, top: 0, right: 0, bottom: 0 },
        work: RectI { left: 0, top: 0, right: 0, bottom: 0 },
        flags: 0,
    };
    if unsafe { GetMonitorInfoW(hmonitor, &mut info) } == 0 {
        return None;
    }
    let edges = |r: &RectI| (r.left, r.top, r.right, r.bottom);
    Some((edges(&info.monitor), edges(&info.work)))
}

#[cfg(windows)]
pub(crate) fn primary_hmonitor() -> isize {
    #[link(name = "user32")]
    extern "system" {
        fn MonitorFromWindow(hwnd: isize, flags: u32) -> isize;
    }
    const MONITOR_DEFAULTTOPRIMARY: u32 = 1;
    unsafe { MonitorFromWindow(0, MONITOR_DEFAULTTOPRIMARY) }
}

// The monitor the nearest part of a window sits on, also for a minimized or vanished one.
#[cfg(windows)]
pub(crate) fn nearest_hmonitor(hwnd: isize) -> isize {
    #[link(name = "user32")]
    extern "system" {
        fn MonitorFromWindow(hwnd: isize, flags: u32) -> isize;
    }
    const MONITOR_DEFAULTTONEAREST: u32 = 2;
    unsafe { MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST) }
}

// The monitor whose bounds place the bar when a window target has no usable rectangle. A
// window handle is no monitor handle, so it is resolved to the monitor it is on; a monitor
// target already is one. Zero stands for "none known" and falls back to the primary.
pub(crate) fn rec_bar_monitor(target_kind: &str, handle: isize, from_window: impl Fn(isize) -> isize, primary: impl Fn() -> isize) -> isize {
    let hmon = if target_kind == "window" { from_window(handle) } else { handle };
    if hmon == 0 { primary() } else { hmon }
}

// The bar's corner for a recorded window: its top right, kept inside the work area so Stop stays in
// reach beside a window that hangs over a screen edge. Rectangles are (left, top, right, bottom).
pub(crate) fn rec_bar_spot(
    window: (i32, i32, i32, i32),
    bar: (u32, u32),
    work: Option<(i32, i32, i32, i32)>,
) -> (i32, i32) {
    let (left, top, right, _) = window;
    let (x, y) = ((right - bar.0 as i32 - 12).max(left), top + 12);
    let Some((wl, wt, wr, wb)) = work else { return (x, y) };
    let work = crate::floating::Rect { x: wl as f64, y: wt as f64, w: (wr - wl) as f64, h: (wb - wt) as f64 };
    let (x, y) = crate::floating::clamp_to_work(work, bar.0 as f64, bar.1 as f64, x as f64, y as f64);
    (x as i32, y as i32)
}

#[cfg(windows)]
pub(crate) fn external_window_rect(hwnd: isize) -> Option<(i32, i32, i32, i32)> {
    #[repr(C)]
    struct RectW { left: i32, top: i32, right: i32, bottom: i32 }
    #[link(name = "user32")]
    extern "system" {
        fn GetWindowRect(hwnd: isize, r: *mut RectW) -> i32;
        fn IsWindow(hwnd: isize) -> i32;
    }
    if unsafe { IsWindow(hwnd) } == 0 {
        return None;
    }
    let mut r = RectW { left: 0, top: 0, right: 0, bottom: 0 };
    if unsafe { GetWindowRect(hwnd, &mut r) } == 0 {
        return None;
    }
    Some((r.left, r.top, r.right, r.bottom))
}

// A minimized window reports a rect far off-screen (about -32000), which must never place the bar.
#[cfg(windows)]
pub(crate) fn window_is_minimized(hwnd: isize) -> bool {
    #[link(name = "user32")]
    extern "system" {
        fn IsIconic(hwnd: isize) -> i32;
    }
    unsafe { IsIconic(hwnd) != 0 }
}

#[cfg(windows)]
pub(crate) fn position_rec_bar(win: &tauri::WebviewWindow, target_kind: &str, hwnd_or_monitor: isize) {
    let size = win.outer_size().unwrap_or(PhysicalSize::new(320, 56));
    place_rec_bar(win, target_kind, hwnd_or_monitor, size);
    // Landing on a display with another scale resizes the bar, which moves its centre and its
    // right edge: place it again from the new size.
    if let Ok(now) = win.outer_size() {
        if now != size {
            place_rec_bar(win, target_kind, hwnd_or_monitor, now);
        }
    }
}

#[cfg(windows)]
fn place_rec_bar(win: &tauri::WebviewWindow, target_kind: &str, hwnd_or_monitor: isize, size: PhysicalSize<u32>) {
    if target_kind == "window" {
        let rect = if window_is_minimized(hwnd_or_monitor) { None } else { external_window_rect(hwnd_or_monitor) };
        if let Some(rect) = rect {
            let work = monitor_work_area(nearest_hmonitor(hwnd_or_monitor));
            let (x, y) = rec_bar_spot(rect, (size.width, size.height), work);
            let _ = win.set_position(PhysicalPosition::new(x, y));
            return;
        }
    }
    let hmon = rec_bar_monitor(target_kind, hwnd_or_monitor, nearest_hmonitor, primary_hmonitor);
    if let Some((left, top, right, _bottom)) = monitor_bounds(hmon) {
        let x = left + (right - left) / 2 - size.width as i32 / 2;
        let y = top + 16;
        let _ = win.set_position(PhysicalPosition::new(x, y));
    }
}

#[cfg(windows)]
// Bumped on every spawn_rec_bar_follow call so an old follow thread notices it was
// superseded (a hide+show within one poll tick spawns a new thread for a new hwnd) and
// exits instead of fighting the new thread over positioning or auto-stopping the wrong
// session when its stale hwnd closes.
pub(crate) static REC_BAR_FOLLOW_GEN: AtomicU64 = AtomicU64::new(0);

// Once the user has dragged the bar, the poll must stop re-snapping it to the tracked
// window's corner. Reset true at the start of every follow thread (a fresh recording gets
// auto-follow back), flipped false by rec_bar_mark_moved() when a drag begins. The
// window-closed/stop check runs regardless.
pub(crate) static REC_BAR_FOLLOWING: AtomicBool = AtomicBool::new(true);

#[tauri::command]
pub(crate) fn rec_bar_mark_moved() {
    REC_BAR_FOLLOWING.store(false, Ordering::SeqCst);
}

// Whether the bar may close after a stop attempt: the stop went through, or
// there is no session left and none is being swapped in.
pub(crate) fn follow_stop_settled(stop_ok: bool, recording: bool, switching: bool) -> bool {
    stop_ok || (!recording && !switching)
}

// Runs a stop that a "finish and continue" restart can refuse for a moment, again after each
// wait until it goes through or the state says there is nothing left to wait for (the same
// test the bar's follow thread uses). `state` reads (recording, switching). True once stopped.
pub(crate) fn stop_until_settled(
    tries: u32, mut stop: impl FnMut() -> bool, mut state: impl FnMut() -> (bool, bool), mut wait: impl FnMut(),
) -> bool {
    for attempt in 0..tries {
        if stop() {
            return true;
        }
        let (recording, switching) = state();
        if follow_stop_settled(false, recording, switching) {
            return false;
        }
        if attempt + 1 < tries {
            wait();
        }
    }
    false
}

// Re-asserts the bar's position every 200ms while a window target moves or resizes,
// stopping once the bar is hidden/closed or the recorded window is gone. Tauri has no
// "external window moved" event, so this is a poll loop like the scheduler module's
// periodic jobs.
#[cfg(windows)]
pub(crate) fn spawn_rec_bar_follow(app: AppHandle, hwnd: isize) {
    let my_gen = REC_BAR_FOLLOW_GEN.fetch_add(1, Ordering::SeqCst) + 1;
    REC_BAR_FOLLOWING.store(true, Ordering::SeqCst);
    let _ = std::thread::Builder::new().name("rec-bar-follow".into()).spawn(move || loop {
        std::thread::sleep(std::time::Duration::from_millis(200));
        if REC_BAR_FOLLOW_GEN.load(Ordering::SeqCst) != my_gen {
            break;
        }
        let Some(win) = app.get_webview_window("rec-bar") else { break };
        if !win.is_visible().unwrap_or(false) {
            break;
        }
        if external_window_rect(hwnd).is_none() {
            // The recorded window itself closed mid-recording: the capture source
            // is gone, so auto-stop (keeping the file so far) rather than leaving
            // a dead session running and the bar stuck at its last position.
            let stop_ok = stop_recording_now(&app).is_ok();
            // A refused stop (a continue holds the session out of the state)
            // is retried on the next tick; the bar closes once it went
            // through or nothing records or switches any more.
            if follow_stop_settled(stop_ok, recording_active(&app), REC_STARTING.load(Ordering::SeqCst)) {
                let _ = win.hide();
                break;
            }
            continue;
        }
        // While the recorded window is minimized the bar stays where it is, reachable.
        if REC_BAR_FOLLOWING.load(Ordering::SeqCst) && !window_is_minimized(hwnd) {
            position_rec_bar(&win, "window", hwnd);
        }
    });
}

// Insurance against a regression like the show_rec_bar bug: if the bar's window exists but
// is invisible while a recording runs, the user could not stop it. Registered at startup;
// the recording_active() check makes every tick a no-op outside a recording, so the cost is
// one cheap state read every few seconds.
pub(crate) fn rec_bar_heal_tick(app: &AppHandle) {
    if !recording_active(app) || require_capture_tools_for(app).is_err() {
        return;
    }
    if let Some(win) = app.get_webview_window("rec-bar") {
        if !win.is_visible().unwrap_or(true) {
            append_crash_log("rec-bar: hidden while a recording is running, showing it again");
            crate::floating::show_without_focus(&win);
            // The page outlives every take: without the reset it may still hold the
            // last take's stopped state, with Stop disabled.
            let _ = app.emit_to("rec-bar", "rec-bar-reset", ());
            // The loop that follows a recorded window ended when it found the bar hidden, and it is
            // also what notices that the window was closed.
            #[cfg(windows)]
            {
                let (kind, id) = REC_BAR_TARGET.lock().unwrap_or_else(|e| e.into_inner()).clone();
                if kind == "window" {
                    spawn_rec_bar_follow(app.clone(), id);
                }
            }
        }
    }
}

// Remembers the target the bar is currently anchored to, so fit_rec_bar can
// re-run the same placement show_rec_bar used after a resize without the
// frontend having to resend a target it never itself tracked.
pub(crate) static REC_BAR_TARGET: Mutex<(String, isize)> = Mutex::new((String::new(), 0));

// Async on purpose: a synchronous command runs on the main thread, and building
// a webview window from there never returns: the window gets created, but
// every step after build() (capture exclusion, positioning, show) is skipped,
// leaving an invisible bar and a recording with no way to stop it.
#[tauri::command]
pub(crate) async fn show_rec_bar(app: AppHandle, target_kind: String, id: i64) -> Result<(), String> {
    crate::require_capture_tools_for(&app)?;
    #[cfg(windows)]
    {
        let label = "rec-bar";
        let win = match app.get_webview_window(label) {
            Some(w) => w,
            None => crate::webview_profile::main_profile(WebviewWindowBuilder::new(&app, label, WebviewUrl::App("recbar.html".into())))
                .title("")
                .decorations(false)
                .transparent(true)
                .always_on_top(true)
                .skip_taskbar(true)
                .resizable(false)
                .shadow(false)
                .inner_size(320.0, 56.0)
                .visible(false)
                // A new page would otherwise take the keyboard while it is still hidden.
                .focused(false)
                .build()
                .map_err(|e| e.to_string())?,
        };
        let _ = win.set_background_color(Some(tauri::webview::Color(0, 0, 0, 0)));
        // Unconditional: not gated by the privacy screenshot-exclusion setting.
        // The bar must never appear in the recording no matter what.
        set_capture_exclusion(&win, true);
        *REC_BAR_TARGET.lock().unwrap_or_else(|e| e.into_inner()) = (target_kind.clone(), id as isize);
        // A new recording starts anchored to its target again, whatever the last drag did.
        REC_BAR_FOLLOWING.store(true, Ordering::SeqCst);
        position_rec_bar(&win, &target_kind, id as isize);
        crate::floating::show_without_focus(&win);
        // A reused bar page still holds the last recording's state.
        let _ = app.emit_to(label, "rec-bar-reset", ());
        if target_kind == "window" {
            spawn_rec_bar_follow(app.clone(), id as isize);
        }
        Ok(())
    }
}

// The bar's own content decides its size: recbar.js measures its real content box after
// every layout change and asks for exactly that (a fixed window clipped the stop/cancel
// buttons when an optional icon was shown). Re-running position_rec_bar keeps the bar
// anchored as show_rec_bar first placed it instead of pinned at its old top-left corner as
// the width changes.
#[tauri::command]
pub(crate) fn fit_rec_bar(app: AppHandle, width: f64, height: f64) {
    #[cfg(windows)]
    {
        if let Some(win) = app.get_webview_window("rec-bar") {
            let _ = win.set_size(tauri::LogicalSize::new(width, height));
            let (target_kind, id) = REC_BAR_TARGET.lock().unwrap_or_else(|e| e.into_inner()).clone();
            // A bar the user dragged elsewhere keeps its spot when its width changes.
            if !target_kind.is_empty() && REC_BAR_FOLLOWING.load(Ordering::SeqCst) {
                position_rec_bar(&win, &target_kind, id);
            }
        }
    }
}

#[tauri::command]
pub(crate) fn hide_rec_bar(app: AppHandle) {
    if let Some(w) = app.get_webview_window("rec-bar") {
        let _ = w.hide();
    }
}

// A region recording's own outline, standing in for the Windows capture border that a
// region target switches off (recording::border_setting_for_target): WGC captures the whole
// monitor and the app crops it, so the OS border would ring the entire screen.
// Click-through, always-on-top and capture-excluded like the rec bar, but built fresh per
// recording and destroyed afterwards, since a region's rect differs every time. Never
// focused: showing it must not steal keyboard focus from the recorded app. Monitor and
// Window recordings keep the OS border and never call this.
// Bumped for every outline window shown or torn down, so a re-apply queued for an earlier
// outline can never touch the next recording's one.
pub(crate) static REC_OUTLINE_GEN: AtomicU64 = AtomicU64::new(0);

pub(crate) fn outline_closure_is_current(gen: u64, current: u64) -> bool {
    gen == current
}

// The outline's shipped frame colour, the one recoutline.html falls back to.
pub(crate) const REC_OUTLINE_DEFAULT_COLOR: &str = "#2563eb";

// The `recOutline` switch ships on: only an explicit false hides the frame.
pub(crate) fn rec_outline_wanted(settings: &Settings) -> bool {
    settings.ui_flags.get("recOutline").copied().unwrap_or(true)
}

// The stored colour, or the default when it is missing or not a plain
// `#rrggbb`. The value ends up inside a script string handed to the outline
// window, so nothing but six hex digits may ever pass.
pub(crate) fn rec_outline_color(settings: &Settings) -> String {
    match settings.ui_texts.get("recOutlineColor") {
        Some(c) if c.len() == 7 && c.starts_with('#') && c[1..].bytes().all(|b| b.is_ascii_hexdigit()) => c.to_ascii_lowercase(),
        _ => REC_OUTLINE_DEFAULT_COLOR.to_string(),
    }
}

// What a recording start asks the outline for: the region and the colour, or
// nothing when the target has no outline (monitor and window recordings) or
// the user switched it off.
pub(crate) fn rec_outline_request(settings: &Settings, rect: Option<(i32, i32, u32, u32)>) -> Option<((i32, i32, u32, u32), String)> {
    if !rec_outline_wanted(settings) {
        return None;
    }
    rect.map(|r| (r, rec_outline_color(settings)))
}

// Runs in the outline window before its page, so the frame has its colour from
// the first paint. The page reads it from the `--outline-color` variable.
pub(crate) fn rec_outline_init_script(color: &str) -> String {
    format!(
        "(function(){{var c='{color}';var a=function(){{document.documentElement.style.setProperty('--outline-color',c);}};if(document.readyState==='loading'){{document.addEventListener('DOMContentLoaded',a);}}else{{a();}}}})();"
    )
}

#[cfg(windows)]
pub(crate) fn show_rec_outline(app: &AppHandle, rect: (i32, i32, u32, u32), color: &str) {
    let label = "rec-outline";
    if app.get_webview_window(label).is_some() {
        return;
    }
    let gen = REC_OUTLINE_GEN.fetch_add(1, Ordering::SeqCst) + 1;
    let win = match crate::webview_profile::main_profile(WebviewWindowBuilder::new(app, label, WebviewUrl::App("recoutline.html".into())))
        .initialization_script(rec_outline_init_script(color))
        .title("")
        .decorations(false)
        .transparent(true)
        .always_on_top(true)
        .skip_taskbar(true)
        .resizable(false)
        .shadow(false)
        .visible(false)
        .focused(false)
        .build()
    {
        Ok(w) => w,
        // A missing outline is a cosmetic loss, never worth failing an
        // already-started recording over.
        Err(_) => return,
    };
    let _ = win.set_background_color(Some(tauri::webview::Color(0, 0, 0, 0)));
    // Unconditional like the rec bar: it must never appear in the recording whatever the
    // privacy setting says. Applied while the window is still hidden, before any placement.
    set_capture_exclusion(&win, true);
    let _ = win.set_ignore_cursor_events(true); // click-through: never steals input from whatever is under it
    // The window is built on whichever monitor the system picks and then moved to the region's
    // monitor, which can have another scale factor; tao answers the DPI change by resizing to
    // the system's suggested rect, which rescales the physical size. So the rect is applied
    // again after every scale or size event, deferred to the main thread (a re-apply inside the
    // event runs before tao's own resize and is undone by it). The pixel guard keeps that from
    // looping.
    let want = rect;
    let app_evt = app.clone();
    win.on_window_event(move |event| {
        if matches!(event, WindowEvent::ScaleFactorChanged { .. } | WindowEvent::Resized(_)) {
            let app2 = app_evt.clone();
            let _ = app_evt.run_on_main_thread(move || {
                if !outline_closure_is_current(gen, REC_OUTLINE_GEN.load(Ordering::SeqCst)) {
                    return;
                }
                if let Some(w) = app2.get_webview_window("rec-outline") {
                    place_rec_outline(&w, want);
                }
            });
        }
    });
    place_rec_outline(&win, want);
    crate::floating::show_without_focus(&win);
    // Showing can trigger the DPI settle too; one more deferred check covers
    // a settle that lands after the event handler above was already queued.
    let app2 = app.clone();
    let _ = app.run_on_main_thread(move || {
        if !outline_closure_is_current(gen, REC_OUTLINE_GEN.load(Ordering::SeqCst)) {
            return;
        }
        if let Some(w) = app2.get_webview_window("rec-outline") {
            place_rec_outline(&w, want);
        }
    });
}

// Put the outline window on its requested rect and confirm it stuck: if the
// window is more than a couple of pixels off afterwards (a DPI boundary crossed
// by the first move), apply the rect once more, which no longer crosses one.
#[cfg(windows)]
pub(crate) fn place_rec_outline(win: &tauri::WebviewWindow, rect: (i32, i32, u32, u32)) {
    let (x, y, w, h) = rect;
    let r = Rect { x: x as f64, y: y as f64, w: w as f64, h: h as f64 };
    for _ in 0..2 {
        let actual = match (win.outer_position(), win.outer_size()) {
            (Ok(p), Ok(s)) => Some((p.x, p.y, s.width, s.height)),
            _ => None,
        };
        if let Some(a) = actual {
            if !outline_rect_needs_reapply(a, rect) {
                return;
            }
        }
        set_bounds_phys(win, r);
    }
}

// Pure: whether a window sitting at `actual` has to be moved or resized to
// reach `want`. Anything within OUTLINE_TOLERANCE_PX on every edge counts as
// placed, so a rounding difference never starts a move/resize loop.
pub(crate) const OUTLINE_TOLERANCE_PX: i64 = 2;
pub(crate) fn outline_rect_needs_reapply(actual: (i32, i32, u32, u32), want: (i32, i32, u32, u32)) -> bool {
    let d = |a: i64, b: i64| (a - b).abs() > OUTLINE_TOLERANCE_PX;
    d(actual.0 as i64, want.0 as i64)
        || d(actual.1 as i64, want.1 as i64)
        || d(actual.2 as i64, want.2 as i64)
        || d(actual.3 as i64, want.3 as i64)
}

// Torn down (not just hidden) on stop, cancel and auto-stop: see
// stop_recording_now and cancel_recording.
#[cfg(windows)]
pub(crate) fn hide_rec_outline(app: &AppHandle) {
    REC_OUTLINE_GEN.fetch_add(1, Ordering::SeqCst);
    if let Some(w) = app.get_webview_window("rec-outline") {
        let _ = w.close();
    }
}

// Labels of the app windows a region recording hid at its start, so every way the recording ends
// shows exactly those again and a window hidden on purpose is never popped up.
pub(crate) static REC_HID_APP: Mutex<Vec<String>> = Mutex::new(Vec::new());

// A window that something else hid, closed or showed during the recording is no longer in the
// state the recording left it: the end of the recording leaves it alone.
pub(crate) fn rec_hid_forget(label: &str) {
    crate::snip::forget_hidden_label(&mut REC_HID_APP.lock().unwrap_or_else(|e| e.into_inner()), label);
}

// The app windows a region recording puts away: the ones the screenshot hide pass covers plus the
// video editor and the launcher. The camera preview, the bar and the outline stay.
pub(crate) fn rec_hides_label(label: &str) -> bool {
    crate::snip::is_snip_hidden_label(label)
        || label == crate::video_editor::VIDEO_WIN_LABEL
        || label == LAUNCHER_WIN_LABEL
}

// A window as the hide decision sees it: label, visible, minimized, outer rect in physical px.
pub(crate) type RecWinInfo = (String, bool, bool, (i32, i32, u32, u32));

// Which of the windows to hide for a recording of `region`: visible, not minimized, hidable and
// overlapping the region.
pub(crate) fn rec_windows_to_hide(
    region: (i32, i32, u32, u32),
    wins: &[RecWinInfo],
) -> Vec<String> {
    let rect = |r: (i32, i32, u32, u32)| crate::floating::Rect { x: r.0 as f64, y: r.1 as f64, w: r.2 as f64, h: r.3 as f64 };
    let region = rect(region);
    wins.iter()
        .filter(|(label, visible, minimized, r)| {
            rec_hides_label(label) && *visible && !*minimized && r.2 > 0 && r.3 > 0 && region.overlaps(&rect(*r))
        })
        .map(|(label, ..)| label.clone())
        .collect()
}

// Put the overlapping app windows away for a region recording. With screenshots of the app
// allowed they would be in the video; with the default they would still cover the region on
// screen, so what is recorded could not be seen. Returns whether anything was hidden.
pub(crate) fn hide_app_windows_for_recording(app: &AppHandle, region: (i32, i32, u32, u32)) -> bool {
    let mut wins: Vec<RecWinInfo> = Vec::new();
    for (label, win) in app.webview_windows() {
        let (Ok(pos), Ok(size)) = (win.outer_position(), win.outer_size()) else { continue };
        wins.push((
            label,
            win.is_visible().unwrap_or(false),
            win.is_minimized().unwrap_or(false),
            (pos.x, pos.y, size.width, size.height),
        ));
    }
    let hide = rec_windows_to_hide(region, &wins);
    for label in &hide {
        if let Some(win) = app.get_webview_window(label) {
            let _ = win.hide();
        }
    }
    let any = !hide.is_empty();
    crate::snip::merge_hidden_labels(&mut REC_HID_APP.lock().unwrap_or_else(|e| e.into_inner()), hide);
    any
}

// Show exactly the windows the recording hid, without taking the focus from the app being recorded.
pub(crate) fn restore_app_windows_after_recording(app: &AppHandle) {
    let hid = std::mem::take(&mut *REC_HID_APP.lock().unwrap_or_else(|e| e.into_inner()));
    for label in hid {
        if let Some(win) = app.get_webview_window(&label) {
            crate::floating::show_without_focus(&win);
        }
    }
}

#[derive(serde::Serialize)]
pub(crate) struct RecordingStatus {
    pub(crate) paused: bool,
    pub(crate) elapsed_ms: i64,
    pub(crate) bytes: u64,
    pub(crate) audio_system: bool,
    pub(crate) audio_mic: bool,
    // True once the mic capture thread hit AUDCLNT_E_DEVICE_INVALIDATED (unplugged
    // mid-recording): the recording keeps running with silence for the mic track, and the
    // control bar warns once, the first time this flips true.
    pub(crate) mic_lost: bool,
    // The same for the system (loopback) capture: no render device, or the
    // stream could not start. The track is silence; the bar says so.
    pub(crate) system_lost: bool,
    // Whether the rec bar's own mute buttons currently have each source
    // silenced. Always false for a source that was never active this session.
    pub(crate) audio_system_muted: bool,
    pub(crate) audio_mic_muted: bool,
    // Set once an unrecoverable encoder write failure happened (e.g. disk full); the feeder
    // has already stopped, so the bar's poll uses this to stop the session properly instead of
    // looking like it still records.
    pub(crate) encode_error: Option<String>,
    // False when the last rearm_hotkeys() could not claim the stop/pause combination (another
    // app holds it), so the bar can warn instead of the user believing in a binding that never
    // fires.
    pub(crate) stop_hotkey_ok: bool,
    pub(crate) pause_hotkey_ok: bool,
    // recBarSize: whether the bar shows the size right now; false below REC_BAR_SIZE_FROM_MB
    // or with the switch off.
    pub(crate) show_size: bool,
    // Seconds left at the observed average rate (bytes so far / elapsed so far, never the
    // configured bitrate; see rec_bar_size_state) before recMaxMb is reached. Some only past
    // three quarters of that ceiling; None below it and with show_size false.
    pub(crate) size_eta_secs: Option<u64>,
    // recTargetSwitch: whether the bar's target-switch button is enabled right now (a window
    // recording using the "every display" or "current display" canvas, master flag on). Whether
    // a given pick lands on the same screen can only be checked once something is picked, so
    // true does not guarantee a pick succeeds.
    pub(crate) target_switch_enabled: bool,
    // The mid-recording half of the low-disk warning (the before-start check is
    // check_recording_disk_space): Some at most once per recording, the
    // instant free space first drops below the threshold. Never causes a stop.
    pub(crate) disk_low: Option<(u64, u64)>,
}

// recBarSize's threshold logic: whether to show the size at all and, past three quarters of
// recMaxMb, an ETA to that ceiling from the recording's observed average rate. Pure and
// window-free so it has a real unit test (like estimate_export_bytes/
// recording_disk_warning). recMaxMb <= 0 disables the ETA half only; the size still shows
// past show_from_mb.
pub(crate) fn rec_bar_size_state(bytes: u64, elapsed_ms: i64, show_from_mb: f64, max_mb: f64) -> (bool, Option<u64>) {
    let mb = bytes as f64 / (1024.0 * 1024.0);
    if mb < show_from_mb {
        return (false, None);
    }
    if max_mb <= 0.0 || mb < max_mb * 0.75 {
        return (true, None);
    }
    let elapsed_secs = elapsed_ms as f64 / 1000.0;
    if elapsed_secs <= 0.0 {
        return (true, None);
    }
    let rate = bytes as f64 / elapsed_secs;
    if rate <= 0.0 {
        return (true, None);
    }
    let remaining_bytes = (max_mb * 1024.0 * 1024.0 - bytes as f64).max(0.0);
    (true, Some((remaining_bytes / rate) as u64))
}

// The file size from which the recording bar shows its size readout (MB).
pub(crate) const REC_BAR_SIZE_FROM_MB: f64 = 500.0;

// The effective recMaxMb: the stored value, else the default (a recording stops by itself at
// that size; 0 set by the user means no ceiling). The recording watch and the bar's countdown
// both read it here so they can never disagree.
pub(crate) fn rec_max_mb(store: &Store) -> f64 {
    ui_value(&store.settings, "recMaxMb")
}

// The four recording-bar settings recording_status needs, read out of an
// already-held store guard so the try_lock fallback below can share the code
// with the normal path instead of duplicating the field list.
pub(crate) fn rec_bar_settings(store: &Store) -> (bool, f64, f64, bool) {
    (
        store.settings.ui_flags.get("recBarSize") != Some(&false),
        REC_BAR_SIZE_FROM_MB,
        rec_max_mb(store),
        store.settings.ui_flags.get("recTargetSwitch") != Some(&false),
    )
}

// Read-only status for the control bar's live timer and file-size readout, polled from the
// frontend so a bar that misses a tick self-corrects on the next one. Async and never
// waiting on the store: the bar polls twice a second, and a sync command waiting on the
// store lock froze every window during a backup.
#[cfg(windows)]
#[tauri::command]
pub(crate) async fn recording_status(
    rstate: State<'_, RecordingState>,
    db: State<'_, Db>,
) -> Result<Option<RecordingStatus>, String> {
    // Read first, and never block: a backup holds the store lock across its
    // whole snapshot, and waiting for it here would freeze every window right
    // along with the poll that used to wait on it.
    let (bar_size_on, show_from_mb, max_mb, target_switch_on) = match db.try_lock() {
        Ok(g) => rec_bar_settings(&g),
        Err(std::sync::TryLockError::Poisoned(e)) => rec_bar_settings(&e.into_inner()),
        Err(std::sync::TryLockError::WouldBlock) => (true, REC_BAR_SIZE_FROM_MB, ui_default("recMaxMb"), true),
    };
    // Only plain copies leave the lock: a file stat on a stalled network folder
    // must not hold up Stop, Cancel, Pause or Resume.
    let (output_path, mut status, elapsed_ms, target_switch_on_session) = {
        let guard = rstate.0.lock().unwrap_or_else(|e| e.into_inner());
        let Some(session) = guard.as_ref() else { return Ok(None) };
        let elapsed_ms = recording::elapsed_ms(session);
        let status = RecordingStatus {
            paused: session.phase == RecPhase::Paused,
            elapsed_ms,
            bytes: 0,
            audio_system: session.audio_system,
            audio_mic: session.audio_mic,
            mic_lost: session.mic_queue.as_ref().map(|q| q.is_lost()).unwrap_or(false),
            system_lost: session.system_queue.as_ref().map(|q| q.is_lost()).unwrap_or(false),
            audio_system_muted: session.system_queue.as_ref().map(|q| q.is_muted()).unwrap_or(false),
            audio_mic_muted: session.mic_queue.as_ref().map(|q| q.is_muted()).unwrap_or(false),
            encode_error: recording::encode_error(session),
            stop_hotkey_ok: REC_STOP_HOTKEY_OK.load(std::sync::atomic::Ordering::Relaxed),
            pause_hotkey_ok: REC_PAUSE_HOTKEY_OK.load(std::sync::atomic::Ordering::Relaxed),
            show_size: false,
            size_eta_secs: None,
            target_switch_enabled: false,
            disk_low: recording::take_disk_low(session),
        };
        (session.output_path.clone(), status, elapsed_ms, recording::can_switch_target(session))
    };
    let bytes = std::fs::metadata(&output_path).map(|m| m.len()).unwrap_or(0);
    let (show_size, size_eta_secs) =
        if bar_size_on { rec_bar_size_state(bytes, elapsed_ms, show_from_mb, max_mb) } else { (false, None) };
    status.bytes = bytes;
    status.show_size = show_size;
    status.size_eta_secs = size_eta_secs;
    status.target_switch_enabled = target_switch_on && target_switch_on_session;
    Ok(Some(status))
}

#[derive(serde::Serialize)]
pub(crate) struct MicDeviceInfo {
    pub(crate) id: String,
    pub(crate) name: String,
}

// Backs the recMicDevice expert dropdown. Best-effort (see
// audio::list_mic_devices): a broken audio stack yields an empty list, and
// the frontend falls back to "system default" rather than showing an error.
#[cfg(windows)]
#[tauri::command(async)]
pub(crate) fn list_mic_devices() -> Vec<MicDeviceInfo> {
    audio::list_mic_devices().into_iter().map(|d| MicDeviceInfo { id: d.id, name: d.name }).collect()
}
