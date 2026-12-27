use super::*;
use std::collections::HashSet;
use super::prompts_voice_common::PICK_HISTORY_LOCK;

fn prompt_with(file: &str, icon: &str) -> Prompt {
    Prompt { file_path: file.to_string(), icon_path: icon.to_string(), ..Default::default() }
}

// The static scope allows nothing: every folder and file a window shows is allowed at run time
// by the app, so a subverted page cannot ask for an arbitrary path on the disk.
#[test]
fn the_static_asset_scope_allows_nothing_and_denies_the_sidecars() {
    fn wild(pat: &str, name: &str) -> bool {
        match pat.split_once('*') {
            None => pat == name,
            Some((head, tail)) => {
                name.strip_prefix(head).is_some_and(|rest| (0..=rest.len()).any(|i| rest.is_char_boundary(i) && wild(tail, &rest[i..])))
            }
        }
    }
    fn covers(pattern: &str, path: &str) -> bool {
        let Some(rest) = pattern.strip_prefix("**/") else { return false };
        if let Some(dir) = rest.strip_suffix("/**") {
            path.split('/').any(|seg| seg == dir)
        } else {
            path.rsplit('/').next().is_some_and(|name| wild(rest, name))
        }
    }
    let conf: serde_json::Value = serde_json::from_str(include_str!("../../tauri.conf.json")).expect("tauri.conf.json parses");
    let scope = &conf["app"]["security"]["assetProtocol"]["scope"];
    assert!(scope["allow"].as_array().expect("an allow list").is_empty(), "no path is allowed statically");
    let deny: Vec<&str> = scope["deny"].as_array().expect("a deny list").iter().filter_map(|v| v.as_str()).collect();
    for path in [
        "D:/Videos/Prompt Saver/rec.keys.json",
        "D:/Videos/Prompt Saver/rec.cam.json",
        "C:/Users/Public/example/AppData/Roaming/Prompt-Saver/keys.json",
        "C:/Users/Public/example/AppData/Roaming/Prompt-Saver/cam.json",
        // copies a restore, a superseding load and a folder move leave beside the store
        "C:/Users/Public/example/AppData/Roaming/Prompt-Saver/prompts.json.pre-restore-1760000000000",
        "C:/Users/Public/example/AppData/Roaming/Prompt-Saver/settings.json.pre-restore-1760000000000",
        "C:/Users/Public/example/AppData/Roaming/Prompt-Saver/prompts.json.superseded-1760000000000",
        "C:/Users/Public/example/AppData/Roaming/Prompt-Saver/settings.json.copying",
    ] {
        assert!(deny.iter().any(|p| covers(p, path)), "asset scope must deny {path}");
    }
}

#[test]
fn media_dirs_lists_data_recording_and_temp_once_without_empties() {
    let data = PathBuf::from("D:/data");
    let temp = PathBuf::from("D:/tmp");
    let dirs = crate::asset_scope::media_dirs(&data, "E:/takes", &temp, None);
    assert_eq!(dirs, vec![data.clone(), PathBuf::from("E:/takes"), temp.join(brand::TEMP_DIR)]);
    // A recording folder equal to the data folder is not listed twice.
    let same = crate::asset_scope::media_dirs(&data, "D:/data", &temp, None);
    assert_eq!(same, vec![data.clone(), temp.join(brand::TEMP_DIR)]);
    // An empty data folder is dropped.
    let none = crate::asset_scope::media_dirs(Path::new(""), "E:/takes", &temp, None);
    assert_eq!(none, vec![PathBuf::from("E:/takes"), temp.join(brand::TEMP_DIR)]);
}

#[test]
fn prompt_asset_paths_skips_empty_repeated_and_refused_paths() {
    let prompts = [
        prompt_with("D:/a.png", "D:/icon.png"),
        prompt_with("D:/a.png", "  "),
        prompt_with("", ""),
        prompt_with("//host/share/x.png", "D:/b.png"),
    ];
    let refused = |raw: &str| raw.starts_with("//");
    let got = crate::asset_scope::asset_paths_of(prompts.iter(), &refused);
    assert_eq!(got, vec!["D:/a.png", "D:/icon.png", "D:/b.png"]);
}

#[test]
fn first_sighting_reports_a_key_only_once() {
    let mut seen: HashSet<String> = HashSet::new();
    assert!(crate::asset_scope::first_sighting(&mut seen, "k".to_string()));
    assert!(!crate::asset_scope::first_sighting(&mut seen, "k".to_string()));
    assert!(crate::asset_scope::first_sighting(&mut seen, "other".to_string()));
}

