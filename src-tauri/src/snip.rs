use super::*;

#[path = "snip_picker.rs"]
pub(crate) mod picker;
pub(crate) use picker::*;

#[path = "snip_temp.rs"]
mod temp;
pub(crate) use temp::*;

#[path = "snip_capture.rs"]
mod capture;
pub(crate) use capture::*;

#[path = "snip_window.rs"]
mod window;
pub(crate) use window::*;

#[path = "snip_save.rs"]
mod save;
pub(crate) use save::*;

#[path = "snip_grants.rs"]
mod grants;
pub(crate) use grants::*;

#[path = "snip_data_move.rs"]
mod data_move;
pub(crate) use data_move::*;

// Each command and its generated macros are re-exported by name: a glob cannot carry them,
// and the handler list in lib.rs names commands as `snip::<command>`.
pub(crate) use data_move::{
    set_data_dir, __cmd__set_data_dir, __tauri_command_name_set_data_dir,
    delete_data_dir, __cmd__delete_data_dir, __tauri_command_name_delete_data_dir,
    old_data_deletable, __cmd__old_data_deletable, __tauri_command_name_old_data_deletable,
};
pub(crate) use grants::{
    pick_folder, __cmd__pick_folder, __tauri_command_name_pick_folder,
    current_data_dir, __cmd__current_data_dir, __tauri_command_name_current_data_dir,
};
pub(crate) use save::{
    save_screenshot_now, __cmd__save_screenshot_now, __tauri_command_name_save_screenshot_now,
    save_screenshot_as, __cmd__save_screenshot_as, __tauri_command_name_save_screenshot_as,
    delete_screenshot_file, __cmd__delete_screenshot_file, __tauri_command_name_delete_screenshot_file,
    copy_image_data, __cmd__copy_image_data, __tauri_command_name_copy_image_data,
    default_screenshot_dir, __cmd__default_screenshot_dir, __tauri_command_name_default_screenshot_dir,
    default_sync_dir, __cmd__default_sync_dir, __tauri_command_name_default_sync_dir,
};
pub(crate) use temp::{
    sweep_clip_export_temp_now, __cmd__sweep_clip_export_temp_now, __tauri_command_name_sweep_clip_export_temp_now,
};
pub(crate) use window::{
    open_snip, __cmd__open_snip, __tauri_command_name_open_snip,
    open_picker, __cmd__open_picker, __tauri_command_name_open_picker,
    open_recorder, __cmd__open_recorder, __tauri_command_name_open_recorder,
    open_recorder_switch, __cmd__open_recorder_switch, __tauri_command_name_open_recorder_switch,
    snip_present, __cmd__snip_present, __tauri_command_name_snip_present,
    snip_should_begin, __cmd__snip_should_begin, __tauri_command_name_snip_should_begin,
    snip_windows, __cmd__snip_windows, __tauri_command_name_snip_windows,
    snip_background, __cmd__snip_background, __tauri_command_name_snip_background,
    snip_cancel, __cmd__snip_cancel, __tauri_command_name_snip_cancel,
    recorder_target_picked, __cmd__recorder_target_picked, __tauri_command_name_recorder_target_picked,
    snip_edit_close_ack, __cmd__snip_edit_close_ack, __tauri_command_name_snip_edit_close_ack,
};

// Snipping tool: open_snip freezes the active monitor and shows a transparent overlay for
// the user to mark a region; capture_region crops the frozen image, copies it to the
// clipboard, saves a PNG and hands the crop to the main UI.

// One frozen monitor: its capture plus its global physical origin and size. image is an Arc
// so the background JPEG encode and the stored capture share one buffer instead of two
// ~80 MB copies; readers only borrow it.
pub(crate) struct MonitorCap {
    pub(crate) image: Arc<image::RgbaImage>,
    pub(crate) x: i32,
    pub(crate) y: i32,
    pub(crate) width: u32,
    pub(crate) height: u32,
}
pub(crate) struct SnipState(pub(crate) Mutex<Vec<MonitorCap>>);

