use super::*;

// ---------- Named pipe transport ----------
//
// The single-instance plugin (see run()) forwards a second launch's argv to the running
// instance but has no channel for an answer. This pipe is that channel, and the second
// process uses it for the whole round trip, keeping control of its own exit code instead of
// fighting the plugin's unconditional exit(0).

// The pipe namespace is machine-wide, so the name carries the account's SID: another local user
// cannot create the pipe first and receive this user's command line or answer its second-launch
// ping. Client and server both go through `pipe_name`, so they always agree. If the SID cannot
// be read, the plain name is used on both sides; the server-identity check still applies.
pub(crate) fn pipe_name() -> String {
    static NAME: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    NAME.get_or_init(|| pipe_name_for(current_user_sid_string().as_deref())).clone()
}

pub(crate) fn pipe_name_for(sid: Option<&str>) -> String {
    match sid {
        Some(sid) => format!(r"\\.\pipe\{}-{}-cli", crate::brand::IDENTIFIER, sid),
        None => format!(r"\\.\pipe\{}-cli", crate::brand::IDENTIFIER),
    }
}

// The textual form (`S-1-5-21-...`) of a binary SID: revision, then the 48-bit big-endian
// identifier authority, then each 32-bit little-endian sub-authority. `None` for anything that
// is not a well-formed SID.
pub(crate) fn sid_to_string(sid: &[u8]) -> Option<String> {
    let (&revision, rest) = sid.split_first()?;
    let (&count, rest) = rest.split_first()?;
    let count = count as usize;
    if revision != 1 || count == 0 || count > 15 || rest.len() != 6 + 4 * count {
        return None;
    }
    let authority = rest[..6].iter().fold(0u64, |acc, b| (acc << 8) | u64::from(*b));
    let mut out = format!("S-{revision}-{authority}");
    for chunk in rest[6..].as_chunks::<4>().0 {
        out.push('-');
        out.push_str(&u32::from_le_bytes(*chunk).to_string());
    }
    Some(out)
}

pub(crate) fn current_user_sid_string() -> Option<String> {
    use windows::Win32::Foundation::{CloseHandle, HANDLE};
    use windows::Win32::Security::{GetLengthSid, GetTokenInformation, TokenUser, TOKEN_QUERY, TOKEN_USER};
    use windows::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};
    unsafe {
        let mut token = HANDLE::default();
        OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token).ok()?;
        let mut needed = 0u32;
        let _ = GetTokenInformation(token, TokenUser, None, 0, &mut needed);
        let mut buf = vec![0u8; needed as usize];
        let got = needed != 0
            && GetTokenInformation(token, TokenUser, Some(buf.as_mut_ptr().cast()), needed, &mut needed).is_ok();
        let _ = CloseHandle(token);
        if !got {
            return None;
        }
        let sid = std::ptr::read_unaligned(buf.as_ptr().cast::<TOKEN_USER>()).User.Sid;
        let len = GetLengthSid(sid) as usize;
        sid_to_string(std::slice::from_raw_parts(sid.0.cast::<u8>(), len))
    }
}

pub(crate) const MAX_FRAME_BYTES: usize = 16 * 1024 * 1024;
// Windows' busy-pipe error code (ERROR_PIPE_BUSY), retried rather than read as "nobody is
// listening".
pub(crate) const ERROR_PIPE_BUSY: i32 = 231;
pub(crate) const ERROR_FILE_NOT_FOUND: i32 = 2;

#[derive(serde::Serialize, serde::Deserialize)]
pub(super) struct PipeRequest {
    pub(super) argv: Vec<String>,
    pub(super) cwd: String,
}

#[derive(serde::Serialize, serde::Deserialize)]
pub(crate) struct PipeResponse {
    pub(crate) code: i32,
    pub(crate) stdout: String,
    pub(crate) stderr: String,
}

