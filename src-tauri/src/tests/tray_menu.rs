use super::*;
use super::tray_pills_common::*;

#[test]
fn tray_settings_default_to_both_sections() {
    let cfg = tray_cfg(&Settings::default());
    assert!(cfg.recent, "the recent section ships on");
    assert!(cfg.favs, "the favourites section ships on");
    assert_eq!(cfg.recent_n, 5);
    assert_eq!(cfg.fav_n, 10);

    // Both features off = a menu with no dynamic entries at all.
    let mut s = Settings::default();
    s.ui_flags.insert("trayRecent".into(), false);
    s.ui_flags.insert("trayFavs".into(), false);
    let off = tray_cfg(&s);
    assert!(!off.recent && !off.favs);
    let prompts = vec![tray_prompt("a", "A", true)];
    let mut used = HashMap::new();
    used.insert("a".to_string(), 10u64);
    assert!(tray_plan(&prompts, &used, &off).is_empty());
}

#[test]
fn tray_counts_are_clamped_to_the_slider_range() {
    let mut s = Settings::default();
    s.ui_values.insert("trayRecentN".into(), 999.0);
    s.ui_values.insert("trayFavN".into(), 0.0);
    let cfg = tray_cfg(&s);
    assert_eq!(cfg.recent_n, 10);
    assert_eq!(cfg.fav_n, 1);
}

#[test]
fn tray_search_defaults_on() {
    let s = Settings::default();
    assert!(tray_search_on(&s), "the filter row ships on");

    let mut off = Settings::default();
    off.ui_flags.insert("traySearch".into(), false);
    assert!(!tray_search_on(&off));
}

#[test]
fn launcher_prefill_is_capped_at_200_characters() {
    let long: String = "x".repeat(250);
    assert_eq!(launcher_prefill_text(&long).chars().count(), 200);
    assert_eq!(launcher_prefill_text(""), "");
    assert_eq!(launcher_prefill_text("ab"), "ab");
}

#[test]
fn zoom_min_size_grows_with_zoom_and_shrinks_back() {
    let big_screen = (10_000, 10_000);
    assert_eq!(zoom_min_size(1.0, big_screen), (680, 460));
    assert_eq!(zoom_min_size(2.5, big_screen), (1700, 1150));
    assert_eq!(zoom_min_size(0.75, big_screen), (510, 345));
}

#[test]
fn zoom_min_size_never_exceeds_the_monitor() {
    let small_screen = (1000, 800);
    assert_eq!(zoom_min_size(3.0, small_screen), (1000, 800));
}

#[test]
fn zoom_fit_stops_at_what_the_screen_holds() {
    assert_eq!(zoom_fit(3.0, (1920, 1040)), 1040.0 / 460.0);
    assert_eq!(zoom_fit(3.0, (10_000, 10_000)), 3.0);
    assert_eq!(zoom_fit(0.5, (1920, 1040)), 0.75);
    // The area is below the window minimum: the 100 % floor wins.
    assert_eq!(zoom_fit(1.5, (600, 400)), 1.0);
    assert_eq!(zoom_fit(1.5, (800, 500)), 500.0 / 460.0);
}

#[test]
fn tray_recent_is_newest_first_and_capped() {
    let prompts = vec![
        tray_prompt("p1", "One", false),
        tray_prompt("p2", "Two", false),
        tray_prompt("p3", "Three", false),
        tray_prompt("p4", "Never copied", false),
    ];
    let used: HashMap<String, u64> = [("p1", 100u64), ("p2", 300), ("p3", 200)]
        .into_iter()
        .map(|(k, v)| (k.to_string(), v))
        .collect();
    let cfg = tray_all_on(2, 10);
    let recent = tray_part(&tray_plan(&prompts, &used, &cfg), TraySection::Recent);
    assert_eq!(tray_names(&recent), vec!["Two", "Three"], "newest first, cut at trayRecentN");
    // A prompt that was never copied has no entry in last_used and stays out.
    let all = tray_part(&tray_plan(&prompts, &used, &tray_all_on(10, 10)), TraySection::Recent);
    assert_eq!(all.len(), 3);
    assert!(all.iter().all(|e| e.id != tray_item_id("p4")));
}

#[test]
fn tray_recent_breaks_ties_by_name() {
    let prompts = vec![tray_prompt("p1", "Beta", false), tray_prompt("p2", "Alpha", false)];
    let used: HashMap<String, u64> =
        [("p1", 50u64), ("p2", 50)].into_iter().map(|(k, v)| (k.to_string(), v)).collect();
    let recent = tray_part(&tray_plan(&prompts, &used, &tray_all_on(10, 10)), TraySection::Recent);
    assert_eq!(tray_names(&recent), vec!["Alpha", "Beta"]);
}

