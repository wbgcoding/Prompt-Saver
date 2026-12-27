use super::*;

pub(crate) const CAPTURE_TOOLS_KEY: &str = "captureTools";
pub(crate) const CAPTURE_TOOLS_OFF: &str = "capture tools are switched off";

pub(crate) fn capture_tools_enabled(flags: &HashMap<String, bool>) -> bool {
    flags.get(CAPTURE_TOOLS_KEY) != Some(&false)
}

pub(crate) fn require_capture_tools(flags: &HashMap<String, bool>) -> Result<(), String> {
    if capture_tools_enabled(flags) {
        Ok(())
    } else {
        Err(CAPTURE_TOOLS_OFF.to_string())
    }
}

pub(crate) fn require_capture_tools_for(app: &AppHandle) -> Result<(), String> {
    require_capture_tools(&lock(&app.state::<Db>()).settings.ui_flags)
}

// Preserve the take when the controls that could finish it are being removed.
pub(crate) fn apply_capture_tools_state(app: &AppHandle) {
    let flags = lock(&app.state::<Db>()).settings.ui_flags.clone();
    #[cfg(windows)]
    keylog::flag_changed(keylog::enabled(&flags));
    if capture_tools_enabled(&flags) {
        return;
    }
    snip::close_all_snip(app);
    cancel_ocr_index_backfill();
    rec_bar::hide_rec_bar(app.clone());
    for label in [camera::CAMERA_WIN_LABEL, media_manager::MANAGER_WIN_LABEL] {
        if let Some(win) = app.get_webview_window(label) {
            let _ = win.close();
        }
    }
    // The editor can still hold unsaved changes; keep its session for when capture is enabled.
    if let Some(win) = app.get_webview_window(video_editor::VIDEO_WIN_LABEL) {
        rec_bar::rec_hid_forget(video_editor::VIDEO_WIN_LABEL);
        let _ = win.hide();
    }
    if let Some(win) = app.get_webview_window(TRAY_WIN_LABEL) {
        let _ = win.hide();
    }
    #[cfg(windows)]
    {
        let app = app.clone();
        tauri::async_runtime::spawn_blocking(move || {
            stop_until_settled(
                25,
                || stop_recording_now(&app).is_ok(),
                || (recording_active(&app), REC_STARTING.load(Ordering::SeqCst)),
                || std::thread::sleep(Duration::from_millis(200)),
            );
        });
    }
}

// Local wall-clock time as year, month, day, hour, minute, second: the one reader of the clock
// for file names.
#[cfg(windows)]
pub(crate) fn local_time_parts() -> (i32, u32, u32, u32, u32, u32) {
    use windows::Win32::System::SystemInformation::GetLocalTime;
    let st = unsafe { GetLocalTime() };
    (st.wYear as i32, st.wMonth as u32, st.wDay as u32, st.wHour as u32, st.wMinute as u32, st.wSecond as u32)
}

// Local wall-clock stamp for screenshot names: "YYYY-MM-DD_HH-MM-SS" (filename-safe).
#[cfg(windows)]
pub(crate) fn local_stamp() -> String {
    let (year, month, day, hour, min, sec) = local_time_parts();
    format!("{year:04}-{month:02}-{day:02}_{hour:02}-{min:02}-{sec:02}")
}

// Whether a window above the target can hide any of it. A cloaked one (a suspended store app, a
// window on another virtual desktop) reports itself visible but draws nothing.
pub(crate) fn can_hide(visible: bool, iconic: bool, cloaked: bool, title_len: i32) -> bool {
    visible && !iconic && !cloaked && title_len > 0
}

// App label for a window shot: drop ".exe" + any path, strip characters illegal in
// a filename, trim. Empty if nothing usable.
pub(crate) fn clean_app_name(raw: &str) -> String {
    let base = raw.rsplit(['\\', '/']).next().unwrap_or(raw);
    let stem = base.strip_suffix(".exe").or_else(|| base.strip_suffix(".EXE")).unwrap_or(base);
    stem.chars().filter(|c| !"<>:\"/\\|?*".contains(*c)).collect::<String>().trim().to_string()
}

