use super::*;

// ---------- Updates (GitHub releases) ----------

pub(crate) const APP_VERSION: &str = env!("CARGO_PKG_VERSION");

// The project's own GitHub repo: the only host any of this ever talks to.
pub(crate) fn repo_url() -> String {
    format!("https://github.com/{}", brand::REPO)
}
pub(crate) fn update_api() -> String {
    format!("https://api.github.com/repos/{}/releases/latest", brand::REPO)
}
pub(crate) const UPDATE_MAX_BYTES: u64 = 100 * 1024 * 1024;

// Spawn a child process without flashing a console window.
#[cfg(windows)]
pub(crate) const CREATE_NO_WINDOW: u32 = 0x0800_0000;

#[derive(Serialize, Clone)]
pub(crate) struct UpdateInfo {
    pub(crate) available: bool,
    pub(crate) version: String,
    pub(crate) url: String,
    // Release changelog (GitHub release body); empty when none was published.
    pub(crate) notes: String,
    // True when this version is on the user's skip list (manual check only).
    pub(crate) skipped: bool,
}

// The response body as text, capped at 10 MiB; invalid UTF-8 is an error, not a repair.
pub(crate) fn body_text(resp: ureq::http::Response<ureq::Body>) -> Option<String> {
    resp.into_body()
        .into_with_config()
        .limit(10 * 1024 * 1024)
        .read_to_string()
        .ok()
}

// The installer among a release's assets: "Prompt-Saver-Setup-<version>.exe" (case-insensitive,
// sidecars such as ".sha256" do not end in ".exe"). Releases made before that name existed ship
// "<name>_<version>_x64-setup.exe"; any "-setup.exe" is the fallback.
pub(crate) fn pick_installer_url(assets: &serde_json::Value) -> Option<String> {
    let list = assets.as_array()?;
    let url_of = |want: &dyn Fn(&str) -> bool| {
        list.iter().find_map(|a| {
            let name = a["name"].as_str()?.to_ascii_lowercase();
            if want(&name) {
                a["browser_download_url"].as_str().map(String::from)
            } else {
                None
            }
        })
    };
    let prefix = format!("{}-setup-", brand::DATA_FOLDER.to_ascii_lowercase());
    url_of(&|n| n.starts_with(&prefix) && n.ends_with(".exe"))
        .or_else(|| url_of(&|n| n.ends_with("-setup.exe")))
}

// Latest release tag, installer asset URL and changelog body. None on any
// failure (offline, private repo, rate limit): checks never disturb the app.
pub(crate) fn fetch_latest() -> Option<(String, String, String)> {
    let body = body_text(
        crate::ffmpeg::request_agent().get(&update_api())
            .header("User-Agent", brand::USER_AGENT)
            .config()
            .timeout_global(Some(std::time::Duration::from_secs(10)))
            .build()
            .call()
            .ok()?,
    )?;
    let json: serde_json::Value = serde_json::from_str(&body).ok()?;
    let tag = json["tag_name"].as_str()?.trim_start_matches('v').to_string();
    let url = pick_installer_url(&json["assets"])?;
    let notes = json["body"].as_str().unwrap_or("").trim().to_string();
    Some((tag, url, notes))
}

pub(crate) fn version_newer(latest: &str, current: &str) -> bool {
    let parse = |s: &str| -> Vec<u64> {
        // A "-rc1" style suffix is cut off each component, so "2.1.5-rc1" reads as 2.1.5
        // (a pre-release ranks equal to its final, which only matters if one is ever published).
        s.split('.')
            .map(|p| p.split(|c: char| !c.is_ascii_digit()).next().unwrap_or("").parse().unwrap_or(0))
            .collect()
    };
    // Compare component-wise, zero-padding the shorter version, so "1.9" and
    // "1.9.0" rank equal instead of one being treated as newer.
    let (a, b) = (parse(latest), parse(current));
    for i in 0..a.len().max(b.len()) {
        let (x, y) = (a.get(i).copied().unwrap_or(0), b.get(i).copied().unwrap_or(0));
        if x != y {
            return x > y;
        }
    }
    false
}

// None when the release could not be fetched, Some(None) when there is nothing newer.
pub(crate) fn updater_check() -> Option<Option<UpdateInfo>> {
    let (version, url, notes) = fetch_latest()?;
    Some(version_newer(&version, APP_VERSION).then_some(UpdateInfo {
        available: true,
        version,
        url,
        notes,
        skipped: false,
    }))
}

// A fetch that failed (the network is often not up yet right after sign-in) is tried again
// soon; an answered one waits a day.
pub(crate) fn next_update_check(fetched: bool) -> Duration {
    if fetched { UPDATE_CHECK_INTERVAL } else { UPDATE_CHECK_RETRY }
}

