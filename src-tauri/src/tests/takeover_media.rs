use super::*;

macro_rules! source {
    ($path:literal) => {
        include_str!($path).replace("\r\n", "\n")
    };
}

// An installed library with one attachment and one recording, and the folder that adopts it.
fn installed_and_portable(tag: &str) -> (PathBuf, PathBuf) {
    let root = scratch_dir("takeover", tag);
    let (src, dst) = (root.join("installed"), root.join("portable"));
    fs::create_dir_all(&src).unwrap();
    fs::create_dir_all(&dst).unwrap();
    Connection::open(src.join("data.db")).unwrap().execute_batch("CREATE TABLE t(x)").unwrap();
    touch(&src.join("files").join("a.png"));
    touch(&src.join("recordings").join("rec-1.mp4"));
    (src, dst)
}

#[test]
fn an_adopted_library_brings_its_attachments_and_points_at_them() {
    let (src, dst) = installed_and_portable("media");
    let mut landed = false;
    copy_media_subdirs(&src, &dst).unwrap();
    copy_live_store_files(&src, &dst, &mut landed).unwrap();
    let file = src.join("files").join("a.png").to_string_lossy().to_string();
    let take = src.join("recordings").join("rec-1.mp4").to_string_lossy().to_string();
    let mut prompts = vec![Prompt { file_path: file, icon_path: take, ..Default::default() }];
    rebase_store_media(&mut prompts, &mut [], &mut Settings::default(), &src, &dst);
    for path in [&prompts[0].file_path, &prompts[0].icon_path] {
        assert!(Path::new(path).starts_with(&dst) && Path::new(path).is_file(), "{path}");
    }
}

#[test]
fn a_failed_attachment_copy_leaves_the_current_library_as_it_was() {
    let (src, dst) = installed_and_portable("fail");
    fs::write(dst.join("data.db"), b"current").unwrap();
    fs::create_dir_all(dst.join("files")).unwrap();
    fs::write(dst.join("files").join("a.png"), b"other content").unwrap();
    assert!(copy_media_subdirs(&src, &dst).is_err());
    assert_eq!(fs::read(dst.join("data.db")).unwrap(), b"current");
    assert_eq!(fs::read(dst.join("files").join("a.png")).unwrap(), b"other content");
}

#[test]
fn every_command_that_replaces_the_store_rearms_what_reads_it() {
    let takeover = source!("../data_cmds.rs");
    let body = takeover.split("pub(crate) fn takeover_apply").nth(1).unwrap().split("\n}\n").next().unwrap();
    let steps = ["copy_media_subdirs(", "copy_live_store_files(", "*store = fresh", "rebase_live_store_media(", "rebase_edit_state(", "apply_capture_tools_state(&app)", "refresh_after_store_swap(&app)"];
    let at: Vec<usize> = steps.iter().map(|s| body.find(s).unwrap_or_else(|| panic!("takeover misses {s}"))).collect();
    assert!(at.windows(2).all(|w| w[0] < w[1]), "{at:?}");
    let moved = source!("../snip_data_move.rs");
    let adopted = moved.split("if adopted {\n        // The folder already held").nth(1).unwrap().split("\n    }\n").next().unwrap();
    assert!(adopted.contains("apply_capture_tools_state(app)") && adopted.contains("refresh_after_store_swap(app)"));
}
