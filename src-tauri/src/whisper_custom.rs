use super::*;
use crate::whisper_cmds::is_network_or_device_path;
use std::collections::HashMap;
use std::io::Read;

// ---------------------------------------------------------------------------
// Custom model files. The user can point the app at ggml model files (whisper.cpp format) of
// their own. They stay where they are: the app remembers the path, never copies or deletes the
// file, and loads it without the pinned hash check (the user picked it; the voice-activity file
// stays pinned). The list lives in the `whisperCustomModels` setting as JSON.
// ---------------------------------------------------------------------------

pub(crate) const SETTING: &str = "whisperCustomModels";
// Every custom id starts with this, followed by eight hex digits of the path's hash.
pub(crate) const ID_PREFIX: &str = "custom:";
// whisper.cpp's file magic ("ggml" as a little-endian 32-bit number at offset 0).
const GGML_MAGIC: u32 = 0x6767_6d6c;
// Anything smaller cannot be a speech model.
const MIN_BYTES: u64 = 1 << 20;
// Most files accepted in the list, so a bad setting cannot grow without bound.
const MAX_MODELS: usize = 64;
// Longest path accepted: it also travels on a command line to the graphics worker.
const MAX_PATH_BYTES: usize = 2048;

pub(crate) const WHISPER_ERR_CUSTOM_NOT_LOCAL: &str = "whisper-custom-not-local";
pub(crate) const WHISPER_ERR_CUSTOM_MISSING: &str = "whisper-custom-missing";
pub(crate) const WHISPER_ERR_CUSTOM_NOT_GGML: &str = "whisper-custom-not-ggml";
pub(crate) const WHISPER_ERR_CUSTOM_TOO_SMALL: &str = "whisper-custom-too-small";
// The list already holds the most models it takes.
pub(crate) const WHISPER_ERR_CUSTOM_TOO_MANY: &str = "whisper-custom-too-many";
// A dictation start with a custom model whose file is gone.
pub(crate) const VOICE_ERR_CUSTOM_MISSING: &str = "voice-whisper-custom-missing";

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub(crate) struct CustomModel {
    pub(crate) id: String,
    pub(crate) path: String,
    pub(crate) name: String,
    pub(crate) bytes: u64,
}

// One file that was not added, with the reason (an error key).
#[derive(Serialize, Clone, Debug, PartialEq, Eq)]
pub(crate) struct Rejected {
    pub(crate) path: String,
    pub(crate) error: String,
}

#[derive(Serialize, Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct AddResult {
    pub(crate) added: Vec<CustomModel>,
    pub(crate) rejected: Vec<Rejected>,
}

// An entry the app itself could have written: a local absolute path and the id that path gives.
// A list edited by hand or brought in from elsewhere cannot smuggle in another shape.
fn well_formed(model: &CustomModel) -> bool {
    model.path.len() <= MAX_PATH_BYTES
        && Path::new(&model.path).is_absolute()
        && !is_network_or_device_path(&model.path)
        && model.id == id_for_path(&model.path)
}

// The saved list; anything that does not parse reads as empty, an entry that does not fit is dropped.
pub(crate) fn parse_list(json: &str) -> Vec<CustomModel> {
    serde_json::from_str::<Vec<CustomModel>>(json)
        .map(|list| list.into_iter().filter(well_formed).take(MAX_MODELS).collect())
        .unwrap_or_default()
}

pub(crate) fn list_to_json(list: &[CustomModel]) -> String {
    serde_json::to_string(list).unwrap_or_else(|_| "[]".to_string())
}

// "custom:" and eight hex digits of the SHA-256 of the path (case-folded: Windows paths are).
pub(crate) fn id_for_path(path: &str) -> String {
    let digest = crate::ffmpeg::sha256(path.to_lowercase().as_bytes());
    format!("{ID_PREFIX}{}", &crate::ffmpeg::hex_lower(&digest)[..8])
}

