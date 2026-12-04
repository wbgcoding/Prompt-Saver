use super::*;

// Kept alive well past any scheduling stall of the parent test (it is killed by the parent as
// soon as the check is done) and spawned only as this same test binary re-invoking itself
// (see other_instance_running_detects_a_live_pid_and_prunes_a_dead_one below), so
// instance_pid_is_this_exe's image-path check has something genuinely matching current_exe()
// to find, not an unrelated process.
#[test]
#[ignore]
fn __sleep_helper_for_instance_test() {
    std::thread::sleep(std::time::Duration::from_secs(60));
}

// other_instance_running must tell a real second live process apart from
// the allowMultipleInstances setting: see its own comment for why the
// flag was not trustworthy evidence. Uses this test binary's own pid
// (always alive) as the "other" instance and a definitely-dead one (a
// huge pid unlikely to exist, plus this process's own pid is excluded so
// it can never see itself).
#[test]
#[cfg(windows)]
fn other_instance_running_detects_a_live_pid_and_prunes_a_dead_one() {
    use std::os::windows::process::CommandExt;
    let canonical = std::env::temp_dir().join(format!("{}-test-instance-registry-{}", brand::SLUG, std::process::id()));
    let _ = std::fs::remove_dir_all(&canonical);
    assert!(!other_instance_running(&canonical), "an empty/missing registry has nothing to find");

    register_running_instance(&canonical);
    assert!(
        !other_instance_running(&canonical),
        "a process must never count itself as a second instance"
    );

    // A pid a genuinely different copy of THIS exe holds right now: a
    // third review finding requires instance_pid_is_this_exe to confirm
    // the pid's image path, not merely that some process holds it, so
    // the "other" instance here must actually be this same test binary
    // re-invoked as a child, kept alive by the sleep helper above.
    let exe = std::env::current_exe().unwrap();
    let mut child = std::process::Command::new(&exe)
        .args(["tests::instance_detection::__sleep_helper_for_instance_test", "--exact", "--ignored", "--test-threads=1"])
        .creation_flags(0x0800_0000)
        .spawn()
        .unwrap();
    let other_pid = child.id();
    std::fs::write(instances_dir(&canonical).join(other_pid.to_string()), b"").unwrap();
    // A process that was just created has no image path to query for a moment, longer on a
    // loaded machine: wait for the detection instead of assuming it is instant.
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(20);
    let mut detected = other_instance_running(&canonical);
    while !detected && std::time::Instant::now() < deadline {
        std::thread::sleep(std::time::Duration::from_millis(50));
        detected = other_instance_running(&canonical);
    }
    assert!(detected, "a different LIVE copy of this exe must be detected");

    // An obviously stale entry (not a real pid on this machine) must be
    // pruned rather than perma-blocking every future enable/disable.
    std::fs::write(instances_dir(&canonical).join("999999999"), b"").unwrap();
    let _ = other_instance_running(&canonical); // one pass to prune it
    assert!(
        !instances_dir(&canonical).join("999999999").exists(),
        "a dead pid's marker must be pruned opportunistically"
    );

    let _ = child.kill();
    let _ = child.wait();
    unregister_running_instance(&canonical);
    assert!(
        !instances_dir(&canonical).join(std::process::id().to_string()).exists(),
        "unregister must remove this process's own marker"
    );

    let _ = std::fs::remove_dir_all(&canonical);
}

// A real second instance running from the exact same exe must still be
// recognized when only its casing differs (a fourth review finding:
// Windows paths are case-insensitive, an exact PathBuf == PathBuf compare
// is not). Uses this test binary's own current_exe() with an uppercased
// copy of its path string, since a real differently-cased path to the
// same file cannot be constructed portably in a test.
#[test]
fn same_exe_path_ignores_casing() {
    let exe = std::env::current_exe().unwrap();
    let upper = PathBuf::from(exe.to_string_lossy().to_uppercase());
    assert!(same_exe_path(&exe, &upper), "the same file with different casing must still match");
}

// Two genuinely different files must never match regardless of casing.
#[test]
fn same_exe_path_refuses_a_different_file() {
    let exe = std::env::current_exe().unwrap();
    let other = std::env::temp_dir().join(format!("{}-test-same-exe-path-unrelated-{}.exe", brand::SLUG, std::process::id()));
    assert!(!same_exe_path(&exe, &other));
}

// One fold helper decides whether two spellings name the same path: separator, case and the
// extended-length prefix must not matter, in every caller.
#[test]
fn fold_path_ignores_separator_case_and_extended_prefix() {
    let a = r"C:\Tools\App.EXE";
    assert_eq!(fold_path(a), fold_path("c:/tools/app.exe"));
    assert_eq!(fold_path(a), fold_path(r"\\?\C:\Tools\App.exe"));
    assert_ne!(fold_path(a), fold_path(r"C:\Tools\Other.exe"));
    assert!(same_program_path(a, "c:/TOOLS/app.exe"));
    assert!(!same_program_path(a, r"C:\Tools\Other.exe"));
}