// Removes a file written by a capture whose session was cancelled meanwhile.
pub(crate) fn discard_cancelled_file(path: &str) {
    if !path.is_empty() {
        let _ = fs::remove_file(path);
    }
}

// Encode as JPEG, copy to the clipboard, optionally archive to the folder, close the overlay
// and notify the UI. JPEG, not PNG: a full-res PNG data URL stalled the save. The
// encode/clipboard/file-write work runs in spawn_blocking, like finalize_ocr_capture.
pub(crate) async fn finalize_capture(app: &AppHandle, gen: u64, crop: image::RgbaImage, app_name: Option<String>) -> Result<(), String> {
    let (cw, ch) = crop.dimensions();
    if cw == 0 || ch == 0 {
        return Err("empty region".to_string());
    }
    if !snip_session_current(gen) {
        return Err("cancelled".to_string());
    }

    // "Screenshot" + a precise timestamp (+ the source app for a window shot): the
    // button name and the optional folder file share the same stamp.
    let stamp = local_stamp();
    let label = app_name.as_deref().map(clean_app_name).filter(|s| !s.is_empty());
    let (name, stem) = match &label {
        Some(a) => (format!("Screenshot {} {}", a, stamp), format!("Screenshot-{}-{}", a, stamp)),
        None => (format!("Screenshot {}", stamp), format!("Screenshot-{}", stamp)),
    };

    // Default: temp-only; the shot lives only as an in-app prompt (encrypted,
    // removed when the prompt is deleted). The folder copy is opt-in and honors
    // a custom screenshot directory (expert menu).
    let (save_to_folder, custom_dir, save_q, format) = app
        .try_state::<Db>()
        .map(|s| {
            let g = s.lock().unwrap_or_else(|e| e.into_inner());
            (
                g.settings.ui_flags.get("screenshotSave") == Some(&true),
                g.settings.ui_texts.get("screenshotDir").cloned().unwrap_or_default(),
                ui_value(&g.settings, "snipSaveQuality") as u8,
                g.settings.ui_texts.get("screenshotFormat").cloned().unwrap_or_else(|| "png".to_string()),
            )
        })
        .unwrap_or((false, String::new(), ui_default("snipSaveQuality") as u8, "png".to_string()));

    let stem_for_ui = stem.clone();
    let (data_url, path, clipboard_failed, save_failed) = tauri::async_runtime::spawn_blocking(move || -> Result<(String, String, bool, bool), String> {
        // The data URL feeds an <img>/canvas on the JS side (the result dialog's
        // preview, then the editor if it opens); every offered format is one a
        // browser decodes, so the same bytes also go to the folder copy.
        let data_bytes = encode_screenshot(crop.as_raw(), cw, ch, &format, save_q).ok_or("encode failed")?;
        let data_url = format!("data:{};base64,{}", screenshot_format_mime(&format), base64_encode(&data_bytes));
        // The encode can take a while: a cancel that came in meanwhile wins.
        if !snip_session_current(gen) {
            return Err("cancelled".to_string());
        }
        // A busy clipboard or an unwritable folder does not stop the capture, but the UI is told
        // so the user knows the clipboard still holds the old content or no file was written.
        let clipboard_failed = arboard::Clipboard::new()
            .and_then(|mut c| {
                c.set_image(arboard::ImageData {
                    width: cw as usize,
                    height: ch as usize,
                    bytes: crop.into_raw().into(),
                })
            })
            .is_err();
        let path = if save_to_folder {
            save_screenshot(&data_bytes, &screenshot_dir(&custom_dir), &stem, screenshot_format_ext(&format))
        } else {
            String::new()
        };
        let save_failed = save_to_folder && path.is_empty();
        Ok((data_url, path, clipboard_failed, save_failed))
    })
    .await
    .map_err(|e| e.to_string())??;
    if !snip_session_current(gen) {
        // The cancel landed after the write: the folder file is this call's own, take it back.
        discard_cancelled_file(&path);
        return Err("cancelled".to_string());
    }

    close_all_snip(app);
    reveal_main_for_result(app);
    app.state::<SnipState>()
        .0
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .clear();
    let _ = app.emit("snip-captured", SnipResult { data_url, path, name, stem: stem_for_ui, clipboard_failed, save_failed });
    Ok(())
}

