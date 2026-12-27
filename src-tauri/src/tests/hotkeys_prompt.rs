use super::*;

// ---- Per-prompt hotkeys ----

#[test]
fn accelerators_are_validated_before_they_reach_the_os() {
    for good in ["CommandOrControl+Shift+P", "ctrl+shift+p", "Alt+F5", "Ctrl+Alt+K", " Ctrl+Shift+P "] {
        assert!(parse_accel(good).is_some(), "rejected a usable accelerator: {good:?}");
    }
    for bad in [
        "",
        "   ",
        "P",                       // no modifier: would swallow the key everywhere
        "Shift+",                  // empty token
        "Ctrl+Shift+NotAKey",
        "Ctrl+A+B",                // two main keys
        "Ctrl+Shift+\u{7}",        // control character
    ] {
        assert!(parse_accel(bad).is_none(), "accepted an unusable accelerator: {bad:?}");
    }
    // An over-long string is rejected outright, never handed to the OS.
    // The padding keeps every token valid, so only the length gate can refuse it.
    let long = format!("Ctrl+Shift+{}P", " ".repeat(MAX_ACCEL_LEN));
    assert!(parse_accel(&long).is_none());
    assert!(parse_accel("Ctrl+Shift+ P").is_some(), "the padded form is only refused for its length");
    // Spelling and case do not make two accelerators different.
    assert_eq!(parse_accel("CommandOrControl+Shift+P"), parse_accel("ctrl+SHIFT+p"));
}

// A global hotkey SWALLOWS its keystroke in every other program, so the
// blocklist decides what the app is allowed to take away from the user.
#[test]
fn system_and_universal_shortcuts_are_refused() {
    let reason = |s: &str| accel_error(s).err();
    // The universal editing set: losing these breaks every program at once.
    for s in [
        "Ctrl+C", "Ctrl+V", "Ctrl+X", "Ctrl+A", "Ctrl+Z", "Ctrl+Y", "Ctrl+S",
        "Ctrl+F", "Ctrl+P", "Ctrl+N", "Ctrl+O", "Ctrl+W", "Ctrl+T",
        "CommandOrControl+C", // the spelling the UI actually stores
    ] {
        assert_eq!(reason(s), Some(HK_SYSTEM), "not refused: {s}");
    }
    // Windows-reserved, and the ones the OS would never hand over anyway.
    for s in [
        "Ctrl+Alt+Delete", "Ctrl+Shift+Escape", "Ctrl+Escape", "Alt+Tab",
        "Alt+Shift+Tab", "Alt+F4", "Ctrl+F4", "Alt+Space", "Alt+Escape",
        "Ctrl+Shift+PrintScreen", "Alt+Enter", "Ctrl+Backspace", "Ctrl+Insert",
        "Ctrl+Alt+CapsLock", "Ctrl+Space",
    ] {
        assert_eq!(reason(s), Some(HK_SYSTEM), "not refused: {s}");
    }
    // Anything with the Windows key: that namespace belongs to the OS. Named
    // explicitly for the well-known Win+<x> shortcuts (number-pin, screenshot,
    // clipboard history, emoji picker, share, dictation, dot/emoji on some
    // keyboards) even though the SUPER/META check above already refuses the
    // whole namespace on its own.
    for s in [
        "Super+K", "Super+Shift+S", "Alt+Super+P", "Cmd+Q", "Super+1", "Super+9",
        "Super+G", "Super+V", "Super+H", "Super+Period",
    ] {
        assert_eq!(reason(s), Some(HK_SYSTEM), "not refused: {s}");
    }
    // Shift alone is how a capital letter is typed: never a modifier here.
    for s in ["Shift+A", "Shift+1", "Shift+F5"] {
        assert_eq!(reason(s), Some(HK_INVALID), "not refused: {s}");
    }
    // …and the line stops there: adding a second modifier makes a combination
    // no program owns, which is exactly where users pick their own shortcuts.
    for s in [
        "Ctrl+Shift+C", "Ctrl+Alt+V", "Ctrl+Shift+S", "Ctrl+Alt+Q", "Alt+Q",
        "Ctrl+Shift+1", "Alt+F9", "Ctrl+F1", "Ctrl+Shift+F4", "Ctrl+Alt+ArrowUp",
    ] {
        assert_eq!(reason(s), None, "wrongly refused: {s}");
    }
}

