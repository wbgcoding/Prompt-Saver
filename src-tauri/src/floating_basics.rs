use super::*;

pub(crate) fn flabel(id: &str) -> String {
    format!("float-{}", id)
}

// New pills spawn at the top-left of the primary monitor, cascaded slightly
// so several pills never fully overlap.
pub(crate) fn default_pos(app: &AppHandle, index: usize) -> Pos {
    let off = 28 * (index as i32 % 8);
    let base = app
        .get_webview_window("main")
        .and_then(|w| w.primary_monitor().ok().flatten())
        .map(|m| {
            let p = m.position();
            Pos { x: p.x + 24, y: p.y + 24, ..Default::default() }
        })
        .unwrap_or(Pos { x: 24, y: 24, ..Default::default() });
    let x = base.x + off;
    let y = base.y + off;
    Pos { x, y, screen: screen_id_at(app, x, y) }
}

// One range for floating-button size, shared by the writer, the reader and the UI.
pub(crate) const FLOAT_SCALE_MIN: f64 = 0.3;
pub(crate) const FLOAT_SCALE_MAX: f64 = 8.0;

pub(crate) fn float_scale_of(settings: &Settings, id: &str) -> f64 {
    let s = settings.float_scale.get(id).copied().unwrap_or(1.0);
    // Same range set_float_scale accepts, so a stored scale is never clamped differently on load.
    if s.is_finite() { s.clamp(FLOAT_SCALE_MIN, FLOAT_SCALE_MAX) } else { 1.0 }
}

// Smallest free-resize box in logical px, and the largest any caller may ask for.
pub(crate) const FLOAT_MIN_W: f64 = 48.0;
pub(crate) const FLOAT_MIN_H: f64 = 28.0;
pub(crate) const FLOAT_MAX_SIDE: f64 = 8000.0;

// The stored free size of one pill (logical px), if it has one and it is usable.
pub(crate) fn float_size_of(settings: &Settings, id: &str) -> Option<(f64, f64)> {
    let [w, h] = *settings.float_size.get(id)?;
    if w.is_finite() && h.is_finite() {
        Some((w.clamp(FLOAT_MIN_W, FLOAT_MAX_SIDE), h.clamp(FLOAT_MIN_H, FLOAT_MAX_SIDE)))
    } else {
        None
    }
}

// The box one pill really has: its stored free size, else the scale box.
pub(crate) fn pill_box_of(settings: &Settings, prompt: &Prompt) -> (f64, f64) {
    float_size_of(settings, &prompt.id)
        .unwrap_or_else(|| pill_dims(is_image_prompt(prompt), float_scale_of(settings, &prompt.id)))
}

// Pill window size: square box for image pills, classic pill for text.
pub(crate) fn pill_dims(is_image: bool, scale: f64) -> (f64, f64) {
    if is_image {
        (FLOAT_IMG * scale, FLOAT_IMG * scale)
    } else {
        (FLOAT_W * scale, FLOAT_H * scale)
    }
}

// Gif/video attachments render straight from their path (no stored preview).
// Keep in sync with GIF_EXT / VIDEO_EXT in ui/media.js.
pub(crate) fn media_path(path: &str) -> bool {
    let lower = path.to_lowercase();
    [".gif", ".mp4", ".m4v", ".mov", ".webm", ".ogv", ".ogg", ".ogm"]
        .iter()
        .any(|e| lower.ends_with(e))
}

pub(crate) fn is_image_prompt(p: &Prompt) -> bool {
    p.show_image && (!p.image.is_empty() || media_path(&p.file_path) || media_path(&p.icon_path))
}

// Every file dialog is parented to the window that opened it: only that window is blocked,
// so a second dialog never stacks on top and a satellite window (e.g. the video editor)
// keeps focus.
pub(crate) fn file_dialog_for(app: &AppHandle, label: &str) -> rfd::FileDialog {
    let dlg = rfd::FileDialog::new();
    let chosen = resolve_dialog_parent_label(|l| app.get_webview_window(l).is_some(), label);
    match chosen.and_then(|l| app.get_webview_window(l)) {
        Some(win) => dlg.set_parent(&win),
        None => dlg,
    }
}

// Runs a native dialog call on a freshly spawned thread and waits for it. The blocking pool
// reuses threads, and other code (audio, speech) may already have put one into the
// multithreaded COM apartment; the dialog backend needs a single-threaded one and silently
// returns "nothing picked" on a mismatch. A new thread has no apartment yet. None only when
// the thread could not start or panicked.
pub(crate) fn on_dialog_thread<T: Send + 'static>(f: impl FnOnce() -> T + Send + 'static) -> Option<T> {
    std::thread::Builder::new().name("file-dialog".into()).spawn(f).ok()?.join().ok()
}

// Pure label choice: the requested window if open, else "main", else nobody. Kept apart
// from the AppHandle lookup so it is unit-testable.
pub(crate) fn resolve_dialog_parent_label(exists: impl Fn(&str) -> bool, label: &str) -> Option<&str> {
    if exists(label) {
        Some(label)
    } else if exists("main") {
        Some("main")
    } else {
        None
    }
}

pub(crate) fn file_dialog(app: &AppHandle) -> rfd::FileDialog {
    file_dialog_for(app, "main")
}
