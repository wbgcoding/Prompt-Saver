use super::*;

// Folder picks the renderer may later hand back as a setting, and the picker commands.

// How long a folder picked in a native dialog stays usable by the set_*_dir command it was
// picked for: long enough to cover a confirm dialog (data-dir move, sync-dir switch), not
// forever, so a subverted renderer replaying an old pick gets the same error as one that
// never showed a picker.
pub(crate) const PICKER_GRANT_TTL: Duration = Duration::from_secs(10 * 60);
// Bounded so a compromised renderer spamming the picker cannot grow this
// forever; the oldest grant is dropped once the cap is hit.
pub(crate) const PICKER_GRANT_MAX: usize = 16;

// Every folder the user picked through pick_folder/pick_export_folder, each spendable once
// by the matching set_*_dir command: the only authority those commands accept besides their
// built-in default, so a subverted renderer cannot call a setter with any path it likes.
// Each grant also carries the purpose of the setting it was picked for (screenshot,
// videoExport, recording, sync, data, export) and authorizes no other setter.
pub(crate) static PICKER_GRANTS: Mutex<Vec<PickerGrant>> = Mutex::new(Vec::new());

// One picked folder: its canonical form (what a later call is compared to when it names the
// folder another way), its folded text (the comparison that needs no file system call, the only
// one a network spelling ever gets), the purpose and the pick time.
pub(crate) struct PickerGrant {
    pub(crate) canon: PathBuf,
    pub(crate) text: String,
    pub(crate) purpose: String,
    pub(crate) at: SystemTime,
}

pub(crate) fn picker_grant_key(path: &Path) -> PathBuf {
    fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf())
}

// A path as plain text for a comparison that touches no file: either separator as a backslash,
// no trailing separator, ASCII-lowercased (Windows compares names without case). Spellings that
// only the file system would equate (a trailing dot, a short name, a "..") stay different, which
// is the refusing direction.
pub(crate) fn grant_text_key(p: &Path) -> String {
    p.to_string_lossy().trim().replace('/', "\\").trim_end_matches('\\').to_ascii_lowercase()
}

// A dialog result is proof the user picked this folder just now for `purpose`
//: recorded so the matching setter call that follows can spend it. A network pick is the
// user's own choice, but it is stored by text only: nothing later resolves a share name.
pub(crate) fn grant_picked_dir(path: &Path, purpose: &str) {
    let text = grant_text_key(path);
    let canon = if crate::paths::is_network_path(&path.to_string_lossy()) { path.to_path_buf() } else { picker_grant_key(path) };
    let mut grants = PICKER_GRANTS.lock().unwrap_or_else(|e| e.into_inner());
    grants.retain(|g| g.at.elapsed().map(|e| e < PICKER_GRANT_TTL).unwrap_or(true));
    if grants.len() >= PICKER_GRANT_MAX {
        grants.remove(0);
    }
    grants.push(PickerGrant { canon, text, purpose: purpose.to_string(), at: SystemTime::now() });
}

// Spends a grant for dir if one exists for purpose and has not expired. Consuming it means
// only the setter call that follows the picker can use it: a captured dir string cannot be
// replayed, and a grant for another purpose never matches. The text is matched first and a
// network spelling that matches no grant stops there: resolving it would open a session to
// the named host with the user's credentials before the refusal.
pub(crate) fn consume_granted_dir(dir: &Path, purpose: &str) -> bool {
    let text = grant_text_key(dir);
    let network = crate::paths::is_network_path(&dir.to_string_lossy());
    {
        let mut grants = PICKER_GRANTS.lock().unwrap_or_else(|e| e.into_inner());
        grants.retain(|g| g.at.elapsed().map(|e| e < PICKER_GRANT_TTL).unwrap_or(true));
        if let Some(pos) = grants.iter().position(|g| g.text == text && g.purpose == purpose) {
            grants.remove(pos);
            return true;
        }
    }
    if network {
        return false;
    }
    // Resolving the folder touches the disk: the lock is not held meanwhile.
    let key = picker_grant_key(dir);
    let mut grants = PICKER_GRANTS.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(pos) = grants.iter().position(|g| g.canon == key && g.purpose == purpose) {
        grants.remove(pos);
        true
    } else {
        false
    }
}

// Shared gate for every set_*_dir command: an empty string or the feature's built-in default
// always resets it; any other path must be one the user just picked for this setting's
// purpose, never a string the renderer made up or a grant for another setting. A network
// spelling is compared to the default by text only, never resolved.
pub(crate) fn accept_dir_setting(dir: &str, default_dir: &Path, purpose: &str) -> Result<String, String> {
    let trimmed = dir.trim();
    if trimmed.is_empty() {
        return Ok(String::new());
    }
    let candidate = Path::new(trimmed);
    let is_default = if crate::paths::is_network_path(trimmed) {
        grant_text_key(candidate) == grant_text_key(default_dir)
    } else {
        path_matches_configured_dir(candidate, default_dir)
    };
    if is_default {
        return Ok(String::new());
    }
    if consume_granted_dir(candidate, purpose) {
        return Ok(trimmed.to_string());
    }
    Err("dir-not-picked".to_string())
}

