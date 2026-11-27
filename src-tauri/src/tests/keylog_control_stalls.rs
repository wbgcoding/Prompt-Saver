use crate::bg_ops::join_bounded;
use crate::keylog::*;
use std::collections::VecDeque;
use std::sync::Mutex;
use std::time::{Duration, Instant};
use std::thread;
use windows::Win32::Foundation::HWND;
use windows::Win32::UI::Accessibility::{
    UIA_ButtonControlTypeId,
    UIA_CheckBoxControlTypeId,
    UIA_CustomControlTypeId,
    UIA_HyperlinkControlTypeId,
    UIA_ImageControlTypeId,
    UIA_ListItemControlTypeId,
    UIA_MenuItemControlTypeId,
    UIA_PaneControlTypeId,
    UIA_RadioButtonControlTypeId,
    UIA_ScrollBarControlTypeId,
    UIA_SliderControlTypeId,
    UIA_TabItemControlTypeId,
    UIA_ThumbControlTypeId,
    UIA_ToolBarControlTypeId,
    UIA_TreeItemControlTypeId,
};
use super::keylog_common::*;

// Only a structurally non-text control type may resolve to NonText. A type on neither list
// (a bare Pane/Custom element such as PuTTY or an RDP/VNC session), a failed read or no
// element is Unknown, which gaps (see classify_control).

#[test]
fn every_allow_listed_control_type_is_non_text() {
    for ct in [
        UIA_ButtonControlTypeId,
        UIA_CheckBoxControlTypeId,
        UIA_RadioButtonControlTypeId,
        UIA_MenuItemControlTypeId,
        UIA_TabItemControlTypeId,
        UIA_ListItemControlTypeId,
        UIA_TreeItemControlTypeId,
        UIA_SliderControlTypeId,
        UIA_ScrollBarControlTypeId,
        UIA_HyperlinkControlTypeId,
        UIA_ImageControlTypeId,
        UIA_ToolBarControlTypeId,
        UIA_ThumbControlTypeId,
    ] {
        assert!(is_non_text_control_type(ct));
    }
}

#[test]
fn a_putty_like_pane_or_custom_control_gaps_instead_of_recording() {
    // PuTTY, RDP/VNC windows and Qt/Java/game windows without an accessibility provider
    // surface as a bare Pane or Custom element, which is not allow-listed.
    assert!(!is_non_text_control_type(UIA_PaneControlTypeId));
    assert!(!is_non_text_control_type(UIA_CustomControlTypeId));
    // Such an element never proved a positive Text identification either, so it resolves to
    // Unknown and gaps like a password field. An SSH or RDP password typed there is not
    // recorded.
    let mut ledger = Ledger::default();
    ledger.push_check(0, FieldClass::Unknown);
    ledger.push_check(400, FieldClass::Unknown);
    let v = verdict(&ledger, 50, false).expect("a qualifying check exists");
    assert_eq!(v, Verdict::Gap);
    assert!(
        resolve_verdict(v, false, KeyId { vk: 0x41, scan: 0x1E, extended: false, ctrl: false, alt: false, win: false }),
        "an unclassifiable Pane/Custom window's typed letters must be gapped, never recorded"
    );
}

// A check's reads must not be trusted once the focused identity has moved on since the
// check started.

#[test]
fn a_changed_hwnd_is_a_changed_identity_even_with_no_element_on_either_side() {
    let a = (HWND(std::ptr::dangling_mut::<std::ffi::c_void>()), None);
    let b = (HWND(2 as *mut std::ffi::c_void), None);
    assert!(focus_identity_changed(&None, &a, &b), "a different HWND alone is enough, no UIA object needed to see it");
}

#[test]
fn the_same_hwnd_with_no_element_on_either_side_is_not_a_changed_identity() {
    let a = (HWND(std::ptr::dangling_mut::<std::ffi::c_void>()), None);
    let b = (HWND(std::ptr::dangling_mut::<std::ffi::c_void>()), None);
    assert!(!focus_identity_changed(&None, &a, &b));
}

