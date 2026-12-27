use super::*;

// ---------- Second-launch handshake (a plain GUI start, not a CLI command) ----------
//
// A second launch that is not a CLI command pings the same pipe instead of trusting the
// single-instance plugin's unconditional forward-and-exit.

pub(super) const SHOW_PING: &str = "\0show-ping\0"; // never a valid subcommand or path
// A second launch that carried `--demo` / `--demo-off` and was handed off sends the request on
// afterwards in this form ([DEMO_REQUEST, "--demo" | "--demo-off"]), so the running instance can
// say why nothing changed. A separate request after the ping, never part of it: an older running
// build would read an extended ping as a command and look hung.
pub(super) const DEMO_REQUEST: &str = "\0demo-request\0";
pub(super) const SECOND_LAUNCH_TIMEOUT: std::time::Duration = std::time::Duration::from_millis(1500);

#[derive(Debug, PartialEq)]
pub(crate) enum LaunchDecision {
    // Nothing is listening: this launch is the primary instance.
    Primary,
    // The running instance answered: this launch is done.
    HandedOff,
    // The running instance did not answer in time and was taken over --
    // this launch continues on as the new primary instance.
    TookOver,
}

// The one-shot runtime the handshake runs on, shared by both branches below.
pub(super) fn runtime() -> std::io::Result<tokio::runtime::Runtime> {
    tokio::runtime::Builder::new_current_thread().enable_io().enable_time().build()
}

pub(crate) fn resolve_second_launch() -> LaunchDecision {
    let Ok(rt) = runtime() else {
        return LaunchDecision::HandedOff; // could not even try -- behave as before
    };
    rt.block_on(resolve_second_launch_async())
}

// Passes the demo start request among this launch's arguments on to the running instance that
// just took over the launch. Best effort: the instance is up, the answer carries nothing.
pub(crate) fn forward_demo_request(args: impl IntoIterator<Item = std::ffi::OsString>) {
    let Some(flag) = demo_request_flag(crate::demo::demo_launch_request(args)) else { return };
    let Ok(rt) = runtime() else { return };
    let argv = vec![DEMO_REQUEST.to_string(), flag.to_string()];
    let _ = rt.block_on(try_forward(&argv, Path::new("")));
}

// The start argument a request was made with, as it travels in the forwarded request.
pub(crate) fn demo_request_flag(request: Option<crate::demo::DemoLaunch>) -> Option<&'static str> {
    request.map(|r| match r {
        crate::demo::DemoLaunch::On => "--demo",
        crate::demo::DemoLaunch::Off => "--demo-off",
    })
}

// How long a second launch asks a starting instance again before it judges the answer like any
// other, and the pause between two asks.
const STARTING_INSTANCE_WAIT: std::time::Duration = std::time::Duration::from_secs(60);
const STARTING_PING_PAUSE: std::time::Duration = std::time::Duration::from_millis(250);

// Pings the running instance, again for as long as it answers that it is still starting. Gives the
// server's pid and its last answer (None = silent); Err is a decision reached without one.
pub(crate) async fn ping_past_start(
    name: &str,
    starting_wait: std::time::Duration,
    pause: std::time::Duration,
) -> Result<(Option<u32>, Option<Vec<u8>>), LaunchDecision> {
    let deadline = std::time::Instant::now() + starting_wait;
    loop {
        let (server_pid, frame) = ping_once(name).await?;
        if !frame.as_deref().is_some_and(show_ping_says_starting) || std::time::Instant::now() >= deadline {
            return Ok((server_pid, frame));
        }
        tokio::time::sleep(pause).await;
    }
}

async fn ping_once(name: &str) -> Result<(Option<u32>, Option<Vec<u8>>), LaunchDecision> {
    use tokio::net::windows::named_pipe::ClientOptions;
    // Only two outcomes end this launch: a clear answer (hand off) or a proven hang that was
    // ended (take over). Anything else (a busy pipe, a broken connection, an unidentifiable
    // process) falls through to Primary and leaves the decision to the single-instance plugin,
    // since exiting on a doubt would leave the user with no window.
    let connect_deadline = std::time::Instant::now() + SECOND_LAUNCH_TIMEOUT;
    let mut client = loop {
        match ClientOptions::new().open(name) {
            Ok(c) => break c,
            Err(e) if e.raw_os_error() == Some(ERROR_PIPE_BUSY) => {
                if std::time::Instant::now() >= connect_deadline {
                    return Err(LaunchDecision::Primary); // busy the whole window -- do not guess
                }
                tokio::time::sleep(std::time::Duration::from_millis(20)).await;
            }
            Err(_) => return Err(LaunchDecision::Primary), // nobody is listening
        }
    };
    // The pid is read off the still-connected handle, before anything can end the server and let
    // Windows hand the number to someone else.
    let server_pid = named_pipe_server_pid(&client);
    // A pipe server that is not a live process of this user (another account can create the pipe
    // first) must not be able to answer for the app: its "alive" would end every launch windowless.
    if !forward_target_trusted(server_pid) {
        return Err(LaunchDecision::Primary);
    }
    let req = PipeRequest { argv: vec![SHOW_PING.to_string()], cwd: String::new() };
    let Ok(bytes) = serde_json::to_vec(&req) else { return Err(LaunchDecision::Primary) };
    // Its own full budget: time spent waiting for a busy pipe must not shrink the window the
    // running instance gets to prove it is alive.
    let roundtrip = async {
        write_frame(&mut client, &bytes).await.ok()?;
        read_frame(&mut client, MAX_FRAME_BYTES).await.ok()
    };
    let frame = tokio::time::timeout(SECOND_LAUNCH_TIMEOUT, roundtrip).await.ok().flatten();
    Ok((server_pid, frame))
}