// The data folder counts as an app folder for the trust check, so the previews also refuse what the
// asset protocol's own deny list names (store files, backups, key and camera sidecars): the deny
// list is asked, not copied, and it still names the files that hold the user's data.
#[test]
fn the_previews_refuse_what_the_asset_deny_list_forbids() {
    let src = include_str!("../images.rs").replace("\r\n", "\n");
    for sig in ["pub(crate) async fn load_image_file(", "pub(crate) async fn pdf_preview(", "pub(crate) async fn attachment_text_preview("] {
        let start = src.find(sig).unwrap_or_else(|| panic!("{sig} exists"));
        let body = &src[start..];
        let body = &body[..body.find("\n}\n").expect("function end")];
        let trusted = body.find("source_trusted_now(").unwrap_or_else(|| panic!("{sig} checks the trust"));
        let forbidden = body.find("preview_forbidden(").unwrap_or_else(|| panic!("{sig} asks the deny list"));
        assert!(trusted < forbidden, "{sig}: the deny list is asked after the trust check");
    }
    let scope = include_str!("../asset_scope.rs").replace("\r\n", "\n");
    let start = scope.find("fn preview_forbidden(").expect("the shared guard exists");
    assert!(scope[start..start + 400].contains("asset_protocol_scope().is_forbidden("), "the guard asks the live scope's deny list");
    let conf: serde_json::Value = serde_json::from_str(include_str!("../../tauri.conf.json")).expect("tauri.conf.json parses");
    let deny: Vec<&str> = conf["app"]["security"]["assetProtocol"]["scope"]["deny"].as_array().expect("deny list").iter().filter_map(|v| v.as_str()).collect();
    for needed in ["**/settings.json*", "**/prompts.json*", "**/data.db*", "**/backups/**", "**/*.keys.json", "**/*.cam.json"] {
        assert!(deny.contains(&needed), "the deny list still names {needed}");
    }
}

// A path an import marked untrusted is refused on its text: the trust check never resolves it on
// disk, even when it sits in an app folder and exists, unless the user picked it again.
#[test]
fn a_marked_untrusted_path_is_refused_before_it_is_resolved() {
    let base = scratch_dir("scope", "marked");
    let root = base.join("data");
    let roots = vec![root.clone()];
    let inside = touch(&root.join("files").join("m.png"));
    let none: HashSet<String> = HashSet::new();
    let mut marked = std::collections::BTreeSet::new();
    assert!(crate::asset_scope::source_trusted_unmarked(&inside, &roots, &none, &marked), "unmarked, an app folder file passes");
    marked.insert(crate::asset_scope::stored_key(&inside));
    assert!(crate::asset_scope::attachment_source_trusted(&inside, &roots, &none), "the plain check alone resolves it and passes");
    assert!(!crate::asset_scope::source_trusted_unmarked(&inside, &roots, &none, &marked), "marked: refused before the disk is asked");
    crate::asset_scope::grant_picked_file(&inside);
    assert!(crate::asset_scope::source_trusted_unmarked(&inside, &roots, &none, &marked), "picked again: trusted");
    let _ = fs::remove_dir_all(&base);
}

// An attachment source the renderer names is trusted only from the app's own folders, from a
// file the user picked in a dialog this session, or when a stored prompt already holds it.
#[test]
fn attachment_source_trust_needs_an_app_folder_a_pick_or_a_stored_path() {
    let base = scratch_dir("scope", "trust");
    let root = base.join("data");
    let roots = vec![root.clone()];
    let none: HashSet<String> = HashSet::new();
    let inside = touch(&root.join("files").join("a.png"));
    let outside = touch(&base.join("Documents").join("secret.pdf"));
    assert!(crate::asset_scope::attachment_source_trusted("", &roots, &none));
    assert!(crate::asset_scope::attachment_source_trusted(&inside, &roots, &none));
    assert!(!crate::asset_scope::attachment_source_trusted(&outside, &roots, &none));
    // A climb out of an allowed folder is not inside it.
    let climbing = root.join("..").join("Documents").join("secret.pdf").to_string_lossy().to_string();
    assert!(!crate::asset_scope::attachment_source_trusted(&climbing, &roots, &none));
    // A path a stored prompt already holds stays usable.
    let stored: HashSet<String> = [crate::asset_scope::stored_key(&outside)].into_iter().collect();
    assert!(crate::asset_scope::attachment_source_trusted(&outside, &roots, &stored));
    // A dialog pick is proof; a different file next to it is not.
    let picked = touch(&base.join("Pictures").join("logo.png"));
    let sibling = touch(&base.join("Pictures").join("other.png"));
    assert!(!crate::asset_scope::attachment_source_trusted(&picked, &roots, &none));
    crate::asset_scope::grant_picked_file(&picked);
    assert!(crate::asset_scope::attachment_source_trusted(&picked, &roots, &none));
    assert!(!crate::asset_scope::attachment_source_trusted(&sibling, &roots, &none));
    // A file this session's export wrote, in a folder picked once for it, is proof too.
    let exported = touch(&base.join("Exports").join("clip.mp4"));
    assert!(!crate::asset_scope::attachment_source_trusted(&exported, &roots, &none));
    crate::video_editor::remember_export_output(Path::new(&exported));
    assert!(crate::asset_scope::attachment_source_trusted(&exported, &roots, &none));
    let _ = fs::remove_dir_all(&base);
}

// Same bytes, other spelling of the folder: a case change or a short path does not slip past.
#[test]
fn attachment_source_trust_compares_resolved_paths() {
    let base = scratch_dir("scope", "resolved");
    let root = base.join("Data");
    let inside = touch(&root.join("x.png"));
    let none: HashSet<String> = HashSet::new();
    let upper = inside.to_uppercase();
    if Path::new(&upper).exists() {
        assert!(crate::asset_scope::attachment_source_trusted(&upper, std::slice::from_ref(&root), &none));
    }
    let _ = fs::remove_dir_all(&base);
}

