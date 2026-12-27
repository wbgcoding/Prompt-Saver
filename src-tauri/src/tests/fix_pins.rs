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
    assert!(body.contains("apply_window_look(&app, &settings);"), "the open windows must follow the defaults");
    assert!(fn_body(&src, "apply_window_look").contains("announce_language(app,"), "the look carries the language");
    assert!(fn_body(&src, "announce_language").contains("apply_tray_menu(app);"), "the tray must follow the default sections");
}

#[test]
fn every_flag_the_hotkey_pass_reads_rearms_it_when_switched() {
    let shortcuts = source(include_str!("../shortcuts.rs"));
    let once = fn_body(&shortcuts, "rearm_hotkeys_once");
    let gate = fn_body(&shortcuts, "rec_hotkey_enabled");
    assert!(once.contains("prompt_hotkeys_on("), "the pass no longer asks whether prompt hotkeys are on");
    let prompt_gate = fn_body(&shortcuts, "prompt_hotkeys_on");
    let cmds = source(include_str!("../settings_cmds.rs"));
    let set_flag = fn_body(&cmds, "set_ui_flag");
    let trigger = set_flag
        .lines()
        .find(|l| l.trim_start().starts_with("let is_hotkeys"))
        .expect("set_ui_flag decides whether a flag change re-arms the hotkeys");
    // Each flag the pass reads must be named in that decision. Capture tools re-arm in
    // apply_flag_effects instead.
    for key in ["promptHotkeys", "voice", "voiceHotkey", "screenRecord", "recStopHotkey", "recPauseHotkey"] {
        let quoted = format!("\"{key}\"");
        let read = [&once, &gate, &prompt_gate].iter().any(|text| text.contains(&quoted));
        assert!(read, "the pass no longer reads {key}");
        assert!(trigger.contains(&quoted), "switching {key} must re-arm the hotkeys");
    }
}

#[test]
fn an_adopted_data_folder_is_loaded_with_saves_refused() {
    let src = source(include_str!("../snip_data_move.rs"));
    let body = fn_body(&src, "move_data_dir_blocking");
    let adopted = &body[body.find("if adopted {").expect("the adopted branch is gone")..];
    let adopted = &adopted[..adopted.find("acquire_data_dir_lock").expect("the lock decision follows")];
    assert!(adopted.contains("swap_in_fresh_store("), "the reload must refuse saves while it builds the store");
    assert!(!adopted.contains("*store = fresh"), "a hand-rolled swap leaves a window for a stale save");
}

#[test]
fn the_sound_switch_is_read_without_waiting_for_the_store() {
    let src = source(include_str!("../stop_tone.rs"));
    let body = fn_body(&src, "voice_sounds_on");
    assert!(body.contains("try_lock_ignoring_poison"), "the audio loop must not wait for the store");
    assert!(!body.contains(".lock()"), "a blocking lock stalls dictation while a backup runs");
}
