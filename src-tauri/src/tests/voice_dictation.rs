use super::*;

// ---- Voice dictation ----

#[cfg(windows)]
#[test]
fn voice_pick_lang_auto_without_any_installed_pack_fails() {
    let err = voice::pick_lang("auto", true, &[], None).unwrap_err();
    assert_eq!(err, "voice-no-language");
}

#[cfg(windows)]
#[test]
fn voice_pick_lang_auto_prefers_the_installed_system_language() {
    let installed = vec!["de-DE".to_string(), "en-US".to_string()];
    assert_eq!(voice::pick_lang("auto", true, &installed, Some("en-US")).unwrap(), "en-US");
    // System language has no pack installed -> falls back to whatever IS there.
    assert_eq!(voice::pick_lang("auto", true, &installed, Some("fr-FR")).unwrap(), "de-DE");
}

#[cfg(windows)]
#[test]
fn voice_pick_lang_unknown_tag_falls_back_when_auto_pick_is_on() {
    let installed = vec!["de-DE".to_string()];
    assert_eq!(voice::pick_lang("fr-FR", true, &installed, None).unwrap(), "de-DE");
}

#[cfg(windows)]
#[test]
fn voice_pick_lang_unknown_tag_fails_when_auto_pick_is_off() {
    let installed = vec!["de-DE".to_string()];
    let err = voice::pick_lang("fr-FR", false, &installed, None).unwrap_err();
    assert_eq!(err, "voice-no-language");
}

#[cfg(windows)]
#[test]
fn voice_pick_lang_an_installed_explicit_tag_is_used_as_is() {
    let installed = vec!["de-DE".to_string(), "en-US".to_string()];
    assert_eq!(voice::pick_lang("en-US", false, &installed, None).unwrap(), "en-US");
}

#[cfg(windows)]
#[test]
fn voice_hresult_table_maps_every_measured_code() {
    assert_eq!(voice::error_key_for_hresult(0x800455BCu32 as i32), "voice-no-language");
    assert_eq!(voice::error_key_for_hresult(0x80070005u32 as i32), "voice-denied");
    assert_eq!(voice::error_key_for_hresult(0x80045509u32 as i32), "voice-privacy-off");
    assert_eq!(voice::error_key_for_hresult(0x80004005u32 as i32), "voice-failed"); // any other HRESULT
}

#[cfg(windows)]
#[test]
fn voice_stop_reason_table() {
    // Windows' own AutoStopSilenceTimeout: always "silence", regardless of
    // what (if anything) we had requested.
    assert_eq!(voice::stop_reason(7, None), "silence");
    assert_eq!(voice::stop_reason(7, Some("max")), "silence");
    // Success (0): whatever we asked for, defaulting to "manual".
    assert_eq!(voice::stop_reason(0, None), "manual");
    assert_eq!(voice::stop_reason(0, Some("max")), "max");
    assert_eq!(voice::stop_reason(0, Some("shutdown")), "shutdown");
    // Anything else is a genuine failure.
    assert_eq!(voice::stop_reason(1, None), "error");
    assert_eq!(voice::stop_reason(-1, None), "error");
}

#[cfg(windows)]
#[test]
fn voice_compile_status_maps_to_a_key_or_lets_the_session_start() {
    assert_eq!(voice::compile_error_key(0), None);
    assert_eq!(voice::compile_error_key(1), Some("voice-no-topic"));
    assert_eq!(voice::compile_error_key(9), Some("voice-network"));
    // Every other status (grammar failures, unknown, timeout, mic) is a plain failure.
    for status in [2, 3, 4, 5, 6, 7, 8, 10, -1] {
        assert_eq!(voice::compile_error_key(status), Some("voice-failed"), "status {status}");
    }
}

#[cfg(windows)]
#[test]
fn voice_completed_status_maps_to_a_key_for_every_status() {
    // Normal ends: success and the Windows silence timeout carry no error.
    assert_eq!(voice::completed_error_key(0), None);
    assert_eq!(voice::completed_error_key(7), None);
    assert_eq!(voice::completed_error_key(9), Some("voice-network"));
    assert_eq!(voice::completed_error_key(10), Some("voice-mic"));
    assert_eq!(voice::completed_error_key(4), Some("voice-audio"));
    // Every other status (1, 2, 3, 5, 6, 8, unreadable) is the generic failure.
    for status in [1, 2, 3, 5, 6, 8, -1] {
        assert_eq!(voice::completed_error_key(status), Some("voice-failed"), "status {status}");
    }
}

#[cfg(windows)]
#[test]
fn voice_silence_without_a_hypothesis_yields_nothing_heard() {
    // Windows' timeout (status 7 -> "silence") and the watchdog self-stop (status 0, requested
    // "silence") both count.
    assert_eq!(voice::end_error_key(7, voice::stop_reason(7, None), false), Some("voice-nothing-heard"));
    assert_eq!(voice::end_error_key(0, voice::stop_reason(0, Some("silence")), false), Some("voice-nothing-heard"));
    // Something was heard: silence is the ordinary auto-stop.
    assert_eq!(voice::end_error_key(7, "silence", true), None);
    assert_eq!(voice::end_error_key(0, "silence", true), None);
    // Other reasons never complain about silence.
    for reason in ["manual", "max", "shutdown"] {
        assert_eq!(voice::end_error_key(0, reason, false), None, "{reason}");
    }
    // A failure status wins over the silence rule.
    assert_eq!(voice::end_error_key(9, "error", false), Some("voice-network"));
    assert_eq!(voice::end_error_key(10, "error", true), Some("voice-mic"));
}

