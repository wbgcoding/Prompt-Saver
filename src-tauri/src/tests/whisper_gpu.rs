use crate::whisper::{can_skip_hash, FileStamp};
use crate::whisper_gpu::{
    adapters, await_inference, candidates, load_phase, LoadPhase, rank_adapters, ready_timeout, required_bytes, wait_for_exit, wait_ready, warm_timeout, Adapter,
    FailedWorkers, InferenceError, PoolKey, MAX_GPU_FAILURES, Reply, Request, ShownNotices, Unavailable, WorkerKey,
};
use std::io;
use std::sync::{
    atomic::{AtomicBool, Ordering},
    mpsc,
};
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

fn with_luid(mut card: Adapter, luid: u8) -> Adapter {
    card.luid = [luid; 8];
    card
}

#[test]
fn whisper_gpu_accepts_exactly_enough_dedicated_memory() {
    assert_eq!(required_bytes(MODEL), 1_181_116_007);
    let cards = [adapter("GPU", required_bytes(MODEL) as u64, false)];
    assert_eq!(rank_adapters(&cards, MODEL)[0].name, "GPU");
    assert_eq!(candidates(&cards, MODEL).unwrap().len(), 1);
}

#[test]
fn whisper_gpu_rejects_too_little_dedicated_memory() {
    let cards = [adapter("GPU", required_bytes(MODEL) as u64 - 1, false)];
    assert!(rank_adapters(&cards, MODEL).is_empty());
    assert_eq!(candidates(&cards, MODEL).unwrap_err(), Unavailable::LowMemory);
}

#[test]
fn whisper_gpu_reports_no_adapter() {
    assert_eq!(candidates(&[], MODEL).unwrap_err(), Unavailable::NoAdapter);
}

#[test]
fn whisper_gpu_skips_software_adapters() {
    let software = adapter("Software", u64::MAX, true);
    let hardware = adapter("GPU", required_bytes(MODEL) as u64, false);
    assert_eq!(
        candidates(std::slice::from_ref(&software), MODEL).unwrap_err(),
        Unavailable::NoAdapter
    );
    let ranked = rank_adapters(&[software, hardware], MODEL);
    assert_eq!(ranked.len(), 1);
    assert_eq!(ranked[0].name, "GPU");
}

#[test]
fn whisper_gpu_equal_memory_keeps_the_order_dxgi_listed() {
    let gb = 1u64 << 30;
    let cards = [
        with_luid(adapter("First", 16 * gb, false), 1),
        with_luid(adapter("Second", 16 * gb, false), 2),
        with_luid(adapter("Third", 16 * gb, false), 3),
    ];
    let order: Vec<_> = rank_adapters(&cards, MODEL).iter().map(|a| a.luid[0]).collect();
    assert_eq!(order, [1, 2, 3]);
}

#[test]
fn whisper_gpu_ranks_by_memory_and_drops_software_and_small_adapters() {
    let gb = 1u64 << 30;
    let cards = [
        with_luid(adapter("Small", gb, false), 1),
        with_luid(adapter("Basic Render", 64 * gb, true), 2),
        with_luid(adapter("Mid", 8 * gb, false), 3),
        with_luid(adapter("Big", 16 * gb, false), 4),
        with_luid(adapter("Tiny", 0, false), 5),
    ];
    let names: Vec<_> = rank_adapters(&cards, MODEL).into_iter().map(|a| a.name).collect();
    // 1 GB is below the need of 1.1 GB (model plus reserve), 0 as well; software never counts.
    assert_eq!(names, ["Big", "Mid"]);
}

#[test]
fn whisper_gpu_a_failed_adapter_moves_to_the_next_candidate() {
    let gb = 1u64 << 30;
    // The owner's PC: one card listed twice, only the first known to Vulkan.
    let cards = [
        with_luid(adapter("RTX", 16 * gb, false), 1),
        with_luid(adapter("RTX", 16 * gb, false), 2),
        adapter("Basic Render", gb, true),
    ];
    let mut failures = FailedWorkers::default();
    let pick = |failures: &FailedWorkers| {
        rank_adapters(&cards, MODEL)
            .into_iter()
            .find(|a| !failures.contains(WorkerKey { model: "base", luid: a.luid }))
            .map(|a| a.luid[0])
    };
    assert_eq!(pick(&failures), Some(1));
    for _ in 0..MAX_GPU_FAILURES {
        failures.record(WorkerKey { model: "base", luid: [1; 8] });
    }
    assert_eq!(pick(&failures), Some(2));
    // Another model has its own failures.
    assert!(!failures.contains(WorkerKey { model: "small", luid: [1; 8] }));
    for _ in 0..MAX_GPU_FAILURES {
        failures.record(WorkerKey { model: "base", luid: [2; 8] });
    }
    assert_eq!(pick(&failures), None);
}