pub(crate) async fn write_frame<W: tokio::io::AsyncWrite + Unpin>(w: &mut W, bytes: &[u8]) -> std::io::Result<()> {
    use tokio::io::AsyncWriteExt;
    let len = u32::try_from(bytes.len()).map_err(|_| std::io::Error::new(std::io::ErrorKind::InvalidInput, "frame too large"))?;
    w.write_all(&len.to_le_bytes()).await?;
    w.write_all(bytes).await?;
    w.flush().await
}

pub(crate) async fn read_frame<R: tokio::io::AsyncRead + Unpin>(r: &mut R, max: usize) -> std::io::Result<Vec<u8>> {
    use tokio::io::AsyncReadExt;
    let mut len_buf = [0u8; 4];
    r.read_exact(&mut len_buf).await?;
    let len = u32::from_le_bytes(len_buf) as usize;
    if len > max {
        return Err(std::io::Error::new(std::io::ErrorKind::InvalidData, "frame too large"));
    }
    let mut buf = vec![0u8; len];
    r.read_exact(&mut buf).await?;
    Ok(buf)
}

// What opening the pipe failed with, as far as the launch's next step is concerned.
#[derive(Debug, PartialEq)]
pub(crate) enum OpenFailure {
    // Every server instance is serving someone: an instance exists, so the command must not run
    // beside it.
    Busy,
    // No pipe: no instance of this user runs, so the command runs standalone.
    NoInstance,
    // Anything else does not rule out a running instance; running standalone beside one would
    // have two processes writing the database. A refused open belongs here: the name carries the
    // user's SID, so it is this user's own app, started as administrator.
    Unreachable,
}

pub(crate) fn classify_open_failure(code: Option<i32>) -> OpenFailure {
    match code {
        Some(ERROR_PIPE_BUSY) => OpenFailure::Busy,
        Some(ERROR_FILE_NOT_FOUND) => OpenFailure::NoInstance,
        _ => OpenFailure::Unreachable,
    }
}

// How long a launch waits for a busy pipe before it gives up with exit 3.
pub(super) const FORWARD_BUSY_WAIT: std::time::Duration = std::time::Duration::from_secs(5);

// Tries the already-running instance. `None` means no instance of this user is listening and
// the caller falls back to standalone. `Some(code)` means this is the launch's exit code: an
// answer that was printed, or exit 3 when an instance may be running but could not be used.
pub(super) async fn try_forward(argv: &[String], cwd: &Path) -> Option<i32> {
    try_forward_at(&pipe_name(), FORWARD_BUSY_WAIT, argv, cwd).await
}

pub(crate) async fn try_forward_at(name: &str, busy_wait: std::time::Duration, argv: &[String], cwd: &Path) -> Option<i32> {
    try_forward_trusting(name, busy_wait, argv, cwd, forward_target_trusted).await
}