// The scope is widened after the write went through, never for a refused or failed one.
#[test]
fn the_scope_widens_only_after_a_write_succeeded() {
    let src = include_str!("../store_save.rs").replace("\r\n", "\n");
    for name in ["pub(crate) fn save_prompts(", "fn write_prompts_and_trash(", "pub(crate) fn write_settings_outcome_with("] {
        let start = src.find(name).unwrap_or_else(|| panic!("{name} exists"));
        let body = &src[start..];
        let body = &body[..body.find("\n}\n").expect("function end")];
        let blocked = body.find("data_dir_write_blocked(app)").unwrap_or_else(|| panic!("{name} checks the read-only gate"));
        let widen = body.find("asset_scope::allow_").unwrap_or_else(|| panic!("{name} widens the scope"));
        assert!(widen > blocked, "{name} must widen the scope only after the read-only check");
        let first_return = body.find("return false").unwrap_or(usize::MAX).min(body.find("SettingsWrite::Refused").unwrap_or(usize::MAX));
        assert!(widen > first_return, "{name} must not widen the scope before a refusal returns");
    }
}

// The renderer never names an arbitrary local file for an attachment: the commands that take
// one vet it, and every backend door that hands a path to the user records it as picked.
#[test]
fn attachment_commands_vet_sources_and_pickers_record_grants() {
    let prompts = prompts_source();
    for name in ["pub(crate) async fn add_prompt(", "pub(crate) async fn update_prompt("] {
        let start = prompts.find(name).unwrap_or_else(|| panic!("{name} exists"));
        let body = &prompts[start..];
        let body = &body[..body.find("\n}\n").expect("function end")];
        assert!(body.contains("source_trusted_now"), "{name} must vet attachment sources");
    }
    let images = include_str!("../images.rs").replace("\r\n", "\n");
    assert_eq!(images.matches("asset_scope::grant_picked_file").count(), 3, "both pickers and the clipboard file record the pick");
    assert!(include_str!("../main_window.rs").contains("DragDropEvent::Drop"), "a file dropped on the main window is recorded as picked");
}

// A saved editor state re-allows exactly the media files its overlays and clips name.
#[test]
fn edit_state_asset_paths_lists_only_existing_media_files_of_overlays_and_clips() {
    let base = scratch_dir("scope", "editstate");
    let logo = touch(&base.join("Branding").join("logo.png"));
    let take = touch(&base.join("Branding").join("take.MP4"));
    let secret = touch(&base.join("Documents").join("secret.pdf"));
    let missing = base.join("Branding").join("gone.png").to_string_lossy().to_string();
    let ops = serde_json::json!({
        "v": 1,
        "ops": [
            { "tool": "overlay", "kind": "image", "path": logo },
            { "tool": "clip", "path": take },
            { "tool": "overlay", "kind": "image", "path": logo },
            { "tool": "overlay", "kind": "image", "path": secret },
            { "tool": "overlay", "kind": "image", "path": missing },
            { "tool": "overlay", "kind": "image", "path": "//host/share/x.png" },
            { "tool": "overlay", "kind": "image", "path": base.join("Branding").to_string_lossy() },
            { "tool": "trim", "path": logo, "start": 0 },
            { "tool": "overlay", "kind": "image" }
        ]
    })
    .to_string();
    let got = crate::drafts::edit_state_asset_paths(&ops, &[]);
    assert_eq!(got, vec![logo.clone(), take.clone()]);
    assert!(crate::drafts::edit_state_asset_paths("not json", &[]).is_empty());
    assert!(crate::drafts::edit_state_asset_paths("{\"v\":1}", &[]).is_empty());
    let _ = fs::remove_dir_all(&base);
}

// A restored state re-allows only the files that were trusted when it was saved: a state a
// subverted page wrote naming some other file grants nothing for that file.
#[test]
fn a_restored_edit_state_reallows_only_paths_vetted_at_save() {
    let base = scratch_dir("scope", "editvetted");
    let a = touch(&base.join("Branding").join("a.png"));
    let b = touch(&base.join("Documents").join("b.png"));
    let ops = serde_json::json!({
        "v": 1,
        "ops": [
            { "tool": "overlay", "kind": "image", "path": a },
            { "tool": "overlay", "kind": "image", "path": b }
        ]
    })
    .to_string();
    let only_a = vec![a.clone()];
    assert_eq!(crate::drafts::edit_state_reallow_paths(&ops, Some(&only_a), &[]), vec![a.clone()]);
    assert_eq!(crate::drafts::edit_state_reallow_paths(&ops, None, &[]), vec![a.clone(), b.clone()], "a row from before the column keeps the old rule");
    assert!(crate::drafts::edit_state_reallow_paths(&ops, Some(&[]), &[]).is_empty());
    // A vetted entry the ops do not name is never added.
    let stray = vec![b.clone(), "C:/never/named.png".to_string()];
    assert_eq!(crate::drafts::edit_state_reallow_paths(&ops, Some(&stray), &[]), vec![b.clone()]);
    let _ = fs::remove_dir_all(&base);
}

