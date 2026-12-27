use super::*;

// ---------- OCR (Windows Media.Ocr, fully offline) ----------
//
// Text recognition from an image file or a snip-tool crop using Windows' built-in recognizer:
// no bundled OCR library, no network. Backend only; the buttons live in the frontend.
//
// `ocr_join_lines` is pure text logic, so plain `cargo test --lib` covers it on any platform.
// Everything else sits behind `#[cfg(windows)]`.

#[derive(Serialize)]
pub(crate) struct OcrLang {
    pub(crate) tag: String,
    pub(crate) label: String,
}

#[derive(Serialize, Clone)]
pub(crate) struct OcrResult {
    pub(crate) text: String,
    pub(crate) lang: String,
}

// ---------- OCR language packs, managed from inside the app ----------
//
// `OcrCap` mirrors one row of `Get-WindowsCapability -Online -Name "Language.OCR*"`. Size and
// version are what Windows reports: a size Windows does not know becomes `None` (the frontend
// renders "-"), never a guess.
#[derive(Serialize, Clone)]
pub(crate) struct OcrCap {
    pub(crate) name: String,
    pub(crate) tag: String,
    pub(crate) label: String,
    pub(crate) state: String,
    pub(crate) version: String,
    pub(crate) download_size: Option<u64>,
    pub(crate) install_size: Option<u64>,
}

// A capability row before its localized label is looked up. The label needs the WinRT
// `Language::CreateLanguage` call (Windows-only); the rest is plain JSON parsing, kept free of
// Windows APIs so the parser is unit-testable on any platform.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct OcrCapRaw {
    pub(crate) name: String,
    pub(crate) tag: String,
    pub(crate) state: String,
    pub(crate) version: String,
    pub(crate) download_size: Option<u64>,
    pub(crate) install_size: Option<u64>,
}

// What was last seen while a language was installed, kept across restarts (serialized into
// Settings.ui_texts, see ocr_lang_load_snapshots) so a Windows feature update that silently
// drops a language pack is still detected as "needs update" after relaunch.
#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
pub(crate) struct OcrCapSnapshot {
    pub(crate) version: String,
    pub(crate) installed: bool,
}

#[derive(Serialize, Clone)]
pub(crate) struct OcrInstallResult {
    pub(crate) ok: bool,
    pub(crate) error: Option<String>,
}

// Payload for the "ocr-lang-update-due" event (background watcher).
#[derive(Serialize, Clone)]
pub(crate) struct OcrLangUpdateDue {
    pub(crate) name: String,
    pub(crate) tag: String,
    pub(crate) label: String,
}

// ---------------------------------------------------------------------------
// Voice dictation via Windows.Media.SpeechRecognition. Same COM-per-thread rule as mod ocr.
// Safety rules: recognized text is never logged, no audio is written to disk, one session
// runs at a time, and recognition fails closed rather than send audio anywhere without the
// user's consent.
// ---------------------------------------------------------------------------

#[derive(Serialize, Clone)]
pub(crate) struct VoiceLang {
    pub(crate) tag: String,
    pub(crate) label: String,
    pub(crate) installed: bool,
}

#[derive(Serialize, Clone)]
pub(crate) struct VoiceSupport {
    pub(crate) supported: bool,
    pub(crate) engine: &'static str,
    pub(crate) langs: Vec<VoiceLang>,
    pub(crate) needs_online: bool,
}

// voice_start's success payload. `lang` is the tag actually resolved from "auto" or the
// requested one; the frontend needs it to run spoken-command post-processing in the language
// really being recognized, which may differ from the UI language.
#[derive(Serialize, Clone)]
pub(crate) struct VoiceStartResult {
    pub(crate) id: u64,
    pub(crate) lang: String,
}

// Payload for voice-partial / voice-text.
#[derive(Serialize, Clone)]
pub(crate) struct VoiceTextEvent {
    pub(crate) id: u64,
    pub(crate) token: u64,
    pub(crate) text: String,
}

// Payload for voice-phrase-end: a phrase was handed over to be recognized.
#[derive(Serialize, Clone)]
pub(crate) struct VoicePhraseEndEvent {
    pub(crate) id: u64,
    pub(crate) token: u64,
}

// Payload for voice-stopped.
#[derive(Serialize, Clone)]
pub(crate) struct VoiceStoppedEvent {
    pub(crate) id: u64,
    pub(crate) token: u64,
    pub(crate) reason: String, // manual | silence | max | error | shutdown
}

// Payload for voice-error.
#[derive(Serialize, Clone)]
pub(crate) struct VoiceErrorEvent {
    pub(crate) id: u64,
    pub(crate) token: u64,
    pub(crate) code: String,
    // The Windows default microphone, set only on voice-nothing-heard.
    pub(crate) mic: Option<String>,
}

// One session at a time: a second voice_start while this holds Some(..) gets voice-busy
// instead of opening a second recognizer. `ended` flips true once, inside the session's
// Completed handler, before voice-stopped is emitted; every stop path (button, hotkey,
// shutdown, hard cap, silence) reads it first so a finished session is never stopped twice,
// since a second StopAsync on a Completed session throws (0x80131509).
pub(crate) struct VoiceHandle {
    pub(crate) id: u64,
    pub(crate) stop: std::sync::mpsc::Sender<&'static str>,
    pub(crate) ended: std::sync::Arc<std::sync::atomic::AtomicBool>,
}
// Second field: claimed while a voice_start call is between its busy check and the real
// VoiceHandle landing in the first field (see voice_start).
pub(crate) struct VoiceState(
    pub(crate) Mutex<Option<VoiceHandle>>,
    pub(crate) std::sync::atomic::AtomicBool,
    pub(crate) std::sync::atomic::AtomicBool,
);

pub(crate) const MAX_OCR_IMAGE_BYTES: u64 = 200 * 1024 * 1024; // a single image, not a whole export (MAX_IMPORT_BYTES)
// Encoded length of a data URL handed over IPC; a 4K PNG from the screenshot editor is
// ~40 MB, so this only stops runaway input.
pub(crate) const MAX_IMAGE_DATA_URL_BYTES: u64 = 200 * 1024 * 1024;
pub(crate) const OCR_IMAGE_EXTS: [&str; 5] = ["png", "jpg", "jpeg", "bmp", "webp"];

