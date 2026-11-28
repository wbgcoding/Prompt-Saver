// Where each window's WebView2 profile lives, and the one profile the floating buttons and
// folders share.
//
// WebView2 starts one browser process group per profile folder (plus its browser arguments).
// By default every window of the app shares one profile, and each window gets a renderer of
// its own: about 27 MB of private memory per floating button. The buttons and folders get a
// profile of their own instead, started with `--process-per-site`: they all load the same
// app origin, so the whole set shares one renderer and a new button costs a few MB. The main
// window and the other windows keep their own profile, so a busy button never stalls them and
// a busy main window never stalls a button. Within the set, one busy button can hold up the
// others for a moment, which is the accepted cost.
//
// A portable run keeps both profiles beside the exe, so the folder it runs from is all it
// leaves behind. That is set per window, never through the WEBVIEW2_USER_DATA_FOLDER
// variable: the variable overrides every folder the app passes and would pull the buttons
// back into the main profile, where different browser arguments make WebView2 refuse to start.
use std::path::PathBuf;

use tauri::{AppHandle, Manager, Runtime, WebviewWindowBuilder};

// wry's own defaults (it drops them as soon as any argument is passed) plus one renderer per
// site for the button profile.
pub(crate) const FLOAT_BROWSER_ARGS: &str =
    "--disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection --process-per-site";

// Folder names: the main one is the name portable copies have used all along, so an existing
// portable profile is reused.
const MAIN_PORTABLE_DIR: &str = "WebView2";
const FLOAT_PORTABLE_DIR: &str = "WebView2-buttons";
const FLOAT_INSTALLED_DIR: &str = "EBWebView-buttons";

// A profile folder set from outside (a user or admin exporting the variable) wins over
// everything the app passes, so the app then leaves every window on it unchanged.
fn folder_forced_from_outside() -> bool {
    std::env::var_os("WEBVIEW2_USER_DATA_FOLDER").is_some()
}

// The profile folder of every window that is not a floating button or folder: beside the exe
// in a portable run, else None (Tauri's default under the app's local data folder).
pub(crate) fn main_profile_dir_for(portable_base: Option<PathBuf>) -> Option<PathBuf> {
    portable_base.map(|base| base.join(MAIN_PORTABLE_DIR))
}

// The profile folder the floating buttons and folders share.
pub(crate) fn float_profile_dir_for(portable_base: Option<PathBuf>, local_data: Option<PathBuf>) -> Option<PathBuf> {
    match portable_base {
        Some(base) => Some(base.join(FLOAT_PORTABLE_DIR)),
        None => local_data.map(|d| d.join(FLOAT_INSTALLED_DIR)),
    }
}

// Every window builder except the floating buttons and folders goes through this.
pub(crate) fn main_profile<'a, R: Runtime, M: Manager<R>>(b: WebviewWindowBuilder<'a, R, M>) -> WebviewWindowBuilder<'a, R, M> {
    if folder_forced_from_outside() {
        return b;
    }
    match main_profile_dir_for(crate::paths::portable_base_dir()) {
        Some(dir) => b.data_directory(dir),
        None => b,
    }
}

// The floating button and folder builders go through this. Without a folder of its own (no
// local data folder, or one forced from outside) a window stays in the main profile with the
// default arguments, as before.
pub(crate) fn float_profile<'a, R: Runtime, M: Manager<R>>(
    app: &AppHandle<R>,
    b: WebviewWindowBuilder<'a, R, M>,
) -> WebviewWindowBuilder<'a, R, M> {
    if folder_forced_from_outside() {
        return b;
    }
    match float_profile_dir_for(crate::paths::portable_base_dir(), app.path().app_local_data_dir().ok()) {
        Some(dir) => b.data_directory(dir).additional_browser_args(FLOAT_BROWSER_ARGS),
        None => main_profile(b),
    }
}