#[test]
fn is_password_field_fails_closed_with_no_element_to_query() {
    // A missing element (UIA unavailable or the fetch failed) resolves to the fail-closed
    // Password answer.
    assert!(is_password_field(HWND(std::ptr::dangling_mut::<std::ffi::c_void>()), None));
}

#[test]
fn classify_control_is_unknown_with_no_element_to_query() {
    // No element to query is Unknown (which gaps), not Text.
    assert_eq!(classify_control(None), FieldClass::Unknown, "no element to classify is doubt, never a positive Text finding");
}

#[test]
fn classify_identity_is_password_when_the_shared_element_is_missing() {
    let identity = (HWND(std::ptr::dangling_mut::<std::ffi::c_void>()), None);
    assert_eq!(classify_identity(&identity), FieldClass::Password);
}

#[test]
fn classify_checked_fails_closed_and_reports_no_change_with_no_uia_object() {
    // With no UI Automation object, focus_identity touches no live element, so classify_checked
    // takes the ordinary fail-closed path: Password, not reported as invalidated.
    assert_eq!(classify_checked(&None), (FieldClass::Password, false));
}

#[test]
fn a_late_detected_focus_change_after_a_stall_gaps_the_key_typed_during_it() {
    // A stale check reporting the old field as non-text, arriving well after the key, would
    // satisfy verdict's Allow branch on its own.
    let mut ledger = Ledger::default();
    ledger.push_check(1600, FieldClass::NonText);
    assert_eq!(verdict(&ledger, 1200, false), Some(Verdict::Allow));

    let mut pending: VecDeque<RawKey> = VecDeque::new();
    pending.push_back(RawKey {
        vk: 0x41,
        scan: 0,
        extended: false,
        down: true,
        t_ms: 1200,
        injected: false,
        ctrl: false,
        alt: false,
        win: false,
        forced_gap: false,
    });

    // The poll last confirmed focus at 1000, stalled in a slow UI Automation call and detected
    // the change at 2000. The key above landed inside that span, which mark_forced_gaps and
    // push_arrival cover.
    mark_forced_gaps(&mut pending, 1000, 2000);
    ledger.push_arrival(1000);
    ledger.push_arrival(2000);

    let mut rec = Recorder::default();
    let clock = Mutex::new(ActiveClock::new(0));
    let cutoff: Mutex<Option<u64>> = Mutex::new(None);
    let ledger = Mutex::new(ledger);
    resolve_pending(&mut pending, &mut rec, &clock, &cutoff, &ledger, false);

    assert!(pending.is_empty());
    assert!(rec.sidecar.events.is_empty());
    assert_eq!(rec.sidecar.gaps, vec![Gap { start_ms: 1200, end_ms: 1200 }]);
}

#[test]
fn a_poll_that_overran_its_deadline_counts_as_a_stall_even_with_no_detected_change() {
    assert!(!poll_overran(1049, 1000)); // 49ms late, still within FOCUS_POLL_MS
    assert!(!poll_overran(1050, 1000)); // exactly FOCUS_POLL_MS late, not yet over
    assert!(poll_overran(1051, 1000)); // over by more than one full poll interval
}

#[test]
fn key_in_widened_span_covers_guard_ms_on_both_sides_of_the_span() {
    assert!(!key_in_widened_span(699, 1000, 2000)); // just outside, even widened
    assert!(key_in_widened_span(700, 1000, 2000)); // span start - GUARD_MS
    assert!(key_in_widened_span(1500, 1000, 2000)); // inside the span itself
    assert!(key_in_widened_span(2300, 1000, 2000)); // span end + GUARD_MS
    assert!(!key_in_widened_span(2301, 1000, 2000)); // just outside, even widened
}

#[test]
fn mark_forced_gaps_only_touches_keys_inside_the_widened_span() {
    let mut pending: VecDeque<RawKey> = VecDeque::new();
    let make = |t_ms: u64| RawKey {
        vk: 0x41,
        scan: 0,
        extended: false,
        down: true,
        t_ms,
        injected: false,
        ctrl: false,
        alt: false,
        win: false,
        forced_gap: false,
    };
    pending.push_back(make(500)); // before the widened span
    pending.push_back(make(1500)); // inside
    pending.push_back(make(2500)); // after the widened span
    mark_forced_gaps(&mut pending, 1000, 2000);
    let flags: Vec<bool> = pending.iter().map(|k| k.forced_gap).collect();
    assert_eq!(flags, vec![false, true, false]);
}