// The shipped default must actually register, or every fresh install would
// silently lose its launcher hotkey the moment rearm_hotkeys() runs at startup
// (an unparseable/blocked default gets cleared back to "", exactly like a bad
// value a user typed in by hand: see rearm_hotkeys' app_ok branch).
#[test]
fn the_default_hotkey_is_not_refused() {
    assert_eq!(accel_error(&Settings::default().hotkey).err(), None);
}

// The blocklist is authoritative wherever a binding can enter the store.
#[test]
fn a_blocked_combination_never_reaches_the_store() {
    let prompts = sample_prompts();
    let others: Vec<&Prompt> = prompts.iter().collect();
    assert_eq!(sanitize_hotkey("Ctrl+C", "", "", "", "", &others), Err(HK_SYSTEM.into()));
    assert_eq!(sanitize_hotkey("Shift+A", "", "", "", "", &others), Err(HK_INVALID.into()));
    assert_eq!(sanitize_hotkey("Super+J", "", "", "", "", &others), Err(HK_SYSTEM.into()));
    // A blocked accelerator is never registered, whatever put it in the store.
    let mut blocked = sample_prompts();
    blocked[0].hotkey = "Ctrl+V".into();
    blocked[1].hotkey = "Alt+Tab".into();
    assert!(hotkey_plan("Ctrl+S", None, None, None, &blocked, true).is_empty());
    // …and an import drops it instead of keeping a binding that does nothing.
    assert_eq!(drop_colliding_hotkeys("", &[], &mut blocked), 2);
    assert!(blocked.iter().all(|p| p.hotkey.is_empty()));
}

#[test]
fn a_hotkey_carries_its_own_copy_or_paste_choice() {
    assert_eq!(sanitize_hotkey_mode("copy"), "copy");
    assert_eq!(sanitize_hotkey_mode(" paste "), "paste");
    // Anything else means "follow the global default".
    for raw in ["", "   ", "yes", "true", "PASTE", "copy;drop"] {
        assert_eq!(sanitize_hotkey_mode(raw), "", "not folded to the default: {raw:?}");
    }
}

#[test]
fn hotkey_plan_resolves_conflicts_by_precedence() {
    let mut prompts = sample_prompts();
    prompts[1].hotkey = "CommandOrControl+Shift+2".into();
    // The app hotkey wins over a prompt that wants the same combination.
    let plan = hotkey_plan("ctrl+shift+1", None, None, None, &prompts, true);
    assert_eq!(plan.len(), 2);
    assert_eq!(plan[0].1, HotkeyOwner::App);
    assert_eq!(plan[1].1, HotkeyOwner::Prompt("p2".into()));

    // Between two prompts the first one in list order keeps it.
    prompts[1].hotkey = "ctrl+shift+1".into();
    let plan = hotkey_plan("", None, None, None, &prompts, true);
    assert_eq!(plan.len(), 1);
    assert_eq!(plan[0].1, HotkeyOwner::Prompt("p1".into()));

    // Feature toggled off: nothing but the app hotkey is registered, and the
    // stored accelerators stay untouched.
    let plan = hotkey_plan("Alt+Q", None, None, None, &prompts, false);
    assert_eq!(plan.len(), 1);
    assert_eq!(plan[0].1, HotkeyOwner::App);
    assert_eq!(prompts[0].hotkey, "CommandOrControl+Shift+1");
}