// Far enough past launch that the first check never competes with window build.
pub(crate) const UPDATE_CHECK_FIRST_DELAY_SECS: u64 = 2;

// The automatic update check runs once a day; the Auto update switch is the only control.
pub(crate) const UPDATE_CHECK_INTERVAL: Duration = Duration::from_secs(24 * 3600);
pub(crate) const UPDATE_CHECK_RETRY: Duration = Duration::from_secs(15 * 60);

// The automatic check goes online only with the switch on AND an explicit yes
// (or an existing install's migrated choice). An unanswered question counts as no.
pub(crate) fn update_check_allowed(s: &Settings) -> bool {
    s.auto_update && s.update_consent == UpdateConsent::Yes
}

// One round of the automatic update check.
pub(crate) fn update_check_tick(app: &AppHandle) {
    let enabled = app
        .try_state::<Db>()
        .map(|s| update_check_allowed(&s.lock().unwrap_or_else(|e| e.into_inner()).settings))
        .unwrap_or(false);
    if !enabled {
        return;
    }
    let found = updater_check();
    scheduler::retime("update-check", next_update_check(found.is_some()));
    let Some(Some(info)) = found else { return };
    // Honour the skip list: a skipped version never pops up on its own, only on
    // a manual check.
    let skipped = app
        .try_state::<Db>()
        .map(|s| {
            s.lock()
                .unwrap_or_else(|e| e.into_inner())
                .settings
                .skipped_versions
                .contains(&info.version)
        })
        .unwrap_or(false);
    if !skipped {
        let _ = app.emit("update-available", info);
    }
}

// Stores the update choice and saves it. A failed save puts the previous values back, so the
// background check never acts on a switch the user saw revert.
pub(crate) fn set_update_choice(
    settings: &mut Settings,
    enabled: bool,
    save: impl FnOnce(&Settings) -> bool,
) -> Result<(), String> {
    let previous = (settings.auto_update, settings.update_consent);
    settings.auto_update = enabled;
    settings.update_consent = if enabled { UpdateConsent::Yes } else { UpdateConsent::No };
    if !save(settings) {
        (settings.auto_update, settings.update_consent) = previous;
        return Err("save-failed".to_string());
    }
    Ok(())
}

#[tauri::command(async)]
pub(crate) fn set_auto_update(app: AppHandle, state: State<Db>, enabled: bool) -> Result<(), String> {
    let mut store = lock(&state);
    set_update_choice(&mut store.settings, enabled, |s| save_settings(&app, s))
}

// The first-launch question: remembers the answer and the switch together.
#[tauri::command(async)]
pub(crate) fn set_update_consent(app: AppHandle, state: State<Db>, enabled: bool) -> Result<(), String> {
    let mut store = lock(&state);
    set_update_choice(&mut store.settings, enabled, |s| save_settings(&app, s))
}

#[tauri::command]
pub(crate) fn app_version() -> String {
    APP_VERSION.to_string()
}

// Async: the release-info fetch runs on a blocking worker so it never
// occupies the async runtime; the settings-lock read stays after the await
// since it is short and purely in-memory.
#[tauri::command]
pub(crate) async fn check_update(state: State<'_, Db>) -> Result<UpdateInfo, String> {
    let latest = tauri::async_runtime::spawn_blocking(fetch_latest).await.map_err(|e| e.to_string())?;
    match latest {
        Some((version, url, notes)) => {
            let available = version_newer(&version, APP_VERSION);
            let skipped = available && lock(&state).settings.skipped_versions.contains(&version);
            Ok(UpdateInfo {
                available,
                version: if available { version } else { APP_VERSION.to_string() },
                url: if available { url } else { String::new() },
                notes: if available { notes } else { String::new() },
                skipped,
            })
        }
        None => Err("update check failed".to_string()),
    }
}

// Runs one automatic check right now, e.g. straight after the first-launch
// question was answered with yes, instead of waiting for the next launch. It
// still honours the stored consent and the switch like the scheduled round.
#[tauri::command(async)]
pub(crate) fn run_update_check(app: AppHandle) {
    update_check_tick(&app);
}

// Add a version to the skip list: it will not be offered again.
#[tauri::command(async)]
pub(crate) fn skip_version(app: AppHandle, state: State<Db>, version: String) -> Result<(), String> {
    let mut store = lock(&state);
    skip_version_in(&mut store.settings, version, |s| save_settings(&app, s))
}

