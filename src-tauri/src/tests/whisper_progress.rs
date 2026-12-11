use crate::whisper_progress::{load_pct, Gate, LoadReporter, LoadStage};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const MS: Duration = Duration::from_millis(1);

#[test]
fn the_percent_grows_through_both_stages_and_stays_below_a_hundred() {
    let mut last = 0;
    for step in 0..=100 {
        let pct = load_pct(LoadStage::Verify, true, step as f64 / 100.0);
        assert!(pct >= last, "hashing went back at {step}");
        last = pct;
    }
    for step in 0..=100 {
        let pct = load_pct(LoadStage::Load, true, step as f64 / 100.0);
        assert!(pct >= last, "loading went back at {step}");
        assert!(pct < 100);
        last = pct;
    }
    // Without the hash stage the load takes the whole bar.
    assert!(load_pct(LoadStage::Load, false, 0.0) < 10);
    assert!(load_pct(LoadStage::Load, false, 1.0) > 90);
    assert!(load_pct(LoadStage::Load, false, 5.0) < 100, "an overshoot reached a hundred");
    assert_eq!(load_pct(LoadStage::Load, false, f64::NAN), load_pct(LoadStage::Load, false, 0.0));
}

#[test]
fn the_trial_pass_takes_the_last_share_of_the_bar_and_never_reaches_a_hundred() {
    let top_of_load = [true, false].map(|verified| load_pct(LoadStage::Load, verified, 1.0));
    let mut last = 0;
    for step in 0..=100 {
        let pct = load_pct(LoadStage::Warm, true, step as f64 / 100.0);
        assert!(pct >= last, "the trial pass went back at {step}");
        assert!(pct < 100);
        last = pct;
    }
    for top in top_of_load {
        assert!(load_pct(LoadStage::Warm, true, 0.0) > top, "the trial pass starts below the load stage's top");
    }
    assert!(load_pct(LoadStage::Warm, false, 50.0) < 100);
}

#[test]
fn the_bar_creeps_on_while_the_trial_pass_runs() {
    let seen: Arc<Mutex<Vec<(LoadStage, u8)>>> = Arc::default();
    let log = seen.clone();
    let r = LoadReporter::timed(move |stage, pct| log.lock().unwrap().push((stage, pct)), Duration::ZERO, Duration::ZERO);
    r.read_so_far(1000, 1000);
    for ms in [0, 200, 600, 1500, 4000] {
        r.warming(Duration::from_millis(ms));
    }
    r.finish();
    let seen = seen.lock().unwrap();
    let warm: Vec<u8> = seen.iter().filter(|e| e.0 == LoadStage::Warm).map(|e| e.1).collect();
    assert!(warm.len() >= 3, "the trial pass showed nothing: {seen:?}");
    assert!(warm.windows(2).all(|w| w[0] < w[1]), "no progress between steps: {warm:?}");
    assert!(warm.iter().all(|p| *p < 100));
    assert_eq!(seen.last(), Some(&(LoadStage::Load, 100)));
    assert!(seen.windows(2).all(|w| w[0].1 <= w[1].1), "the bar went back: {seen:?}");
}

#[test]
fn the_gate_waits_for_the_delay_and_never_goes_back() {
    let t0 = Instant::now();
    let mut gate = Gate::new(t0, 250 * MS, 100 * MS);
    assert_eq!(gate.accept(t0 + 10 * MS, LoadStage::Load, 20), None, "an event before the delay");
    assert_eq!(gate.accept(t0 + 300 * MS, LoadStage::Load, 10), Some(20), "the best value so far is reported, not the lower one");
    assert_eq!(gate.accept(t0 + 350 * MS, LoadStage::Load, 20), None, "no news");
    assert_eq!(gate.accept(t0 + 360 * MS, LoadStage::Load, 25), None, "inside the gap");
    assert_eq!(gate.accept(t0 + 420 * MS, LoadStage::Load, 25), Some(25));
    assert_eq!(gate.accept(t0 + 600 * MS, LoadStage::Verify, 25), Some(25), "a new stage is news");
}

#[test]
fn a_quick_load_shows_nothing_and_a_long_one_ends_with_a_hundred() {
    let seen: Arc<Mutex<Vec<(LoadStage, u8)>>> = Arc::default();
    let log = seen.clone();
    let quick = LoadReporter::new(move |stage, pct| log.lock().unwrap().push((stage, pct)));
    quick.read_so_far(50, 100);
    quick.finish();
    assert!(seen.lock().unwrap().is_empty(), "a warm start flickered");

    let log = seen.clone();
    let long = LoadReporter::timed(move |stage, pct| log.lock().unwrap().push((stage, pct)), Duration::ZERO, Duration::ZERO);
    long.hashed(50, 100);
    long.hashed(100, 100);
    long.read_so_far(500, 1000);
    long.finish();
    let seen = seen.lock().unwrap();
    assert_eq!(seen.first().map(|e| e.0), Some(LoadStage::Verify));
    assert_eq!(seen.last(), Some(&(LoadStage::Load, 100)));
    assert!(seen.windows(2).all(|w| w[0].1 <= w[1].1), "the bar went back: {seen:?}");
    // After the hash stage the load starts above the hash share.
    assert!(seen.iter().any(|e| e.0 == LoadStage::Load && e.1 >= 33 && e.1 < 100));
}

#[test]
fn the_window_listens_for_the_loading_event() {
    let src = include_str!("../../../ui/dictation.js");
    assert!(src.contains("\"voice-loading\""), "the window does not listen for the loading progress");
    let rs = include_str!("../whisper_engine.rs");
    assert!(rs.contains("\"voice-loading\""), "the session does not send the loading progress");
}