#[cfg(windows)]
#[test]
fn voice_session_summary_has_codes_and_counts_only() {
    let line = voice::session_summary(Some(7), "silence", 12, 0, 0, &[0, 1, 2], &[2]);
    assert_eq!(
        line,
        "voice: session ended status=7 reason=silence secs=12 hypotheses=0 results=0 states=[0, 1, 2] quality_problems=[2]"
    );
    assert!(voice::session_summary(None, "error", 0, 0, 0, &[], &[]).contains("status=none"));
}

#[cfg(windows)]
#[test]
fn voice_error_event_carries_the_mic_name() {
    let ev = VoiceErrorEvent { id: 1, token: 2, code: "voice-nothing-heard".into(), mic: Some("Mic (USB)".into()) };
    let json = serde_json::to_value(&ev).unwrap();
    assert_eq!(json["mic"], "Mic (USB)");
    let none = serde_json::to_value(VoiceErrorEvent { id: 1, token: 2, code: "voice-failed".into(), mic: None }).unwrap();
    assert!(none["mic"].is_null());
}

#[cfg(windows)]
#[test]
fn voice_should_stop_silence_window_and_zero_means_off() {
    use std::time::Duration;
    // Idle past the silence window, well under the hard cap -> "silence".
    assert_eq!(voice::should_stop(Duration::from_secs(6), Duration::from_secs(10), 5, 300), Some("silence"));
    // Not idle long enough yet.
    assert_eq!(voice::should_stop(Duration::from_secs(2), Duration::from_secs(10), 5, 300), None);
    // auto_stop_sec == 0 -> the idle check never fires, no matter how idle.
    assert_eq!(voice::should_stop(Duration::from_secs(999), Duration::from_secs(10), 0, 300), None);
}

#[cfg(windows)]
#[test]
fn voice_should_stop_hard_cap_always_wins() {
    use std::time::Duration;
    // Elapsed has reached max_sec even though nothing was idle at all ->
    // "max", not "silence" and not None.
    assert_eq!(voice::should_stop(Duration::from_secs(0), Duration::from_secs(300), 5, 300), Some("max"));
    // The cap wins even when voiceAutoStop (auto_stop_sec) is off.
    assert_eq!(voice::should_stop(Duration::from_secs(0), Duration::from_secs(300), 0, 300), Some("max"));
}

#[cfg(windows)]
#[test]
fn voice_clamp_durations_enforces_the_real_ranges() {
    // The UI sliders go to 60 min and a 10 min pause, but the backend is the
    // real limit: a value above the slider's own max must still be cut down.
    assert_eq!(voice::clamp_durations(3600, 600), (3600, 600)); // exactly at the ceilings
    assert_eq!(voice::clamp_durations(7200, 999), (3600, 600)); // above them -> clamped
    assert_eq!(voice::clamp_durations(0, 0), (60, 0)); // below the floor -> min 60s/1min
}

#[test]
fn voice_should_send_stop_skips_a_session_that_already_ended_itself() {
    assert!(!should_send_stop(None, 5, true));
    assert!(!should_send_stop(Some(5), 5, true));
}

#[test]
fn voice_should_send_stop_targets_the_right_running_session() {
    assert!(should_send_stop(None, 5, false));
    assert!(should_send_stop(Some(5), 5, false));
    assert!(!should_send_stop(Some(3), 5, false)); // a stale/foreign id never stops the live session
}

#[test]
fn voice_text_event_serialises_with_its_token() {
    let json = serde_json::to_string(&VoiceTextEvent { id: 1, token: 42, text: "hi".into() }).unwrap();
    assert!(json.contains("\"token\":42"));
}

#[test]
fn a_shutdown_during_voice_prepare_cancels_the_pending_start() {
    use std::sync::atomic::{AtomicBool, Ordering};
    let (claiming, cancel) = (AtomicBool::new(true), AtomicBool::new(false));
    voice_cmds::mark_pending_start_cancelled(&claiming, &cancel);
    assert!(cancel.load(Ordering::SeqCst), "a start that is still preparing must be cancelled");
    let (idle, cancel) = (AtomicBool::new(false), AtomicBool::new(false));
    voice_cmds::mark_pending_start_cancelled(&idle, &cancel);
    assert!(!cancel.load(Ordering::SeqCst), "no pending start, nothing to cancel");
}

