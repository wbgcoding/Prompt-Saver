use super::*;

// Where the icon sits inside an EXPANDED folder window (offset + size, physical px).
// No entry = collapsed, i.e. the window IS the icon. In memory only: an open folder
// never survives a restart.
pub(crate) struct FolderExpand(pub(crate) Mutex<HashMap<String, Rect>>);

// Pill/folder windows dismissed "for now" (their own context menu, not the
// permanent Remove/Dissolve). In memory only, like FolderExpand above: cleared
// on restart, never written to settings.
pub(crate) struct HiddenFloats(pub(crate) Mutex<std::collections::HashSet<String>>);

// Where a window was last placed by the app itself, per label. The window's own Moved event
// fires for that placement too, and it must not count as the user dragging the pill: that
// would overwrite the stored home of a parked pill with its park spot.
pub(super) static PLACED_BY_APP: Mutex<Vec<(String, (i32, i32))>> = Mutex::new(Vec::new());

// Remembers (or, with None, forgets) the spot the app just moved a window to.
pub(crate) fn note_app_placement(label: &str, spot: Option<(i32, i32)>) {
    let mut v = PLACED_BY_APP.lock().unwrap_or_else(|e| e.into_inner());
    v.retain(|(l, _)| l != label);
    if let Some(s) = spot {
        v.push((label.to_string(), s));
    }
}

// Whether a Moved event is the user dragging. An event that lands on the spot the app set
// is not; the first event anywhere else is, and it drops the remembered spot.
pub(crate) fn moved_is_user_drag(placed: &mut Vec<(String, (i32, i32))>, label: &str, at: (i32, i32)) -> bool {
    match placed.iter().position(|(l, _)| l == label) {
        Some(i) if placed[i].1 == at => false,
        Some(i) => {
            placed.remove(i);
            true
        }
        None => true,
    }
}

pub(super) fn move_is_user_drag(label: &str, at: (i32, i32)) -> bool {
    moved_is_user_drag(&mut PLACED_BY_APP.lock().unwrap_or_else(|e| e.into_inner()), label, at)
}

// A pill/folder currently parked (its saved screen is not among today's monitors) and when
// this run first noticed. In memory only: the marker resets on restart, while the position
// and screen id in Settings are never touched. floating.js/folder.js ask for presence to
// show the marker.
pub(crate) struct ParkedFloats(pub(crate) Mutex<HashMap<String, std::time::Instant>>);

// Records or clears one id's parked state, true when that changed something. An already-parked
// id keeps its first-seen instant, so re-syncing (any settings change) never resets it.
pub(crate) fn set_parked(map: &mut HashMap<String, std::time::Instant>, id: &str, parked: bool) -> bool {
    if !parked {
        return map.remove(id).is_some();
    }
    let is_new = !map.contains_key(id);
    map.entry(id.to_string()).or_insert_with(std::time::Instant::now);
    is_new
}

pub(crate) fn mark_parked(app: &AppHandle, id: &str, parked: bool) {
    let Some(state) = app.try_state::<ParkedFloats>() else { return };
    let changed = set_parked(&mut state.0.lock().unwrap_or_else(|e| e.into_inner()), id, parked);
    // A new parking is asked for when its page boots; an ended one has to be told.
    if changed && !parked {
        let _ = app.emit_to(flabel(id).as_str(), "parked-changed", ());
        let _ = app.emit_to(folder_label(id).as_str(), "parked-changed", ());
    }
}

// Arrow-key moves waiting for their Moved event, per label. No mouse button is down for them, so
// without the note a move off a screen that is gone would be taken for Windows moving the window.
pub(super) static NUDGED: Mutex<Vec<(String, std::time::Instant)>> = Mutex::new(Vec::new());

// A step against a screen edge brings no Moved event, and its note must not pass a later move off
// as made by hand.
const NUDGE_NOTE: std::time::Duration = std::time::Duration::from_secs(1);

pub(crate) fn note_nudge(notes: &mut Vec<(String, std::time::Instant)>, label: &str, now: std::time::Instant) {
    notes.retain(|(l, _)| l != label);
    notes.push((label.to_string(), now));
}

// Whether the label's Moved event is an announced arrow-key move; the note is used up.
pub(crate) fn take_nudge(notes: &mut Vec<(String, std::time::Instant)>, label: &str, now: std::time::Instant) -> bool {
    let Some(i) = notes.iter().position(|(l, _)| l == label) else { return false };
    let (_, noted) = notes.remove(i);
    now.saturating_duration_since(noted) <= NUDGE_NOTE
}

// Announces an arrow-key move, unless the window already sits at the target.
pub(crate) fn announce_nudge(label: &str, cur: Option<Rect>, to: (f64, f64)) {
    if cur.is_some_and(|c| (c.x.round(), c.y.round()) == (to.0.round(), to.1.round())) {
        return;
    }
    note_nudge(&mut NUDGED.lock().unwrap_or_else(|e| e.into_inner()), label, std::time::Instant::now());
}

pub(crate) fn nudged_by_hand(label: &str) -> bool {
    take_nudge(&mut NUDGED.lock().unwrap_or_else(|e| e.into_inner()), label, std::time::Instant::now())
}

// Whether a pill/folder is parked right now: floating.js/folder.js ask this
// once on boot to decide whether to show the marker.
#[tauri::command]
pub(crate) fn is_float_parked(app: AppHandle, id: String) -> bool {
    float_parked(&app, &id)
}

pub(crate) fn float_parked(app: &AppHandle, id: &str) -> bool {
    app.try_state::<ParkedFloats>()
        .map(|s| s.0.lock().unwrap_or_else(|e| e.into_inner()).contains_key(id))
        .unwrap_or(false)
}