// The vetted list is stored sealed with the row, written in the same statement as the ops, read
// back unchanged and carried along when a data folder move rewrites the row under a new target.
#[test]
fn the_vetted_list_is_sealed_round_trips_and_follows_a_rebased_row() {
    let conn = rusqlite::Connection::open_in_memory().unwrap();
    conn.execute_batch(
        "CREATE TABLE edit_state(id TEXT PRIMARY KEY, kind TEXT NOT NULL, target TEXT NOT NULL, size INTEGER NOT NULL, mtime INTEGER NOT NULL, ops TEXT NOT NULL, updated_at INTEGER NOT NULL, vetted TEXT);",
    )
    .unwrap();
    let target = "C:/data/old/recordings/r.mp4";
    let secret = "D:/Pictures/private-logo.png".to_string();
    assert!(crate::drafts::edit_state_vetted_read(&conn, "video", target).is_none(), "no row reads as the old rule");
    crate::drafts::edit_state_write_vetted(&conn, "video", target, 10, 20, "{\"v\":1}", std::slice::from_ref(&secret), 77).unwrap();
    assert_eq!(crate::drafts::edit_state_vetted_read(&conn, "video", target), Some(vec![secret.clone()]));
    let raw: String = conn.query_row("SELECT vetted FROM edit_state", [], |r| r.get(0)).unwrap();
    assert!(!raw.contains("private-logo"), "the stored list is sealed");
    // A later save replaces the list together with the ops.
    crate::drafts::edit_state_write_vetted(&conn, "video", target, 10, 20, "{\"v\":1,\"x\":1}", &[], 78).unwrap();
    assert_eq!(crate::drafts::edit_state_vetted_read(&conn, "video", target), Some(Vec::new()));
    crate::drafts::edit_state_write_vetted(&conn, "video", target, 10, 20, "{\"v\":1}", std::slice::from_ref(&secret), 79).unwrap();
    // A row written without the list (old code path) keeps what was saved; an unreadable list grants nothing.
    conn.execute("UPDATE edit_state SET vetted = 'not json'", []).unwrap();
    assert_eq!(crate::drafts::edit_state_vetted_read(&conn, "video", target), Some(Vec::new()));
    conn.execute("UPDATE edit_state SET vetted = NULL", []).unwrap();
    assert!(crate::drafts::edit_state_vetted_read(&conn, "video", target).is_none());
    crate::drafts::edit_state_write_vetted(&conn, "video", target, 10, 20, "{\"v\":1}", std::slice::from_ref(&secret), 80).unwrap();
    let old = Path::new("C:/data/old");
    let new = Path::new("D:/data/new");
    assert_eq!(crate::drafts::rebase_edit_state(&conn, old, new), Ok(1));
    let moved = rebase_media_path(target, old, new).unwrap();
    assert_eq!(crate::drafts::edit_state_vetted_read(&conn, "video", &moved), Some(vec![secret]));
    assert!(crate::drafts::edit_state_vetted_read(&conn, "video", target).is_none(), "the old row is gone");
}

// A failing query is never read as "no list": that would fall back to the old allow-everything
// rule, and a rebase would leave the moved row without its list.
#[test]
fn a_failing_vetted_query_allows_nothing_and_stops_a_rebase() {
    let none = rusqlite::Connection::open_in_memory().unwrap();
    assert_eq!(crate::drafts::edit_state_vetted_read(&none, "video", "E:/a/b.mp4"), Some(Vec::new()), "a query that fails allows nothing");
    let old_schema = rusqlite::Connection::open_in_memory().unwrap();
    old_schema
        .execute_batch("CREATE TABLE edit_state(id TEXT PRIMARY KEY, kind TEXT NOT NULL, target TEXT NOT NULL, size INTEGER NOT NULL, mtime INTEGER NOT NULL, ops TEXT NOT NULL, updated_at INTEGER NOT NULL);")
        .unwrap();
    let (old, new) = (Path::new("E:/old"), Path::new("E:/new"));
    crate::drafts::edit_state_write(&old_schema, "video", "E:/old/recordings/a.mp4", 1, 2, "{\"v\":1}", 5).unwrap();
    assert!(crate::drafts::rebase_edit_state(&old_schema, old, new).is_err(), "a list that cannot be read stops the move");
}

// A data.db from before the column gets it on open, keeps its rows and reads them as the old rule.
#[test]
fn an_edit_state_table_without_the_vetted_column_is_upgraded_in_place() {
    let conn = rusqlite::Connection::open_in_memory().unwrap();
    conn.execute_batch(
        "CREATE TABLE edit_state(id TEXT PRIMARY KEY, kind TEXT NOT NULL, target TEXT NOT NULL, size INTEGER NOT NULL, mtime INTEGER NOT NULL, ops TEXT NOT NULL, updated_at INTEGER NOT NULL);",
    )
    .unwrap();
    crate::drafts::edit_state_write(&conn, "video", "E:/a/b.mp4", 1, 2, "{\"v\":1}", 5).unwrap();
    assert!(crate::store::db_conn_init_schema(&conn), "the schema pass succeeds on the old table");
    let rows: i64 = conn.query_row("SELECT COUNT(*) FROM edit_state", [], |r| r.get(0)).unwrap();
    assert_eq!(rows, 1, "the upgrade keeps the saved row");
    let has: bool = conn.prepare("SELECT 1 FROM pragma_table_info('edit_state') WHERE name = 'vetted'").unwrap().exists([]).unwrap();
    assert!(has, "the column was added");
    assert!(crate::drafts::edit_state_vetted_read(&conn, "video", "E:/a/b.mp4").is_none(), "an old row keeps the old rule");
    assert!(crate::store::db_conn_init_schema(&conn), "a second pass changes nothing");
}

