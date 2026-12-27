use super::*;
use super::timer_common::*;

#[test]
fn every_registered_job_fires_in_due_order() {
    let log: Arc<Mutex<Vec<&'static str>>> = Arc::new(Mutex::new(Vec::new()));
    let s = Scheduler::start();
    // Deliberately registered out of order: the due time decides, not the
    // order they arrived in. Each job owns its own thread, so nothing bounds
    // how far apart two due times must be to survive real OS scheduling
    // jitter under load; wide gaps keep this a scheduling-order test rather
    // than a thread-wakeup-latency test. The full suite runs many tests
    // concurrently, so the gaps are wide (600ms) rather than the original
    // 150ms: a 150ms gap measurably flaked under that contention.
    for (name, delay_ms) in [("third", 1800u64), ("first", 600), ("second", 1200)] {
        let log = log.clone();
        s.register_periodic(name, Duration::from_millis(delay_ms), NEVER_AGAIN, move || {
            log.lock().unwrap_or_else(|e| e.into_inner()).push(name);
        });
    }
    let done = wait_until(
        || log.lock().unwrap_or_else(|e| e.into_inner()).len() == 3,
        Duration::from_secs(5),
    );
    let fired = log.lock().unwrap_or_else(|e| e.into_inner()).clone();
    assert!(done, "only {fired:?} fired");
    assert_eq!(fired, vec!["first", "second", "third"]);
}

#[test]
fn a_shortened_interval_wakes_the_thread_early() {
    let hits = Arc::new(AtomicU64::new(0));
    let s = Scheduler::start();
    {
        let hits = hits.clone();
        s.register_periodic("slow", NEVER_AGAIN, NEVER_AGAIN, move || {
            hits.fetch_add(1, Ordering::SeqCst);
        });
    }
    s.retime("slow", Duration::from_millis(10));
    assert!(
        wait_until(|| hits.load(Ordering::SeqCst) >= 1, Duration::from_secs(5)),
        "the job was still serving out its old wait"
    );
}

#[test]
fn a_retime_sent_while_the_predecessor_still_runs_is_kept() {
    let s = Scheduler::start();
    let started = Arc::new(AtomicBool::new(false));
    let release = Arc::new(AtomicBool::new(false));
    {
        let (started, release) = (started.clone(), release.clone());
        s.register_periodic("busy", Duration::ZERO, NEVER_AGAIN, move || {
            started.store(true, Ordering::SeqCst);
            let deadline = Instant::now() + Duration::from_secs(5);
            while !release.load(Ordering::SeqCst) && Instant::now() < deadline {
                std::thread::sleep(Duration::from_millis(2));
            }
        });
    }
    assert!(wait_until(|| started.load(Ordering::SeqCst), Duration::from_secs(5)), "first job never ran");
    let hits = Arc::new(AtomicU64::new(0));
    {
        let hits = hits.clone();
        s.register_periodic("busy", Duration::ZERO, NEVER_AGAIN, move || {
            hits.fetch_add(1, Ordering::SeqCst);
        });
    }
    // The replacement is still waiting for the old run to finish when this arrives.
    s.retime("busy", Duration::from_millis(10));
    release.store(true, Ordering::SeqCst);
    assert!(
        wait_until(|| hits.load(Ordering::SeqCst) >= 2, Duration::from_secs(5)),
        "the new interval was dropped while waiting for the predecessor"
    );
}

#[test]
fn shutdown_stops_the_thread_promptly() {
    let s = Scheduler::start();
    s.register_periodic("parked", NEVER_AGAIN, NEVER_AGAIN, || {});
    // Let it actually reach the long wait before asking it to leave.
    std::thread::sleep(Duration::from_millis(20));
    let started = Instant::now();
    // Generous relative to the 2ms poll interval: this only proves shutdown
    // does not hang forever, not a tight production latency bound, so it must
    // not flake when many other tests are contending for CPU at the same time.
    let stopped = s.shutdown(Duration::from_millis(500));
    let took = started.elapsed();
    assert!(stopped, "the timer thread was still running after {took:?}");
    assert!(took < Duration::from_millis(500), "shutdown took {took:?}");
}

#[test]
fn a_child_in_the_job_dies_when_the_job_handle_closes() {
    let job = KillOnCloseJob::new().expect("a job object");
    let mut child = spawn_in_job(&mut long_child(), Some(&job)).unwrap();
    assert!(child.try_wait().unwrap().is_none(), "the child is running");
    drop(job);
    let died = exits_within(&mut child, 10_000);
    let _ = child.kill();
    assert!(died, "closing the job must end the child");
}

#[test]
fn a_child_outside_any_job_survives_the_same_drop() {
    let job = KillOnCloseJob::new().expect("a job object");
    let mut child = spawn_in_job(&mut long_child(), None).unwrap();
    drop(job);
    let died = exits_within(&mut child, 600);
    let _ = child.kill();
    let _ = child.wait();
    assert!(!died, "without the job nothing ends the child");
}

#[test]
fn a_cancel_stops_an_ffmpeg_that_prints_nothing() {
    let dir = std::env::temp_dir().join(format!("{}-test-silent-ffmpeg-{}", brand::SLUG, std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    let stub = silent_stub(&dir);
    let cancel = std::sync::Arc::new(AtomicBool::new(false));
    let flipper = {
        let cancel = cancel.clone();
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(200));
            cancel.store(true, Ordering::SeqCst);
        })
    };
    let started = std::time::Instant::now();
    let result = run_ffmpeg_to_staged(
        &stub,
        &dir.join("in.mp4"),
        &dir.join("out.mp4"),
        &[],
        &[],
        || cancel.load(Ordering::SeqCst),
        |_| {},
    );
    let took = started.elapsed();
    flipper.join().unwrap();
    assert_eq!(result.unwrap_err(), "cancelled");
    // Far below the stub's 30 s of silence, with room for a loaded machine's spawn time.
    assert!(took < Duration::from_secs(10), "the cancel must not wait for ffmpeg's next line: {took:?}");
    let _ = fs::remove_dir_all(&dir);
}