// A third owner, distinct from both the app hotkey and any prompt --
// every combination lands on the right one, and it follows the exact same
// precedence/collision rules (app first, then voice, then prompts).
#[test]
fn hotkey_plan_gives_voice_its_own_owner() {
    let mut prompts = sample_prompts();
    prompts[0].hotkey = "ctrl+shift+7".into();
    let plan = hotkey_plan("ctrl+shift+1", Some("ctrl+shift+9"), None, None, &prompts, true);
    assert_eq!(plan[0].1, HotkeyOwner::App);
    assert!(plan.iter().any(|(_, o)| *o == HotkeyOwner::Voice));
    assert!(plan.iter().any(|(_, o)| *o == HotkeyOwner::Prompt("p1".into())));

    // The app hotkey wins a collision with the voice hotkey, same as with a prompt.
    let plan = hotkey_plan("ctrl+shift+1", Some("ctrl+shift+1"), None, None, &prompts, true);
    assert!(!plan.iter().any(|(_, o)| *o == HotkeyOwner::Voice));

    // Switched off (the caller passes None): nothing voice-owned is registered.
    let plan = hotkey_plan("ctrl+shift+1", None, None, None, &prompts, true);
    assert!(!plan.iter().any(|(_, o)| *o == HotkeyOwner::Voice));

    // A combination the blocklist refuses is dropped just like anywhere else.
    let plan = hotkey_plan("", Some("Ctrl+C"), None, None, &prompts, true);
    assert!(!plan.iter().any(|(_, o)| *o == HotkeyOwner::Voice));
}

#[test]
fn a_deleted_prompt_gives_its_accelerator_back() {
    let mut prompts = sample_prompts();
    prompts[1].hotkey = "Ctrl+Shift+2".into();
    assert_eq!(hotkey_plan("", None, None, None, &prompts, true).len(), 2);
    prompts.retain(|p| p.id != "p1");
    let plan = hotkey_plan("", None, None, None, &prompts, true);
    assert_eq!(plan.len(), 1);
    assert_eq!(plan[0].1, HotkeyOwner::Prompt("p2".into()));
}

#[test]
fn an_import_drops_colliding_hotkeys_instead_of_failing() {
    let mut prompts = sample_prompts();
    prompts[1].hotkey = "ctrl+shift+1".into(); // same combination as p1
    assert_eq!(drop_colliding_hotkeys("", &[], &mut prompts), 1);
    assert_eq!(prompts[0].hotkey, "CommandOrControl+Shift+1");
    assert!(prompts[1].hotkey.is_empty());

    // The app hotkey outranks every prompt, and junk is dropped too.
    let mut prompts = sample_prompts();
    prompts[1].hotkey = "not an accelerator".into();
    assert_eq!(drop_colliding_hotkeys("Ctrl+Shift+1", &[], &mut prompts), 2);
    assert!(prompts.iter().all(|p| p.hotkey.is_empty()));

    // Nothing to drop leaves every binding in place.
    let mut prompts = sample_prompts();
    prompts[1].hotkey = "Alt+F9".into();
    assert_eq!(drop_colliding_hotkeys("Ctrl+Alt+Q", &[], &mut prompts), 0);
    assert_eq!(prompts[1].hotkey, "Alt+F9");
}

#[test]
fn the_editor_rejects_a_taken_or_unusable_accelerator() {
    let prompts = sample_prompts();
    let others: Vec<&Prompt> = prompts.iter().collect();
    assert_eq!(sanitize_hotkey("", "Ctrl+Q", "", "", "", &others).unwrap(), "");
    assert_eq!(sanitize_hotkey("  Alt+F9  ", "Ctrl+Q", "", "", "", &others).unwrap(), "Alt+F9");
    assert_eq!(sanitize_hotkey("Ctrl+Shift+P", "ctrl+shift+p", "", "", "", &others), Err("hotkey-taken".into()));
    assert_eq!(sanitize_hotkey("ctrl+shift+1", "", "", "", "", &others), Err("hotkey-taken".into()));
    assert_eq!(sanitize_hotkey("F9", "", "", "", "", &others), Err("hotkey-invalid".into()));
    // Editing the prompt that already owns the combination is not a conflict.
    let others: Vec<&Prompt> = prompts.iter().filter(|p| p.id != "p1").collect();
    assert_eq!(sanitize_hotkey("ctrl+shift+1", "", "", "", "", &others).unwrap(), "ctrl+shift+1");
}

