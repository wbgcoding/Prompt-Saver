use super::*;
use std::os::windows::process::CommandExt;

// ---- the pipe server is created inside the runtime, never beside it ----

// Pins the platform fact install_server's shape rests on: a tokio named
// pipe registers with the runtime reactor as it is created, so creating
// the first server instance on the plain setup thread takes the whole
// process down before any window exists. Creating it inside the spawned
// task is what keeps the app startable.
#[test]
fn creating_a_pipe_server_outside_a_runtime_panics_but_works_inside_one() {
    use tokio::net::windows::named_pipe::ServerOptions;
    let name = format!(r"\\.\pipe\prompt-saver-reactor-probe-{}", std::process::id());

    let outside = {
        let previous = std::panic::take_hook();
        std::panic::set_hook(Box::new(|_| {})); // the panic here is the expected result
        let name = name.clone();
        let result = std::panic::catch_unwind(move || {
            let _ = ServerOptions::new().first_pipe_instance(true).create(&name);
        });
        std::panic::set_hook(previous);
        result
    };
    assert!(outside.is_err(), "a pipe server created off the runtime must panic");

    let rt = tokio::runtime::Builder::new_current_thread().enable_io().build().unwrap();
    rt.block_on(async {
        assert!(
            ServerOptions::new().first_pipe_instance(true).create(&name).is_ok(),
            "inside a runtime the same call must succeed"
        );
    });
}

// ---- a second launch never ends silently ----

#[test]
fn a_running_instance_that_answers_in_time_is_never_taken_over() {
    assert!(!should_take_over_hung_instance(true, true, true));
}

#[test]
fn a_silent_running_instance_is_taken_over_after_the_timeout() {
    assert!(should_take_over_hung_instance(false, true, true));
}

#[test]
fn a_different_executable_path_is_never_taken_over() {
    assert!(!should_take_over_hung_instance(false, true, false));
    assert!(!should_take_over_hung_instance(false, false, false));
}

#[test]
fn a_different_user_is_never_taken_over_even_at_the_same_path() {
    assert!(!should_take_over_hung_instance(false, false, true));
}

// The Win32 half of the same decision, against real processes: without
// this, a failing token or image-name query would silently turn every
// takeover into a no-op while the pure tests above stayed green.
#[test]
fn process_identity_check_recognises_this_process_and_rejects_a_foreign_exe() {
    let (same_user, same_exe) = process_identity_check(std::process::id());
    assert!(same_user, "this process must count as the same user");
    assert!(same_exe, "this process must count as the same executable");

    let mut child = std::process::Command::new("cmd.exe")
        .args(["/c", "ping -n 20 127.0.0.1 >nul"])
        .creation_flags(0x0800_0000)
        .spawn()
        .expect("a child process to compare against");
    let (child_user, child_exe) = process_identity_check(child.id());
    let _ = child.kill();
    let _ = child.wait();
    assert!(child_user, "a child started by this test runs as the same user");
    assert!(!child_exe, "a different executable must never count as the same one");
}

// A forward goes only to a pipe server that is a live process of this user.
#[test]
fn forwarding_needs_a_known_same_user_pipe_owner() {
    assert!(forward_target_trusted(Some(std::process::id())));
    assert!(!forward_target_trusted(None));
    assert!(!forward_target_trusted(Some(0)));
}

#[test]
fn terminating_a_process_waits_until_it_is_really_gone() {
    let mut child = std::process::Command::new("cmd.exe")
        .args(["/c", "ping -n 60 127.0.0.1 >nul"])
        .creation_flags(0x0800_0000)
        .spawn()
        .expect("a child process to end");
    let pid = child.id();
    let handle = unsafe {
        windows::Win32::System::Threading::OpenProcess(
            windows::Win32::System::Threading::PROCESS_TERMINATE | windows::Win32::System::Threading::PROCESS_SYNCHRONIZE,
            false,
            pid,
        )
    }
    .expect("a handle to the child");
    let ended = end_process(handle);
    unsafe {
        let _ = windows::Win32::Foundation::CloseHandle(handle);
    }
    assert!(ended, "the child must be reported as ended");
    // A foreign executable is left alone, judged on the handle that would have ended it.
    let mut other = std::process::Command::new("cmd.exe")
        .args(["/c", "ping -n 20 127.0.0.1 >nul"])
        .creation_flags(0x0800_0000)
        .spawn()
        .expect("a second child process");
    let verdict = take_over_hung_instance(other.id());
    let still_running = other.try_wait().expect("wait").is_none();
    let _ = other.kill();
    let _ = other.wait();
    assert_eq!(verdict, None);
    assert!(still_running, "a process of another executable must survive");
    // Reported gone means gone: the handle is signalled, so a wait here
    // returns at once instead of blocking for the ping's remaining minute.
    assert!(child.try_wait().expect("wait").is_some(), "the process must already be reaped");
}

// One redirected stream leaves the other two to the console, and keeps the redirect.
#[test]
fn only_the_missing_standard_handles_go_to_the_console() {
    assert_eq!(handles_to_replace([false, true, false]), [true, false, true], "stdout redirected");
    assert_eq!(handles_to_replace([false, false, true]), [true, true, false], "stderr redirected");
    assert_eq!(handles_to_replace([true, true, true]), [false; 3]);
    let src = include_str!("../cli_launch.rs");
    let attach = &src[src.find("fn attach_parent_console_if_needed").unwrap()..];
    assert!(attach.contains("handles_to_replace("), "the launch decides per handle");
}

#[test]
fn a_launch_that_becomes_the_app_leaves_the_callers_console_first() {
    let src = include_str!("../cli_launch.rs");
    let body = &src[src.find("fn dispatch_from_launch_args").unwrap()..];
    let stays = &body[..body.find("Some(run_standalone(").unwrap()];
    let becomes_app = stays.rfind("return None;").unwrap();
    assert!(stays[..becomes_app].contains("detach_parent_console();"));
}
