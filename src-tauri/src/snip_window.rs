use super::*;

// The overlay window: its resting spec, opening a session, the capture flow and the editor close handshake.

// Where the idle, hidden snip overlay sits: a few pixels far outside every monitor with
// an opaque dark backdrop, so if anything shows it outside a snip it is an invisible speck,
// not a default 800x600 white window.
pub(crate) struct SnipPrewarmSpec {
    pub(crate) width: u32,
    pub(crate) height: u32,
    pub(crate) x: i32,
    pub(crate) y: i32,
    pub(crate) color: (u8, u8, u8, u8),
}

pub(crate) fn snip_prewarm_spec() -> SnipPrewarmSpec {
    SnipPrewarmSpec { width: 2, height: 2, x: -32000, y: -32000, color: (0, 0, 0, 255) }
}

// Pure: an overlay that is on screen while no snip session owns it has to go away.
pub(crate) fn snip_idle_needs_parking(session_active: bool, visible: bool) -> bool {
    visible && !session_active
}

// Put the overlay away again when something showed it outside a session: tiny,
// off-screen and hidden, so the next snip still finds its warm webview.
pub(crate) fn park_idle_snip_overlay(app: &AppHandle) {
    let Some(win) = app.get_webview_window("snip-0") else { return };
    if !snip_idle_needs_parking(SNIP_ACTIVE.load(Ordering::SeqCst), win.is_visible().unwrap_or(false)) {
        return;
    }
    park_snip_window(&win);
}

// Hidden, tiny and far off-screen: the overlay's resting place between snips. A session
// ends with this too, so a hidden overlay never keeps the last snip's desktop size; the
// next snip sets its bounds before revealing.
pub(crate) fn park_snip_window(win: &tauri::WebviewWindow) {
    let spec = snip_prewarm_spec();
    let _ = win.hide();
    let _ = win.set_size(PhysicalSize::new(spec.width, spec.height));
    let _ = win.set_position(PhysicalPosition::new(spec.x, spec.y));
}

// Build the hidden snip overlay: borderless WS_POPUP, no shadow, always-on-top, born tiny
// and off-screen (snip_prewarm_spec). Created once and reused so the WebView2 cold start
// is paid once. A Destroyed handler clears the session and restores the app's windows if
// the overlay is ever torn down.
pub(crate) fn build_snip_window(app: &AppHandle) -> Result<tauri::WebviewWindow, String> {
    let spec = snip_prewarm_spec();
    let win = crate::webview_profile::main_profile(WebviewWindowBuilder::new(app, "snip-0", WebviewUrl::App("snip.html".into())))
        .title("")
        .inner_size(f64::from(spec.width), f64::from(spec.height))
        .position(f64::from(spec.x), f64::from(spec.y))
        .decorations(false)
        .shadow(false)
        .always_on_top(true)
        .skip_taskbar(true)
        .resizable(false)
        .maximizable(false)
        .minimizable(false)
        .visible(false)
        .build()
        .map_err(|e| e.to_string())?;
    // Native backdrop dark instead of the default white, and the exact physical
    // geometry regardless of DPI scaling (the builder values are logical).
    let _ = win.set_background_color(Some(tauri::webview::Color(spec.color.0, spec.color.1, spec.color.2, spec.color.3)));
    let _ = win.set_size(PhysicalSize::new(spec.width, spec.height));
    let _ = win.set_position(PhysicalPosition::new(spec.x, spec.y));
    let excluded = app
        .try_state::<Db>()
        .map(|s| capture_excluded(&s.lock().unwrap_or_else(|e| e.into_inner()).settings))
        .unwrap_or(true);
    set_capture_exclusion(&win, excluded);
    let app_evt = app.clone();
    win.on_window_event(move |event| {
        if matches!(event, WindowEvent::Destroyed) && SNIP_ACTIVE.load(Ordering::SeqCst) {
            restore_app_windows_after_snip(&app_evt);
            reset_snip_session_state(&app_evt);
        }
    });
    Ok(win)
}