#[test]
fn idle_to_busy_reset_anchors_the_deadline_to_the_keys_own_hook_timestamp() {
    let (last_focus_at, next_poll_due) = idle_to_busy_reset(1200);
    assert_eq!(last_focus_at, 1200);
    assert_eq!(next_poll_due, 1250);
}

#[test]
fn first_key_after_an_idle_gap_consumed_promptly_is_kept() {
    // An idle gap alone, with the key consumed right after capture, must not force-gap it:
    // next_poll_due lands at raw.t_ms + 50.
    let (_, next_poll_due) = idle_to_busy_reset(1200);
    let now = 1200;
    assert!(!poll_overran(now, next_poll_due));

    let mut ledger = Ledger::default();
    ledger.push_check(1600, FieldClass::NonText);
    assert_eq!(verdict(&ledger, 1200, false), Some(Verdict::Allow));

    let mut pending: VecDeque<RawKey> = VecDeque::new();
    pending.push_back(make_raw_key(1200));

    let mut rec = Recorder::default();
    let clock = Mutex::new(ActiveClock::new(0));
    let cutoff: Mutex<Option<u64>> = Mutex::new(None);
    let ledger = Mutex::new(ledger);
    resolve_pending(&mut pending, &mut rec, &clock, &cutoff, &ledger, false);

    assert!(pending.is_empty());
    assert!(rec.sidecar.gaps.is_empty(), "an idle gap with a prompt receive must not turn into a recorded gap");
}

#[test]
fn first_key_after_an_idle_gap_with_a_focus_change_on_the_next_poll_is_gapped() {
    // The idle-to-busy reset only rearms the deadline and leaves last_focus alone, so a later
    // poll that detects a changed identity still gaps the key through mark_forced_gaps.
    let (last_focus_at, _) = idle_to_busy_reset(1200);

    let mut ledger = Ledger::default();
    ledger.push_check(1600, FieldClass::NonText);

    let mut pending: VecDeque<RawKey> = VecDeque::new();
    pending.push_back(make_raw_key(1200));
    mark_forced_gaps(&mut pending, last_focus_at, 1300);
    ledger.push_arrival(last_focus_at);
    ledger.push_arrival(1300);

    let mut rec = Recorder::default();
    let clock = Mutex::new(ActiveClock::new(0));
    let cutoff: Mutex<Option<u64>> = Mutex::new(None);
    let ledger = Mutex::new(ledger);
    resolve_pending(&mut pending, &mut rec, &clock, &cutoff, &ledger, false);

    assert!(pending.is_empty());
    assert!(rec.sidecar.events.is_empty());
    assert_eq!(rec.sidecar.gaps, vec![Gap { start_ms: 1200, end_ms: 1200 }]);
}

#[test]
fn a_genuine_stall_with_a_key_already_pending_still_forces_the_gap() {
    // A poll armed because a key was already pending still treats its own overrun as a stall;
    // idle_to_busy_reset must not weaken that.
    assert!(poll_overran(2000, 1000));
    let mut pending: VecDeque<RawKey> = VecDeque::new();
    pending.push_back(make_raw_key(1200));
    mark_forced_gaps(&mut pending, 1000, 2000);
    assert!(pending[0].forced_gap);
}