#[test]
fn tray_favorites_are_alphabetical_and_capped() {
    let prompts = vec![
        tray_prompt("p1", "zebra", true),
        tray_prompt("p2", "Apple", true),
        tray_prompt("p3", "Middle", true),
        tray_prompt("p4", "Not starred", false),
    ];
    let favs =
        tray_part(&tray_plan(&prompts, &HashMap::new(), &tray_all_on(5, 2)), TraySection::Favorites);
    assert_eq!(tray_names(&favs), vec!["Apple", "Middle"]);
    let all =
        tray_part(&tray_plan(&prompts, &HashMap::new(), &tray_all_on(5, 10)), TraySection::Favorites);
    assert_eq!(all.len(), 3, "only starred prompts");
    assert_eq!(all[2].id, tray_item_id("p1"), "case-insensitive sort puts zebra last");
}

#[test]
fn the_pinned_section_is_drawn_first_and_never_repeated_below() {
    let prompts = vec![
        tray_prompt("p1", "Starred", true),
        tray_prompt("p2", "Plain", false),
        tray_prompt("p3", "Older", false),
    ];
    let used: HashMap<String, u64> = [("p1", 300u64), ("p2", 200), ("p3", 100)]
        .into_iter()
        .map(|(k, v)| (k.to_string(), v))
        .collect();
    let plan = tray_plan(&prompts, &used, &tray_all_on(2, 10));
    assert_eq!(
        plan.iter().map(|(s, _)| *s).collect::<Vec<_>>(),
        vec![TraySection::Favorites, TraySection::Recent],
        "pinned favourites sit above the churning recents"
    );
    assert_eq!(tray_names(&plan[0].1), vec!["Starred"]);
    // p1 is the most recent too, but it is already pinned: the recents skip it and
    // backfill with the next unlisted prompt instead of showing a duplicate.
    assert_eq!(tray_names(&plan[1].1), vec!["Plain", "Older"]);
}

#[test]
fn a_tray_entry_carries_the_media_kind_its_icon_is_drawn_from() {
    let mut plain = tray_prompt("p1", "Plain", false);
    plain.file_path = String::new();
    plain.icon_path = String::new();
    plain.image = String::new();
    plain.color = String::new();
    assert_eq!(tray_kind(&plain), TrayKind::Text);

    let mut decorated = plain.clone();
    decorated.image = "data:image/png;base64,AAA".into();
    decorated.show_image = false;
    decorated.copy_image = false;
    assert_eq!(tray_kind(&decorated), TrayKind::Text, "a decorated text prompt still copies text");

    let mut shown = decorated.clone();
    shown.show_image = true;
    assert_eq!(tray_kind(&shown), TrayKind::Image);
    let mut copied = decorated.clone();
    copied.copy_image = true;
    assert_eq!(tray_kind(&copied), TrayKind::Image);

    let mut gif = shown.clone();
    gif.icon_path = "C:/clip.gif".into();
    assert_eq!(tray_kind(&gif), TrayKind::Media, "a gif/video icon outranks a still");

    let mut doc = gif.clone();
    doc.file_path = "C:/report.pdf".into();
    assert_eq!(tray_kind(&doc), TrayKind::File, "an attachment is what the click delivers");

    // The plan carries kind and colour through, so the menu never re-reads the store.
    let mut coloured = doc.clone();
    coloured.color = "#123456".into();
    let plan = tray_plan(&[coloured], &HashMap::new(), &tray_all_on(5, 5));
    assert!(plan.is_empty(), "not starred, never used");
    let mut starred = doc.clone();
    starred.favorite = true;
    starred.color = "#123456".into();
    let plan = tray_plan(&[starred], &HashMap::new(), &tray_all_on(5, 5));
    assert_eq!(plan[0].1[0].kind, TrayKind::File);
    assert_eq!(plan[0].1[0].color, "#123456");
}

#[test]
fn tray_custom_menu_defaults_on_and_the_flag_turns_it_off() {
    let mut settings = Settings::default();
    assert!(tray_custom_menu_on(&settings), "ships on until a user turns it off");
    settings.ui_flags.insert(TRAY_CUSTOM_MENU_KEY.to_string(), false);
    assert!(!tray_custom_menu_on(&settings));
    settings.ui_flags.insert(TRAY_CUSTOM_MENU_KEY.to_string(), true);
    assert!(tray_custom_menu_on(&settings), "explicitly re-enabling it must also work");
}

