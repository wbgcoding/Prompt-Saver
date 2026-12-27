use crate::keylog::*;
use std::fs;

#[test]
fn resume_reinstalls_the_hook_only_while_the_flag_is_on() {
    assert!(hook_install_wanted(true, false));
    assert!(!hook_install_wanted(false, false));
    assert!(!hook_install_wanted(true, true));
    assert!(!hook_install_wanted(false, true));
}

#[test]
fn a_start_is_refused_only_while_the_live_flag_is_off() {
    assert_eq!(claim_start(FLAG_UNKNOWN), Some(FLAG_ON));
    assert_eq!(claim_start(FLAG_ON), Some(FLAG_ON));
    assert_eq!(claim_start(FLAG_OFF), None);
}

#[test]
fn recorder_stores_identifiers_with_timestamps_only() {
    let mut rec = Recorder::default();
    rec.record(0x41, 0, true, 0, false);
    rec.record(0x41, 0, false, 120, false);
    assert_eq!(
        rec.sidecar.events,
        vec![KeyEvent { vk: 0x41, down: true, t_ms: 0 }, KeyEvent { vk: 0x41, down: false, t_ms: 120 }]
    );
    assert!(rec.sidecar.gaps.is_empty());
}

#[test]
fn a_blocked_down_never_grows_open_downs() {
    let mut rec = Recorder::default();
    for scan in 0..(OPEN_DOWNS_CAP as u32 * 2) {
        // Distinct blocked downs (an injected flood) must not grow open_downs: a blocked down
        // removes instead of inserting.
        rec.record(0x41, scan, true, scan as u64, true);
    }
    assert_eq!(rec.open_downs.len(), 0, "a blocked down must never be stored in open_downs");
}

#[test]
fn open_downs_past_its_cap_is_cleared_rather_than_growing_further() {
    let mut rec = Recorder::default();
    for scan in 0..(OPEN_DOWNS_CAP as u32) {
        // Accepted downs for distinct keys with no up are the only way open_downs grows; it stays
        // at the cap.
        rec.record(0x41, scan, true, scan as u64, false);
    }
    assert_eq!(rec.open_downs.len(), OPEN_DOWNS_CAP);
    // One more accepted down past the cap clears the map.
    rec.record(0x41, OPEN_DOWNS_CAP as u32, true, OPEN_DOWNS_CAP as u64, false);
    assert_eq!(rec.open_downs.len(), 0, "open_downs must be cleared once it grows past the defensive cap");
}

#[test]
fn events_stop_growing_past_the_cap_and_leave_a_gap_instead() {
    let mut rec = Recorder::default();
    for i in 0..(EVENTS_CAP / 2) {
        let t = (i * 2) as u64;
        rec.record(0x41, 0, true, t, false);
        rec.record(0x41, 0, false, t + 1, false);
    }
    assert_eq!(rec.sidecar.events.len(), EVENTS_CAP, "must reach the cap exactly, not exceed it");
    // A key past the cap adds no event and extends a gap instead.
    rec.record(0x43, 0, true, EVENTS_CAP as u64, false);
    assert_eq!(rec.sidecar.events.len(), EVENTS_CAP, "an event past the cap must never be stored");
    assert_eq!(rec.sidecar.gaps.len(), 1, "the overlay must show a gap where events stopped, not silent truncation");
    rec.record(0x43, 0, false, EVENTS_CAP as u64 + 10, false);
    assert_eq!(rec.sidecar.events.len(), EVENTS_CAP);
    assert_eq!(rec.sidecar.gaps.len(), 1, "further capped keys extend the same gap rather than opening new ones");
}

#[test]
fn a_password_field_produces_a_gap_instead_of_events() {
    let mut rec = Recorder::default();
    rec.record(0x41, 0, true, 0, false);
    rec.record(0x42, 0, true, 100, true); // focus moves into a password field
    rec.record(0x42, 0, false, 150, true);
    rec.record(0x43, 0, true, 400, false); // focus leaves it again
    assert_eq!(rec.sidecar.events.len(), 2);
    assert_eq!(rec.sidecar.gaps, vec![Gap { start_ms: 100, end_ms: 150 }]);
}

#[test]
fn back_to_back_password_periods_extend_one_gap_rather_than_opening_a_new_one() {
    let mut rec = Recorder::default();
    rec.record(0x41, 0, true, 0, true);
    rec.record(0x41, 0, false, 10, true);
    rec.record(0x42, 0, true, 20, true);
    assert_eq!(rec.sidecar.gaps, vec![Gap { start_ms: 0, end_ms: 20 }]);
}

