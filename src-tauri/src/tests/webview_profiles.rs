use crate::webview_profile::{float_profile_dir_for, main_profile_dir_for, FLOAT_BROWSER_ARGS};
use std::path::PathBuf;

#[test]
fn a_portable_run_keeps_both_profiles_beside_the_exe_in_separate_folders() {
    let base = PathBuf::from(r"D:\Tools\PromptSaver");
    let main = main_profile_dir_for(Some(base.clone())).expect("portable main profile");
    let float = float_profile_dir_for(Some(base.clone()), Some(PathBuf::from(r"C:\Local"))).expect("portable button profile");
    // The main folder keeps the name portable copies always used, so their profile is reused.
    assert_eq!(main, base.join("WebView2"));
    assert!(float.starts_with(&base), "the button profile must stay beside the exe: {float:?}");
    assert_ne!(main, float, "different browser arguments need different profile folders");
}

#[test]
fn an_installed_run_puts_the_button_profile_under_the_local_data_folder() {
    let local = PathBuf::from(r"C:\Users\x\AppData\Local\com.bgcoding.promptsaver");
    assert_eq!(main_profile_dir_for(None), None, "installed main windows keep the default profile");
    let float = float_profile_dir_for(None, Some(local.clone())).expect("installed button profile");
    // Inside the folder the uninstaller removes, and not Tauri's own default profile folder.
    assert!(float.starts_with(&local));
    assert_ne!(float, local.join("EBWebView"));
    assert_eq!(float_profile_dir_for(None, None), None);
}

#[test]
fn the_button_profile_shares_one_renderer_and_keeps_the_default_arguments() {
    assert!(FLOAT_BROWSER_ARGS.split_whitespace().any(|a| a == "--process-per-site"));
    // Passing any argument drops wry's own defaults, so they are repeated here.
    assert!(FLOAT_BROWSER_ARGS.contains("--disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection"));
}

// Every window goes through one of the two profile helpers, and the WebView2 folder variable
// is no longer set by the app: it would override every folder and pull the buttons back into
// the main profile, where their different arguments make WebView2 refuse to start.
#[test]
fn every_window_builder_picks_its_profile() {
    let sources = [
        ("camera.rs", include_str!("../camera.rs")),
        ("floating_sync.rs", include_str!("../floating_sync.rs")),
        ("floating_windows.rs", include_str!("../floating_windows.rs")),
        ("main_window.rs", include_str!("../main_window.rs")),
        ("media_manager.rs", include_str!("../media_manager.rs")),
        ("rec_bar.rs", include_str!("../rec_bar.rs")),
        ("snip_window.rs", include_str!("../snip_window.rs")),
        ("tray.rs", include_str!("../tray.rs")),
        ("var_prompt.rs", include_str!("../var_prompt.rs")),
        ("video_editor_window.rs", include_str!("../video_editor_window.rs")),
    ];
    for (name, src) in sources {
        let builders = src.matches("WebviewWindowBuilder::new(").count();
        let wrapped = src.matches("webview_profile::main_profile(WebviewWindowBuilder::new(").count()
            + src.matches("webview_profile::float_profile(app, WebviewWindowBuilder::new(").count();
        assert!(builders > 0, "{name}: no window builder left, drop it from this list");
        assert_eq!(builders, wrapped, "{name}: a window builder skips the profile helpers");
    }
    for (name, src) in [("floating_sync.rs", sources[1].1), ("floating_windows.rs", sources[2].1)] {
        assert!(src.contains("webview_profile::float_profile("), "{name}: buttons and folders share the button profile");
    }
    let lib = include_str!("../lib.rs");
    assert!(!lib.contains("set_var(\"WEBVIEW2_USER_DATA_FOLDER\""), "the folder variable must not be set by the app");
    let conf: serde_json::Value = serde_json::from_str(include_str!("../../tauri.conf.json")).expect("tauri.conf.json parses");
    assert_eq!(conf["app"]["windows"][0]["label"], "main");
    assert_eq!(conf["app"]["windows"][0]["create"], false, "the main window is built in code so its profile can be set");
}