// A failed save puts the old list back: the version would be offered again at the next start.
pub(crate) fn skip_version_in(
    settings: &mut Settings,
    version: String,
    save: impl FnOnce(&Settings) -> bool,
) -> Result<(), String> {
    let previous = settings.skipped_versions.clone();
    if add_skipped_version(&mut settings.skipped_versions, version) && !save(settings) {
        settings.skipped_versions = previous;
        return Err("save-failed".to_string());
    }
    Ok(())
}

const SKIPPED_VERSIONS_MAX: usize = 20;

// Adds a version-shaped string to the skip list and keeps only the newest entries. Shaped means
// at most 32 characters of [0-9A-Za-z.-], starting with a digit and not ending in a dash or dot,
// so a pre-release tag like 1.2.3-beta.1 counts. Returns whether the list changed.
pub(crate) fn add_skipped_version(list: &mut Vec<String>, version: String) -> bool {
    let shaped = version.len() <= 32
        && version.chars().next().is_some_and(|c| c.is_ascii_digit())
        && version.chars().all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-')
        && !version.ends_with(['.', '-']);
    if !shaped || list.contains(&version) {
        return false;
    }
    list.push(version);
    if list.len() > SKIPPED_VERSIONS_MAX {
        let excess = list.len() - SKIPPED_VERSIONS_MAX;
        list.drain(..excess);
    }
    true
}

// The shipped changelog, baked into the binary at compile time: the "what's
// new" window needs nothing from the network to show the current version.
pub(crate) const EMBEDDED_RELEASE_NOTES: &str = include_str!("../../docs/release-notes.md");

#[derive(Serialize, Clone)]
pub(crate) struct WhatsNewSection {
    pub(crate) version: String,
    // Raw Markdown including its own "## <version>" heading. The frontend renders it node by
    // node (the safe path the update-changelog dialog uses), never through innerHTML.
    pub(crate) markdown: String,
}

#[derive(Serialize, Clone)]
pub(crate) struct WhatsNewResult {
    pub(crate) sections: Vec<WhatsNewSection>,
}

// Split a release-notes document on its "## " version headings. A heading's
// version is its last whitespace-separated token, so "## Prompt Saver 2.7.0"
// yields "2.7.0"; a heading without a trailing version-shaped token is
// skipped rather than guessed at.
pub(crate) fn parse_release_notes(text: &str) -> Vec<WhatsNewSection> {
    let mut sections = Vec::new();
    let mut current: Option<(String, Vec<&str>)> = None;
    for line in text.lines() {
        if let Some(rest) = line.strip_prefix("## ") {
            if let Some((version, body)) = current.take() {
                sections.push(WhatsNewSection { version, markdown: body.join("\n").trim().to_string() });
            }
            let version = rest.split_whitespace().last().unwrap_or("").to_string();
            if version.chars().next().is_some_and(|c| c.is_ascii_digit()) {
                current = Some((version, vec![line]));
            } else {
                current = None; // heading without a version-shaped token, not a release section
            }
        } else if let Some((_, body)) = current.as_mut() {
            body.push(line);
        }
    }
    if let Some((version, body)) = current {
        sections.push(WhatsNewSection { version, markdown: body.join("\n").trim().to_string() });
    }
    sections
}

// True when `a` and `b` name the same version, component-wise, like
// version_newer, so "1.9" and "1.9.0" compare equal.
pub(crate) fn version_eq(a: &str, b: &str) -> bool {
    !version_newer(a, b) && !version_newer(b, a)
}

// Unchanged version shows nothing; a version jump shows every section after `since` up to
// and including `current`; an unknown or absent `since` (fresh install, or a caller wanting
// only the current entry) shows the current version only.
pub(crate) fn sections_for_update(all: &[WhatsNewSection], since: Option<&str>, current: &str) -> Vec<WhatsNewSection> {
    match since {
        Some(v) if version_eq(v, current) => Vec::new(),
        Some(v) => all
            .iter()
            .filter(|s| version_newer(&s.version, v) && !version_newer(&s.version, current))
            .cloned()
            .collect(),
        None => all.iter().filter(|s| version_eq(&s.version, current)).cloned().collect(),
    }
}

// An empty stored version means "never shown" (fresh install), split out so
// this mapping is unit-testable without an AppHandle (mirrors version_newer).
pub(crate) fn whats_new_check_impl(all: &[WhatsNewSection], last_seen: &str, current: &str) -> Vec<WhatsNewSection> {
    let since = if last_seen.is_empty() { None } else { Some(last_seen) };
    sections_for_update(all, since, current)
}

