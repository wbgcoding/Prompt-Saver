use super::*;
use crate::whisper_engine::{spawn_sweeper, ModelCache};
use crate::whisper_keep::{keep_of, KeepClock, KEEP_KEY};
use crate::whisper_pool::WorkerPool;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

fn settings_with(minutes: Option<f64>) -> Settings {
    let mut s = Settings::default();
    if let Some(m) = minutes {
        s.ui_values.insert(KEEP_KEY.to_string(), m);
    }
    s
}

#[test]
fn the_keep_time_defaults_to_an_hour() {
    assert_eq!(keep_of(&settings_with(None)), Duration::from_secs(60 * 60));
}

#[test]
fn the_keep_time_is_read_from_the_settings_in_minutes() {
    assert_eq!(keep_of(&settings_with(Some(5.0))), Duration::from_secs(5 * 60));
    assert_eq!(keep_of(&settings_with(Some(480.0))), Duration::from_secs(480 * 60));
}

#[test]
fn a_keep_time_outside_the_range_is_held_to_it() {
    assert_eq!(keep_of(&settings_with(Some(0.0))), Duration::from_secs(60));
    assert_eq!(keep_of(&settings_with(Some(100_000.0))), Duration::from_secs(480 * 60));
    assert_eq!(keep_of(&settings_with(Some(f64::NAN))), Duration::from_secs(60 * 60));
}

#[test]
fn a_changed_keep_time_wakes_the_timers_and_an_unchanged_one_does_not() {
    let clock = KeepClock::new(Duration::from_secs(10));
    let seen = clock.generation();
    assert!(!clock.set(Duration::from_secs(10)), "the same time changes nothing");
    assert_eq!(clock.generation(), seen);
    assert!(clock.set(Duration::from_secs(20)));
    assert_ne!(clock.generation(), seen);
    assert_eq!(clock.keep(), Duration::from_secs(20));
    // A timer that read the counter before the change does not sleep at all.
    let started = Instant::now();
    clock.nap(Duration::from_secs(30), seen);
    assert!(started.elapsed() < Duration::from_secs(5));
}

#[test]
fn a_timer_that_is_already_waiting_follows_a_shorter_keep_time() {
    let cache: &'static ModelCache<u32> = Box::leak(Box::new(ModelCache::new()));
    let clock: &'static KeepClock = Box::leak(Box::new(KeepClock::new(Duration::from_secs(3600))));
    cache.acquire("base", None, || Ok(1)).unwrap();
    assert!(cache.release(Instant::now()));
    spawn_sweeper(cache, clock);
    std::thread::sleep(Duration::from_millis(100));
    assert!(cache.is_loaded(), "an hour has not passed");
    clock.set(Duration::from_millis(50));
    let until = Instant::now() + Duration::from_secs(5);
    while cache.is_loaded() && Instant::now() < until {
        std::thread::sleep(Duration::from_millis(10));
    }
    assert!(!cache.is_loaded(), "the new time counts for a model that was already waiting");
}

#[test]
fn a_pooled_worker_follows_a_longer_keep_time() {
    struct Fake(Arc<AtomicUsize>);
    impl Drop for Fake {
        fn drop(&mut self) {
            self.0.fetch_add(1, Ordering::SeqCst);
        }
    }
    let pool: &'static WorkerPool<&'static str, Fake> = Box::leak(Box::new(WorkerPool::new()));
    let clock: &'static KeepClock = Box::leak(Box::new(KeepClock::new(Duration::from_millis(150))));
    let gone = Arc::new(AtomicUsize::new(0));
    assert!(pool.put("m", Fake(gone.clone()), Instant::now()));
    pool.spawn_sweeper(clock);
    clock.set(Duration::from_secs(3600));
    std::thread::sleep(Duration::from_millis(500));
    assert_eq!(gone.load(Ordering::SeqCst), 0, "the longer time keeps the worker past the old one");
    assert_eq!(pool.held_key(), Some("m"));
    clock.set(Duration::from_millis(50));
    let until = Instant::now() + Duration::from_secs(5);
    while gone.load(Ordering::SeqCst) == 0 && Instant::now() < until {
        std::thread::sleep(Duration::from_millis(10));
    }
    assert_eq!(gone.load(Ordering::SeqCst), 1);
}

#[test]
fn freeing_the_model_leaves_the_waiting_timer_the_only_one() {
    let cache: ModelCache<u32> = ModelCache::new();
    cache.acquire("base", None, || Ok(1)).unwrap();
    assert!(cache.release(Instant::now()), "the first release starts the timer");
    cache.clear();
    cache.acquire("base", None, || Ok(2)).unwrap();
    assert!(!cache.release(Instant::now()), "a second timer would be started beside the first");
}
