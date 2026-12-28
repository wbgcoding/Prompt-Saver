use super::*;

// ---------- Launch-side entry point ----------

// A launch is a GUI start only when it carries nothing, the autostart flag, a demo start
// argument, or a first word that is a path (a file handed over by a shortcut or "Open with"). Everything else is a command: a
// typo, `help` or a flag in front would otherwise open the window (or hand off to the running
// instance and exit 0) and a script would read success for a command that never ran. The parser
// answers an unknown command with exit 1.
pub(crate) fn looks_like_cli(argv: &[String]) -> bool {
    match argv.first().map(String::as_str) {
        None | Some("") | Some("--minimized") | Some("--demo") | Some("--demo-off") => false,
        Some(a) if a.starts_with('-') => true,
        Some(a) => !a.contains(['\\', '/', ':', '.']),
    }
}

// How this launch's raw arguments read. A first word that is not valid Unicode can only be a file
// name, so it is a GUI start; a later one inside a command is refused instead of panicking.
#[derive(Debug, PartialEq)]
pub(crate) enum LaunchArgs {
    Gui,
    Cli(Vec<String>),
    BadArgument,
}

pub(crate) fn read_launch_args(raw: impl IntoIterator<Item = std::ffi::OsString>) -> LaunchArgs {
    let mut argv: Vec<String> = Vec::new();
    let mut non_unicode = false;
    for a in raw {
        match a.into_string() {
            Ok(s) => argv.push(s),
            Err(_) if argv.is_empty() => return LaunchArgs::Gui,
            Err(_) => non_unicode = true,
        }
    }
    if !looks_like_cli(&argv) {
        LaunchArgs::Gui
    } else if non_unicode {
        LaunchArgs::BadArgument
    } else {
        LaunchArgs::Cli(argv)
    }
}

// Called at the very top of run(), before anything Tauri-related exists.
// `Some(code)` means: exit with this code, no window was ever created.
// `None` means: this launch is an ordinary GUI start, carry on as before.
pub(crate) fn dispatch_from_launch_args() -> Option<i32> {
    let launch = read_launch_args(std::env::args_os().skip(1));
    if launch == LaunchArgs::Gui {
        return None;
    }
    #[cfg(windows)]
    attach_parent_console_if_needed();
    let argv = match launch {
        LaunchArgs::Cli(argv) => argv,
        _ => {
            errln(format_args!("an argument is not valid text"));
            return Some(1);
        }
    };
    let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));

    let rt = tokio::runtime::Builder::new_current_thread().enable_io().enable_time().build();
    if let Ok(rt) = &rt {
        if let Some(code) = rt.block_on(try_forward(&argv, &cwd)) {
            return Some(code);
        }
    }
    // No instance to hand a capture to: this process becomes the app itself, started like an
    // autostart (tray, no main window), and opens the region capture once it is up.
    if starts_app_for(&argv) {
        if let Err((code, line)) = check_cold_capture(&data_dir_headless()) {
            err(format_args!("{line}"));
            return Some(code);
        }
        let target = match edit_image_target(&argv, &cwd) {
            Ok(target) => target,
            Err((code, line)) => {
                errln(format_args!("{line}"));
                return Some(code);
            }
        };
        match target {
            Some(path) => {
                set_pending_edit_image(path.to_string_lossy().to_string());
                EDIT_IMAGE_LAUNCH.store(true, Ordering::SeqCst);
            }
            None => SCREENSHOT_LAUNCH.store(true, Ordering::SeqCst),
        }
        #[cfg(windows)]
        detach_parent_console();
        return None;
    }
    let forward_again = || rt.as_ref().ok().and_then(|rt| rt.block_on(try_forward(&argv, &cwd)));
    Some(run_standalone(&argv, &cwd, forward_again))
}

// Set when this launch is a `screenshot` command that found no running instance.
pub(super) static SCREENSHOT_LAUNCH: AtomicBool = AtomicBool::new(false);

pub(crate) fn launched_for_screenshot() -> bool {
    SCREENSHOT_LAUNCH.load(Ordering::SeqCst)
}

// Set when this launch is an `edit-image` command that found no running instance.
pub(super) static EDIT_IMAGE_LAUNCH: AtomicBool = AtomicBool::new(false);

// The image an `edit-image` call asked the main window to open, checked and absolute. The window
// takes it once (take_pending_edit_image): at boot for a cold start, on the event for a running app.
pub(super) static EDIT_IMAGE_PENDING: std::sync::Mutex<Option<String>> = std::sync::Mutex::new(None);