// Startup check: what changed since the version this install last showed. Marks the
// current version as seen immediately, whether or not the caller displays the result, like
// the toast, which never returns once marked seen.
#[tauri::command(async)]
pub(crate) fn whats_new_check(app: AppHandle, state: State<Db>) -> WhatsNewResult {
    let all = parse_release_notes(EMBEDDED_RELEASE_NOTES);
    let mut store = lock(&state);
    let sections = whats_new_check_impl(&all, &store.settings.last_seen_version, APP_VERSION);
    store.settings.last_seen_version = APP_VERSION.to_string();
    save_settings(&app, &store.settings);
    WhatsNewResult { sections }
}

// About dialog: always just the current version's own section, from the
// shipped copy. Opening it never marks anything as seen.
#[tauri::command]
pub(crate) fn whats_new_current() -> Vec<WhatsNewSection> {
    let all = parse_release_notes(EMBEDDED_RELEASE_NOTES);
    sections_for_update(&all, None, APP_VERSION)
}

// Strictly pin an update download URL to `<repo>/releases/download/<tag>/<asset>.exe`.
// A bare `starts_with` prefix check is not enough: the URL crate (and Windows) treat
// `..` and `\` as path separators, so `.../releases/download/../../attacker/...` would
// pass a prefix check yet resolve to a different repo. Reject every escape vector and
// require exactly the two trailing path segments (tag / asset), no query or fragment.
pub(crate) fn valid_update_url(url: &str) -> bool {
    let prefix = format!("{}/releases/download/", repo_url());
    let rest = match url.strip_prefix(prefix.as_str()) {
        Some(r) => r,
        None => return false,
    };
    let low = rest.to_ascii_lowercase();
    if rest.contains("..") || rest.contains('\\') || rest.contains("//")
        || rest.contains(':') || rest.contains('@') || rest.contains('?')
        || rest.contains('#') || low.contains("%2e") || low.contains("%2f")
        || low.contains("%5c")
    {
        return false;
    }
    let mut segs = rest.splitn(3, '/');
    let tag = segs.next().unwrap_or("");
    let asset = segs.next().unwrap_or("");
    let extra = segs.next();
    !tag.is_empty() && !asset.is_empty() && extra.is_none() && low.ends_with(".exe")
}

// Re-derive the release tag from a pinned download URL (see `valid_update_url` above)
// and confirm it is actually newer than the installed version. Kept as its own pure
// function so `install_update` cannot install a version-shaped-but-old release, and so
// the downgrade rejection is unit-testable without needing a live AppHandle.
pub(crate) fn update_url_is_newer_release(url: &str) -> bool {
    let prefix = format!("{}/releases/download/", repo_url());
    let tag = url
        .strip_prefix(prefix.as_str())
        .and_then(|rest| rest.split('/').next())
        .unwrap_or("")
        .trim_start_matches('v');
    !tag.is_empty() && version_newer(tag, APP_VERSION)
}

// The version read from the downloaded installer itself must be newer than this app; an
// installer without a readable version is refused.
pub(crate) fn installer_version_is_newer(installer_version: Option<&str>) -> bool {
    installer_version.is_some_and(|v| version_newer(v, APP_VERSION))
}

// The release page of the version a pinned download URL belongs to. A portable
// copy is not replaced by the installer, so it is sent there instead.
pub(crate) fn release_page_for(url: &str) -> Option<String> {
    if !valid_update_url(url) {
        return None;
    }
    let prefix = format!("{}/releases/download/", repo_url());
    let tag = url.strip_prefix(prefix.as_str())?.split('/').next()?;
    Some(format!("{}/releases/tag/{}", repo_url(), tag))
}

// The installer ends the app, which would cut a live recording short (an MP4
// with no index, unplayable) or abandon a running export, so it waits for them.
// A recording counts while it switches files too, when the state reads empty.
pub(crate) fn update_blocker(recording: bool, switching: bool, jobs: usize, editor: bool) -> Option<&'static str> {
    if recording || switching {
        Some("recording-active")
    } else if jobs > 0 {
        Some("jobs-running")
    } else if editor {
        // The install ends the app without the questions a normal quit asks.
        Some("editor-open")
    } else {
        None
    }
}

// The silent update can only replace this copy when the folder it sits in is writable, or when
// the account can confirm the setup's elevation prompt itself (an administrator).
pub(crate) fn update_needs_admin_by_hand(can_elevate: bool, dir_writable: bool) -> bool {
    !can_elevate && !dir_writable
}

// Whether this process may create a file beside its own exe, probed with a uniquely named file
// that is removed at once. An unknown exe path counts as writable, so a failed probe never
// blocks an update that would have worked.
pub(crate) fn exe_dir_writable() -> bool {
    let Some(dir) = std::env::current_exe().ok().and_then(|p| p.parent().map(Path::to_path_buf)) else { return true };
    let probe = dir.join(format!(".{}-write-probe-{}", brand::SLUG, std::process::id()));
    match fs::OpenOptions::new().write(true).create_new(true).open(&probe) {
        Ok(f) => {
            drop(f);
            let _ = fs::remove_file(&probe);
            true
        }
        Err(e) => e.kind() != std::io::ErrorKind::PermissionDenied,
    }
}

