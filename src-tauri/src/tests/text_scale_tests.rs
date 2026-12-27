use super::*;

#[test]
fn a_text_scale_below_100_percent_or_not_a_number_reads_as_100_percent() {
    assert_eq!(clamp_text_scale(0.5), 1.0);
    assert_eq!(clamp_text_scale(f64::NAN), 1.0);
    assert_eq!(clamp_text_scale(f64::INFINITY), 1.0);
    assert_eq!(clamp_text_scale(-3.0), 1.0);
}

#[test]
fn a_text_scale_is_held_at_what_windows_offers() {
    assert_eq!(clamp_text_scale(1.5), 1.5);
    assert_eq!(clamp_text_scale(2.25), 2.25);
    assert_eq!(clamp_text_scale(4.0), TEXT_SCALE_MAX);
}

#[test]
fn the_composed_zoom_is_the_interface_zoom_at_100_percent_text() {
    for zoom in [0.75, 1.0, 1.25, 2.0, 3.0] {
        assert_eq!(composed_zoom(zoom, 1.0), zoom);
    }
}

#[test]
fn the_composed_zoom_grows_with_both_factors() {
    let base = composed_zoom(1.25, 1.0);
    let bigger_text = composed_zoom(1.25, 1.5);
    assert!(bigger_text > base);
    // Part of the extra text size, multiplied onto the zoom (150 % text: 60 % of the extra 50 %).
    assert!((bigger_text - 1.25 * 1.3).abs() < 1e-9);
    assert!(composed_zoom(1.5, 1.5) > composed_zoom(1.25, 1.5));
    // A raw factor the system could not give is treated like 100 %.
    assert_eq!(composed_zoom(1.0, f64::NAN), 1.0);
}

#[test]
fn the_window_minimum_follows_the_composed_zoom() {
    let (w100, h100) = zoom_min_size(composed_zoom(1.0, 1.0), (u32::MAX, u32::MAX));
    let (w150, h150) = zoom_min_size(composed_zoom(1.0, 1.5), (u32::MAX, u32::MAX));
    assert_eq!((w100, h100), (MAIN_WIN_MIN_W, MAIN_WIN_MIN_H));
    assert!(w150 > w100 && h150 > h100);
    // Still capped to the monitor.
    assert_eq!(zoom_min_size(composed_zoom(1.0, 2.25), (800, 500)), (800, 500));
}

#[test]
fn the_media_and_video_window_minimums_grow_with_the_text_size() {
    let any = (u32::MAX, u32::MAX);
    for base in [(MANAGER_WIN_MIN_W, MANAGER_WIN_MIN_H), (VIDEO_WIN_MIN_W, VIDEO_WIN_MIN_H)] {
        assert_eq!(scaled_min_size(base, composed_zoom(1.0, 1.0), any), base);
        let (w, h) = scaled_min_size(base, composed_zoom(1.0, 2.25), any);
        assert!(w > base.0 && h > base.1);
        assert_eq!(scaled_min_size(base, composed_zoom(1.0, 2.25), (800, 500)), (800, 500));
    }
}

#[test]
fn the_page_script_sets_the_root_property() {
    let s = text_scale_script(1.5);
    assert!(s.contains("--text-scale"));
    assert!(s.contains("'1.5000'"));
    assert!(s.contains("DOMContentLoaded"));
    // An out-of-range factor is clamped before it reaches a page.
    assert!(text_scale_script(9.0).contains("'2.2500'"));
    assert!(text_scale_script(0.2).contains("'1.0000'"));
}

#[test]
fn the_launcher_grows_with_the_text_size_and_stays_inside_the_work_area() {
    assert_eq!(launcher_size(1920.0, 1080.0, 1.0, 1.0), (LAUNCHER_WIN_W, LAUNCHER_WIN_H));
    let (w, h) = launcher_size(1920.0, 1080.0, 1.0, 1.5);
    assert_eq!((w, h), (LAUNCHER_WIN_W * 1.5, LAUNCHER_WIN_H * 1.5));
    // 225 % at 125 % display scaling on a 1366x768 laptop: the work area caps both sides.
    let (w, h) = launcher_size(1366.0, 728.0, 1.25, 2.25);
    assert!(w <= 1366.0 - 16.0 * 1.25 + 1e-9 && h <= 728.0 - 16.0 * 1.25 + 1e-9);
    assert!(w > 0.0 && h > 0.0);
}

#[test]
fn a_zoom_the_engine_changed_is_corrected_back_to_the_wanted_one() {
    // The engine multiplied 1.5 onto the zoom set (1.0): measured 1.5, wanted 1.0.
    assert!((corrected_webview_zoom(1.0, 1.5, 1.0) - 2.0 / 3.0).abs() < 1e-9);
    // Already on target: unchanged.
    assert_eq!(corrected_webview_zoom(2.0 / 3.0, 1.0, 1.0), 2.0 / 3.0);
    // The engine gave its share back (text size 100 % again): the zoom goes back up.
    assert!((corrected_webview_zoom(2.0 / 3.0, 2.0 / 3.0, 1.0) - 1.0).abs() < 1e-9);
    // An engine that adds nothing leaves the wanted zoom as set.
    assert_eq!(corrected_webview_zoom(1.25, 1.25, 1.25), 1.25);
    // Nonsense measurements fall back to the wanted zoom, and the result stays in the allowed range.
    assert_eq!(corrected_webview_zoom(1.0, 0.0, 1.0), 1.0);
    assert_eq!(corrected_webview_zoom(1.0, f64::NAN, 1.0), 1.0);
    assert_eq!(corrected_webview_zoom(1.0, 0.01, 3.0), 5.0);
}

#[test]
fn the_zoom_probe_asks_the_page_for_its_pixel_ratio() {
    let s = zoom_probe_script();
    assert!(s.contains("devicePixelRatio") && s.contains("text-zoom-probe"));
}

#[test]
fn a_window_just_set_to_a_zoom_is_not_measured_until_it_settles() {
    assert!(!zoom_still_settling("settle-test-window"));
    note_zoom_set("settle-test-window", 1.0, 0.67);
    assert!(zoom_still_settling("settle-test-window"));
    assert!(!zoom_still_settling("another-settle-test-window"));
}
