use super::*;

// ---- Demo mode ----
//
// A bundled, harmless sample library that stands in for the user's data while switched on,
// so showing the app or taking a screenshot exposes nothing real. The sample store lives in
// its own subfolder of the canonical data directory and is rebuilt from scratch on every
// switch-on. The real store is never opened, written or read: switching only touches the
// "datapath" redirect file and the demo subfolder next to it. The start arguments `--demo`
// and `--demo-off` are the only way in and out (see apply_demo_launch).

// An app-specific name, not a generic "demo", which could collide with a folder a user
// (portable mode especially) already has beside their data; build_demo_store's
// wipe-and-rebuild must never touch a folder it did not create (see DEMO_MARKER_FILE).
pub(crate) const DEMO_SUBFOLDER: &str = "prompt-saver-demo";
// Written into DEMO_SUBFOLDER when this app first builds it; build_demo_store refuses to
// wipe an existing folder at that path without it, so an unrelated folder that shares the
// name survives.
pub(crate) const DEMO_MARKER_FILE: &str = ".prompt-saver-demo-marker";
pub(crate) const DEMO_POINTER_BACKUP: &str = "datapath.before-demo";

// A small solid-colour PNG kept as a literal instead of a shipped file; the sample image
// tile needs a valid image, not a real photo.
pub(crate) const DEMO_IMAGE_PNG_BASE64: &str =
    "iVBORw0KGgoAAAANSUhEUgAAABgAAAAYCAIAAABvFaqvAAAAH0lEQVR42mNwm7aKKohh1KBRg0YNGjVo1KBRgwbeIACHvm2u1wMIiAAAAABJRU5ErkJggg==";

pub(crate) fn demo_prompt(id: &str, name: &str, text: &str) -> Prompt {
    Prompt { name: name.to_string(), text: text.to_string(), ..sync_blank_prompt(id.to_string()) }
}

// Nine prompts (ten with the video) covering as many features at once as one harmless example
// reasonably can: plain text, an image tile, a self-fill
// placeholder, a favorite, two members of the sample folder, and (best
// effort, skipped if ffmpeg is not on hand) a real attached video next to a
// plain attached text file.
pub(crate) fn demo_prompts(dir: &Path, ffmpeg: Option<&Path>, lang: &str) -> Vec<Prompt> {
    let d = demo_text::demo_text(lang);
    let mut list = vec![
        Prompt {
            tags: vec![d.tag_demo.to_string()],
            ..demo_prompt("demo-welcome", d.welcome_name, d.welcome_text)
        },
        Prompt {
            image: format!("data:image/png;base64,{DEMO_IMAGE_PNG_BASE64}"),
            show_image: true,
            ..demo_prompt("demo-image", d.image_name, d.image_text)
        },
        demo_prompt("demo-placeholder", d.placeholder_name, d.placeholder_text),
        Prompt {
            favorite: true,
            tags: vec![d.tag_demo.to_string(), d.tag_favorite.to_string()],
            ..demo_prompt("demo-favorite", d.favorite_name, d.favorite_text)
        },
        demo_prompt("demo-chain-a", d.chain_a_name, d.chain_a_text),
        demo_prompt("demo-chain-b", d.chain_b_name, d.chain_b_text),
        Prompt {
            // Relative, not dir.join(...): an absolute path would bake the Windows account name (part
            // of %APPDATA%) into a row shown in demo mode's screenshots. load_store() resolves it at
            // read time.
            file_path: d.attach_file.to_string(),
            ..demo_prompt("demo-attachment", d.attach_name, "")
        },
        demo_prompt("demo-folder-a", d.folder_a_name, d.folder_a_text),
        demo_prompt("demo-folder-b", d.folder_b_name, d.folder_b_text),
    ];
    let _ = fs::write(dir.join(d.attach_file), d.attach_body);
    if let Some(ffmpeg) = ffmpeg {
        let video = dir.join(d.video_file);
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            let mut cmd = std::process::Command::new(ffmpeg);
            cmd.args(["-y", "-hide_banner", "-loglevel", "error", "-f", "lavfi", "-i", "testsrc=duration=2:size=320x240:rate=10"])
                .args(["-c:v", "libx264", "-pix_fmt", "yuv420p"])
                .arg(&video)
                .creation_flags(CREATE_NO_WINDOW);
            // Time-boxed and tied to the app job: a stalled ffmpeg must neither hang the switch
            // nor outlive the app.
            let ok = status_in_job(&mut cmd, std::time::Duration::from_secs(20)).map(|s| s.success()).unwrap_or(false);
            if ok {
                list.push(Prompt {
                    // Relative for the same reason as the attachment row above; load_store() resolves it.
                    file_path: d.video_file.to_string(),
                    ..demo_prompt("demo-video", d.video_name, "")
                });
            }
        }
    }
    list
}