#[test]
fn a_delayed_receive_with_no_detected_change_still_forces_the_gap() {
    // Focus goes A, password/text, A inside the gap between this key's hook timestamp (1200)
    // and its receipt (1400), with no UIA event. An endpoint comparison would read
    // "unchanged"; anchoring the deadline to raw.t_ms makes poll_overran catch it (1250 is
    // more than one poll interval behind).
    let (last_focus_at, next_poll_due) = idle_to_busy_reset(1200);
    let now = 1400;
    assert!(poll_overran(now, next_poll_due), "a consumption delay this long must read as an overrun on its own");

    let mut pending: VecDeque<RawKey> = VecDeque::new();
    pending.push_back(make_raw_key(1200));
    mark_forced_gaps(&mut pending, last_focus_at, now);

    let mut ledger = Ledger::default();
    ledger.push_check(1600, FieldClass::NonText);
    ledger.push_arrival(last_focus_at);
    ledger.push_arrival(now);

    let mut rec = Recorder::default();
    let clock = Mutex::new(ActiveClock::new(0));
    let cutoff: Mutex<Option<u64>> = Mutex::new(None);
    let ledger = Mutex::new(ledger);
    resolve_pending(&mut pending, &mut rec, &clock, &cutoff, &ledger, false);

    assert!(pending.is_empty());
    assert!(rec.sidecar.events.is_empty());
    assert_eq!(rec.sidecar.gaps, vec![Gap { start_ms: 1200, end_ms: 1200 }]);
}

#[test]
fn a_key_captured_while_busy_before_recv_with_a_stale_observation_is_gapped() {
    // The thread was busy (not in recv) while pending stayed empty, so neither the poll nor a
    // settle check ran, and focus could flip and return unseen. The key is captured at 1250,
    // recv is entered at 1300. Since raw_t_ms precedes recv_entered_at and the silence since
    // last_observed_at (1000) exceeds the stall allowance, classify_idle_transition
    // force-gaps back to 1000.
    let outcome = classify_idle_transition(1250, 1300, 1000, 1310);
    let (span_from, span_to) = match outcome {
        IdleTransition::ForceGap { span_from, span_to } => (span_from, span_to),
        IdleTransition::Rearm { .. } => panic!("expected ForceGap for a stale, busy-before-recv key"),
    };
    assert_eq!((span_from, span_to), (1000, 1310));

    let mut ledger = Ledger::default();
    ledger.push_check(1600, FieldClass::NonText);
    ledger.push_arrival(span_from);
    ledger.push_arrival(span_to);

    let mut pending: VecDeque<RawKey> = VecDeque::new();
    let mut raw = make_raw_key(1250);
    raw.forced_gap = true;
    pending.push_back(raw);

    let mut rec = Recorder::default();
    let clock = Mutex::new(ActiveClock::new(0));
    let cutoff: Mutex<Option<u64>> = Mutex::new(None);
    let ledger = Mutex::new(ledger);
    resolve_pending(&mut pending, &mut rec, &clock, &cutoff, &ledger, false);

    assert!(pending.is_empty());
    assert!(rec.sidecar.events.is_empty());
    assert_eq!(rec.sidecar.gaps, vec![Gap { start_ms: 1250, end_ms: 1250 }]);
}

#[test]
fn idle_then_prompt_key_still_rearms_and_is_kept() {
    // The genuine idle case: the thread was blocked in recv when the key arrived (raw_t_ms >=
    // recv_entered_at), so the ordinary Rearm branch applies.
    let recv_entered_at = 1150;
    let last_observed_at = 1150; // set when this thread entered that same recv call
    let raw_t_ms = 1200; // arrived while genuinely waiting
    let now = 1200;
    let outcome = classify_idle_transition(raw_t_ms, recv_entered_at, last_observed_at, now);
    let (last_focus_at, next_poll_due) = match outcome {
        IdleTransition::Rearm { last_focus_at, next_poll_due } => (last_focus_at, next_poll_due),
        IdleTransition::ForceGap { .. } => panic!("expected Rearm for a genuinely idle receive"),
    };
    assert_eq!((last_focus_at, next_poll_due), (1200, 1250));

    let mut ledger = Ledger::default();
    ledger.push_check(1600, FieldClass::NonText);
    assert_eq!(verdict(&ledger, 1200, false), Some(Verdict::Allow));

    let mut pending: VecDeque<RawKey> = VecDeque::new();
    pending.push_back(make_raw_key(1200));

    let mut rec = Recorder::default();
    let clock = Mutex::new(ActiveClock::new(0));
    let cutoff: Mutex<Option<u64>> = Mutex::new(None);
    let ledger = Mutex::new(ledger);
    resolve_pending(&mut pending, &mut rec, &clock, &cutoff, &ledger, false);

    assert!(pending.is_empty());
    assert!(rec.sidecar.gaps.is_empty(), "a genuinely idle receive must not turn into a recorded gap");
}