// Freeze the desktop and open one overlay spanning all screens. The frontend maps the
// cursor by ratio against the displayed frozen image, so selection is pixel-exact on any
// DPI mix and can cross monitors. The preview JPEG is encoded on a background thread right
// after the freeze, concurrently with WebView creation, and the overlay is revealed only
// once its image has decoded (snip_present), so it never flashes blank.
#[tauri::command]
pub(crate) async fn open_snip(
    app: AppHandle,
    state: State<'_, SnipState>,
    preview: State<'_, SnipPreview>,
) -> Result<(), String> {
    begin_capture(app, state, preview, false, false, false).await
}

// The same freeze and overlay in colour-pick mode. The frozen frame is taken before the
// overlay shows, so the overlay is never in its own capture.
#[tauri::command]
pub(crate) async fn open_picker(
    app: AppHandle,
    state: State<'_, SnipState>,
    preview: State<'_, SnipPreview>,
) -> Result<(), String> {
    crate::require_capture_tools_for(&app)?;
    let on = app
        .try_state::<Db>()
        .map(|s| s.lock().unwrap_or_else(|e| e.into_inner()).settings.ui_flags.get("colorPicker") != Some(&false))
        .unwrap_or(true); // on by default: only an explicit false switches it off
    if !on {
        return Err("color picker is off".to_string());
    }
    begin_capture(app, state, preview, true, false, false).await
}

// The same overlay as a recording-target picker: a click on a window or a dragged region
// resolves the recording target. No on/off check: the screenRecord feature toggle already
// gates the button that calls this.
#[tauri::command]
pub(crate) async fn open_recorder(
    app: AppHandle,
    state: State<'_, SnipState>,
    preview: State<'_, SnipPreview>,
) -> Result<(), String> {
    crate::require_capture_tools_for(&app)?;
    if recording_active(&app) {
        return Err("recording-busy".to_string());
    }
    begin_capture(app, state, preview, false, true, false).await
}

// The same picker opened from the running recording's control bar to swap its source.
// Differs from open_recorder only in the flag recorder_target_picked reads to mark its
// result as a switch.
#[tauri::command]
pub(crate) async fn open_recorder_switch(
    app: AppHandle,
    state: State<'_, SnipState>,
    preview: State<'_, SnipPreview>,
) -> Result<(), String> {
    crate::require_capture_tools_for(&app)?;
    begin_capture(app, state, preview, false, true, true).await
}

// The event that tells the main window a desktop grab is under way (true) or done (false), and the
// pause that lets it repaint before the grab starts.
const CAPTURE_GRAB_EVENT: &str = "capture-grab";
const CAPTURE_GRAB_SETTLE_MS: u64 = 80;

// What a second capture request does to a claimed session.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum SecondSnip {
    Ignore,
    Show,
    Reclaim,
}

// A session still being set up has nothing to show and must not be replaced: a second build of the
// same overlay would fail and take both down. A claim without overlay and builder is stale.
pub(crate) fn second_snip(overlay: bool, presented: bool, building: bool) -> SecondSnip {
    match (overlay, presented) {
        (true, true) => SecondSnip::Show,
        (true, false) => SecondSnip::Ignore,
        (false, _) if building => SecondSnip::Ignore,
        (false, _) => SecondSnip::Reclaim,
    }
}

// Sessions still on their way to an overlay; counted down on every exit of begin_capture.
static SNIP_BUILDING: AtomicUsize = AtomicUsize::new(0);

struct Building;

impl Building {
    fn new() -> Self {
        SNIP_BUILDING.fetch_add(1, Ordering::SeqCst);
        Building
    }
}

impl Drop for Building {
    fn drop(&mut self) {
        SNIP_BUILDING.fetch_sub(1, Ordering::SeqCst);
    }
}

