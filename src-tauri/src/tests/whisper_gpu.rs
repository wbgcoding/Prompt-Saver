use crate::whisper_gpu::{
    adapters, await_inference, choose_adapter, required_bytes, wait_for_exit, wait_ready, Adapter, FailedWorkers,
    InferenceError, Reply, Request, Unavailable, WorkerKey,
};
use std::io;
use std::sync::{atomic::AtomicBool, mpsc};
use std::time::{Duration, Instant};

const MODEL: u64 = 512 * 1024 * 1024;

fn adapter(name: &str, dedicated_bytes: u64, software: bool) -> Adapter {
    Adapter {
        name: name.into(),
        dedicated_bytes,
        software,
        luid: [0; 8],
    }
}

#[test]
fn whisper_gpu_accepts_exactly_enough_dedicated_memory() {
    assert_eq!(required_bytes(MODEL), 1_181_116_007);
    let cards = [adapter("GPU", required_bytes(MODEL) as u64, false)];
    assert_eq!(choose_adapter(&cards, MODEL).unwrap().name, "GPU");
}

#[test]
fn whisper_gpu_rejects_too_little_dedicated_memory() {
    let cards = [adapter("GPU", required_bytes(MODEL) as u64 - 1, false)];
    assert_eq!(choose_adapter(&cards, MODEL).unwrap_err(), Unavailable::LowMemory);
}

#[test]
fn whisper_gpu_reports_no_adapter() {
    assert_eq!(choose_adapter(&[], MODEL).unwrap_err(), Unavailable::NoAdapter);
}

#[test]
fn whisper_gpu_skips_software_adapters() {
    let software = adapter("Software", u64::MAX, true);
    let hardware = adapter("GPU", required_bytes(MODEL) as u64, false);
    assert_eq!(
        choose_adapter(std::slice::from_ref(&software), MODEL).unwrap_err(),
        Unavailable::NoAdapter
    );
    assert_eq!(choose_adapter(&[software, hardware], MODEL).unwrap().name, "GPU");
}

#[test]
fn whisper_gpu_marks_failures_once_per_model_and_adapter() {
    let mut failures = FailedWorkers::default();
    let failed = WorkerKey {
        model: "small",
        luid: [1; 8],
    };
    assert!(!failures.contains(failed));
    assert_eq!(failures.record(failed), Some(Unavailable::Failed));
    assert!(failures.contains(failed));
    assert_eq!(failures.record(failed), None);
    assert!(!failures.contains(WorkerKey {
        model: "turbo",
        ..failed
    }));
    assert!(!failures.contains(WorkerKey { luid: [2; 8], ..failed }));
}

#[test]
fn whisper_gpu_ready_must_confirm_the_selected_adapter() {
    let (send, receive) = mpsc::channel();
    assert_eq!(
        wait_ready(&receive, [1; 8], Duration::ZERO).unwrap_err().kind(),
        io::ErrorKind::TimedOut
    );
    send.send(Reply::Ready([2; 8])).unwrap();
    assert!(wait_ready(&receive, [1; 8], Duration::ZERO).is_err());
    send.send(Reply::Ready([1; 8])).unwrap();
    assert!(wait_ready(&receive, [1; 8], Duration::ZERO).is_ok());
    send.send(Reply::Failed).unwrap();
    assert!(wait_ready(&receive, [1; 8], Duration::ZERO).is_err());
    drop(send);
    assert!(wait_ready(&receive, [1; 8], Duration::ZERO).is_err());
}

#[test]
fn whisper_gpu_inference_timeout_covers_a_stalled_writer() {
    let (_reply_send, replies) = mpsc::channel();
    let (requests, stalled) = mpsc::sync_channel(2);
    assert!(requests
        .try_send(Request::Transcribe {
            samples: vec![0.0],
            lang: None,
            preview: false
        })
        .is_ok());
    let deadline = Instant::now() + Duration::from_millis(10);
    let result = await_inference(&replies, &requests, deadline, &AtomicBool::new(false), None);
    assert_eq!(result, Err(InferenceError::Failed));
    assert!(matches!(stalled.try_recv(), Ok(Request::Transcribe { .. })));
}

#[test]
fn whisper_gpu_distinguishes_worker_error_from_cancellation() {
    let (send, replies) = mpsc::channel();
    let (requests, _writes) = mpsc::sync_channel(2);
    let deadline = Instant::now() + Duration::from_secs(1);
    let abort = AtomicBool::new(false);
    send.send(Reply::Cancelled).unwrap();
    assert_eq!(
        await_inference(&replies, &requests, deadline, &abort, None),
        Err(InferenceError::Cancelled)
    );
    send.send(Reply::Failed).unwrap();
    assert_eq!(
        await_inference(&replies, &requests, deadline, &abort, None),
        Err(InferenceError::Failed)
    );
    drop(send);
    assert_eq!(
        await_inference(&replies, &requests, deadline, &abort, None),
        Err(InferenceError::Failed)
    );
}

#[test]
fn whisper_gpu_exit_poll_reports_completion_or_hands_off() {
    assert!(wait_for_exit(|| Ok(true), Duration::ZERO));
    assert!(!wait_for_exit(|| Ok(false), Duration::ZERO));
    assert!(!wait_for_exit(
        || Err(io::Error::other("poll failed")),
        Duration::from_secs(1)
    ));
}

#[test]
fn whisper_gpu_leaves_only_the_cpu_backend_in_the_app_process() {
    unsafe extern "C" {
        fn ggml_backend_dev_by_type(device_type: u32) -> *mut std::ffi::c_void;
    }

    // SAFETY: these are the CPU, GPU and integrated GPU discriminants in the pinned ggml ABI.
    unsafe {
        assert!(!ggml_backend_dev_by_type(0).is_null());
        assert!(ggml_backend_dev_by_type(1).is_null());
        assert!(ggml_backend_dev_by_type(2).is_null());
    }
}

#[test]
fn whisper_gpu_prints_host_adapter_decisions() {
    let cards = adapters().expect("enumerate DXGI adapters");
    for card in &cards {
        println!(
            "{}: {} bytes dedicated, software={}",
            card.name, card.dedicated_bytes, card.software
        );
    }
    for model in crate::whisper::WHISPER_MODELS.iter() {
        let decision = choose_adapter(&cards, model.asset.bytes).map(|card| card.name.as_str());
        println!(
            "{}: {} bytes required, {decision:?}",
            model.id,
            required_bytes(model.asset.bytes)
        );
    }
}