pub(super) async fn resolve_second_launch_async() -> LaunchDecision {
    let (server_pid, frame) = match ping_past_start(&pipe_name(), STARTING_INSTANCE_WAIT, STARTING_PING_PAUSE).await {
        Ok(answer) => answer,
        Err(decision) => return decision,
    };
    if frame.as_deref().is_some_and(show_ping_proves_life) {
        return LaunchDecision::HandedOff;
    }
    if wait_instead_of_terminate(frame.as_deref().is_some_and(show_ping_says_exiting)) {
        // Its exit handlers are still writing; once it is gone this launch is the primary instance.
        if let Some(pid) = server_pid {
            let gone = wait_for_process_exit(pid, EXITING_INSTANCE_WAIT_MS);
            append_crash_log(&format!("second launch: waited for an exiting instance (pid {pid}, gone={gone})"));
        }
        return LaunchDecision::Primary;
    }
    // Connected, but the main thread never reached the answer: a wedged instance (the answer goes
    // out before show_main does any work, so a slow or rebuilding window never looks like a hang).
    let Some(pid) = server_pid else { return LaunchDecision::Primary };
    match take_over_hung_instance(pid) {
        // Terminate and wait: TerminateProcess only asks. Racing ahead while the old process still
        // holds the single-instance mutex, the data-dir lock and the pipe would leave this launch
        // without a window.
        Some(ended) => {
            append_crash_log(&format!(
                "second launch: took over a hung running instance (pid {pid}, ended={ended})"
            ));
            if ended {
                LaunchDecision::TookOver
            } else {
                LaunchDecision::Primary // could not confirm it is gone -- let the plugin decide
            }
        }
        None => LaunchDecision::Primary,
    }
}

// Pure decision, independent of the pipe/timeout machinery: whether a second launch that
// failed to reach the running instance in time may end it and continue as primary. Never
// crosses a user or executable boundary; a hung process of someone else, or of a different
// build, is left alone.
pub(crate) fn should_take_over_hung_instance(answered_in_time: bool, same_user: bool, same_exe_path: bool) -> bool {
    !answered_in_time && same_user && same_exe_path
}

// Whether the process behind the pipe may receive a forwarded command: it must run as the same
// user. An unknown owner counts as not trusted.
pub(crate) fn forward_target_trusted(server_pid: Option<u32>) -> bool {
    server_pid.is_some_and(|pid| process_identity_check(pid).0)
}

// GetNamedPipeServerProcessId (Win32_System_Pipes) is not in this project's enabled `windows`
// crate features, so this one call stays a direct kernel32 binding, like a few other modules'
// user32/kernel32 calls.
pub(super) fn named_pipe_server_pid(client: &tokio::net::windows::named_pipe::NamedPipeClient) -> Option<u32> {
    use std::os::windows::io::AsRawHandle;
    #[link(name = "kernel32")]
    extern "system" {
        fn GetNamedPipeServerProcessId(pipe: isize, id: *mut u32) -> i32;
    }
    let mut pid = 0u32;
    let ok = unsafe { GetNamedPipeServerProcessId(client.as_raw_handle() as isize, &mut pid) != 0 };
    (ok && pid != 0).then_some(pid)
}

// (same_user, same_exe_path) for the process behind `pid`. Either half is false on any query
// failure; an unknown answer is never treated as a match.
pub(crate) fn process_identity_check(pid: u32) -> (bool, bool) {
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::System::Threading::{OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION};
    unsafe {
        let Ok(process) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else {
            return (false, false);
        };
        let answer = process_identity_of(process);
        let _ = CloseHandle(process);
        answer
    }
}