#[test]
fn a_recording_entirely_in_a_password_field_writes_no_events_at_all() {
    let mut rec = Recorder::default();
    rec.record(0x41, 0, true, 0, true);
    rec.record(0x41, 0, false, 50, true);
    assert!(rec.sidecar.events.is_empty());
    assert_eq!(rec.sidecar.gaps, vec![Gap { start_ms: 0, end_ms: 50 }]);
}

#[test]
fn the_switch_off_default_never_starts_a_capture() {
    let flags = std::collections::HashMap::new();
    assert!(!enabled(&flags)); // absent: off is the shipped default
    maybe_start(enabled(&flags), 400, mono_ms(), shortcuts_only(&flags));
    assert!(slot().lock().unwrap().is_none());
}

#[test]
fn the_sidecar_shape_carries_no_text_field_at_all() {
    // KeyEvent has three fields (vk, down, t_ms) and Gap two, with nowhere for a character,
    // string or window title to land. Checking the serialized key set proves the shape.
    let sidecar = KeySidecar {
        events: vec![KeyEvent { vk: 0x41, down: true, t_ms: 0 }],
        gaps: vec![Gap { start_ms: 10, end_ms: 20 }],
        hold_ms: 400,
    };
    let json = serde_json::to_value(&sidecar).unwrap();
    let event = &json["events"][0];
    let mut keys: Vec<&str> = event.as_object().unwrap().keys().map(|s| s.as_str()).collect();
    keys.sort();
    assert_eq!(keys, vec!["down", "t_ms", "vk"]);
    let gap = &json["gaps"][0];
    let mut gap_keys: Vec<&str> = gap.as_object().unwrap().keys().map(|s| s.as_str()).collect();
    gap_keys.sort();
    assert_eq!(gap_keys, vec!["end_ms", "start_ms"]);
}

