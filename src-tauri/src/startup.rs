use super::*;

// Everything the app does once the runtime is up and before the first window shows: load the
// store, sweep leftovers, register the managed state and the periodic jobs. run() hands this
// to the builder.
pub(crate) fn setup(app: &mut tauri::App) -> Result<(), Box<dyn std::error::Error>> {
    let handle = app.handle().clone();
    // The Windows text size, read before the first page loads so it starts at the right size.
    start_text_scale_watch(&handle);
    // Before load_store: a sealing failure during the first read/resave should already be able to
    // reach a window, once one exists.
    {
        let h = handle.clone();
        *SEAL_NOTIFY.lock().unwrap_or_else(|e| e.into_inner()) =
            Some(Arc::new(move || {
                let _ = h.emit("store-unsealed", ());
            }));
    }
    sweep_stale_temp_files(); // crash/abnormal-exit leftovers from a previous run
    // Registered in the canonical dir (never the "datapath" redirect, which demo mode flips) so
    // the demo start arguments can tell a real second running instance (see
    // other_instance_running).
    register_running_instance(&default_data_dir(&handle));
    let mut store = load_store(&handle);
    // A picture-text wipe that failed to reach the database in an earlier run is repeated here.
    if heal_ocr_text_at_boot(&mut store) {
        write_ocr_wipe(&handle, &store, "start-up");
    }
    // A one-off pass over whatever the log already holds (see its own comment for why it cannot
    // just check today's account name).
    scrub_user_paths_from_crash_log();
    // The same for undecided and broken recordings. Db is not managed yet, so the referenced set
    // is read off the just-loaded `store`; the folder walk itself runs off the setup thread (the
    // recording folder may be a slow share). The read-only guard sits inside the sweep.
    {
        let plan = RecordingSweepPlan::of(&store).hold_back_if(SETTINGS_LOCKED.load(Ordering::Relaxed));
        let staging = data_dir(&handle).join("recordings");
        let rescue_to = recording_dir(&store.settings.ui_texts.get("recordingDir").cloned().unwrap_or_default());
        let h = handle.clone();
        let attached = orphan_referenced_set(&store);
        let unreadable = store.prompts_locked;
        STARTUP_SWEEP_RUNNING.store(true, Ordering::SeqCst);
        std::thread::spawn(move || {
            let (count, bytes) = sweep_stale_recordings(&h, &plan, recording_broken_grace());
            if count > 0 {
                append_crash_log(&format!("startup recording sweep: removed {count} file(s), {bytes} bytes"));
                *PENDING_SWEEP_NOTICE.lock().unwrap_or_else(|e| e.into_inner()) = Some((count, bytes));
            }
            STARTUP_SWEEP_RUNNING.store(false, Ordering::SeqCst);
            // After the flag: moving a take across drives can take long, and nothing waits on it.
            if !data_dir_write_blocked_quiet() {
                // Before the rescue, so a cut-off copy does not hold the take's name.
                let cut_off: u32 = [&staging, &rescue_to, &discard_trash_dir(&rescue_to)].iter().map(|d| remove_cut_off_copies(d)).sum();
                if cut_off > 0 {
                    append_crash_log(&format!("start-up: removed {cut_off} cut-off copy file(s)"));
                }
                // Saved editor work follows a moved take.
                let mut follow = |old: &Path, new: &Path| {
                    let conn = db_conn_write(&h).ok_or_else(|| "db unavailable".to_string())?;
                    crate::drafts::rebase_edit_state_file(&conn, old, new).map(|_| ())
                };
                let moved = settle_marked_takes(&staging, &rescue_to, &attached, unreadable, &mut follow);
                if moved > 0 {
                    append_crash_log(&format!("start-up: moved {moved} recording(s) kept at the last session end"));
                }
            }
        });
    }

    // The discard trash inside the capture staging folder (an older layout) joins the recording
    // folder's one. Off the setup thread: the recording folder may be a slow share.
    {
        let staging = data_dir(&handle).join("recordings");
        let root = recording_dir(&store.settings.ui_texts.get("recordingDir").cloned().unwrap_or_default());
        std::thread::spawn(move || {
            if !data_dir_write_blocked_quiet() {
                let n = migrate_staging_discards(&staging, &root);
                if n > 0 {
                    append_crash_log(&format!("moved {n} discarded recording(s) into the recording folder trash"));
                }
            }
        });
    }

    // One startup pass; the periodic job below keeps it up afterwards.
    sweep_clip_export_temp(clip_export_ttl());
    std::thread::spawn(|| {
        prune_poster_cache();
    });

    // pdfium copies an earlier version unpacked into the app and temp folders.
    std::thread::spawn(remove_old_pdfium_copies);
    std::thread::spawn(|| {
        if let Some(dir) = local_app_dir() {
            remove_cut_off_tool_files(&dir);
        }
    });

    // Hash the old data-folder download off the setup thread before moving it into use.
    {
        let h = handle.clone();
        std::thread::spawn(move || {
            let exe_dir = std::env::current_exe().ok().and_then(|e| e.parent().map(Path::to_path_buf));
            migrate_old_ffmpeg(&data_dir(&h), exe_dir.as_deref(), local_app_dir().as_deref());
        });
    }

    // A data wipe whose repack ran out of time is finished here, off the setup thread.
    {
        let h = handle.clone();
        std::thread::spawn(move || finish_pending_scrub(&h));
    }

    let saved_geom = store.settings.window;
    let autostart = store.settings.autostart;
    let start_min = store.settings.start_minimized;

    mirror_minimize_to_tray(&store.settings);
    crate::whisper_keep::sync_from(&store.settings);
    crate::whisper_move::remember(&store.settings);
    app.manage(Mutex::new(store));
    app.manage(SnipState(Mutex::new(Vec::new())));
    app.manage(SnipPreview(Arc::new(Mutex::new(None))));
    app.manage(SnipModeState(Mutex::new(SnipMode::Capture)));
    app.manage(HotkeyTargets(Mutex::new(Vec::new())));
    app.manage(FolderExpand(Mutex::new(HashMap::new())));
    app.manage(HiddenFloats(Mutex::new(std::collections::HashSet::new())));
    app.manage(ParkedFloats(Mutex::new(HashMap::new())));
    app.manage(DragHint(Mutex::new((0, None)))); // live merge highlight
    app.manage(VarPrompt::new()); // standalone fill-in window
    app.manage(media_manager::ManagerHandoff::default()); // what the media manager hands to the main window
    app.manage(VideoEditorPending::new()); // video editor's pending target path
    app.manage(SyncWriteQueue(Mutex::new(SyncWriteState::default())));
    app.manage(VoiceState(Mutex::new(None), std::sync::atomic::AtomicBool::new(false), std::sync::atomic::AtomicBool::new(false))); // live dictation session
    app.manage(RecordingState(Mutex::new(None))); // live screen-recording session
    app.manage(camera::CameraState(Mutex::new(None))); // live camera-recording session

    // Auto-paste: start tracking the last external foreground window.
    #[cfg(windows)]
    autopaste::install_hook();

    // The message-only window is harmless to run unconditionally: on_clipboard_update checks the
    // clipWatcher opt-in on every event, and the auto-advance session needs this window
    // regardless of that flag.
    #[cfg(windows)]
    clipwatch::start(handle.clone());

    // Prompt-folders-as-Markdown: harmless to call unconditionally at setup. If the feature is
    // off the loop checks once and ends instead of ticking forever; set_ui_flag starts a fresh
    // one when it is switched back on.
    start_sync_poll(handle.clone());

    // One shared poll instead of every window running its own; see start_missing_files_poll.
    start_missing_files_poll(handle.clone());

    // Take a backup whenever the newest one is older than the interval: after a short delay
    // (long enough for the window and store to settle), then on every tick while the app runs. Settings are re-read each round, so switching
    // auto-backup off or changing the interval applies without a restart. Off the UI thread so it
    // never delays the first paint.
    {
        let h = handle.clone();
        scheduler::register_periodic(
            "auto-backup",
            Duration::from_secs(BACKUP_START_DELAY_SECS),
            Duration::from_secs(BACKUP_CHECK_SECS),
            move || auto_backup_tick(&h),
        );
    }

    // Keeps our own data-folder lock fresh while this process owns it; a no-op while read-only
    // (see refresh_data_dir_lock/acquire_data_dir_lock).
    {
        let h = handle.clone();
        scheduler::register_periodic(
            "data-dir-lock",
            Duration::from_secs(DATA_DIR_LOCK_REFRESH_SECS),
            Duration::from_secs(DATA_DIR_LOCK_REFRESH_SECS),
            move || match refresh_data_dir_lock(&data_dir(&h)) {
                LockTick::Takeover => reload_after_takeover(&h),
                LockTick::Changed => {
                    let _ = h.emit("data-dir-lock-changed", ());
                }
                LockTick::Unchanged => {}
            },
        );
    }

    // Self-heal a rec-bar window that exists but ended up invisible while its recording is still
    // running; see rec_bar_heal_tick.
    {
        let h = handle.clone();
        scheduler::register_periodic(
            "rec-bar-heal",
            Duration::from_secs(5),
            Duration::from_secs(5),
            move || rec_bar_heal_tick(&h),
        );
    }

    // Answers a second, command-line launch of this same exe: see cli.rs.
    cli::install_server(&handle);

    // A startup-only sweep would leave a crashed recording's leftover for however long the app
    // stays open. First delay = one full interval since the startup sweep above; each round
    // re-times itself off the fixed REC_SWEEP_EVERY_MIN interval.
    {
        let h = handle.clone();
        scheduler::register_periodic("recording-sweep", recording_sweep_interval(), recording_sweep_interval(), move || {
            sweep_recordings_and_notify(&h);
            scheduler::retime("recording-sweep", recording_sweep_interval());
        });
    }

    // Remembered unfinished-edit rows for a file that is gone or old enough to age out (see
    // sweep_edit_state_tick). A daily tick is plenty: unlike stale recording files these cost a
    // few bytes each.
    {
        let h = handle.clone();
        scheduler::register_periodic("edit-state-sweep", Duration::from_secs(60), Duration::from_secs(86400), move || {
            sweep_edit_state_tick(&h);
        });
    }

    // Re-arm the app hotkey plus every prompt accelerator. Each registration is a round trip to
    // the main thread, so this runs on a worker and the first paint never waits for it.
    {
        let h = handle.clone();
        std::thread::spawn(move || {
            rearm_hotkeys(&h);
        });
    }

    // The search index of a large library takes about a second to build. It starts once the first
    // paint has had its share of the cores.
    {
        let h = handle.clone();
        std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(1500));
            crate::search_index::warm_up(&h);
        });
    }

    // The once-per-run check of the speech model file happens here, in the background, so the
    // first dictation click does not read the whole file.
    #[cfg(feature = "whisper")]
    crate::whisper_preload::reschedule(&handle, crate::whisper_prehash::START_DELAY);

    // Launched by autostart with --minimized: stay in the tray.
    let start_hidden = cli::launch_stays_in_tray();

    // Capture exclusion is re-read fresh from Db state inside build_main_window itself.
    let built = build_main_window(&handle);
    if let Err(e) = &built {
        append_crash_log(&format!("startup: could not build the main window: {e}"));
    }
    if let Ok(main) = built {
        let geom = resolve_geometry(&main, saved_geom);
        let _ = main.set_size(tauri::LogicalSize::new(geom.width, geom.height));
        if start_hidden {
            park_hidden_main(&handle, &main, &geom);
        } else {
            let _ = main.set_position(PhysicalPosition::new(geom.x, geom.y));
        }
        // No maximize here: the window is still hidden, and a hidden window shown later comes
        // back at its normal size. show_main_window maximizes it once it is visible.
        // A pill/folder left fully off-screen by an unplugged monitor is parked on the main screen by
        // sync_float_windows() below (via open_floating/open_folder_window), keeping its real
        // position and screen id so it returns once that screen is back.
        // Always-on-top and the window background are applied inside build_main_window, so a rebuilt
        // window arrives dressed the same way.
        // The frontend reveals the window (show_main_window) once the first layout pass is done, so
        // there is no visible text re-sizing. Safety net: show after 1.5s even if it never calls.
        if !start_hidden {
            let h = handle.clone();
            std::thread::spawn(move || {
                std::thread::sleep(std::time::Duration::from_millis(1500));
                // Through the one show path: it checks the visibility (showing on
                // uncertainty too), the tray-start rule and the focus, and puts the
                // saved maximized state back after the show.
                media_files::show_main_window(h.clone());
            });
        }
        if let Some(state) = handle.try_state::<Db>() {
            state.lock().unwrap_or_else(|e| e.into_inner()).settings.window = Some(geom);
        }
        // Event wiring (Moved/Resized/ThemeChanged/CloseRequested/Destroyed) already happened inside
        // build_main_window, the single place that builds and wires the main window, at startup
        // and again for one rebuilt after the process outlived it.
    }

    // System tray: left-click or "Open" restores; "Quit" exits for real.
    let lang = {
        let state: State<Db> = app.state();
        let pref = state
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .settings
            .language
            .clone();
        resolve_lang(&pref)
    };
    let (open_label, quit_label) = tray_labels(lang);
    let show_item = MenuItem::with_id(app, "show", open_label, true, None::<&str>)?;
    let quit_item = MenuItem::with_id(app, "quit", quit_label, true, None::<&str>)?;
    let tray_menu = Menu::with_items(app, &[&show_item, &quit_item])?;
    let mut tray = TrayIconBuilder::with_id("tray")
        .tooltip(brand::DISPLAY_NAME)
        .menu(&tray_menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| handle_tray_menu_id(app, event.id.as_ref()))
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                show_main(tray.app_handle());
            } else if let TrayIconEvent::Click {
                button: MouseButton::Right,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                // This handler runs on the event-loop thread, so it takes no lock: the store can be held for a
                // long time by a backup or an index run, and waiting for it here froze every window. A worker
                // reads the flag and builds the plan; the warm menu window is then moved and filled on the
                // main thread (building a webview window from inside this handler never returns).
                // The native popup owns the click while trayCustomMenu is off (apply_tray_menu detaches its
                // menu while it is on).
                let app2 = tray.app_handle().clone();
                tauri::async_runtime::spawn(async move {
                    let prep = tauri::async_runtime::spawn_blocking({
                        let app3 = app2.clone();
                        move || tray_open_prep(&app3)
                    })
                    .await
                    .ok()
                    .flatten();
                    let Some((plan, excluded)) = prep else { return };
                    let app3 = app2.clone();
                    let _ = app2.run_on_main_thread(move || open_tray_window(&app3, plan, excluded));
                });
            }
        });
    if let Some(icon) = app.default_window_icon() {
        tray = tray.icon(icon.clone());
    }
    tray.build(app)?;
    apply_tray_menu(&handle); // Adds the quick-copy sections if they are on

    // Refresh the autostart registration (also follows the exe when it moved) and drop the
    // address-scheme entry an earlier version registered. Another copy's entry is never touched.
    let demo = data_dir_is_demo(&handle, &data_dir(&handle));
    if reconcile_windows_state(autostart, start_min, demo) == BootAutostart::TurnSettingOff {
        // Task Manager disabled the entry: the switch follows it. The Run value stays so
        // the entry can be enabled there again.
        if let Some(state) = handle.try_state::<Db>() {
            let mut store = lock(&state);
            store.settings.autostart = false;
            save_settings(&handle, &store.settings);
        }
    }
    // A read-only instance never writes into the folder another machine owns.
    if !DATA_DIR_READONLY.load(Ordering::Relaxed) {
        // A quit or crash mid-pack leaves raw copies and folders without a snapshot.
        cleanup_incomplete_backups(&backups_dir(&handle), Duration::from_secs(60), backup_owner_id(&data_dir(&handle)).as_deref());
        remove_stale_staged_restores(&data_dir(&handle), Duration::from_secs(60));
        // The command line may still be packing one onto a slow drive.
        remove_stale_staged_backups(&data_dir(&handle), Duration::from_secs(3600));
        // Temp files of an interrupted atomic write, in the data folder and in the markdown sync
        // folder (which other computers would otherwise get).
        sweep_atomic_temps(&data_dir(&handle), Duration::from_secs(3600));
        if let Some(state) = handle.try_state::<Db>() {
            let sync_dir = sync_dir_path(&handle, &lock(&state).settings);
            sweep_atomic_temps(&sync_dir, Duration::from_secs(3600));
        }
        // Staged exports a killed run left in the user's folders.
        let journal = data_dir(&handle).join("export-staging.txt");
        sweep_stale_exports(&journal, &local_host_name(), pid_is_alive);
        let _ = EXPORT_JOURNAL.set(journal);
    }

    // One place decides which pills and which folders belong on screen.
    sync_float_windows(&handle);

    // Shortly after launch (off the startup hot path): the `screenshot` launch opens its capture and
    // the custom tray menu window is built ahead. The snip overlay is not built here: measured on
    // the lab VM, building it at start made the first capture only about 25 ms faster (roughly
    // 420 ms to 395 ms, mostly the screen grab itself) for about 110 MB of working set and one more
    // renderer held all session, so open_snip builds it on the first capture instead.
    let h_pw = handle.clone();
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(std::time::Duration::from_millis(600)).await;
        // Started by the `screenshot` command with nothing running: open the region capture the way the
        // screenshot button does.
        if cli::launched_for_screenshot() {
            let h = h_pw.clone();
            tauri::async_runtime::spawn(async move {
                if let Err(e) = snip::open_snip(h.clone(), h.state(), h.state()).await {
                    append_crash_log(&format!("screenshot launch: could not open the capture: {e}"));
                }
            });
        }
        // Same for the tray menu window, so the first right-click opens at once.
        let custom_tray = tauri::async_runtime::spawn_blocking({
            let h = h_pw.clone();
            move || h.try_state::<Db>().map(|s| tray_custom_menu_on(&lock(&s).settings)).unwrap_or(false)
        })
        .await
        .unwrap_or(false);
        if custom_tray {
            let h = h_pw.clone();
            let _ = h_pw.run_on_main_thread(move || prewarm_tray_window(&h));
        }
    });

    // Update check: right after launch, then once a day (if enabled).
    {
        let h2 = handle.clone();
        scheduler::register_periodic(
            "update-check",
            Duration::from_secs(UPDATE_CHECK_FIRST_DELAY_SECS),
            UPDATE_CHECK_INTERVAL,
            move || update_check_tick(&h2),
        );
    }

    // Lands the collected rotation-pointer and usage-counter writes once copying has been quiet
    // for SETTINGS_QUIET_MS. A round with nothing owed costs one uncontended mutex.
    {
        let h = handle.clone();
        scheduler::register_periodic(
            "settings-flush",
            Duration::from_millis(SETTINGS_FLUSH_TICK_MS),
            Duration::from_millis(SETTINGS_FLUSH_TICK_MS),
            move || settings_flush_tick(&h),
        );
    }

    // Prompt or trash rows the database refused (a scanner or sync client holding the file) are
    // tried again while the app runs, so a lock that goes away does not leave them owed until quit.
    {
        let h = handle.clone();
        scheduler::register_periodic(
            "prompt-save-retry",
            Duration::from_secs(PENDING_SAVE_RETRY_SECS),
            Duration::from_secs(PENDING_SAVE_RETRY_SECS),
            move || { retry_pending_prompt_data(&h, Duration::from_millis(500)); },
        );
    }

    // Sweep the temp dir now and then, not only at launch: an instance left running for days would
    // otherwise never collect what a crashed sibling dropped after it started.
    scheduler::register_periodic(
        "temp-sweep",
        Duration::from_secs(STALE_TEMP_SWEEP_SECS),
        Duration::from_secs(STALE_TEMP_SWEEP_SECS),
        sweep_stale_temp_files,
    );

    // The clip-export sweep runs on its own, finer-grained cadence.
    {
        scheduler::register_periodic(
            "clip-export-sweep",
            Duration::from_secs(CLIP_EXPORT_SWEEP_SECS),
            Duration::from_secs(CLIP_EXPORT_SWEEP_SECS),
            move || { sweep_clip_export_temp(clip_export_ttl()); },
        );
    }

    // Queued from a thread, so it runs on the main thread only after setup has returned: from then
    // on a second launch's ping is answered by the main thread itself.
    {
        let h = handle.clone();
        std::thread::spawn(move || {
            let _ = h.run_on_main_thread(cli::mark_started);
        });
    }

    // OCR language-pack "updatable" watcher: delayed, silent when there is nothing to do, never
    // run at window build.
    #[cfg(windows)]
    {
        start_lang_update_watcher(handle.clone(), ocr::CapKind::Ocr);
        start_lang_update_watcher(handle, ocr::CapKind::Speech);
    }
    Ok(())
}