// Shared oversized-input guard for a data URL decoded from IPC: each caller supplies its own
// ceiling (OCR keeps MAX_OCR_IMAGE_BYTES).
pub(crate) fn data_url_within_limit(data_url: &str, limit: u64) -> bool {
    data_url.len() as u64 <= limit
}

// Pure decision for mod ocr's resize_for_ocr: shrink an oversized image to max_dim, enlarge a
// very small one 2x, or leave it. Outside `#[cfg(windows)]` so it is unit-testable anywhere.
pub(crate) fn ocr_resize_target(w: u32, h: u32, max_dim: u32, upscale_below_px: u32) -> Option<(u32, u32)> {
    if w > max_dim || h > max_dim {
        let scale = max_dim as f64 / (w.max(h) as f64);
        let nw = ((w as f64 * scale).round() as u32).max(1);
        let nh = ((h as f64 * scale).round() as u32).max(1);
        Some((nw, nh))
    } else {
        // Windows' recognizer returns nothing for a picture with a side under 40 px: a flat
        // strip is enlarged until its shorter side reaches it, as far as max_dim allows.
        let base: f64 = if w.max(h) < upscale_below_px { 2.0 } else { 1.0 };
        let need = OCR_MIN_SIDE_PX as f64 / w.min(h).max(1) as f64;
        let scale = base.max(need).min(max_dim as f64 / w.max(h).max(1) as f64);
        let grown = |side: u32| ((side as f64 * scale).ceil() as u32).min(max_dim);
        (scale > 1.0).then(|| (grown(w), grown(h)))
    }
}

// The smallest side handed to the recognizer: its own limit of 40 px plus a margin.
pub(crate) const OCR_MIN_SIDE_PX: u32 = 48;

// Where max_dim stopped the enlargement, the picture is centred on a canvas of its corner
// colour that has the minimum size. None when both sides already reach it.
pub(crate) fn ocr_pad_to_min(img: &image::DynamicImage) -> Option<image::DynamicImage> {
    let (w, h) = (img.width(), img.height());
    if w == 0 || h == 0 || (w >= OCR_MIN_SIDE_PX && h >= OCR_MIN_SIDE_PX) {
        return None;
    }
    let small = img.to_rgba8();
    let (cw, ch) = (w.max(OCR_MIN_SIDE_PX), h.max(OCR_MIN_SIDE_PX));
    let mut canvas = image::RgbaImage::from_pixel(cw, ch, *small.get_pixel(0, 0));
    image::imageops::replace(&mut canvas, &small, ((cw - w) / 2) as i64, ((ch - h) / 2) as i64);
    Some(image::DynamicImage::ImageRgba8(canvas))
}

// The file types WinRT's BitmapDecoder reads on every Windows install. Anything else the picker
// accepts (webp needs the optional WebP codec, absent on N/LTSC editions) is handed over as a
// PNG copy that the image crate decoded, so recognition never depends on that codec.
pub(crate) fn ocr_needs_png_copy(path: &Path) -> bool {
    let ext = path.extension().and_then(|e| e.to_str()).map(|e| e.to_lowercase());
    !matches!(ext.as_deref(), Some("png" | "jpg" | "jpeg" | "bmp"))
}

// StorageFile::GetFileFromPathAsync only takes a plain backslash path. A forward-slash path
// (from a webview or a script) or an extended-length one fails with a bad-pathname error.
pub(crate) fn winrt_file_path(path: &str) -> String {
    let flat = path.replace('/', r"\");
    if let Some(rest) = flat.strip_prefix(r"\\?\UNC\") {
        return format!(r"\\{rest}");
    }
    match flat.strip_prefix(r"\\?\") {
        Some(rest) => rest.to_string(),
        None => flat,
    }
}

// The file a window asks to read: only one the user picked this session, so a window cannot read
// the text out of any picture on the disk.
pub(crate) fn ocr_picked_path(path: &str) -> Result<PathBuf, String> {
    if !crate::asset_scope::is_picked_file(path) {
        return Err("not a picked file".to_string());
    }
    ocr_validate_path(path)
}

pub(crate) fn ocr_validate_path(path: &str) -> Result<PathBuf, String> {
    // Text gate first: a UNC spelling is refused before the file system is asked anything.
    if is_network_path(path) {
        return Err("unsupported image type".to_string());
    }
    let p = Path::new(path);
    let meta = fs::metadata(p).map_err(|e| e.to_string())?;
    if !meta.is_file() {
        return Err("not a file".to_string());
    }
    let ext_ok = p
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| OCR_IMAGE_EXTS.contains(&e.to_lowercase().as_str()))
        .unwrap_or(false);
    if !ext_ok {
        return Err("unsupported image type".to_string());
    }
    check_import_size(p, MAX_OCR_IMAGE_BYTES)?;
    Ok(p.to_path_buf())
}

// Join OCR'd lines back into readable text. A line not ending in sentence-ending punctuation,
// followed by a line starting with a lowercase letter, is a mid-sentence wrap and is joined
// with a space. An empty recognized line is a paragraph break, kept as a blank line.
// Everything else stays on its own line. Right-to-left scripts are not special-cased:
// Windows' result already has lines in reading order, and this only inspects whitespace and
// case at the edges.
pub(crate) fn ocr_join_lines(lines: &[String]) -> String {
    fn ends_sentence(line: &str) -> bool {
        let trimmed = line.trim_end_matches(['"', '\'', ')', ']', '\u{201d}', '\u{2019}']);
        matches!(trimmed.chars().last(), Some(c) if matches!(c, '.' | '!' | '?' | '\u{2026}'))
    }
    fn starts_lowercase(line: &str) -> bool {
        line.trim_start().chars().next().map(|c| c.is_lowercase()).unwrap_or(false)
    }

    let mut out = String::new();
    let mut prev: Option<&str> = None;
    for raw in lines {
        let line = raw.trim_end_matches(['\r', '\n']);
        if line.trim().is_empty() {
            out.push_str("\n\n");
            prev = None;
            continue;
        }
        match prev {
            None => out.push_str(line),
            Some(p) if !ends_sentence(p) && starts_lowercase(line) => {
                out.push(' ');
                out.push_str(line.trim_start());
            }
            Some(_) => {
                out.push('\n');
                out.push_str(line);
            }
        }
        prev = Some(line);
    }
    out
}

// Assembles the final OCR text from the recognized lines and trims it: an image whose lines
// are all empty must yield an empty string, not a run of newlines, so the caller can tell
// "nothing was recognized" from a result.
pub(crate) fn ocr_assemble_text(lines: &[String], join_lines: bool) -> String {
    let joined = if join_lines { ocr_join_lines(lines) } else { lines.join("\n") };
    joined.trim().to_string()
}

