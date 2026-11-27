use super::*;
use crate::cli::Args;

pub(super) fn fmt2_scratch(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("{}-fmt2-{tag}", brand::SLUG));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

pub(super) fn fields_of(pairs: &[(&str, &str)]) -> HashMap<String, String> {
    pairs.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect()
}

// ---- Export filter graph ----

pub(super) fn graph_chars(s: &str) -> Vec<char> {
    s.chars().collect()
}

// Runs the token reader and reports the token with the index it stopped at.
pub(super) fn token_of(s: &str, term: &[char]) -> (String, usize) {
    let c = graph_chars(s);
    let mut i = 0usize;
    let t = av_token(&c, &mut i, term);
    (t, i)
}

pub(super) fn key_of(s: &str) -> (Option<String>, usize) {
    let c = graph_chars(s);
    let mut i = 0usize;
    let k = take_key(&c, &mut i);
    (k, i)
}

pub(super) fn graph_names(graph: &str) -> Vec<String> {
    parse_graph(graph).unwrap().into_iter().map(|f| f.name).collect()
}

pub(super) fn pos(v: &str) -> (Option<String>, String) {
    (None, v.to_string())
}

pub(super) fn kv(k: &str, v: &str) -> (Option<String>, String) {
    (Some(k.to_string()), v.to_string())
}

pub(super) fn graph_refusal(graph: &str) -> String {
    validate_export_graph(graph, &[], &[]).expect_err(graph)
}

pub(super) fn graph_path(p: &Path) -> String {
    let c = fs::canonicalize(p).unwrap().to_string_lossy().to_string();
    c.trim_start_matches(r"\\?\").replace('\\', "/").replace(':', r"\:")
}

// ---- Command-line argument checks ----

pub(super) fn cli_args(items: &[&str]) -> Args {
    let owned: Vec<String> = items.iter().map(|s| s.to_string()).collect();
    Args::new(&owned)
}

pub(super) const CLI_HINT: &str = "\nRun \"prompt-saver --help\" for the full command list.";

// ---- Backup names, dates and retention settings ----

pub(super) fn leap_year(y: i64) -> bool {
    y % 4 == 0 && (y % 100 != 0 || y % 400 == 0)
}

pub(super) fn month_length(y: i64, m: u8) -> u8 {
    match m {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        _ if leap_year(y) => 29,
        _ => 28,
    }
}

pub(super) fn gfs_settings(flag: Option<bool>, values: &[(&str, f64)]) -> Settings {
    let mut s = Settings::default();
    if let Some(f) = flag {
        s.ui_flags.insert("backupGfs".to_string(), f);
    }
    for (k, v) in values {
        s.ui_values.insert(k.to_string(), *v);
    }
    s
}

pub(super) fn gfs_tuple(c: GfsConfig) -> (usize, usize, usize, usize) {
    (c.daily, c.weekly, c.monthly, c.yearly)
}

// ---- Rotation on disk ----

pub(super) fn rotation_dir(tag: &str, names: &[&str]) -> PathBuf {
    let dir = fmt2_scratch(tag);
    for n in names {
        diff_writes_common::fake_snapshot(&dir, n);
    }
    dir
}

pub(super) fn rotation_left(dir: &Path) -> Vec<String> {
    let mut left: Vec<String> = fs::read_dir(dir).unwrap().flatten().map(|e| e.file_name().to_string_lossy().to_string()).collect();
    left.sort();
    left
}
