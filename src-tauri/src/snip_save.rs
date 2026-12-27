use super::*;

// Saving, replacing and deleting screenshots, and putting image data on the clipboard.

// Target folder for saved screenshots: a custom expert path, else Pictures\Screenshots.
pub(crate) fn screenshot_dir(custom: &str) -> PathBuf {
    let c = custom.trim();
    if !c.is_empty() {
        return PathBuf::from(c);
    }
    let base = std::env::var("USERPROFILE")
        .map(PathBuf::from)
        .unwrap_or_else(|_| std::env::temp_dir());
    base.join("Pictures").join("Screenshots")
}

// Save already-encoded screenshot bytes into the given folder as "<stem>.<ext>".
// "" on failure. Never re-encodes: the caller decides the format up front.
// A stem the UI hands back from a capture: our own prefix, a plain file name, no path parts.
pub(crate) fn is_shot_stem(s: &str) -> bool {
    s.starts_with("Screenshot-") && s.len() <= 200 && !s.chars().any(|c| c.is_control() || "\\/:*?\"<>|".contains(c)) && !s.ends_with('.') && !s.ends_with(' ')
}

// Whether another name can help: the name is taken, or a directory holds it (PermissionDenied).
// A folder that refuses new files, or any other error, stays so for every name.
pub(crate) fn try_next_shot_name(kind: std::io::ErrorKind, is_dir: bool) -> bool {
    kind == std::io::ErrorKind::AlreadyExists || (kind == std::io::ErrorKind::PermissionDenied && is_dir)
}

pub(crate) fn save_screenshot(bytes: &[u8], dir: &std::path::Path, stem: &str, ext: &str) -> String {
    use std::io::Write;
    let _ = fs::create_dir_all(dir);
    // Never replace a file that is already there (two shots in the same second
    // share a stem): take the next free " (2)", " (3)" name instead.
    for n in 1..1000u32 {
        let name = if n == 1 { format!("{}.{}", stem, ext) } else { format!("{} ({}).{}", stem, n, ext) };
        let path = dir.join(name);
        match fs::OpenOptions::new().write(true).create_new(true).open(&path) {
            Ok(mut f) => {
                return if f.write_all(bytes).is_ok() {
                    path.to_string_lossy().to_string()
                } else {
                    let _ = fs::remove_file(&path);
                    String::new()
                };
            }
            Err(e) if try_next_shot_name(e.kind(), path.is_dir()) => continue,
            Err(_) => return String::new(),
        }
    }
    String::new()
}

// Decode a "data:...;base64,..." URL to its raw image bytes (format-agnostic).
pub(crate) fn data_url_bytes(data_url: &str) -> Vec<u8> {
    let b64 = data_url.rsplit_once(',').map(|(_, b)| b).unwrap_or(data_url);
    base64_decode(b64.trim())
}