// Strict allowlist check for a capability Name, before it is used to build a PowerShell
// argument. Anchored on the whole string, so "Language.OCR~~~de-DE~0.0.1.0; rm -rf" is
// rejected: its trailing bytes do not match the required "~0.0.1.0" suffix. The tag is
// further restricted to [A-Za-z0-9-], so a name that passes can never contain a shell
// metacharacter. `prefix` is "Language.OCR~~~" or "Language.Speech~~~" (CapKind::prefix(),
// inside mod ocr), kept a plain &str because these functions run before the #[cfg(windows)]
// branch in every caller and CapKind is windows-only.
pub(crate) fn ocr_capability_name_is_well_formed(prefix: &str, name: &str) -> bool {
    const SUFFIX: &str = "~0.0.1.0";
    if name.len() < prefix.len() + SUFFIX.len() + 2 {
        return false; // too short to hold prefix + a 2-char tag + suffix
    }
    if !name.starts_with(prefix) || !name.ends_with(SUFFIX) {
        return false;
    }
    let tag = &name[prefix.len()..name.len() - SUFFIX.len()];
    tag.len() >= 2 && tag.len() <= 12 && tag.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
}

// Pulls "<tag>" out of "Language.OCR~~~<tag>~0.0.1.0" (or the Speech equivalent). None for
// anything without that exact shape; callers pass validated names, but this stays total
// rather than panicking.
pub(crate) fn ocr_tag_from_capability_name(prefix: &str, name: &str) -> Option<String> {
    let rest = name.strip_prefix(prefix)?;
    let tag = rest.split('~').next()?;
    (!tag.is_empty()).then(|| tag.to_string())
}

// Parses `Get-WindowsCapability -Online -Name "Language.OCR*" | Select-Object Name, State,
// Version, DownloadSize, InstallSize | ConvertTo-Json` output. PowerShell's ConvertTo-Json
// emits a single object (not a one-element array) when exactly one matches; both shapes are
// accepted. A field Windows did not report (DownloadSize/InstallSize on an installed
// capability, say) becomes `None`, never `Some(0)`.
//
// `State` comes back as the bare integer on real systems
// (`Microsoft.Dism.Commands.WindowsCapabilityState`, e.g. 0 = not present, 4 = installed) but
// may be the enum's string name on other Windows/PowerShell versions, so both shapes are
// accepted. An unrecognized numeric code maps to NotPresent: it gates whether the UI thinks a
// language is usable, so understating readiness is the safe default.
pub(crate) fn ocr_capability_state_from_value(v: &serde_json::Value) -> String {
    match v {
        serde_json::Value::String(s) => s.clone(),
        serde_json::Value::Number(n) => match n.as_i64() {
            Some(4) => "Installed".to_string(),
            _ => "NotPresent".to_string(),
        },
        _ => String::new(),
    }
}

pub(crate) fn ocr_parse_capabilities_json(prefix: &str, json: &str) -> Result<Vec<OcrCapRaw>, String> {
    let trimmed = json.trim();
    if trimmed.is_empty() {
        return Ok(Vec::new());
    }
    let value: serde_json::Value = serde_json::from_str(trimmed).map_err(|e| e.to_string())?;
    let items: Vec<serde_json::Value> = match value {
        serde_json::Value::Array(a) => a,
        obj @ serde_json::Value::Object(_) => vec![obj],
        serde_json::Value::Null => Vec::new(),
        _ => return Err("unexpected PowerShell output shape".to_string()),
    };
    let mut out = Vec::with_capacity(items.len());
    for item in items {
        let name = item.get("Name").and_then(|v| v.as_str()).unwrap_or_default().to_string();
        if name.is_empty() {
            continue;
        }
        let tag = ocr_tag_from_capability_name(prefix, &name).unwrap_or_default();
        let state = item.get("State").map(ocr_capability_state_from_value).unwrap_or_default();
        let version = item.get("Version").and_then(|v| v.as_str()).unwrap_or_default().to_string();
        // Real Windows output uses 0 as a "not reported" placeholder, even for an installed
        // capability with real disk usage. Fold it into None like an absent field, so the UI shows
        // "-" rather than a misleading "Download (0 B)".
        let download_size = item.get("DownloadSize").and_then(|v| v.as_u64()).filter(|&n| n != 0);
        let install_size = item.get("InstallSize").and_then(|v| v.as_u64()).filter(|&n| n != 0);
        out.push(OcrCapRaw { name, tag, state, version, download_size, install_size });
    }
    Ok(out)
}

// "Updatable" (worth a background notice) is narrower than "not installed": a language
// Windows never reported as installed is new, not a regression. Only a previously installed
// language that changed version or vanished (state flipped to NotPresent, as after a Windows
// feature update removes language packs) counts.
pub(crate) fn ocr_lang_needs_update(previous: Option<&OcrCapSnapshot>, current_state: &str, current_version: &str) -> bool {
    match previous {
        None => false,
        Some(prev) => {
            if !prev.installed {
                return false;
            }
            if current_state != "Installed" {
                return true;
            }
            current_version != prev.version
        }
    }
}

// Shared by OCR and voice language-pack bookkeeping: "ocrLangVersions"/"ocrLangNextCheck" for
// CapKind::Ocr, "voiceLangVersions"/"voiceLangNextCheck" for CapKind::Speech.
#[cfg(windows)]
pub(crate) fn lang_versions_key(kind: ocr::CapKind) -> String {
    format!("{}LangVersions", kind.slug())
}
#[cfg(windows)]
pub(crate) fn lang_next_check_key(kind: ocr::CapKind) -> String {
    format!("{}LangNextCheck", kind.slug())
}

// Cross-restart bookkeeping for the "updatable?" decision: a JSON blob (tag ->
// OcrCapSnapshot) in the free-form ui_texts map rather than a new Settings field.
#[cfg(windows)]
pub(crate) fn lang_load_snapshots(settings: &Settings, kind: ocr::CapKind) -> HashMap<String, OcrCapSnapshot> {
    settings
        .ui_texts
        .get(&lang_versions_key(kind))
        .and_then(|s| serde_json::from_str(s).ok())
        .unwrap_or_default()
}