// Two views and one grid folder, arranged the same way every time a fresh
// sample store is built.
pub(crate) fn demo_settings(has_video: bool, lang: &str) -> Settings {
    let d = demo_text::demo_text(lang);
    let mut settings = Settings::default();
    settings.ui_flags.insert("demoMode".to_string(), true);
    settings.active_view = "home".to_string();
    // The demo store has its own settings; without this the gear and banner would follow the
    // system language while the samples follow the language active when demo mode was switched
    // on.
    settings.language = lang.to_string();
    let mut home = View {
        id: "home".to_string(),
        name: d.view_home.to_string(),
        cols: default_cols(),
        rows: default_rows(),
        layouts: HashMap::new(),
        color: String::new(),
        sync_ids: Vec::new(),
        members: {
            let mut m = vec![
                "demo-welcome".to_string(),
                "demo-image".to_string(),
                "demo-placeholder".to_string(),
                "demo-favorite".to_string(),
                "demo-chain-a".to_string(),
                "demo-chain-b".to_string(),
                "demo-folder-a".to_string(),
                "demo-folder-b".to_string(),
            ];
            if has_video {
                m.push("demo-video".to_string());
            }
            m
        },
    };
    let folder = TileFolder {
        id: "demo-folder".to_string(),
        name: d.folder.to_string(),
        color: String::new(),
        view_id: "home".to_string(),
        cell: [0, 0],
        members: vec!["demo-folder-a".to_string(), "demo-folder-b".to_string()],
    };
    let folder_cells: std::collections::HashSet<(u32, u32)> = [(0u32, 0u32)].into_iter().collect();
    let folder_members: std::collections::HashSet<String> = folder.members.iter().cloned().collect();
    rebuild_view_layout(&mut home, &folder_cells, &folder_members);
    let mut team = View {
        id: "team".to_string(),
        name: d.view_team.to_string(),
        cols: default_cols(),
        rows: default_rows(),
        layouts: HashMap::new(),
        color: "#ef4444".to_string(),
        sync_ids: Vec::new(),
        members: vec!["demo-attachment".to_string()],
    };
    rebuild_view_layout(&mut team, &std::collections::HashSet::new(), &std::collections::HashSet::new());
    settings.views = vec![home, team];
    settings.tile_folders = vec![folder];
    settings
}

