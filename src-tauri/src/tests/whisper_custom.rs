use super::*;
use crate::whisper_cmds::*;
use crate::whisper_custom::*;
use crate::whisper_queue::grant_whisper_download_consent;
use std::sync::Mutex as TestMutex;

// The custom-model registry is one global list: tests that fill it run one at a time.
static REGISTRY_LOCK: TestMutex<()> = TestMutex::new(());

fn registry_guard() -> std::sync::MutexGuard<'static, ()> {
    REGISTRY_LOCK.lock().unwrap_or_else(|e| e.into_inner())
}

// The checks below compare source text; a checkout with Windows line endings must read the same.
macro_rules! source {
    ($path:literal) => {
        include_str!($path).replace("\r\n", "\n")
    };
}

const MAGIC: [u8; 4] = [0x6c, 0x6d, 0x67, 0x67];
const MB: u64 = 1 << 20;

// A file of `len` bytes that starts with `head` and is zero after it (sparse where the system allows).
fn make_file(dir: &std::path::Path, name: &str, head: &[u8], len: u64) -> String {
    let path = dir.join(name);
    fs::write(&path, head).unwrap();
    let file = fs::OpenOptions::new().write(true).open(&path).unwrap();
    file.set_len(len).unwrap();
    path.to_string_lossy().into_owned()
}

// ---- validation ----

