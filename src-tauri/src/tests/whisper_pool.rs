use crate::whisper_engine::Sweep;
use crate::whisper_pool::WorkerPool;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use crate::whisper_keep::KeepClock;
use std::time::{Duration, Instant};

// A stand-in worker: counts how many of its kind were dropped (a dropped worker is a killed one).
struct Fake(Arc<AtomicUsize>);

impl Drop for Fake {
    fn drop(&mut self) {
        self.0.fetch_add(1, Ordering::SeqCst);
    }
}

fn fake(freed: &Arc<AtomicUsize>) -> Fake {
    Fake(freed.clone())
}

fn freed(counter: &Arc<AtomicUsize>) -> usize {
    counter.load(Ordering::SeqCst)
}

#[test]
fn a_pooled_worker_serves_the_next_session_of_the_same_model() {
    let pool: WorkerPool<&str, Fake> = WorkerPool::new();
    let gone = Arc::new(AtomicUsize::new(0));
    assert!(pool.put("turbo", fake(&gone), Instant::now()));
    assert_eq!(pool.held_key(), Some("turbo"));
    let worker = pool.take(&"turbo");
    assert!(worker.is_some(), "the same model must reuse the loaded worker");
    assert_eq!(freed(&gone), 0, "taking it out must not kill it");
    assert_eq!(pool.held_key(), None);
    assert!(pool.take(&"turbo").is_none(), "one worker serves one session at a time");
}

#[test]
fn a_worker_built_for_another_model_is_not_handed_out() {
    let pool: WorkerPool<&str, Fake> = WorkerPool::new();
    let gone = Arc::new(AtomicUsize::new(0));
    pool.put("turbo", fake(&gone), Instant::now());
    assert!(pool.take(&"large").is_none());
    assert_eq!(pool.held_key(), Some("turbo"), "a miss leaves the idle worker alone");
    assert_eq!(freed(&gone), 0);
}

#[test]
fn a_new_idle_worker_replaces_and_frees_the_old_one() {
    let pool: WorkerPool<&str, Fake> = WorkerPool::new();
    let gone = Arc::new(AtomicUsize::new(0));
    let t = Instant::now();
    assert!(pool.put("a", fake(&gone), t), "the first put asks for a release timer");
    assert!(!pool.put("b", fake(&gone), t), "a second one rides on the running timer");
    assert_eq!(freed(&gone), 1, "only one worker is ever kept");
    assert_eq!(pool.held_key(), Some("b"));
}

#[test]
fn the_idle_worker_is_freed_after_the_keep_time_and_not_before() {
    let pool: WorkerPool<&str, Fake> = WorkerPool::new();
    let gone = Arc::new(AtomicUsize::new(0));
    let keep = Duration::from_secs(300);
    let t0 = Instant::now();
    pool.put("m", fake(&gone), t0);
    match pool.sweep(t0 + Duration::from_secs(100), keep) {
        Sweep::Wait(d) => assert_eq!(d, Duration::from_secs(200)),
        Sweep::Done => panic!("freed too early"),
    }
    assert_eq!(freed(&gone), 0);
    assert!(matches!(pool.sweep(t0 + keep, keep), Sweep::Done));
    assert_eq!(freed(&gone), 1, "the worker goes once it has been idle for the keep time");
    assert_eq!(pool.held_key(), None);
    // The timer has ended, so the next idle worker asks for a new one.
    assert!(pool.put("m", fake(&gone), t0 + keep));
}

#[test]
fn a_timer_that_finds_the_pool_empty_ends() {
    let pool: WorkerPool<&str, Fake> = WorkerPool::new();
    let gone = Arc::new(AtomicUsize::new(0));
    let t0 = Instant::now();
    pool.put("m", fake(&gone), t0);
    let _taken = pool.take(&"m");
    assert!(matches!(pool.sweep(t0 + Duration::from_secs(1), Duration::from_secs(300)), Sweep::Done));
    assert!(pool.put("m", fake(&gone), t0), "a later worker starts a fresh timer");
}

#[test]
fn removing_frees_only_a_worker_that_matches() {
    let pool: WorkerPool<&str, Fake> = WorkerPool::new();
    let gone = Arc::new(AtomicUsize::new(0));
    pool.put("turbo", fake(&gone), Instant::now());
    assert!(!pool.remove_if(|k| *k == "large"));
    assert_eq!(freed(&gone), 0);
    assert!(pool.remove_if(|k| *k == "turbo"), "a delete or a model change frees the worker");
    assert_eq!(freed(&gone), 1);
    assert_eq!(pool.held_key(), None);
    assert!(!pool.remove_if(|_| true), "nothing left to free");
}

#[test]
fn the_release_timer_really_frees_an_idle_worker() {
    let pool: &'static WorkerPool<&'static str, Fake> = Box::leak(Box::new(WorkerPool::new()));
    let gone = Arc::new(AtomicUsize::new(0));
    assert!(pool.put("m", fake(&gone), Instant::now()));
    pool.spawn_sweeper(Box::leak(Box::new(KeepClock::new(Duration::from_millis(60)))));
    let until = Instant::now() + Duration::from_secs(5);
    while freed(&gone) == 0 && Instant::now() < until {
        std::thread::sleep(Duration::from_millis(10));
    }
    assert_eq!(freed(&gone), 1);
    assert_eq!(pool.held_key(), None);
}

#[test]
fn a_worker_that_is_no_longer_wanted_is_freed_instead_of_kept() {
    let pool: WorkerPool<&str, Fake> = WorkerPool::new();
    let gone = Arc::new(AtomicUsize::new(0));
    assert!(!pool.put_while("m", fake(&gone), Instant::now(), || false), "nothing kept, so no timer");
    assert_eq!(freed(&gone), 1, "an unwanted worker goes at once");
    assert_eq!(pool.held_key(), None);
    assert!(pool.put_while("m", fake(&gone), Instant::now(), || true), "a wanted one is kept like put");
    assert_eq!(freed(&gone), 1);
    assert_eq!(pool.held_key(), Some("m"));
}