pub(crate) fn set_pending_edit_image(path: String) {
    *EDIT_IMAGE_PENDING.lock().unwrap_or_else(|e| e.into_inner()) = Some(path);
}

pub(crate) fn take_pending_edit_image_path() -> Option<String> {
    EDIT_IMAGE_PENDING.lock().unwrap_or_else(|e| e.into_inner()).take()
}

// A launch that keeps the main window away: the autostart flag, or a command that opens its
// own window (the capture, the image editor).
pub(crate) fn launch_stays_in_tray() -> bool {
    launched_for_screenshot() || EDIT_IMAGE_LAUNCH.load(Ordering::SeqCst) || has_minimized_flag(std::env::args_os())
}

// args_os, not args: an argument that is not valid Unicode (a file opened with the app) must not
// panic the start before any window exists.
pub(crate) fn has_minimized_flag(args: impl IntoIterator<Item = std::ffi::OsString>) -> bool {
    args.into_iter().any(|a| a == "--minimized")
}

// Whether a command line is one of the commands that need the app itself (`screenshot`,
// `edit-image`) and so start it when none runs. Help and malformed lines are answered as usual.
pub(crate) fn starts_app_for(argv: &[String]) -> bool {
    matches!(run_cmd_of(argv), Some(Cmd::Screenshot | Cmd::EditImage { .. }))
}

pub(super) fn run_cmd_of(argv: &[String]) -> Option<Cmd> {
    match parse(argv) {
        Ok(Parsed::Run(cmd)) => Some(cmd),
        _ => None,
    }
}

// The file an `edit-image` line names, resolved against the caller's directory; None for any
// other line.
pub(super) fn edit_image_target(argv: &[String], cwd: &Path) -> Result<Option<PathBuf>, (i32, String)> {
    match run_cmd_of(argv) {
        Some(Cmd::EditImage { path }) => check_image_arg(cwd, &path).map(Some),
        _ => Ok(None),
    }
}

pub(super) const EDIT_IMAGE_EXTS: &[&str] = &["png", "jpg", "jpeg", "bmp", "webp", "gif"];

// The checks `edit-image` makes before any window exists: a local path (a network spelling is
// never touched), a supported extension, an existing readable file. Err is the exit code and
// the single stderr line. Whether the bytes really are an image is the editor's call.
pub(crate) fn check_image_arg(cwd: &Path, raw: &str) -> Result<PathBuf, (i32, String)> {
    if crate::paths::is_foreign_network_path(raw, &[]) {
        return Err((4, format!("{raw}: network paths are not opened")));
    }
    let path = resolve_path_arg(cwd, raw).map_err(|e| (1, e))?;
    let ext = path.extension().and_then(|e| e.to_str()).map(str::to_ascii_lowercase).unwrap_or_default();
    if !EDIT_IMAGE_EXTS.contains(&ext.as_str()) {
        return Err((1, format!("{raw}: not a supported image (png, jpg, jpeg, bmp, webp, gif)")));
    }
    if !path.is_file() {
        return Err((2, format!("{raw}: no such file")));
    }
    if std::fs::File::open(&path).is_err() {
        return Err((2, format!("{raw}: the file cannot be read")));
    }
    Ok(path)
}

pub(super) fn capture_tools_refusal() -> (i32, String, String) {
    (4, String::new(), format!("refused: {}\n", crate::CAPTURE_TOOLS_OFF))
}

// Check just the settings row without migrating or opening the app on a refused cold launch.
pub(crate) fn check_cold_capture(dir: &Path) -> Result<(), (i32, String)> {
    let unreadable = || (3, "the capture tools setting could not be read\n".to_string());
    let path = dir.join("data.db");
    let settings = if path.try_exists().map_err(|_| unreadable())? {
        let conn = crate::open_db_readonly(&path).map_err(|_| unreadable())?;
        let (settings, _, failed) = crate::read_db_settings(&conn);
        if failed {
            return Err(unreadable());
        }
        settings
    } else {
        None
    };
    let settings = match settings {
        Some(settings) => settings,
        None => match crate::read_fallback(&dir.join("settings.json")) {
            crate::SealedRead::Loaded(settings) => settings,
            crate::SealedRead::Missing => crate::Settings::default(),
            crate::SealedRead::Unreadable => return Err(unreadable()),
        },
    };
    crate::require_capture_tools(&settings.ui_flags).map_err(|_| {
        let (code, _, line) = capture_tools_refusal();
        (code, line)
    })
}