// save_edit_state seals only what was trusted at save time, and the restore reads that list.
#[test]
fn saving_and_restoring_an_edit_state_go_through_the_vetted_list() {
    let src = include_str!("../drafts.rs").replace("\r\n", "\n");
    let body_of = |sig: &str| {
        let start = src.find(sig).unwrap_or_else(|| panic!("{sig} exists"));
        let rest = &src[start..];
        rest[..rest.find("\n}\n").expect("function end")].to_string()
    };
    let save = body_of("pub(crate) async fn save_edit_state(");
    assert!(save.contains("source_trusted_unmarked(") && save.contains("edit_state_write_unless_discarded("), "a save vets the named files and writes the list with the row");
    let write = body_of("pub(crate) fn edit_state_write_unless_discarded(");
    assert!(write.contains("edit_state_write_vetted(") && !write.contains("edit_state_write("), "the guarded write stores the list too");
    let (spawn, trusted) = (save.find("spawn_blocking").expect("the vetting runs on a blocking worker"), save.find("source_trusted_unmarked(").unwrap());
    assert!(spawn < trusted, "the trust check runs inside the blocking worker");
    assert!(!save.contains("source_trusted_now("), "one snapshot of the roots, not a store lock and a root scan per path");
    assert!(!save.contains("edit_state_write("), "no save path writes ops without the list");
    let allow = body_of("pub(crate) async fn allow_edit_state_files(");
    assert!(allow.contains("edit_state_restore_paths("), "the restore allows only the vetted files");
    assert!(!allow.contains("edit_state_asset_paths("), "the restore never allows the ops' paths unfiltered");
    let restore = body_of("pub(crate) fn edit_state_restore_paths(");
    assert!(restore.contains("edit_state_reallow_paths("), "the restore filters the ops' paths by the vetted list");
    assert!(!restore.contains("edit_state_asset_paths("), "the restore never allows the ops' paths unfiltered");
}

const EDIT_STATE_TABLE: &str = "CREATE TABLE edit_state(id TEXT PRIMARY KEY, kind TEXT NOT NULL, target TEXT NOT NULL, size INTEGER NOT NULL, mtime INTEGER NOT NULL, ops TEXT NOT NULL, updated_at INTEGER NOT NULL, vetted TEXT);";

// The restore takes the stored row's ops and its vetted list from the same row. The target is a
// plain string from the page: the hash of another target's path is also the legacy id of that
// target's real row, so reading the ops by one id and the list by another let a state naming an
// unvetted file be restored with the old allow-everything rule.
#[test]
fn a_hashed_id_passed_as_the_target_never_restores_another_rows_unvetted_files() {
    let base = scratch_dir("scope", "editlegacyid");
    let secret = touch(&base.join("Documents").join("secret.mp4"));
    let conn = rusqlite::Connection::open_in_memory().unwrap();
    conn.execute_batch(EDIT_STATE_TABLE).unwrap();
    let target = "E:/rec/clip.mp4";
    let ops = serde_json::json!({ "v": 1, "ops": [ { "tool": "overlay", "kind": "image", "path": secret } ] }).to_string();
    crate::drafts::edit_state_write_vetted(&conn, "video", target, 10, 20, &ops, &[], 77).unwrap();
    let restore = |t: &str| crate::drafts::edit_state_restore_paths(&conn, "video", t, 10, 20, true, &[]);
    assert!(restore(target).is_empty(), "the honest restore allows nothing the save did not vet");
    let hashed_id = crate::drafts::edit_state_id("video", target);
    let hex = hashed_id.strip_prefix("video:").unwrap().to_string();
    assert!(restore(&hex).is_empty(), "the hash given as the target reaches the row but not its files");
    // The same for a sealed row that predates the vetted column.
    conn.execute("UPDATE edit_state SET vetted = NULL", []).unwrap();
    assert!(restore(&hex).is_empty(), "a sealed row reached through the legacy id grants nothing");
    assert_eq!(restore(target), vec![secret.clone()], "the row's own target keeps the old rule for a row without the list");
    // A genuine legacy row (stored in clear under the legacy id) keeps the old rule, resealed or not.
    let legacy = "E:/rec/old.mp4";
    conn.execute(
        "INSERT INTO edit_state(id, kind, target, size, mtime, ops, updated_at) VALUES(?1, 'video', ?2, 10, 20, ?3, 5)",
        rusqlite::params![crate::drafts::edit_state_legacy_id("video", legacy), legacy, ops],
    )
    .unwrap();
    assert_eq!(crate::drafts::edit_state_restore_paths(&conn, "video", legacy, 10, 20, false, &[]), vec![secret.clone()]);
    assert_eq!(crate::drafts::edit_state_restore_paths(&conn, "video", legacy, 10, 20, true, &[]), vec![secret]);
    let _ = fs::remove_dir_all(&base);
}

