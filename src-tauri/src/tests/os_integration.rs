use super::*;

// The checks below compare multi-line source text; a checkout with Windows line endings
// must read the same as one with Unix endings.
macro_rules! source {
    ($path:literal) => {
        include_str!($path).replace("\r\n", "\n")
    };
}

#[test]
fn the_main_window_may_start_a_resize_drag() {
    let caps = source!("../../capabilities/default.json");
    assert!(caps.contains("\"core:window:allow-start-resize-dragging\""));
}

#[test]
fn the_system_locale_is_a_non_empty_language_tag() {
    let tag = crate::model::system_locale();
    assert!(!tag.is_empty(), "no locale name came back");
    assert!(tag.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_'), "odd locale tag: {tag}");
    assert!(tag.chars().next().is_some_and(|c| c.is_ascii_alphabetic()));
}

#[test]
fn the_first_entry_of_a_multi_string_buffer_is_the_display_language() {
    let enc = |s: &str| s.encode_utf16().collect::<Vec<u16>>();
    // "en-US\0de-DE\0\0" as GetUserPreferredUILanguages fills it.
    let mut buf = enc("en-US");
    buf.push(0);
    buf.extend(enc("de-DE"));
    buf.extend([0, 0]);
    assert_eq!(crate::model::first_multi_sz(&buf), "en-US");
    // A single entry, a buffer with no terminator and an empty list.
    assert_eq!(crate::model::first_multi_sz(&enc("fr-FR\0\0")), "fr-FR");
    assert_eq!(crate::model::first_multi_sz(&enc("ja-JP")), "ja-JP");
    assert_eq!(crate::model::first_multi_sz(&[0, 0]), "");
    assert_eq!(crate::model::first_multi_sz(&[]), "");
}

#[test]
fn start_minimized_never_repoints_another_copys_autostart_entry() {
    assert!(start_minimized_rewrites_entry(true, RegistryOwner::ThisExe));
    assert!(start_minimized_rewrites_entry(true, RegistryOwner::Gone));
    assert!(start_minimized_rewrites_entry(true, RegistryOwner::Missing));
    assert!(!start_minimized_rewrites_entry(true, RegistryOwner::OtherExe));
    assert!(!start_minimized_rewrites_entry(false, RegistryOwner::ThisExe));
}

// The Run key itself can be missing (stripped profile); reading, removing and restoring
// the entry must then see "nothing there" instead of an error.
#[test]
fn a_missing_run_key_reads_as_no_entry() {
    use std::io::{Error, ErrorKind};
    assert_eq!(not_found_as_none(Err::<u8, _>(Error::from(ErrorKind::NotFound))), Ok(None));
    assert_eq!(not_found_as_none(Ok::<u8, Error>(7)), Ok(Some(7)));
    let denied = not_found_as_none(Err::<u8, _>(Error::from(ErrorKind::PermissionDenied)));
    assert!(denied.is_err(), "a real failure must still surface");
}

#[test]
fn session_messages_only_stop_a_recording_when_the_session_really_ends() {
    use sessionend::{session_action, SessionAction};
    const QUERY: u32 = 0x0011;
    const END: u32 = 0x0016;
    assert_eq!(session_action(QUERY, 0), SessionAction::FlushOnly);
    assert_eq!(session_action(QUERY, 1), SessionAction::FlushOnly);
    assert_eq!(session_action(END, 1), SessionAction::StopAndFlush);
    assert_eq!(session_action(END, 0), SessionAction::None);
    assert_eq!(session_action(0x0001, 1), SessionAction::None);
}

// A Windows session end parks the window thread inside the session-end handler, and every
// window step of the stop (the hotkey rearm included) waits for that thread. The take has to be
// saved before any of them or it is saved only once the process is already being ended.
#[cfg(windows)]
#[test]
fn a_session_end_stop_saves_the_take_before_any_window_work() {
    use crate::{stop_plan, StopMode, StopStep};
    for dialog in [false, true] {
        let plan = stop_plan(StopMode::SessionEnd, dialog);
        assert_eq!(plan.first(), Some(&StopStep::SaveTake), "the save comes first: {plan:?}");
        assert_eq!(plan.iter().filter(|s| **s == StopStep::SaveTake).count(), 1, "{plan:?}");
        assert!(!plan.contains(&StopStep::ShowResult), "no result dialog at a session end: {plan:?}");
        let save = plan.iter().position(|s| *s == StopStep::SaveTake).unwrap();
        for window in [StopStep::HideOutline, StopStep::RestoreWindows, StopStep::Rearm, StopStep::TrayMenu, StopStep::EmitState, StopStep::Sweep] {
            let at = plan.iter().position(|s| *s == window).unwrap_or_else(|| panic!("{window:?} missing: {plan:?}"));
            assert!(save < at, "{window:?} must come after the save: {plan:?}");
        }
        // The key overlay's slow stop never delays the save.
        let keylog = plan.iter().position(|s| *s == StopStep::StopKeylog).unwrap_or_else(|| panic!("StopKeylog missing: {plan:?}"));
        assert!(save < keylog, "the key overlay stops after the save: {plan:?}");
        // The parked window thread is let go before the first step that needs it, or every such
        // stop would sit out the whole wait and the exit would lose the flushes behind it.
        let closed = plan.iter().position(|s| *s == StopStep::TakeClosed).unwrap_or_else(|| panic!("TakeClosed missing: {plan:?}"));
        let window = plan.iter().position(|s| *s == StopStep::HideOutline).unwrap();
        assert!(keylog < closed && closed < window, "the signal sits between the files and the window work: {plan:?}");
    }
}

#[cfg(windows)]
#[test]
fn a_normal_stop_keeps_its_order_and_hands_the_take_to_the_result_dialog() {
    use crate::{stop_plan, StopMode, StopStep::*};
    assert_eq!(stop_plan(StopMode::Normal, true), vec![StopKeylog, HideOutline, RestoreWindows, Rearm, TrayMenu, EmitState, Sweep, ShowResult]);
    assert_eq!(stop_plan(StopMode::Normal, false), vec![StopKeylog, HideOutline, RestoreWindows, Rearm, TrayMenu, EmitState, Sweep, SaveTake]);
}

// The wiring around the plan: the handler uses the session-end stop, and the stop runs its
// post-stop work only through the plan (a stray direct call would bring back the old order).
#[cfg(windows)]
#[test]
fn the_session_end_handler_and_the_stop_run_through_the_plan() {
    let handler = source!("../sessionend.rs");
    assert!(handler.contains("stop_recording_for_session_end("), "the handler must use the session-end stop");
    assert!(!handler.contains("stop_recording_now("), "the plain stop would bring back the window work first");
    let rec = source!("../rec_cmds.rs");
    let body = &rec[rec.find("fn stop_recording_with(").unwrap()..rec.find("pub(crate) type InterimCrops").unwrap()];
    assert!(body.contains("stop_plan("));
    assert_eq!(body.matches("rearm_hotkeys(").count(), 1, "the rearm runs as the plan's step only");
    assert_eq!(body.matches("save_take_on_quit(").count(), 1, "the save runs as the plan's step only");
    assert_eq!(body.matches("maybe_stop_and_write(").count(), 1, "the key overlay stops as the plan's step only");
}

// "Finish and continue" holds the session out of the state with only the start claim set, so a
// session end asks for both and retries its stop until the next part is published. That only
// works when a publishing command drops the claim before any call that waits for the window
// thread, which the session end keeps waiting.
#[cfg(windows)]
#[test]
fn a_session_end_during_a_restart_waits_for_the_next_part() {
    let handler = source!("../sessionend.rs");
    assert!(handler.contains("REC_STARTING.load("), "a take between two parts still counts as open");
    assert!(handler.contains("stop_until_settled("), "one refused stop must not lose the take");
    assert_eq!(handler.matches("take_open(").count(), 3, "defined once, asked by the stop and the block reason");

    let rec = source!("../rec_cmds.rs");
    let dropped_between = |text: &str, after: &str, before: &str| {
        let from = text.find(after).unwrap_or_else(|| panic!("missing {after}"));
        let tail = &text[from..];
        let drop = tail.find("drop(_rec_starting_guard);").unwrap_or_else(|| panic!("no drop after {after}"));
        assert!(drop < tail.find(before).unwrap_or_else(|| panic!("missing {before}")), "{after} .. {before}");
    };
    let start = rec.split("pub(crate) async fn start_recording(").nth(1).unwrap().split("\n}\n").next().unwrap();
    dropped_between(start, "= Some(session);", "rearm_hotkeys(");
    let next = rec.split("pub(crate) async fn finish_and_continue_recording(").nth(1).unwrap().split("\n}\n").next().unwrap();
    dropped_between(next, "= Some(*new_session);", "apply_tray_menu(");
    dropped_between(next, "ContinueOutcome::StoppedInstead(err) => {", "hide_rec_outline(");
}

// A normal stop keeps the start claim over its window work, which needs the window thread: a
// log-off in that moment must not make the window thread wait for it.
#[cfg(windows)]
#[test]
fn a_stop_with_its_file_closed_is_no_open_take_for_the_session_end() {
    use crate::sessionend::take_still_open;
    assert!(take_still_open(true, false, false), "a running take is open");
    assert!(take_still_open(false, true, false), "a claim without a closed file: between two parts, or mid-flush");
    assert!(!take_still_open(false, true, true), "the file is closed, only window work is left");
    assert!(!take_still_open(false, false, false));
    assert!(take_still_open(true, true, true), "a published session wins over a stale mark");
}

// A process ended mid-flush must still leave the take behind a keep marker, so the markers are
// written before the encoder is closed (a source-order check: the stop itself needs a live
// recording; what is pure, the paths and the marker write, has its own tests).
#[cfg(windows)]
#[test]
fn a_session_end_stop_marks_the_take_before_the_encoder_closes() {
    let rec = source!("../rec_cmds.rs");
    let body = &rec[rec.find("fn stop_recording_with(").unwrap()..rec.find("pub(crate) type InterimCrops").unwrap()];
    let mark = body.find("mark_takes_for_keep(").expect("the stop marks the take");
    let stop = body.find("recording::stop(").unwrap();
    assert!(mark < stop, "the keep marker comes before the encoder flush");
    let guard = body[..mark].rfind("StopMode::SessionEnd").expect("only a session end marks");
    assert!(guard < mark);
}

// Windows shows this on the shutdown screen while the take is closed: every language has its own
// text, none empty or dash-bearing.
#[test]
fn the_shutdown_block_reason_exists_in_every_language() {
    use crate::model::{shutdown_block_reason, LANG_CODES};
    let en = shutdown_block_reason("en");
    assert!(!en.is_empty());
    for lang in LANG_CODES.iter().filter(|l| **l != "en") {
        let text = shutdown_block_reason(lang);
        assert!(!text.is_empty() && text != en, "{lang} needs its own text");
        assert!(!text.contains('\u{2013}') && !text.contains('\u{2014}'), "{lang}");
    }
}

// Structural fix, no red unit test: counting real window listings needs a live desktop.
#[test]
fn a_window_click_lists_the_windows_once() {
    let src = source!("../capture.rs");
    let body = &src[src.find("pub(crate) async fn capture_window(").unwrap()..src.find("pub(crate) struct WindowProbe").unwrap()];
    assert_eq!(body.matches("list_windows()").count(), 0, "capture_window must go through probe_window");
    let missing = crate::capture::probe_window(u32::MAX, true);
    assert!(missing.app_name.is_none() && missing.direct.is_none() && missing.rect.is_none());
}

#[test]
fn a_failed_key_sidecar_write_is_an_error_without_the_path() {
    let root = std::env::temp_dir().join(format!("ps-keyside-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let out = root.join("missing").join("rec-1.mp4");
    let err = crate::keylog::try_write_sidecar(&out, &Default::default()).unwrap_err();
    assert!(err.starts_with("write failed"), "{err}");
    assert!(!err.contains("missing"), "the reason must not carry the path: {err}");
    std::fs::create_dir_all(root.join("ok")).unwrap();
    assert!(crate::keylog::try_write_sidecar(&root.join("ok").join("rec-1.mp4"), &Default::default()).is_ok());
    let _ = std::fs::remove_dir_all(&root);
}

// A window closed maximized came back at its normal size: the start set the normal bounds on the
// still hidden window, whose resize event cleared the remembered flag, and the maximize done
// while hidden was lost on the show. Geometry is now only tracked for a visible window and the
// maximize waits for the show.
#[test]
fn maximized_main_window_is_restored_after_the_show() {
    let startup = source!("../startup.rs");
    let setup = &startup[startup.find("build_main_window(&handle)").expect("startup build")..];
    let setup = &setup[..setup.find("start_hidden").unwrap_or(setup.len()).min(1500)];
    assert!(!setup.contains(".maximize()"), "no maximize on the hidden window at start");
    let mw = source!("../main_window.rs");
    for ev in ["WindowEvent::Moved(p) => {", "WindowEvent::Resized(s) => {"] {
        let at = mw.find(ev).expect("geometry handler");
        assert!(mw[at..at + 160].contains("main_is_visible("), "{ev} ignores a hidden window");
    }
    let show = &mw[mw.find("pub(crate) fn show_main(").unwrap()..];
    let show = &show[..show.find("\n}\n").unwrap()];
    assert!(show.find("win.show()").unwrap() < show.find(".maximize()").unwrap(), "maximize after the show");
    let mf = source!("../media_files.rs");
    let reveal = &mf[mf.find("pub(crate) fn show_main_window(").unwrap()..];
    let reveal = &reveal[..reveal.find("\n}\n").unwrap()];
    let shown = reveal.find("w.show()").unwrap();
    assert!(shown < reveal.find("w.maximize()").expect("first reveal maximizes"));
    assert!(reveal.find(".maximized)").unwrap() < shown, "the flag is read before the show resets it");
    assert!(show.find("g.maximized").unwrap() < show.find("win.show()").unwrap(), "same in show_main");
}

#[test]
fn a_main_window_hidden_at_start_is_parked_and_put_back_before_a_direct_show() {
    let startup = source!("../startup.rs");
    let setup = &startup[startup.find("let geom = resolve_geometry(&main, saved_geom);").expect("startup geometry")..];
    let setup = &setup[..600];
    assert!(setup.find("if start_hidden {").unwrap() < setup.find("park_hidden_main(&handle, &main, &geom)").unwrap());
    let snip = source!("../snip.rs");
    let reveal = &snip[snip.find("pub(crate) fn reveal_main_for_result(").unwrap()..];
    let reveal = &reveal[..reveal.find("\n}\n").unwrap()];
    assert!(reveal.find("unpark_main(app, &win)").unwrap() < reveal.find("win.show()").unwrap());
}

#[test]
fn a_key_sidecar_overwrite_goes_through_the_atomic_helper_and_leaves_no_temp_file() {
    let root = std::env::temp_dir().join(format!("ps-keyside-atomic-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).unwrap();
    let out = root.join("rec-1.mp4");
    for _ in 0..2 {
        crate::keylog::try_write_sidecar(&out, &Default::default()).unwrap();
    }
    let names: Vec<String> = std::fs::read_dir(&root).unwrap().flatten().map(|e| e.file_name().to_string_lossy().to_string()).collect();
    assert_eq!(names.len(), 1, "only the sidecar remains: {names:?}");
    let src = source!("../keylog.rs");
    let body = &src[src.find("pub(crate) fn try_write_sidecar").unwrap()..];
    let body = &body[..body.find("\n}\n").unwrap()];
    assert!(body.contains("write_bytes_atomic_strict") && !body.contains("fs::write("));
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn the_pointer_the_screenshot_save_as_and_the_cli_export_are_written_atomically() {
    let snip = source!("../snip_data_move.rs");
    let save = source!("../snip_save.rs");
    let mv = &snip[snip.find("fn move_store_dir").unwrap()..];
    let mv = &mv[..mv.find("\n}\n").unwrap()];
    assert!(mv.contains("write_bytes_atomic(&pointer_dir.join(\"datapath\")") && !mv.contains("fs::write(pointer_dir"));
    let sa = &save[save.find("fn save_screenshot_as").unwrap()..];
    let sa = &sa[..sa.find("\n}\n").unwrap()];
    assert!(sa.contains("write_bytes_atomic(&p, &out_bytes)") && !sa.contains("fs::write(&p"));
    let cli = source!("../cli_commands.rs");
    let ex = &cli[cli.find("fn cmd_export_file").unwrap()..];
    let ex = &ex[..ex.find("\n}\n").unwrap()];
    assert!(ex.contains("write_bytes_atomic(&out_path") && !ex.contains("fs::write(&out_path"));
}

#[test]
fn a_forwarded_cli_command_runs_on_a_blocking_worker_and_backup_create_releases_the_lock() {
    let src = source!("../cli_callers.rs");
    let live = &src[src.find("async fn run_in_process_inner").unwrap()..];
    let tail = &live[live.find("// The store lock, the command and its save").unwrap()..];
    let lock_at = tail.find("lock(&state)").unwrap();
    assert!(tail[..lock_at].contains("spawn_blocking"), "the store lock is taken inside the blocking worker");
    let bk = &tail[tail.find("Cmd::BackupCreate").unwrap()..];
    let bk = &bk[..bk.find("exec_persisted").unwrap()];
    assert!(bk.contains("flush_settings") && bk.contains("backup_released"));
    assert!(!bk.contains("do_backup_at"));
}

#[test]
fn the_double_click_time_stays_within_what_windows_offers() {
    assert_eq!(autopaste::clamp_double_click_ms(0), 400, "a failed call falls back");
    assert_eq!(autopaste::clamp_double_click_ms(500), 500);
    assert_eq!(autopaste::clamp_double_click_ms(50), 200);
    assert_eq!(autopaste::clamp_double_click_ms(60_000), 900);
    let live = autopaste::double_click_time();
    assert!((200..=900).contains(&live), "the live system value {live}");
}

// A bare "cmd" is looked up in the exe's own folder before System32, so a portable copy run from
// a folder with a planted cmd.exe would run that file. System tools are started by full path.
#[cfg(windows)]
#[test]
fn system_tools_are_started_from_the_system_folder() {
    let cmd = webview2::system_exe("cmd.exe");
    assert!(cmd.is_absolute() && cmd.is_file(), "got {cmd:?}");
    assert!(cmd.parent().unwrap().to_string_lossy().to_lowercase().ends_with("system32"));
    let src = source!("../webview2.rs");
    assert!(!src.contains("Command::new(\"cmd\")"), "the fallback page opens through the system cmd.exe");
}

#[cfg(windows)]
#[test]
fn powershell_and_explorer_resolve_to_their_system_paths() {
    let ps = webview2::powershell_exe();
    assert!(ps.is_absolute() && ps.is_file(), "got {ps:?}");
    assert!(ps.to_string_lossy().to_lowercase().ends_with(r"system32\windowspowershell\v1.0\powershell.exe"));
    let ex = webview2::windows_dir_exe("explorer.exe");
    assert!(ex.is_absolute() && ex.is_file(), "got {ex:?}");
    assert!(ex.parent().unwrap().to_string_lossy().to_lowercase().ends_with("windows"));
}

// Gate: no production source starts a program by a bare literal name (cmd, explorer,
// powershell.exe ...), which Windows resolves in the exe's own folder first. Tools come from the
// system path helpers; ffmpeg/ffprobe and the app's own exe are passed as variables.
#[test]
fn no_source_starts_a_windows_tool_by_a_bare_name() {
    fn walk(dir: &std::path::Path, out: &mut Vec<std::path::PathBuf>) {
        for e in std::fs::read_dir(dir).unwrap().flatten() {
            let p = e.path();
            if p.is_dir() {
                if p.file_name().is_some_and(|n| n != "tests") {
                    walk(&p, out);
                }
            } else if p.extension().is_some_and(|x| x == "rs") {
                out.push(p);
            }
        }
    }
    let mut files = Vec::new();
    walk(&std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src"), &mut files);
    assert!(files.len() > 50);
    let mut bad = Vec::new();
    for f in files {
        let name = f.file_name().unwrap().to_string_lossy().to_string();
        let text = std::fs::read_to_string(&f).unwrap();
        let compact: String = text.split_whitespace().collect();
        if compact.contains("Command::new(\"") {
            bad.push(name.clone());
        }
        // ShellExecuteW takes its program as an HSTRING literal; a bare "*.exe" there is resolved
        // against the current directory first, and runas would elevate whatever sits there.
        if compact
            .split("HSTRING::from(\"")
            .skip(1)
            .any(|rest| rest.split('"').next().is_some_and(|lit| lit.to_lowercase().ends_with(".exe")))
        {
            bad.push(name);
        }
    }
    assert!(bad.is_empty(), "bare program name in: {bad:?}");
}

#[test]
fn the_startup_safety_net_restores_the_maximize() {
    let startup = source!("../startup.rs");
    let from = startup.find("Safety net: show after 1.5s").expect("the safety net comment is there");
    let rest = &startup[from..];
    let net = &rest[..rest.find("handle.try_state::<Db>()").expect("the next statement follows the net")];
    assert!(net.contains("show_main_window("), "the safety net shows the window through show_main_window");
    assert!(!net.contains(".show()"), "a bare show would skip the saved maximized state");
}