pub(crate) async fn begin_capture(
    app: AppHandle,
    state: State<'_, SnipState>,
    preview: State<'_, SnipPreview>,
    pick: bool,
    record: bool,
    switch_pick: bool,
) -> Result<(), String> {
    crate::require_capture_tools_for(&app)?;
    // Atomically claim the session. If one is already active and its overlay still
    // exists, surface that instead of starting a second. (Stale flag with no
    // window (e.g. the overlay was destroyed) falls through: reclaim and start.)
    if SNIP_ACTIVE
        .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
        .is_err()
    {
        let overlay = app.get_webview_window("snip-0").is_some();
        match second_snip(overlay, SNIP_PRESENTED.load(Ordering::SeqCst), SNIP_BUILDING.load(Ordering::SeqCst) > 0) {
            // A session that is still preparing has nothing on screen to bring
            // forward: revealing now would show the previous session's frozen
            // image and geometry over the desktop.
            SecondSnip::Ignore => return Ok(()),
            SecondSnip::Show => {
                // Same bounds assert as the normal reveal; a bare show() would leave a
                // parked overlay at its parking spot.
                if !reveal_snip(&app).await {
                    if let Some(win) = app.get_webview_window("snip-0") {
                        let _ = win.show();
                        let _ = win.set_focus();
                    }
                }
                return Ok(());
            }
            SecondSnip::Reclaim => {}
        }
        SNIP_ACTIVE.store(true, Ordering::SeqCst);
    }
    let _building = Building::new();
    SNIP_PRESENTED.store(false, Ordering::SeqCst);
    PICK_ACTIVE.store(pick, Ordering::SeqCst);
    // Only a claimed session writes it: a second request returns above and leaves the running
    // overlay's flag alone.
    REC_SWITCH_PICK.store(switch_pick, Ordering::SeqCst);
    let gen = SNIP_GEN.fetch_add(1, Ordering::SeqCst) + 1;
    // Loupe/quality/delay settings are read once here, in both capture modes,
    // while nothing else holds the store.
    let (cfg, hist_max, snip_delay, hide_app) = app
        .try_state::<Db>()
        .map(|s| {
            let guard = s.lock().unwrap_or_else(|e| e.into_inner());
            let settings = &guard.settings;
            let snip_delay = ui_value(settings, "snipDelayMs") as u64;
            let cfg = if pick { pick_cfg(settings) } else { PickCfg { zoom: 8, format: "hex".to_string(), cells: PICK_LOUPE_CELLS } };
            let hist_max = if pick { pick_history_max(settings) } else { PICK_HISTORY_DEFAULT };
            (cfg, hist_max, snip_delay, capture_hides_app_windows(capture_excluded(settings)))
        })
        .unwrap_or((PickCfg { zoom: 8, format: "hex".to_string(), cells: PICK_LOUPE_CELLS }, PICK_HISTORY_DEFAULT, 0, true));
    // Wake the overlay's WebView2 (off-screen) so a long-idle, background-throttled webview
    // un-throttles during the freeze and encode below. The reuse path re-parks it full
    // off-screen, then emits.
    if let Some(win) = app.get_webview_window("snip-0") {
        let _ = win.set_size(PhysicalSize::new(2, 2));
        let _ = win.set_position(PhysicalPosition::new(-32000, -32000));
        let _ = win.show();
    }
    // Hide our own windows BEFORE freezing so they're never in the capture and
    // the target underneath (e.g. Task Manager behind the main window) is
    // revealed. A short settle lets the hide reach the screen first.
    // With screenshots of the app allowed, nothing is hidden at all.
    let hid = if hide_app { hide_app_windows(&app) } else { Vec::new() };
    let had_visible = !hid.is_empty();
    // Merged, never replaced: a second session that starts before the first one's overlay
    // exists finds the first one's windows already hidden and would record an empty set.
    merge_hidden_labels(&mut SNIP_HID_APP.lock().unwrap_or_else(|e| e.into_inner()), hid);
    // Nothing was on screen to hide, so there is nothing the freeze could catch
    // mid-hide either: the settle delay only matters when we just hid something.
    if had_visible {
        tokio::time::sleep(std::time::Duration::from_millis(30)).await;
    }
    // An optional extra delay before the freeze, so an opened menu can be
    // captured too. Screenshot path only: the colour picker needs the frozen
    // desktop as fast as possible.
    if !pick && snip_delay > 0 {
        tokio::time::sleep(std::time::Duration::from_millis(snip_delay)).await;
    }
    // The session may have been cancelled (and a newer one started) during the
    // waits above: then it is not ours any more and nothing below may run.
    if !snip_session_current(gen) {
        return Ok(());
    }
    // The dictation dots are drawn inside the main window. When screenshots of the app are
    // allowed the window stays on screen, so the dots step aside for the grab and come back after.
    let dots_aside = !hide_app && crate::voice_session_running(&app);
    if dots_aside {
        let _ = app.emit(CAPTURE_GRAB_EVENT, true);
        tokio::time::sleep(std::time::Duration::from_millis(CAPTURE_GRAB_SETTLE_MS)).await;
    }
    // The grab is a full virtual-desktop copy (tens of MB): it runs on a blocking worker so it
    // cannot stall the async runtime.
    let frozen = tauri::async_runtime::spawn_blocking(freeze_desktop).await.map_err(|e| e.to_string()).and_then(|r| r);
    if dots_aside {
        let _ = app.emit(CAPTURE_GRAB_EVENT, false);
    }
    let (canvas, min_x, min_y) = match frozen {
        Ok(v) => v,
        Err(e) => {
            // The session never got going: hide the parked overlay, clear the
            // flags and bring back whatever was hidden for it.
            if snip_session_current(gen) {
                close_all_snip(&app);
            }
            return Err(e);
        }
    };
    if !snip_session_current(gen) {
        return Ok(());
    }
    let (total_w, total_h) = canvas.dimensions();
    // Arc so the preview encode (worker thread) and the stored capture share one buffer.
    let canvas = Arc::new(canvas);
    let enc_img = canvas.clone();
    *state.0.lock().unwrap_or_else(|e| e.into_inner()) = vec![MonitorCap {
        image: canvas,
        x: min_x,
        y: min_y,
        width: total_w,
        height: total_h,
    }];
    let slot = preview.0.clone();
    *slot.lock().unwrap_or_else(|e| e.into_inner()) = None;
    let scope_app = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        // A newer session already owns the slot (and the preview file): nothing to do.
        if SNIP_GEN.load(Ordering::SeqCst) != gen {
            return;
        }
        // Encode the capture at NATIVE resolution: pixel-sharp overlay, no downscale.
        let bg = encode_snip_jpeg(enc_img.as_raw(), total_w, total_h, if pick { PICK_Q } else { SNIP_PREVIEW_Q }).map(|j| {
            let (src, is_file) = match write_snip_preview(&j, gen) {
                Some(path) => {
                    // The overlay shows it through an asset URL.
                    crate::asset_scope::allow_file(&scope_app, &path);
                    (path, true)
                }
                None => (format!("data:image/jpeg;base64,{}", base64_encode(&j)), false),
            };
            SnipBg {
                src,
                is_file,
                width: total_w,
                height: total_h,
                pick,
                pick_zoom: cfg.zoom,
                pick_format: cfg.format,
                pick_cells: cfg.cells,
                pick_history: if pick {
                    let mut h = pick_history_hex();
                    h.truncate(hist_max);
                    h
                } else {
                    Vec::new()
                },
                record,
                origin_x: min_x,
                origin_y: min_y,
            }
        });
        let gen_now = SNIP_GEN.load(Ordering::SeqCst);
        preview_slot_store(&mut slot.lock().unwrap_or_else(|e| e.into_inner()), gen_now, gen, bg);
    });

    // Reuse the overlay if it exists. A long-idle hidden WebView2 is heavily
    // background-throttled (clamped timers, paused rAF/IPC), which is why the first snip lagged
    // behind a retry. Wake it without a flash: show it 2x2 off-screen, which resumes its JS at
    // full speed; snip_present then sizes and moves it on-screen.
    if let Some(win) = app.get_webview_window("snip-0") {
        // Park it at full size just off-screen, shown so the webview un-throttles and paints.
        // snip_present then only moves it on-screen, with no resize or DPI re-assert, so the reveal
        // cannot flicker.
        let _ = win.set_size(PhysicalSize::new(total_w, total_h));
        let _ = win.set_position(PhysicalPosition::new(min_x, min_y + total_h as i32 + 100));
        let _ = win.show();
        let _ = app.emit_to("snip-0", "snip-begin", ());
        spawn_reveal_watchdog(app.clone(), gen);
        return Ok(());
    }

    // The first capture of this run: build the overlay now, paying the WebView2 cold start once. SNIP_ACTIVE is already set, so the page's load-time snip_should_begin
    // check drives this session.
    let win = match build_snip_window(&app) {
        Ok(w) => w,
        Err(e) => {
            // Build failed: end the session the way every other path does, so the preview
            // encode, the frozen desktop, the pick flag and an armed OCR mode go with it.
            if snip_session_current(gen) {
                close_all_snip(&app);
            }
            return Err(e);
        }
    };
    // Size/position the still-hidden window to cover the virtual desktop exactly
    // (size first, then position, so the final op is the position a resize could
    // otherwise nudge). snip_present re-asserts after the DPI settle, then shows.
    let _ = win.set_size(PhysicalSize::new(total_w, total_h));
    let _ = win.set_position(PhysicalPosition::new(min_x, min_y));
    spawn_reveal_watchdog(app.clone(), gen);
    Ok(())
}

