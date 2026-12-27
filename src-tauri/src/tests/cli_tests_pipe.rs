use super::*;

// ---- pipe framing ----

#[test]
fn frame_round_trips_through_an_in_memory_duplex_pipe() {
    let rt = tokio::runtime::Builder::new_current_thread().enable_io().enable_time().build().unwrap();
    rt.block_on(async {
        let (mut a, mut b) = tokio::io::duplex(4096);
        let payload = b"{\"argv\":[\"list\"],\"cwd\":\"C:/\"}".to_vec();
        write_frame(&mut a, &payload).await.unwrap();
        let got = read_frame(&mut b, MAX_FRAME_BYTES).await.unwrap();
        assert_eq!(got, payload);
    });
}

#[test]
fn oversized_frame_is_rejected_instead_of_allocated() {
    use tokio::io::AsyncWriteExt;
    let rt = tokio::runtime::Builder::new_current_thread().enable_io().enable_time().build().unwrap();
    rt.block_on(async {
        let (mut a, mut b) = tokio::io::duplex(64);
        // Only the length header is written, never the claimed 100-byte body --
        // proving read_frame rejects on the header alone instead of waiting on
        // (or allocating for) bytes that were never sent.
        a.write_all(&100u32.to_le_bytes()).await.unwrap();
        let err = read_frame(&mut b, 10).await.unwrap_err();
        assert_eq!(err.kind(), std::io::ErrorKind::InvalidData);
    });
}

// ---- forwarded request: hand-off versus waiting for the result ----

fn time_rt() -> tokio::runtime::Runtime {
    tokio::runtime::Builder::new_current_thread().enable_io().enable_time().build().unwrap()
}

#[test]
fn forwarded_wait_limits_are_five_seconds_and_ten_minutes() {
    assert_eq!(FORWARD_HANDOFF, std::time::Duration::from_secs(5));
    assert_eq!(FORWARD_RESULT_WAIT, std::time::Duration::from_secs(600));
}