// Arms the next capture_region call to run OCR instead of a normal screenshot. Single-shot:
// close_all_snip resets it when any snip session ends, so it never leaks into a later
// screenshot.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum SnipMode {
    Capture,
    Ocr,
}
pub(crate) struct SnipModeState(pub(crate) Mutex<SnipMode>);

// Overlay preview prepared in the background as soon as the desktop is frozen, so the JPEG
// encode overlaps WebView creation. None = encoding, Some(None) = failed, Some(Some) =
// ready; each ready entry carries its session generation.
pub(crate) type SnipPreviewSlot = Option<(u64, Option<SnipBg>)>;
#[derive(Clone)]
pub(crate) struct SnipPreview(pub(crate) Arc<Mutex<SnipPreviewSlot>>);

// Store a finished preview encode, unless a newer session has started since: a slow
// encode of a cancelled snip must never become the next snip's background.
pub(crate) fn preview_slot_store<T>(slot: &mut Option<(u64, T)>, gen_now: u64, gen_of_encode: u64, value: T) -> bool {
    if gen_of_encode != gen_now {
        return false;
    }
    *slot = Some((gen_of_encode, value));
    true
}

// True while a snip session is on screen. The overlay window is kept alive and reused, so
// this flag, not the window's existence, tells open_snip a snip is in progress.
pub(crate) static SNIP_ACTIVE: AtomicBool = AtomicBool::new(false);

// True once the running session's overlay was put on screen (snip_present or the
// watchdog). The reveal watchdog keys off this, not off the window's visibility: on
// the reuse path the parked overlay already counts as visible.
pub(crate) static SNIP_PRESENTED: AtomicBool = AtomicBool::new(false);

pub(crate) fn watchdog_should_reveal(session_active: bool, presented: bool) -> bool {
    session_active && !presented
}

// Bumped by begin_capture whenever a session starts. A capture still running after its
// session was cancelled compares the number it saw at its start and must then not copy,
// save, announce or close anything.
pub(crate) static SNIP_GEN: AtomicU64 = AtomicU64::new(0);

// True while the session a capture started in is still the running one.
pub(crate) fn finalize_allowed(gen_at_start: u64, gen_now: u64, active: bool) -> bool {
    active && gen_at_start == gen_now
}

pub(crate) fn snip_session_current(gen_at_start: u64) -> bool {
    finalize_allowed(gen_at_start, SNIP_GEN.load(Ordering::SeqCst), SNIP_ACTIVE.load(Ordering::SeqCst))
}

// The running session is a colour pick (loupe overlay) rather than a region
// snip. Both share the freeze + overlay pipeline; only the overlay's mode differs.
pub(crate) static PICK_ACTIVE: AtomicBool = AtomicBool::new(false);

// The running recording-target pick is a live target switch, not a new recording. Read once
// by recorder_target_picked so the start and swap listeners never both react.
pub(crate) static REC_SWITCH_PICK: AtomicBool = AtomicBool::new(false);

// Labels of the app windows begin_capture actually hid (those visible beforehand), so the
// session end restores exactly those: a window hidden on purpose is never popped up by a
// snip.
pub(crate) static SNIP_HID_APP: Mutex<Vec<String>> = Mutex::new(Vec::new());

pub(crate) fn restore_app_windows_after_snip(app: &AppHandle) {
    let hid = std::mem::take(&mut *SNIP_HID_APP.lock().unwrap_or_else(|e| e.into_inner()));
    if !hid.is_empty() {
        show_app_windows(app, &hid);
    }
}

// Add the labels a hide pass just put away to the restore set, without duplicates.
pub(crate) fn merge_hidden_labels(set: &mut Vec<String>, hid: Vec<String>) {
    for label in hid {
        if !set.contains(&label) {
            set.push(label);
        }
    }
}

// Drop a label from a restore set: the window was hidden, closed or shown by something other
// than the pass that queued it, so that pass no longer owns its state.
pub(crate) fn forget_hidden_label(set: &mut Vec<String>, label: &str) {
    set.retain(|l| l != label);
}

