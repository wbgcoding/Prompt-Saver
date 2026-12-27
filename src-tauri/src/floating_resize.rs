use super::*;

/// Records one pill's size factor and drops its hand-dragged box (a size button always wins over
// one). None, with nothing stored, when no prompt has this id; else whether the prompt is a picture.
pub(crate) fn store_float_scale(store: &mut Store, id: &str, scale: f64) -> Option<bool> {
    let is_img = store.prompts.iter().find(|p| p.id == id).map(is_image_prompt)?;
    store.settings.float_scale.insert(id.to_string(), scale);
    store.settings.float_size.remove(id);
    Some(is_img)
}

// Size factor of one pill; persists the choice. resize=false leaves the
// window alone (the menu flow sizes it itself, avoiding a visible jump).
#[tauri::command]
pub(crate) async fn set_float_scale(
    app: AppHandle,
    state: State<'_, Db>,
    id: String,
    scale: f64,
    resize: Option<bool>,
) -> Result<(), String> {
    let scale = if scale.is_finite() { scale.clamp(FLOAT_SCALE_MIN, FLOAT_SCALE_MAX) } else { 1.0 };
    let is_img = {
        let mut store = lock(&state);
        // A stale id (the prompt was deleted meanwhile) must not leave an orphan entry behind.
        let Some(is_img) = store_float_scale(&mut store, &id, scale) else {
            return Ok(());
        };
        save_settings(&app, &store.settings);
        is_img
    };
    if resize.unwrap_or(true) {
        if let Some(win) = app.get_webview_window(&flabel(&id)) {
            let (w, h) = pill_dims(is_img, scale);
            let _ = win.set_size(tauri::LogicalSize::new(w, h));
        }
    }
    Ok(())
}

// Persist the per-prompt video player state (volume, mute, loop).
// Async: can fire while scrubbing; keep the settings write off the UI thread.
#[tauri::command]
pub(crate) async fn set_video_prefs(app: AppHandle, state: State<'_, Db>, id: String, volume: u32, muted: bool, looped: bool) -> Result<(), String> {
    let mut store = lock(&state);
    // A stale id (the prompt was deleted meanwhile) must not leave an orphan entry behind.
    if !store.prompts.iter().any(|p| p.id == id) {
        return Ok(());
    }
    store
        .settings
        .video_prefs
        .insert(id, VideoPrefs { volume: volume.min(100), muted, looped });
    save_settings(&app, &store.settings);
    Ok(())
}

// Text pills grow with their label: the frontend measures the text and requests
// the matching window box (width and height, kept pill-shaped so it never rounds
// into a circle).
#[tauri::command]
pub(crate) async fn resize_float_pill(
    app: AppHandle,
    state: State<'_, Db>,
    id: String,
    width: f64,
    height: f64,
) -> Result<(), String> {
    let (scale, free) = {
        let store = lock(&state);
        (float_scale_of(&store.settings, &id), float_size_of(&store.settings, &id).is_some())
    };
    if let Some(win) = app.get_webview_window(&flabel(&id)) {
        // A hand-dragged box may be smaller than a scaled pill ever is.
        let (min_w, min_h) = if free { (FLOAT_MIN_W, FLOAT_MIN_H) } else { (80.0, 40.0) };
        let w = if width.is_finite() { width.clamp(min_w, FLOAT_MAX_SIDE) } else { FLOAT_W * scale };
        let h = if height.is_finite() { height.clamp(min_h, FLOAT_MAX_SIDE) } else { FLOAT_H * scale };
        let _ = win.set_size(tauri::LogicalSize::new(w, h));
    }
    Ok(())
}

// Grow the pill window while its context menu is open; shrink back on close.
// Media pills: the window matches the media's aspect ratio (no invisible
// click area beyond the visible video/image).
#[tauri::command]
pub(crate) async fn resize_float_media(
    app: AppHandle,
    state: State<'_, Db>,
    id: String,
    width: f64,
    height: f64,
) -> Result<(), String> {
    let free = float_size_of(&lock(&state).settings, &id).is_some();
    if let Some(win) = app.get_webview_window(&flabel(&id)) {
        if width.is_finite() && height.is_finite() {
            let min_h = float_min_height(free);
            let w = width.clamp(FLOAT_MIN_W, FLOAT_MAX_SIDE);
            let h = height.clamp(min_h, FLOAT_MAX_SIDE);
            let _ = win.set_size(tauri::LogicalSize::new(w, h));
        }
    }
    Ok(())
}