// OCR settings live in the expert-menu ui_values/ui_flags. Other OCR commands get them from
// the frontend; capture_region's OCR branch has no such call site, so it reads them from the
// Db state here, as finalize_capture does for screenshotSave and screenshotDir.
// A crop whose longer side is below this is upscaled 2x before recognition; a side too short
// for the recognizer is enlarged whatever the other one measures (ocr_resize_target).
pub(crate) const OCR_UPSCALE_UNDER_PX: u32 = 300;

pub(crate) fn ocr_settings_from(app: &AppHandle) -> (bool, String) {
    app.try_state::<Db>()
        .map(|s| {
            let g = s.lock().unwrap_or_else(|e| e.into_inner());
            let join = g.settings.ui_flags.get("ocrJoinLines").copied().unwrap_or(true);
            let lang = g.settings.ui_texts.get("ocrLang").cloned().unwrap_or_else(|| "auto".to_string());
            (join, lang)
        })
        .unwrap_or((true, "auto".to_string()))
}

// The OCR counterpart to finalize_capture, used when set_snip_mode armed the session. A failed
// recognition (e.g. no language pack) happens before close_all_snip, so the overlay stays
// open and the caller's showError() can offer a retry with the freeze still in place.
pub(crate) async fn finalize_ocr_capture(app: &AppHandle, state: &State<'_, SnipState>, gen: u64, crop: image::RgbaImage) -> Result<(), String> {
    let (cw, ch) = crop.dimensions();
    if cw == 0 || ch == 0 {
        return Err("empty region".to_string());
    }
    if !snip_session_current(gen) {
        return Err("cancelled".to_string());
    }
    let (join, lang) = ocr_settings_from(app);
    #[cfg(windows)]
    {
        let result = tauri::async_runtime::spawn_blocking(move || ocr::recognize_crop(crop, OCR_UPSCALE_UNDER_PX, join, &lang, true))
            .await
            .map_err(|e| e.to_string())??;
        if !snip_session_current(gen) {
            return Err("cancelled".to_string());
        }
        close_all_snip(app);
        reveal_main_for_result(app);
        state.0.lock().unwrap_or_else(|e| e.into_inner()).clear();
        let _ = app.emit("ocr-captured", result);
        Ok(())
    }
}

// Crop an image at a physical-pixel rect (clamped to its bounds).
pub(crate) fn crop_rgba(img: &image::RgbaImage, x: i32, y: i32, width: u32, height: u32) -> Option<image::RgbaImage> {
    let (iw, ih) = img.dimensions();
    // Both edges are clamped on their own: a rect that starts left of or above the
    // image loses that part, it does not reach further right or down instead.
    let x0 = (x as i64).max(0);
    let y0 = (y as i64).max(0);
    let x1 = (x as i64 + width as i64).min(iw as i64);
    let y1 = (y as i64 + height as i64).min(ih as i64);
    if x1 <= x0 || y1 <= y0 {
        return None;
    }
    Some(image::imageops::crop_imm(img, x0 as u32, y0 as u32, (x1 - x0) as u32, (y1 - y0) as u32).to_image())
}