// Whether the first four bytes are whisper.cpp's file magic.
pub(crate) fn has_ggml_magic(head: &[u8]) -> bool {
    head.len() >= 4 && u32::from_le_bytes([head[0], head[1], head[2], head[3]]) == GGML_MAGIC
}

fn read_head(path: &Path) -> std::io::Result<[u8; 4]> {
    let mut head = [0u8; 4];
    fs::File::open(path)?.read_exact(&mut head)?;
    Ok(head)
}

// Checks one file and describes it: a local path (no network share, no device path) to a regular
// file of more than 1 MB that starts with the ggml magic. The name is the file's stem.
pub(crate) fn validate_file(path: &str) -> Result<CustomModel, String> {
    if path.len() > MAX_PATH_BYTES || is_network_or_device_path(path) {
        return Err(WHISPER_ERR_CUSTOM_NOT_LOCAL.to_string());
    }
    let p = Path::new(path);
    if !p.is_absolute() {
        return Err(WHISPER_ERR_CUSTOM_NOT_LOCAL.to_string());
    }
    let meta = fs::metadata(p).ok().filter(|m| m.is_file()).ok_or_else(|| WHISPER_ERR_CUSTOM_MISSING.to_string())?;
    if meta.len() <= MIN_BYTES {
        return Err(WHISPER_ERR_CUSTOM_TOO_SMALL.to_string());
    }
    let head = read_head(p).map_err(|_| WHISPER_ERR_CUSTOM_MISSING.to_string())?;
    if !has_ggml_magic(&head) {
        return Err(WHISPER_ERR_CUSTOM_NOT_GGML.to_string());
    }
    let name = p.file_stem().map(|s| s.to_string_lossy().into_owned()).filter(|s| !s.is_empty()).unwrap_or_else(|| "model".to_string());
    Ok(CustomModel { id: id_for_path(path), path: path.to_string(), name, bytes: meta.len() })
}

// Adds the files that pass `validate`; one that is already in the list (same path) is left as
// it is, unless another file now lies there: then its entry takes the new size and name and
// counts as added. Every refusal is reported with its reason, the others are still added.
pub(crate) fn add_models(
    list: &mut Vec<CustomModel>,
    paths: &[String],
    validate: &dyn Fn(&str) -> Result<CustomModel, String>,
) -> AddResult {
    let mut result = AddResult::default();
    for path in paths {
        match validate(path) {
            Ok(model) => {
                if let Some(listed) = list.iter_mut().find(|m| m.id == model.id) {
                    if listed.bytes != model.bytes || listed.name != model.name {
                        listed.bytes = model.bytes;
                        listed.name = model.name;
                        result.added.push(listed.clone());
                    }
                    continue;
                }
                if list.len() >= MAX_MODELS {
                    result.rejected.push(Rejected { path: path.clone(), error: WHISPER_ERR_CUSTOM_TOO_MANY.to_string() });
                    continue;
                }
                list.push(model.clone());
                result.added.push(model);
            }
            Err(error) => result.rejected.push(Rejected { path: path.clone(), error }),
        }
    }
    result
}

// The verdict of `validate` for every path, read once and without any lock held: the file
// checks touch the disk (a stalled drive must not hold up the store).
pub(crate) fn check_all(
    paths: &[String],
    validate: &dyn Fn(&str) -> Result<CustomModel, String>,
) -> HashMap<String, Result<CustomModel, String>> {
    paths.iter().map(|p| (p.clone(), validate(p))).collect()
}

// Forgets a model: the list entry goes, the file is never touched. False when it was not there.
pub(crate) fn remove_model(list: &mut Vec<CustomModel>, id: &str) -> bool {
    let before = list.len();
    list.retain(|m| m.id != id);
    list.len() != before
}