#[cfg(windows)]
pub(crate) fn lang_save_snapshots(settings: &mut Settings, kind: ocr::CapKind, snapshots: &HashMap<String, OcrCapSnapshot>) {
    if let Ok(json) = serde_json::to_string(snapshots) {
        settings.ui_texts.insert(lang_versions_key(kind), json);
    }
}

#[tauri::command]
pub(crate) async fn ocr_languages() -> Result<Vec<OcrLang>, String> {
    #[cfg(windows)]
    {
        tauri::async_runtime::spawn_blocking(ocr::languages).await.map_err(|e| e.to_string())?
    }
}

// upscale_under_px, join_lines, lang and auto_pick_lang are sent by the frontend on every
// call (it holds the live values) instead of the backend re-reading them from Db state.
#[tauri::command]
pub(crate) async fn ocr_image(app: AppHandle, path: String, upscale_under_px: u32, join_lines: bool, lang: String, auto_pick_lang: bool) -> Result<OcrResult, String> {
    crate::require_capture_tools_for(&app)?;
    let validated = ocr_picked_path(&path)?;
    let upscale_under_px = upscale_under_px.clamp(100, 800);
    #[cfg(windows)]
    {
        tauri::async_runtime::spawn_blocking(move || ocr::recognize_file(&validated, upscale_under_px, join_lines, &lang, auto_pick_lang))
            .await
            .map_err(|e| e.to_string())?
    }
}

// Decode step of ocr_image_data, pure so the size ceiling and the "not a picture" answer are
// testable without an engine: an oversized or undecodable data URL never reaches recognition.
pub(crate) fn ocr_decode_data_url(data_url: &str) -> Result<image::RgbaImage, String> {
    if data_url.is_empty() || !data_url_within_limit(data_url, MAX_OCR_IMAGE_BYTES) {
        return Err("unsupported image type".to_string());
    }
    let bytes = data_url_bytes(data_url);
    decode_image_mem_oriented(&bytes).map(|img| img.to_rgba8()).ok_or_else(|| "unsupported image type".to_string())
}

// Same read as ocr_image, on the image the crop view hands over as a data URL (the chosen
// area, or the whole picture when the frame was left alone).
#[tauri::command]
pub(crate) async fn ocr_image_data(app: AppHandle, data_url: String, upscale_under_px: u32, join_lines: bool, lang: String, auto_pick_lang: bool) -> Result<OcrResult, String> {
    crate::require_capture_tools_for(&app)?;
    let upscale_under_px = upscale_under_px.clamp(100, 800);
    #[cfg(windows)]
    {
        tauri::async_runtime::spawn_blocking(move || {
            let img = ocr_decode_data_url(&data_url)?;
            ocr::recognize_crop(img, upscale_under_px, join_lines, &lang, auto_pick_lang)
        })
        .await
        .map_err(|e| e.to_string())?
    }
}

// Long enough for a real screenshot of text, short enough that a photo of a wall of text
// cannot inflate the database.
pub(crate) const OCR_INDEX_MAX_CHARS: usize = 20000;

// The cap itself, split out of ocr_index_text so it is testable without a real OCR engine.
// `.chars().take(n)` never splits a multi-byte character.
pub(crate) fn cap_ocr_text(text: &str, max_chars: usize) -> String {
    text.chars().take(max_chars).collect()
}

// Text recognized in an attached picture, for the search index only (never shown, exported or
// synchronized). It always auto-picks the recognition language instead of reading the
// interactive OCR language setting, because indexing runs silently with ocrIndex on whether or
// not the OCR feature itself is on. A picture that cannot be decoded, an engine with no
// language pack, or a blank result all come back as "": the same "nothing to index" outcome.
pub(crate) fn ocr_index_text(data_url: &str, max_chars: usize) -> String {
    ocr_index_text_checked(data_url, max_chars).unwrap_or_default()
}

// Same read, but a machine that cannot recognize at all ("ocr-no-language") is an error
// instead of an empty text, so a whole pass can stop and say so rather than report success
// over pictures it never read. Any other per-picture failure still means "nothing to index".
pub(crate) fn ocr_index_text_checked(data_url: &str, max_chars: usize) -> Result<String, String> {
    #[cfg(windows)]
    let recognize = |img: image::RgbaImage| ocr::recognize_crop(img, 480, true, "auto", true).map(|r| r.text);
    #[cfg(not(windows))]
    let recognize = |_img: image::RgbaImage| -> Result<String, String> { Ok(String::new()) };
    index_text_via(data_url, max_chars, recognize)
}

// The decode, cap and error split of ocr_index_text_checked, with the engine injected so it is
// testable without one.
pub(crate) fn index_text_via(data_url: &str, max_chars: usize, recognize: impl FnOnce(image::RgbaImage) -> Result<String, String>) -> Result<String, String> {
    if data_url.is_empty() || !data_url_within_limit(data_url, MAX_OCR_IMAGE_BYTES) {
        return Ok(String::new());
    }
    let bytes = data_url_bytes(data_url);
    let Some(img) = decode_image_mem_oriented(&bytes) else { return Ok(String::new()) };
    match recognize(img.to_rgba8()) {
        Ok(text) => Ok(cap_ocr_text(&text, max_chars)),
        Err(e) if e == "ocr-no-language" => Err(e),
        Err(_) => Ok(String::new()),
    }
}

// The decision behind "attach fills the field only while ocrIndex is on, removing the
// picture always empties it", pulled out of add_prompt/update_prompt so the gating is
// provable without a real OCR engine: `recognize` is called at most once, only for a
// non-empty picture with the switch on.
pub(crate) fn resolved_image_text(new_image: &str, ocr_index_on: bool, recognize: impl FnOnce(&str) -> String) -> String {
    if new_image.is_empty() || !ocr_index_on {
        String::new()
    } else {
        recognize(new_image)
    }
}

// Ids whose recognized picture text contains `query`, as its own pure function so it is
// testable without a running app. This is the only way image_text is read back: it never
// crosses into the frontend (see SlimPrompt's From impl), so the client-side plain-text
// search asks the backend for this one field.
// A confidential entry keeps that text sealed: it is opened with the session key for the
// comparison and skipped while the vault is locked, so a locked search never matches it.
pub(crate) fn image_text_matches(prompts: &[Prompt], ocr_index_on: bool, query: &str, secret_key: Option<&[u8; 32]>) -> Vec<String> {
    if !ocr_index_on {
        return Vec::new();
    }
    let q = query.trim().to_lowercase();
    if q.is_empty() {
        return Vec::new();
    }
    prompts
        .iter()
        .filter(|p| !p.image_text.is_empty())
        .filter(|p| reveal_image_text(p, secret_key).is_some_and(|t| t.to_lowercase().contains(&q)))
        .map(|p| p.id.clone())
        .collect()
}