// The answer to a capture request: exit 0 once the capture was opened, otherwise one stderr line.
pub(crate) fn screenshot_answer(opened: Result<(), String>) -> (i32, String, String) {
    match opened {
        Ok(()) => (0, String::new(), String::new()),
        Err(e) if e == crate::CAPTURE_TOOLS_OFF => capture_tools_refusal(),
        Err(e) => {
            let line = e.lines().next().unwrap_or("the capture could not start");
            (3, String::new(), format!("could not start the screenshot: {line}\n"))
        }
    }
}

// A windows_subsystem="windows" release build starts with no console, so a launch typed into
// an existing terminal would print nothing. Attaching to the caller's console makes the output
// show there. Each standard handle is judged on its own: a redirected one stays as it is.
pub(crate) fn handles_to_replace(present: [bool; 3]) -> [bool; 3] {
    present.map(|there| !there)
}

// One bit per handle (stdin, stdout, stderr) that points at the attached console.
#[cfg(windows)]
static CONSOLE_HANDLES: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(0);

#[cfg(windows)]
pub(super) fn attach_parent_console_if_needed() {
    use windows::Win32::Storage::FileSystem::{
        CreateFileW, FILE_GENERIC_READ, FILE_GENERIC_WRITE, FILE_SHARE_READ, FILE_SHARE_WRITE,
        OPEN_EXISTING,
    };
    use windows::Win32::System::Console::{
        AttachConsole, GetStdHandle, SetStdHandle, ATTACH_PARENT_PROCESS, STD_ERROR_HANDLE,
        STD_INPUT_HANDLE, STD_OUTPUT_HANDLE,
    };
    let ids = [STD_INPUT_HANDLE, STD_OUTPUT_HANDLE, STD_ERROR_HANDLE];
    unsafe {
        let had = ids.map(|id| GetStdHandle(id).ok().filter(|h| !h.is_invalid()));
        let replace = handles_to_replace(had.map(|h| h.is_some()));
        // Nothing missing (debug build, own console, everything redirected): leave it alone.
        if replace == [false; 3] {
            return;
        }
        // No parent console to attach to (Explorer, a shortcut, the Task Scheduler): stay silent.
        if AttachConsole(ATTACH_PARENT_PROCESS).is_err() {
            return;
        }
        let open = |name: &str| -> windows::core::Result<windows::Win32::Foundation::HANDLE> {
            let wide: Vec<u16> = crate::win_windows::to_wide_nul(name);
            CreateFileW(
                windows::core::PCWSTR(wide.as_ptr()),
                (FILE_GENERIC_READ | FILE_GENERIC_WRITE).0,
                FILE_SHARE_READ | FILE_SHARE_WRITE,
                None,
                OPEN_EXISTING,
                Default::default(),
                None,
            )
        };
        // Attaching may reset the handles: the ones that were there go back.
        for (id, handle) in ids.into_iter().zip(had) {
            if let Some(h) = handle {
                let _ = SetStdHandle(id, h);
            }
        }
        let console_in = replace[0].then(|| open("CONIN$").ok()).flatten();
        let console_out = (replace[1] || replace[2]).then(|| open("CONOUT$").ok()).flatten();
        let mut attached = 0u8;
        for (i, handle) in [console_in, console_out, console_out].into_iter().enumerate() {
            if let (true, Some(h)) = (replace[i], handle) {
                let _ = SetStdHandle(ids[i], h);
                attached |= 1 << i;
            }
        }
        CONSOLE_HANDLES.store(attached, Ordering::SeqCst);
    }
}

// A launch that stays on as the app lets go of the caller's console: still attached, a Ctrl+C
// at that prompt or closing the terminal would end it without its exit path.
#[cfg(windows)]
pub(super) fn detach_parent_console() {
    use windows::Win32::System::Console::{FreeConsole, SetStdHandle, STD_ERROR_HANDLE, STD_INPUT_HANDLE, STD_OUTPUT_HANDLE};
    let attached = CONSOLE_HANDLES.swap(0, Ordering::SeqCst);
    if attached == 0 {
        return;
    }
    unsafe {
        for (i, id) in [STD_INPUT_HANDLE, STD_OUTPUT_HANDLE, STD_ERROR_HANDLE].into_iter().enumerate() {
            if attached & (1 << i) != 0 {
                let _ = SetStdHandle(id, Default::default());
            }
        }
        let _ = FreeConsole();
    }
}
