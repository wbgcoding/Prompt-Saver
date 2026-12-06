use crate::whisper_queue::{drain, take_first_success, DownloadQueue, QueueState};
use std::cell::RefCell;
use std::sync::atomic::{AtomicBool, Ordering};

fn ids(names: &[&str]) -> Vec<String> {
    names.iter().map(|n| n.to_string()).collect()
}

fn none_downloaded(_: &str) -> bool {
    false
}

// Runs the line with a fetcher that records what it was asked for; `result` decides each model's end.
fn run(
    queue: &DownloadQueue,
    cancel: &AtomicBool,
    result: &dyn Fn(&str) -> Result<bool, String>,
) -> (Vec<String>, Vec<QueueState>, Vec<(String, Result<bool, String>)>) {
    let fetched = RefCell::new(Vec::new());
    let states = RefCell::new(Vec::new());
    let mut ends = Vec::new();
    drain(
        queue,
        cancel,
        &mut |id| {
            fetched.borrow_mut().push(id.to_string());
            result(id)
        },
        &|s| states.borrow_mut().push(s.clone()),
        &mut |id, outcome| ends.push((id.to_string(), outcome.clone())),
    );
    (fetched.into_inner(), states.into_inner(), ends)
}

#[test]
fn queue_keeps_the_order_it_was_given() {
    let queue = DownloadQueue::default();
    let cancel = AtomicBool::new(false);
    let (state, start) = queue.enqueue(&ids(&["turbo", "base", "small"]), &none_downloaded);
    assert!(start);
    assert_eq!(state, QueueState { current: None, queued: ids(&["turbo", "base", "small"]) });
    let (fetched, _, ends) = run(&queue, &cancel, &|_| Ok(false));
    assert_eq!(fetched, ids(&["turbo", "base", "small"]));
    assert_eq!(ends.len(), 3);
    assert_eq!(queue.state(), QueueState::default());
}

#[test]
fn queue_skips_duplicates_and_models_that_are_already_there() {
    let queue = DownloadQueue::default();
    let cancel = AtomicBool::new(false);
    let (state, _) = queue.enqueue(&ids(&["base", "base", "small", "turbo"]), &|id| id == "turbo");
    assert_eq!(state.queued, ids(&["base", "small"]));
    // Asking again while they wait changes nothing, and does not start a second worker.
    let (state, start) = queue.enqueue(&ids(&["small", "base"]), &none_downloaded);
    assert_eq!(state.queued, ids(&["base", "small"]));
    assert!(!start);
    let (fetched, _, _) = run(&queue, &cancel, &|_| Ok(false));
    assert_eq!(fetched, ids(&["base", "small"]));
}

#[test]
fn queue_takes_a_model_added_while_another_downloads() {
    let queue = DownloadQueue::default();
    let cancel = AtomicBool::new(false);
    queue.enqueue(&ids(&["base"]), &none_downloaded);
    let started = RefCell::new(None);
    let fetched = RefCell::new(Vec::new());
    drain(
        &queue,
        &cancel,
        &mut |id| {
            fetched.borrow_mut().push(id.to_string());
            if id == "base" {
                // The model on its way is not added again; a new one is, and the running worker
                // picks it up.
                let (state, start) = queue.enqueue(&ids(&["base", "small"]), &none_downloaded);
                *started.borrow_mut() = Some((state, start));
            }
            Ok(false)
        },
        &|_| {},
        &mut |_, _| {},
    );
    let (state, start) = started.into_inner().unwrap();
    assert_eq!(state, QueueState { current: Some("base".into()), queued: ids(&["small"]) });
    assert!(!start);
    assert_eq!(fetched.into_inner(), ids(&["base", "small"]));
    // The worker is released at the end: the next request starts a new one.
    assert!(queue.enqueue(&ids(&["turbo"]), &none_downloaded).1);
}