// The checks right before the engine opens a custom file: still there and still a ggml file. The
// file is never hashed against a pin and never removed, whatever is wrong with it.
pub(crate) fn check_before_load(path: &Path) -> Result<(), String> {
    if !fs::metadata(path).is_ok_and(|m| m.is_file()) {
        return Err(VOICE_ERR_CUSTOM_MISSING.to_string());
    }
    match read_head(path) {
        Ok(head) if has_ggml_magic(&head) => Ok(()),
        _ => Err(VOICE_ERR_LOAD.to_string()),
    }
}

// The graphics worker is a child process that cannot read the settings: a custom model's path
// reaches it as one command-line word, "p:" and the path's UTF-8 bytes in hex.
pub(crate) fn encode_path_arg(path: &str) -> String {
    format!("p:{}", crate::ffmpeg::hex_lower(path.as_bytes()))
}

pub(crate) fn decode_path_arg(word: &str) -> Option<String> {
    let hex = word.strip_prefix("p:")?;
    if hex.is_empty() || hex.len() % 2 != 0 || hex.len() > MAX_PATH_BYTES * 2 || !hex.is_ascii() {
        return None;
    }
    let bytes: Option<Vec<u8>> = (0..hex.len()).step_by(2).map(|i| u8::from_str_radix(&hex[i..i + 2], 16).ok()).collect();
    String::from_utf8(bytes?).ok()
}

// Graphics memory a custom model needs: the same rule as the built-in ones.
#[cfg(test)]
pub(crate) fn vram_bytes(model: &CustomModel) -> u64 {
    required_bytes(model.bytes).min(u128::from(u64::MAX)) as u64
}

// ---------- Registry: custom models as catalog models ----------

// The models the rest of the engine knows by id. A custom model is a `WhisperModel` whose file
// name is the full path (joining it onto the models folder then yields the path itself) and
// whose pin is empty. The entries are leaked once per id: they are tiny and the lookups hand out
// `&'static` references like the built-in list does.
static REGISTRY: Mutex<Vec<&'static WhisperModel>> = Mutex::new(Vec::new());

fn leak(text: String) -> &'static str {
    Box::leak(text.into_boxed_str())
}

fn to_model(custom: &CustomModel) -> WhisperModel {
    let lower = custom.name.to_lowercase();
    WhisperModel {
        id: leak(custom.id.clone()),
        label_key: "",
        quality_key: "",
        asset: WhisperAsset { file: leak(custom.path.clone()), url: "", bytes: custom.bytes, sha256: "" },
        page_url: "",
        min_ram_gb: min_ram_gb(custom.bytes),
        // Models of the large-v3 family loop without the tuned settings; the file name tells.
        large_v3: lower.contains("large-v3") || lower.contains("large_v3"),
    }
}

// Makes exactly these models the registered ones. An unchanged entry (same id, path, size)
// keeps its reference.
pub(crate) fn register(list: &[CustomModel]) {
    let mut registry = REGISTRY.lock().unwrap_or_else(|e| e.into_inner());
    let old: HashMap<&str, &'static WhisperModel> = registry.iter().map(|m| (m.id, *m)).collect();
    let next: Vec<&'static WhisperModel> = list
        .iter()
        .map(|c| match old.get(c.id.as_str()) {
            Some(m) if m.asset.file == c.path && m.asset.bytes == c.bytes => *m,
            _ => Box::leak(Box::new(to_model(c))),
        })
        .collect();
    *registry = next;
}

// Reads the saved list out of the settings and registers it.
pub(crate) fn sync_from_settings(settings: &Settings) -> Vec<CustomModel> {
    let list = settings.ui_texts.get(SETTING).map(|json| parse_list(json)).unwrap_or_default();
    register(&list);
    list
}

pub(crate) fn lookup(id: &str) -> Option<&'static WhisperModel> {
    REGISTRY.lock().unwrap_or_else(|e| e.into_inner()).iter().find(|m| m.id == id).copied()
}

pub(crate) fn registered() -> Vec<&'static WhisperModel> {
    REGISTRY.lock().unwrap_or_else(|e| e.into_inner()).clone()
}