// Show the overlay (idempotent): place it to the frozen-desktop geometry, reveal,
// and re-assert after the per-monitor DPI settle the show can trigger. Used by the
// page (snip_present, fast path after the frozen image decodes) and by a backend
// watchdog that force-reveals if the page somehow never asks.
pub(crate) async fn reveal_snip(app: &AppHandle) -> bool {
    let geom = {
        let state: State<SnipState> = app.state();
        let guard = state.0.lock().unwrap_or_else(|e| e.into_inner());
        guard.first().map(|c| (c.x, c.y, c.width, c.height))
    };
    let (min_x, min_y, total_w, total_h) = match geom {
        Some(g) => g,
        None => return false,
    };
    SNIP_PRESENTED.store(true, Ordering::SeqCst);
    if let Some(win) = app.get_webview_window("snip-0") {
        // Already full size (parked off-screen on reuse), so this moves it on-screen in one shot
        // with no resize or re-assert. set_size covers the cold path.
        let _ = win.set_size(PhysicalSize::new(total_w, total_h));
        let _ = win.set_position(PhysicalPosition::new(min_x, min_y));
        let _ = win.show();
        let _ = win.set_focus();
    }
    true
}

// Reveal the prepared overlay once its frozen image has decoded in the page, so
// the screenshot view appears already-painted instead of flashing blank first.
#[tauri::command]
pub(crate) async fn snip_present(app: AppHandle) -> Result<(), String> {
    reveal_snip(&app).await;
    Ok(())
}