// The right-click on the tray icon prepares its plan from ONE store reference, off
// the event-loop thread. No red exists for the old shape: the old code took the lock
// twice on the main thread, and a hang needs a second thread holding the store, which
// a unit test cannot stage deterministically. This pins the new contract instead.
#[test]
fn tray_open_prep_skips_while_the_custom_window_is_off_and_carries_the_plan_when_on() {
    let mut store = Store { prompts: Vec::new(), trash: Vec::new(), settings: Settings::default(), prompts_locked: false, search_index: Default::default(), written: Default::default() };
    store.settings.ui_flags.insert(ALLOW_SCREENSHOT_KEY.to_string(), true);
    let (plan, excluded) = tray_open_prep_from_store(&store, None).expect("custom window ships on");
    assert!(!excluded, "a window that may be captured is not excluded");
    assert!(!plan.show_label.is_empty() && !plan.quit_label.is_empty());
    assert!(plan.rec_entries.is_empty(), "no recording running, no recording rows");
    let (with_rec, _) = tray_open_prep_from_store(&store, Some(RecPhase::Paused)).unwrap();
    assert_eq!(with_rec.rec_entries.len(), 2, "stop + pause rows while a recording runs");
    store.settings.ui_flags.insert(ALLOW_SCREENSHOT_KEY.to_string(), false);
    assert!(tray_open_prep_from_store(&store, None).unwrap().1, "default keeps the window out of captures");
    store.settings.ui_flags.insert(TRAY_CUSTOM_MENU_KEY.to_string(), false);
    assert!(tray_open_prep_from_store(&store, None).is_none(), "native popup owns the click");
}

// The menu window is built once and reused: a right-click only moves and refills the
// warm window. Building a WebView2 window per click took up to seconds and made the
// menu feel hung. No red exists as a unit test (window creation needs a running app),
// so this pins the shape: the open path builds only when no window exists, and the page
// reveals the window itself after drawing.
#[test]
fn tray_menu_window_is_reused_and_revealed_by_its_page() {
    let src = production_sources();
    let a = src.find("pub(crate) fn open_tray_window").expect("open_tray_window");
    let b = a + src[a..].find("
}
").expect("end of open_tray_window");
    let body = &src[a..b];
    assert!(!body.contains("WebviewWindowBuilder"), "open_tray_window must not build a window itself");
    assert!(!body.contains(".close()"), "the warm window must not be closed on open");
    let get = body.find("get_webview_window(TRAY_WIN_LABEL)").expect("reuses the existing window");
    let build = body.find("build_tray_window(app)").expect("builds only as fallback");
    assert!(get < build);
    // A hidden WebView2 is throttled: the open wakes it off-screen at full size, and
    // only the reveal moves it into place.
    let wake = body.find("set_bounds_phys(&win, tray_wake_rect(rect, &monitor_scales(app)))").expect("wakes the window off-screen");
    let show = body.find("win.show()").expect("shows the window to wake it");
    assert!(wake < show, "the window must be off-screen before it is shown");
    let r = tray_wake_rect(Rect { x: 100.0, y: 200.0, w: 240.0, h: 300.0 }, &[]);
    assert!(r.x <= -30000.0 && r.y <= -30000.0 && r.w == 240.0 && r.h == 300.0);
    let c = src.find("pub(crate) fn tray_window_close").expect("tray_window_close");
    let d = c + src[c..].find("
}
").expect("end of tray_window_close");
    assert!(!src[c..d].contains(".close()"), "closing the menu only hides the warm window");
    let e = src.find("fn hide_tray_window").expect("hide_tray_window");
    let hide = &src[e..e + src[e..].find("\n}\n").expect("end of hide_tray_window")];
    let newer = hide.find("TRAY_WIN_PENDING").expect("a late close leaves a newer open alone");
    assert!(newer < hide.find("win.hide()").expect("hides the window"));
    let js = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../ui/tray.js")).expect("ui/tray.js");
    assert!(js.contains("listen(\"tray-open\"") && js.contains("invoke(\"tray_window_reveal\")"));
}

// A hidden menu window that is handed the keyboard passes it on to the main window on screen.
#[test]
fn a_hidden_tray_menu_gives_the_keyboard_to_the_main_window() {
    assert!(hidden_menu_yields(false, true));
    assert!(!hidden_menu_yields(true, true), "an open menu keeps it");
    assert!(!hidden_menu_yields(false, false), "nothing to give it to");
}

