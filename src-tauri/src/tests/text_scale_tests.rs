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
fn the_page_script_sets_the_root_property() {
    let s = text_scale_script(1.5);
    assert!(s.contains("--text-scale"));
    assert!(s.contains("'1.5000'"));
    assert!(s.contains("DOMContentLoaded"));
    // An out-of-range factor is clamped before it reaches a page.
    assert!(text_scale_script(9.0).contains("'2.2500'"));
    assert!(text_scale_script(0.2).contains("'1.0000'"));
}