// The first save after the upgrade of a row stored without a list starts from the files its ops
// named, which the old rule allowed; a save never starts from another state's row.
#[test]
fn a_save_over_a_row_without_a_list_starts_from_the_files_its_ops_named() {
    let base = scratch_dir("scope", "editprev");
    let a = touch(&base.join("Branding").join("a.png"));
    let b = touch(&base.join("Documents").join("b.png"));
    let ops = |paths: &[&String]| {
        let list: Vec<_> = paths.iter().map(|p| serde_json::json!({ "tool": "overlay", "kind": "image", "path": p })).collect();
        serde_json::json!({ "v": 1, "ops": list }).to_string()
    };
    let conn = rusqlite::Connection::open_in_memory().unwrap();
    conn.execute_batch(EDIT_STATE_TABLE).unwrap();
    let prev = |t: &str| crate::drafts::edit_state_prev_vetted(&conn, "video", t, &[]);
    assert!(prev("E:/rec/none.mp4").is_empty(), "no row, no list");
    // A row from before the column: written without the list.
    crate::drafts::edit_state_write(&conn, "video", "E:/rec/old.mp4", 1, 2, &ops(&[&a, &b]), 5).unwrap();
    assert_eq!(prev("E:/rec/old.mp4"), vec![a.clone(), b.clone()]);
    // A row with a list keeps exactly that list.
    crate::drafts::edit_state_write_vetted(&conn, "video", "E:/rec/new.mp4", 1, 2, &ops(&[&a, &b]), std::slice::from_ref(&a), 6).unwrap();
    assert_eq!(prev("E:/rec/new.mp4"), vec![a.clone()]);
    // A genuine legacy row stored in clear under the legacy id seeds too.
    conn.execute(
        "INSERT INTO edit_state(id, kind, target, size, mtime, ops, updated_at) VALUES(?1, 'video', 'E:/rec/legacy.mp4', 1, 2, ?2, 5)",
        rusqlite::params![crate::drafts::edit_state_legacy_id("video", "E:/rec/legacy.mp4"), ops(&[&b])],
    )
    .unwrap();
    assert_eq!(prev("E:/rec/legacy.mp4"), vec![b.clone()]);
    // The hash of another target passed as the target never seeds from that row.
    let hashed = crate::drafts::edit_state_id("video", "E:/rec/old.mp4");
    assert!(prev(hashed.strip_prefix("video:").unwrap()).is_empty(), "a sealed row reached through the legacy id seeds nothing");
    let _ = fs::remove_dir_all(&base);
}

// The editor asks for the re-allow only after the user continued with the saved state.
#[test]
fn restoring_a_saved_editor_state_re_allows_its_files_first() {
    let src = include_str!("../../../ui/videoLoad.js").replace("\r\n", "\n");
    let ask = src.find("await askRestoreEditState(").expect("the restore question");
    let allow = src.find("allow_edit_state_files").expect("the re-allow call");
    let apply = src.find("VE.ops = parsed.ops").expect("the restore");
    assert!(ask < allow && allow < apply, "the files are allowed after the answer and before the ops are applied");
    assert!(include_str!("../lib.rs").contains("drafts::allow_edit_state_files"), "the command is registered");
}

fn imported(name: &str, file: &str, icon: &str) -> crate::import_export::ImportedPrompt {
    crate::import_export::ImportedPrompt {
        name: name.to_string(),
        text: format!("body of {name}"),
        color: String::new(),
        font: String::new(),
        font_size: 0,
        file_path: file.to_string(),
        pdf_page: 0,
        icon_path: icon.to_string(),
        caption: String::new(),
        caption_size: 0,
        show_image: false,
        copy_image: false,
        image: String::new(),
        tags: Vec::new(),
        notes: String::new(),
        variants: Vec::new(),
        rotate_mode: String::new(),
        favorite: false,
        secret: false,
    }
}

fn empty_store() -> Store {
    Store { prompts: Vec::new(), trash: Vec::new(), settings: Settings::default(), prompts_locked: false, search_index: Default::default(), written: Default::default() }
}

// A prompt file naming a local file outside the app's folders keeps the path, but the path is
// marked untrusted: the scope, the copy and the stored set all leave it out. A path in an app
// folder, or one a stored prompt already held, stays trusted.
#[test]
fn an_import_marks_a_foreign_attachment_path_untrusted() {
    let base = scratch_dir("scope", "import-mark");
    let root = base.join("data");
    let roots = vec![root.clone()];
    let own = touch(&root.join("files").join("own.png"));
    let foreign = touch(&base.join("Documents").join("secret.pdf"));
    let known = touch(&base.join("Pictures").join("known.png"));
    let mut store = empty_store();
    store.prompts.push(prompt_with(&known, ""));
    let items = vec![
        imported("a", &foreign, &own),
        imported("b", &known, ""),
        imported("c", "relative/x.png", ""),
        imported("d", "//host/share/x.png", ""),
    ];
    assert_eq!(crate::import_export::append_imported_prompts(&mut store, items, &roots), 4);
    let marked = &store.settings.untrusted_paths;
    assert!(marked.contains(&crate::asset_scope::stored_key(&foreign)));
    assert!(!marked.contains(&crate::asset_scope::stored_key(&own)), "an app folder path stays trusted");
    assert!(!marked.contains(&crate::asset_scope::stored_key(&known)), "a path already stored stays trusted");
    assert!(marked.contains(&crate::asset_scope::stored_key("relative/x.png")));
    assert_eq!(store.prompts[1].file_path, foreign, "the path itself is kept");
    assert!(crate::asset_scope::path_untrusted(&store.settings, &foreign));
    assert!(!crate::asset_scope::path_untrusted(&store.settings, &own));
    // The stored set the next trust check uses no longer vouches for the marked path.
    let trusted = crate::asset_scope::trusted_stored_keys(&store);
    assert!(!trusted.contains(&crate::asset_scope::stored_key(&foreign)));
    assert!(trusted.contains(&crate::asset_scope::stored_key(&own)));
    assert!(trusted.contains(&crate::asset_scope::stored_key(&known)));
    assert!(!crate::asset_scope::attachment_source_trusted(&foreign, &roots, &trusted));
    let _ = fs::remove_dir_all(&base);
}