#[tauri::command(async)]
pub(crate) fn search_image_text(state: State<Db>, query: String) -> Vec<String> {
    let store = lock(&state);
    let ocr_index_on = store.settings.ui_flags.get("ocrIndex").copied().unwrap_or(false);
    let key = secret_session_key(secret_timeout_min(&store.settings));
    image_text_matches(&store.prompts, ocr_index_on, &query, key.as_deref())
}

// Set by cancel_ocr_index_backfill, polled between pictures in the loop below.
pub(crate) static OCR_INDEX_CANCEL: AtomicBool = AtomicBool::new(false);

// One backfill pass at a time. Starting a second one would reset the cancel flag
// the first is still polling (the cancel is lost, two passes read the same pictures
// at once) and both report under the one background-job row.
static OCR_INDEX_RUNNING: AtomicBool = AtomicBool::new(false);

// Held for the length of a pass; released on every way out of it.
pub(crate) struct OcrIndexPass;

impl OcrIndexPass {
    pub(crate) fn claim() -> Option<OcrIndexPass> {
        OCR_INDEX_RUNNING
            .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
            .ok()
            .map(|_| OcrIndexPass)
    }
}

impl Drop for OcrIndexPass {
    fn drop(&mut self) {
        OCR_INDEX_RUNNING.store(false, Ordering::SeqCst);
    }
}

#[tauri::command]
pub(crate) fn cancel_ocr_index_backfill() {
    OCR_INDEX_CANCEL.store(true, Ordering::SeqCst);
}

// Writes recognized text onto a prompt only while it still shows the picture the text came
// from and has no text yet: the user may have replaced or removed the picture (or refreshed
// the text) while recognition ran. A confidential entry is never filled in here: its picture
// text must be stored sealed, and a background pass has no vault key. It is read when the
// picture is set while the vault is open.
pub(crate) fn apply_backfill_text(p: &mut Prompt, recognized_from: &str, text: String) -> bool {
    if p.secret || p.image != recognized_from || !p.image_text.is_empty() {
        return false;
    }
    p.image_text = text;
    true
}

// Switching the picture-text index off must not leave the recognized text behind: it is
// searchable content read out of the user's pictures. Returns whether anything was cleared, so
// the caller saves only when needed.
pub(crate) fn clear_image_text(prompts: &mut [Prompt]) -> bool {
    let mut changed = false;
    for p in prompts.iter_mut().filter(|p| !p.image_text.is_empty()) {
        p.image_text.clear();
        changed = true;
    }
    changed
}

// Bumped by every clear. A recognition pass remembers the value it started with and never
// writes its text back once it changed (or the switch is off).
pub(crate) static OCR_EPOCH: AtomicU64 = AtomicU64::new(0);

pub(crate) fn ocr_epoch() -> u64 {
    OCR_EPOCH.load(Ordering::SeqCst)
}

pub(crate) fn ocr_index_flag_on(store: &Store) -> bool {
    store.settings.ui_flags.get("ocrIndex").copied().unwrap_or(false)
}

// Cancels a running pass, invalidates every pass in flight and erases the text in prompts and
// trash. The caller holds the store lock and saves when this returns true. Settings arriving
// from outside (an import or restore) may switch the index off; its text goes with it, like
// the switch itself.
pub(crate) fn clear_ocr_text_if_switched_off(was_on: bool, store: &mut Store) -> bool {
    was_on && !ocr_index_flag_on(store) && clear_ocr_index_text(store)
}

// Writes the prompts and trash after the picture text was cleared in memory. A failed write
// leaves the text in the database although the index is off: it is logged here and the next start
// clears it again (heal_ocr_text_at_boot), so callers do not have to fail an operation whose main
// data change already went through.
pub(crate) fn write_ocr_wipe(app: &AppHandle, store: &Store, context: &str) {
    if !save_prompts_and_trash(app, store) {
        append_crash_log(&format!("{context}: the picture-text wipe could not be written"));
    }
}

// Start-up self-heal for a wipe that never reached the database: the index is off, yet picture
// text is still stored. Returns true when something was cleared and has to be written. A locked
// prompt set is never rewritten, and the sample library of demo mode is left alone.
pub(crate) fn heal_ocr_text_at_boot(store: &mut Store) -> bool {
    if store.prompts_locked || ocr_index_flag_on(store) || store.settings.ui_flags.get("demoMode").copied().unwrap_or(false) {
        return false;
    }
    clear_ocr_index_text(store)
}

pub(crate) fn clear_ocr_index_text(store: &mut Store) -> bool {
    cancel_ocr_index_backfill();
    OCR_EPOCH.fetch_add(1, Ordering::SeqCst);
    let live = clear_image_text(&mut store.prompts);
    let trashed = clear_image_text(&mut store.trash);
    live || trashed
}

// Writes one recognized text back, only while the index is still on, no clear happened since
// the pass started, and the prompt still shows the same picture. Returns whether it wrote.
pub(crate) fn apply_ocr_backfill_text(store: &mut Store, id: &str, recognized_from: &str, text: String, started_epoch: u64) -> bool {
    if ocr_epoch() != started_epoch || !ocr_index_flag_on(store) {
        return false;
    }
    store.prompts.iter_mut().find(|p| p.id == id).is_some_and(|p| apply_backfill_text(p, recognized_from, text))
}

// apply_ocr_backfill_text plus its write. A write that fails takes the text out of memory again,
// so the session never searches text the disk does not have, and the pass stops with the error.
pub(crate) fn apply_ocr_backfill_and_save(
    store: &mut Store,
    id: &str,
    recognized_from: &str,
    text: String,
    started_epoch: u64,
    save: impl FnOnce(&Store) -> bool,
) -> Result<(), String> {
    if !apply_ocr_backfill_text(store, id, recognized_from, text, started_epoch) {
        return Ok(());
    }
    if save(store) {
        return Ok(());
    }
    if let Some(p) = store.prompts.iter_mut().find(|p| p.id == id) {
        p.image_text.clear();
    }
    Err("save-failed".to_string())
}