// Crop the frozen monitor capture at a physical-pixel rect.
pub(crate) fn crop_frozen(
    state: &State<SnipState>,
    index: usize,
    x: i32,
    y: i32,
    width: u32,
    height: u32,
) -> Option<image::RgbaImage> {
    let guard = state.0.lock().unwrap_or_else(|e| e.into_inner());
    crop_rgba(&guard.get(index)?.image, x, y, width, height)
}

// Min/max luminance over a 4×4 sample grid (used by the capture quality checks).
pub(crate) fn luma_range(img: &image::RgbaImage) -> Option<(i32, i32)> {
    let (w, h) = img.dimensions();
    if w == 0 || h == 0 {
        return None;
    }
    let (mut min_l, mut max_l) = (255i32, 0i32);
    for gy in 0..4u32 {
        for gx in 0..4u32 {
            let px = (gx * (w - 1) / 3).min(w - 1);
            let py = (gy * (h - 1) / 3).min(h - 1);
            let p = img.get_pixel(px, py);
            let l = (p[0] as i32 + p[1] as i32 + p[2] as i32) / 3;
            min_l = min_l.min(l);
            max_l = max_l.max(l);
        }
    }
    Some((min_l, max_l))
}

// True when a direct PrintWindow capture looks blocked: near black OR perfectly
// uniform. Used only to decide whether to fall back to the frozen screen, where a
// uniform-but-valid window still ends up captured.
pub(crate) fn capture_looks_bad(img: &image::RgbaImage) -> bool {
    match luma_range(img) {
        Some((min_l, max_l)) => max_l < 12 || max_l - min_l < 4,
        None => true,
    }
}

// True when the FINAL crop is unusable: empty or pure black. Protected windows
// (Task Manager, secured dialogs) that even the frozen screen could not capture
// end up black; such a defective image must never be saved (we error instead).
pub(crate) fn capture_is_blank(img: &image::RgbaImage) -> bool {
    match luma_range(img) {
        Some((_, max_l)) => max_l < 12,
        None => true,
    }
}

// Crop the frozen capture (physical pixels) and finalize: as a saved screenshot,
// or run it through OCR instead when the mode was armed via set_snip_mode.
// One parameter per capture option the snip toolbar can set at once.
#[allow(clippy::too_many_arguments)]
#[tauri::command]
pub(crate) async fn capture_region(
    app: AppHandle,
    state: State<'_, SnipState>,
    snip_mode: State<'_, SnipModeState>,
    index: usize,
    x: i32,
    y: i32,
    width: u32,
    height: u32,
) -> Result<(), String> {
    crate::require_capture_tools_for(&app)?;
    let gen = SNIP_GEN.load(Ordering::SeqCst);
    let crop = crop_frozen(&state, index, x, y, width, height).ok_or("empty region")?;
    let ocr_armed = *snip_mode.0.lock().unwrap_or_else(|e| e.into_inner()) == SnipMode::Ocr;
    if ocr_armed {
        return finalize_ocr_capture(&app, &state, gen, crop).await;
    }
    finalize_capture(&app, gen, crop, None).await
}