// A prompt hotkey identical to the currently-configured rec-stop/pause
// combination is refused up front: it used to be accepted, then silently
// stop firing the moment a recording started (hotkey_plan gives those two
// priority over every prompt).
#[test]
fn the_editor_rejects_a_prompt_hotkey_matching_the_active_recording_hotkeys() {
    let prompts = sample_prompts();
    let others: Vec<&Prompt> = prompts.iter().collect();
    assert_eq!(
        sanitize_hotkey("Ctrl+Alt+S", "", "", "ctrl+alt+s", "ctrl+alt+o", &others),
        Err(HK_TAKEN.into())
    );
    assert_eq!(
        sanitize_hotkey("Ctrl+Alt+O", "", "", "ctrl+alt+s", "ctrl+alt+o", &others),
        Err(HK_TAKEN.into())
    );
    // Feature/toggle off (caller passes ""): the same combination is free again.
    assert_eq!(sanitize_hotkey("Ctrl+Alt+S", "", "", "", "", &others).unwrap(), "Ctrl+Alt+S");
}

#[test]
fn check_hotkey_ignores_recording_hotkeys_that_are_switched_off() {
    let mut settings = Settings {
        rec_stop_hotkey: "Ctrl+Alt+S".to_string(),
        rec_pause_hotkey: "Ctrl+Alt+O".to_string(),
        ..Default::default()
    };
    let stop = parse_accel("Ctrl+Alt+S").unwrap();
    let pause = parse_accel("Ctrl+Alt+O").unwrap();
    assert!(hotkey_in_use(&settings, &[], None, stop));
    assert!(hotkey_in_use(&settings, &[], None, pause));
    settings.ui_flags.insert("recPauseHotkey".to_string(), false);
    assert!(hotkey_in_use(&settings, &[], None, stop));
    assert!(!hotkey_in_use(&settings, &[], None, pause));
    settings.ui_flags.insert("screenRecord".to_string(), false);
    assert!(!hotkey_in_use(&settings, &[], None, stop));
}

#[test]
fn check_hotkey_ignores_a_voice_hotkey_that_is_switched_off() {
    let mut settings = Settings { voice_hotkey: "Ctrl+Alt+V".to_string(), ..Default::default() };
    let voice = parse_accel("Ctrl+Alt+V").unwrap();
    settings.ui_flags.insert("voiceHotkey".to_string(), true);
    assert!(hotkey_in_use(&settings, &[], None, voice));
    settings.ui_flags.insert("voiceHotkey".to_string(), false);
    assert!(!hotkey_in_use(&settings, &[], None, voice), "an inactive voice key is not taken");
    settings.ui_flags.insert("voiceHotkey".to_string(), true);
    settings.ui_flags.insert("voice".to_string(), false);
    assert!(!hotkey_in_use(&settings, &[], None, voice), "voice off frees its key too");
}

#[test]
fn setting_a_slot_ignores_a_stored_rec_key_whose_switch_is_off() {
    let mut settings = Settings { rec_stop_hotkey: "Ctrl+Alt+S".to_string(), ..Default::default() };
    let sc = parse_accel("Ctrl+Alt+S").unwrap();
    assert!(slot_key_taken(&settings, &[], HotkeySlot::App, sc));
    settings.ui_flags.insert("recStopHotkey".to_string(), false);
    assert!(!slot_key_taken(&settings, &[], HotkeySlot::App, sc));
    // The slot being set never collides with itself.
    settings.ui_flags.remove("recStopHotkey");
    assert!(!slot_key_taken(&settings, &[], HotkeySlot::RecStop, sc));
}

#[test]
fn a_voice_key_counts_as_taken_only_while_its_switches_are_on() {
    let mut settings = Settings { voice_hotkey: "Ctrl+Alt+V".to_string(), ..Default::default() };
    let sc = parse_accel("Ctrl+Alt+V").unwrap();
    // The hotkey switch is not on yet, so nothing uses the key.
    assert!(!slot_key_taken(&settings, &[], HotkeySlot::App, sc));
    settings.ui_flags.insert("voiceHotkey".to_string(), true);
    assert!(slot_key_taken(&settings, &[], HotkeySlot::App, sc));
    settings.ui_flags.insert("voice".to_string(), false);
    assert!(!slot_key_taken(&settings, &[], HotkeySlot::App, sc));
    settings.ui_flags.remove("voice");
    // The voice slot never collides with itself.
    assert!(!slot_key_taken(&settings, &[], HotkeySlot::Voice, sc));
}