// Belt-and-suspenders: if the page hasn't revealed the overlay shortly after a
// snip starts (e.g. a hidden WebView2 ever suspended its JS), force it visible so
// the screenshot view can never get stuck hidden. No-op once already shown.
pub(crate) fn spawn_reveal_watchdog(app: AppHandle, gen: u64) {
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(std::time::Duration::from_millis(300)).await;
        if snip_session_current(gen) && watchdog_should_reveal(true, SNIP_PRESENTED.load(Ordering::SeqCst)) {
            reveal_snip(&app).await;
        }
    });
}

// The overlay page asks this on load: begin a session immediately only if one is
// already active (the cold-build path), otherwise stay idle: this is what lets the
// window be built hidden without auto-triggering a bogus snip. Reused
// windows are driven per-snip by the "snip-begin" event instead.
#[tauri::command]
pub(crate) fn snip_should_begin() -> bool {
    SNIP_ACTIVE.load(Ordering::SeqCst)
}

// Rect (x, y, width, height) the overlay hit-tests and highlights for a window:
// its visible frame when known, else the client rect.
pub(crate) fn snip_window_rect(frame: Option<(i32, i32, i32, i32)>, client: (i32, i32, i32, i32)) -> (i32, i32, i32, i32) {
    frame.unwrap_or(client)
}