// The hidden windows a snip session put away, as the restore set: only what was
// visible before the hide pass.
pub(crate) fn windows_to_restore(before: &[(String, bool)]) -> Vec<String> {
    before
        .iter()
        .filter(|(_, visible)| *visible)
        .map(|(label, _)| label.clone())
        .collect()
}

// Bring a finished result (snip editor, OCR text, recording result) to the main window. The
// restore pass does not show a main window that was hidden before the snip, and a recording
// ends while the main window may be minimised or in the tray, so these paths show it
// themselves.
pub(crate) fn reveal_main_for_result(app: &AppHandle) {
    if let Some(win) = app.get_webview_window("main") {
        unpark_main(app, &win);
        let _ = win.show();
        let _ = win.unminimize();
        let _ = win.set_focus();
    }
}

// End the current snip session: hide (never close) the reusable overlay so its warm WebView2
// survives for the next snip, restore the app's windows and drop the temp preview.
pub(crate) fn close_all_snip(app: &AppHandle) {
    for (label, win) in app.webview_windows() {
        if label.starts_with("snip-") {
            park_snip_window(&win);
        }
    }
    restore_app_windows_after_snip(app);
    reset_snip_session_state(app);
}

// The state half of a session end, shared by close_all_snip and the overlay's Destroyed
// handler, so a torn-down overlay (WebView2 crash) leaves no armed mode, stale flag or frozen
// desktop behind for the next session.
fn reset_snip_session_state(app: &AppHandle) {
    // Ending a session invalidates every capture still running for it. Done before the preview
    // is removed: an encode finishing between the two would pass its generation check and
    // register a file nobody removes.
    SNIP_GEN.fetch_add(1, Ordering::SeqCst);
    remove_snip_preview();
    SNIP_PRESENTED.store(false, Ordering::SeqCst);
    PICK_ACTIVE.store(false, Ordering::SeqCst);
    // The frozen geometry belongs to the ended session.
    if let Some(state) = app.try_state::<SnipState>() {
        state.0.lock().unwrap_or_else(|e| e.into_inner()).clear();
    }
    // Every path that ends a session funnels through here, so OCR mode cannot outlive the
    // session it was armed for.
    if let Some(m) = app.try_state::<SnipModeState>() {
        *m.0.lock().unwrap_or_else(|e| e.into_inner()) = SnipMode::Capture;
    }
    // Last: a new session may start from here on, and nothing above may undo what it sets.
    SNIP_ACTIVE.store(false, Ordering::SeqCst);
}

// Hide the app's own windows (main and floating pills) around a snip so a screenshot never
// contains the app. Returns the labels that were visible and are now hidden: the restore
// set, and begin_capture skips its settle delay when it is empty.
pub(crate) fn hide_app_windows(app: &AppHandle) -> Vec<String> {
    let mut before: Vec<(String, bool)> = Vec::new();
    for (label, win) in app.webview_windows() {
        if snip_puts_away(&label, win.is_minimized().unwrap_or(false)) {
            before.push((label, win.is_visible().unwrap_or(true)));
            let _ = win.hide();
        }
    }
    windows_to_restore(&before)
}

// A minimised window is not in the picture, and restoring it afterwards would open it over the
// program in use: it stays as it is.
pub(crate) fn snip_puts_away(label: &str, minimized: bool) -> bool {
    !minimized && is_snip_hidden_label(label)
}

// A folder window is always-on-top like a pill; an open folder would otherwise show up in
// the snip capture.
pub(crate) fn is_snip_hidden_label(label: &str) -> bool {
    label == "main" || label.starts_with("float-") || label.starts_with("folder-")
}

// Show the windows hide_app_windows put away. The main window also leaves minimized state
// and gets focus, so ending a snip never leaves it behind other windows.
pub(crate) fn show_app_windows(app: &AppHandle, labels: &[String]) {
    for label in labels {
        if let Some(win) = app.get_webview_window(label) {
            if label == "main" {
                let _ = win.show();
                let _ = win.unminimize();
                let _ = win.set_focus();
            } else {
                // A pill or folder must not take the focus from the app being typed in.
                show_without_focus(&win);
            }
        }
    }
}