#[test]
fn queue_states_follow_every_step() {
    let queue = DownloadQueue::default();
    let cancel = AtomicBool::new(false);
    queue.enqueue(&ids(&["a", "b"]), &none_downloaded);
    let (_, states, _) = run(&queue, &cancel, &|_| Ok(false));
    let shown: Vec<(Option<&str>, Vec<&str>)> =
        states.iter().map(|s| (s.current.as_deref(), s.queued.iter().map(String::as_str).collect())).collect();
    assert_eq!(
        shown,
        vec![
            (Some("a"), vec!["b"]),
            (None, vec!["b"]),
            (Some("b"), vec![]),
            (None, vec![]),
        ]
    );
}

#[test]
fn cancelling_one_waiting_model_leaves_the_rest() {
    let queue = DownloadQueue::default();
    let cancel = AtomicBool::new(false);
    queue.enqueue(&ids(&["a", "b", "c"]), &none_downloaded);
    let state = queue.cancel(Some("b"), &cancel);
    assert_eq!(state.queued, ids(&["a", "c"]));
    // Nothing is downloading, so no flag is raised for a later model to trip over.
    assert!(!cancel.load(Ordering::SeqCst));
    let (fetched, _, _) = run(&queue, &cancel, &|_| Ok(false));
    assert_eq!(fetched, ids(&["a", "c"]));
}

#[test]
fn cancelling_the_running_model_stops_only_it() {
    let queue = DownloadQueue::default();
    let cancel = AtomicBool::new(false);
    queue.enqueue(&ids(&["a", "b"]), &none_downloaded);
    let seen_flag = RefCell::new(Vec::new());
    let (fetched, _, ends) = run(&queue, &cancel, &|id| {
        seen_flag.borrow_mut().push((id.to_string(), cancel.load(Ordering::SeqCst)));
        if id == "a" {
            // The user stops the running one; the downloader sees the flag and gives up.
            queue.cancel(Some("a"), &cancel);
            assert!(cancel.load(Ordering::SeqCst));
            return Err("cancelled".to_string());
        }
        Ok(false)
    });
    assert_eq!(fetched, ids(&["a", "b"]));
    // The next model starts with the flag clear.
    assert_eq!(*seen_flag.borrow(), vec![("a".to_string(), false), ("b".to_string(), false)]);
    assert_eq!(ends[0].1, Err("cancelled".to_string()));
    assert_eq!(ends[1].1, Ok(false));
}

#[test]
fn cancelling_a_model_that_is_not_running_does_not_stop_the_running_one() {
    let queue = DownloadQueue::default();
    let cancel = AtomicBool::new(false);
    queue.enqueue(&ids(&["a", "b"]), &none_downloaded);
    let (fetched, _, ends) = run(&queue, &cancel, &|id| {
        if id == "a" {
            queue.cancel(Some("b"), &cancel);
            assert!(!cancel.load(Ordering::SeqCst));
        }
        Ok(false)
    });
    assert_eq!(fetched, ids(&["a"]));
    assert_eq!(ends.len(), 1);
}

#[test]
fn cancelling_all_clears_the_line_and_stops_the_running_model() {
    let queue = DownloadQueue::default();
    let cancel = AtomicBool::new(false);
    queue.enqueue(&ids(&["a", "b", "c"]), &none_downloaded);
    let (fetched, _, ends) = run(&queue, &cancel, &|_| {
        let state = queue.cancel(None, &cancel);
        assert_eq!(state, QueueState { current: Some("a".into()), queued: Vec::new() });
        assert!(cancel.load(Ordering::SeqCst));
        Err("cancelled".to_string())
    });
    assert_eq!(fetched, ids(&["a"]));
    assert_eq!(ends.len(), 1);
    assert_eq!(queue.state(), QueueState::default());
}

#[test]
fn a_cancel_with_nothing_running_leaves_no_flag_behind() {
    let queue = DownloadQueue::default();
    let cancel = AtomicBool::new(false);
    assert_eq!(queue.cancel(None, &cancel), QueueState::default());
    assert!(!cancel.load(Ordering::SeqCst));
}