#[test]
fn a_brief_busy_stretch_right_after_an_observation_still_rearms() {
    // Busy before recv alone does not force-gap: a short stretch after a real observation
    // barely hides anything. Only silence past the stall allowance escalates to ForceGap.
    let outcome = classify_idle_transition(1210, 1230, 1200, 1235);
    match outcome {
        IdleTransition::Rearm { last_focus_at, next_poll_due } => {
            assert_eq!((last_focus_at, next_poll_due), (1210, 1260));
        }
        IdleTransition::ForceGap { .. } => panic!("expected Rearm for a fresh observation"),
    }
}

#[test]
fn an_unresolved_classification_is_unknown_and_gaps() {
    // A failed or unknown classification resolves to Unknown and gaps unconditionally, proven
    // through the production verdict() pipeline.
    let mut ledger = Ledger::default();
    ledger.push_check(0, FieldClass::Unknown);
    ledger.push_check(400, FieldClass::Unknown);
    let v = verdict(&ledger, 50, false).expect("a qualifying check exists");
    assert_eq!(v, Verdict::Gap);
    assert!(resolve_verdict(v, false, KeyId { vk: 0x41, scan: 0, extended: false, ctrl: false, alt: false, win: false }), "an unresolved classification must gap, never record as if it were confirmed text");
}

#[test]
fn a_nontext_field_keeps_plain_letter_keys() {
    let mut ledger = Ledger::default();
    ledger.push_check(0, FieldClass::NonText);
    ledger.push_check(400, FieldClass::NonText);
    let v = verdict(&ledger, 50, false).expect("a qualifying check exists");
    assert_eq!(v, Verdict::Allow);
    assert!(!resolve_verdict(v, false, KeyId { vk: 0x41, scan: 0, extended: false, ctrl: false, alt: false, win: false }), "a NonText field's plain typing must keep recording as before");
}

#[test]
fn a_password_field_drops_ctrl_c_too() {
    let mut ledger = Ledger::default();
    ledger.push_check(0, FieldClass::Password);
    ledger.push_check(400, FieldClass::Password);
    let v = verdict(&ledger, 50, false).expect("a qualifying check exists");
    assert_eq!(v, Verdict::Gap);
    assert!(resolve_verdict(v, false, KeyId { vk: 0x43, scan: 0, extended: false, ctrl: true, alt: false, win: false }), "shortcuts are blocked in password fields too, not just typed characters");
}

// keyOverlayShortcutsOnly applied through resolve_verdict: an absolute filter on top of
// the verdict, whatever field class produced the Allow, and never relaxing a password gap.

#[test]
fn shortcuts_only_drops_a_letter_under_every_allow_producing_field_class() {
    for class in [FieldClass::NonText, FieldClass::Text] {
        let mut ledger = Ledger::default();
        ledger.push_check(0, class);
        ledger.push_check(400, class);
        let v = verdict(&ledger, 50, false).expect("a qualifying check exists");
        assert_eq!(v, Verdict::Allow);
        assert!(
            resolve_verdict(v, true, KeyId { vk: 0x41, scan: 0x1E, extended: false, ctrl: false, alt: false, win: false }),
            "a plain letter must be dropped under shortcuts-only regardless of field class"
        );
    }
}

#[test]
fn shortcuts_only_keeps_ctrl_c_enter_and_f5_through_resolve_verdict() {
    const VK_F5: u32 = 0x74;
    assert!(!resolve_verdict(Verdict::Allow, true, KeyId { vk: 0x43, scan: 0, extended: false, ctrl: true, alt: false, win: false }), "Ctrl+C stays");
    assert!(!resolve_verdict(Verdict::Allow, true, KeyId { vk: VK_RETURN, scan: 0, extended: false, ctrl: false, alt: false, win: false }), "Enter stays");
    assert!(!resolve_verdict(Verdict::Allow, true, KeyId { vk: VK_F5, scan: 0, extended: false, ctrl: false, alt: false, win: false }), "F5 stays");
}