#[test]
fn the_tray_menu_wakes_off_screen_at_the_scale_of_the_monitor_it_opens_on() {
    let mons = mixed_dpi_monitors();
    let menu = Rect { x: 2300.0, y: 1100.0, w: 240.0, h: 280.0 };
    let r = tray_wake_rect(menu, &mons);
    assert_eq!((r.w, r.h), (240.0, 280.0), "the wake keeps the final size");
    assert!(mons.iter().all(|(m, _)| !m.overlaps(&r)), "never visible on any monitor: {r:?}");
    assert!(r.x > -30000.0, "beside its own monitor, not at the far spot that belongs to the 150 % screen");
    assert_eq!(r.y, 1442.0, "right below the 100 % main screen");
    // On a 150 % screen the spot lies beside that screen.
    let left = tray_wake_rect(Rect { x: -1000.0, y: 1500.0, w: 360.0, h: 420.0 }, &mons);
    assert!(mons.iter().all(|(m, _)| !m.overlaps(&left)));
    assert_eq!(left.y, 1876.0);
}

#[test]
fn a_main_window_kept_hidden_at_start_waits_beside_its_monitor_not_on_it() {
    // A 150 % screen on the far left, the 100 % main screen, one to the right and a small strip.
    let mons = vec![
        (Rect { x: -3840.0, y: -286.0, w: 2560.0, h: 1440.0 }, 1.5),
        (Rect { x: 0.0, y: 0.0, w: 2560.0, h: 1440.0 }, 1.0),
        (Rect { x: 2560.0, y: -286.0, w: 2560.0, h: 1440.0 }, 1.0),
        (Rect { x: 3563.0, y: -766.0, w: 1920.0, h: 480.0 }, 1.0),
    ];
    // Saved on the 150 % screen: physical position, logical size.
    let geom = WindowGeom { x: -2647, y: 199, width: 843, height: 503, maximized: false };
    let saved = Rect { x: -2647.0, y: 199.0, w: 1264.5, h: 754.5 };
    assert!(mons[0].0.overlaps(&saved), "the saved place itself is on screen");
    let r = parked_main_rect(&geom, &mons);
    assert!(mons.iter().all(|(m, _)| !m.overlaps(&r)), "never on any monitor: {r:?}");
    assert_eq!((r.x, r.y), (-2647.0, 1156.0), "right below the 150 % screen it belongs to");
    assert_eq!((r.w, r.h), (1264.5, 754.5), "the size at that screen's scale");
}

#[test]
fn the_tray_menu_falls_back_to_the_far_spot_when_no_side_is_free() {
    // A single monitor ringed by others at another scale on every side.
    let mid = Rect { x: 0.0, y: 0.0, w: 1000.0, h: 1000.0 };
    let mons = vec![
        (mid, 1.0),
        (Rect { x: -3000.0, y: 1000.0, w: 7000.0, h: 1000.0 }, 2.0),
        (Rect { x: -3000.0, y: -1000.0, w: 7000.0, h: 1000.0 }, 2.0),
        (Rect { x: 1000.0, y: 0.0, w: 1000.0, h: 1000.0 }, 2.0),
        (Rect { x: -1000.0, y: 0.0, w: 1000.0, h: 1000.0 }, 2.0),
    ];
    let r = tray_wake_rect(Rect { x: 400.0, y: 400.0, w: 240.0, h: 280.0 }, &mons);
    assert!(r.x <= -30000.0 && r.y <= -30000.0);
    // A menu outside every known monitor keeps the far spot too.
    let off = tray_wake_rect(Rect { x: 9000.0, y: 9000.0, w: 240.0, h: 280.0 }, &mons);
    assert!(off.x <= -30000.0);
}

#[test]
fn tray_pending_plan_is_handed_out_once() {
    let plan = TrayWinPlan { rec_entries: Vec::new(), sections: Vec::new(), show_label: "Show".into(), quit_label: "Quit".into(), search_on: false, search_ph: String::new() };
    *TRAY_WIN_PENDING.lock().unwrap() = Some(plan);
    assert_eq!(tray_window_plan().map(|p| p.show_label), Some("Show".to_string()));
    assert!(tray_window_plan().is_none(), "a second take for the same open gets nothing");
}