// Wipes and rebuilds the sample store at `dir`. Never touches anything outside `dir`, and
// never wipes `dir` unless it is absent or carries the marker written below, so an
// unrelated folder at that path is left alone.
pub(crate) fn build_demo_store(dir: &Path, ffmpeg: Option<&Path>, lang: &str) -> Result<(), String> {
    if dir.is_dir() && !dir.join(DEMO_MARKER_FILE).is_file() {
        return Err("demo-folder-foreign".to_string());
    }
    // Delete every entry except the marker one at a time rather than remove_dir_all on the
    // folder: a locked file (data.db held open elsewhere) fails one removal and leaves the
    // rest, while a whole-folder remove can fail after deleting the marker, leaving a folder
    // without proof this app made it, and the guard above would refuse every later enable.
    // Best-effort per entry: a stray file is overwritten below (data.db) or harmless.
    if dir.is_dir() {
        if let Ok(entries) = fs::read_dir(dir) {
            for entry in entries.flatten() {
                if entry.file_name().to_str() == Some(DEMO_MARKER_FILE) {
                    continue;
                }
                let path = entry.path();
                let _ = if path.is_dir() { fs::remove_dir_all(&path) } else { fs::remove_file(&path) };
            }
        }
    }
    fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    // Written unconditionally, whatever the cleanup above did or did not remove.
    fs::write(dir.join(DEMO_MARKER_FILE), b"").map_err(|e| e.to_string())?;
    let mut conn = db_conn_at(dir).ok_or_else(|| "could not prepare the demo store".to_string())?;
    let mut written = WrittenRows::new();
    let prompts = demo_prompts(dir, ffmpeg, lang);
    let has_video = prompts.iter().any(|p| p.id == "demo-video");
    db_write_prompts(&mut conn, &prompts, &mut written).map_err(|e| e.to_string())?;
    db_write_settings(&conn, &demo_settings(has_video, lang)).map_err(|e| e.to_string())?;
    Ok(())
}

// Points `canonical`'s "datapath" redirect at `demo`, first saving whatever the redirect
// held (a custom folder, or none) so exit_demo_mode can restore it exactly. Split out of
// enter_demo_mode so a caller can build the sample store (build_demo_store, possibly
// running ffmpeg) before touching the redirect; see apply_demo_launch.
pub(crate) fn flip_pointer_to_demo(canonical: &Path, demo: &Path) -> Result<(), String> {
    let pointer = canonical.join("datapath");
    let backup = canonical.join(DEMO_POINTER_BACKUP);
    // Never overwrite an existing backup: one exists only when an earlier enable never got its
    // exit (a crash, or a restart mid-demo), and it holds the one pointer value from before
    // demo mode, which is all exit_demo_mode must restore.
    let created = !backup.exists();
    if created {
        let already_demo = fs::read_to_string(&pointer).map(|s| same_dir(Path::new(s.trim()), demo)).unwrap_or(false);
        if pointer.exists() && !already_demo {
            fs::copy(&pointer, &backup).map_err(|e| e.to_string())?;
        } else {
            // No redirect existed, or it already pointed at the demo folder (nothing legitimate to
            // preserve): record "no redirect before" instead of saving the demo path.
            fs::write(&backup, b"").map_err(|e| e.to_string())?;
        }
    }
    // Written through a temp file and renamed: a cut-off pointer would send a custom data folder
    // back to the empty canonical one.
    if let Err(e) = write_bytes_atomic(&pointer, demo.to_string_lossy().as_bytes()) {
        // A backup this call just made describes a flip that never happened; kept, it would never
        // be refreshed and a later exit would restore a stale folder.
        if created {
            let _ = fs::remove_file(&backup);
        }
        return Err(e.to_string());
    }
    Ok(())
}

// Test-only convenience (build + flip together).
#[cfg(test)]
pub(crate) fn enter_demo_mode(canonical: &Path, ffmpeg: Option<&Path>) -> Result<PathBuf, String> {
    fs::create_dir_all(canonical).map_err(|e| e.to_string())?;
    let demo = canonical.join(DEMO_SUBFOLDER);
    build_demo_store(&demo, ffmpeg, "de")?;
    flip_pointer_to_demo(canonical, &demo)?;
    Ok(demo)
}

// ---- A real second running instance ----
//
// Every process registers its pid in `instances/` under the canonical (never redirected)
// data dir at startup and removes it on a clean exit; another live pid there is real
// evidence that another copy holds this data dir, whatever either process's settings say.
pub(crate) fn instances_dir(canonical: &Path) -> PathBuf {
    canonical.join("instances")
}