#[test]
fn shortcuts_only_never_relaxes_a_password_gap() {
    assert!(
        resolve_verdict(Verdict::Gap, true, KeyId { vk: 0x43, scan: 0, extended: false, ctrl: true, alt: false, win: false }),
        "a password verdict stays gapped no matter what the shortcuts-only filter would otherwise allow"
    );
}

#[test]
fn shortcuts_only_off_never_changes_the_base_verdict() {
    assert!(!resolve_verdict(Verdict::Allow, false, KeyId { vk: 0x41, scan: 0, extended: false, ctrl: false, alt: false, win: false }), "the setting off must not change existing behavior at all");
}

#[test]
fn shortcuts_only_flag_round_trips_through_json_like_settings_storage() {
    let mut flags = std::collections::HashMap::new();
    flags.insert("keyOverlayShortcutsOnly".to_string(), true);
    let json = serde_json::to_string(&flags).unwrap();
    let restored: std::collections::HashMap<String, bool> = serde_json::from_str(&json).unwrap();
    assert!(shortcuts_only(&restored));
    assert!(!shortcuts_only(&std::collections::HashMap::new()), "absent, default off");
}

#[test]
fn a_tab_key_down_counts_as_a_synthetic_arrival_that_gaps_a_key_with_no_uia_event_at_all() {
    // Tab into a password field, type, Tab out within 300ms, with no UI Automation event for
    // either move. The Tab-out key-down counts as an arrival at the hook's timestamp, so its
    // blind window still gaps the key.
    assert!(is_focus_moving_key(VK_TAB));
    assert!(is_focus_moving_key(VK_RETURN));
    assert!(is_focus_moving_key(VK_ESCAPE));
    assert!(!is_focus_moving_key(0x41)); // an ordinary letter key never counts
    let mut ledger = Ledger::default();
    ledger.push_check(0, FieldClass::NonText); // the field looked clean before any of this
    let key_t = 100;
    let tab_out_t = 150; // well within 300ms of the key
    ledger.push_arrival(tab_out_t); // what the hook-time synthetic arrival does
    ledger.push_check(700, FieldClass::NonText); // the consumer's own later recheck, also clean
    assert_eq!(verdict(&ledger, key_t, false), Some(Verdict::Gap), "the synthetic arrival's blind window must still gap the key");
}

#[test]
fn handler_registration_failure_gaps_every_key_regardless_of_checks() {
    let mut ledger = Ledger::default();
    ledger.push_check(0, FieldClass::NonText);
    ledger.push_check(400, FieldClass::NonText);
    assert_eq!(verdict(&ledger, 50, false), Some(Verdict::Allow), "before the failure, a clean qualifying check still records");
    ledger.gap_everything();
    assert_eq!(verdict(&ledger, 50, false), Some(Verdict::Gap), "once the handler failed to register, nothing gets recorded again");
    assert_eq!(verdict(&ledger, 1_000_000, false), Some(Verdict::Gap), "including any key far later, however clean its own checks look");
}

#[test]
fn pruning_drops_only_entries_no_pending_or_future_key_could_ever_need_again() {
    let mut ledger = Ledger::default();
    ledger.push_check(0, FieldClass::NonText); // ancient, long since resolved
    ledger.push_arrival(50); // ancient focus change, long since resolved
    ledger.push_check(50, FieldClass::Password);
    // One key already resolved by a qualifying check, one still waiting.
    let resolved_key = 5_000;
    ledger.push_check(resolved_key + SETTLE_MS, FieldClass::NonText);
    let pending_key = 5_200;
    let before_resolved = verdict(&ledger, resolved_key, false);
    let before_pending = verdict(&ledger, pending_key, false);
    let checks_before = ledger.checks.len();
    let arrivals_before = ledger.arrivals.len();

    // Prune to the oldest pending key minus GUARD_MS, as the consumer loop does.
    ledger.prune(pending_key.saturating_sub(GUARD_MS));

    assert!(ledger.checks.len() < checks_before, "the ancient entries must actually be gone");
    assert!(ledger.arrivals.len() < arrivals_before, "the ancient arrival must actually be gone");
    assert_eq!(verdict(&ledger, resolved_key, false), before_resolved, "pruning must never change an already-settled verdict");
    assert_eq!(verdict(&ledger, pending_key, false), before_pending, "pruning must never change a still-pending verdict either");
}