// The screenshot editor hands its image over as the raw IPC body (PNG bytes) with the small
// text parameters in request headers: no base64 detour, so neither side builds a 50 MB string.
// A header value is percent-encoded UTF-8 (a stem or path can hold any character).
fn percent_decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' && i + 2 < b.len() {
            if let Some(v) = s.get(i + 1..i + 3).and_then(|h| u8::from_str_radix(h, 16).ok()) {
                out.push(v);
                i += 3;
                continue;
            }
        }
        out.push(b[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

// One header as text; absent, unreadable or empty is None.
pub(crate) fn header_text(headers: &tauri::http::HeaderMap, name: &str) -> Option<String> {
    let v = percent_decode(headers.get(name)?.to_str().ok()?);
    if v.is_empty() { None } else { Some(v) }
}

// Same ceiling as the data URL had: its base64 text could be MAX_IMAGE_DATA_URL_BYTES long, which
// is three quarters of that in image bytes.
pub(crate) const MAX_IMAGE_BODY_BYTES: u64 = MAX_IMAGE_DATA_URL_BYTES / 4 * 3;

pub(crate) fn image_body_too_large(len: usize) -> String {
    format!(
        "image is too large ({} MB); the limit is {} MB",
        len as u64 / (1024 * 1024),
        MAX_IMAGE_BODY_BYTES / (1024 * 1024)
    )
}

// The image bytes of a request body; one over the ceiling is refused. Tauri sends a byte array as
// a raw body, but after a failed fetch-based call the page falls back to postMessage for good and
// the same array arrives as a JSON array of numbers, so that shape is accepted too. Any other
// JSON (a caller that did not send bytes) is refused.
pub(crate) fn raw_image_bytes(body: &tauri::ipc::InvokeBody) -> Result<std::borrow::Cow<'_, [u8]>, String> {
    use std::borrow::Cow;
    match body {
        tauri::ipc::InvokeBody::Raw(bytes) => {
            if bytes.len() as u64 > MAX_IMAGE_BODY_BYTES {
                return Err(image_body_too_large(bytes.len()));
            }
            Ok(Cow::Borrowed(bytes))
        }
        tauri::ipc::InvokeBody::Json(serde_json::Value::Array(items)) => {
            json_array_bytes(items, MAX_IMAGE_BODY_BYTES).map(Cow::Owned)
        }
        _ => Err("expected raw image bytes".to_string()),
    }
}

// A JSON array of integers 0..=255 as bytes. The length is checked against `limit` before
// anything is converted; any other item is refused.
pub(crate) fn json_array_bytes(items: &[serde_json::Value], limit: u64) -> Result<Vec<u8>, String> {
    if items.len() as u64 > limit {
        return Err(image_body_too_large(items.len()));
    }
    items
        .iter()
        .map(|v| v.as_u64().and_then(|n| u8::try_from(n).ok()))
        .collect::<Option<Vec<u8>>>()
        .ok_or_else(|| "expected raw image bytes".to_string())
}

// Encodes an edited shot to the chosen format and writes it into the screenshot folder: over
// `replace` (the file an earlier auto-save wrote) when that is one of ours, else under `stem`
// (the capture's own, or a fresh stamp). Blocking; the caller runs it on a worker thread.
// Ok(None) when the folder cannot be written.
pub(crate) fn store_screenshot_now(bytes: &[u8], format: &str, quality: u8, custom: &str, stem: Option<String>, replace: Option<String>) -> Result<Option<String>, String> {
    let out_bytes = reencode_screenshot_bytes(bytes, format, quality)?;
    // The capture's own stem keeps the source app in the name; anything else gets a fresh stamp.
    let stem = stem.filter(|s| is_shot_stem(s)).unwrap_or_else(|| format!("Screenshot-{}", local_stamp()));
    let ext = screenshot_format_ext(format);
    // An edited shot takes the place of the file the capture saved, keeping its name.
    let replaced = replace
        .map(std::path::PathBuf::from)
        .filter(|p| own_screenshot_in_save_dir(p, custom))
        .and_then(|p| replace_screenshot(&out_bytes, &p, ext));
    let path = replaced.unwrap_or_else(|| save_screenshot(&out_bytes, &screenshot_dir(custom), &stem, ext));
    Ok(if path.is_empty() { None } else { Some(path) })
}

// Save a screenshot into Pictures\Screenshots now (result dialog: folder-saving was
// enabled after the shot, or an edit changed the image after an auto-save). The body is the
// image; headers: x-format overrides the screenshotFormat setting for this one save, x-stem is
// the capture's file stem, x-replace names the file an earlier auto-save wrote (the new image
// takes its name). Returns the path.
#[tauri::command]
pub(crate) async fn save_screenshot_now(state: State<'_, Db>, request: tauri::ipc::Request<'_>) -> Result<Option<String>, String> {
    crate::require_capture_tools(&lock(&state).settings.ui_flags)?;
    let bytes = raw_image_bytes(request.body())?.into_owned();
    if bytes.is_empty() {
        return Ok(None);
    }
    let format = header_text(request.headers(), "x-format");
    let stem = header_text(request.headers(), "x-stem");
    let replace = header_text(request.headers(), "x-replace");
    let (custom, default_format, quality) = {
        let g = lock(&state);
        (
            g.settings.ui_texts.get("screenshotDir").cloned().unwrap_or_default(),
            g.settings.ui_texts.get("screenshotFormat").cloned().unwrap_or_else(|| "png".to_string()),
            ui_value(&g.settings, "snipSaveQuality") as u8,
        )
    };
    let format = format.unwrap_or(default_format);
    tauri::async_runtime::spawn_blocking(move || store_screenshot_now(&bytes, &format, quality, &custom, stem, replace))
        .await
        .map_err(|e| e.to_string())?
}

// Save the screenshot anywhere via a native "Save as" dialog. The body is the image; headers:
// x-format is this one save's own choice (the save dialog's own format picker, absent falls back
// to the setting), x-default-dir and x-default-name preset the dialog. Returns the chosen
// path, or None if the user cancelled.
#[tauri::command]
pub(crate) async fn save_screenshot_as(app: AppHandle, state: State<'_, Db>, win: tauri::Window, request: tauri::ipc::Request<'_>) -> Result<Option<String>, String> {
    crate::require_capture_tools(&lock(&state).settings.ui_flags)?;
    let bytes = raw_image_bytes(request.body())?.into_owned();
    if bytes.is_empty() {
        return Err("empty image".to_string());
    }
    let format = header_text(request.headers(), "x-format");
    let default_dir = header_text(request.headers(), "x-default-dir");
    let default_name = header_text(request.headers(), "x-default-name");
    let (default_format, quality) = {
        let g = lock(&state);
        (
            g.settings.ui_texts.get("screenshotFormat").cloned().unwrap_or_else(|| "png".to_string()),
            ui_value(&g.settings, "snipSaveQuality") as u8,
        )
    };
    let format = format.unwrap_or(default_format);
    // Kept for a second encode when the picked file name asks for another format.
    let source = bytes.clone();
    let out_bytes = tauri::async_runtime::spawn_blocking(move || reencode_screenshot_bytes(&bytes, &format, quality).map(|b| (b, format)))
        .await
        .map_err(|e| e.to_string())??;
    let (out_bytes, format) = out_bytes;
    let ext = screenshot_format_ext(&format);
    // A file opened for editing from outside the app suggests its own origin folder and stem
    // (not its extension, which follows the format the dialog offers) instead of the usual
    // "Screenshot-<stamp>" name.
    let name = match default_name {
        Some(n) if !n.trim().is_empty() => format!("{}.{}", n.trim(), ext),
        _ => format!("Screenshot-{}.{}", local_stamp(), ext),
    };
    let dialog_label = win.label().to_string();
    let dir = default_dir.filter(|d| !d.trim().is_empty());
    // The dialog is modal: it waits on a blocking thread, not on an async worker.
    let picked = tauri::async_runtime::spawn_blocking(move || {
        crate::floating::on_dialog_thread(move || {
        let mut dlg = file_dialog_for(&app, &dialog_label).add_filter(ext.to_uppercase(), &[ext]).set_file_name(&name);
        if let Some(dir) = dir {
            dlg = dlg.set_directory(dir);
        }
        dlg.save_file()
        })
        .flatten()
    })
    .await
    .map_err(|e| e.to_string())?;
    let _ = win.set_focus();
    match picked {
        Some(p) => {
            // A typed or picked name wins over the editor's format select: the bytes must match
            // the extension the user sees (renaming the file instead could overwrite a file the
            // dialog never asked about).
            let named = p.clone();
            let out_bytes = tauri::async_runtime::spawn_blocking(move || bytes_for_picked_path(&named, ext, out_bytes, &source, quality))
                .await
                .map_err(|e| e.to_string())??;
            write_bytes_atomic(&p, &out_bytes).map_err(|e| e.to_string())?;
            Ok(Some(p.to_string_lossy().to_string()))
        }
        None => Ok(None),
    }
}

// Our own screenshot file names: Screenshot-* in one of the five formats.
pub(crate) fn is_own_screenshot_name(name: &str, ext: &str) -> bool {
    name.starts_with("Screenshot-") && matches!(ext, "jpg" | "png" | "webp" | "bmp" | "tiff")
}

// Delete a previously auto-saved screenshot (result dialog: folder-saving turned off). Only
// removes our own Screenshot-* files in one of the five screenshot formats.
#[tauri::command]
pub(crate) async fn delete_screenshot_file(state: State<'_, Db>, path: String) -> Result<bool, String> {
    let custom = lock(&state).settings.ui_texts.get("screenshotDir").cloned().unwrap_or_default();
    let p = std::path::Path::new(&path);
    Ok(own_screenshot_in_save_dir(p, &custom) && fs::remove_file(p).is_ok())
}

// True for an existing file that is one of our screenshots inside a folder we save screenshots
// to (the configured/default screenshot dir, or temp): never an arbitrary location a matching
// file name could otherwise point at. Gate for deleting or replacing a file by a path the UI sent.
pub(crate) fn own_screenshot_in_save_dir(p: &std::path::Path, custom_dir: &str) -> bool {
    let name = p.file_name().and_then(|n| n.to_str()).unwrap_or("");
    let ext = p.extension().and_then(|e| e.to_str()).unwrap_or("");
    // A share spelling is refused on its text before any call that would open it; only a
    // screenshot folder the user configured on a share stays allowed.
    if crate::paths::is_foreign_network_path(&p.to_string_lossy(), &[screenshot_dir(custom_dir)]) {
        return false;
    }
    if !is_own_screenshot_name(name, ext) || !p.is_file() {
        return false;
    }
    let parent = match p.parent().and_then(|d| d.canonicalize().ok()) {
        Some(d) => d,
        None => return false,
    };
    [screenshot_dir(custom_dir), std::env::temp_dir()]
        .iter()
        .any(|d| d.canonicalize().map(|c| c == parent).unwrap_or(false))
}

// Writes an edited screenshot over the file the capture saved, under the same name (the
// extension follows the format of this save). The atomic write puts the new bytes in place
// before the old ones go, so a failure leaves the old file. None when it could not be written or
// the new extension would land on a file that already exists.
pub(crate) fn replace_screenshot(bytes: &[u8], old: &std::path::Path, ext: &str) -> Option<String> {
    let target = old.with_extension(ext);
    // A format change lands on another file name; one already there is somebody's shot (the same
    // stem saved in both formats), so the caller falls back to the save that never overwrites.
    if target != old && target.exists() {
        return None;
    }
    write_bytes_atomic(&target, bytes).ok()?;
    if target != old {
        let _ = fs::remove_file(old);
    }
    Some(target.to_string_lossy().to_string())
}

// Screenshot editor: the live copy while editing (`transient`, kept out of the clipboard history)
// and the final copy on close. The edited image never goes through finalize_capture, so it has
// its own thin path onto the clipboard. Async: decoding a large image and waiting for a busy
// clipboard must not freeze every window. A failure is an error, so the editor can say the
// clipboard still holds the old content.
// The body is the image (PNG bytes); header x-transient marks the live copy.
#[tauri::command]
pub(crate) async fn copy_image_data(request: tauri::ipc::Request<'_>) -> Result<(), String> {
    let bytes = raw_image_bytes(request.body())?.into_owned();
    let transient = header_text(request.headers(), "x-transient").is_some_and(|v| v == "1");
    tauri::async_runtime::spawn_blocking(move || crate::images::copy_image_bytes_to_clipboard(bytes, transient).map_err(str::to_string))
        .await
        .map_err(|e| e.to_string())?
}

// Default screenshot folder path (shown greyed in the expert menu when no custom
// folder is set), so the user always sees where screenshots would go.
#[tauri::command]
pub(crate) fn default_screenshot_dir() -> String {
    screenshot_dir("").to_string_lossy().to_string()
}

// Same idea for the Markdown-sync folder: without this the expert row could only
// say "default", which tells the user nothing about where their files went.
#[tauri::command(async)]
pub(crate) fn default_sync_dir(app: AppHandle) -> String {
    sync_default_dir(&app).to_string_lossy().to_string()
}
