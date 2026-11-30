use std::fs;
use std::path::Path;

// A plain `#[tauri::command]` runs on the thread that owns the window's message loop, so one that
// touches the store, the database or the disk freezes the whole interface while it waits. Those
// are declared `#[tauri::command(async)]` (a worker thread); a plain one may only read memory.

// What makes a handler body slow or contended: the store lock, a database handle, settings
// writes, the data-folder lookup (it reads the redirect file) and any direct file access.
const BLOCKING_MARKERS: &[&str] = &[
    "State<Db>",
    "State<'_, Db>",
    "db_conn",
    "save_settings",
    "persist_store",
    "data_dir(",
    "backups_dir(",
    "sync_default_dir(",
    "fs::",
    "File::",
    "read_to_string",
    "CrashLogLock",
    "sweep_clip_export_temp",
];

fn plain_commands(src: &str) -> Vec<(String, String)> {
    let src = src.replace("\r\n", "\n");
    let mut found = Vec::new();
    let marker = "#[tauri::command]\n";
    let mut from = 0;
    while let Some(rel) = src[from..].find(marker) {
        let after = from + rel + marker.len();
        from = after;
        let rest = &src[after..];
        let Some(fn_at) = rest.find("fn ") else { continue };
        if rest[..fn_at].contains("async") {
            continue;
        }
        let name: String = rest[fn_at + 3..].chars().take_while(|c| c.is_alphanumeric() || *c == '_').collect();
        let Some(open) = rest[fn_at..].find("{\n").map(|o| fn_at + o) else { continue };
        let mut depth = 0usize;
        let mut end = open;
        for (i, c) in rest[open..].char_indices() {
            match c {
                '{' => depth += 1,
                '}' => {
                    depth -= 1;
                    if depth == 0 {
                        end = open + i;
                        break;
                    }
                }
                _ => {}
            }
        }
        found.push((name, rest[fn_at..end].to_string()));
    }
    found
}

#[test]
fn plain_commands_do_no_store_database_or_file_work() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut checked = 0;
    let mut offenders = Vec::new();
    for entry in fs::read_dir(&dir).unwrap().flatten() {
        let path = entry.path();
        if path.extension().and_then(|e| e.to_str()) != Some("rs") {
            continue;
        }
        let src = fs::read_to_string(&path).unwrap();
        for (name, body) in plain_commands(&src) {
            checked += 1;
            if let Some(m) = BLOCKING_MARKERS.iter().find(|m| calls(&body, m)) {
                offenders.push(format!("{}::{name} uses `{m}`", path.file_name().unwrap().to_string_lossy()));
            }
        }
    }
    assert!(checked > 40, "the scan found only {checked} plain commands, the pattern is broken");
    assert!(offenders.is_empty(), "make these #[tauri::command(async)]: {offenders:?}");
}

#[test]
fn the_scan_sees_a_plain_command_that_locks_the_store() {
    let sample = "#[tauri::command]\npub(crate) fn bad(state: State<Db>) -> u32 {\n    1\n}\n\n#[tauri::command(async)]\nfn ok(state: State<Db>) {\n}\n";
    let found = plain_commands(sample);
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].0, "bad");
    assert!(found[0].1.contains("State<Db>"));
}

// The install pollers run every few seconds while a language pack installs. Their file reads sit in
// the callee, which the scan above cannot see, so they are pinned here.
#[test]
fn the_install_pollers_run_off_the_ui_thread() {
    let src = fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("src").join("ocr_cmds.rs")).unwrap().replace("\r\n", "\n");
    for name in ["ocr_install_result", "speech_install_result"] {
        let want = format!("#[tauri::command(async)]\npub(crate) fn {name}(");
        assert!(src.contains(&want), "{name} is polled on a timer and reads a temp file: it must be async");
    }
}

// `marker` as a whole name: `data_dir(` must not match inside `unreachable_data_dir(`.
fn calls(body: &str, marker: &str) -> bool {
    body.match_indices(marker).any(|(i, _)| {
        !marker.starts_with(|c: char| c.is_alphabetic() || c == '_') || !body[..i].ends_with(|c: char| c.is_alphanumeric() || c == '_')
    })
}