// Top-level windows stacked ABOVE the target that overlap its rect (global
// physical px), topmost first. These are what hide the target on the frozen
// desktop; the capture workaround minimizes them. Windows without a caption
// (overlays, shell surfaces, our own title-less snip overlay) are skipped.
#[cfg(windows)]
pub(crate) fn occluders_above(id: u32, tx: i32, ty: i32, tw: i32, th: i32) -> Vec<isize> {
    #[repr(C)]
    struct RectW { left: i32, top: i32, right: i32, bottom: i32 }
    #[link(name = "user32")]
    extern "system" {
        fn GetTopWindow(hwnd: isize) -> isize;
        fn GetWindow(hwnd: isize, cmd: u32) -> isize;
        fn IsWindowVisible(hwnd: isize) -> i32;
        fn IsIconic(hwnd: isize) -> i32;
        fn GetWindowRect(hwnd: isize, r: *mut RectW) -> i32;
        fn GetWindowTextLengthW(hwnd: isize) -> i32;
    }
    const GW_HWNDNEXT: u32 = 2;
    let (tl, tt, tr, tb) = (tx, ty, tx + tw, ty + th);
    let mut out = Vec::new();
    let mut found = false;
    unsafe {
        let mut h = GetTopWindow(0);
        // GW_HWNDNEXT is unreliable while windows are reordered; a cycle must not spin forever.
        for _ in 0..4096 {
            if h == 0 {
                break;
            }
            if h as u32 == id {
                found = true;
                break; // everything after the target sits behind it
            }
            let cloaked = crate::win_windows::is_cloaked(h);
            if can_hide(IsWindowVisible(h) != 0, IsIconic(h) != 0, cloaked, GetWindowTextLengthW(h)) {
                let mut r = RectW { left: 0, top: 0, right: 0, bottom: 0 };
                if GetWindowRect(h, &mut r) != 0
                    && r.left < tr && r.right > tl && r.top < tb && r.bottom > tt
                {
                    out.push(h);
                }
            }
            h = GetWindow(h, GW_HWNDNEXT);
        }
    }
    // Target's z-position unknown (cloaked/child): don't minimize blindly.
    if !found { out.clear(); }
    out
}

// A window's placement as GetWindowPlacement reports it.
#[cfg(windows)]
#[repr(C)]
#[derive(Clone, Copy, Default)]
pub(crate) struct WindowPlacementRaw {
    length: u32,
    flags: u32,
    show_cmd: u32,
    min_x: i32,
    min_y: i32,
    max_x: i32,
    max_y: i32,
    left: i32,
    top: i32,
    right: i32,
    bottom: i32,
}

#[cfg(windows)]
pub(crate) fn window_placement(hwnd: isize) -> Option<WindowPlacementRaw> {
    #[link(name = "user32")]
    extern "system" {
        fn GetWindowPlacement(hwnd: isize, wp: *mut WindowPlacementRaw) -> i32;
    }
    let mut wp = WindowPlacementRaw { length: std::mem::size_of::<WindowPlacementRaw>() as u32, ..Default::default() };
    (unsafe { GetWindowPlacement(hwnd, &mut wp) } != 0).then_some(wp)
}

// How to bring a window back that was minimized out of `saved_show_cmd`: a maximized one goes
// back to maximized (SW_SHOWMAXIMIZED), everything else is shown without taking focus.
pub(crate) fn restore_show_cmd(saved_show_cmd: u32) -> u32 {
    const SW_SHOWMAXIMIZED: u32 = 3;
    const SW_SHOWNOACTIVATE: u32 = 4;
    if saved_show_cmd == SW_SHOWMAXIMIZED { SW_SHOWMAXIMIZED } else { SW_SHOWNOACTIVATE }
}

// Puts a window back as it was before it was minimized for a capture. Plain ShowWindow would
// restore a formerly maximized window to its normal rect and change the user's layout.
#[cfg(windows)]
pub(crate) fn restore_window_placement(hwnd: isize, saved: Option<WindowPlacementRaw>) {
    #[link(name = "user32")]
    extern "system" {
        fn SetWindowPlacement(hwnd: isize, wp: *const WindowPlacementRaw) -> i32;
    }
    if let Some(mut wp) = saved {
        wp.show_cmd = restore_show_cmd(wp.show_cmd);
        if unsafe { SetWindowPlacement(hwnd, &wp) } != 0 {
            return;
        }
    }
    show_window(hwnd, 4);
}

#[cfg(windows)]
pub(crate) fn show_window(hwnd: isize, cmd: i32) {
    #[link(name = "user32")]
    extern "system" {
        fn ShowWindow(hwnd: isize, cmd: i32) -> i32;
    }
    unsafe { ShowWindow(hwnd, cmd); }
}