#[test]
fn written_sidecar_is_sealed_on_disk_and_parses_back() {
    let dir = std::env::temp_dir().join(format!("ps-keys-sealed-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let video = dir.join("rec-sealed.mp4");
    let sc = KeySidecar { hold_ms: 777, ..Default::default() };
    write_sidecar(&video, &sc);
    let raw = fs::read_to_string(crate::sidecar_path(&video, crate::KEYS_SIDECAR_EXT)).unwrap();
    assert!(!raw.contains("hold_ms") && !raw.starts_with('{'), "the sidecar must not sit on disk as plain JSON");
    assert_eq!(crate::parse_key_sidecar(&raw), Some(sc));
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn an_old_plain_sidecar_still_parses() {
    let parsed = crate::parse_key_sidecar(r#"{"events":[],"gaps":[],"hold_ms":500}"#).unwrap();
    assert_eq!(parsed.hold_ms, 500);
}

#[test]
fn past_cutoff_only_fires_once_a_cutoff_is_actually_set() {
    assert!(!past_cutoff(1_000, None)); // no switch in progress: nothing is cut off
    assert!(!past_cutoff(999, Some(1_000))); // strictly before the switch instant
    assert!(past_cutoff(1_000, Some(1_000))); // AT the switch instant: already cut off
    assert!(past_cutoff(1_500, Some(1_000))); // after the switch instant
}

// An injected key gaps exactly like a password field: the consumer records verdict's
// answer before calling record().
#[test]
fn an_injected_key_is_gapped_the_same_way_a_password_field_is() {
    let mut rec = Recorder::default();
    rec.record(0x41, 0, true, 0, false);
    let injected_or_password = true; // stands for verdict()'s Some(true)
    rec.record(0x56, 0, true, 50, injected_or_password); // a password-manager auto-type
    rec.record(0x56, 0, false, 55, injected_or_password);
    rec.record(0x42, 0, true, 200, false);
    assert_eq!(rec.sidecar.events.len(), 2);
    assert_eq!(rec.sidecar.gaps, vec![Gap { start_ms: 50, end_ms: 55 }]);
}

// Down/up taint (Recorder::open_downs): an up is stored only alongside a down this
// Recorder accepted.

#[test]
fn an_up_is_dropped_when_its_matching_down_was_gapped_even_if_the_up_itself_looks_clean() {
    // A password key's down is gapped, focus later moves to a normal field, and the up (clean
    // on its own) is still dropped.
    let mut rec = Recorder::default();
    rec.record(0x41, 0x1E, true, 100, true); // down, gapped (password)
    rec.record(0x41, 0x1E, false, 900, false); // up, its own verdict now clean
    assert!(rec.sidecar.events.is_empty(), "a tainted down must take its up down with it");
    assert_eq!(rec.sidecar.gaps, vec![Gap { start_ms: 100, end_ms: 900 }]);
}

#[test]
fn an_up_with_no_matching_down_in_this_capture_is_dropped_too() {
    // A key held from before this capture has no accepted down, so its up proves nothing.
    let mut rec = Recorder::default();
    rec.record(0x41, 0x1E, false, 100, false); // up only, own verdict clean
    assert!(rec.sidecar.events.is_empty());
    assert_eq!(rec.sidecar.gaps, vec![Gap { start_ms: 100, end_ms: 100 }]);
}

#[test]
fn a_clean_down_and_its_matching_up_are_both_stored_normally() {
    let mut rec = Recorder::default();
    rec.record(0x41, 0x1E, true, 0, false);
    rec.record(0x41, 0x1E, false, 120, false);
    assert_eq!(rec.sidecar.events.len(), 2);
    assert!(rec.sidecar.gaps.is_empty());
}

#[test]
fn different_scan_codes_under_the_same_vk_are_tainted_independently() {
    // Left and right Ctrl share a VK; gapping one must not taint the other's pair.
    let mut rec = Recorder::default();
    rec.record(0x11, 0x1D, true, 0, true); // left ctrl down, gapped
    rec.record(0x11, 0x9D, true, 10, false); // right ctrl down, clean
    rec.record(0x11, 0x9D, false, 20, false); // right ctrl up, clean, matches its own down
    assert_eq!(rec.sidecar.events.len(), 2, "the clean scan code's pair must record despite the other one being gapped");
}

// The verdict algorithm (Ledger + verdict): a delayed verdict with a settle check, a guard
// window scanned for dirty checks, and a blind window around every focus change. All pure.

#[test]
fn verdict_is_pending_until_a_check_has_started_late_enough_to_speak_for_the_key() {
    // A key at t=0 needs a check that started at t>=300 (SETTLE_MS); an earlier one is not
    // enough.
    let mut ledger = Ledger::default();
    ledger.push_check(0, FieldClass::NonText);
    assert_eq!(verdict(&ledger, 0, false), None, "a same-instant check does not qualify");
    ledger.push_check(299, FieldClass::NonText);
    assert_eq!(verdict(&ledger, 0, false), None, "still one ms short of the settle deadline");
    ledger.push_check(300, FieldClass::NonText);
    assert_eq!(verdict(&ledger, 0, false), Some(Verdict::Allow), "a check starting exactly at the deadline qualifies");
}

#[test]
fn verdict_records_normal_typing_once_a_stable_field_has_a_qualifying_check() {
    let mut ledger = Ledger::default();
    ledger.push_check(0, FieldClass::NonText); // the capture-start confirmation
    ledger.push_check(400, FieldClass::NonText); // a later check, no focus change in between
    assert_eq!(verdict(&ledger, 50, false), Some(Verdict::Allow));
}

#[test]
fn verdict_gaps_a_key_typed_right_before_the_ui_automation_event_arrives() {
    // Tab into a password field and type before the UI Automation event arrives: the blind
    // window reaches GUARD_MS before the arrival, so the key still gaps.
    let mut ledger = Ledger::default();
    ledger.push_check(0, FieldClass::NonText);
    let key_t = 250;
    let arrival = 260; // the Tab's own event arrives just after the key
    ledger.push_arrival(arrival);
    ledger.push_check(arrival, FieldClass::Password); // the field turned out to be a password field
    ledger.push_check(700, FieldClass::Password); // any later check while still in the field
    assert_eq!(verdict(&ledger, key_t, false), Some(Verdict::Gap));
}

#[test]
fn verdict_gaps_every_char_of_a_lagging_consumers_tab_in_pin_tab_out() {
    // Tab in, type a PIN, Tab out. Even when a lagging consumer finds "not password" checks on
    // both sides of a PIN character, the blind windows around the two arrivals gap it.
    let mut ledger = Ledger::default();
    ledger.push_check(0, FieldClass::NonText);
    let tab_in = 10;
    ledger.push_arrival(tab_in);
    ledger.push_check(tab_in, FieldClass::Password);
    let pin_chars = [50u64, 70, 90, 110];
    let tab_out = 200;
    ledger.push_arrival(tab_out);
    ledger.push_check(tab_out, FieldClass::NonText);
    ledger.push_check(900, FieldClass::NonText); // the lagging consumer's own late recheck
    for t in pin_chars {
        assert!(verdict(&ledger, t, false) == Some(Verdict::Gap), "PIN char at {t} must gap");
    }
}

#[test]
fn window_is_dirty_treats_an_unknown_check_as_dirty_too() {
    // An Unknown check between a key and its qualifying check dirties the window like a
    // Password check.
    let mut ledger = Ledger::default();
    ledger.push_check(0, FieldClass::Text); // stable before any of this
    ledger.push_check(100, FieldClass::Unknown); // classification failed partway through
    ledger.push_check(400, FieldClass::Text); // the qualifying check for the key below
    assert_eq!(
        verdict(&ledger, 50, false),
        Some(Verdict::Gap),
        "an Unknown check inside the window must gap the key, not be ignored by window_is_dirty"
    );
}

#[test]
fn verdict_at_stop_gaps_a_key_with_no_qualifying_check_instead_of_waiting_forever() {
    let mut ledger = Ledger::default();
    ledger.push_check(0, FieldClass::NonText); // far too early to qualify for a key at t=1000
    assert_eq!(verdict(&ledger, 1_000, false), None, "still pending under the normal algorithm");
    assert!(verdict_at_stop(&ledger, 1_000, false, KeyId { vk: 0x41, scan: 0, extended: false, ctrl: false, alt: false, win: false }, false), "stopping must resolve doubt as a gap, never as recorded");
}

#[test]
fn verdict_at_stop_still_honors_a_qualifying_check_that_already_completed() {
    let mut ledger = Ledger::default();
    ledger.push_check(0, FieldClass::NonText);
    ledger.push_check(400, FieldClass::NonText);
    assert!(!verdict_at_stop(&ledger, 50, false, KeyId { vk: 0x41, scan: 0, extended: false, ctrl: false, alt: false, win: false }, false), "a real, already-completed answer is not thrown away just because the capture is stopping");
}

// A modifier the hook tracked as held must be confirmed against the live keyboard before
// it keeps a key.

#[test]
fn a_tracked_modifier_with_no_live_confirmation_is_not_held() {
    // Alt tracked down but released on an elevated window or the secure desktop:
    // GetAsyncKeyState says up and wins.
    assert!(!confirm_modifier(true, false), "a stale tracked modifier with no live confirmation must resolve to not held");
}

#[test]
fn a_tracked_and_live_modifier_is_held() {
    assert!(confirm_modifier(true, true), "a modifier both tracked and live must still count as held");
}

#[test]
fn an_untracked_modifier_is_never_held_even_if_live_state_is_stale() {
    // Both sides must agree: an untracked modifier is never held, whatever the live read says.
    assert!(!confirm_modifier(false, true));
}

#[test]
fn an_injected_modifier_event_is_never_tracked() {
    assert!(!should_track_modifier_event(true), "a synthetic modifier press must never update the tracked state");
    assert!(should_track_modifier_event(false), "a real modifier press must still be tracked");
}

// keyOverlayShortcutsOnly: an absolute allow-list, tested directly against
// is_kept_by_shortcuts_only.

#[test]
fn shortcuts_only_drops_a_plain_letter() {
    assert!(!is_kept_by_shortcuts_only(0x41, 0, false, false, false, false), "a plain letter key must be dropped under shortcuts-only");
}

#[test]
fn shortcuts_only_keeps_ctrl_c() {
    assert!(is_kept_by_shortcuts_only(0x43, 0, false, true, false, false), "Ctrl+C is a shortcut, not typed text, so it must record");
}

#[test]
fn shortcuts_only_drops_altgr() {
    // Ctrl+Alt without Win is AltGr (Ctrl+Alt+Q types "@" on a German keyboard): typing, not a
    // shortcut.
    assert!(!is_kept_by_shortcuts_only(0x51, 0, false, true, true, false), "AltGr must still be dropped, not treated as a shortcut");
}

// Alt+Numpad and hex numpad character entry is dropped, never kept as an Alt+key shortcut.

#[test]
fn shortcuts_only_drops_alt_numpad_digit_with_numlock_on() {
    // NumLock on: Numpad 6 arrives as VK_NUMPAD6 (0x66).
    assert!(!is_kept_by_shortcuts_only(0x66, 0x4D, false, false, true, false), "an Alt+Numpad digit composes a character, it is not a shortcut");
}

#[test]
fn shortcuts_only_drops_alt_numpad_plus_with_numlock_on() {
    assert!(!is_kept_by_shortcuts_only(0x6B, 0x4E, false, false, true, false), "Numpad + starts EnableHexNumpad entry and must be dropped too");
}

#[test]
fn shortcuts_only_drops_alt_numpad_digit_with_numlock_off_by_its_scan_code() {
    // NumLock off: the same key arrives as VK_LEFT (0x25) with scan code 0x4B, not extended.
    // The scan code identifies it.
    assert!(!is_kept_by_shortcuts_only(VK_LEFT, 0x4B, false, false, true, false), "a numpad-origin nav VK with NumLock off must still be dropped under Alt");
}

#[test]
fn shortcuts_only_drops_alt_numpad_digit_key_up_too() {
    // Down and up carry the same vk/scan/flags here, so one call proves both sides agree.
    assert!(!is_kept_by_shortcuts_only(0x66, 0x4D, false, false, true, false), "the down is dropped");
    assert!(!is_kept_by_shortcuts_only(0x66, 0x4D, false, false, true, false), "and so is the matching up, same inputs either way");
}

#[test]
fn shortcuts_only_keeps_the_real_nav_cluster_key_regardless_of_the_numpad_check() {
    // The real arrow cluster sends the same VKs but with LLKHF_EXTENDED set, so Alt+Left stays
    // a kept nav key.
    assert!(is_kept_by_shortcuts_only(VK_LEFT, 0x4B, true, false, true, false), "the real, extended arrow key must still be kept under Alt");
}

#[test]
fn shortcuts_only_keeps_alt_with_an_ordinary_letter() {
    assert!(is_kept_by_shortcuts_only(0x41, 0x1E, false, false, true, false), "Alt+A is an ordinary shortcut, not a numpad scan or VK");
}

#[test]
fn shortcuts_only_does_not_treat_ctrl_alt_numpad_as_numpad_entry() {
    // The numpad check applies to Alt held alone; Ctrl+Alt is AltGr territory and other
    // combinations are ordinary shortcuts.
    assert!(is_kept_by_shortcuts_only(0x66, 0x4D, false, true, true, true), "Ctrl+Alt+Win+Numpad6 is an ordinary shortcut combo, not character entry");
}

#[test]
fn a_key_released_inside_a_gap_does_not_stay_held() {
    let mut rec = Recorder::default();
    rec.record(0x11, 29, true, 100, false); // Ctrl down, accepted
    rec.record(0x42, 48, true, 300, true); // a blocked key opens the gap
    rec.record(0x11, 29, false, 500, true); // Ctrl up, blocked
    assert_eq!(rec.sidecar.events, vec![KeyEvent { vk: 0x11, down: true, t_ms: 100 }, KeyEvent { vk: 0x11, down: false, t_ms: 300 }]);
    assert_eq!(rec.sidecar.gaps, vec![Gap { start_ms: 300, end_ms: 500 }]);
    assert!(rec.open_downs.is_empty());
}

#[test]
fn a_repeat_blocked_while_the_key_is_held_releases_it() {
    let mut rec = Recorder::default();
    rec.record(0x41, 30, true, 100, false);
    rec.record(0x41, 30, true, 200, true);
    rec.record(0x41, 30, false, 250, true);
    assert_eq!(rec.sidecar.events, vec![KeyEvent { vk: 0x41, down: true, t_ms: 100 }, KeyEvent { vk: 0x41, down: false, t_ms: 200 }]);
}

#[test]
fn a_key_held_into_a_pause_is_released_where_the_pause_began() {
    let mut rec = Recorder::default();
    let mut clock = ActiveClock::new(0);
    rec.record(0x41, 30, true, 100, false);
    clock.pause(400);
    clock.resume(900);
    rec.release_at_pauses(&clock, 1000);
    rec.release_at_pauses(&clock, 1100);
    assert_eq!(rec.sidecar.events, vec![KeyEvent { vk: 0x41, down: true, t_ms: 100 }, KeyEvent { vk: 0x41, down: false, t_ms: 400 }]);
}

#[test]
fn a_capture_cut_short_keeps_its_keys_and_marks_the_rest_as_a_gap() {
    let mut rec = Recorder::default();
    rec.record(0x41, 30, true, 100, false);
    rec.record(0x41, 30, false, 160, false);
    rec.record(0x10, 42, true, 200, false);
    let sidecar = rec.cut_short(5_000);
    assert_eq!(sidecar.events.len(), 4, "the held key is released too");
    assert_eq!(sidecar.events[3], KeyEvent { vk: 0x10, down: false, t_ms: 200 });
    assert_eq!(sidecar.gaps, vec![Gap { start_ms: 200, end_ms: 5_000 }]);
}