pub(crate) fn register_running_instance(canonical: &Path) {
    let dir = instances_dir(canonical);
    let _ = fs::create_dir_all(&dir);
    let _ = fs::write(dir.join(std::process::id().to_string()), b"");
}

pub(crate) fn unregister_running_instance(canonical: &Path) {
    let _ = fs::remove_file(instances_dir(canonical).join(std::process::id().to_string()));
}

// Never a raw PathBuf == PathBuf: Windows paths are case-insensitive, and canonicalize()
// resolves a subst drive or junction to the same file that two differently spelled paths
// can reach, so an exact compare would call a real second instance "not this exe" over
// spelling. Falls back to a case-folded compare of the raw paths if either side cannot be
// canonicalized (the file replaced under a running process, access denied). Its own
// function so the comparison is unit-testable without a live pid.
pub(crate) fn same_exe_path(a: &Path, b: &Path) -> bool {
    let same = |a: &Path, b: &Path| fold_path(&a.to_string_lossy()) == fold_path(&b.to_string_lossy());
    match (fs::canonicalize(a), fs::canonicalize(b)) {
        (Ok(a), Ok(b)) => same(&a, &b),
        _ => same(a, b),
    }
}

// pid_is_alive() is shared with promptSync's lock file (see pid_from_lock/sync_lock_acquire
// below). It is not enough alone: Windows reuses freed pids, and the gap between a crash
// (or a task-killed process that never reached RunEvent::Exit) and pruning of its stale
// entry can span a whole later session, so an entry naming a pid some unrelated process now
// holds would read as alive forever and permanently refuse the demo start arguments. This
// adds the second check: not just that some process uses the pid, but that it is another
// running copy of this exe.
#[cfg(windows)]
pub(crate) fn instance_pid_is_this_exe(pid: u32) -> bool {
    #[link(name = "kernel32")]
    extern "system" {
        fn OpenProcess(access: u32, inherit: i32, pid: u32) -> isize;
        fn CloseHandle(h: isize) -> i32;
        fn QueryFullProcessImageNameW(h: isize, flags: u32, buffer: *mut u16, size: *mut u32) -> i32;
    }
    const PROCESS_QUERY_LIMITED_INFORMATION: u32 = 0x1000;
    unsafe {
        let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if h == 0 {
            return false;
        }
        let mut buf = [0u16; 512];
        let mut size = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(h, 0, buf.as_mut_ptr(), &mut size) != 0;
        CloseHandle(h);
        if !ok {
            return false;
        }
        let image = PathBuf::from(String::from_utf16_lossy(&buf[..size as usize]));
        let Ok(exe) = std::env::current_exe() else {
            return false;
        };
        same_exe_path(&exe, &image)
    }
}

// True when some other process currently has this install's canonical data dir registered.
// A marker is pruned only when its pid is actually dead (a crash, or a task-killed process
// that never reached RunEvent::Exit): pruning on a failed image-path check as well would
// delete a real other instance's entry whenever instance_pid_is_this_exe cannot confirm it
// (a permission edge case), losing the safety net for that instance for good. A failed
// image check with a live pid does not count as another instance and leaves the marker
// alone.
pub(crate) fn other_instance_running(canonical: &Path) -> bool {
    let Ok(entries) = fs::read_dir(instances_dir(canonical)) else {
        return false;
    };
    let me = std::process::id();
    let mut found = false;
    for entry in entries.flatten() {
        let Some(pid) = entry.file_name().to_str().and_then(|s| s.parse::<u32>().ok()) else {
            continue;
        };
        if pid == me {
            continue;
        }
        if !pid_is_alive(pid) {
            let _ = fs::remove_file(entry.path());
            continue;
        }
        if instance_pid_is_this_exe(pid) {
            found = true;
        }
    }
    found
}

// Removes the redirect; one already gone counts as removed, any other failure is reported so the
// caller does not drop its record of the earlier state while demo mode is still on.
fn remove_pointer_file(pointer: &Path) -> Result<(), String> {
    match fs::remove_file(pointer) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e.to_string()),
        _ => Ok(()),
    }
}