#[test]
fn whisper_gpu_retries_a_failed_card_once_and_parks_it_after_two_failures_in_a_row() {
    let mut failures = FailedWorkers::default();
    let failed = WorkerKey {
        model: "small",
        luid: [1; 8],
    };
    assert_eq!(MAX_GPU_FAILURES, 2);
    assert!(!failures.contains(failed));
    // The first failure is announced and the next session tries the card again.
    assert_eq!(failures.record(failed), Some(Unavailable::Failed));
    assert!(!failures.contains(failed), "one failure parked the card");
    // The second one in a row is announced too, and now the run stays on the processor.
    assert_eq!(failures.record(failed), Some(Unavailable::Failed));
    assert!(failures.contains(failed));
    assert_eq!(failures.record(failed), Some(Unavailable::Failed));
    assert!(failures.contains(failed));
    // A session that ran to its end starts the count again.
    failures.clear(failed);
    assert!(!failures.contains(failed));
    assert_eq!(failures.record(failed), Some(Unavailable::Failed));
    assert!(!failures.contains(failed), "the count survived a clean session");
    failures.clear(WorkerKey { luid: [2; 8], ..failed });
    assert!(!failures.contains(WorkerKey {
        model: "turbo",
        ..failed
    }));
    assert!(!failures.contains(WorkerKey { luid: [2; 8], ..failed }));
}

#[test]
fn whisper_gpu_ready_must_confirm_the_selected_adapter() {
    let (send, receive) = mpsc::channel();
    let run = AtomicBool::new(false);
    assert_eq!(
        wait_ready(&receive, [1; 8], Duration::ZERO, Duration::ZERO, &run, &mut || false).unwrap_err().kind(),
        io::ErrorKind::TimedOut
    );
    send.send(Reply::Ready([2; 8])).unwrap();
    assert!(wait_ready(&receive, [1; 8], Duration::ZERO, Duration::ZERO, &run, &mut || false).is_err());
    send.send(Reply::Ready([1; 8])).unwrap();
    assert!(wait_ready(&receive, [1; 8], Duration::ZERO, Duration::ZERO, &run, &mut || false).is_ok());
    send.send(Reply::Failed).unwrap();
    assert!(wait_ready(&receive, [1; 8], Duration::ZERO, Duration::ZERO, &run, &mut || false).is_err());
    drop(send);
    assert!(wait_ready(&receive, [1; 8], Duration::ZERO, Duration::ZERO, &run, &mut || false).is_err());
}

#[test]
fn whisper_gpu_a_given_up_load_stops_the_wait_and_blames_no_card() {
    let (_send, receive) = mpsc::channel::<Reply>();
    let abort = AtomicBool::new(false);
    let started = Instant::now();
    // Given up while it waits: the next look ends it, long before the timeout.
    let result = wait_ready(&receive, [1; 8], Duration::from_secs(30), Duration::ZERO, &abort, &mut || {
        abort.store(true, Ordering::Relaxed);
        false
    });
    assert_eq!(result.unwrap_err().kind(), io::ErrorKind::Interrupted);
    assert!(started.elapsed() < Duration::from_secs(5));
    // The start path leaves before it counts a failure or tries another adapter or the processor.
    let src = include_str!("../whisper_gpu.rs").replace("\r\n", "\n");
    let build = src.split_once("pub(crate) fn build_engine(").expect("build_engine").1;
    let given_up = build.find("Err(_) if abort.load(Ordering::Relaxed)").expect("no exit for a given up load");
    assert!(given_up < build.find("record_failure(key);").expect("failure count"));
}