// The window's visible frame in global physical pixels (DWM extended frame
// bounds: no invisible resize border, title bar included) without the outline the
// system draws around it: the rect a window screenshot covers and the overlay highlights.
#[cfg(windows)]
pub(crate) fn window_frame_rect(id: u32) -> Option<(i32, i32, i32, i32)> {
    crate::win_windows::visible_rect(id)
}


// Visible top-level windows overlapping the virtual desktop, topmost first, in
// stitched-image physical pixels: for hover highlight + single-window capture.
#[tauri::command]
pub(crate) fn snip_windows(state: State<SnipState>, index: usize) -> Vec<SnipWindow> {
    // Read the stitched origin/bounds, then drop the lock before the OS-wide
    // window enumeration so the snip state isn't held during the slow Win32 calls.
    let (ox, oy, ow, oh) = {
        let guard = state.0.lock().unwrap_or_else(|e| e.into_inner());
        match guard.get(index) {
            Some(c) => (c.x, c.y, c.width as i32, c.height as i32),
            None => return Vec::new(),
        }
    };
    let mut out = Vec::new();
    #[cfg(windows)]
    for w in crate::win_windows::list_windows() {
        if !crate::win_windows::offered_to_overlay(&w) {
            continue;
        }
        // The hit-test rect is the window's visible frame (title bar and borders
        // included); the listed rect is only the client area.
        let (gx, gy, ww, wh) = snip_window_rect(window_frame_rect(w.id), w.client);
        if ww <= 0 || wh <= 0 {
            continue;
        }
        // Keep only windows overlapping the virtual desktop.
        if gx >= ox + ow || gy >= oy + oh || gx + ww <= ox || gy + wh <= oy {
            continue;
        }
        // Local to the stitched image.
        out.push(SnipWindow {
            id: w.id,
            x: gx - ox,
            y: gy - oy,
            width: ww as u32,
            height: wh as u32,
        });
    }
    out
}

// Hand the overlay its frozen-desktop preview. The encode started in begin_capture right after
// the freeze, so the slot is usually already filled.
#[tauri::command]
pub(crate) async fn snip_background(preview: State<'_, SnipPreview>) -> Result<Option<SnipBg>, String> {
    for _ in 0..2000 {
        let ready = preview.0.lock().unwrap_or_else(|e| e.into_inner()).clone();
        // An entry of an older session counts as "still encoding".
        if let Some((g, bg)) = ready {
            if g == SNIP_GEN.load(Ordering::SeqCst) {
                return Ok(bg);
            }
        }
        tokio::time::sleep(std::time::Duration::from_millis(5)).await;
    }
    Ok(None)
}

#[tauri::command]
pub(crate) fn snip_cancel(app: AppHandle) {
    close_all_snip(&app);
}

// The recording overlay's window click or region drag resolved to a target: close the
// overlay (same cleanup as a screenshot) and hand the target to the main window, which runs
// the countdown and opens the control bar. x/y/width/height are stitched-canvas-relative
// for "window" (unused) and absolute virtual-desktop physical pixels for "region" (the
// caller adds SnipBg's origin).
#[allow(clippy::too_many_arguments)]
#[tauri::command]
pub(crate) fn recorder_target_picked(
    app: AppHandle,
    kind: String,
    id: u32,
    x: i32,
    y: i32,
    width: u32,
    height: u32,
) -> Result<(), String> {
    crate::require_capture_tools_for(&app)?;
    let mut payload = match kind.as_str() {
        "window" => serde_json::json!({ "kind": "window", "id": id }),
        "monitor" => {
            let (monitor, ..) = resolve_region_monitor(x, y, 1, 1)?;
            serde_json::json!({ "kind": "monitor", "monitor": monitor })
        }
        "region" => {
            if width == 0 || height == 0 {
                return Err("region has no size".to_string());
            }
            let (monitor, rx, ry) = resolve_region_monitor(x, y, width, height)?;
            serde_json::json!({ "kind": "region", "monitor": monitor, "x": rx, "y": ry, "width": width, "height": height })
        }
        _ => return Err("invalid recording target".to_string()),
    };
    // A pick opened from the running recording's bar (open_recorder_switch) swaps that
    // recording's source instead of starting a second one (see REC_SWITCH_PICK).
    if REC_SWITCH_PICK.swap(false, Ordering::SeqCst) {
        payload["forSwitch"] = serde_json::json!(true);
    }
    close_all_snip(&app);
    let _ = app.emit("recorder-target-picked", payload);
    Ok(())
}