// Restores whatever `canonical`'s redirect held before demo mode. The demo subfolder is
// left alone: the next enable wipes and rebuilds it, and nothing from the ended session is
// read again.
pub(crate) fn exit_demo_mode(canonical: &Path) -> Result<(), String> {
    let pointer = canonical.join("datapath");
    let backup = canonical.join(DEMO_POINTER_BACKUP);
    let demo = canonical.join(DEMO_SUBFOLDER);
    if !backup.exists() {
        // Nothing recorded (a restart mid-demo, or exit called twice). Clear the redirect only if
        // it still points at the demo folder: an unrelated custom redirect must never be deleted
        // just because the backup is missing, or the app would open the canonical (empty) store
        // instead of the user's real custom folder.
        if fs::read_to_string(&pointer).map(|s| same_dir(Path::new(s.trim()), &demo)).unwrap_or(false) {
            remove_pointer_file(&pointer)?;
        }
        return Ok(());
    }
    let prev = fs::read_to_string(&backup).map_err(|e| e.to_string())?;
    if prev.trim().is_empty() {
        remove_pointer_file(&pointer)?;
    } else {
        write_bytes_atomic(&pointer, prev.as_bytes()).map_err(|e| e.to_string())?;
    }
    // A record that stays would be applied again by the next `--demo-off`.
    remove_pointer_file(&backup)
}

// ---- Starting in or out of demo mode ----
//
// Demo mode has no switch in the window: the start arguments `--demo` and `--demo-off` flip the
// redirect before anything is loaded, so there is no running store to flush and no relaunch.
// Both are idempotent, which is what lets a relaunch with the same arguments change nothing.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum DemoLaunch {
    On,
    Off,
}

// The demo request among the launch arguments; the last of the two wins. args_os, so a file
// name that is not valid Unicode cannot panic the start.
pub(crate) fn demo_launch_request(args: impl IntoIterator<Item = std::ffi::OsString>) -> Option<DemoLaunch> {
    let mut found = None;
    for a in args {
        if a == "--demo" {
            found = Some(DemoLaunch::On);
        } else if a == "--demo-off" {
            found = Some(DemoLaunch::Off);
        }
    }
    found
}

// Whether `canonical`'s redirect currently names the demo folder.
pub(crate) fn demo_active(canonical: &Path) -> bool {
    fs::read_to_string(canonical.join("datapath"))
        .map(|s| same_dir(Path::new(s.trim()), &canonical.join(DEMO_SUBFOLDER)))
        .unwrap_or(false)
}

// The data folder stays where it is while the demo runs: a move would write the redirect past
// the sample folder, and the real library would no longer be found.
pub(crate) fn refuse_during_demo(canonical: &Path) -> Result<(), String> {
    if demo_active(canonical) {
        return Err("data-move-demo".to_string());
    }
    Ok(())
}

// Whether two spellings name one folder. Path equality only ignores the drive letter's case, but
// a portable copy's folder is spelled the way the exe was launched (a shortcut, another case), so
// the redirect text and the folder it is compared with can differ in nothing but case, slash
// direction or a trailing separator. Compared as resolved paths when both exist, otherwise as
// the folded spellings.
pub(crate) fn same_dir(a: &Path, b: &Path) -> bool {
    let folded = |p: &Path| PathBuf::from(fold_path(&p.to_string_lossy()));
    match (fs::canonicalize(a), fs::canonicalize(b)) {
        (Ok(a), Ok(b)) => folded(&a) == folded(&b),
        _ => folded(a) == folded(b),
    }
}