pub(crate) async fn try_forward_trusting(
    name: &str,
    busy_wait: std::time::Duration,
    argv: &[String],
    cwd: &Path,
    trusted: impl Fn(Option<u32>) -> bool,
) -> Option<i32> {
    use tokio::net::windows::named_pipe::ClientOptions;
    let deadline = std::time::Instant::now() + busy_wait;
    let mut client = loop {
        match ClientOptions::new().open(name) {
            Ok(c) => break c,
            Err(e) => match classify_open_failure(e.raw_os_error()) {
                OpenFailure::Busy => {
                    if std::time::Instant::now() >= deadline {
                        errln(format_args!("prompt-saver: the running instance is busy and did not accept the command within 5 seconds"));
                        return Some(3);
                    }
                    tokio::time::sleep(std::time::Duration::from_millis(50)).await;
                }
                OpenFailure::NoInstance => return None,
                OpenFailure::Unreachable => {
                    errln(format_args!("prompt-saver: could not reach the running instance: {e}"));
                    return Some(3);
                }
            },
        }
    };
    // The argv (paths, passwords of an import) goes only to a server of this same user. Any other
    // owner of the pipe name is not the app, but it keeps the app from serving the name, so a
    // running instance cannot be ruled out: only a command that writes nothing runs standalone.
    if !trusted(named_pipe_server_pid(&client)) {
        if !run_cmd_of(argv).is_some_and(|cmd| writes_data_folder(&cmd)) {
            return None;
        }
        errln(format_args!("prompt-saver: the command pipe is held by another account or program, so a running instance cannot be ruled out; nothing was changed"));
        return Some(3);
    }
    let req = PipeRequest { argv: argv.to_vec(), cwd: cwd.to_string_lossy().to_string() };
    let bytes = serde_json::to_vec(&req).ok()?;
    match exchange(&mut client, &bytes, FORWARD_HANDOFF, FORWARD_RESULT_WAIT).await {
        Forwarded::Answer(resp) => {
            if !resp.stdout.is_empty() {
                out(format_args!("{}", resp.stdout));
            }
            if !resp.stderr.is_empty() {
                err(format_args!("{}", resp.stderr));
            }
            Some(resp.code)
        }
        // The running instance never took the request, so nothing ran: the store is unreachable from
        // here for now, like a foreign machine's fresh data-dir lock (exit 3).
        Forwarded::NotHandedOver => {
            errln(format_args!("prompt-saver: the running instance did not accept the command within 5 seconds"));
            Some(3)
        }
        Forwarded::Closed => {
            errln(format_args!("prompt-saver: the running instance closed the connection without an answer; the command may or may not have run"));
            Some(3)
        }
        Forwarded::TimedOut => {
            errln(format_args!("prompt-saver: no result after 10 minutes; the command may still be running in the running instance"));
            Some(3)
        }
    }
}

// How long writing the request into the pipe may take, and how long the finished
// command is waited for afterwards (a backup, restore or export can run long).
pub(crate) const FORWARD_HANDOFF: std::time::Duration = std::time::Duration::from_secs(5);
pub(crate) const FORWARD_RESULT_WAIT: std::time::Duration = std::time::Duration::from_secs(10 * 60);

pub(crate) enum Forwarded {
    Answer(PipeResponse),
    NotHandedOver,
    Closed,
    TimedOut,
}

// One request/answer round over a connected pipe: the hand-off is bounded by
// `handoff`; once the request is written, the answer is awaited for up to `wait`.
pub(crate) async fn exchange<S: tokio::io::AsyncRead + tokio::io::AsyncWrite + Unpin>(
    pipe: &mut S,
    request: &[u8],
    handoff: std::time::Duration,
    wait: std::time::Duration,
) -> Forwarded {
    match tokio::time::timeout(handoff, write_frame(pipe, request)).await {
        Ok(Ok(())) => {}
        _ => return Forwarded::NotHandedOver,
    }
    match tokio::time::timeout(wait, read_frame(pipe, MAX_FRAME_BYTES)).await {
        Ok(Ok(bytes)) => match serde_json::from_slice::<PipeResponse>(&bytes) {
            Ok(resp) => Forwarded::Answer(resp),
            Err(_) => Forwarded::Closed,
        },
        Ok(Err(_)) => Forwarded::Closed,
        Err(_) => Forwarded::TimedOut,
    }
}

// Started once from run()'s setup(), independent of the single-instance plugin.
// `first_pipe_instance` makes a second app instance's attempt to start a second server fail
// cleanly (relevant with PROMPT_SAVER_ALLOW_MULTI set), so only one copy answers the pipe.
// A tokio named-pipe handle registers with the runtime's reactor when created, so creating
// one on the plain setup() thread would panic the process before a window exists. The first
// server instance is therefore created inside the spawned task, like every later one.
pub(crate) fn install_server(app: &AppHandle) {
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        serve_pipe(&pipe_name(), SERVER_RETRY, move |connected| {
            let app2 = app.clone();
            tauri::async_runtime::spawn(async move { handle_connection(connected, app2).await });
        })
        .await
    });
}

