use super::*;

// Every test source file as (file name, text with Unix line endings), for the checks that scan
// the tests themselves.
pub(super) fn test_sources() -> Vec<(String, String)> {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("src").join("tests");
    let mut files: Vec<(String, String)> = fs::read_dir(&dir)
        .unwrap()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().and_then(|e| e.to_str()) == Some("rs"))
        .map(|p| (p.file_name().unwrap().to_string_lossy().into_owned(), fs::read_to_string(&p).unwrap().replace("\r\n", "\n")))
        .collect();
    files.sort();
    files
}

// The line of the `fn` that holds line `at`.
pub(super) fn fn_start(lines: &[&str], at: usize) -> Option<usize> {
    (0..=at).rev().find(|&i| {
        let t = lines[i].trim_start();
        !t.starts_with("//") && (t.starts_with("fn ") || t.contains(" fn "))
    })
}

// The name of the `fn` that holds line `at`, with the attribute and comment lines above it.
pub(super) fn enclosing_fn(lines: &[&str], at: usize) -> Option<(String, Vec<String>)> {
    let start = fn_start(lines, at)?;
    let t = lines[start].trim_start();
    let name = t.split("fn ").nth(1)?.split('(').next()?.trim().to_string();
    let attrs = (0..start)
        .rev()
        .map(|i| lines[i].trim_start())
        .take_while(|l| l.starts_with("#[") || l.starts_with("//"))
        .map(str::to_string)
        .collect();
    Some((name, attrs))
}

// A test that writes the real clipboard replaces what the user has copied (and lands in the
// clipboard history and any running clipboard watcher), so it only runs on the VM
// (`cargo test --lib real_clipboard -- --ignored`, so it carries that name part and the filter
// runs nothing else). The tests that take the clipboard lock are exactly those.
#[test]
fn every_real_clipboard_test_is_ignored() {
    let needle = ["CLIPBOARD_TEST_LOCK", ".lock("].concat();
    let mut checked = 0;
    let mut offenders = Vec::new();
    for (file, text) in test_sources() {
        if file == "source_scan.rs" {
            continue;
        }
        let lines: Vec<&str> = text.lines().collect();
        for (i, line) in lines.iter().enumerate() {
            if !line.contains(&needle) {
                continue;
            }
            checked += 1;
            match enclosing_fn(&lines, i) {
                Some((name, attrs)) if name.contains("real_clipboard") && attrs.iter().any(|a| a.starts_with("#[ignore")) => {}
                Some((name, _)) => offenders.push(format!("{file}::{name}")),
                None => offenders.push(format!("{file}:{}", i + 1)),
            }
        }
    }
    assert!(checked >= 5, "the scan found only {checked} clipboard tests, the pattern is broken");
    assert!(offenders.is_empty(), "these write the real clipboard and need #[ignore = \"...\"] and real_clipboard in the name: {offenders:?}");
}