#[test]
fn join_bounded_returns_the_result_once_the_thread_actually_finishes() {
    let handle = thread::spawn(|| {
        thread::sleep(Duration::from_millis(20));
        42
    });
    assert_eq!(join_bounded(handle, Duration::from_millis(2_000)), Some(42));
}

#[test]
fn join_bounded_gives_up_and_detaches_a_thread_that_outlives_the_bound() {
    // A thread running well past the bound stands in for a consumer stuck in a hung UIA call;
    // join_bounded must return None quickly.
    let handle = thread::spawn(|| {
        thread::sleep(Duration::from_millis(500));
        "done"
    });
    let started = Instant::now();
    assert_eq!(join_bounded(handle, Duration::from_millis(50)), None);
    assert!(started.elapsed() < Duration::from_millis(500), "must give up at the bound, not wait for the thread");
}

#[test]
fn settle_and_poll_deadlines_are_never_starved_by_a_burst_of_ok_arrivals() {
    // Key-repeat bursts keep hitting the Ok(raw) arm, so a settle check or focus poll must not
    // depend on the Timeout arm: both are pure functions of absolute time.
    let front_t_ms = 0u64;
    let mut next_poll_due = FOCUS_POLL_MS;
    // Three arrivals 10ms apart, well under FOCUS_POLL_MS.
    for now in [10u64, 20, 30] {
        assert!(!settle_check_due(Some(front_t_ms), now), "not due yet at t={now}");
        assert!(!focus_poll_due(false, now, next_poll_due), "not due yet at t={now}");
    }
    // The settle deadline is reached even though every tick arrived through Ok.
    let settle_due_at = front_t_ms + SETTLE_MS;
    assert!(settle_check_due(Some(front_t_ms), settle_due_at), "must become due exactly at its own deadline");
    // Likewise the poll deadline, independently.
    assert!(focus_poll_due(false, next_poll_due, next_poll_due));
    next_poll_due += FOCUS_POLL_MS;
    assert!(!focus_poll_due(false, next_poll_due - 1, next_poll_due), "not due again until the next tick");
}

#[test]
fn recv_wait_targets_whichever_deadline_is_sooner_and_never_goes_negative() {
    // The settle deadline is sooner (front=100, settle at 400, poll at 1000).
    assert_eq!(recv_wait_ms(0, 100, 1_000), 400);
    // The poll deadline is sooner.
    assert_eq!(recv_wait_ms(0, 10_000, 50), 50);
    // Both deadlines already passed: an immediate wake, no underflow.
    assert_eq!(recv_wait_ms(10_000, 0, 0), 0);
}

#[test]
fn exceeding_the_ledger_hard_cap_fails_closed_and_drops_history() {
    let mut ledger = Ledger::default();
    // A clean check within the settle window, so any later gap comes from the cap, not a dirty
    // window.
    ledger.push_check(0, FieldClass::NonText);
    assert_eq!(verdict(&ledger, 0, false), None, "not yet, no qualifying check exists"); // sanity: still pure, unaffected by the flood below
    for i in 0..LEDGER_HARD_CAP {
        // Arrivals far enough apart that none lands in another's blind window.
        ledger.push_arrival((i as u64) * 10_000);
    }
    assert!(ledger.fail_closed, "the cap must have tripped fail_closed");
    assert!(ledger.checks.is_empty() && ledger.arrivals.is_empty(), "history must actually be dropped, not just capped");
    assert_eq!(verdict(&ledger, 0, false), Some(Verdict::Gap), "every verdict from here on must gap, regardless of any earlier clean check");
    assert_eq!(verdict(&ledger, 50_000_000, false), Some(Verdict::Gap), "including a key far outside every arrival's own window");
}