// Prompt changes the database refused live only in this process: they get one more attempt, and
// while they still do not go in, the app must not end for an install.
fn unsaved_rows_blocker(app: &AppHandle) -> Option<&'static str> {
    let owed = persist_pending_prompt_data() && !retry_pending_prompt_data(app, Duration::from_millis(500)) && persist_pending_prompt_data();
    owed.then_some("unsaved-changes")
}

// `update_blocker` over the live recording and job state.
fn update_blocker_now(app: &AppHandle) -> Option<&'static str> {
    let editor = crate::video_editor::editor_is_open(app) || crate::snip::snip_editor_has_edits();
    update_blocker(recording_active(app) || crate::camera::take_running(app), REC_STARTING.load(Ordering::SeqCst), bg_ops_running_count(), editor)
        .or_else(|| unsaved_rows_blocker(app))
}

// Cancelled install runs. The window numbers its runs upwards and a cancel names one: that run and
// all before it stay cancelled, a later one is untouched. Nothing is ever cleared, so a slow old
// download cannot come back to life, and a cancel handled before its run has begun still stops it.
pub(crate) struct UpdateCancel(std::sync::Mutex<u64>);

impl UpdateCancel {
    pub(crate) const fn new() -> Self {
        Self(std::sync::Mutex::new(0))
    }

    fn mark(&self) -> std::sync::MutexGuard<'_, u64> {
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub(crate) fn cancel(&self, run: u64) {
        let mut mark = self.mark();
        *mark = (*mark).max(run);
    }

    pub(crate) fn check(&self, run: u64) -> Result<(), String> {
        self.commit(run, || Ok(()))
    }

    // Runs `launch` unless the run was cancelled. A cancel waits until `launch` is over, so it
    // either prevents the launch or comes after it, never in between.
    pub(crate) fn commit<T>(&self, run: u64, launch: impl FnOnce() -> Result<T, String>) -> Result<T, String> {
        let mark = self.mark();
        if run <= *mark {
            return Err("update-cancelled".to_string());
        }
        launch()
    }
}

static UPDATE_CANCEL: UpdateCancel = UpdateCancel::new();

// Not async: it is handled in the order the window sent it, before any later install.
#[tauri::command]
pub(crate) fn cancel_update(run: u64) {
    UPDATE_CANCEL.cancel(run);
}

// Reads the download in pieces and stops as soon as the run is cancelled; what was read is dropped.
pub(crate) fn read_installer(
    mut source: impl std::io::Read,
    cancel: &UpdateCancel,
    run: u64,
) -> Result<Vec<u8>, String> {
    let mut bytes = Vec::new();
    let mut piece = vec![0u8; 64 * 1024];
    loop {
        cancel.check(run)?;
        match source.read(&mut piece) {
            Ok(0) => return Ok(bytes),
            Ok(n) => bytes.extend_from_slice(&piece[..n]),
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => {}
            Err(e) => return Err(format!("read: {}", e)),
        }
    }
}