// The spot to remember before the app moves a window itself: only a parked one needs it, so
// the Moved event of that move is not taken for a drag that would end the parking.
pub(crate) fn app_move_spot(parked: bool, x: f64, y: f64) -> Option<(i32, i32)> {
    parked.then(|| (x.round() as i32, y.round() as i32))
}

pub(crate) fn folder_expansion(app: &AppHandle, id: &str) -> Option<Rect> {
    let state = app.try_state::<FolderExpand>()?;
    let map = state.0.lock().unwrap_or_else(|e| e.into_inner());
    map.get(id).copied()
}

pub(crate) fn set_folder_expansion(app: &AppHandle, id: &str, icon: Option<Rect>) {
    if let Some(state) = app.try_state::<FolderExpand>() {
        let mut map = state.0.lock().unwrap_or_else(|e| e.into_inner());
        match icon {
            Some(r) => {
                map.insert(id.to_string(), r);
            }
            None => {
                map.remove(id);
            }
        }
    }
}

// The folder icon's box on screen, whether the window is collapsed (window = icon) or
// expanded (icon sits at a stored offset inside the grown window).
pub(crate) fn folder_icon_rect(app: &AppHandle, id: &str, window: Rect) -> Rect {
    match folder_expansion(app, id) {
        Some(off) => Rect {
            x: window.x + off.x,
            y: window.y + off.y,
            w: off.w,
            h: off.h,
        },
        None => window,
    }
}

// A window's box in physical pixels. On Windows this reads the HWND directly: the live
// merge hint polls it while the OS move loop owns the pointer, and a plain Win32 read
// needs nothing from the stalled event loop.
#[cfg(windows)]
pub(crate) fn window_rect_native(win: &tauri::WebviewWindow) -> Option<Rect> {
    #[repr(C)]
    struct RectW { left: i32, top: i32, right: i32, bottom: i32 }
    #[link(name = "user32")]
    extern "system" {
        fn GetWindowRect(hwnd: isize, r: *mut RectW) -> i32;
    }
    let hwnd = win.hwnd().ok()?.0 as isize;
    let mut r = RectW { left: 0, top: 0, right: 0, bottom: 0 };
    if unsafe { GetWindowRect(hwnd, &mut r) } == 0 {
        return None;
    }
    Some(Rect {
        x: r.left as f64,
        y: r.top as f64,
        w: (r.right - r.left) as f64,
        h: (r.bottom - r.top) as f64,
    })
}

pub(crate) fn window_rect(win: &tauri::WebviewWindow) -> Option<Rect> {
    #[cfg(windows)]
    if let Some(r) = window_rect_native(win) {
        return Some(r);
    }
    let p = win.outer_position().ok()?;
    let s = win.outer_size().ok()?;
    Some(Rect {
        x: p.x as f64,
        y: p.y as f64,
        w: s.width as f64,
        h: s.height as f64,
    })
}

// Work area (screen minus taskbar) of the monitor under a physical point. Falls back
// to the primary monitor when the point lies in dead space between screens.
pub(crate) fn work_rect_at(app: &AppHandle, x: f64, y: f64) -> Rect {
    let win = app
        .get_webview_window("main")
        .or_else(|| app.webview_windows().into_values().next());
    let monitor = win.as_ref().and_then(|w| {
        w.monitor_from_point(x, y)
            .ok()
            .flatten()
            .or_else(|| w.primary_monitor().ok().flatten())
    });
    monitor.map_or(Rect { x: 0.0, y: 0.0, w: 1920.0, h: 1080.0 }, |m| work_rect_of(&m))
}

fn work_rect_of(m: &tauri::Monitor) -> Rect {
    let area = m.work_area();
    Rect {
        x: area.position.x as f64,
        y: area.position.y as f64,
        w: area.size.width as f64,
        h: area.size.height as f64,
    }
}

// The scale factor of the monitor under a physical point.
pub(crate) fn scale_at(app: &AppHandle, x: f64, y: f64) -> Option<f64> {
    let win = app
        .get_webview_window("main")
        .or_else(|| app.webview_windows().into_values().next())?;
    win.monitor_from_point(x, y).ok().flatten().map(|m| m.scale_factor())
}

// The work area of every monitor, in physical pixels.
pub(crate) fn work_rects(app: &AppHandle) -> Vec<Rect> {
    let win = app
        .get_webview_window("main")
        .or_else(|| app.webview_windows().into_values().next());
    win.and_then(|w| w.available_monitors().ok())
        .unwrap_or_default()
        .iter()
        .map(work_rect_of)
        .collect()
}

// The work area of the first (main) screen of a snapshot, where parked and recalled boxes are
// placed so none lands under the task bar. None when the snapshot is empty.
pub(super) fn park_work_rect(app: &AppHandle, screens: &[ScreenRect]) -> Option<Rect> {
    screens.first().map(|(_, x, y, ..)| work_rect_at(app, *x as f64 + 1.0, *y as f64 + 1.0))
}

// Move and resize in one OS call, in physical pixels (two calls leave a visibly wrong
// intermediate frame).
pub(crate) fn set_bounds_phys(win: &tauri::WebviewWindow, r: Rect) {
    let (x, y) = (r.x.round() as i32, r.y.round() as i32);
    let (w, h) = (r.w.round().max(1.0) as i32, r.h.round().max(1.0) as i32);
    #[cfg(windows)]
    if set_window_pos_phys(win, x, y, w, h) {
        return;
    }
    let _ = win.set_position(PhysicalPosition::new(x, y));
    let _ = win.set_size(PhysicalSize::new(w.max(1) as u32, h.max(1) as u32));
}