// Which monitor a region belongs to (its HMONITOR) and the region's origin relative to that
// monitor's top-left, which RecTarget::Region needs since WGC captures a whole monitor and
// the crop happens in software. Raw extern calls like set_capture_exclusion and
// window_is_protected, instead of more windows crate features for two calls.
#[cfg(windows)]
pub(crate) fn resolve_region_monitor(x: i32, y: i32, w: u32, h: u32) -> Result<(i64, i32, i32), String> {
    #[repr(C)]
    struct RectI { left: i32, top: i32, right: i32, bottom: i32 }
    #[link(name = "user32")]
    extern "system" {
        fn MonitorFromRect(rect: *const RectI, flags: u32) -> isize;
    }
    const MONITOR_DEFAULTTONEAREST: u32 = 2;

    let rect = RectI { left: x, top: y, right: x.saturating_add(i32::try_from(w).unwrap_or(i32::MAX)), bottom: y.saturating_add(i32::try_from(h).unwrap_or(i32::MAX)) };
    let hmon = unsafe { MonitorFromRect(&rect, MONITOR_DEFAULTTONEAREST) };
    if hmon == 0 {
        return Err("could not resolve a monitor for this region".to_string());
    }
    let (left, top, ..) = monitor_bounds(hmon).ok_or_else(|| "could not read monitor bounds".to_string())?;
    Ok((hmon as i64, x - left, y - top))
}

// Screenshot editor close handshake, same shape as the video editor's: the page reports whether
// it holds edits that are not in a file ("dirty" / "clean"); a quit then asks the page first and
// the page answers "allow" (closed, the quit goes on) or "cancel" (kept open).
static SNIP_EDIT_DIRTY: AtomicBool = AtomicBool::new(false);
static SNIP_QUIT_AFTER_CLOSE: AtomicBool = AtomicBool::new(false);

// Pure step of the handshake: (dirty, quit_pending) in, the new pair and whether the pending quit
// resumes out.
pub(crate) fn snip_close_ack_step(state: &str, dirty: bool, quit_pending: bool) -> (bool, bool, bool) {
    match state {
        "dirty" => (true, quit_pending, false),
        "clean" => (false, quit_pending, false),
        "allow" => (false, false, quit_pending),
        "cancel" => (dirty, false, false),
        _ => (dirty, quit_pending, false),
    }
}

#[tauri::command]
pub(crate) fn snip_edit_close_ack(app: AppHandle, state: String) {
    let dirty = SNIP_EDIT_DIRTY.load(Ordering::SeqCst);
    let pending = SNIP_QUIT_AFTER_CLOSE.load(Ordering::SeqCst);
    let (dirty, pending, resume_quit) = snip_close_ack_step(&state, dirty, pending);
    SNIP_EDIT_DIRTY.store(dirty, Ordering::SeqCst);
    SNIP_QUIT_AFTER_CLOSE.store(pending, Ordering::SeqCst);
    if resume_quit {
        // The quit goes on from a plain thread, never from inside a window event.
        std::thread::spawn(move || crate::bg_ops::request_app_quit(&app));
    }
}

pub(crate) fn snip_editor_has_edits() -> bool {
    SNIP_EDIT_DIRTY.load(Ordering::SeqCst)
}

// Asks the open screenshot editor before the app quits. True means the quit waits for the
// editor's answer; false means no edits stand in the way.
pub(crate) fn ask_snip_editor_before_quit(app: &AppHandle) -> bool {
    if !SNIP_EDIT_DIRTY.load(Ordering::SeqCst) {
        return false;
    }
    SNIP_QUIT_AFTER_CLOSE.store(true, Ordering::SeqCst);
    crate::main_window::show_main(app);
    let _ = app.emit_to("main", "snip-edit-close-requested", true);
    true
}