// The expert-menu "read existing pictures" action: every prompt that carries a picture but no
// index text yet is read once, one at a time in a single sequential pass, never a flood of
// parallel OCR calls. Progress and cancellation use the shared background-jobs registry
// (push_bg_op), so there is no progress UI of its own.
#[tauri::command]
pub(crate) async fn ocr_index_backfill(app: AppHandle, state: State<'_, Db>) -> Result<usize, String> {
    crate::require_capture_tools(&lock(&state).settings.ui_flags)?;
    let Some(_pass) = OcrIndexPass::claim() else {
        return Err("ocr-index-busy".to_string());
    };
    OCR_INDEX_CANCEL.store(false, Ordering::SeqCst);
    let (ids, max_chars, started_epoch) = {
        let store = lock(&state);
        let ids: Vec<String> = store
            .prompts
            .iter()
            .filter(|p| !p.secret && !p.image.is_empty() && p.image_text.is_empty())
            .map(|p| p.id.clone())
            .collect();
        (ids, OCR_INDEX_MAX_CHARS, ocr_epoch())
    };
    let total = ids.len();
    push_bg_op(&app, "ocr-index", "ocr-index", if total == 0 { "done" } else { "running" }, Some(0), None);
    let mut done = 0usize;
    for id in ids {
        if OCR_INDEX_CANCEL.load(Ordering::SeqCst) {
            // A cancel is the user's own doing, not a failure (the taskbar icon would turn red).
            push_bg_op(&app, "ocr-index", "ocr-index", "cancelled", None, None);
            return Ok(done);
        }
        let image = {
            let store = lock(&state);
            store.prompts.iter().find(|p| p.id == id).map(|p| p.image.clone())
        };
        if let Some(image) = image {
            if !image.is_empty() {
                let joined = tauri::async_runtime::spawn_blocking(move || (ocr_index_text_checked(&image, max_chars), image)).await;
                // A decoder that panicked ends the pass; the job row must not stay "running".
                let (text, image) = match joined {
                    Ok(pair) => pair,
                    Err(e) => {
                        push_bg_op(&app, "ocr-index", "ocr-index", "error", None, None);
                        return Err(e.to_string());
                    }
                };
                // No recognition language at all: every further picture would fail the same
                // way, so the pass ends with the error the language dialog hangs off.
                let text = match text {
                    Ok(text) => text,
                    Err(e) => {
                        push_bg_op(&app, "ocr-index", "ocr-index", "error", None, None);
                        return Err(e);
                    }
                };
                if !text.is_empty() {
                    let mut store = lock(&state);
                    if let Err(e) = apply_ocr_backfill_and_save(&mut store, &id, &image, text, started_epoch, |st| save_prompts(&app, st)) {
                        drop(store);
                        push_bg_op(&app, "ocr-index", "ocr-index", "error", None, None);
                        return Err(e);
                    }
                }
            }
        }
        done += 1;
        let pct = ((done * 100) / total.max(1)) as u32;
        push_bg_op(&app, "ocr-index", "ocr-index", "running", Some(pct), None);
    }
    push_bg_op(&app, "ocr-index", "ocr-index", "done", None, None);
    Ok(done)
}

// List recognition-language capabilities. Usually no elevated rights are needed, but some
// Windows builds throw ERROR_ELEVATION_REQUIRED even for this read-only query; ocr::fetch_capabilities
// turns any listing failure into "ocr-caps-need-elevation" so the dialog can offer the elevated route.
// `force` bypasses the in-memory cache (OCR_LANG_CACHE_H hours); the cache is what
// ocr_install_language's whitelist check validates against, so a name can never be installed
// without having been enumerated.
#[tauri::command]
pub(crate) async fn ocr_capabilities(force: bool) -> Result<Vec<OcrCap>, String> {
    let cache_hours = OCR_LANG_CACHE_H;
    #[cfg(windows)]
    {
        tauri::async_runtime::spawn_blocking(move || ocr::capabilities(ocr::CapKind::Ocr, force, cache_hours))
            .await
            .map_err(|e| e.to_string())?
    }
}

// Some machines refuse the read-only capability listing to a normal user (ocr_capabilities
// then fails with "ocr-caps-need-elevation"). This runs the same listing through the UAC
// prompt. Only called from the button in the language dialog; the app never asks for rights
// on its own. Returns once the elevated process was launched; the frontend polls
// ocr_capabilities_elevated_result for the list.
// async + spawn_blocking: ShellExecuteW's "runas" blocks the calling thread until the user
// answers the UAC prompt (walking away leaves it blocked), so the wait goes onto the blocking
// pool rather than the tokio runtime's small async-worker set, where it could starve every
// other async command.
#[tauri::command]
pub(crate) async fn ocr_capabilities_elevate() -> Result<(), String> {
    #[cfg(windows)]
    {
        // spawn_blocking: ShellExecuteW("runas") sits blocked until the user answers the UAC prompt.
        // An async fn runs on the runtime's small worker set, so blocking one there would starve
        // every other async command.
        tauri::async_runtime::spawn_blocking(|| ocr::elevate_capabilities(ocr::CapKind::Ocr)).await.map_err(|e| e.to_string())?
    }
}

// None while the elevated listing is still running (or never started), Some(list) once it
// wrote one. A failure inside the elevated process is an error, never an empty list. Async +
// spawn_blocking: this reads a file and calls into COM (caps_from_json's Language lookups)
// via ensure_winrt, which must never run on the UI thread.
#[tauri::command]
pub(crate) async fn ocr_capabilities_elevated_result() -> Result<Option<Vec<OcrCap>>, String> {
    #[cfg(windows)]
    {
        tauri::async_runtime::spawn_blocking(|| ocr::elevated_capabilities_result(ocr::CapKind::Ocr)).await.map_err(|e| e.to_string())?
    }
}

// Kick off an elevated install for one language capability. Validates `name` before any
// string is built or a process is touched: first the anchored character-class check, then,
// only if that passed, membership in the capability set ocr_capabilities() most recently
// enumerated. Returns once the elevated process was launched (or rejected) and never waits
// for Add-WindowsCapability; the frontend polls ocr_install_result and
// ocr_capabilities(force: true).
// async: same ShellExecuteW/UAC blocking reason as ocr_capabilities_elevate.
#[tauri::command]
pub(crate) async fn ocr_install_language(name: String) -> Result<(), String> {
    if !ocr_capability_name_is_well_formed("Language.OCR~~~", &name) {
        return Err("invalid OCR capability name".to_string());
    }
    #[cfg(windows)]
    {
        if !ocr::is_known_capability(ocr::CapKind::Ocr, &name) {
            return Err("unknown OCR capability name".to_string());
        }
        // spawn_blocking: same UAC-wait reasoning as ocr_capabilities_elevate.
        tauri::async_runtime::spawn_blocking(move || ocr::install_language(ocr::CapKind::Ocr, &name)).await.map_err(|e| e.to_string())?
    }
}