#[test]
fn tray_kind_str_round_trips_every_kind_to_a_distinct_lowercase_word() {
    let all = [
        (TrayKind::Text, "text"),
        (TrayKind::Image, "image"),
        (TrayKind::Media, "media"),
        (TrayKind::File, "file"),
    ];
    for (kind, word) in all {
        assert_eq!(tray_kind_str(kind), word);
    }
}

#[test]
fn tray_window_height_accounts_for_every_row_header_and_separator() {
    let entry = |id: &str| TrayWinEntry { id: id.into(), label: id.into(), kind: "text".into(), color: String::new() };
    // No sections at all: just the two terminal rows with the separator between
    // them, plus the card's own padding.
    let empty = TrayWinPlan { rec_entries: Vec::new(), sections: Vec::new(), show_label: "Show".into(), quit_label: "Quit".into(), search_on: false, search_ph: String::new() };
    assert_eq!(tray_window_logical_height(&empty, 1.0), TRAY_WIN_CHROME + 2.0 * TRAY_WIN_ROW_H + TRAY_WIN_SEP_H);

    // One section, two entries: its own header, both rows, and the one separator
    // that always follows a section (matching push_tray_section's native shape).
    let one_section = TrayWinPlan {
        rec_entries: Vec::new(),
        sections: vec![TrayWinSection { title: "Favorites".into(), entries: vec![entry("a"), entry("b")] }],
        show_label: "Show".into(),
        quit_label: "Quit".into(),
        search_on: false,
        search_ph: String::new(),
    };
    let want_one = TRAY_WIN_CHROME + 2.0 * TRAY_WIN_ROW_H + TRAY_WIN_SEP_H + TRAY_WIN_HEAD_H + 2.0 * TRAY_WIN_ROW_H + TRAY_WIN_SEP_H;
    assert_eq!(tray_window_logical_height(&one_section, 1.0), want_one);

    // Two sections must each add their own header, rows and separator: never
    // shared, since the native menu (push_tray_section) never shares one either.
    let two_sections = TrayWinPlan {
        rec_entries: Vec::new(),
        sections: vec![
            TrayWinSection { title: "Favorites".into(), entries: vec![entry("a")] },
            TrayWinSection { title: "Recent".into(), entries: vec![entry("b"), entry("c"), entry("d")] },
        ],
        show_label: "Show".into(),
        quit_label: "Quit".into(),
        search_on: false,
        search_ph: String::new(),
    };
    let want_two = TRAY_WIN_CHROME
        + 2.0 * TRAY_WIN_ROW_H + TRAY_WIN_SEP_H // show + quit and the line between them
        + (TRAY_WIN_HEAD_H + 1.0 * TRAY_WIN_ROW_H + TRAY_WIN_SEP_H) // 1-entry section
        + (TRAY_WIN_HEAD_H + 3.0 * TRAY_WIN_ROW_H + TRAY_WIN_SEP_H); // 3-entry section
    assert_eq!(tray_window_logical_height(&two_sections, 1.0), want_two);
}

#[test]
fn tray_window_height_adds_one_row_for_search_when_on() {
    // search_on toggles ONE extra row (the filter field), on top of whatever
    // sections/rec_entries already contribute: proven here against the
    // otherwise-identical plan so a future change to the row math cannot
    // silently forget the search row.
    let base = TrayWinPlan {
        rec_entries: Vec::new(),
        sections: vec![TrayWinSection { title: "Favorites".into(), entries: vec![TrayWinEntry { id: "a".into(), label: "a".into(), kind: "text".into(), color: String::new() }] }],
        show_label: "Show".into(),
        quit_label: "Quit".into(),
        search_on: false,
        search_ph: String::new(),
    };
    let with_search = TrayWinPlan { search_on: true, ..base.clone() };
    assert_eq!(
        tray_window_logical_height(&with_search, 1.0) - tray_window_logical_height(&base, 1.0),
        TRAY_WIN_ROW_H,
        "turning the search row on must add exactly one row of height, no more"
    );
}

