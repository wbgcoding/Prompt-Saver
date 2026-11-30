// Source-order checks for repairs that need a live window, tray or hotkey to run for real:
// they pin that the call sits in the function that must make it.

fn source(text: &str) -> String {
    text.replace("\r\n", "\n")
}

// The text of `fn <name>(` up to the closing brace at column 0.
fn fn_body(src: &str, name: &str) -> String {
    let marker = format!("fn {name}(");
    let start = src.find(&marker).unwrap_or_else(|| panic!("fn {name} is gone"));
    let rest = &src[start..];
    let end = rest.find("\n}\n").map(|i| i + 3).unwrap_or(rest.len());
    rest[..end].to_string()
}

#[test]
fn a_full_settings_reset_rearms_the_hotkeys_and_the_tray() {
    let src = source(include_str!("../settings_cmds.rs"));
    let body = fn_body(&src, "reset_settings");
    assert!(body.contains("rearm_hotkeys(&app);"), "the default hotkeys must replace the old registrations");
    assert!(body.contains("apply_tray_menu(&app);"), "the tray must follow the default sections");
}