#[test]
fn a_file_with_the_ggml_magic_is_accepted_and_named_after_its_stem() {
    let dir = scratch_dir("custom", "ok");
    let path = make_file(&dir, "my-voice.v2.bin", &MAGIC, 3 * MB);
    let model = validate_file(&path).unwrap();
    assert_eq!(model.name, "my-voice.v2");
    assert_eq!(model.bytes, 3 * MB);
    assert_eq!(model.path, path);
    assert!(model.id.starts_with("custom:"));
    let hash = &model.id["custom:".len()..];
    assert_eq!(hash.len(), 8);
    assert!(hash.chars().all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase()));
    // The id follows the path (and not its letter case, like the file system).
    assert_eq!(model.id, id_for_path(&path.to_uppercase()));
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn a_file_with_the_wrong_magic_is_refused() {
    let dir = scratch_dir("custom", "magic");
    let path = make_file(&dir, "not-a-model.bin", b"GGUF", 3 * MB);
    assert_eq!(validate_file(&path), Err(WHISPER_ERR_CUSTOM_NOT_GGML.to_string()));
    let zero = make_file(&dir, "zeros.bin", &[], 3 * MB);
    assert_eq!(validate_file(&zero), Err(WHISPER_ERR_CUSTOM_NOT_GGML.to_string()));
    assert!(has_ggml_magic(&MAGIC));
    assert!(!has_ggml_magic(&[0x67, 0x67, 0x6d, 0x6c]));
    assert!(!has_ggml_magic(&MAGIC[..3]));
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn a_small_missing_or_non_file_path_is_refused() {
    let dir = scratch_dir("custom", "bad");
    let small = make_file(&dir, "small.bin", &MAGIC, MB);
    assert_eq!(validate_file(&small), Err(WHISPER_ERR_CUSTOM_TOO_SMALL.to_string()));
    let missing = dir.join("gone.bin").to_string_lossy().into_owned();
    assert_eq!(validate_file(&missing), Err(WHISPER_ERR_CUSTOM_MISSING.to_string()));
    // A folder is not a model.
    assert_eq!(validate_file(&dir.to_string_lossy()), Err(WHISPER_ERR_CUSTOM_MISSING.to_string()));
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn network_device_and_relative_paths_are_refused() {
    for path in [
        r"\\server\share\model.bin",
        r"//server/share/model.bin",
        r"\\?\C:\models\model.bin",
        r"\\.\PhysicalDrive0",
        r"models\model.bin",
        "model.bin",
        "",
    ] {
        assert_eq!(validate_file(path), Err(WHISPER_ERR_CUSTOM_NOT_LOCAL.to_string()), "{path:?}");
    }
    let long = format!("C:\\{}", "a".repeat(3000));
    assert_eq!(validate_file(&long), Err(WHISPER_ERR_CUSTOM_NOT_LOCAL.to_string()));
}

// ---- the list ----

#[test]
fn add_and_remove_round_trip_without_touching_the_file() {
    let dir = scratch_dir("custom", "list");
    let a = make_file(&dir, "a.bin", &MAGIC, 2 * MB);
    let b = make_file(&dir, "b.bin", &MAGIC, 4 * MB);
    let bad = make_file(&dir, "c.bin", b"nope", 2 * MB);
    let mut list = Vec::new();
    let result = add_models(&mut list, &[a.clone(), bad.clone(), b.clone(), a.clone()], &validate_file);
    // The good ones are added in the order given; the same path twice counts once.
    assert_eq!(result.added.iter().map(|m| m.name.as_str()).collect::<Vec<_>>(), ["a", "b"]);
    assert_eq!(result.rejected, vec![Rejected { path: bad, error: WHISPER_ERR_CUSTOM_NOT_GGML.to_string() }]);
    assert_eq!(list.len(), 2);
    // Adding again changes nothing.
    let again = add_models(&mut list, std::slice::from_ref(&a), &validate_file);
    assert!(again.added.is_empty() && again.rejected.is_empty());
    assert_eq!(list.len(), 2);
    // The list survives its own text form.
    assert_eq!(parse_list(&list_to_json(&list)), list);
    // Forgetting drops the entry and leaves the file.
    let id = list[0].id.clone();
    assert!(remove_model(&mut list, &id));
    assert!(!remove_model(&mut list, &id));
    assert_eq!(list.len(), 1);
    assert!(std::path::Path::new(&a).is_file());
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn a_saved_list_that_does_not_fit_reads_as_what_does() {
    let dir = scratch_dir("custom", "parse");
    let path = make_file(&dir, "ok.bin", &MAGIC, 2 * MB);
    let good = validate_file(&path).unwrap();
    let forged_id = CustomModel { id: "custom:deadbeef".into(), ..good.clone() };
    let network = CustomModel { id: id_for_path(r"\\host\share\x.bin"), path: r"\\host\share\x.bin".into(), ..good.clone() };
    let relative = CustomModel { id: id_for_path("x.bin"), path: "x.bin".into(), ..good.clone() };
    let json = serde_json::to_string(&vec![forged_id, good.clone(), network, relative]).unwrap();
    assert_eq!(parse_list(&json), vec![good]);
    for junk in ["", "not json", "{}", "[1,2]", "null"] {
        assert!(parse_list(junk).is_empty(), "{junk:?}");
    }
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn the_list_is_capped() {
    let dir = scratch_dir("custom", "cap");
    let many: Vec<CustomModel> = (0..100)
        .map(|i| {
            let path = dir.join(format!("m{i}.bin")).to_string_lossy().into_owned();
            CustomModel { id: id_for_path(&path), path, name: format!("m{i}"), bytes: 2 * MB }
        })
        .collect();
    assert_eq!(parse_list(&serde_json::to_string(&many).unwrap()).len(), 64);
    let mut list = Vec::new();
    let paths: Vec<String> = many.iter().map(|m| m.path.clone()).collect();
    let result = add_models(&mut list, &paths, &|p| many.iter().find(|m| m.path == p).cloned().ok_or_else(|| "x".to_string()));
    assert_eq!(list.len(), 64);
    assert_eq!(result.rejected.len(), 36);
    // A full list says so, not "unknown".
    assert!(result.rejected.iter().all(|r| r.error == WHISPER_ERR_CUSTOM_TOO_MANY));
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn files_are_checked_in_one_pass_before_any_list_edit() {
    let dir = scratch_dir("custom", "precheck");
    let good = make_file(&dir, "good.bin", &MAGIC, 3 * MB);
    let bad = make_file(&dir, "bad.bin", b"GGUF", 3 * MB);
    let paths = vec![good.clone(), bad.clone()];
    let checked = check_all(&paths, &validate_file);
    assert_eq!(checked.len(), 2);
    // The merge only reads the verdicts: the refusal still reaches the caller, the good file is added.
    let mut list = Vec::new();
    let result = add_models(&mut list, &paths, &|p| checked.get(p).cloned().unwrap());
    assert_eq!(result.added.len(), 1);
    assert_eq!(result.rejected, vec![Rejected { path: bad, error: WHISPER_ERR_CUSTOM_NOT_GGML.to_string() }]);
    assert_eq!(list.len(), 1);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn the_full_list_error_has_its_text_in_the_ui() {
    assert_eq!(WHISPER_ERR_CUSTOM_TOO_MANY, "whisper-custom-too-many");
    let errors = source!("../../../ui/errors.js");
    assert!(errors.contains("\"whisper-custom-too-many\": \"errWhisperCustomTooMany\""));
}

#[test]
fn the_model_file_picker_grants_the_webview_no_file_access() {
    let src = source!("../whisper_custom.rs");
    let cmd = src.split("pub(crate) async fn pick_whisper_model_files").nth(1).unwrap().split("\n}\n").next().unwrap();
    assert!(cmd.contains("pick_files()") && cmd.contains("\"bin\""), "several .bin files at once");
    assert!(!cmd.contains("asset_scope") && !cmd.contains("allow_file") && !cmd.contains("grant_picked_file"), "the model files stay out of the asset scope");
    let lib = source!("../lib.rs");
    assert!(lib.contains("whisper_custom::pick_whisper_model_files"));
    let caps = source!("../../capabilities/default.json");
    assert!(caps.contains("allow-pick-whisper-model-files"));
    assert!(!caps.contains("allow-download-whisper-model\""), "the removed download command keeps no permission");
}

#[test]
fn the_list_setting_is_written_only_by_its_own_commands() {
    assert_eq!(SETTING, "whisperCustomModels");
    assert!(is_machine_text_key(SETTING));
    assert!(is_generic_text_write_denied(SETTING));
}

// ---- registry: custom models as engine models ----

fn registered_one(name: &str, dir: &std::path::Path, len: u64) -> (CustomModel, &'static WhisperModel) {
    let path = make_file(dir, name, &MAGIC, len);
    let model = validate_file(&path).unwrap();
    register(std::slice::from_ref(&model));
    let found = whisper_model(&model.id).expect("registered");
    (model, found)
}

#[test]
fn a_registered_model_looks_like_a_catalog_model_without_a_pin() {
    let _guard = registry_guard();
    let dir = scratch_dir("custom", "reg");
    let (model, found) = registered_one("Whisper-Large-V3-mine.bin", &dir, 5 * 1024 * MB);
    assert!(found.is_custom());
    assert_eq!(found.id, model.id);
    assert_eq!(found.asset.sha256, "");
    assert_eq!(found.asset.url, "");
    assert_eq!(found.asset.bytes, model.bytes);
    assert_eq!(found.min_ram_gb, min_ram_gb(model.bytes));
    assert!(found.large_v3);
    // The file name is the full path, so the models folder joins to the picked file itself.
    assert_eq!(std::path::Path::new(&scratch_dir("custom", "other")).join(found.asset.file), std::path::PathBuf::from(&model.path));
    assert_eq!(vram_bytes(&model) as u128, required_bytes(model.bytes));
    // Built-in models are never custom.
    assert!(WHISPER_MODELS.iter().all(|m| !m.is_custom()));
    // The same entry keeps its reference; an empty list forgets it.
    register(std::slice::from_ref(&model));
    assert!(std::ptr::eq(found, whisper_model(&model.id).unwrap()));
    register(&[]);
    assert!(whisper_model(&model.id).is_none());
    let _ = fs::remove_dir_all(&dir);
    let _ = fs::remove_dir_all(scratch_dir("custom", "other"));
}

#[test]
fn a_custom_model_counts_as_downloaded_while_its_file_is_there() {
    let _guard = registry_guard();
    let dir = scratch_dir("custom", "present");
    let (model, found) = registered_one("mine.bin", &dir, 2 * MB);
    let models = whisper_dir().unwrap_or_else(|| dir.clone());
    assert!(model_downloaded(&models, found));
    // A different size on disk (the file was replaced) still counts: the user's file is not pinned.
    fs::write(&model.path, [MAGIC.as_slice(), &[0u8; 100]].concat()).unwrap();
    assert!(model_downloaded(&models, found));
    fs::remove_file(&model.path).unwrap();
    assert!(!model_downloaded(&models, found));
    register(&[]);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn the_session_picks_a_chosen_custom_model() {
    let _guard = registry_guard();
    let dir = scratch_dir("custom", "pick");
    let (model, found) = registered_one("mine.bin", &dir, 2 * MB);
    let present = |m: &WhisperModel| m.is_custom() || m.id == WHISPER_BASE;
    let picked = pick_session_model(&present, &model.id, WHISPER_BASE).unwrap();
    assert!(std::ptr::eq(picked, found));
    // Not chosen: the recommended built-in model wins as before.
    assert_eq!(pick_session_model(&present, "", WHISPER_BASE).unwrap().id, WHISPER_BASE);
    // Chosen but its file is gone: the pick falls back like it does for a deleted built-in model.
    let gone = |m: &WhisperModel| !m.is_custom() && m.id == WHISPER_BASE;
    assert_eq!(pick_session_model(&gone, &model.id, WHISPER_BASE).unwrap().id, WHISPER_BASE);
    // An id nobody registered is no model: the pick falls back to a downloaded built-in one.
    assert_eq!(pick_session_model(&present, "custom:00000000", "").unwrap().id, WHISPER_BASE);
    register(&[]);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn the_settings_list_is_registered_and_a_changed_one_replaces_it() {
    let _guard = registry_guard();
    let dir = scratch_dir("custom", "sync");
    let a = validate_file(&make_file(&dir, "a.bin", &MAGIC, 2 * MB)).unwrap();
    let b = validate_file(&make_file(&dir, "b.bin", &MAGIC, 2 * MB)).unwrap();
    let mut settings = Settings::default();
    assert!(sync_from_settings(&settings).is_empty());
    settings.ui_texts.insert(SETTING.to_string(), list_to_json(&[a.clone(), b.clone()]));
    assert_eq!(sync_from_settings(&settings).len(), 2);
    assert_eq!(registered().iter().map(|m| m.id).collect::<Vec<_>>(), [a.id.as_str(), b.id.as_str()]);
    settings.ui_texts.insert(SETTING.to_string(), list_to_json(std::slice::from_ref(&b)));
    sync_from_settings(&settings);
    assert!(lookup(&a.id).is_none());
    assert!(lookup(&b.id).is_some());
    register(&[]);
    let _ = fs::remove_dir_all(&dir);
}

// ---- loading, deleting, downloading ----

#[test]
fn the_engine_checks_a_custom_file_without_a_pin_and_never_removes_it() {
    let _guard = registry_guard();
    let dir = scratch_dir("custom", "load");
    let (model, found) = registered_one("mine.bin", &dir, 2 * MB);
    let models = scratch_dir("custom", "models");
    assert_eq!(verify_engine_files(&models, found), Ok(()));
    assert!(verified_stamp(&models, found).is_some());
    // Damaged (the magic is gone): refused as a failed load, and the file stays.
    fs::write(&model.path, b"damaged").unwrap();
    assert_eq!(verify_engine_files(&models, found), Err(VOICE_ERR_LOAD.to_string()));
    assert!(std::path::Path::new(&model.path).is_file());
    // Gone: its own error key.
    fs::remove_file(&model.path).unwrap();
    assert_eq!(verify_engine_files(&models, found), Err(VOICE_ERR_CUSTOM_MISSING.to_string()));
    assert_eq!(check_before_load(std::path::Path::new(&model.path)), Err(VOICE_ERR_CUSTOM_MISSING.to_string()));
    register(&[]);
    let _ = fs::remove_dir_all(&dir);
    let _ = fs::remove_dir_all(&models);
}

#[cfg(feature = "whisper")]
#[test]
fn a_failed_load_of_a_custom_file_never_deletes_it() {
    let _guard = registry_guard();
    let dir = scratch_dir("custom", "failed");
    let (model, found) = registered_one("mine.bin", &dir, 2 * MB);
    let path = std::path::PathBuf::from(&model.path);
    let key = crate::whisper_engine::real::load_failure_key("load: broken", &path, &found.asset);
    assert_eq!(key, VOICE_ERR_LOAD);
    assert!(path.is_file());
    // A file that vanished between the start and the load keeps the message that says so.
    fs::remove_file(&path).unwrap();
    let models = scratch_dir("custom", "failed-models");
    let err = verify_engine_files(&models, found).unwrap_err();
    assert_eq!(crate::whisper_engine::real::load_failure_key(&err, &path, &found.asset), VOICE_ERR_CUSTOM_MISSING);
    let _ = fs::remove_dir_all(&models);
    register(&[]);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn deleting_a_custom_model_is_refused() {
    let _guard = registry_guard();
    let dir = scratch_dir("custom", "delete");
    let (model, found) = registered_one("mine.bin", &dir, 2 * MB);
    let active = std::sync::Mutex::new(None);
    assert_eq!(delete_model_in(&dir, found, &active), Err(WHISPER_ERR_UNKNOWN.to_string()));
    assert!(std::path::Path::new(&model.path).is_file());
    register(&[]);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn the_download_queue_refuses_custom_ids() {
    let _guard = registry_guard();
    let dir = scratch_dir("custom", "queue");
    let (model, _) = registered_one("mine.bin", &dir, 2 * MB);
    assert!(whisper_model(&model.id).is_some());
    assert_eq!(
        grant_whisper_download_consent(Some(vec![model.id.clone()]), None),
        Err(WHISPER_ERR_UNKNOWN.to_string())
    );
    assert_eq!(
        grant_whisper_download_consent(Some(vec![WHISPER_BASE.to_string(), model.id.clone()]), None),
        Err(WHISPER_ERR_UNKNOWN.to_string())
    );
    register(&[]);
    let _ = fs::remove_dir_all(&dir);
}

// ---- catalog and worker hand-over ----

#[test]
fn the_catalog_lists_custom_models_after_the_built_in_ones() {
    let _guard = registry_guard();
    let dir = scratch_dir("custom", "catalog");
    let (model, found) = registered_one("mine.bin", &dir, 2 * MB);
    let gone = CustomModel { id: id_for_path(&dir.join("gone.bin").to_string_lossy()), path: dir.join("gone.bin").to_string_lossy().into_owned(), name: "gone".into(), bytes: 2 * MB };
    register(&[model.clone(), gone.clone()]);
    let custom = registered();
    let models_dir = scratch_dir("custom", "catalog-models");
    let catalog = build_catalog(Some(&models_dir), SystemProfile { physical_cores: 4, logical_cores: 8, ram_gb: 16, avx2: true }, None, &custom);
    assert_eq!(catalog.models.len(), WHISPER_MODELS.len() + 2);
    assert!(catalog.models[..WHISPER_MODELS.len()].iter().all(|m| !m.custom && m.name.is_none()));
    let mine = &catalog.models[WHISPER_MODELS.len()];
    assert_eq!((mine.id, mine.custom, mine.downloaded), (found.id, true, true));
    assert_eq!(mine.name.as_deref(), Some("mine"));
    assert_eq!(mine.bytes, model.bytes);
    assert_eq!(mine.min_ram_gb, min_ram_gb(model.bytes));
    assert_eq!(mine.vram_bytes as u128, required_bytes(model.bytes));
    // The entry whose file is gone stays listed, shown as missing.
    let missing = &catalog.models[WHISPER_MODELS.len() + 1];
    assert_eq!((missing.id, missing.custom, missing.downloaded), (found_id(&gone.id), true, false));
    // Built-in cards carry their need too.
    assert_eq!(catalog.models[0].vram_bytes as u128, required_bytes(WHISPER_MODELS[0].asset.bytes));
    // The shape the window reads: the flag is always there, the name only for custom models.
    let json = serde_json::to_value(&catalog).unwrap();
    assert_eq!(json["models"][0]["custom"], false);
    assert!(json["models"][0].get("name").is_none());
    assert_eq!(json["models"][WHISPER_MODELS.len()]["custom"], true);
    assert_eq!(json["models"][WHISPER_MODELS.len()]["name"], "mine");
    register(&[]);
    let _ = fs::remove_dir_all(&dir);
    let _ = fs::remove_dir_all(&models_dir);
}

fn found_id(id: &str) -> &'static str {
    whisper_model(id).map(|m| m.id).unwrap_or("")
}

#[test]
fn the_graphics_snapshot_names_the_need_of_each_custom_model() {
    let _guard = registry_guard();
    let dir = scratch_dir("custom", "vram");
    let (model, _) = registered_one("mine.bin", &dir, 2 * MB);
    let needs = crate::whisper_vram::all_model_needs();
    assert_eq!(u128::from(needs[&model.id]), required_bytes(model.bytes));
    assert!(needs.contains_key(WHISPER_BASE));
    register(&[]);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn the_worker_gets_a_custom_path_as_one_plain_word() {
    for path in [r"C:\models\a.bin", r"D:\Sprach Modelle\ü ß 日本\m.bin", "C:\\a b\\c.bin"] {
        let word = encode_path_arg(path);
        assert!(word.starts_with("p:"));
        assert!(word.bytes().all(|b| b.is_ascii_alphanumeric() || b == b':'));
        assert_eq!(decode_path_arg(&word).as_deref(), Some(path));
    }
    for bad in ["", "p:", "p:abc", "p:zz", "x:6162", "6162", "p:ff", "p:é1"] {
        assert_eq!(decode_path_arg(bad), None, "{bad:?}");
    }
    // A stamp word is not a path word.
    assert_eq!(decode_path_arg("123-456"), None);
}

#[test]
fn the_worker_only_takes_the_file_its_id_names() {
    let _guard = registry_guard();
    let dir = scratch_dir("custom", "worker");
    let path = make_file(&dir, "mine.bin", &MAGIC, 2 * MB);
    let id = id_for_path(&path);
    register(&[]);
    let model = register_for_worker(&id, &path).expect("matching id and file");
    assert_eq!(model.id, id);
    // Another id for the same file, a built-in id and a file that is no model are all refused.
    assert!(register_for_worker("custom:00000000", &path).is_none());
    assert!(register_for_worker(WHISPER_BASE, &path).is_none());
    let bad = make_file(&dir, "bad.bin", b"nope", 2 * MB);
    assert!(register_for_worker(&id_for_path(&bad), &bad).is_none());
    register(&[]);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn a_replaced_file_added_again_takes_its_new_size() {
    let dir = scratch_dir("custom", "replaced");
    let path = make_file(&dir, "swap.bin", &MAGIC, 3 * MB);
    let mut list = Vec::new();
    add_models(&mut list, std::slice::from_ref(&path), &validate_file);
    make_file(&dir, "swap.bin", &MAGIC, 6 * MB);
    let again = add_models(&mut list, std::slice::from_ref(&path), &validate_file);
    assert_eq!(list.len(), 1);
    assert_eq!(list[0].bytes, 6 * MB);
    assert_eq!(again.added, list);
    assert!(again.rejected.is_empty());
    let _ = fs::remove_dir_all(&dir);
}
