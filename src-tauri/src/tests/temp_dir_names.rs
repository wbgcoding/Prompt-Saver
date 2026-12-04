use super::source_scan::test_sources;

// Two `cargo test` runs at once (another checkout, a second terminal) share the temp folder, so
// a test folder or file with a fixed name collides with the other run's. Every name a test makes
// there carries the process id.
const UNIQUE_MARKERS: [&str; 3] = ["process::id", "gen_id()", "pid"];

// Paths a test only builds and never creates, or the app's real temp folder name under test.
const NOT_CREATED: [(&str, &str); 6] = [
    ("pick_history_failed_writes.rs", "import_grant_probe_once.json"),
    ("pick_history_failed_writes.rs", "import_grant_probe_other.json"),
    ("util_helpers.rs", "util-scrub-x.log"),
    ("util_helpers.rs", "util-scrub-y.log"),
    ("temp_sweeps_video_folder.rs", "brand::TEMP_DIR"),
    ("shots.rs", "Screenshot-missing-file.png"),
];

#[test]
fn every_test_temp_name_carries_the_process_id() {
    let slug_name = "format!(\"{}-";
    let mut checked = 0;
    let mut offenders = Vec::new();
    for (file, text) in test_sources() {
        if file == "temp_dir_names.rs" {
            continue;
        }
        let lines: Vec<&str> = text.lines().collect();
        for (i, line) in lines.iter().enumerate() {
            let slug_named = line.contains(slug_name) && line.contains("brand::SLUG");
            let temp_joined = line.contains("temp_dir().join(");
            if !slug_named && !temp_joined {
                continue;
            }
            checked += 1;
            // The id may sit on the lines around it (a multi-line format!, or a name built just above).
            let near = lines[i.saturating_sub(1)..(i + 4).min(lines.len())].join("\n");
            let unique = UNIQUE_MARKERS.iter().any(|m| near.contains(m));
            let exempt = NOT_CREATED.iter().any(|(f, needle)| *f == file && line.contains(needle));
            if !unique && !exempt {
                offenders.push(format!("{file}:{}: {}", i + 1, line.trim()));
            }
        }
    }
    assert!(checked > 60, "the scan found only {checked} temp names, the pattern is broken");
    assert!(offenders.is_empty(), "add std::process::id() to these names:\n{}", offenders.join("\n"));
}