// Read (and, on a terminal result, clear) the result file the elevated installer writes for
// `name`. None while the install is still running or never started; Some(...) once it
// finished. A successful result is when the capability and engine caches are invalidated (see
// the comment in mod ocr::install_result).
#[tauri::command(async)]
pub(crate) fn ocr_install_result(name: String) -> Option<OcrInstallResult> {
    if !ocr_capability_name_is_well_formed("Language.OCR~~~", &name) {
        return None;
    }
    #[cfg(windows)]
    {
        ocr::install_result(ocr::CapKind::Ocr, &name)
    }
}

// The "Later" button on the background update notice is a snooze: the update stays due and the
// next automatic notice waits OCR_LANG_SNOOZE_H hours.
#[tauri::command(async)]
pub(crate) fn ocr_lang_snooze(app: AppHandle, state: State<Db>) {
    #[cfg(windows)]
    lang_answer(&app, &state, ocr::CapKind::Ocr, true);
}

// Opening the manage dialog from the notice is an answer too: the notice counts as seen and the
// next one waits the normal check interval.
#[tauri::command(async)]
pub(crate) fn ocr_lang_ack(app: AppHandle, state: State<Db>) {
    #[cfg(windows)]
    lang_answer(&app, &state, ocr::CapKind::Ocr, false);
}

// Speech (voice dictation) language packs: thin wrappers around the same
// Get-WindowsCapability/Add-WindowsCapability machinery OCR uses (mod ocr) with
// CapKind::Speech. ocrAutoCopy/ocrJoinLines have no counterpart here: that is OCR-specific
// post-processing, not something dictated text needs.
#[tauri::command]
pub(crate) async fn speech_capabilities(force: bool) -> Result<Vec<OcrCap>, String> {
    let cache_hours = VOICE_LANG_CACHE_H;
    #[cfg(windows)]
    {
        tauri::async_runtime::spawn_blocking(move || ocr::capabilities(ocr::CapKind::Speech, force, cache_hours))
            .await
            .map_err(|e| e.to_string())?
    }
}

// async: same ShellExecuteW/UAC blocking reason as ocr_capabilities_elevate.
#[tauri::command]
pub(crate) async fn speech_capabilities_elevate() -> Result<(), String> {
    #[cfg(windows)]
    {
        // spawn_blocking: same UAC-wait reasoning as ocr_capabilities_elevate.
        tauri::async_runtime::spawn_blocking(|| ocr::elevate_capabilities(ocr::CapKind::Speech)).await.map_err(|e| e.to_string())?
    }
}

#[tauri::command]
pub(crate) async fn speech_capabilities_elevated_result() -> Result<Option<Vec<OcrCap>>, String> {
    #[cfg(windows)]
    {
        tauri::async_runtime::spawn_blocking(|| ocr::elevated_capabilities_result(ocr::CapKind::Speech)).await.map_err(|e| e.to_string())?
    }
}

// async: same ShellExecuteW/UAC blocking reason as ocr_install_language.
#[tauri::command]
pub(crate) async fn speech_install_language(name: String) -> Result<(), String> {
    if !ocr_capability_name_is_well_formed("Language.Speech~~~", &name) {
        return Err("invalid speech capability name".to_string());
    }
    #[cfg(windows)]
    {
        if !ocr::is_known_capability(ocr::CapKind::Speech, &name) {
            return Err("unknown speech capability name".to_string());
        }
        // spawn_blocking: same UAC-wait reasoning as ocr_capabilities_elevate.
        tauri::async_runtime::spawn_blocking(move || ocr::install_language(ocr::CapKind::Speech, &name)).await.map_err(|e| e.to_string())?
    }
}

#[tauri::command(async)]
pub(crate) fn speech_install_result(name: String) -> Option<OcrInstallResult> {
    if !ocr_capability_name_is_well_formed("Language.Speech~~~", &name) {
        return None;
    }
    #[cfg(windows)]
    {
        ocr::install_result(ocr::CapKind::Speech, &name)
    }
}

#[tauri::command(async)]
pub(crate) fn voice_lang_snooze(app: AppHandle, state: State<Db>) {
    #[cfg(windows)]
    lang_answer(&app, &state, ocr::CapKind::Speech, true);
}

#[tauri::command(async)]
pub(crate) fn voice_lang_ack(app: AppHandle, state: State<Db>) {
    #[cfg(windows)]
    lang_answer(&app, &state, ocr::CapKind::Speech, false);
}

// Snapshots of an emitted, still unanswered notice per kind slug. Memory only: after a restart
// the notice simply comes back from the stored snapshot.
#[cfg(windows)]
fn lang_pending() -> &'static Mutex<HashMap<&'static str, HashMap<String, OcrCapSnapshot>>> {
    static PENDING: std::sync::OnceLock<Mutex<HashMap<&'static str, HashMap<String, OcrCapSnapshot>>>> = std::sync::OnceLock::new();
    PENDING.get_or_init(|| Mutex::new(HashMap::new()))
}

// What a watcher round persists. A round with a notice out persists nothing: the stored snapshot
// stays as it was, so a restart or a notice the window could not show finds the update still due,
// and only the user's answer (lang_settle_answer) records it as seen. A round with nothing due
// remembers what Windows reports now and waits a full check interval. True = settings changed.
#[cfg(windows)]
pub(crate) fn lang_settle_round(settings: &mut Settings, kind: ocr::CapKind, now: u64, notice_out: bool, snapshots: &HashMap<String, OcrCapSnapshot>) -> bool {
    if notice_out {
        return false;
    }
    lang_save_snapshots(settings, kind, snapshots);
    let next = now + (lang_check_hours(kind) * 3600.0) as u64;
    settings.ui_texts.insert(lang_next_check_key(kind), next.to_string());
    true
}

