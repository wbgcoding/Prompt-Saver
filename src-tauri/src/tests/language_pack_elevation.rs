use super::*;
use super::prompts_voice_common::*;

// The checks below compare multi-line source text; a checkout with Windows line endings
// must read the same as one with Unix endings.
macro_rules! source {
    ($path:literal) => {
        include_str!($path).replace("\r\n", "\n")
    };
}

#[cfg(windows)]
#[test]
fn ocr_elevated_capabilities_result_treats_an_unparseable_file_as_a_final_error() {
    let _serial = ELEVATION_REQUEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let nonce = ocr::start_request(ocr::CapKind::Ocr, ocr::CAPS_TAG);
    let path = ocr::caps_result_path(ocr::CapKind::Ocr, &nonce);
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    // The file only ever appears through an atomic move, so garbage is the answer, not a partial write.
    std::fs::write(&path, b"{\"Name\":\"Language.OC").unwrap();
    let result = ocr::elevated_capabilities_result(ocr::CapKind::Ocr);
    assert!(result.is_err());
    assert!(!path.exists(), "a final result is cleared so the dialog stops polling");
    assert!(ocr::pending_nonce(ocr::CapKind::Ocr, ocr::CAPS_TAG).is_none(), "the request ends with it");
}

#[cfg(windows)]
#[test]
fn ocr_elevated_capabilities_result_reads_an_empty_file_as_an_empty_list() {
    let _serial = ELEVATION_REQUEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let nonce = ocr::start_request(ocr::CapKind::Speech, ocr::CAPS_TAG);
    let path = ocr::caps_result_path(ocr::CapKind::Speech, &nonce);
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    std::fs::write(&path, "\u{feff}".as_bytes()).unwrap(); // a byte-order mark and nothing else
    match ocr::elevated_capabilities_result(ocr::CapKind::Speech) {
        Ok(Some(caps)) => assert!(caps.is_empty()),
        _ => panic!("expected an empty list"),
    }
    assert!(!path.exists());
}