// The voice combination outranks a prompt binding in the plan, so a prompt bound to
// it would be stored as fine and never fire: it is refused when set and dropped when
// a backup brings it in, while the voice hotkey is actually registered.
#[test]
fn a_prompt_hotkey_cannot_take_the_active_voice_combination() {
    let others: Vec<&Prompt> = Vec::new();
    assert_eq!(sanitize_hotkey("Ctrl+Alt+V", "", "ctrl+alt+v", "", "", &others), Err("hotkey-taken".into()));
    assert_eq!(sanitize_hotkey("Ctrl+Alt+V", "", "", "", "", &others).unwrap(), "Ctrl+Alt+V");

    let mut s = Settings { voice_hotkey: "Ctrl+Alt+V".to_string(), ..Settings::default() };
    assert_eq!(active_voice_hotkey(&s.voice_hotkey, &s.ui_flags), "", "off until its own switch is on");
    s.ui_flags.insert("voiceHotkey".to_string(), true);
    assert_eq!(active_voice_hotkey(&s.voice_hotkey, &s.ui_flags), "Ctrl+Alt+V");
    s.ui_flags.insert("voice".to_string(), false);
    assert_eq!(active_voice_hotkey(&s.voice_hotkey, &s.ui_flags), "", "and the voice feature itself");
    s.ui_flags.insert("voice".to_string(), true);

    let mut p = sample_prompts().remove(0);
    p.hotkey = "ctrl+alt+v".to_string();
    let mut prompts = vec![p];
    let reserved = reserved_hotkeys(&s);
    let reserved: Vec<&str> = reserved.iter().map(String::as_str).collect();
    assert_eq!(drop_colliding_hotkeys("", &reserved, &mut prompts), 1);
    assert!(prompts[0].hotkey.is_empty());
}

#[test]
fn a_second_hotkey_rearm_asks_the_running_one_to_repeat_instead_of_overlapping() {
    use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
    let (running, again) = (AtomicBool::new(false), AtomicBool::new(false));
    assert!(claim_rearm(&running, &again), "the first caller runs");
    again.store(false, SeqCst); // the runner clears the request at the top of its loop
    assert!(!claim_rearm(&running, &again), "a caller during a run does not start its own");
    assert!(again.load(SeqCst), "it leaves a request for the runner");
    // The request is stored before the claim: a runner that releases the flag between
    // the two still finds it, so a late caller can never be lost.
    again.store(false, SeqCst);
    running.store(false, SeqCst);
    assert!(claim_rearm(&running, &again), "after the run ended the next caller runs again");
    assert!(again.load(SeqCst), "the request is already in place when the claim is decided");
}

// A refused new app or voice hotkey is cleared by the rearm pass; the one that worked before
// has to come back, and only while nobody has typed another value in between.
#[test]
fn a_refused_hotkey_gives_the_previous_one_back() {
    let mut s = Settings { hotkey: String::new(), ..Default::default() };
    assert!(restore_previous(&mut s, HotkeySlot::App, "Ctrl+Alt+K", "Ctrl+Alt+J"));
    assert_eq!(s.hotkey, "Ctrl+Alt+J");
    // The refused value still sits in the slot (the clear did not land): it is replaced too.
    s.hotkey = "Ctrl+Alt+K".to_string();
    assert!(restore_previous(&mut s, HotkeySlot::App, "Ctrl+Alt+K", "Ctrl+Alt+J"));
    assert_eq!(s.hotkey, "Ctrl+Alt+J");
    // Another value typed meanwhile wins, and an unchanged slot reports no change.
    s.hotkey = "Ctrl+Alt+L".to_string();
    assert!(!restore_previous(&mut s, HotkeySlot::App, "Ctrl+Alt+K", "Ctrl+Alt+J"));
    assert_eq!(s.hotkey, "Ctrl+Alt+L");
    s.voice_hotkey = String::new();
    assert!(!restore_previous(&mut s, HotkeySlot::Voice, "Ctrl+Alt+K", ""));
    assert!(restore_previous(&mut s, HotkeySlot::Voice, "Ctrl+Alt+K", "Ctrl+Alt+V"));
    assert_eq!(s.voice_hotkey, "Ctrl+Alt+V");
}

