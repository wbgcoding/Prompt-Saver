use super::data_lock_common::DdlockGuard;
use crate::cli::*;
use crate::{
    db_conn_at, db_write_prompts, db_write_prompts_and_trash, db_write_settings, ui_value_stored,
    valid_scope, Prompt, Store, WrittenRows,
};
use std::path::{Path, PathBuf};

// A write command claims the data folder through the process-wide lock state the data-lock
// tests also drive, so every standalone run here holds their serial guard.
fn run_standalone_with(resolve_dir: impl FnOnce() -> PathBuf, argv: &[String], cwd: &Path) -> i32 {
    let _g = DdlockGuard::capture();
    crate::cli::run_standalone_with(resolve_dir, argv, cwd)
}

#[path = "cli_tests_launch.rs"]
mod launch;

#[path = "cli_tests_commands.rs"]
mod commands;

#[path = "cli_tests_standalone.rs"]
mod standalone;

#[path = "cli_tests_pipe.rs"]
mod pipe;

#[path = "cli_tests_dispatch.rs"]
mod dispatch;

#[path = "cli_tests_manifest.rs"]
mod manifest;

#[path = "cli_tests_flags.rs"]
mod flags;

#[path = "cli_tests_edge.rs"]
mod edge;

// A directory under the system temp folder, unique per test, removed on
// drop: the CLI's own store lives in a real folder (portable/APPDATA
// resolution is bypassed entirely by pointing db_conn_at/do_backup_at at
// it directly), so nothing here ever touches the real Prompt Saver data.
struct TempDir(PathBuf);
impl TempDir {
    fn new(tag: &str) -> Self {
        let dir = std::env::temp_dir().join(format!(
            "prompt-saver-clitest-{tag}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        TempDir(dir)
    }
    fn path(&self) -> &Path {
        &self.0
    }
}
impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn mk_prompt(id: &str, name: &str, text: &str, tags: &[&str], favorite: bool) -> Prompt {
    Prompt {
        id: id.to_string(),
        name: name.to_string(),
        text: text.to_string(),
        color: String::new(),
        image: String::new(),
        show_image: false,
        copy_image: false,
        file_path: String::new(),
        pdf_page: 0,
        icon_path: String::new(),
        caption: String::new(),
        caption_size: 0,
        font: String::new(),
        font_size: 0,
        favorite,
        tags: tags.iter().map(|s| (*s).to_string()).collect(),
        notes: String::new(),
        hotkey: String::new(),
        hotkey_paste: String::new(),
        trashed_at: 0,
        variants: Vec::new(),
        rotate_mode: String::new(),
        rotate_auto: false,
        media_duration_ms: 0,
        media_width: 0,
        media_height: 0,
        media_size_bytes: 0,
        image_text: String::new(),
        secret: false,
    }
}

fn fixture_store() -> Store {
    let mut store = Store {
        prompts: Vec::new(),
        trash: Vec::new(),
        settings: crate::Settings::default(),
        prompts_locked: false,
        search_index: Default::default(),
        written: std::cell::RefCell::new(WrittenRows::new()),
    };
    store.settings.views.push(crate::View {
        id: "v1".to_string(),
        name: "Main".to_string(),
        cols: 5,
        rows: 4,
        layouts: std::collections::HashMap::new(),
        color: String::new(),
        members: Vec::new(),
        sync_ids: Vec::new(),
    });
    store.settings.active_view = "v1".to_string();
    store.prompts.push(mk_prompt("p1", "Alpha", "alpha text", &["work"], true));
    store.prompts.push(mk_prompt("p2", "Beta", "beta text", &[], false));
    store
}

fn args(items: &[&str]) -> Vec<String> {
    items.iter().map(|s| (*s).to_string()).collect()
}

fn run_cmd(store: &mut Store, dir: &Path, items: &[&str]) -> Outcome {
    let parsed = parse(&args(items)).unwrap_or_else(|e| panic!("expected {items:?} to parse: {e}"));
    let cmd = match parsed {
        Parsed::Run(c) => c,
        Parsed::Help(_) => panic!("expected a command, got help for {items:?}"),
    };
    exec(store, dir, &cmd, Path::new("."))
}

fn parse_err(items: &[&str]) {
    let argv = args(items);
    assert!(parse(&argv).is_err(), "expected {items:?} to fail parsing");
}
