use super::*;

// A fresh, empty scratch folder for one test: `ps-test-<area>-<tag>-<pid>` below the temp
// folder. `area` names the test file's topic and `tag` the test, so two tests never share one.
pub(super) fn scratch_dir(area: &str, tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("ps-test-{area}-{tag}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("scratch dir");
    dir
}

// Writes a one-byte file (and any missing parent folders) and returns its path as text.
pub(super) fn touch(path: &Path) -> String {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).expect("parent");
    }
    fs::write(path, b"x").expect("file");
    path.to_string_lossy().to_string()
}