// Move AND resize a floating window in ONE OS call so the resize stays smooth.
// Tauri's separate set_position + set_size leave a one-frame intermediate state
// (new position, old size) that flickers the edges while dragging a grip.
#[cfg(windows)]
pub(crate) fn set_window_pos_phys(win: &tauri::WebviewWindow, x: i32, y: i32, w: i32, h: i32) -> bool {
    #[link(name = "user32")]
    extern "system" {
        fn SetWindowPos(hwnd: isize, after: isize, x: i32, y: i32, cx: i32, cy: i32, flags: u32) -> i32;
    }
    const SWP_NOZORDER: u32 = 0x0004;
    const SWP_NOACTIVATE: u32 = 0x0010;
    let hwnd = match win.hwnd() {
        Ok(h) => h.0 as isize,
        Err(_) => return false,
    };
    unsafe { SetWindowPos(hwnd, 0, x, y, w, h, SWP_NOZORDER | SWP_NOACTIVATE) != 0 }
}

#[cfg(windows)]
pub(crate) fn set_float_bounds_native(win: &tauri::WebviewWindow, x: f64, y: f64, w: f64, h: f64) -> bool {
    let s = win.scale_factor().unwrap_or(1.0);
    set_window_pos_phys(
        win,
        (x * s).round() as i32,
        (y * s).round() as i32,
        (w * s).round() as i32,
        (h * s).round() as i32,
    )
}

// The least height a floating window may be given: a pill with a hand-dragged size can be as low
// as FLOAT_MIN_H, an automatically sized one never goes under 48.
pub(crate) fn float_min_height(free_size: bool) -> f64 {
    if free_size { FLOAT_MIN_H } else { 48.0 }
}

// Set a floating window's position AND size together (logical px). Used by the
// edge/corner resize so the grabbed edge tracks the cursor 1:1.
#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub(crate) async fn set_float_bounds(
    app: AppHandle,
    state: State<'_, Db>,
    id: String,
    x: f64,
    y: f64,
    width: f64,
    height: f64,
    clamp: Option<bool>,
    app_move: Option<bool>,
    nudge: Option<bool>,
) -> Result<Option<(f64, f64)>, String> {
    if [x, y, width, height].iter().all(|v| v.is_finite()) {
        if let Some(win) = app.get_webview_window(&flabel(&id)) {
            // Never waits for the store: the menu and the arrow-key nudge call this on every
            // step, and a backup holding the store must not freeze the pill. A busy store
            // allows the smaller free-size minimum for this one call.
            let free = crate::try_lock_ignoring_poison(&state).is_none_or(|s| float_size_of(&s.settings, &id).is_some());
            let w = width.clamp(FLOAT_MIN_W, FLOAT_MAX_SIDE);
            let h = height.clamp(float_min_height(free), FLOAT_MAX_SIDE);
            // Both are OPT-IN. `nudge` is the arrow-key move, which may cross to the next monitor.
            // `clamp` is the pill menu's placement: it picks a side that fits and falls back to
            // "below" when none does. Every other caller has already worked out its exact box (a live
            // edge-resize computes the origin from the size it is about to set), and clamping would
            // move the window out from under the cursor near a screen edge.
            let (x, y) = if nudge.unwrap_or(false) {
                let dpi = win.scale_factor().unwrap_or(1.0);
                let to = (x * dpi, y * dpi);
                let cur = window_rect(&win);
                let (cx, cy) = cur.map_or(to, |cur| nudge_spot(&work_rects(&app), cur, to));
                announce_nudge(&flabel(&id), cur, (cx, cy));
                (cx / dpi, cy / dpi)
            } else if clamp.unwrap_or(false) {
                let dpi = win.scale_factor().unwrap_or(1.0);
                let asked = (x * dpi, y * dpi);
                // The screen the pill is on, not the one under the asked corner: a menu wider than
                // the pill asks for a corner past the edge, on the neighbour or on no screen.
                let (cx, cy) = window_rect(&win).map_or(asked, |cur| {
                    let (mx, my) = cur.center();
                    let work = home_work(&work_rects(&app), cur).unwrap_or_else(|| work_rect_at(&app, mx, my));
                    clamp_to_work(work, w * dpi, h * dpi, asked.0, asked.1)
                });
                // Whole pixels: the caller gets back the corner the window really takes.
                (cx.round() / dpi, cy.round() / dpi)
            } else {
                (x, y)
            };
            // The pill menu moves the window origin itself: for a parked pill that is not a drag.
            if app_move.unwrap_or(false) {
                let s = win.scale_factor().unwrap_or(1.0);
                note_app_placement(&flabel(&id), app_move_spot(float_parked(&app, &id), x * s, y * s));
            }
            #[cfg(windows)]
            if set_float_bounds_native(&win, x, y, w, h) {
                return Ok(Some((x, y)));
            }
            let _ = win.set_position(tauri::LogicalPosition::new(x, y));
            let _ = win.set_size(tauri::LogicalSize::new(w, h));
            return Ok(Some((x, y)));
        }
    }
    Ok(None)
}