// True when the window belongs to a higher-integrity / elevated process (e.g. Task Manager).
// PrintWindow can return a misleading part-black image for such windows instead of failing, so
// they are captured via the frozen desktop / minimize workaround, which works regardless of
// elevation. Heuristic: a medium-integrity caller cannot open an elevated process for
// PROCESS_QUERY_INFORMATION (access denied).
#[cfg(windows)]
pub(crate) fn window_is_protected(id: u32) -> bool {
    #[link(name = "user32")]
    extern "system" {
        fn GetWindowThreadProcessId(hwnd: isize, pid: *mut u32) -> u32;
    }
    #[link(name = "kernel32")]
    extern "system" {
        fn OpenProcess(access: u32, inherit: i32, pid: u32) -> isize;
        fn CloseHandle(h: isize) -> i32;
    }
    const PROCESS_QUERY_INFORMATION: u32 = 0x0400;
    unsafe {
        let mut pid = 0u32;
        GetWindowThreadProcessId(id as isize, &mut pid);
        if pid == 0 {
            return false;
        }
        let h = OpenProcess(PROCESS_QUERY_INFORMATION, 0, pid);
        if h == 0 {
            true
        } else {
            CloseHandle(h);
            false
        }
    }
}

// Capture the chosen window. PrintWindow first: it grabs the window's own content without
// anything stacked on top. Protected/elevated windows block it. If nothing covers the
// target, crop the frozen desktop (taken with our windows hidden; a GDI grab includes even
// elevated windows). If other windows cover it, the freeze has them baked in, so hide our
// overlay, minimize the covering windows, grab the cleared area live, then restore them.
#[tauri::command]
pub(crate) async fn capture_window(
    app: AppHandle,
    state: State<'_, SnipState>,
    snip_mode: State<'_, SnipModeState>,
    id: u32,
) -> Result<(), String> {
    crate::require_capture_tools_for(&app)?;
    // Each of this function's four capture paths must branch on the armed OCR mode (set_snip_mode)
    // before calling finalize_capture, or clicking a window in OCR mode would produce a normal
    // screenshot instead of running OCR.
    let gen = SNIP_GEN.load(Ordering::SeqCst);
    let ocr_armed = *snip_mode.0.lock().unwrap_or_else(|e| e.into_inner()) == SnipMode::Ocr;
    let protected = {
        #[cfg(windows)]
        {
            window_is_protected(id)
        }
    };
    // 1. Direct PrintWindow: best for normal windows (own content, no overlays).
    // Skipped for elevated windows: PrintWindow is unreliable there and can pass
    // the quality check with a wrong image, so route them to the robust paths.
    // One enumeration serves the app name, the direct grab and the rect (each window listing opens
    // every top-level window's process), off the async worker.
    let probe = tauri::async_runtime::spawn_blocking(move || probe_window(id, !protected))
        .await
        .map_err(|e| e.to_string())?;
    // Source app name for the button label (best-effort; empty for unknown windows).
    let app_name = probe.app_name;
    let direct = probe.direct;
    if let Some(im) = direct {
        return if ocr_armed { finalize_ocr_capture(&app, &state, gen, im).await } else { finalize_capture(&app, gen, im, app_name.clone()).await };
    }

    // Target's global physical rect + frozen-image origin. The visible frame, the same rect the
    // overlay highlighted, so a window that falls back to a crop comes out with its title bar.
    let (wx, wy, ww, wh) = match probe.rect {
        Some(r) => r,
        None => return Err("blocked".to_string()),
    };
    // The session holds one stitched capture of the whole virtual desktop (index 0) and its origin.
    let mon_idx = 0;
    let origin = state.0.lock().unwrap_or_else(|e| e.into_inner()).first().map(|c| (c.x, c.y));

    #[cfg(windows)]
    {
        let occ = occluders_above(id, wx, wy, ww, wh);

        // 2. Unobstructed: the frozen desktop already shows the target cleanly.
        if occ.is_empty() {
            if let Some((ox, oy)) = origin {
                if let Some(mut im) = crop_frozen(&state, mon_idx, wx - ox, wy - oy, ww as u32, wh as u32) {
                    if !capture_is_blank(&im) {
                        round_window_corners(&mut im, id);
                        return if ocr_armed { finalize_ocr_capture(&app, &state, gen, im).await } else { finalize_capture(&app, gen, im, app_name.clone()).await };
                    }
                }
            }
        }

        // 3. Workaround: minimize the covering windows, grab the cleared area live.
        const SW_SHOWMINNOACTIVE: i32 = 7;
        if !snip_session_current(gen) {
            return Err("cancelled".to_string());
        }
        set_snip_overlay_hidden(&app, true);
        let saved: Vec<Option<WindowPlacementRaw>> = occ.iter().map(|&o| window_placement(o)).collect();
        for &o in &occ {
            show_window(o, SW_SHOWMINNOACTIVE);
        }
        // Let the minimize animation finish (so the area is truly clear) and the
        // desktop recompose before grabbing.
        tokio::time::sleep(std::time::Duration::from_millis(if occ.is_empty() { 40 } else { 280 })).await;
        let grab = capture_screen_rect(wx, wy, ww, wh);
        for (&o, p) in occ.iter().zip(saved).rev() {
            restore_window_placement(o, p);
        }
        match grab {
            Some(mut im) if !capture_is_blank(&im) => {
                round_window_corners(&mut im, id);
                let res = if ocr_armed { finalize_ocr_capture(&app, &state, gen, im).await } else { finalize_capture(&app, gen, im, app_name.clone()).await };
                // The overlay was hidden for the grab; a failed OCR or save reports its
                // error inside that overlay, so it has to come back with the error.
                // A cancelled session must not get its overlay back (a new one may own it now).
                show_overlay_again_on_error(res, || {
                    if snip_session_current(gen) {
                        set_snip_overlay_hidden(&app, false);
                    }
                })
            }
            _ => {
                if snip_session_current(gen) {
                    set_snip_overlay_hidden(&app, false);
                }
                Err("blocked".to_string())
            }
        }
    }
}