#[cfg(windows)]
#[test]
fn ocr_elevated_capabilities_result_deletes_on_a_complete_error_payload() {
    let _serial = ELEVATION_REQUEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let nonce = ocr::start_request(ocr::CapKind::Speech, ocr::CAPS_TAG);
    let path = ocr::caps_result_path(ocr::CapKind::Speech, &nonce);
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    std::fs::write(&path, br#"{"error":"boom"}"#).unwrap();
    match ocr::elevated_capabilities_result(ocr::CapKind::Speech) {
        Err(e) => assert_eq!(e, "boom"),
        Ok(_) => panic!("expected an error"),
    }
    assert!(!path.exists(), "a terminal (error) result must be cleared, not left for a duplicate re-read");
}

#[cfg(windows)]
#[test]
fn ocr_and_speech_elevated_result_paths_never_collide() {
    let _serial = ELEVATION_REQUEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let a = ocr::start_request(ocr::CapKind::Ocr, ocr::CAPS_TAG);
    let b = ocr::start_request(ocr::CapKind::Speech, ocr::CAPS_TAG);
    assert_ne!(
        ocr::caps_result_path(ocr::CapKind::Ocr, &a),
        ocr::caps_result_path(ocr::CapKind::Speech, &b)
    );
}

#[cfg(windows)]
#[test]
fn an_elevated_result_is_only_believed_while_a_request_is_in_flight() {
    let _serial = ELEVATION_REQUEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    // The temp folder is writable by anything running as this user. With the
    // file name derived from the language tag (or the process id) another
    // process could drop a finished-looking result in ahead of time and the
    // app would report a language pack installed that was never installed.
    // Two nonces in a row must differ, and a file under a name nobody asked
    // for must be ignored outright.
    let first = ocr::start_request(ocr::CapKind::Ocr, ocr::CAPS_TAG);
    let second = ocr::start_request(ocr::CapKind::Ocr, ocr::CAPS_TAG);
    assert_ne!(first, second, "every elevated request needs its own name");
    assert!(first.len() >= 16, "too short to be unguessable: {first}");

    let planted = ocr::caps_result_path(ocr::CapKind::Ocr, &format!("planted-by-someone-else-{}", std::process::id()));
    if let Some(dir) = planted.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    std::fs::write(&planted, br#"{"error":"forged"}"#).unwrap();
    // `second` is the pending nonce and no file exists under it, so this is
    // "still running": the planted file must not be read at all.
    assert!(matches!(ocr::elevated_capabilities_result(ocr::CapKind::Ocr), Ok(None)));
    assert!(planted.exists(), "a file the app never asked for must be left untouched");
    let _ = std::fs::remove_file(&planted);
}

// DISM writing its unconditional startup log to %WINDIR%\Logs\DISM
// (unwritable without admin rights) was the actual cause of "jetzt
// prüfen" failing on a standard account: redirected into our own
// always-writable temp folder instead, single-quoted like every other
// embedded path in this file.
#[cfg(windows)]
#[test]
fn dism_log_args_redirects_into_our_own_writable_temp_dir() {
    let ocr = ocr::dism_log_args(ocr::CapKind::Ocr);
    let voice = ocr::dism_log_args(ocr::CapKind::Speech);
    assert!(ocr.contains("-LogPath '") && ocr.contains("-ScratchDirectory '"), "{ocr}");
    assert!(ocr.contains("-ocr-dism.log"), "{ocr}");
    assert!(voice.contains("-voice-dism.log"), "{voice}");
    assert_ne!(ocr, voice, "each kind must log to its own file, not share one");
}

// 177 part 3: whatever the real failure was (log path, a flat "needs
// elevation", anything else), the frontend always gets the SAME stable
// code: with the original text still attached, not silently dropped.
#[cfg(windows)]
#[test]
fn caps_elevation_error_keeps_the_stable_code_and_the_raw_text() {
    let wrapped = ocr::caps_elevation_error("Der Zugriff auf den Pfad wurde verweigert.");
    assert!(wrapped.starts_with("ocr-caps-need-elevation|"));
    assert!(wrapped.ends_with("Der Zugriff auf den Pfad wurde verweigert."));
}

// A cancelled or declined elevation dialog is always worth a retry --
// Windows lets that same credential prompt take a DIFFERENT
// administrator's password next time, so this account's own rights are
// not the last word. Only a Group Policy that denies the prompt outright
// (no dialog ever shown, to anyone) is genuinely final.
#[cfg(windows)]
#[test]
fn classify_elevation_refusal_treats_a_decline_as_retryable() {
    assert_eq!(ocr::classify_elevation_refusal(false), ocr::ElevationRefusal::Retryable);
}

#[cfg(windows)]
#[test]
fn classify_elevation_refusal_treats_a_policy_denial_as_final() {
    assert_eq!(ocr::classify_elevation_refusal(true), ocr::ElevationRefusal::PolicyBlocked);
}

#[cfg(windows)]
#[test]
fn strip_ps_banner_keeps_only_the_first_line() {
    assert_eq!(ocr::strip_ps_banner("  Access is denied.  "), "Access is denied.");
    assert_eq!(
        ocr::strip_ps_banner("Get-WindowsCapability : Access is denied.\nAt line:1 char:1\n+ ..."),
        "Get-WindowsCapability : Access is denied."
    );
    assert_eq!(ocr::strip_ps_banner(""), "");
}

#[cfg(windows)]
#[test]
fn a_hung_powershell_query_is_killed_at_its_deadline() {
    use std::os::windows::process::CommandExt;
    let mut cmd = std::process::Command::new("powershell.exe");
    cmd.args(["-NoProfile", "-NonInteractive", "-Command", "Start-Sleep -Seconds 60"]).creation_flags(0x0800_0000);
    let t = std::time::Instant::now();
    let res = ocr::run_with_deadline(cmd, std::time::Duration::from_millis(1500));
    assert_eq!(res, Err("timeout".to_string()));
    assert!(t.elapsed() < std::time::Duration::from_secs(20), "the child must not be waited out");
    let mut quick = std::process::Command::new("powershell.exe");
    quick.args(["-NoProfile", "-NonInteractive", "-Command", "Write-Output ok"]).creation_flags(0x0800_0000);
    assert_eq!(ocr::run_with_deadline(quick, std::time::Duration::from_secs(60)).map(|s| s.trim().to_string()), Ok("ok".to_string()));
}

// The elevated scripts' opening runs for real: a plain folder passes, a junction in its place
// (what an unelevated user could plant in the shared temp area) and a junction as the file to
// write both stop the script before it writes anything.
#[cfg(windows)]
#[test]
fn the_elevated_script_refuses_a_junction_as_its_target() {
    use std::os::windows::process::CommandExt;
    let root = std::env::temp_dir().join(format!("ps-elevguard-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    let (real, other, link) = (root.join("real"), root.join("other"), root.join("link"));
    fs::create_dir_all(&real).unwrap();
    fs::create_dir_all(&other).unwrap();
    let made = std::process::Command::new("cmd")
        .args(["/C", "mklink", "/J"]).arg(&link).arg(&other)
        .creation_flags(0x0800_0000).output().expect("cmd runs");
    assert!(made.status.success(), "the test junction could not be made");
    // exit code of the guard followed by a marker write, so a pass is also proven by the marker.
    let run = |dir: &Path, files: &[&Path]| -> bool {
        let marker = root.join(format!("marker-{}", dir.file_name().unwrap().to_string_lossy()));
        let _ = fs::remove_file(&marker);
        let script = format!("{}Set-Content -LiteralPath '{}' -Value ok\r\n", ocr::elevated_target_guard(dir, files), marker.display());
        let out = std::process::Command::new("powershell.exe")
            .args(["-NoProfile", "-NonInteractive", "-EncodedCommand", ocr::elevated_params(&script).unwrap().rsplit(' ').next().unwrap()])
            .creation_flags(0x0800_0000).output().expect("powershell runs");
        let wrote = marker.is_file();
        assert_eq!(out.status.success(), wrote, "exit code and marker agree: {}", String::from_utf8_lossy(&out.stderr));
        wrote
    };
    assert!(run(&real, &[&real.join("a.json.tmp"), &real.join("a.json")]), "a plain folder passes");
    assert!(!run(&link, &[]), "a junction in place of the folder is refused");
    assert!(!run(&root.join("missing"), &[]), "a missing folder is refused");
    // A file path that is itself a link: a junction stands in for it here.
    let file_link = real.join("a.json");
    let _ = fs::remove_file(&file_link);
    let made = std::process::Command::new("cmd")
        .args(["/C", "mklink", "/J"]).arg(&file_link).arg(&other)
        .creation_flags(0x0800_0000).output().expect("cmd runs");
    assert!(made.status.success());
    assert!(!run(&real, &[&real.join("a.json.tmp"), &file_link]), "a link as the file to write is refused");
    let _ = std::process::Command::new("cmd").args(["/C", "rmdir"]).arg(&link).creation_flags(0x0800_0000).output();
    let _ = std::process::Command::new("cmd").args(["/C", "rmdir"]).arg(&file_link).creation_flags(0x0800_0000).output();
    let _ = fs::remove_dir_all(&root);
}

// Both elevated scripts start with that guard, before any write or DISM call.
#[test]
fn both_elevated_scripts_start_with_the_target_guard() {
    let src = source!("../ocr.rs");
    for (name, first_call) in [("pub(super) fn install_language", "Add-WindowsCapability"), ("pub(super) fn elevate_capabilities", "Get-WindowsCapability")] {
        let body = src.split(name).nth(1).unwrap();
        let script = &body[body.find("let script = format!(").unwrap()..];
        let script = &script[..script.find("run_elevated_script").unwrap()];
        assert!(script.contains("\"{guard}try {{"), "{name}: the guard opens the script");
        assert!(script.contains("elevated_target_guard(&dism_temp_dir()"), "{name}");
        assert!(script.find("{guard}").unwrap() < script.find(first_call).unwrap(), "{name}");
    }
}

// DISM writes its log at a fixed name in the shared temp folder, so a link planted there ahead of
// time would redirect an elevated write: the guard of both scripts lists that very path.
#[test]
fn both_elevated_scripts_guard_the_dism_log_path() {
    let src = source!("../ocr.rs");
    for name in ["pub(super) fn install_language", "pub(super) fn elevate_capabilities"] {
        let body = src.split(name).nth(1).unwrap();
        let script = &body[body.find("let script = format!(").unwrap()..];
        let script = &script[..script.find("run_elevated_script").unwrap()];
        let guard_call = &script[script.find("elevated_target_guard(").unwrap()..];
        let guard_call = &guard_call[..guard_call.find('\n').unwrap()];
        assert!(script.contains("{logargs}"), "{name}: the script passes the log to DISM");
        assert!(guard_call.contains("dism_log_path("), "{name}: the guard lists the log path");
    }
    for kind in [ocr::CapKind::Ocr, ocr::CapKind::Speech] {
        let log = ocr::dism_log_path(kind).to_string_lossy().to_string();
        assert!(ocr::dism_log_args(kind).contains(&log), "the log DISM writes is the one the guard lists");
    }
}

// A plain account that Windows refuses the capability listing is an expected state: the script's
// marker, the HRESULT and the message in English and German all count, any other failure stays
// a logged fault.
#[cfg(windows)]
#[test]
fn elevation_required_listing_failure_is_told_apart_from_other_failures() {
    let need = ocr::caps_failure_is_elevation_required;
    assert!(need(ocr::CAPS_ELEVATION_MARKER));
    assert!(need("Get-WindowsCapability : Exception from HRESULT: 0x800702E4"));
    assert!(need("Get-WindowsCapability : The requested operation requires elevation."));
    assert!(need("Get-WindowsCapability : Die angeforderte Operation erfordert erhöhte Rechte."));
    assert!(need("Fehler: Dies erfordert erhöhten Rechten"));
    assert!(!need("Der Zugriff auf den Pfad wurde verweigert."));
    assert!(!need("timeout"));
    assert!(!need("PowerShell command failed"));
    assert!(!need(""));
}

#[test]
fn the_listing_script_checks_the_real_elevation_hresult() {
    assert_eq!(ocr::ELEVATION_REQUIRED_HRESULT, -2_147_024_156);
}

// The PowerShell child answers in the console code page unless told otherwise; the output is
// decoded as UTF-8, so an umlaut in a message (or in a language name) turned into U+FFFD.
#[cfg(windows)]
#[test]
fn powershell_output_keeps_umlauts_on_stdout_and_stderr() {
    let out = ocr::run_powershell_command("Write-Output ('erh' + [char]0xF6 + 'hte')").unwrap();
    assert_eq!(out.trim(), "erh\u{f6}hte");
    let err = ocr::run_powershell_command("[Console]::Error.WriteLine('Rechte f' + [char]0xFC + 'r M' + [char]0xE4 + 'rz'); exit 3").unwrap_err();
    assert_eq!(err, "Rechte f\u{fc}r M\u{e4}rz");
}

// A listing refusal whose umlaut was already lost to a wrong decode is still the expected state.
#[cfg(windows)]
#[test]
fn elevation_required_listing_failure_survives_a_lost_umlaut() {
    assert!(ocr::caps_failure_is_elevation_required("Get-WindowsCapability : Der angeforderte Vorgang erfordert erh\u{fffd}hte Rechte."));
}

// PowerShell text that does reach the crash log must be readable: every console script starts
// by switching the output to UTF-8 instead of the console code page.
#[cfg(windows)]
#[test]
fn powershell_scripts_start_with_a_utf8_output_switch() {
    assert!(ocr::PS_UTF8_PRELUDE.contains("[Console]::OutputEncoding"));
    assert!(ocr::PS_UTF8_PRELUDE.contains("UTF8Encoding"));
}