#[test]
fn whisper_gpu_ready_polls_while_it_waits() {
    let (send, receive) = mpsc::channel();
    let mut polls = 0;
    let started = Instant::now();
    let run = AtomicBool::new(false);
    let result = wait_ready(&receive, [1; 8], Duration::from_millis(350), Duration::ZERO, &run, &mut || {
        polls += 1;
        false
    });
    assert_eq!(result.unwrap_err().kind(), io::ErrorKind::TimedOut);
    assert!(polls >= 2, "the wait never looked at the load: {polls}");
    assert!(started.elapsed() >= Duration::from_millis(350));
    send.send(Reply::Ready([1; 8])).unwrap();
    assert!(wait_ready(&receive, [1; 8], Duration::from_secs(5), Duration::ZERO, &run, &mut || false).is_ok());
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
#[ignore = "prints this machine's adapter decisions, run by hand"]
fn whisper_gpu_prints_host_adapter_decisions() {
    let cards = adapters().expect("enumerate DXGI adapters");
    for card in &cards {
        println!(
            "{}: {} bytes dedicated, software={}, luid={:016x}",
            card.name,
            card.dedicated_bytes,
            card.software,
            u64::from_le_bytes(card.luid)
        );
    }
    for model in crate::whisper::WHISPER_MODELS.iter() {
        let decision = candidates(&cards, model.asset.bytes).map(|c| c.into_iter().map(|card| format!("{}@{:x}", card.name, u64::from_le_bytes(card.luid))).collect::<Vec<_>>());
        println!(
            "{}: {} bytes required, ranked {decision:?}",
            model.id,
            required_bytes(model.asset.bytes)
        );
    }
}

#[test]
fn whisper_gpu_ready_wait_grows_with_the_model_file() {
    const GB: u64 = 1 << 30;
    assert_eq!(ready_timeout(0), Duration::from_secs(15));
    assert_eq!(ready_timeout(GB), Duration::from_secs(25));
    assert_eq!(ready_timeout(GB / 2), Duration::from_secs(20));
    // The largest model (about 2.9 GiB) gets a wait well past the old fixed 15 s.
    assert!(ready_timeout(3_095_033_483) >= Duration::from_secs(40));
    assert!(ready_timeout(3_095_033_483) < Duration::from_secs(50));
}

#[test]
fn whisper_gpu_worker_rehashes_only_when_the_file_stamp_differs() {
    let stamp = FileStamp { size: 3_095_033_483, modified_ns: 1_700_000_000_123_456_789 };
    assert!(can_skip_hash(Some(stamp), Some(stamp)));
    assert!(!can_skip_hash(Some(stamp), Some(FileStamp { size: stamp.size + 1, ..stamp })));
    assert!(!can_skip_hash(Some(stamp), Some(FileStamp { modified_ns: stamp.modified_ns + 1, ..stamp })));
    // Nothing handed over, or the file gone: the hash is always taken.
    assert!(!can_skip_hash(None, Some(stamp)));
    assert!(!can_skip_hash(None, None));
    assert!(!can_skip_hash(Some(stamp), None));
    // The stamp travels as one command-line word.
    assert_eq!(FileStamp::decode(&stamp.encode()), Some(stamp));
    assert_eq!(FileStamp::decode("garbage"), None);
}

#[test]
fn whisper_gpu_shows_each_fallback_notice_once_per_model_and_reason() {
    let mut shown = ShownNotices::default();
    assert!(shown.first("small", Unavailable::LowMemory));
    assert!(!shown.first("small", Unavailable::LowMemory));
    // Another reason or another model is a new notice.
    assert!(shown.first("small", Unavailable::NoAdapter));
    assert!(shown.first("turbo", Unavailable::LowMemory));
    assert!(!shown.first("turbo", Unavailable::LowMemory));
    // A card that failed is announced at every failure, the parked card once.
    assert!(shown.first("small", Unavailable::Failed));
    assert!(shown.first("small", Unavailable::Failed));
    assert!(shown.first("small", Unavailable::Parked));
    assert!(!shown.first("small", Unavailable::Parked));
}

#[test]
fn whisper_gpu_reads_as_on_unless_explicitly_switched_off() {
    let mut flags = std::collections::HashMap::new();
    assert!(crate::whisper_gpu::enabled(&flags));
    flags.insert("whisperGpu".to_string(), false);
    assert!(!crate::whisper_gpu::enabled(&flags));
    flags.insert("whisperGpu".to_string(), true);
    assert!(crate::whisper_gpu::enabled(&flags));
}

#[test]
fn whisper_gpu_choice_tells_a_default_from_an_explicit_on() {
    use crate::whisper_gpu::GpuChoice;
    let mut flags = std::collections::HashMap::new();
    assert_eq!(GpuChoice::from_flags(&flags), GpuChoice::Default);
    assert!(GpuChoice::Default.uses_gpu());
    flags.insert("whisperGpu".to_string(), true);
    assert_eq!(GpuChoice::from_flags(&flags), GpuChoice::On);
    flags.insert("whisperGpu".to_string(), false);
    assert_eq!(GpuChoice::from_flags(&flags), GpuChoice::Off);
    assert!(!GpuChoice::Off.uses_gpu());
}

#[test]
fn a_missing_card_is_announced_only_when_the_user_switched_it_on() {
    use crate::whisper_gpu::{announces, GpuChoice};
    for reason in [Unavailable::NoAdapter, Unavailable::LowMemory] {
        assert!(announces(reason, GpuChoice::On));
        assert!(!announces(reason, GpuChoice::Default));
        assert!(!announces(reason, GpuChoice::Off));
    }
    // A card that was tried and failed is always told, whatever the setting.
    for choice in [GpuChoice::On, GpuChoice::Default, GpuChoice::Off] {
        assert!(announces(Unavailable::Failed, choice));
        assert!(announces(Unavailable::Parked, choice));
    }
}

#[test]
fn a_failed_card_is_tried_again_and_a_clean_session_clears_the_count() {
    let src = include_str!("../whisper_gpu.rs").replace("\r\n", "\n");
    // The start path skips only parked cards and says so once when nothing is left to try.
    let build = src.split_once("pub(crate) fn build_engine(").expect("build_engine").1;
    assert!(build.contains("let parked = usable.is_empty();"));
    assert!(build.contains("parked.then_some(Unavailable::Parked)"));
    // A session that ends with a healthy worker resets the failures in a row.
    let drop_body = src.split_once("impl Drop for GpuTranscriber").expect("drop").1;
    let clean = drop_body.split_once("else if worker.is_reusable()").expect("clean end").1;
    assert!(clean.split_once("POOL.put").expect("pool put").0.contains("clear_failures(self.key)"));
    // The notice is the existing one-line toast; no new text is needed for the retry.
    for lang in std::fs::read_dir(concat!(env!("CARGO_MANIFEST_DIR"), "/../ui/i18n")).unwrap().flatten() {
        let text = std::fs::read_to_string(lang.path()).unwrap();
        if lang.file_name().to_string_lossy().ends_with(".js") && text.contains("whisperGpuNoAdapter") {
            assert!(text.contains("whisperGpuFailed"), "{:?} has no text for the failed card", lang.file_name());
        }
    }
}

#[test]
fn whisper_gpu_idle_worker_goes_when_the_engine_or_model_setting_changes() {
    use crate::whisper_gpu::{flag_setting_frees_worker, text_setting_frees_worker};
    assert!(text_setting_frees_worker("voiceEngine", "browser", "turbo"));
    assert!(!text_setting_frees_worker("voiceEngine", "whisper", "turbo"));
    assert!(text_setting_frees_worker("whisperModel", "large", "turbo"));
    assert!(!text_setting_frees_worker("whisperModel", "turbo", "turbo"), "the same choice keeps the model loaded");
    assert!(!text_setting_frees_worker("whisperModel", "", "turbo"), "the automatic choice is checked at the next start");
    assert!(!text_setting_frees_worker("copyFont", "mono", "turbo"));
    assert!(flag_setting_frees_worker("whisperGpu", false));
    assert!(!flag_setting_frees_worker("whisperGpu", true));
    assert!(!flag_setting_frees_worker("voice", false));
}

#[test]
fn whisper_gpu_the_model_list_reads_the_adapters_with_the_store_released() {
    let src = include_str!("../whisper_cmds.rs").replace("\r\n", "\n");
    let body = src.split_once("pub(crate) fn whisper_catalog(").expect("whisper_catalog").1;
    let body = body.split_once("\n}\n").expect("end of whisper_catalog").0;
    assert_eq!(body.matches("lock(&state)").count(), 1, "the store is taken once, for the settings only");
}

#[test]
fn whisper_gpu_new_session_message_travels_the_pipe() {
    let line = serde_json::to_string(&Request::Reset).unwrap();
    assert!(matches!(serde_json::from_str::<Request>(&line), Ok(Request::Reset)));
}

#[test]
fn whisper_gpu_a_setting_written_during_a_session_keeps_its_worker_out_of_the_pool() {
    use crate::whisper_gpu::{session_may_pool, setting_flag_written, setting_text_written, settings_epoch};
    let began = settings_epoch();
    assert!(session_may_pool(began, began));
    // Settings that free no worker leave the epoch alone for this session's purposes: the epoch
    // only ever goes up, so a later one is simply "changed".
    setting_text_written("copyFont", "mono");
    setting_flag_written("whisperGpu", true);
    setting_flag_written("voice", false);
    let unrelated = settings_epoch();
    setting_flag_written("whisperGpu", false);
    assert!(settings_epoch() > unrelated, "switching the card off must count");
    assert!(!session_may_pool(unrelated, settings_epoch()));
    let before = settings_epoch();
    setting_text_written("voiceEngine", "browser");
    assert!(settings_epoch() > before, "leaving the Whisper engine must count");
    let before = settings_epoch();
    setting_text_written("whisperModel", "large");
    assert!(settings_epoch() > before, "choosing another model must count");
}

#[test]
fn whisper_gpu_the_trial_passes_get_their_own_wait_once_the_load_is_over() {
    // A load that already used its whole wait still gets the time for the trial passes.
    let (send, receive) = mpsc::channel();
    let sender = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(500));
        send.send(Reply::Ready([1; 8])).unwrap();
    });
    let run = AtomicBool::new(false);
    let result = wait_ready(&receive, [1; 8], Duration::from_millis(150), Duration::from_secs(5), &run, &mut || true);
    assert!(result.is_ok(), "the trial passes were cut off by the load's wait: {result:?}");
    sender.join().unwrap();
    // While the load is still on, the first wait is the limit.
    let (_keep, receive) = mpsc::channel::<Reply>();
    let started = Instant::now();
    let result = wait_ready(&receive, [1; 8], Duration::from_millis(200), Duration::from_secs(30), &run, &mut || false);
    assert_eq!(result.unwrap_err().kind(), io::ErrorKind::TimedOut);
    assert!(started.elapsed() < Duration::from_secs(5));
    // The trial passes are limited too, and the wait is longer than a pass on a cold card takes.
    let started = Instant::now();
    let result = wait_ready(&receive, [1; 8], Duration::from_secs(5), Duration::from_millis(200), &run, &mut || true);
    assert_eq!(result.unwrap_err().kind(), io::ErrorKind::TimedOut);
    assert!(started.elapsed() < Duration::from_secs(4));
    assert!(warm_timeout() >= Duration::from_secs(20));
}