#[test]
fn ending_dictation_signals_the_live_session_and_a_start_still_preparing() {
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::{Arc, Mutex};
    for ended in [false, true] {
        let (stop, rx) = std::sync::mpsc::channel();
        let handle = VoiceHandle { id: 1, stop, ended: Arc::new(AtomicBool::new(ended)) };
        let state = VoiceState(Mutex::new(Some(handle)), AtomicBool::new(false), AtomicBool::new(false));
        voice_cmds::end_voice(&state, "manual");
        assert_eq!(rx.try_recv().ok(), (!ended).then_some("manual"));
    }
    let state = VoiceState(Mutex::new(None), AtomicBool::new(true), AtomicBool::new(false));
    voice_cmds::end_voice(&state, "manual");
    assert!(state.2.load(Ordering::SeqCst), "a start that is still preparing must be cancelled");
    // The switch itself needs an app handle, so its wiring is read from the source.
    let src = include_str!("../settings_cmds.rs").replace("\r\n", "\n");
    let body = &src[src.find("pub(crate) fn apply_flag_effects(").unwrap()..];
    let body = &body[..body.find("\n}\n").unwrap()];
    assert!(body.contains("key == \"voice\"") && body.contains("end_voice("), "switching dictation off ends the session");
}

// Structural (the start needs an app handle and a microphone): voice_shutdown sets the cancel flag
// while holding the handle slot, so the start has to read the flag, spawn the session and store
// the handle under one hold of that same slot. A check outside it leaves a window in which the
// flag is set after the check and never read, and the microphone session runs with the window hidden.
#[test]
fn the_voice_start_checks_cancel_and_stores_its_handle_under_one_lock() {
    let src = include_str!("../voice_cmds.rs").replace("\r\n", "\n");
    // Both engines start through launch_session, which owns the one hold of the slot.
    let at = src.find("fn launch_session(").unwrap();
    let body = &src[at..];
    let body = &body[..body.find("\n}\n").unwrap()];
    let slot = body.find("let mut slot = vstate.0.lock()").expect("the slot is taken before the check");
    let cancel = body.find("vstate.2.swap(false").expect("cancel flag is read");
    let spawn = body.find(".spawn(run)").expect("session spawn");
    let store = body.find("*slot = Some(VoiceHandle").expect("handle stored through the held slot");
    assert!(slot < cancel && cancel < spawn && spawn < store, "check, spawn and store under the one guard");
    assert_eq!(body.matches("vstate.0.lock()").count(), 1, "no second, separate lock for the handle");
    // The tray tooltip call blocks on the main thread, whose window-close handler takes this slot:
    // calling it with the slot held deadlocks a hide during start.
    let held = &body[slot..];
    for (i, _) in held.match_indices("set_tray_recording(") {
        assert!(held[..i].trim_end().ends_with("drop(slot);"), "tray tooltip set while the voice slot is held");
    }
    assert!(body[..slot].contains("set_tray_recording(app, true)"), "recording tooltip set before the slot");
    // No start path takes the slot on its own, and each engine goes through the launcher.
    let start = src.find("pub(crate) async fn voice_start").unwrap();
    let ws = src.find("fn start_whisper(").unwrap();
    let rest = [&src[start..], &src[ws..]].map(|t| t[..t.find("\n}\n").unwrap()].to_string()).concat();
    assert_eq!(rest.matches("VoiceHandle {").count(), 0, "a start path stores the handle outside launch_session");
    assert_eq!(rest.matches("launch_session(").count(), 2, "both engines launch through launch_session");
}

#[test]
fn a_hypothesis_always_counts_as_speech_even_without_partial_text() {
    let src = include_str!("../voice.rs").replace("\r\n", "\n");
    let at = src.find(".HypothesisGenerated(").expect("the hypothesis handler is always registered");
    let before = &src[..at];
    assert!(!before.trim_end().ends_with("if interim {"), "registration must not depend on the partial-text flag");
    let body = &src[at..at + 700];
    let touch = body.find("= Instant::now()").expect("the idle clock is touched");
    let gate = body.find("if interim {").expect("only the emit is gated");
    assert!(touch < gate);
}

#[cfg(windows)]
#[test]
fn a_panic_on_the_speech_thread_ends_the_session_as_failed() {
    assert_eq!(voice::run_guarded(|| panic!("session panic")), Err("voice-failed"));
    assert_eq!(voice::run_guarded(|| Err("voice-mic")), Err("voice-mic"));
    assert_eq!(voice::run_guarded(|| Ok(())), Ok(()));
    assert!(include_str!("../voice.rs").contains("run_guarded(run)"), "the session thread runs unguarded");
}

#[test]
fn voice_session_start_line_logs_mic_presence_never_the_name() {
    let line = voice::session_start_line("en-US", 6, 120, true, Some("Alex's AirPods"), None);
    assert!(line.contains("mic_console=yes"), "{line}");
    assert!(line.contains("mic_communications=no"), "{line}");
    assert!(!line.contains("Alex") && !line.contains("AirPods"), "{line}");
    let none = voice::session_start_line("de-DE", 0, 30, false, None, None);
    assert!(none.contains("mic_console=no") && none.contains("mic_communications=no"), "{none}");
    assert!(none.starts_with("session start lang=de-DE auto_stop_sec=0 max_sec=30 interim=false"), "{none}");
}