#[test]
fn tray_window_capped_height_never_exceeds_the_work_area() {
    let entry = |id: &str| TrayWinEntry { id: id.into(), label: id.into(), kind: "text".into(), color: String::new() };
    // Max entries in both sections (the supported ceiling): uncapped this is
    // ~742 logical px, comfortably past a 1366x768 @150% work area.
    let full = TrayWinPlan {
        rec_entries: Vec::new(),
        sections: vec![
            TrayWinSection { title: "Favorites".into(), entries: (0..10).map(|i| entry(&i.to_string())).collect() },
            TrayWinSection { title: "Recent".into(), entries: (0..10).map(|i| entry(&i.to_string())).collect() },
        ],
        show_label: "Show".into(),
        quit_label: "Quit".into(),
        search_on: false,
        search_ph: String::new(),
    };
    let dpi = 1.5;
    let uncapped = tray_window_logical_height(&full, 1.0) * dpi;
    let small_work_h = 680.0 * dpi; // a real reported 1366x768@150% work-area height
    let h = tray_window_capped_height(&full, small_work_h, dpi, 1.0);
    assert!(uncapped > small_work_h, "the fixture must actually be taller than the work area, or this test proves nothing");
    assert!(h <= small_work_h, "the window must never be sized past the work area it opens in: got {h}, work area {small_work_h}");
    assert!(h > 0.0, "must still leave a usable window, not collapse to nothing");

    // A tall enough monitor must not clip content that would otherwise fit.
    let roomy = tray_window_capped_height(&full, 2000.0, dpi, 1.0);
    assert_eq!(roomy, uncapped, "plenty of room must not shrink the window below its real content height");
}

#[test]
fn a_menu_icon_is_a_full_opaque_16x16_chip() {
    // Opaque everywhere is not cosmetic: the Win32 icon->bitmap path only builds a
    // correct mask when it is, so a transparent pixel would show up as a stripe.
    for kind in [TrayKind::Text, TrayKind::Image, TrayKind::Media, TrayKind::File] {
        let px = tray_icon_pixels(kind, "");
        assert_eq!(px.len(), (TRAY_ICON_PX * TRAY_ICON_PX * 4) as usize);
        assert!(px.as_chunks::<4>().0.iter().all(|p| p[3] == 255), "{kind:?} has a transparent pixel");
    }
    // Each media kind is visibly a different chip.
    let mut seen: Vec<Vec<u8>> = Vec::new();
    for kind in [TrayKind::Text, TrayKind::Image, TrayKind::Media, TrayKind::File] {
        let px = tray_icon_pixels(kind, "");
        assert!(!seen.contains(&px), "{kind:?} draws the same chip as another kind");
        seen.push(px);
    }
    // The prompt's own colour wins over the kind tint, and the glyph flips to stay
    // readable on it: dark ink on a near-white chip, light ink on a near-black one.
    let white = tray_icon_pixels(TrayKind::Text, "#FFFFFF");
    let black = tray_icon_pixels(TrayKind::Text, "#000000");
    let ink = |px: &[u8], x: usize, y: usize| px[(y * 16 + x) * 4];
    assert_eq!(ink(&white, 5, 4), 24, "dark glyph on a light chip");
    assert_eq!(ink(&black, 5, 4), 255, "light glyph on a dark chip");
    // The same crossover as the web tray and the tiles: the ink with the higher contrast wins.
    for light in ["#f59e0b", "#eab308", "#22c55e"] {
        assert_eq!(ink(&tray_icon_pixels(TrayKind::Text, light), 5, 4), 24, "dark glyph on {light}");
    }
    for dark in ["#64748b", "#7c3aed", "#1e3a8a"] {
        assert_eq!(ink(&tray_icon_pixels(TrayKind::Text, dark), 5, 4), 255, "light glyph on {dark}");
    }
    // A junk colour must not blank the icon; it falls back to the kind tint.
    assert_eq!(tray_icon_pixels(TrayKind::Text, "not a colour"), tray_icon_pixels(TrayKind::Text, ""));
}

#[test]
fn tray_labels_are_cut_by_character_not_by_byte() {
    // Every char is 3 bytes: a byte cut would split one and panic.
    let cjk = "字".repeat(80);
    let cut = tray_label(&cjk, TRAY_LABEL_MAX);
    assert_eq!(cut.chars().count(), TRAY_LABEL_MAX);
    assert!(cut.ends_with('…'));
    for name in ["Привет мир ".repeat(20), "नमस्ते दुनिया ".repeat(20), "🙂🙃".repeat(60)] {
        let out = tray_label(&name, TRAY_LABEL_MAX);
        assert!(out.chars().count() <= TRAY_LABEL_MAX, "{out:?} is too long");
        assert!(!out.is_empty());
    }
    // Short names pass through untouched.
    assert_eq!(tray_label("Mail", TRAY_LABEL_MAX), "Mail");
    // Control characters collapse into single spaces, the name never spans lines.
    assert_eq!(tray_label("a\nb\tc\u{7}d", TRAY_LABEL_MAX), "a b c d");
    // A Win32 menu reads a lone & as a mnemonic marker.
    assert_eq!(tray_label("R&D", TRAY_LABEL_MAX), "R&&D");
    // A nameless prompt still gets something clickable.
    assert!(!tray_label("   ", TRAY_LABEL_MAX).is_empty());
    // An over-long name is cut back to the last word break near the cap, so the
    // entry ends on a whole word instead of mid-word.
    let cut = tray_label("Summarise this article into five concise bullet points", TRAY_LABEL_MAX);
    assert_eq!(cut, "Summarise this article into five…");
    // A single very long word has no usable break and is still cut hard.
    let word = tray_label(&"x".repeat(60), TRAY_LABEL_MAX);
    assert_eq!(word.chars().count(), TRAY_LABEL_MAX);
}

