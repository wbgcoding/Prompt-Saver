use super::*;

// ---- Prompt folders as Markdown ----

pub(super) fn sync_test_prompt() -> Prompt {
    let mut p = sync_blank_prompt("p1".into());
    p.name = "Test prompt".into();
    p.color = "#7c5cff".into();
    p.tags = vec!["Work".into(), "draft".into()];
    p.notes = "a private note".into();
    p.text = "Hello\nWorld".into();
    p
}

// ---- Multi-instance crash simulation ----
//
// The whole round, driven against two instances sharing a folder, lives in
// md_sync_multi.rs. This helper is the cheaper per-file variant: it replays the poll's own
// per-file sequence (parse -> apply content -> apply placement -> normalize) against a real
// temp directory, so interleaving it under two independent (Vec<Prompt>, Settings) pairs
// stands in for two instances syncing through the same cloud folder. Normalizing after
// every single file (finer grain than the real once-per-batch) makes this the STRICTER
// case.
pub(super) fn poll_apply(prompts: &mut Vec<Prompt>, settings: &mut Settings, content: &str, stem: &str) {
    let fields = parse_frontmatter(content).filter(|(f, _)| md_is_ours(f)).map(|(f, _)| f);
    match prompts.iter().position(|p| p.id == stem) {
        Some(idx) => {
            if let Some(updated) = apply_md_to_prompt(&prompts[idx], content) {
                prompts[idx] = updated;
            }
            if let Some(f) = fields.as_ref() {
                apply_md_placement(settings, stem, f);
            }
        }
        None => {
            let Some(np) = apply_md_to_prompt(&sync_blank_prompt(stem.to_string()), content) else { return };
            prompts.push(np);
            if let Some(f) = fields.as_ref() {
                apply_md_placement(settings, stem, f);
            }
        }
    }
    let ids: Vec<String> = prompts.iter().map(|p| p.id.clone()).collect();
    let view_ids: Vec<String> = settings.views.iter().map(|v| v.id.clone()).collect();
    sync_normalize_tile_folders(&mut settings.tile_folders, &ids, &view_ids);
    sync_normalize_float_folders(&mut settings.float_folders, &ids);
}

// ---- The folder the files live in, and letting go of an old one ----

pub(super) fn sync_tmp_dir(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("ps-sync-{tag}-{}", gen_id()));
    fs::create_dir_all(&dir).unwrap();
    dir
}

// Writes a file with exactly the header md_is_ours() demands.
pub(super) fn write_ours(dir: &Path, name: &str, text: &str) {
    fs::write(dir.join(name), format!("---\nname: n\ncolor: \ntags: \nnotes: \n---\n{text}\n")).unwrap();
}

// The main window's JavaScript as one text: the module list in tests/ui_sources.json
// (concatenation order), read at run time so a module added there is picked up.
pub(super) fn main_window_js() -> String {
    let root = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..");
    let list = std::fs::read_to_string(root.join("tests").join("ui_sources.json")).expect("tests/ui_sources.json");
    let list: serde_json::Value = serde_json::from_str(&list).expect("ui_sources.json parses");
    list["main_window_modules"]
        .as_array()
        .expect("main_window_modules is a list")
        .iter()
        .map(|name| {
            let name = name.as_str().expect("module name");
            std::fs::read_to_string(root.join("ui").join(name)).unwrap_or_else(|e| panic!("ui/{name}: {e}"))
        })
        .collect::<Vec<_>>()
        .join("\n")
}

pub(super) fn sync_apply_store(prompts: Vec<Prompt>, trash: Vec<Prompt>) -> Store {
    Store { prompts, trash, settings: Settings::default(), prompts_locked: false, search_index: Default::default(), written: Default::default() }
}

pub(super) fn sync_apply(store: &mut Store, stem: &str, content: String, is_new: bool) -> (bool, bool) {
    sync_poll_apply(store, vec![(stem.to_string(), content, is_new)], &[], &mut |_, _, _| {})
}

pub(super) fn sync_conflict_copies(dir: &Path, id: &str) -> usize {
    fs::read_dir(dir)
        .unwrap()
        .flatten()
        .filter(|e| e.file_name().to_string_lossy().starts_with(&format!("{id}.conflict-")))
        .count()
}

pub(super) fn sync_legacy_md(p: &Prompt) -> String {
    prompt_to_md_impl(p, &SyncPlacement::default(), true)
}

// Backdates a path's mtime so a staleness check sees it as old. FILE_FLAG_BACKUP_
// SEMANTICS is what lets Windows open a directory handle at all here.
pub(super) fn backdate(path: &std::path::Path, age: Duration) {
    use std::os::windows::fs::OpenOptionsExt;
    const FILE_FLAG_BACKUP_SEMANTICS: u32 = 0x0200_0000;
    let f = std::fs::OpenOptions::new()
        .write(true)
        .custom_flags(FILE_FLAG_BACKUP_SEMANTICS)
        .open(path)
        .unwrap();
    let old = SystemTime::now() - age;
    f.set_times(std::fs::FileTimes::new().set_modified(old)).unwrap();
}

// A snip preview or an update stage dir surviving a crash/abnormal exit is
// never cleaned by anything else: must be swept at the next startup. But
// NOT a fresh one: PROMPT_SAVER_ALLOW_MULTI lets a second launch run this
// same sweep while a concurrently open instance still has its own snip preview
// in active use, so only files older than STALE_TEMP_FILE_AGE are fair game.
pub(super) fn staging_test_dir(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("ps-stage-{}-{}-{}", tag, std::process::id(), gen_id()));
    fs::create_dir_all(&d).unwrap();
    d
}

// Every production source file of the crate: src/*.rs except the test file,
// each cut at its own inline test module, in name order, with \n line ends.
// The structural checks below read this instead of one fixed file, so they
// keep finding a function after it moves to another file of the crate.
pub(super) fn production_sources() -> String {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut files: Vec<PathBuf> = fs::read_dir(&dir)
        .expect("read the src dir")
        .map(|e| e.expect("src dir entry").path())
        .filter(|p| p.extension().is_some_and(|x| x == "rs"))
        .collect();
    files.sort();
    let mut out = String::new();
    for f in &files {
        let text = fs::read_to_string(f).expect("read a source file").replace("\r\n", "\n");
        let cut = text.find("\n#[cfg(test)]\nmod tests {").map_or(text.len(), |i| i + 1);
        out.push_str(&text[..cut]);
        out.push('\n');
    }
    out
}

// A temp root of its own for one sweep test. The sweeps look at every file
// carrying the app's prefixes, so a folder shared between tests (or between two
// test runs, or left over from an earlier one) lets one test's files change
// another's counts; a fresh folder per test keeps each sweep to its own files.
pub(super) fn sweep_test_root(name: &str) -> PathBuf {
    let root = std::env::temp_dir().join(format!("ps-sweeptest-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(&root).unwrap();
    root
}