// How long the server waits before it tries to create a pipe instance again.
pub(super) const SERVER_RETRY: std::time::Duration = std::time::Duration::from_secs(3);

// The accept loop. It never ends for the life of the process: a pipe nobody serves sends every
// command line call to a standalone run beside the live app. A first instance that cannot be
// created yet (another copy of the app owns the name, and may quit later) is retried, a client
// that hangs up before it is accepted costs only that one instance, and a failed create backs off.
pub(crate) async fn serve_pipe(
    name: &str,
    retry: std::time::Duration,
    mut on_connection: impl FnMut(tokio::net::windows::named_pipe::NamedPipeServer),
) {
    use tokio::net::windows::named_pipe::ServerOptions;
    let mut server = loop {
        match ServerOptions::new().first_pipe_instance(true).create(name) {
            Ok(s) => break s,
            Err(_) => tokio::time::sleep(retry).await,
        }
    };
    loop {
        let (connected, next) = accept_next(server, name, retry).await;
        server = next;
        if let Some(connected) = connected {
            on_connection(connected);
        }
    }
}

// Waits for one client on `server`. Gives back the connected instance (None when the client hung
// up before it was accepted, which is no reason to stop serving) and the fresh instance to wait on
// next. The next instance is queued before the connected one is handed off, so a client that
// arrives while a request runs is accepted at once instead of racing a busy pipe.
pub(crate) async fn accept_next(
    server: tokio::net::windows::named_pipe::NamedPipeServer,
    name: &str,
    retry: std::time::Duration,
) -> (
    Option<tokio::net::windows::named_pipe::NamedPipeServer>,
    tokio::net::windows::named_pipe::NamedPipeServer,
) {
    use tokio::net::windows::named_pipe::ServerOptions;
    let connected = server.connect().await.is_ok();
    let next = loop {
        match ServerOptions::new().create(name) {
            Ok(s) => break s,
            Err(_) => tokio::time::sleep(retry).await,
        }
    };
    (connected.then_some(server), next)
}

// A client that connects and never writes must not hold a pipe instance and a task forever.
pub(crate) async fn read_request_frame<R: tokio::io::AsyncRead + Unpin>(r: &mut R, wait: std::time::Duration) -> Option<Vec<u8>> {
    tokio::time::timeout(wait, read_frame(r, MAX_FRAME_BYTES)).await.ok()?.ok()
}

pub(super) async fn handle_connection(mut pipe: tokio::net::windows::named_pipe::NamedPipeServer, app: AppHandle) {
    let Some(req_bytes) = read_request_frame(&mut pipe, FORWARD_HANDOFF).await else { return };
    let Ok(req) = serde_json::from_slice::<PipeRequest>(&req_bytes) else { return };
    if req.argv == [SHOW_PING.to_string()] {
        respond_to_show_ping(&mut pipe, &app).await;
        return;
    }
    if req.argv.first().map(String::as_str) == Some(DEMO_REQUEST) {
        crate::demo::note_forwarded_demo_request(&app, req.argv.iter().skip(1).map(std::ffi::OsString::from));
        if let Ok(bytes) = serde_json::to_vec(&PipeResponse { code: 0, stdout: String::new(), stderr: String::new() }) {
            let _ = write_frame(&mut pipe, &bytes).await;
        }
        return;
    }
    let (code, stdout, stderr, restart) = run_in_process_deferred(&app, req.argv, PathBuf::from(req.cwd)).await;
    let resp = PipeResponse { code, stdout, stderr };
    let answer = async {
        if let Ok(bytes) = serde_json::to_vec(&resp) {
            let _ = write_frame(&mut pipe, &bytes).await;
        }
    };
    answer_then_restart(answer, restart, || app.restart()).await;
}