// Download the installer to %TEMP%, run it fully silent (/S /UPDATE), restart the
// app afterwards and quit so the installer can replace the binaries.
#[tauri::command]
pub(crate) async fn install_update(app: AppHandle, url: String, run: u64) -> Result<(), String> {
    // The setup would install a second, installed copy next to this portable
    // exe and restart the old one. The release page opens instead; the person
    // replaces the portable exe by hand.
    if is_portable() {
        let page = release_page_for(&url).ok_or_else(|| "invalid update source".to_string())?;
        std::process::Command::new(crate::webview2::windows_dir_exe("explorer.exe")).arg(page).spawn().map_err(|e| e.to_string())?;
        return Err("portable-update-manual".to_string());
    }
    // An install for all users lives where only an administrator may write. A standard account
    // starts the silent setup unelevated, which then installs a second copy into its own profile
    // and restarts this old one, offering the same update again for ever. The release page
    // opens instead, so the setup can be run as administrator.
    #[cfg(windows)]
    if update_needs_admin_by_hand(crate::ocr::account_can_elevate(), exe_dir_writable()) {
        let page = release_page_for(&url).ok_or_else(|| "invalid update source".to_string())?;
        std::process::Command::new(crate::webview2::windows_dir_exe("explorer.exe")).arg(page).spawn().map_err(|e| e.to_string())?;
        return Err("admin-update-manual".to_string());
    }
    if let Some(why) = update_blocker_now(&app) {
        return Err(why.to_string());
    }
    // Only our own release assets under the exact pinned repo path: not any github.com URL.
    if !valid_update_url(&url) {
        return Err("invalid update source".to_string());
    }
    // The shape check above only proves the download stays inside our repo's release path, not
    // the version. Re-assert that the release tag in the pinned path is newer than what is
    // installed, so an older release at a valid URL (stale link, rolled-back asset) can never
    // be installed as an update.
    if !update_url_is_newer_release(&url) {
        return Err("this release is not newer than the installed version".to_string());
    }
    // Download, verify and stage the installer on a blocking worker so none of
    // it occupies the async runtime; only `url` (an owned String) and `run` move in.
    // A recording or export can start during the download, so the check runs again right
    // before the helper script is launched.
    let recheck_app = app.clone();
    tauri::async_runtime::spawn_blocking(move || -> Result<(), String> {
        install_update_blocking(url, run, || update_blocker_now(&recheck_app))
    })
        .await
        .map_err(|e| e.to_string())??;

    // Exit slightly delayed so this command's reply still reaches the UI.
    std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_millis(800));
        if let Some(state) = app.try_state::<Db>() {
            let store = state.lock().unwrap_or_else(|e| e.into_inner());
            save_settings(&app, &store.settings);
        }
        #[cfg(windows)]
        clipwatch::stop(); // lets DestroyWindow flush a pending auto-session for real
        app.exit(0);
    });
    Ok(())
}

// Public half of the key every release installer is signed with (`tools/sign_update.js`).
// The private half never leaves the publisher's machine.
pub(crate) const UPDATE_PUBLIC_KEY_B64: &str = "Z1ty4r3YnfqsEo+h3gee71jt+QcyINxbMoDCMkEXVZ8=";

// True when `sig_text` (base64, as published in `<installer>.sig`) is a valid Ed25519
// signature over the installer's SHA-256 digest under `public_key_b64`.
pub(crate) fn update_signature_valid(digest: &[u8], sig_text: &str, public_key_b64: &str) -> bool {
    // base64_decode answers malformed input with an empty Vec: an empty signature or key is
    // never valid, so a garbage file fails closed here instead of reaching the verifier.
    let (sig, key) = (base64_decode(sig_text.trim()), base64_decode(public_key_b64));
    if sig.is_empty() || key.is_empty() {
        return false;
    }
    ring::signature::UnparsedPublicKey::new(&ring::signature::ED25519, key)
        .verify(digest, &sig)
        .is_ok()
}

// Where the helper script leaves the setup's result; outside the stage folder, which it removes.
fn update_result_path() -> PathBuf {
    std::env::temp_dir().join(brand::TEMP_DIR).join("update-result.txt")
}

// The version an update did not install: the one in the result line ("<exit code> <version>")
// when it is still newer than the running one. A successful update reports nothing.
pub(crate) fn failed_update_version(result: &str, current: &str) -> Option<String> {
    let version = result.split_whitespace().nth(1)?;
    version_newer(version, current).then(|| version.to_string())
}

// Read once at the next start: the file goes with the first answer.
#[tauri::command(async)]
pub(crate) fn take_failed_update() -> Option<String> {
    let path = update_result_path();
    let text = fs::read_to_string(&path).ok()?;
    log_err("update result remove", fs::remove_file(&path));
    let failed = failed_update_version(&text, APP_VERSION);
    if failed.is_some() {
        log_err("update setup", Err::<(), _>(std::io::Error::other(format!("not installed (exit code and version: {})", text.trim()))));
    }
    failed
}

