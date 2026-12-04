use super::source_scan::{fn_start, test_sources};

// The export generation counter is shared by every export, so a test that reserves a generation
// or cancels all running exports must hold EXPORT_GEN_TEST_LOCK from the top of its fn.
const RESERVING: [&str; 2] = ["VIDEO_EXPORT_GEN.fetch_add", "cancel_all_exports()"];

// True when `needle` at `pos` sits inside a string literal (an odd number of quotes before it).
fn in_string(line: &str, pos: usize) -> bool {
    line[..pos].matches('"').count() % 2 == 1
}

#[test]
fn every_test_that_reserves_an_export_generation_holds_the_shared_lock() {
    let mut checked = 0;
    let mut offenders = Vec::new();
    for (file, text) in test_sources() {
        if file == "export_gen_lock.rs" {
            continue;
        }
        let lines: Vec<&str> = text.lines().collect();
        for (i, line) in lines.iter().enumerate() {
            if line.trim_start().starts_with("//") {
                continue;
            }
            let reserves = RESERVING.iter().any(|n| line.find(n).is_some_and(|p| !in_string(line, p)));
            if !reserves {
                continue;
            }
            checked += 1;
            let start = fn_start(&lines, i).unwrap_or(0);
            let locked = lines[start..=i].iter().any(|l| l.contains("EXPORT_GEN_TEST_LOCK"));
            if !locked {
                offenders.push(format!("{file}:{}", i + 1));
            }
        }
    }
    assert!(checked >= 20, "the scan found only {checked} reserving lines, the pattern is broken");
    assert!(
        offenders.is_empty(),
        "take `let _gen = EXPORT_GEN_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());` first in: {offenders:?}"
    );
}