// The mark survives a settings round trip and goes once the user hands the file over again.
#[test]
fn a_re_pick_clears_the_untrusted_mark_and_the_mark_is_saved() {
    let base = scratch_dir("scope", "repick");
    let foreign = touch(&base.join("Documents").join("manual.pdf"));
    let mut store = empty_store();
    crate::import_export::append_imported_prompts(&mut store, vec![imported("a", &foreign, "")], &[base.join("data")]);
    assert!(crate::asset_scope::path_untrusted(&store.settings, &foreign));
    let saved = serde_json::to_string(&store.settings).expect("settings serialize");
    let loaded: Settings = serde_json::from_str(&saved).expect("settings load");
    assert!(crate::asset_scope::path_untrusted(&loaded, &foreign), "the mark survives a restart");
    // Saving the prompt without picking the file again changes nothing.
    assert!(!crate::asset_scope::trust_picked_paths(&mut store.settings, &[&foreign, ""]));
    assert!(crate::asset_scope::path_untrusted(&store.settings, &foreign));
    crate::asset_scope::grant_picked_file(&foreign);
    assert!(crate::asset_scope::trust_picked_paths(&mut store.settings, &[&foreign, ""]));
    assert!(!crate::asset_scope::path_untrusted(&store.settings, &foreign));
    assert!(store.settings.untrusted_paths.is_empty());
    // A default settings value writes no key at all.
    assert!(!serde_json::to_string(&Settings::default()).expect("serialize").contains("untrusted_paths"));
    let _ = fs::remove_dir_all(&base);
}

// A mark nothing holds any more is dropped; one a prompt or a trash entry still holds stays.
#[test]
fn untrusted_marks_are_pruned_once_nothing_holds_the_path() {
    let mut store = empty_store();
    store.prompts.push(prompt_with("D:/Elsewhere/a.png", ""));
    let mut trashed = prompt_with("", "D:/Elsewhere/b.png");
    trashed.trashed_at = 1;
    store.trash.push(trashed);
    for raw in ["D:/Elsewhere/a.png", "D:/Elsewhere/b.png", "D:/Elsewhere/gone.png"] {
        store.settings.untrusted_paths.insert(crate::asset_scope::stored_key(raw));
    }
    assert!(crate::asset_scope::prune_untrusted(&mut store));
    assert_eq!(store.settings.untrusted_paths.len(), 2);
    assert!(!store.settings.untrusted_paths.contains(&crate::asset_scope::stored_key("D:/Elsewhere/gone.png")));
    assert!(!crate::asset_scope::prune_untrusted(&mut store), "nothing left to drop");
    store.prompts.clear();
    assert!(crate::asset_scope::prune_untrusted(&mut store));
    assert_eq!(store.settings.untrusted_paths.len(), 1, "the trash entry still holds its path");
}

// A prompt the synced folder brings in is judged the same way, against what the store trusted
// before the round.
#[test]
fn a_synced_prompt_with_a_foreign_attachment_path_is_marked_untrusted() {
    let base = scratch_dir("scope", "sync-mark");
    let foreign = touch(&base.join("Documents").join("sheet.pdf"));
    let mut incoming = sync_test_prompt();
    incoming.id = "p9".into();
    incoming.file_path = foreign.clone();
    let content = prompt_to_md(&incoming, &SyncPlacement::default());
    let mut store = sync_apply_store(Vec::new(), Vec::new());
    store.settings.views.push(super::hotkeys_common::test_view("v1"));
    store.settings.active_view = "v1".to_string();
    let (changed, settings_changed, ..) = crate::md_sync::sync_poll_apply(
        &mut store,
        vec![("p9".to_string(), content, true)],
        &[base.join("data")],
        &mut |_, _, _| {},
    );
    assert!(changed && settings_changed);
    assert_eq!(store.prompts[0].file_path, foreign);
    assert!(crate::asset_scope::path_untrusted(&store.settings, &foreign));
    let _ = fs::remove_dir_all(&base);
}

// The marks belong to this machine: a settings restore from a backup keeps the local ones.
#[test]
fn a_settings_restore_keeps_the_local_untrusted_marks() {
    let mut local = Settings::default();
    local.untrusted_paths.insert("f\u{1}d:/x.png".to_string());
    let mut incoming = Settings::default();
    incoming.untrusted_paths.insert("f\u{1}d:/other.png".to_string());
    crate::vault::keep_machine_settings(&local, &mut incoming);
    assert_eq!(incoming.untrusted_paths, local.untrusted_paths);
}