// The native dialog title for each purpose pick_folder accepts, in every UI language (the
// dialog can open before any page string is loaded), so the user sees what the folder will be
// used for. An unknown purpose has no title on purpose: pick_folder refuses
// it before any dialog opens.
pub(crate) fn folder_picker_title(purpose: &str, lang: &str) -> Option<&'static str> {
    // Order: screenshot, videoExport, recording, sync, data, backups, whisperModels.
    let titles: [&'static str; 7] = match lang {
        "de" => ["Screenshot-Ordner wählen", "Exportordner für Videos wählen", "Aufnahmeordner wählen", "Sync-Ordner wählen", "Datenordner wählen", "Sicherungsordner wählen", "Ordner für die Sprachmodelle wählen"],
        "es" => ["Elegir la carpeta de capturas de pantalla", "Elegir la carpeta de exportación de vídeo", "Elegir la carpeta de grabaciones", "Elegir la carpeta de sincronización", "Elegir la carpeta de datos", "Elegir la carpeta de copias de seguridad", "Elegir la carpeta de los modelos de voz"],
        "it" => ["Scegli la cartella degli screenshot", "Scegli la cartella di esportazione dei video", "Scegli la cartella delle registrazioni", "Scegli la cartella di sincronizzazione", "Scegli la cartella dei dati", "Scegli la cartella dei backup", "Scegli la cartella dei modelli vocali"],
        "pt" => ["Escolher a pasta das capturas de tela", "Escolher a pasta de exportação de vídeo", "Escolher a pasta das gravações", "Escolher a pasta de sincronização", "Escolher a pasta de dados", "Escolher a pasta de backups", "Escolher a pasta dos modelos de voz"],
        "pl" => ["Wybierz folder zrzutów ekranu", "Wybierz folder eksportu wideo", "Wybierz folder nagrań", "Wybierz folder synchronizacji", "Wybierz folder danych", "Wybierz folder kopii zapasowych", "Wybierz folder modeli głosowych"],
        "zh" => ["选择截图文件夹", "选择视频导出文件夹", "选择录制文件夹", "选择同步文件夹", "选择数据文件夹", "选择备份文件夹", "选择语音模型文件夹"],
        "ja" => ["スクリーンショットのフォルダーを選択", "動画の書き出し先フォルダーを選択", "録画フォルダーを選択", "同期フォルダーを選択", "データフォルダーを選択", "バックアップのフォルダーを選択", "音声モデルのフォルダーを選択"],
        "nl" => ["Kies de map voor screenshots", "Kies de exportmap voor video's", "Kies de opnamemap", "Kies de synchronisatiemap", "Kies de gegevensmap", "Kies de back-upmap", "Kies de map voor de spraakmodellen"],
        "tr" => ["Ekran görüntüsü klasörünü seçin", "Video dışa aktarma klasörünü seçin", "Kayıt klasörünü seçin", "Eşitleme klasörünü seçin", "Veri klasörünü seçin", "Yedek klasörünü seçin", "Ses modelleri klasörünü seçin"],
        "ro" => ["Alege folderul pentru capturi de ecran", "Alege folderul de export video", "Alege folderul pentru înregistrări", "Alege folderul de sincronizare", "Alege folderul de date", "Alege folderul copiilor de rezervă", "Alege folderul modelelor vocale"],
        "fr" => ["Choisir le dossier des captures d'écran", "Choisir le dossier d'export des vidéos", "Choisir le dossier des enregistrements", "Choisir le dossier de synchronisation", "Choisir le dossier des données", "Choisir le dossier des sauvegardes", "Choisir le dossier des modèles vocaux"],
        _ => ["Choose the screenshot folder", "Choose the video export folder", "Choose the recording folder", "Choose the sync folder", "Choose the data folder", "Choose the backup folder", "Choose the speech model folder"],
    };
    let idx = match purpose {
        "screenshot" => 0,
        "videoExport" => 1,
        "recording" => 2,
        "sync" => 3,
        "data" => 4,
        "backups" => 5,
        "whisperModels" => 6,
        _ => return None,
    };
    Some(titles[idx])
}

// Native folder picker (expert screenshot-dir and data-dir options). purpose names the
// setting the pick is for, so its grant can be spent only by that setter (see
// PICKER_GRANTS). An unknown purpose gets no dialog and no grant: folder_picker_title is the
// only source of truth, so a renderer cannot invent a purpose.
#[tauri::command]
pub(crate) async fn pick_folder(app: AppHandle, win: tauri::Window, state: State<'_, Db>, purpose: String) -> Result<Option<String>, String> {
    let lang = resolve_lang(&lock(&state).settings.language);
    let Some(title) = folder_picker_title(&purpose, lang) else {
        return Ok(None);
    };
    let label = win.label().to_string();
    let result = tauri::async_runtime::spawn_blocking(move || {
        crate::floating::on_dialog_thread(move || {
        file_dialog_for(&app, &label).set_title(title).pick_folder().map(|p| p.to_string_lossy().to_string())
        })
        .flatten()
    })
    .await
    .map_err(|e| e.to_string())?;
    let _ = win.set_focus();
    if let Some(dir) = &result {
        grant_picked_dir(Path::new(dir), &purpose);
    }
    Ok(result)
}

// Current effective store location (shown in the expert menu).
#[tauri::command(async)]
pub(crate) fn current_data_dir(app: AppHandle) -> String {
    data_dir(&app).to_string_lossy().to_string()
}