// Makes the rounded corners of a window cut from the screen transparent, like the direct
// grab does: the desktop behind a corner is not part of the window. The colour stays under
// the transparency, so a JPEG or BMP keeps what was captured there.
#[cfg(windows)]
fn round_window_corners(im: &mut image::RgbaImage, id: u32) {
    crate::win_windows::clear_corner_alpha(im, crate::win_windows::capture_corner_radius(id), [true; 4]);
}

// What capture_window needs to know about the clicked window, read from a single listing.
pub(crate) struct WindowProbe {
    pub(crate) app_name: Option<String>,
    pub(crate) direct: Option<image::RgbaImage>,
    pub(crate) rect: Option<(i32, i32, i32, i32)>,
}

// Finds the window once and takes the app name, the visible-frame rect and (when `try_direct`)
// its own PrintWindow image from that one match. A window that closed in between is simply
// absent from all three, never half-present.
pub(crate) fn probe_window(id: u32, try_direct: bool) -> WindowProbe {
    #[cfg(windows)]
    {
        use crate::win_windows;
        let Some(w) = win_windows::list_windows().into_iter().find(|w| w.id == id) else {
            return WindowProbe { app_name: None, direct: None, rect: None };
        };
        let direct = if try_direct { win_windows::capture_window(id).filter(|im| !capture_looks_bad(im)) } else { None };
        let rect = snip_window_rect(window_frame_rect(id), w.client);
        WindowProbe { app_name: Some(win_windows::app_name(id).unwrap_or_default()), direct, rect: Some(rect) }
    }
}

// Passes `res` through, calling `show` first when it is an error.
pub(crate) fn show_overlay_again_on_error<T>(res: Result<T, String>, show: impl FnOnce()) -> Result<T, String> {
    if res.is_err() {
        show();
    }
    res
}