#[test]
fn tray_label_respects_a_custom_max() {
    // A single long word has no word break to back up to, so it is cut to
    // exactly whatever max is passed in: not the TRAY_LABEL_MAX const.
    let word = "x".repeat(60);
    assert_eq!(tray_label(&word, 20).chars().count(), 20);
    assert_eq!(tray_label(&word, 80).chars().count(), 60); // fits under 80, untouched
}

#[test]
fn ink_prefs_default_on_with_a_fixed_threshold() {
    let s = Settings::default();
    let prefs = ink_prefs_of(&s);
    assert!(prefs.auto, "the automatic ink rule ships on");
    assert_eq!(prefs.threshold, 25.0);

    let mut off = Settings::default();
    off.ui_flags.insert("autoInk".into(), false);
    assert!(!ink_prefs_of(&off).auto);

    assert!(prefs.animations, "animations ship on");
    off.ui_flags.insert("animations".into(), false);
    assert!(!ink_prefs_of(&off).animations);

    // A value an older store still carries has no effect.
    let mut stale = Settings::default();
    stale.ui_values.insert("inkThreshold".into(), 90.0);
    assert_eq!(ink_prefs_of(&stale).threshold, INK_THRESHOLD_PCT);
}

#[test]
fn ink_halo_default_on_with_a_clamped_strength() {
    let s = Settings::default();
    let prefs = ink_prefs_of(&s);
    assert!(prefs.halo, "the ink halo ships on");
    assert_eq!(prefs.halo_strength, 75.0);

    let mut off = Settings::default();
    off.ui_flags.insert("inkHalo".into(), false);
    assert!(!ink_prefs_of(&off).halo);

    let mut clamped_hi = Settings::default();
    clamped_hi.ui_values.insert("inkHaloStrength".into(), 999.0);
    assert_eq!(ink_prefs_of(&clamped_hi).halo_strength, 100.0);

    let mut clamped_lo = Settings::default();
    clamped_lo.ui_values.insert("inkHaloStrength".into(), 0.0);
    assert_eq!(ink_prefs_of(&clamped_lo).halo_strength, 10.0);
}

#[test]
fn tray_menu_ids_round_trip_and_reject_junk() {
    assert_eq!(tray_copy_target(&tray_item_id("abc123")), Some("abc123"));
    // A prompt id is opaque, so the parser must not stop at the first separator.
    assert_eq!(tray_copy_target(&tray_item_id("a:b:c")), Some("a:b:c"));
    for bad in ["show", "quit", "", "psc", "psc:", "PSC:x", "copy:x", ":x", "tray-head-recent"] {
        assert_eq!(tray_copy_target(bad), None, "accepted a bad menu id: {bad:?}");
    }
}

#[test]
fn tray_rec_entries_follow_both_flags() {
    let mut s = Settings::default();
    assert!(tray_rec_entries_on(&s), "on by default");
    s.ui_flags.insert("recTrayEntries".into(), false);
    assert!(!tray_rec_entries_on(&s));
    s.ui_flags.insert("recTrayEntries".into(), true);
    s.ui_flags.insert("screenRecord".into(), false);
    assert!(!tray_rec_entries_on(&s), "recording switched off hides the rows too");
}

#[test]
fn custom_tray_menu_needs_no_native_rebuild_unless_one_is_installed() {
    assert!(!tray_rebuild_due(true, true, false), "custom window is built fresh on open");
    assert!(tray_rebuild_due(true, false, true), "an installed native popup must still be detached");
    assert!(tray_rebuild_due(false, true, false));
    assert!(tray_rebuild_due(false, false, true));
    assert!(!tray_rebuild_due(false, false, false));
}