#[test]
fn set_hotkey_restores_the_previous_value_and_rearms_when_refused() {
    let src = include_str!("../shortcuts.rs").replace("\r\n", "\n");
    let at = src.find("fn set_hotkey(").expect("set_hotkey");
    let body = &src[at..src[at..].find("\n}\n").map(|e| at + e).unwrap()];
    assert!(body.contains("restore_previous("), "a refusal puts the previous hotkey back");
    assert!(body.contains("rearm_hotkeys_exact(&app);\n    }\n    Err(HK_CONFLICT"), "and re-arms it");
}

// The capture state lives in the backend: a rearm during a capture registers nothing, and
// hiding the main window ends a capture its page can no longer end.
#[test]
fn a_rearm_leaves_the_hotkeys_off_while_a_field_is_capturing() {
    let src = include_str!("../shortcuts.rs").replace("\r\n", "\n");
    let at = src.find("fn rearm_hotkeys_once(").expect("rearm_hotkeys_once");
    let end = src[at..].find("\n}\n").map(|e| at + e).unwrap();
    let body = &src[at..end];
    let skip = body.find("if hotkey_capture_active() {").expect("rearm checks the capture state");
    let unreg = body.find("gs.unregister_all()").expect("unregister");
    assert!(skip < unreg, "the check comes before anything is registered");
    assert!(body[skip..unreg].contains("VOICE_HOTKEY_OK.store(true"), "a skipped pass leaves no older refusal standing");
    assert!(body.matches("hotkey_capture_active()").count() >= 2, "and again after registering, for a capture that began meanwhile");
    let cmd = &src[src.find("fn set_hotkey_capture(").unwrap()..];
    assert!(cmd.starts_with("fn set_hotkey_capture(app: AppHandle, active: bool) -> Result<(), String> {\n    CAPTURE_ACTIVE.store(active"));
    let win = include_str!("../main_window.rs").replace("\r\n", "\n");
    let hide = win.find("w.hide()").expect("hide on close");
    assert!(win[..hide].contains("end_hotkey_capture("), "closing to the tray ends the capture");
}

#[test]
fn the_capture_flag_is_read_through_one_accessor() {
    CAPTURE_ACTIVE.store(true, std::sync::atomic::Ordering::SeqCst);
    assert!(hotkey_capture_active());
    CAPTURE_ACTIVE.store(false, std::sync::atomic::Ordering::SeqCst);
    assert!(!hotkey_capture_active());
}

#[test]
fn a_mapped_key_gives_its_character() {
    assert_eq!(mapped_char(0xDC), Some('Ü'));
    assert_eq!(mapped_char(0x8000_005E), Some('^'), "an accent key carries the top bit");
    assert_eq!(mapped_char(0), None);
    assert_eq!(mapped_char(0x20), None);
}

#[test]
fn the_layout_names_only_parseable_keys() {
    let labels = key_labels();
    assert!(!labels.is_empty());
    for (name, label) in labels {
        // "Oem102" only names a cap in the video editor's key overlay.
        assert!(name == "Oem102" || accel_error(&format!("Ctrl+Alt+{name}")).is_ok(), "{name} is a key the parser knows");
        assert_eq!(label.chars().count(), 1);
    }
}

// Switched off, the prompt shortcuts are neither registered nor listed, so they hold no keys.
#[test]
fn switched_off_prompt_hotkeys_block_no_keys() {
    let mut s = Settings { hotkey: "Ctrl+Alt+Q".to_string(), ..Settings::default() };
    let mut prompts = sample_prompts();
    prompts[0].hotkey = "Ctrl+Alt+K".into();
    let sc = parse_accel("Ctrl+Alt+K").unwrap();
    assert!(hotkey_in_use(&s, &prompts, None, sc));
    assert!(slot_key_taken(&s, &prompts, HotkeySlot::App, sc));
    s.ui_flags.insert("promptHotkeys".to_string(), false);
    assert!(!hotkey_in_use(&s, &prompts, None, sc));
    assert!(!slot_key_taken(&s, &prompts, HotkeySlot::App, sc));
}