// The user answered the notice. Opening the manage dialog moves the stored snapshot to what the
// notice reported and waits a check interval; "Later" keeps the snapshot, so the same notice
// returns after the snooze time. The check cadence and a manual check (force: true) are
// unaffected.
#[cfg(windows)]
pub(crate) fn lang_settle_answer(settings: &mut Settings, kind: ocr::CapKind, now: u64, seen: Option<&HashMap<String, OcrCapSnapshot>>, later: bool) {
    if let Some(snapshots) = seen.filter(|_| !later) {
        lang_save_snapshots(settings, kind, snapshots);
    }
    let hours = if later { lang_snooze_hours(kind) } else { lang_check_hours(kind) };
    let next = now + (hours * 3600.0) as u64;
    settings.ui_texts.insert(lang_next_check_key(kind), next.to_string());
}

// Shared by the snooze and ack commands.
#[cfg(windows)]
pub(crate) fn lang_answer(app: &AppHandle, state: &State<Db>, kind: ocr::CapKind, later: bool) {
    let seen = lang_pending().lock().unwrap_or_else(|e| e.into_inner()).remove(kind.slug());
    let mut store = lock(state);
    lang_settle_answer(&mut store.settings, kind, crate::copy::now_secs(), seen.as_ref(), later);
    save_settings(app, &store.settings);
}

// Language-pack timings, one set per kind (both kinds use the same values): how long a
// checked capability list is trusted, how often the background watcher looks for updates, and
// how long "Later" on the update notice defers the next notice, all in hours.
pub(crate) const OCR_LANG_CACHE_H: f64 = 24.0;
pub(crate) const VOICE_LANG_CACHE_H: f64 = 24.0;
#[cfg(windows)]
pub(crate) const OCR_LANG_CHECK_H: f64 = 168.0;
#[cfg(windows)]
pub(crate) const VOICE_LANG_CHECK_H: f64 = 168.0;
#[cfg(windows)]
pub(crate) const OCR_LANG_SNOOZE_H: f64 = 168.0;
#[cfg(windows)]
pub(crate) const VOICE_LANG_SNOOZE_H: f64 = 168.0;

#[cfg(windows)]
pub(crate) fn lang_cache_hours(kind: ocr::CapKind) -> f64 {
    match kind {
        ocr::CapKind::Ocr => OCR_LANG_CACHE_H,
        ocr::CapKind::Speech => VOICE_LANG_CACHE_H,
    }
}

#[cfg(windows)]
pub(crate) fn lang_check_hours(kind: ocr::CapKind) -> f64 {
    match kind {
        ocr::CapKind::Ocr => OCR_LANG_CHECK_H,
        ocr::CapKind::Speech => VOICE_LANG_CHECK_H,
    }
}

#[cfg(windows)]
pub(crate) fn lang_snooze_hours(kind: ocr::CapKind) -> f64 {
    match kind {
        ocr::CapKind::Ocr => OCR_LANG_SNOOZE_H,
        ocr::CapKind::Speech => VOICE_LANG_SNOOZE_H,
    }
}

// Well after launch: the first round must not compete with window build.
#[cfg(windows)]
pub(crate) const OCR_LANG_FIRST_DELAY_SECS: u64 = 30;

#[cfg(windows)]
pub(crate) fn lang_check_interval(kind: ocr::CapKind) -> Duration {
    Duration::from_secs((lang_check_hours(kind) * 3600.0) as u64)
}

// Background watcher for "an installed language pack is now updatable": one registration per
// kind with a scheduler thread of its own, like auto-backup, update-check and temp-sweep.
// Notification only; it never installs anything itself (elevation always needs the frontend's
// confirmDialog explanation first). A round only lists what is due in one event, so multiple
// due packages are never processed in parallel.
#[cfg(windows)]
pub(crate) fn start_lang_update_watcher(app: AppHandle, kind: ocr::CapKind) {
    let job_name = format!("{}-lang-check", kind.slug());
    let name_for_job = job_name.clone();
    scheduler::register_periodic(&job_name, Duration::from_secs(OCR_LANG_FIRST_DELAY_SECS), lang_check_interval(kind), move || {
        lang_update_tick(&app, kind);
        scheduler::retime(&name_for_job, lang_check_interval(kind));
    });
}

// One round of the watcher. The persisted next-due time decides whether anything happens, so
// a restart neither skips nor duplicates a check.
#[cfg(windows)]
pub(crate) fn lang_update_tick(app: &AppHandle, kind: ocr::CapKind) {
    let snapshot = app.try_state::<Db>().map(|s| {
        let store = s.lock().unwrap_or_else(|e| e.into_inner());
        (
            lang_cache_hours(kind),
            store
                .settings
                .ui_texts
                .get(&lang_next_check_key(kind))
                .and_then(|s| s.parse::<u64>().ok())
                .unwrap_or(0),
            lang_load_snapshots(&store.settings, kind),
        )
    });
    let Some((cache_hours, next_check, snapshots)) = snapshot else { return };
    let now = crate::copy::now_secs();
    if now < next_check {
        return;
    }
    let Ok(caps) = ocr::capabilities(kind, false, cache_hours) else { return };
    let mut due = Vec::new();
    let mut new_snapshots = snapshots.clone();
    for cap in &caps {
        let prev = snapshots.get(&cap.tag);
        if ocr_lang_needs_update(prev, &cap.state, &cap.version) {
            due.push(OcrLangUpdateDue {
                name: cap.name.clone(),
                tag: cap.tag.clone(),
                label: cap.label.clone(),
            });
        }
        // Keep the remembered snapshot in step with what Windows reports now, so the next check
        // compares against today's truth.
        let now_installed = cap.state == "Installed";
        if now_installed || prev.is_some() {
            new_snapshots.insert(
                cap.tag.clone(),
                OcrCapSnapshot { version: cap.version.clone(), installed: now_installed },
            );
        }
    }
    if !due.is_empty() {
        if app.emit(kind.update_due_event(), &due).is_err() {
            // Delivery failed: nothing was shown, so nothing is persisted and the next tick redoes
            // this comparison and retries the emit.
            return;
        }
        // Held in memory until the user answers (lang_answer).
        lang_pending().lock().unwrap_or_else(|e| e.into_inner()).insert(kind.slug(), new_snapshots.clone());
    }
    if let Some(s) = app.try_state::<Db>() {
        let mut store = s.lock().unwrap_or_else(|e| e.into_inner());
        if lang_settle_round(&mut store.settings, kind, now, !due.is_empty(), &new_snapshots) {
            save_settings(app, &store.settings);
        }
    }
}