#[test]
fn a_stale_cancel_flag_is_cleared_when_the_next_model_starts() {
    let queue = DownloadQueue::default();
    let cancel = AtomicBool::new(true);
    queue.enqueue(&ids(&["a"]), &none_downloaded);
    let seen = RefCell::new(None);
    run(&queue, &cancel, &|_| {
        *seen.borrow_mut() = Some(cancel.load(Ordering::SeqCst));
        Ok(false)
    });
    assert_eq!(seen.into_inner(), Some(false));
}

#[test]
fn a_failed_model_does_not_stop_the_next_one() {
    let queue = DownloadQueue::default();
    let cancel = AtomicBool::new(false);
    queue.enqueue(&ids(&["a", "b", "c"]), &none_downloaded);
    let (fetched, _, ends) = run(&queue, &cancel, &|id| match id {
        "a" => Err("download: network".to_string()),
        "b" => Ok(true),
        _ => Ok(false),
    });
    assert_eq!(fetched, ids(&["a", "b", "c"]));
    assert_eq!(
        ends,
        vec![
            ("a".to_string(), Err("download: network".to_string())),
            ("b".to_string(), Ok(true)),
            ("c".to_string(), Ok(false)),
        ]
    );
    assert_eq!(queue.outcome("a"), Some(Err("download: network".to_string())));
    assert_eq!(queue.outcome("b"), Some(Ok(true)));
}

#[test]
fn a_panicking_fetch_ends_that_model_only() {
    let queue = DownloadQueue::default();
    let cancel = AtomicBool::new(false);
    queue.enqueue(&ids(&["a", "b"]), &none_downloaded);
    let (fetched, _, ends) = run(&queue, &cancel, &|id| {
        if id == "a" {
            panic!("boom");
        }
        Ok(false)
    });
    assert_eq!(fetched, ids(&["a", "b"]));
    assert!(ends[0].1.is_err());
    assert_eq!(ends[1].1, Ok(false));
    assert!(!queue.enqueue(&ids(&["c"]), &none_downloaded).0.queued.is_empty());
}

#[test]
fn queue_remembers_how_a_model_ended_until_it_is_asked_for_again() {
    let queue = DownloadQueue::default();
    let cancel = AtomicBool::new(false);
    queue.enqueue(&ids(&["a"]), &none_downloaded);
    assert!(queue.is_pending("a"));
    assert!(!queue.is_current("a"));
    run(&queue, &cancel, &|_| Err("x".to_string()));
    assert!(!queue.is_pending("a"));
    assert_eq!(queue.outcome("a"), Some(Err("x".to_string())));
    // Queued again: the old result is gone, so a waiter cannot read it as the new run's.
    queue.enqueue(&ids(&["a"]), &none_downloaded);
    assert_eq!(queue.outcome("a"), None);
    queue.forget("a");
}

#[test]
fn queue_state_is_the_shape_the_window_reads() {
    let queue = DownloadQueue::default();
    assert_eq!(serde_json::to_value(queue.state()).unwrap(), serde_json::json!({ "current": null, "queued": [] }));
    queue.enqueue(&ids(&["a", "b"]), &none_downloaded);
    assert_eq!(
        serde_json::to_value(queue.state()).unwrap(),
        serde_json::json!({ "current": null, "queued": ["a", "b"] })
    );
}

#[test]
fn the_engine_is_switched_on_after_the_first_success_of_a_batch_only() {
    let mut pending = true;
    // A failure first: the engine waits for the first success.
    assert!(!take_first_success(&mut pending, false));
    assert!(take_first_success(&mut pending, true));
    assert!(!take_first_success(&mut pending, true));
    // No first-model situation to begin with.
    let mut not_pending = false;
    assert!(!take_first_success(&mut not_pending, true));
}