// A second GUI launch's proof that this instance is alive, not just accepting connections.
// The answer is sent from inside the main thread's own closure (queuing always succeeds even
// when the main thread is wedged; see the tray-window comment above). It is sent before
// show_main does its work, because raising a window or rebuilding a missing one can outlast
// the launch side's patience, and a slow window is not a hung process. Reaching the closure
// is the liveness proof.
pub(super) async fn respond_to_show_ping(pipe: &mut tokio::net::windows::named_pipe::NamedPipeServer, app: &AppHandle) {
    // An orderly exit is answered from here, not from the main thread: that thread is busy in the
    // exit handler (part saves, settings and sync flush) and would never reach the closure below.
    let mut exiting = EXITING.load(Ordering::SeqCst);
    // The same while the app starts: the main thread is still in setup.
    let starting = !STARTED.load(Ordering::SeqCst);
    let mut reached = false;
    if !exiting && !starting {
        let (tx, mut rx) = tokio::sync::oneshot::channel();
        let app2 = app.clone();
        let queued = app
            .run_on_main_thread(move || {
                let _ = tx.send(());
                show_main(&app2);
            })
            .is_ok();
        // The closure never running (an event loop already closed while the process is still in its
        // exit handlers) is no proof of life, and an answer of success would end the new launch
        // without any window. The wait re-checks the exit flag, so an exit that starts after the
        // closure was queued is still reported as an exit; the launch side enforces its own timeout.
        if queued {
            loop {
                match tokio::time::timeout(std::time::Duration::from_millis(50), &mut rx).await {
                    Ok(r) => {
                        reached = r.is_ok();
                        break;
                    }
                    Err(_) if EXITING.load(Ordering::SeqCst) => {
                        exiting = true;
                        break;
                    }
                    Err(_) => {}
                }
            }
        }
    }
    let resp = show_ping_response(reached, exiting, starting);
    if let Ok(bytes) = serde_json::to_vec(&resp) {
        let _ = write_frame(pipe, &bytes).await;
    }
}

// Set once the process has started its orderly exit (the exit request or the exit event).
pub(super) static EXITING: AtomicBool = AtomicBool::new(false);

pub(crate) fn mark_exiting() {
    EXITING.store(true, Ordering::SeqCst);
}

// Set by the first main-thread turn after setup. The pipe is served before that.
static STARTED: AtomicBool = AtomicBool::new(false);

pub(crate) fn mark_started() {
    STARTED.store(true, Ordering::SeqCst);
}

pub(super) const PING_EXITING: i32 = 2;
pub(super) const PING_STARTING: i32 = 3;

pub(crate) fn show_ping_response(reached_main_thread: bool, exiting: bool, starting: bool) -> PipeResponse {
    let code = if exiting {
        PING_EXITING
    } else if starting {
        PING_STARTING
    } else if reached_main_thread {
        0
    } else {
        1
    };
    PipeResponse { code, stdout: String::new(), stderr: String::new() }
}

// Only a success answer proves the instance is alive and showing itself.
pub(crate) fn show_ping_proves_life(frame: &[u8]) -> bool {
    serde_json::from_slice::<PipeResponse>(frame).map(|r| r.code == 0).unwrap_or(false)
}

// The running instance is flushing on its way out: it has to finish, never be terminated.
pub(crate) fn show_ping_says_exiting(frame: &[u8]) -> bool {
    serde_json::from_slice::<PipeResponse>(frame).map(|r| r.code == PING_EXITING).unwrap_or(false)
}

// The running instance is alive but not yet able to show itself.
pub(crate) fn show_ping_says_starting(frame: &[u8]) -> bool {
    serde_json::from_slice::<PipeResponse>(frame).map(|r| r.code == PING_STARTING).unwrap_or(false)
}

// A second launch waits for an instance that announced its exit instead of ending it; only a
// silent one is treated as hung.
pub(crate) fn wait_instead_of_terminate(answer_says_exiting: bool) -> bool {
    answer_says_exiting
}