#[test]
fn the_custom_tray_window_shows_an_ampersand_once() {
    assert_eq!(tray_plain_label(&tray_label("A & B", TRAY_LABEL_MAX)), "A & B");
    assert_eq!(tray_plain_label(&tray_label("a && b", TRAY_LABEL_MAX)), "a && b");
}

#[test]
fn reopen_step_builds_only_when_the_label_is_free_and_waits_for_a_closing_window() {
    assert_eq!(reopen_step(false, false), ReopenStep::Build);
    assert_eq!(reopen_step(false, true), ReopenStep::Build);
    assert_eq!(reopen_step(true, false), ReopenStep::Keep);
    assert_eq!(reopen_step(true, true), ReopenStep::WaitThenSync);
}

// The tray menu's inputs come from a snapshot taken under a try-lock (or, on a busy store, on a
// worker): the custom window needs no plan, the native menu does.
#[test]
fn the_tray_inputs_skip_the_plan_for_the_custom_window() {
    let mut prompts = sample_prompts();
    prompts[0].favorite = true;
    let mut store = Store { prompts, trash: Vec::new(), settings: Settings::default(), prompts_locked: false, search_index: Default::default(), written: Default::default() };
    store.settings.ui_flags.insert(TRAY_CUSTOM_MENU_KEY.to_string(), true);
    let (_, plan, custom, _) = tray_inputs(&store);
    assert!(custom && plan.is_empty());
    store.settings.ui_flags.insert(TRAY_CUSTOM_MENU_KEY.to_string(), false);
    let (_, plan, custom, _) = tray_inputs(&store);
    assert!(!custom && !plan.is_empty(), "the native menu is built from a plan");
}

// The Portuguese UI is Brazilian, so the tooltip uses the same wording (not "A gravar").
#[test]
fn the_portuguese_recording_tooltip_is_brazilian() {
    assert_eq!(tray_recording_label("pt"), "Gravando…");
    assert_eq!(tray_recording_label("xx"), "Recording…");
}

#[test]
fn the_tray_window_grows_with_the_windows_text_size() {
    let entry = |id: &str| TrayWinEntry { id: id.into(), label: id.into(), kind: "text".into(), color: String::new() };
    let plan = TrayWinPlan {
        rec_entries: Vec::new(),
        sections: vec![TrayWinSection { title: "Favorites".into(), entries: (0..3).map(|i| entry(&i.to_string())).collect() }],
        show_label: "Show".into(),
        quit_label: "Quit".into(),
        search_on: true,
        search_ph: String::new(),
    };
    // 150 % text: every row, the header and the filter row are 1.5 times as tall, the card padding
    // and the separators are not (one section: head + 3 rows, a search row, show and quit rows).
    let rows = 2.0 + 3.0 + 1.0;
    let want = TRAY_WIN_CHROME + 2.0 * TRAY_WIN_SEP_H + 1.5 * (rows * TRAY_WIN_ROW_H + TRAY_WIN_HEAD_H);
    assert!((tray_window_logical_height(&plan, 1.5) - want).abs() < 1e-9);
    assert!(tray_window_logical_height(&plan, 2.25) > tray_window_logical_height(&plan, 1.5));
    // Wider with the text too, but never past the work area.
    assert_eq!(tray_window_width(1920.0, 1.0, 1.0), TRAY_WIN_W);
    assert_eq!(tray_window_width(1920.0, 1.0, 1.5), TRAY_WIN_W * 1.5);
    assert!(tray_window_width(300.0, 1.0, 2.25) <= 292.0);
    assert!(tray_window_width(100.0, 1.0, 2.25) >= TRAY_WIN_W, "a tiny work area still keeps the base width");
}

// A crate under "A AND B" ships both licenses, and a "(X OR Y) AND Z" one ships Z whatever it chose for X or Y.
#[test]
fn the_generated_license_list_carries_every_part_of_an_and_license() {
    let json: serde_json::Value = serde_json::from_str(THIRD_PARTY_LICENSES_JSON).unwrap();
    let texts = json["licenseTexts"].as_object().unwrap();
    assert!(texts.contains_key("IJG"), "the text of a dual-part crate's second license is missing");
    let ring = json["entries"].as_array().unwrap().iter().find(|e| e["name"] == "ring").expect("ring is listed");
    let ids: Vec<&str> = ring["licenseIds"].as_array().unwrap().iter().filter_map(|v| v.as_str()).collect();
    assert!(ids.contains(&"ISC") && ids.contains(&"Apache-2.0"), "ring lists {ids:?}");
}