// The same answer for a process the caller already holds open (it needs PROCESS_QUERY_LIMITED_INFORMATION).
pub(super) fn process_identity_of(process: windows::Win32::Foundation::HANDLE) -> (bool, bool) {
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::Security::{EqualSid, GetTokenInformation, TokenUser, PSID, TOKEN_QUERY};
    use windows::Win32::System::Threading::{
        GetCurrentProcess, OpenProcessToken, QueryFullProcessImageNameW, PROCESS_NAME_WIN32,
    };
    // The Sid field of a queried TOKEN_USER points into its info buffer, so the buffer must
    // outlive every use of the pointer; it is returned together rather than as a bare PSID a
    // caller could dangle.
    unsafe fn token_user_sid(token: windows::Win32::Foundation::HANDLE) -> Option<(Vec<u8>, PSID)> {
        let mut needed = 0u32;
        let _ = unsafe { GetTokenInformation(token, TokenUser, None, 0, &mut needed) };
        if needed == 0 {
            return None;
        }
        let mut buf = vec![0u8; needed as usize];
        unsafe { GetTokenInformation(token, TokenUser, Some(buf.as_mut_ptr().cast()), needed, &mut needed).ok()? };
        let sid = unsafe { std::ptr::read_unaligned(buf.as_ptr().cast::<windows::Win32::Security::TOKEN_USER>()).User.Sid };
        Some((buf, sid))
    }

    unsafe {
        let mut name_buf = [0u16; 1024];
        let mut name_len = name_buf.len() as u32;
        let same_exe = QueryFullProcessImageNameW(process, PROCESS_NAME_WIN32, windows::core::PWSTR(name_buf.as_mut_ptr()), &mut name_len).is_ok()
            && std::env::current_exe().is_ok_and(|mine| {
                String::from_utf16_lossy(&name_buf[..name_len as usize]).eq_ignore_ascii_case(&mine.to_string_lossy())
            });

        let same_user = (|| -> Option<bool> {
            let mut their_token = windows::Win32::Foundation::HANDLE::default();
            OpenProcessToken(process, TOKEN_QUERY, &mut their_token).ok()?;
            let their_sid = token_user_sid(their_token);
            let _ = CloseHandle(their_token);
            let (_their_buf, their_sid) = their_sid?;

            let mut my_token = windows::Win32::Foundation::HANDLE::default();
            OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut my_token).ok()?;
            let my_sid = token_user_sid(my_token);
            let _ = CloseHandle(my_token);
            let (_my_buf, my_sid) = my_sid?;

            Some(EqualSid(their_sid, my_sid).is_ok())
        })()
        .unwrap_or(false);

        (same_user, same_exe)
    }
}

// Longest a second launch waits for an exiting instance to finish its flush.
pub(super) const EXITING_INSTANCE_WAIT_MS: u32 = 60_000;

// `true` when `pid` has exited within `wait_ms`. An unopenable process counts as not gone.
pub(crate) fn wait_for_process_exit(pid: u32, wait_ms: u32) -> bool {
    use windows::Win32::Foundation::{CloseHandle, WAIT_OBJECT_0};
    use windows::Win32::System::Threading::{OpenProcess, WaitForSingleObject, PROCESS_SYNCHRONIZE};
    unsafe {
        let Ok(process) = OpenProcess(PROCESS_SYNCHRONIZE, false, pid) else {
            return false;
        };
        let gone = WaitForSingleObject(process, wait_ms) == WAIT_OBJECT_0;
        let _ = CloseHandle(process);
        gone
    }
}

// Ends the hung instance `pid` when it is this user's own build, judged and ended on ONE open
// handle so the pid cannot be reused between the check and the kill. None = left alone, Some(true)
// only when the process has exited: the caller may not touch the mutex, data-dir lock or pipe the
// old instance owns until then.
pub(crate) fn take_over_hung_instance(pid: u32) -> Option<bool> {
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::System::Threading::{
        OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SYNCHRONIZE, PROCESS_TERMINATE,
    };
    unsafe {
        let Ok(process) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_TERMINATE | PROCESS_SYNCHRONIZE, false, pid) else {
            return None;
        };
        let (same_user, same_exe) = process_identity_of(process);
        let ended = should_take_over_hung_instance(false, same_user, same_exe).then(|| end_process(process));
        let _ = CloseHandle(process);
        ended
    }
}

// Ends the process behind `process` (PROCESS_TERMINATE | PROCESS_SYNCHRONIZE) and waits until it
// is really gone.
pub(crate) fn end_process(process: windows::Win32::Foundation::HANDLE) -> bool {
    use windows::Win32::Foundation::WAIT_OBJECT_0;
    use windows::Win32::System::Threading::{TerminateProcess, WaitForSingleObject};
    const EXIT_WAIT_MS: u32 = 3000;
    unsafe { TerminateProcess(process, 1).is_ok() && WaitForSingleObject(process, EXIT_WAIT_MS) == WAIT_OBJECT_0 }
}