// Applies the request to `canonical` and leaves the store alone when it already matches. A
// second running copy holds this data folder, so nothing is switched under it.
pub(crate) fn apply_demo_launch(canonical: &Path, request: DemoLaunch, ffmpeg: Option<&Path>, lang: &str) -> Result<(), String> {
    let active = demo_active(canonical);
    match request {
        DemoLaunch::On if active => return Ok(()),
        // A recorded redirect with no demo running: the real folder still waits to be put back.
        DemoLaunch::Off if !active && !canonical.join(DEMO_POINTER_BACKUP).exists() => return Ok(()),
        _ => {}
    }
    if other_instance_running(canonical) {
        return Err("demo-mode-multiple-instances".to_string());
    }
    match request {
        DemoLaunch::On => {
            let demo = canonical.join(DEMO_SUBFOLDER);
            build_demo_store(&demo, ffmpeg, lang)?;
            flip_pointer_to_demo(canonical, &demo)
        }
        DemoLaunch::Off => exit_demo_mode(canonical),
    }
}

// What the window is told about a refused request: the direction that was asked for ("on" or
// "off") and a reason code the central error formatter has a text for. Only the two known
// refusals keep their own code; any other failure (a disk error with a path in it) is reduced
// to one generic code, the details stay in the crash log.
pub(crate) fn demo_refusal_notice(request: DemoLaunch, err: &str) -> (String, String) {
    let direction = match request {
        DemoLaunch::On => "on",
        DemoLaunch::Off => "off",
    };
    let code = match err {
        "demo-mode-multiple-instances" | "demo-folder-foreign" => err,
        _ => "demo-switch-failed",
    };
    (direction.to_string(), code.to_string())
}

// The refusal of this start, kept for the window's one early ask: no window exists while the
// start arguments are applied, so the notice waits here until the page collects it.
pub(crate) static PENDING_DEMO_NOTICE: Mutex<Option<(String, String)>> = Mutex::new(None);

#[tauri::command]
pub(crate) fn take_demo_launch_notice() -> Option<(String, String)> {
    PENDING_DEMO_NOTICE.lock().unwrap_or_else(|e| e.into_inner()).take()
}

// The start-up hook: reads the arguments, applies the request to this install's data folder and
// writes a refusal (a foreign folder in the way, a second copy running) to the crash log and
// into the pending notice, then starts normally in whichever mode is left.
pub(crate) fn apply_demo_launch_from_args() {
    let Some(request) = demo_launch_request(std::env::args_os()) else { return };
    let canonical = default_data_dir_headless();
    let ffmpeg = find_ffmpeg();
    let lang = resolve_lang("auto");
    if let Err(e) = apply_demo_launch(&canonical, request, ffmpeg.as_deref(), lang) {
        append_crash_log(&format!("demo start argument not applied: {e}"));
        *PENDING_DEMO_NOTICE.lock().unwrap_or_else(|e| e.into_inner()) = Some(demo_refusal_notice(request, &e));
    }
}

// What a RUNNING instance tells its own window about a start request another process forwarded
// to it: any request that differs from the mode it runs in was refused (this instance holds the
// data folder), a request that matches changes nothing and says nothing.
pub(crate) fn forwarded_demo_notice(request: Option<DemoLaunch>, running_in_demo: bool) -> Option<(String, String)> {
    let request = request?;
    let matches = match request {
        DemoLaunch::On => running_in_demo,
        DemoLaunch::Off => !running_in_demo,
    };
    if matches {
        return None;
    }
    Some(demo_refusal_notice(request, "demo-mode-multiple-instances"))
}

// Receives the start arguments of a second launch (through the pipe handshake or the single
// instance plugin): keeps the notice for the page and tells a loaded page to collect it. The
// window itself is already raised by the caller.
pub(crate) fn note_forwarded_demo_request(app: &AppHandle, args: impl IntoIterator<Item = std::ffi::OsString>) {
    let running_in_demo = demo_active(&default_data_dir_headless());
    let Some(notice) = forwarded_demo_notice(demo_launch_request(args), running_in_demo) else { return };
    *PENDING_DEMO_NOTICE.lock().unwrap_or_else(|e| e.into_inner()) = Some(notice);
    let _ = app.emit("demo-launch-notice", ());
}