/// Text of the helper script. A batch file expands `%NAME%` even inside quotes, so a percent
/// sign in either path is doubled; a quote or line break cannot be quoted safely and is refused.
pub(crate) fn update_script_content(installer: &Path, app_exe: &Path, version: &str, result: &Path) -> Result<String, String> {
    fn quoted(p: &Path) -> Result<String, String> {
        let t = p.to_string_lossy();
        if t.contains(['"', '\r', '\n']) {
            return Err("invalid update source".to_string());
        }
        Ok(t.replace('%', "%%"))
    }
    let inst = quoted(installer)?;
    let exe = quoted(app_exe)?;
    // The setup's exit code and the version it was to install, for the next start to read.
    let result = quoted(result)?;
    let version: String = version.chars().filter(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-')).collect();
    // The stage folder goes last, on the line that also removes the script itself (the line is
    // already read, so it still runs); the working folder is moved away from it first.
    let stage = quoted(installer.parent().unwrap_or(installer))?;
    // The file is written as UTF-8 while cmd.exe reads it in the OEM code page, so the code page
    // is switched before the first path: a user folder with an umlaut would not be found.
    // /UPDATE is the installer's update mode: it keeps the user's shortcuts and autostart entry
    // as they are instead of removing and re-creating them, and skips the pages a silent run
    // never shows anyway.
    Ok(format!(
        "@echo off\r\nchcp 65001 >nul\r\n\"{inst}\" /S /UPDATE\r\n>\"{result}\" echo %errorlevel% {version}\r\nstart \"\" \"{exe}\"\r\ndel \"{inst}\"\r\ncd /d \"%TEMP%\"\r\ndel \"%~f0\" & rmdir \"{stage}\"\r\n"
    ))
}

/// Command line for `cmd.exe` that runs the staged script. The path is quoted by hand and the
/// line is passed raw: Rust only quotes an argument that holds a space or tab, so a temp path
/// with `&`, `^` or `(` but no space would otherwise be cut apart by cmd.exe. The line starts
/// with `/D /C call`, so cmd never strips the quotes, and `/D` skips any AutoRun hook. A quote
/// cannot be escaped and a percent sign would be expanded even inside quotes, so both are refused.
pub(crate) fn update_cmd_line(script: &Path) -> Result<String, String> {
    let t = script.to_string_lossy();
    if t.contains(['"', '%', '\r', '\n']) {
        return Err("invalid update source".to_string());
    }
    Ok(format!("/D /C call \"{t}\""))
}

// The blocking body of `install_update`, split out so it runs in spawn_blocking. `blocker`
// is asked once more right before the helper script starts, and a cancelled `run` never starts it.
pub(crate) fn install_update_blocking(
    url: String,
    run: u64,
    blocker: impl Fn() -> Option<&'static str>,
) -> Result<(), String> {
    UPDATE_CANCEL.check(run)?;
    let resp = download_agent().get(&url)
        .header("User-Agent", brand::USER_AGENT)
        .call()
        .map_err(|e| format!("download: {}", e))?;
    use std::io::Read;
    let bytes = read_installer(resp.into_body().into_reader().take(UPDATE_MAX_BYTES), &UPDATE_CANCEL, run)?;
    // A file that exactly hit the cap was almost certainly truncated: never run a
    // partial installer.
    if bytes.len() as u64 >= UPDATE_MAX_BYTES {
        return Err("installer too large / truncated".to_string());
    }
    // Sanity-check the download is a Windows executable (PE "MZ" header): a corruption or
    // wrong-format guard, not authentication. The real integrity check is the SHA-256
    // verification below.
    if bytes.len() < 2 || &bytes[0..2] != b"MZ" {
        return Err("downloaded file is not a valid installer".to_string());
    }
    // Integrity: the SHA-256 published beside the installer (`<installer>.sha256`, same pinned
    // path) must be present and match. Fail closed: an installer we cannot authenticate is
    // never executed, so a missing, unreadable or malformed hash file aborts the update like a
    // mismatch. Every release publishes the hash (`release:publish` in package.json); if one
    // ever does not, the update is done by hand.
    let want = crate::ffmpeg::request_agent().get(&format!("{}.sha256", url))
        .header("User-Agent", brand::USER_AGENT)
        .config()
        .timeout_global(Some(std::time::Duration::from_secs(30)))
        .build()
        .call()
        .ok()
        .and_then(body_text)
        .map(|t| t.split_whitespace().next().unwrap_or("").to_ascii_lowercase())
        .filter(|w| w.len() == 64 && w.chars().all(|c| c.is_ascii_hexdigit()))
        .ok_or_else(|| "no usable checksum published for this update, download rejected".to_string())?;
    let digest = crate::ffmpeg::sha256(&bytes);
    if crate::ffmpeg::hex_lower(&digest) != want {
        return Err("update hash mismatch: download rejected".to_string());
    }
    // Origin: the hash proves the download is intact, the signature that the publisher made
    // it. Someone who could replace both release files still has no signing key.
    let sig = crate::ffmpeg::request_agent().get(&format!("{}.sig", url))
        .header("User-Agent", brand::USER_AGENT)
        .config()
        .timeout_global(Some(std::time::Duration::from_secs(30)))
        .build()
        .call()
        .ok()
        .and_then(body_text)
        .unwrap_or_default();
    if !update_signature_valid(&digest, &sig, UPDATE_PUBLIC_KEY_B64) {
        return Err("update signature invalid: download rejected".to_string());
    }
    // Stage into a fresh, uniquely-named temp subdir so a local attacker can't pre-plant
    // the installer/script at a predictable path. The unique name does not stop a swap after
    // the write, so each staged file stays open (no write or delete sharing) until the process
    // exits; see `stage_file_locked`.
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let stage = std::env::temp_dir().join(format!("{}-update-{}-{}", brand::SLUG, std::process::id(), stamp));
    fs::create_dir_all(&stage).map_err(|e| format!("stage dir: {}", e))?;
    // Declared before the held handles below: they drop first, so the folder removal on any early
    // return finds its files free (a held file has no delete sharing).
    let mut stage_guard = StageDir { path: stage.clone(), keep: false };
    let installer = stage.join("setup.exe");
    let held_installer = stage_file_locked(&installer, &bytes).map_err(|e| format!("save installer: {}", e))?;
    // The signature covers the installer bytes, so the version inside them is the signed one;
    // the tag in the URL is not. An older genuine installer re-published under a new tag must
    // not install as an update.
    #[cfg(windows)]
    if !installer_version_is_newer(crate::win_windows::file_version_of(&installer.to_string_lossy()).as_deref()) {
        return Err("this release is not newer than the installed version".to_string());
    }

    // Helper script: silent install, relaunch the app, delete the installer + itself.
    let app_exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let script = stage.join("update.cmd");
    let version = release_page_for(&url).and_then(|page| page.rsplit('/').next().map(|tag| tag.trim_start_matches('v').to_string())).unwrap_or_default();
    let result = update_result_path();
    if let Some(dir) = result.parent() {
        log_err("update result dir", fs::create_dir_all(dir));
    }
    let content = update_script_content(&installer, &app_exe, &version, &result)?;
    let held_script = stage_file_locked(&script, content.as_bytes()).map_err(|e| format!("save script: {}", e))?;

    // Last look before the installer ends the app: a recording or export started during the
    // download must not be cut short.
    if let Some(why) = blocker() {
        return Err(why.to_string());
    }

    let mut cmd = std::process::Command::new(crate::webview2::system_exe("cmd.exe"));
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.raw_arg(update_cmd_line(&script)?);
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    #[cfg(not(windows))]
    cmd.args(["/C", &script.to_string_lossy()]);
    // The point of no return: a cancel that came in time leaves the stage to its guard.
    UPDATE_CANCEL.commit(run, || cmd.spawn().map_err(|e| format!("start installer: {}", e)))?;
    stage_guard.keep = true;
    // The helper script starts the installer on its own schedule, so there is no moment this
    // function can name as "the installer has started". The handles stay open for the rest of
    // the process (the app quits right after this returns), which also keeps the files from
    // being swapped while the script runs. Windows closes them when the app exits.
    STAGED_FILES.lock().unwrap_or_else(|e| e.into_inner()).extend([held_installer, held_script]);
    Ok(())
}

// The temp folder an update is staged in: removed when dropped, unless the updater process was
// started and still needs its files.
pub(crate) struct StageDir {
    pub(crate) path: PathBuf,
    pub(crate) keep: bool,
}

impl Drop for StageDir {
    fn drop(&mut self) {
        if !self.keep {
            let _ = fs::remove_dir_all(&self.path);
        }
    }
}

// Staged update files kept open until the app exits (see `install_update_blocking`).
static STAGED_FILES: std::sync::Mutex<Vec<fs::File>> = std::sync::Mutex::new(Vec::new());

/// Writes a new file and returns it held open for reading with write and delete sharing denied,
/// so no other process can change, replace or remove it while the handle lives. The file is
/// created fresh (an existing one is an error, never overwritten). The writer is closed before
/// the held handle opens, because a file open for writing cannot be run; a swap in that short
/// gap is caught by comparing what the held handle reads against the bytes that were meant.
pub(crate) fn stage_file_locked(path: &Path, bytes: &[u8]) -> std::io::Result<fs::File> {
    use std::io::{Error, ErrorKind, Read, Write};
    #[cfg(windows)]
    use std::os::windows::fs::OpenOptionsExt;
    let mut writer = fs::OpenOptions::new();
    writer.write(true).create_new(true);
    #[cfg(windows)]
    writer.share_mode(FILE_SHARE_READ);
    let mut w = writer.open(path)?;
    w.write_all(bytes)?;
    w.flush()?;
    drop(w);
    let mut reader = fs::OpenOptions::new();
    reader.read(true);
    #[cfg(windows)]
    reader.share_mode(FILE_SHARE_READ);
    let mut held = reader.open(path)?;
    let mut back = Vec::with_capacity(bytes.len());
    held.read_to_end(&mut back)?;
    if back != bytes {
        return Err(Error::new(ErrorKind::InvalidData, "staged file changed while it was written"));
    }
    Ok(held)
}

// Win32 FILE_SHARE_READ: other handles may read, but not write or delete.
#[cfg(windows)]
const FILE_SHARE_READ: u32 = 1;
