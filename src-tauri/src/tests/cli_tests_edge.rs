use super::*;

// ---- the pipe name is per account ----

#[test]
fn the_pipe_name_carries_the_account_sid() {
    let a = pipe_name_for(Some("S-1-5-21-1-2-3-1001"));
    let b = pipe_name_for(Some("S-1-5-21-1-2-3-1002"));
    assert_ne!(a, b, "two accounts never share a pipe name");
    assert!(a.starts_with(r"\\.\pipe\") && a.contains("S-1-5-21-1-2-3-1001") && a.ends_with("-cli"));
    assert_ne!(pipe_name_for(None), a);
    // Client and server both read the one derivation, and it is stable within a process.
    assert_eq!(pipe_name(), pipe_name());
    let sid = current_user_sid_string().expect("the test account has a SID");
    assert!(sid.starts_with("S-1-5-"), "{sid}");
    assert_eq!(pipe_name(), pipe_name_for(Some(&sid)));
}

#[test]
fn a_binary_sid_is_written_in_its_textual_form() {
    // S-1-5-21-1-2-3-1001: authority 5, five sub-authorities.
    let mut sid = vec![1u8, 5, 0, 0, 0, 0, 0, 5];
    for sub in [21u32, 1, 2, 3, 1001] {
        sid.extend_from_slice(&sub.to_le_bytes());
    }
    assert_eq!(sid_to_string(&sid).as_deref(), Some("S-1-5-21-1-2-3-1001"));
    assert_eq!(sid_to_string(&sid[..sid.len() - 1]), None, "a truncated SID is refused");
    assert_eq!(sid_to_string(&[]), None);
    let mut bad = sid.clone();
    bad[0] = 2;
    assert_eq!(sid_to_string(&bad), None, "an unknown revision is refused");
}

#[test]
fn a_write_refusal_names_the_unreadable_part() {
    assert!(locked_write_message(true).contains("failed to decrypt"));
    assert!(locked_write_message(false).contains("settings"));
    assert!(!locked_write_message(false).contains("decrypt"));
}

// ---- `screenshot` ----

#[test]
fn screenshot_is_a_command_without_arguments() {
    assert!(looks_like_cli(&args(&["screenshot"])));
    assert!(matches!(parse(&args(&["screenshot"])), Ok(Parsed::Run(Cmd::Screenshot))));
    parse_err(&["screenshot", "now"]);
    parse_err(&["screenshot", "--json"]);
}

#[test]
fn screenshot_help_names_the_command() {
    match parse(&args(&["screenshot", "--help"])) {
        Ok(Parsed::Help(text)) => {
            assert!(text.starts_with("prompt-saver screenshot"), "{text}");
            assert!(text.contains("region"), "{text}");
        }
        _ => panic!("screenshot --help must print its help"),
    }
}

#[test]
fn describe_lists_screenshot_as_a_command_that_changes_nothing() {
    let parsed: serde_json::Value = serde_json::from_str(&describe_json()).unwrap();
    let entry = parsed["commands"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["name"] == "screenshot")
        .expect("describe must list screenshot");
    assert_eq!(entry["mutating"], false);
    assert!(!entry["description"].as_str().unwrap().is_empty());
    assert!(!top_level_help().is_empty() && top_level_help().contains("screenshot"));
}

#[test]
fn a_screenshot_launch_with_no_instance_starts_the_app_instead_of_running_alone() {
    assert!(starts_app_for(&args(&["screenshot"])));
    for argv in [&["version"][..], &["list"], &["screenshot", "--help"], &["screenshot", "x"], &["lsit"], &[]] {
        assert!(!starts_app_for(&args(argv)), "{argv:?} must not start the app for a capture");
    }
}

#[test]
fn a_failed_capture_start_is_one_stderr_line_and_a_non_zero_exit() {
    assert_eq!(screenshot_answer(Ok(())), (0, String::new(), String::new()));
    let (code, stdout, stderr) = screenshot_answer(Err("could not freeze the screen".to_string()));
    assert_eq!(code, 3);
    assert!(stdout.is_empty());
    assert_eq!(stderr.lines().count(), 1);
    assert!(stderr.ends_with('\n'));
}

// ---- `edit-image <path>` ----

fn edit_image_scratch(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("ps-edit-image-{}-{}", tag, std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn edit_image_takes_exactly_one_path() {
    assert!(looks_like_cli(&args(&["edit-image", "a.png"])));
    match parse(&args(&["edit-image", "a.png"])) {
        Ok(Parsed::Run(Cmd::EditImage { path })) => assert_eq!(path, "a.png"),
        _ => panic!("edit-image <path> must parse"),
    }
    parse_err(&["edit-image"]);
    parse_err(&["edit-image", "a.png", "b.png"]);
    parse_err(&["edit-image", "a.png", "--json"]);
}

#[test]
fn edit_image_help_names_the_command_and_the_cold_start() {
    match parse(&args(&["edit-image", "--help"])) {
        Ok(Parsed::Help(text)) => {
            assert!(text.starts_with("prompt-saver edit-image <path>"), "{text}");
            assert!(text.contains("screenshot editor"), "{text}");
            assert!(text.contains("becomes the app and keeps running"), "{text}");
        }
        _ => panic!("edit-image --help must print its help"),
    }
}

#[test]
fn describe_lists_edit_image_as_a_command_that_changes_nothing() {
    let parsed: serde_json::Value = serde_json::from_str(&describe_json()).unwrap();
    let entry = parsed["commands"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["name"] == "edit-image")
        .expect("describe must list edit-image");
    assert_eq!(entry["mutating"], false);
    assert!(entry["usage"].as_str().unwrap().contains("<path>"));
    assert!(top_level_help().contains("edit-image"));
    assert!(describe_json().contains("edit-image"));
}

#[test]
fn a_missing_image_is_exit_2_with_one_stderr_line() {
    let dir = edit_image_scratch("missing");
    let (code, line) = check_image_arg(&dir, "nope.png").unwrap_err();
    assert_eq!(code, 2);
    assert!(line.contains("nope.png"), "{line}");
    assert!(!line.trim_end().contains('\n'), "{line}");
    // A folder is no image either, even with an image extension.
    std::fs::create_dir_all(dir.join("folder.png")).unwrap();
    assert_eq!(check_image_arg(&dir, "folder.png").unwrap_err().0, 2);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn an_image_with_another_extension_is_refused_before_any_window() {
    let dir = edit_image_scratch("ext");
    std::fs::write(dir.join("notes.txt"), b"x").unwrap();
    std::fs::write(dir.join("noext"), b"x").unwrap();
    for name in ["notes.txt", "noext"] {
        let (code, line) = check_image_arg(&dir, name).unwrap_err();
        assert_eq!(code, 1, "{name}");
        assert!(line.contains("png"), "{line}");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn every_supported_extension_resolves_against_the_callers_directory() {
    let dir = edit_image_scratch("ok");
    for ext in ["png", "jpg", "jpeg", "bmp", "webp", "gif", "PNG", "Jpeg"] {
        let name = format!("pic.{ext}");
        std::fs::write(dir.join(&name), b"x").unwrap();
        assert_eq!(check_image_arg(&dir, &name).unwrap(), dir.join(&name), "{ext}");
    }
    let abs = dir.join("pic.png");
    assert_eq!(check_image_arg(Path::new("Z:\\elsewhere"), &abs.to_string_lossy()).unwrap(), abs);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_network_path_is_refused_without_touching_the_host() {
    let (code, _) = check_image_arg(Path::new("C:\\"), "\\\\host.invalid\\share\\a.png").unwrap_err();
    assert_eq!(code, 4);
}

#[test]
fn an_edit_image_launch_with_no_instance_starts_the_app_instead_of_running_alone() {
    assert!(starts_app_for(&args(&["edit-image", "a.png"])));
    assert!(!starts_app_for(&args(&["edit-image"])));
    assert!(!starts_app_for(&args(&["edit-image", "--help"])));
    assert!(matches!(
        exec(&mut fixture_store(), Path::new("."), &Cmd::EditImage { path: "a.png".into() }, Path::new(".")).code,
        3
    ));
}

#[test]
fn the_pending_image_is_taken_once() {
    set_pending_edit_image("C:\\a.png".to_string());
    assert_eq!(take_pending_edit_image_path().as_deref(), Some("C:\\a.png"));
    assert_eq!(take_pending_edit_image_path(), None);
}

#[test]
fn a_client_that_never_writes_does_not_hold_the_request_read() {
    let rt = tokio::runtime::Builder::new_current_thread().enable_io().enable_time().build().unwrap();
    rt.block_on(async {
        let (_silent, mut server_side) = tokio::io::duplex(64);
        let got = read_request_frame(&mut server_side, std::time::Duration::from_millis(50)).await;
        assert!(got.is_none());
        let (mut client, mut server_side) = tokio::io::duplex(64);
        write_frame(&mut client, b"{}").await.unwrap();
        assert_eq!(read_request_frame(&mut server_side, std::time::Duration::from_millis(500)).await.as_deref(), Some(&b"{}"[..]));
    });
}

#[test]
fn a_non_unicode_argument_does_not_panic_the_tray_check() {
    use std::os::windows::ffi::OsStringExt;
    let odd = std::ffi::OsString::from_wide(&[0x66, 0xD800, 0x67]);
    assert!(!has_minimized_flag([odd.clone()]));
    assert!(has_minimized_flag([odd, std::ffi::OsString::from("--minimized")]));
    assert!(!has_minimized_flag(Vec::<std::ffi::OsString>::new()));
}

// The show-ping is only trusted from a pipe server that is a live process of this user.
#[test]
fn the_second_launch_ping_checks_the_pipe_owner_before_trusting_an_answer() {
    let src = include_str!("../cli_handshake.rs").replace("\r\n", "\n");
    let body = &src[src.find("async fn resolve_second_launch_async").unwrap()..];
    let body = &body[..body.find("\n}\n").unwrap()];
    let trust = body.find("forward_target_trusted(server_pid)").expect("the owner is checked");
    assert!(trust < body.find("write_frame(&mut client").unwrap(), "before the ping is sent");
    assert!(trust < body.find("show_ping_proves_life").unwrap(), "before the answer counts");
}