fn backup_with(prompts: Vec<Prompt>) -> Backup {
    Backup { prompts, settings: Settings::default() }
}

// A full restore judges the attachment paths it brings in the way a prompt-file import does: a
// path outside the app folders that the store did not hold before is marked untrusted, an
// in-app path and one the store already held stay usable.
#[test]
fn a_full_restore_marks_foreign_attachment_paths_untrusted() {
    let base = scratch_dir("scope", "restore-mark");
    let root = base.join("data");
    let roots = vec![root.clone()];
    let own = touch(&root.join("files").join("own.png"));
    let foreign = touch(&base.join("Documents").join("secret.pdf"));
    let known = touch(&base.join("Pictures").join("known.png"));
    let mut store = empty_store();
    store.prompts.push(prompt_with(&known, ""));
    let mut a = prompt_with(&foreign, &own);
    a.id = "a".into();
    let mut b = prompt_with(&known, "//host/share/x.png");
    b.id = "b".into();
    let mut c = prompt_with("relative/x.png", "");
    c.id = "c".into();
    let backup = backup_with(vec![a, b, c]);
    crate::vault::apply_import(&mut store, backup, true, false, &roots);
    let marked = &store.settings.untrusted_paths;
    assert!(marked.contains(&crate::asset_scope::stored_key(&foreign)));
    assert!(marked.contains(&crate::asset_scope::stored_key("relative/x.png")));
    assert!(!marked.contains(&crate::asset_scope::stored_key(&own)), "an app folder path stays trusted");
    assert!(!marked.contains(&crate::asset_scope::stored_key(&known)), "a path the store held stays trusted");
    assert_eq!(store.prompts[0].file_path, foreign, "the path is kept as written");
    let trusted = crate::asset_scope::trusted_stored_keys(&store);
    assert!(!trusted.contains(&crate::asset_scope::stored_key(&foreign)));
    assert!(trusted.contains(&crate::asset_scope::stored_key(&own)));
    let _ = fs::remove_dir_all(&base);
}

// A settings only restore marks nothing and keeps the local marks; the marks survive the
// settings replacement of a full restore.
#[test]
fn a_restore_keeps_local_marks_and_a_settings_only_restore_marks_nothing() {
    let _pick = PICK_HISTORY_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let base = scratch_dir("scope", "restore-scope");
    let foreign = touch(&base.join("Documents").join("secret.pdf"));
    let mut store = empty_store();
    store.settings.untrusted_paths.insert("f\u{1}d:/older.png".to_string());
    store.prompts.push(prompt_with("d:/older.png", ""));
    crate::vault::apply_import(&mut store, backup_with(vec![prompt_with(&foreign, "")]), false, true, &[]);
    assert!(!crate::asset_scope::path_untrusted(&store.settings, &foreign));
    assert!(store.settings.untrusted_paths.contains("f\u{1}d:/older.png"), "the local mark survives");
    let mut full = empty_store();
    crate::vault::apply_import(&mut full, backup_with(vec![prompt_with(&foreign, "")]), true, true, &[]);
    assert!(crate::asset_scope::path_untrusted(&full.settings, &foreign), "marks survive the settings replacement");
    let _ = fs::remove_dir_all(&base);
}

// A foreign share path is held back from probing and copying without ever being resolved:
// resolving it would contact the host.
#[test]
fn a_network_path_is_never_resolved_by_the_trust_checks() {
    let unc = r"\\203.0.113.7\share\x.png";
    let marked: std::collections::BTreeSet<String> = [crate::asset_scope::stored_key(unc)].into_iter().collect();
    assert!(crate::asset_scope::held_untrusted(&marked, unc));
    let asset = include_str!("../asset_scope.rs").replace("\r\n", "\n");
    let keys = &asset[asset.find("fn picked_keys").unwrap()..];
    let keys = &keys[..keys.find("\n}\n").unwrap()];
    assert!(keys.find("is_network_path").unwrap() < keys.find("canonicalize").unwrap(), "the network check comes before any resolving");
    let prompts = prompts_source();
    let race = &prompts[prompts.find("let open = |v: &str|").unwrap()..];
    assert!(race[..race.find("let media_source").unwrap()].contains("attachment_path_refused"), "the locked fallback applies the same gate as the staged path");
}

// A portable copy run from Downloads keeps its data beside the exe: the scope gets the media
// subfolders of it, not the whole folder with whatever else the user keeps there.
#[test]
fn a_portable_run_allows_only_the_media_subfolders_of_the_exe_folder() {
    let exe_dir = PathBuf::from("D:/Downloads");
    let temp = PathBuf::from("D:/tmp");
    let dirs = crate::asset_scope::media_dirs(&exe_dir, "E:/takes", &temp, Some(&exe_dir));
    assert_eq!(dirs, vec![exe_dir.join("files"), exe_dir.join("recordings"), PathBuf::from("E:/takes"), temp.join(brand::TEMP_DIR)]);
    assert!(!dirs.contains(&exe_dir));
    // A data folder somewhere else (installed, or a chosen folder) is listed whole as before.
    let data = PathBuf::from("D:/data");
    let other = crate::asset_scope::media_dirs(&data, "E:/takes", &temp, Some(&exe_dir));
    assert_eq!(other, vec![data, PathBuf::from("E:/takes"), temp.join(brand::TEMP_DIR)]);
}