// ---- Free edge/corner resize ----
// The whole drag runs in physical desktop pixels, the one space every monitor shares: the
// start reads the cursor and the pill's box from Windows, every move reads the cursor again
// and sets the box in ONE call. Nothing depends on the page's screen coordinates, which are
// not one consistent space across monitors with different scaling.

// Where the grabbed edges end up. `dir` is -1 (left/top edge moves), 0 (that axis stays) or
// 1 (right/bottom edge moves); the opposite edges never move. A moving edge follows the cursor
// delta exactly and is only held back by the minimum box and the monitor's work area (an edge
// that already lies outside it is never pulled back, it just cannot grow further).
pub(crate) fn resize_rect(
    start: Rect,
    from: (f64, f64),
    now: (f64, f64),
    dir: (i32, i32),
    min: (f64, f64),
    work: Rect,
) -> Rect {
    let (l, r) = resize_axis(start.x, start.right(), now.0 - from.0, dir.0, min.0, work.x, work.right());
    let (t, b) = resize_axis(start.y, start.bottom(), now.1 - from.1, dir.1, min.1, work.y, work.bottom());
    Rect { x: l, y: t, w: r - l, h: b - t }
}

pub(super) fn resize_axis(lo: f64, hi: f64, delta: f64, dir: i32, min: f64, work_lo: f64, work_hi: f64) -> (f64, f64) {
    if dir > 0 {
        let top = work_hi.max(hi).max(lo + min);
        (lo, (hi + delta).clamp(lo + min, top))
    } else if dir < 0 {
        let bottom = work_lo.min(lo).min(hi - min);
        ((lo + delta).clamp(bottom, hi - min), hi)
    } else {
        (lo, hi)
    }
}

#[derive(Clone, Copy)]
pub(super) struct ResizeSession {
    start: Rect,
    cursor: (f64, f64),
    dir: (i32, i32),
    min: (f64, f64),
    work: Rect,
}

pub(super) static FLOAT_RESIZES: Mutex<Vec<(String, ResizeSession)>> = Mutex::new(Vec::new());

pub(super) fn resize_sessions() -> std::sync::MutexGuard<'static, Vec<(String, ResizeSession)>> {
    FLOAT_RESIZES.lock().unwrap_or_else(|e| e.into_inner())
}

// The cursor in physical desktop pixels.
#[cfg(windows)]
pub(crate) fn cursor_phys() -> Option<(f64, f64)> {
    #[repr(C)]
    struct PointW { x: i32, y: i32 }
    #[link(name = "user32")]
    extern "system" {
        fn GetCursorPos(p: *mut PointW) -> i32;
    }
    let mut p = PointW { x: 0, y: 0 };
    if unsafe { GetCursorPos(&mut p) } == 0 {
        return None;
    }
    Some((p.x as f64, p.y as f64))
}