#[test]
fn whisper_gpu_a_worker_started_without_the_voice_file_is_not_reused_once_it_is_there() {
    use crate::whisper_pool::WorkerPool;
    let key = |vad| PoolKey { worker: WorkerKey { model: "turbo", luid: [1; 8] }, stamp: None, vad };
    assert_ne!(key(false), key(true));
    let pool: WorkerPool<PoolKey, u8> = WorkerPool::new();
    pool.put(key(false), 7, Instant::now());
    assert_eq!(pool.take(&key(true)), None, "the worker has no voice filter and would skip it");
    assert_eq!(pool.take(&key(false)), Some(7));
}

#[test]
fn whisper_gpu_the_bar_warms_only_once_the_model_file_is_read_after_the_voice_file() {
    const VAD: u64 = 885_098;
    assert_eq!(load_phase(0, MODEL, VAD), LoadPhase::Reading(0));
    // The voice file's bytes are not model bytes: the whole model is not read at MODEL bytes in all.
    assert_eq!(load_phase(MODEL, MODEL, VAD), LoadPhase::Reading(MODEL - VAD));
    assert_eq!(load_phase(MODEL + VAD - 1, MODEL, VAD), LoadPhase::Reading(MODEL - 1));
    assert_eq!(load_phase(MODEL + VAD, MODEL, VAD), LoadPhase::Warming);
    // Without the voice file the model alone counts.
    assert_eq!(load_phase(MODEL - 1, MODEL, 0), LoadPhase::Reading(MODEL - 1));
    assert_eq!(load_phase(MODEL, MODEL, 0), LoadPhase::Warming);
    // Fewer bytes read than the voice file is size (a counter hiccup) never underflows.
    assert_eq!(load_phase(10, MODEL, VAD), LoadPhase::Reading(0));
}

// The counter a session is pooled by is read before the settings it runs on, never after the load.
#[test]
fn a_session_carries_the_settings_epoch_of_its_settings() {
    let cmds = include_str!("../voice_cmds.rs").replace("\r\n", "\n");
    let epoch = cmds.find("let epoch = crate::whisper_gpu::settings_epoch();").expect("the start reads the epoch");
    let settings = cmds.find("crate::whisper_custom::sync_from_settings(&g.settings);").unwrap();
    assert!(epoch < settings);
    let gpu = include_str!("../whisper_gpu.rs").replace("\r\n", "\n");
    let build = gpu.split_once("pub(crate) fn build_engine(").unwrap().1;
    let body = &build[..build.find("\n    }\n").unwrap()];
    assert!(!body.contains("settings_epoch()"), "read after the load it hides a change made meanwhile");
}