#[test]
fn forwarded_request_waits_past_the_handoff_limit_for_a_slow_result() {
    use std::time::Duration;
    let rt = time_rt();
    rt.block_on(async {
        let (mut client, mut server) = tokio::io::duplex(4096);
        let srv = tokio::spawn(async move {
            let req = read_frame(&mut server, MAX_FRAME_BYTES).await.unwrap();
            assert!(!req.is_empty());
            // Longer than the hand-off limit used below, shorter than the result wait.
            tokio::time::sleep(Duration::from_millis(400)).await;
            let resp = PipeResponse { code: 0, stdout: "done
".into(), stderr: String::new() };
            write_frame(&mut server, &serde_json::to_vec(&resp).unwrap()).await.unwrap();
        });
        match exchange(&mut client, b"{}", Duration::from_millis(100), Duration::from_secs(10)).await {
            Forwarded::Answer(r) => {
                assert_eq!(r.code, 0);
                assert_eq!(r.stdout, "done
");
            }
            _ => panic!("a result slower than the hand-off limit must still be returned"),
        }
        srv.await.unwrap();
    });
}

#[test]
fn forwarded_request_gives_up_only_after_the_result_wait() {
    use std::time::Duration;
    let rt = time_rt();
    rt.block_on(async {
        // The server end stays open and silent: the request is handed over, no answer comes.
        let (mut client, _server) = tokio::io::duplex(4096);
        let started = std::time::Instant::now();
        let out = exchange(&mut client, b"{}", Duration::from_secs(5), Duration::from_millis(300)).await;
        assert!(matches!(out, Forwarded::TimedOut));
        assert!(started.elapsed() >= Duration::from_millis(300));
    });
}

#[test]
fn forwarded_request_the_instance_never_reads_is_not_handed_over() {
    use std::time::Duration;
    let rt = time_rt();
    rt.block_on(async {
        // A pipe buffer far smaller than the request and nobody reading it: the write stalls.
        let (mut client, _server) = tokio::io::duplex(8);
        let big = vec![b'x'; 4096];
        let out = exchange(&mut client, &big, Duration::from_millis(200), Duration::from_secs(10)).await;
        assert!(matches!(out, Forwarded::NotHandedOver));
    });
}

#[test]
fn forwarded_request_reports_a_dropped_connection() {
    use std::time::Duration;
    let rt = time_rt();
    rt.block_on(async {
        let (mut client, mut server) = tokio::io::duplex(4096);
        let srv = tokio::spawn(async move {
            let _ = read_frame(&mut server, MAX_FRAME_BYTES).await;
            // dropped here without an answer
        });
        let out = exchange(&mut client, b"{}", Duration::from_secs(5), Duration::from_secs(10)).await;
        assert!(matches!(out, Forwarded::Closed));
        srv.await.unwrap();
    });
}

// ---- the launch never runs beside a live instance it could not reach ----

fn probe_pipe_name(tag: &str) -> String {
    format!(r"\\.\pipe\prompt-saver-clitest-{tag}-{}", std::process::id())
}

#[test]
fn only_a_missing_pipe_lets_a_launch_run_standalone() {
    assert_eq!(classify_open_failure(Some(ERROR_FILE_NOT_FOUND)), OpenFailure::NoInstance);
    assert_eq!(classify_open_failure(Some(5)), OpenFailure::Unreachable, "access denied: the app runs as administrator");
    assert_eq!(classify_open_failure(Some(ERROR_PIPE_BUSY)), OpenFailure::Busy);
    assert_eq!(classify_open_failure(Some(53)), OpenFailure::Unreachable);
    assert_eq!(classify_open_failure(None), OpenFailure::Unreachable);
}

#[test]
fn a_launch_finding_no_pipe_runs_standalone() {
    let rt = time_rt();
    rt.block_on(async {
        let out = try_forward_at(&probe_pipe_name("none"), std::time::Duration::from_millis(100), &args(&["list"]), Path::new(".")).await;
        assert_eq!(out, None);
    });
}

#[test]
fn a_launch_finding_the_pipe_busy_past_its_wait_exits_three_instead_of_running_beside_the_app() {
    use tokio::net::windows::named_pipe::{ClientOptions, ServerOptions};
    let rt = time_rt();
    rt.block_on(async {
        let name = probe_pipe_name("busy");
        let server = ServerOptions::new().first_pipe_instance(true).create(&name).unwrap();
        // One instance, already taken by a client that never lets go: every further open is busy.
        let holder = ClientOptions::new().open(&name).unwrap();
        server.connect().await.unwrap();
        let out = try_forward_at(&name, std::time::Duration::from_millis(150), &args(&["list"]), Path::new(".")).await;
        assert_eq!(out, Some(3));
        drop(holder);
    });
}

#[test]
fn a_second_server_takes_over_the_pipe_once_the_first_is_gone() {
    use tokio::net::windows::named_pipe::ClientOptions;
    let rt = time_rt();
    rt.block_on(async {
        let name = probe_pipe_name("takeover");
        let retry = std::time::Duration::from_millis(30);
        let first = tokio::spawn({
            let name = name.clone();
            async move { serve_pipe(&name, retry, |_| {}).await }
        });
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
        let (served_tx, mut served_rx) = tokio::sync::mpsc::unbounded_channel();
        // The pipe name is taken, so this one has to keep trying instead of giving up for good.
        let second = tokio::spawn({
            let name = name.clone();
            async move {
                serve_pipe(&name, retry, move |_| {
                    let _ = served_tx.send(());
                })
                .await
            }
        });
        tokio::time::sleep(std::time::Duration::from_millis(150)).await;
        first.abort();
        let _ = first.await;
        let mut got = false;
        for _ in 0..40 {
            if let Ok(client) = ClientOptions::new().open(&name) {
                drop(client);
                if tokio::time::timeout(std::time::Duration::from_millis(500), served_rx.recv()).await.is_ok() {
                    got = true;
                    break;
                }
            }
            tokio::time::sleep(std::time::Duration::from_millis(50)).await;
        }
        second.abort();
        assert!(got, "the second server must start answering once the first is gone");
    });
}

#[test]
fn a_client_that_hangs_up_before_it_is_accepted_does_not_end_the_server() {
    use tokio::net::windows::named_pipe::{ClientOptions, ServerOptions};
    let rt = time_rt();
    rt.block_on(async {
        let name = probe_pipe_name("hangup");
        let retry = std::time::Duration::from_millis(30);
        let server = ServerOptions::new().first_pipe_instance(true).create(&name).unwrap();
        // The client connects and goes away while nobody is in connect() yet.
        drop(ClientOptions::new().open(&name).unwrap());
        // Whether the vanished client counts as connected is up to the OS; either way the
        // loop must get a fresh instance back instead of ending.
        let (_connected, next) = accept_next(server, &name, retry).await;
        // The instance it hands back is a working one: a real client reaches it.
        let accepting = tokio::spawn(async move {
            let next = next;
            next.connect().await.map(|_| next)
        });
        let client = ClientOptions::new().open(&name).unwrap();
        assert!(accepting.await.unwrap().is_ok());
        drop(client);
    });
}

#[test]
fn a_second_launch_asks_a_starting_instance_again_instead_of_ending_it() {
    use tokio::net::windows::named_pipe::ServerOptions;
    let rt = time_rt();
    rt.block_on(async {
        let name = probe_pipe_name("starting");
        let first = ServerOptions::new().first_pipe_instance(true).create(&name).unwrap();
        let instance = tokio::spawn({
            let name = name.clone();
            async move {
                let mut server = first;
                // Answered instances stay open until the launch has read its answer.
                let mut answered = Vec::new();
                for resp in [show_ping_response(false, false, true), show_ping_response(true, false, false)] {
                    server.connect().await.unwrap();
                    read_frame(&mut server, MAX_FRAME_BYTES).await.unwrap();
                    let next = ServerOptions::new().create(&name).unwrap();
                    write_frame(&mut server, &serde_json::to_vec(&resp).unwrap()).await.unwrap();
                    answered.push(std::mem::replace(&mut server, next));
                }
                answered
            }
        });
        let wait = std::time::Duration::from_secs(10);
        let (_, frame) = ping_past_start(&name, wait, std::time::Duration::from_millis(10)).await.unwrap();
        assert!(frame.as_deref().is_some_and(show_ping_proves_life), "the answer after the start decides");
        drop(instance.await.unwrap());
    });
}

#[test]
fn a_changing_command_never_runs_beside_a_pipe_owner_it_does_not_trust() {
    use tokio::net::windows::named_pipe::ServerOptions;
    let rt = time_rt();
    rt.block_on(async {
        for (tag, argv, expected) in [
            ("foreign-write", &["settings", "set", "alwaysOnTop", "true", "--yes"][..], Some(3)),
            ("foreign-backup", &["backup", "create"][..], Some(3)),
            ("foreign-read", &["list"][..], None),
        ] {
            let name = probe_pipe_name(tag);
            let _server = ServerOptions::new().first_pipe_instance(true).create(&name).unwrap();
            let wait = std::time::Duration::from_millis(150);
            let out = try_forward_trusting(&name, wait, &args(argv), Path::new("."), |_| false).await;
            assert_eq!(out, expected, "{argv:?}");
        }
    });
}

#[test]
fn the_automation_guide_says_which_library_a_command_reaches() {
    let guide = include_str!("../../../docs/automation.md").replace("\r\n", "\n");
    assert!(guide.contains("The pipe belongs to your account, not to one copy of the app"));
}