// A custom model for the worker child, which gets the file's path on its command line instead
// of reading the settings: registered under the id it was given.
#[cfg_attr(not(feature = "whisper"), allow(dead_code))]
pub(crate) fn register_for_worker(id: &str, path: &str) -> Option<&'static WhisperModel> {
    if !id.starts_with(ID_PREFIX) {
        return None;
    }
    let model = validate_file(path).ok().filter(|m| m.id == id)?;
    register(std::slice::from_ref(&model));
    lookup(id)
}

// ---------- Commands ----------

fn store_list(app: &AppHandle, state: &State<'_, Db>, edit: impl FnOnce(&mut Vec<CustomModel>) -> bool) -> Result<bool, String> {
    let mut store = lock(state);
    let original = store.settings.ui_texts.get(SETTING).cloned();
    let mut list = original.as_deref().map(parse_list).unwrap_or_default();
    if !edit(&mut list) {
        register(&list);
        return Ok(false);
    }
    store.settings.ui_texts.insert(SETTING.to_string(), list_to_json(&list));
    if !save_settings(app, &store.settings) {
        // Not on disk, so not in memory either.
        match original {
            Some(v) => store.settings.ui_texts.insert(SETTING.to_string(), v),
            None => store.settings.ui_texts.remove(SETTING),
        };
        return Err("settings: not saved".to_string());
    }
    register(&list);
    Ok(true)
}

// Adds the picked files to the custom models. Each file is checked on its own: the ones that
// pass are added, the others come back with the reason in `rejected`.
#[tauri::command(async)]
pub(crate) fn add_whisper_custom_models(
    app: AppHandle,
    state: State<'_, Db>,
    paths: Vec<String>,
) -> Result<AddResult, String> {
    if paths.len() > MAX_MODELS {
        return Err(WHISPER_ERR_CUSTOM_TOO_MANY.to_string());
    }
    // Every file is read before the store is locked; under the lock the list only merges.
    let checked = check_all(&paths, &validate_file);
    let verdict = |path: &str| checked.get(path).cloned().unwrap_or_else(|| Err(WHISPER_ERR_UNKNOWN.to_string()));
    let mut result = AddResult::default();
    store_list(&app, &state, |list| {
        result = add_models(list, &paths, &verdict);
        !result.added.is_empty()
    })?;
    Ok(result)
}

// The file dialog for the own models: several ggml files at once, `.bin` only. The files are
// big and stay where they are, so unlike the picture pickers this grants the webview no access
// to them: it only returns the paths.
#[tauri::command]
pub(crate) async fn pick_whisper_model_files(app: AppHandle, win: tauri::Window) -> Vec<String> {
    let label = win.label().to_string();
    let picked = tauri::async_runtime::spawn_blocking(move || {
        crate::floating::on_dialog_thread(move || {
            file_dialog_for(&app, &label)
                .add_filter("ggml", &["bin"])
                .pick_files()
                .map(|files| files.into_iter().map(|p| p.to_string_lossy().into_owned()).collect::<Vec<String>>())
        })
        .flatten()
    })
    .await
    .ok()
    .flatten();
    let _ = win.set_focus();
    picked.unwrap_or_default()
}

// Forgets a custom model; the file stays where it is.
#[tauri::command(async)]
pub(crate) fn remove_whisper_custom_model(app: AppHandle, state: State<'_, Db>, id: String) -> Result<(), String> {
    if !id.starts_with(ID_PREFIX) {
        return Err(WHISPER_ERR_UNKNOWN.to_string());
    }
    let mut found = false;
    store_list(&app, &state, |list| {
        found = remove_model(list, &id);
        found
    })?;
    if !found {
        return Err(WHISPER_ERR_UNKNOWN.to_string());
    }
    #[cfg(feature = "whisper")]
    crate::whisper_engine::real::forget_model(&id);
    Ok(())
}
