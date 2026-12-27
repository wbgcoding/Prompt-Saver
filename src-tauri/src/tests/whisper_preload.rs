use crate::whisper_cmds::{VOICE_ENGINE_KEY, VOICE_ENGINE_WHISPER};
use crate::whisper_preload::{flag_changes_load, wanted, Slot, PRELOAD_KEY};
use crate::whisper_progress::LoadStage;
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

fn flags(pairs: &[(&str, bool)]) -> HashMap<String, bool> {
    pairs.iter().map(|(k, v)| (k.to_string(), *v)).collect()
}

#[test]
fn the_model_is_not_loaded_at_start_unless_asked() {
    assert!(!wanted(&HashMap::new(), VOICE_ENGINE_WHISPER), "ships off");
    assert!(!wanted(&flags(&[(PRELOAD_KEY, false)]), VOICE_ENGINE_WHISPER));
    assert!(wanted(&flags(&[(PRELOAD_KEY, true)]), VOICE_ENGINE_WHISPER));
}

#[test]
fn only_the_local_engine_with_dictation_on_is_loaded_at_start() {
    let on = flags(&[(PRELOAD_KEY, true)]);
    assert!(!wanted(&on, "windows"));
    assert!(!wanted(&on, ""));
    assert!(!wanted(&flags(&[(PRELOAD_KEY, true), ("voice", false)]), VOICE_ENGINE_WHISPER));
    assert_eq!(VOICE_ENGINE_KEY, "voiceEngine");
}

#[test]
fn the_switches_that_change_the_load_are_named() {
    assert!(flag_changes_load(PRELOAD_KEY));
    assert!(flag_changes_load("whisperGpu"));
    assert!(flag_changes_load("voice"));
    assert!(!flag_changes_load("voiceSounds"));
}

#[test]
fn only_one_background_load_runs_at_a_time() {
    let slot = Slot::new();
    let first = slot.begin().expect("free");
    assert!(slot.begin().is_none());
    assert!(slot.is_running());
    drop(first);
    assert!(!slot.is_running());
    assert!(slot.begin().is_some(), "free again after the load ended");
}

#[test]
fn a_click_without_a_background_load_does_not_wait() {
    let slot = Slot::new();
    let started = Instant::now();
    assert!(!slot.join(&mut |_, _| panic!("nothing to report"), &|| false));
    assert!(started.elapsed() < Duration::from_secs(1));
}

#[test]
fn a_click_joins_the_background_load_and_follows_its_progress() {
    let slot: &'static Slot = Box::leak(Box::new(Slot::new()));
    let started = slot.begin().unwrap();
    let run = started.run();
    run.report(LoadStage::Load, 42);
    let finished = Arc::new(AtomicBool::new(false));
    let flag = finished.clone();
    let finisher = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(250));
        run.report(LoadStage::Warm, 97);
        std::thread::sleep(Duration::from_millis(150));
        flag.store(true, Ordering::SeqCst);
        drop(started);
    });
    let mut seen = Vec::new();
    let waited = slot.join(&mut |stage, pct| seen.push((stage, pct)), &|| false);
    assert!(waited, "the click waited for the load to end");
    assert!(finished.load(Ordering::SeqCst), "and only came back after it");
    assert_eq!(seen.first(), Some(&(LoadStage::Load, 42)));
    assert!(seen.contains(&(LoadStage::Warm, 97)), "{seen:?}");
    finisher.join().unwrap();
}

#[test]
fn a_click_marks_the_background_load_as_urgent() {
    let slot = Slot::new();
    let held = slot.begin().unwrap();
    let run = held.run();
    assert!(!run.is_urgent(), "a load nobody waits for stays in the background");
    slot.join(&mut |_, _| {}, &|| true);
    assert!(run.is_urgent());
}

#[cfg(windows)]
fn this_thread_priority() -> i32 {
    use windows::Win32::System::Threading::{GetCurrentThread, GetThreadPriority};
    // SAFETY: the pseudo handle of the calling thread needs no closing.
    unsafe { GetThreadPriority(GetCurrentThread()) }
}

#[cfg(windows)]
#[test]
fn a_click_lifts_the_loading_thread_to_normal_priority() {
    use windows::Win32::System::Threading::{THREAD_PRIORITY_LOWEST, THREAD_PRIORITY_NORMAL};
    let slot: &'static Slot = Box::leak(Box::new(Slot::new()));
    let held = slot.begin().unwrap();
    let run = held.run();
    let (low_tx, low_rx) = std::sync::mpsc::channel();
    let (go_tx, go_rx) = std::sync::mpsc::channel::<()>();
    let loader = std::thread::spawn(move || {
        run.lower_this_thread();
        low_tx.send(this_thread_priority()).unwrap();
        let _ = go_rx.recv();
        this_thread_priority()
    });
    assert_eq!(low_rx.recv_timeout(Duration::from_secs(10)).unwrap(), THREAD_PRIORITY_LOWEST.0);
    slot.join(&mut |_, _| {}, &|| true);
    go_tx.send(()).unwrap();
    assert_eq!(loader.join().unwrap(), THREAD_PRIORITY_NORMAL.0);
}

#[cfg(windows)]
#[test]
fn a_thread_that_starts_after_the_click_is_not_lowered() {
    use windows::Win32::System::Threading::THREAD_PRIORITY_NORMAL;
    let slot = Slot::new();
    let held = slot.begin().unwrap();
    let run = held.run();
    slot.join(&mut |_, _| {}, &|| true);
    let priority = std::thread::spawn(move || {
        run.lower_this_thread();
        this_thread_priority()
    });
    assert_eq!(priority.join().unwrap(), THREAD_PRIORITY_NORMAL.0);
}

#[test]
fn a_click_that_is_given_up_stops_waiting() {
    let slot = Slot::new();
    let _held = slot.begin().unwrap();
    let give_up = AtomicBool::new(false);
    let mut calls = 0;
    let waited = slot.join(
        &mut |_, _| {
            calls += 1;
            if calls == 3 {
                give_up.store(true, Ordering::SeqCst);
            }
        },
        &|| give_up.load(Ordering::SeqCst),
    );
    assert!(!waited);
}

#[test]
fn waiting_for_an_idle_slot_returns_at_once_and_for_a_busy_one_at_the_timeout() {
    let slot = Slot::new();
    assert!(slot.wait_idle(Duration::from_secs(5)));
    let held = slot.begin().unwrap();
    assert!(!slot.wait_idle(Duration::from_millis(50)));
    drop(held);
    assert!(slot.wait_idle(Duration::from_secs(5)));
}
