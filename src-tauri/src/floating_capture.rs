use super::*;

// Expert privacy flag (Datenschutz tab), phrased from the user's side: "allow
// screenshots of this app". It ships OFF, so the window stays out of screen captures
// until someone deliberately lets them through.
pub(crate) const ALLOW_SCREENSHOT_KEY: &str = "allowScreenshot";

pub(crate) fn capture_excluded(settings: &Settings) -> bool {
    settings.ui_flags.get(ALLOW_SCREENSHOT_KEY) != Some(&true)
}

// Keep our own windows out of other capture tools (Snipping Tool, Print Screen, Game Bar,
// our window picker): an excluded window stays visible to the user but is omitted from
// captures. Our own snip hides these windows first, so it is unaffected.
// WDA_EXCLUDEFROMCAPTURE needs Windows 10 2004+; on older builds the call fails and the
// window stays capturable. No WDA_MONITOR fallback, since a black rectangle in screenshots
// is worse.
#[cfg(windows)]
pub(crate) fn set_capture_exclusion(win: &tauri::WebviewWindow, excluded: bool) {
    #[link(name = "user32")]
    extern "system" {
        fn SetWindowDisplayAffinity(hwnd: isize, affinity: u32) -> i32;
    }
    const WDA_NONE: u32 = 0x0;
    const WDA_EXCLUDEFROMCAPTURE: u32 = 0x11;
    if let Ok(h) = win.hwnd() {
        let aff = if excluded { WDA_EXCLUDEFROMCAPTURE } else { WDA_NONE };
        unsafe {
            SetWindowDisplayAffinity(h.0 as isize, aff);
        }
    }
}


// The window's current display affinity as the system reports it (0 = none,
// 0x11 = excluded from capture), or None when it cannot be read.
#[cfg(windows)]
pub(crate) fn display_affinity(win: &tauri::WebviewWindow) -> Option<u32> {
    #[link(name = "user32")]
    extern "system" {
        fn GetWindowDisplayAffinity(hwnd: isize, affinity: *mut u32) -> i32;
    }
    let h = win.hwnd().ok()?;
    let mut aff: u32 = 0;
    let ok = unsafe { GetWindowDisplayAffinity(h.0 as isize, &mut aff) };
    if ok != 0 { Some(aff) } else { None }
}


// The recording bar and the region outline stay out of every capture whatever
// the privacy setting says: a recording must never contain its own controls.
pub(crate) fn always_excluded(label: &str) -> bool {
    label == "rec-bar" || label == "rec-outline"
}

// Whether a window has to be capture-excluded, given the state the privacy
// setting alone asks for. Every loop that applies the affinity to all windows
// goes through this, so the setting can never clear a permanent exclusion.
pub(crate) fn wants_capture_exclusion(label: &str, setting_excluded: bool) -> bool {
    always_excluded(label) || setting_excluded
}

// Pure: does a readback agree with what was asked for? An unreadable affinity
// counts as agreeing, since there is nothing to compare.
pub(crate) fn affinity_matches(want_excluded: bool, readback: Option<u32>) -> bool {
    match readback {
        Some(a) => (a != 0) == want_excluded,
        None => true,
    }
}

// Pure: whether the app's own screenshot, colour picker and recording picker
// hide the app windows before freezing the desktop. With the privacy setting
// allowing screenshots the app stays visible in its own tools.
pub(crate) fn capture_hides_app_windows(setting_excluded: bool) -> bool {
    setting_excluded
}

// Apply the privacy setting to every open window and read the result back.
// A window that still reports the wrong state gets the call once more. Returns
// true when a window that must be capturable still reports exclusion after
// that (some Windows builds keep it), so the caller can tell the user.
pub(crate) fn apply_capture_exclusion_all(app: &AppHandle, setting_excluded: bool) -> bool {
    let mut stuck = false;
    for (label, win) in app.webview_windows() {
        let want = wants_capture_exclusion(&label, setting_excluded);
        set_capture_exclusion(&win, want);
        if !affinity_matches(want, display_affinity(&win)) {
            set_capture_exclusion(&win, want);
            if !affinity_matches(want, display_affinity(&win)) && !want {
                stuck = true;
            }
        }
    }
    if stuck {
        let _ = app.emit_to("main", "capture-restart-notice", ());
    }
    stuck
}