// Hide (or re-show) only the snip overlay(s). Used by the window-capture
// workaround, which needs to grab the LIVE desktop: the overlay (showing the
// frozen image) would otherwise be what gets captured.
pub(crate) fn set_snip_overlay_hidden(app: &AppHandle, hidden: bool) {
    for (label, win) in app.webview_windows() {
        if label.starts_with("snip-") {
            if hidden {
                let _ = win.hide();
            } else {
                // Comes back only to show an error, and a window put back maximized after the
                // grab took the focus: Esc and the other keys must reach the overlay again.
                let _ = win.show();
                let _ = win.set_focus();
            }
        }
    }
}

#[derive(Serialize, Clone)]
pub(crate) struct SnipBg {
    // Preview source: a temp-file path (is_file=true, loaded via convertFileSrc)
    // or a base64 data URL fallback (is_file=false).
    pub(crate) src: String,
    pub(crate) is_file: bool,
    // Full stitched dimensions (the display image may be downscaled); the
    // frontend maps coordinates against these, so crops stay full-resolution.
    pub(crate) width: u32,
    pub(crate) height: u32,
    // Run the overlay as a colour picker instead of a region selector, with
    // the loupe magnification and output notation the expert menu asks for.
    pub(crate) pick: bool,
    pub(crate) pick_zoom: u32,
    pub(crate) pick_format: String,
    // Loupe grid size, expert-tunable (kept odd by the frontend).
    pub(crate) pick_cells: u32,
    // The last picked colours as #rrggbb, newest first. Handed over with the
    // session so the overlay page never has to keep history state of its own.
    pub(crate) pick_history: Vec<String>,
    // Run the overlay as a recording-target picker: same hover and drag mechanics, but a click
    // or drag resolves a recording target instead of capturing an image.
    pub(crate) record: bool,
    // Stitched-canvas origin in true virtual-desktop physical pixels. The overlay's coordinates
    // are canvas-relative; the recorder needs absolute ones to resolve a monitor.
    pub(crate) origin_x: i32,
    pub(crate) origin_y: i32,
}

#[derive(Serialize, Clone)]
pub(crate) struct SnipResult {
    pub(crate) data_url: String,
    pub(crate) path: String,
    // Suggested button name: "Screenshot <app?> <timestamp>".
    pub(crate) name: String,
    // Matching file stem "Screenshot-<app?>-<timestamp>", reused when the editor saves.
    pub(crate) stem: String,
    // The clipboard write failed (the clipboard still holds the old content).
    pub(crate) clipboard_failed: bool,
    // Folder saving is on but the file could not be written.
    pub(crate) save_failed: bool,
}

// A selectable top-level window in stitched-image physical pixels.
#[derive(Serialize)]
pub(crate) struct SnipWindow {
    pub(crate) id: u32,
    pub(crate) x: i32,
    pub(crate) y: i32,
    pub(crate) width: u32,
    pub(crate) height: u32,
}

// Arms (or disarms) OCR mode for the next capture_region call, right before the frontend
// opens the overlay for the OCR menu's "Screenshot" entry. close_all_snip ensures it never
// stays armed past that session.
#[tauri::command]
pub(crate) fn set_snip_mode(app: AppHandle, state: State<'_, SnipModeState>, mode: String) -> Result<(), String> {
    crate::require_capture_tools_for(&app)?;
    let requested = if mode == "ocr" { SnipMode::Ocr } else { SnipMode::Capture };
    let mut slot = state.0.lock().unwrap_or_else(|e| e.into_inner());
    *slot = snip_mode_after_request(SNIP_ACTIVE.load(Ordering::SeqCst), *slot, requested);
    Ok(())
}

// The mode is global, not per session: while a session is already running (a delayed or
// still-open screenshot) a request meant for the next one must not turn that session into
// something else. The ended session resets the mode anyway.
pub(crate) fn snip_mode_after_request(session_active: bool, current: SnipMode, requested: SnipMode) -> SnipMode {
    if session_active { current } else { requested }
}