// The app may have taken a prompt's keys while the field was hidden: the prompt still saves and keeps
// them, and once switched on again only the app shortcut is registered.
#[test]
fn a_prompt_keeps_its_combination_while_prompt_hotkeys_are_off() {
    let mut s = Settings { hotkey: "Ctrl+Alt+K".to_string(), ..Settings::default() };
    let mut prompts = sample_prompts();
    prompts[0].hotkey = "Ctrl+Alt+K".into();
    let others: Vec<&Prompt> = Vec::new();
    assert_eq!(prompt_hotkey("Ctrl+Alt+K", &s, &others), Err("hotkey-taken".into()));
    s.ui_flags.insert("promptHotkeys".to_string(), false);
    assert_eq!(prompt_hotkey("Ctrl+Alt+K", &s, &others), Ok("Ctrl+Alt+K".to_string()));
    let others: Vec<&Prompt> = prompts.iter().collect();
    assert_eq!(prompt_hotkey("Ctrl+Alt+K", &s, &others), Ok("Ctrl+Alt+K".to_string()));
    assert_eq!(prompt_hotkey("Ctrl+C", &s, &others), Err(HK_SYSTEM.into()), "the shape is still checked");
    let plan = hotkey_plan(&s.hotkey, None, None, None, &prompts, true);
    let keys = parse_accel("Ctrl+Alt+K").unwrap();
    let held: Vec<bool> = plan.iter().filter(|(sc, _)| *sc == keys).map(|(_, o)| matches!(o, HotkeyOwner::App)).collect();
    assert_eq!(held, vec![true]);
}

#[test]
fn only_the_newest_launcher_request_builds_the_window() {
    let requests = LaunchRequests::new();
    let first = requests.next();
    assert!(requests.is_latest(first));
    let second = requests.next();
    assert!(!requests.is_latest(first) && requests.is_latest(second));
}

// A combination another program holds stays stored; only one that can never be registered is cleared.
#[test]
fn a_held_combination_is_noted_not_cleared() {
    let mut known = Vec::new();
    assert!(note_held(&mut known, vec!["Ctrl+Alt+P".into()]), "named once");
    assert!(!note_held(&mut known, vec!["Ctrl+Alt+P".into()]), "not at every retry");
    assert!(note_held(&mut known, vec!["Ctrl+Alt+P".into(), "Ctrl+Alt+K".into()]));
    assert!(!note_held(&mut known, Vec::new()) && known.is_empty());
    assert!(note_held(&mut known, vec!["Ctrl+Alt+P".into()]), "taken again after it was free");

    let src = include_str!("../shortcuts.rs").replace("\r\n", "\n");
    let at = src.find("fn rearm_hotkeys_once(").unwrap();
    let body = &src[at..src[at..].find("\n}\n").map(|e| at + e).unwrap()];
    let refused = &body[body.find("if gs.register(sc).is_ok()").unwrap()..body.find("app.try_state::<HotkeyTargets>()").unwrap()];
    assert!(!refused.contains("refused.prompts.push") && !refused.contains("app_refused"), "a held key reaches the clearing");
}

#[test]
fn only_printing_keys_are_asked_for_their_altgr_character() {
    assert_eq!(printing_vk(Code::KeyQ), Some(0x51));
    assert_eq!(printing_vk(Code::Digit7), Some(0x37));
    assert_eq!(printing_vk(Code::Minus), Some(0xBD));
    assert_eq!(printing_vk(Code::F5), None);
    assert_eq!(altgr_char("Ctrl+Shift+Q".into()), None, "no Alt, no AltGr");
    assert_eq!(altgr_char("Alt+Q".into()), None);
    assert_eq!(altgr_char("Ctrl+Alt+F5".into()), None);
}