#[cfg(not(windows))]
pub(crate) fn cursor_phys() -> Option<(f64, f64)> {
    None
}

// A logical box from a physical one.
pub(super) fn logical_size(r: Rect, scale: f64) -> [f64; 2] {
    let s = if scale.is_finite() && scale > 0.0 { scale } else { 1.0 };
    [r.w / s, r.h / s]
}

// Begin a drag on one pill; false = nothing to drag (no window, no cursor). `pill` = the
// pill's box inside the window (x, y, w, h in logical px) when the window is larger than the
// pill (context menu open); None = the window is the pill.
#[tauri::command]
pub(crate) async fn float_resize_start(
    app: AppHandle,
    id: String,
    dir_x: i32,
    dir_y: i32,
    pill: Option<[f64; 4]>,
) -> Result<bool, String> {
    let Some(win) = app.get_webview_window(&flabel(&id)) else { return Ok(false) };
    let scale = win.scale_factor().unwrap_or(1.0);
    let Some(rect) = window_rect(&win) else { return Ok(false) };
    let start = match pill {
        Some([x, y, w, h]) if [x, y, w, h].iter().all(|v| v.is_finite()) && w > 0.0 && h > 0.0 => Rect {
            x: rect.x + (x * scale).round(),
            y: rect.y + (y * scale).round(),
            w: (w * scale).round(),
            h: (h * scale).round(),
        },
        _ => rect,
    };
    let Some(cursor) = cursor_phys() else { return Ok(false) };
    let (cx, cy) = start.center();
    let session = ResizeSession {
        start,
        cursor,
        dir: (dir_x.signum(), dir_y.signum()),
        min: ((FLOAT_MIN_W * scale).round(), (FLOAT_MIN_H * scale).round()),
        work: work_rect_at(&app, cx, cy),
    };
    let mut sessions = resize_sessions();
    sessions.retain(|(k, _)| k != &id);
    sessions.push((id, session));
    Ok(true)
}

// One step: the window takes the box the cursor asks for. Returns the new logical size so
// the page can fit its content without waiting for the window's resize event; None when no
// drag is running.
#[tauri::command]
pub(crate) async fn float_resize_move(app: AppHandle, id: String) -> Result<Option<[f64; 2]>, String> {
    let session = resize_sessions().iter().find(|(k, _)| k == &id).map(|(_, s)| *s);
    let (Some(session), Some(win), Some(now)) = (session, app.get_webview_window(&flabel(&id)), cursor_phys()) else {
        return Ok(None);
    };
    let r = resize_rect(session.start, session.cursor, now, session.dir, session.min, session.work);
    set_bounds_phys(&win, r);
    Ok(Some(logical_size(r, win.scale_factor().unwrap_or(1.0))))
}

// Finish the drag: the window's final box (logical px) is stored, so the pill opens at it
// next time. Returns it; None when no drag was running.
#[tauri::command]
pub(crate) async fn float_resize_end(
    app: AppHandle,
    state: State<'_, Db>,
    id: String,
) -> Result<Option<[f64; 2]>, String> {
    let had = {
        let mut sessions = resize_sessions();
        let before = sessions.len();
        sessions.retain(|(k, _)| k != &id);
        sessions.len() != before
    };
    if !had {
        return Ok(None);
    }
    let Some(win) = app.get_webview_window(&flabel(&id)) else { return Ok(None) };
    let Some(rect) = window_rect(&win) else { return Ok(None) };
    let [w, h] = logical_size(rect, win.scale_factor().unwrap_or(1.0));
    let size = [w.clamp(FLOAT_MIN_W, FLOAT_MAX_SIDE), h.clamp(FLOAT_MIN_H, FLOAT_MAX_SIDE)];
    {
        let mut store = lock(&state);
        // Entries of pills that are gone (deleted, unpinned elsewhere) go with this save.
        let pinned: Vec<String> = store.settings.floating.keys().cloned().collect();
        store.settings.float_size.retain(|k, _| pinned.contains(k));
        if store.settings.floating.contains_key(&id) {
            store.settings.float_size.insert(id, size);
        }
        save_settings(&app, &store.settings);
    }
    Ok(Some(size))
}
