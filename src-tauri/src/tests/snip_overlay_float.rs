use super::*;
use super::timer_common::*;

#[test]
fn recalled_windows_do_not_overlap_on_a_scaled_screen() {
    assert!(!any_overlap(&recall_rects(1.5, 1.5)), "boxes sized for the screen spread without overlap");
    assert!(any_overlap(&recall_rects(1.0, 1.5)), "boxes sized without the factor overlap once drawn at it");
}

// The elevated script must reach PowerShell on its own command line, never as a
// file a same-user process could swap after the consent prompt.
#[test]
fn the_elevated_script_travels_as_an_encoded_command_and_decodes_exactly() {
    let script = "$ErrorActionPreference = 'Stop'\r\ntry { Add-WindowsCapability -Online -Name 'Language.OCR~~~de-DE~0.0.1.0' } catch { }\r\n";
    let params = ocr::elevated_params(script).unwrap();
    assert!(params.contains("-EncodedCommand "));
    assert!(!params.contains("ExecutionPolicy") && !params.contains("WindowStyle"), "no malware-looking switches: {params}");
    assert!(!params.contains("-File"), "no script file is referenced: {params}");
    assert!(!params.contains("-Command "), "no inline command either: {params}");
    let payload = params.rsplit("-EncodedCommand ").next().unwrap();
    let raw = base64_decode(payload);
    assert!(!raw.is_empty());
    // RFC 4648 vectors pin the shared encoder and decoder now that no second implementation checks them.
    for (plain, coded) in [("", ""), ("f", "Zg=="), ("fo", "Zm8="), ("foo", "Zm9v"), ("foob", "Zm9vYg=="), ("fooba", "Zm9vYmE="), ("foobar", "Zm9vYmFy")] {
        assert_eq!(base64_encode(plain.as_bytes()), coded);
        assert_eq!(base64_decode(coded), plain.as_bytes());
    }
    let units: Vec<u16> = raw.chunks(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
    assert_eq!(String::from_utf16(&units).unwrap(), script);
    assert!(ocr::elevated_params(&"x".repeat(40_000)).is_err(), "an oversized script is refused, not truncated");
}

#[test]
fn a_failed_window_capture_brings_the_overlay_back() {
    let shown = std::cell::Cell::new(0);
    let failed: Result<(), String> = Err("ocr-language-missing".to_string());
    let out = show_overlay_again_on_error(failed, || shown.set(shown.get() + 1));
    assert_eq!(out, Err("ocr-language-missing".to_string()), "the error is passed on unchanged");
    assert_eq!(shown.get(), 1);
    let fine: Result<u8, String> = Ok(7);
    assert_eq!(show_overlay_again_on_error(fine, || shown.set(shown.get() + 1)), Ok(7));
    assert_eq!(shown.get(), 1, "a finished capture leaves the overlay alone");
}

#[test]
fn crop_rgba_keeps_the_requested_right_and_bottom_edge_when_it_starts_off_the_image() {
    let img = image::RgbaImage::new(100, 100);
    let c = crop_rgba(&img, -10, 0, 50, 10).unwrap();
    assert_eq!(c.dimensions(), (40, 10), "the 10 px left of the image are cut off, not added on the right");
    let c = crop_rgba(&img, 0, -5, 20, 30).unwrap();
    assert_eq!(c.dimensions(), (20, 25));
    let c = crop_rgba(&img, 90, 90, 50, 50).unwrap();
    assert_eq!(c.dimensions(), (10, 10), "past the far edge is still clamped");
    assert!(crop_rgba(&img, -60, 0, 50, 10).is_none(), "a rect wholly outside is nothing");
}

// A pill or folder window shown at creation is an empty rectangle on screen until
// WebView2 has loaded its page (seen as a blank window at a slow boot). Both are
// built hidden and revealed by the page-load handler, never by a direct show().
#[test]
fn pill_and_folder_windows_are_built_hidden_and_shown_on_page_load() {
    let src = production_sources();
    for page in ["floating.html", "folder.html"] {
        let start_marker = format!("WebviewWindowBuilder::new(app, &label, WebviewUrl::App(\"{page}\".into()))");
        assert_eq!(src.matches(&start_marker).count(), 1, "{page} builder must occur exactly once");
        let a = src.find(&start_marker).unwrap();
        let b = a + src[a..].find(".build();").expect("end of builder chain");
        let chain = &src[a..b];
        assert!(chain.contains(".visible(false)"), "{page} window must be built hidden");
        assert!(chain.contains(".on_page_load(reveal_when_loaded)"), "{page} window must be revealed on page load");
        let rest_end = b + src[b..].find("\n}\n").expect("end of function");
        assert!(!src[b..rest_end].contains("win.show()"), "{page} window must not be shown right after build()");
    }
}

// A pill or folder that finishes loading while a snip session runs must not appear
// in the capture or over the overlay: it is queued for the restore pass instead, once.
// A window that is already visible is left alone (the fallback timer runs after the
// page-load reveal in the normal case).
#[test]
fn float_reveal_decision_defers_during_a_snip_and_skips_a_visible_window() {
    assert_eq!(reveal_decision(false, false, false), Reveal::Now);
    assert_eq!(reveal_decision(false, true, false), Reveal::AfterSnip);
    assert_eq!(reveal_decision(true, false, false), Reveal::Skip);
    assert_eq!(reveal_decision(true, true, false), Reveal::Skip);
    // A window a running recording put away is not popped back into the video.
    assert_eq!(reveal_decision(false, false, true), Reveal::Skip);
    assert_eq!(reveal_decision(false, true, true), Reveal::Skip);
    let mut hid = vec!["main".to_string()];
    queue_for_snip_restore(&mut hid, "float-1");
    queue_for_snip_restore(&mut hid, "float-1");
    assert_eq!(hid, vec!["main".to_string(), "float-1".to_string()]);
}

// The overlay watchdog must fire for a page that never presents, also on the reuse
// path where the parked overlay already counts as visible: it keys off "presented",
// never off the window's visibility.
#[test]
fn snip_watchdog_keys_off_presented_state() {
    assert!(watchdog_should_reveal(true, false), "session running, nothing presented yet");
    assert!(!watchdog_should_reveal(true, true), "already presented");
    assert!(!watchdog_should_reveal(false, false), "no session any more");
}

// Surfacing the overlay of an already running session goes through the same bounds
// assert as the normal reveal; a bare show() left a parked overlay at its parking spot.
#[test]
fn snip_already_active_path_sets_bounds_before_showing() {
    let src = production_sources();
    let start = src.find("pub(crate) async fn begin_capture(").expect("begin_capture");
    let end = start + src[start..].find("PICK_ACTIVE.store(pick").expect("end of the claim block");
    let claim = &src[start..end];
    let revealed = claim.find("reveal_snip(&app).await").expect("the already-active branch must reveal through reveal_snip");
    if let Some(shown) = claim.find("win.show()") {
        assert!(revealed < shown, "the already-active branch must not show the overlay before setting its bounds");
    }
}

// The snip overlay is built once at the first capture and then idles hidden. If
// anything ever shows it while idle (a slow boot, a window-manager quirk) it must
// not be an 800x600 white rectangle at the default spot of the main screen: it is
// built tiny, far outside every monitor and with a dark native backdrop, and an
// idle sweep puts it away again. The real snip path always sets its own bounds
// before it reveals the overlay.
#[test]
fn prewarmed_snip_overlay_is_tiny_off_screen_and_dark() {
    let spec = snip_prewarm_spec();
    assert!(spec.width <= 4 && spec.height <= 4, "the idle overlay must be a few pixels at most");
    assert!(spec.x <= -10000 && spec.y <= -10000, "the idle overlay must sit far outside every monitor");
    assert_eq!(spec.color.3, 255, "the idle overlay backdrop must be opaque, never white");
    assert!(spec.color.0 < 64 && spec.color.1 < 64 && spec.color.2 < 64, "the idle overlay backdrop must be dark");
}

#[test]
fn idle_snip_overlay_is_parked_whenever_it_shows_up() {
    assert!(snip_idle_needs_parking(false, true), "visible with no session: park it");
    assert!(!snip_idle_needs_parking(true, true), "a live session owns the overlay");
    assert!(!snip_idle_needs_parking(false, false), "already hidden: nothing to do");
    assert!(!snip_idle_needs_parking(true, false));
}

// The overlay costs about 110 MB of working set and a renderer all session for a first capture
// that is only about 25 ms faster, so start-up leaves it unbuilt and open_snip builds it.
#[test]
fn start_up_does_not_build_the_snip_overlay() {
    let startup = include_str!("../startup.rs");
    assert!(!startup.contains("build_snip_window"), "start-up must not build the snip overlay");
    assert!(!startup.contains("park_idle_snip_overlay"));
    assert!(include_str!("../snip_window.rs").contains("build_snip_window(&app)"), "open_snip builds it on first use");
}

#[test]
fn snip_overlay_builder_uses_the_prewarm_spec_and_every_reveal_sets_bounds() {
    let src = production_sources();
    let a = src.find("pub(crate) fn build_snip_window").expect("build_snip_window");
    let b = a + src[a..].find("\n}\n").expect("end of build_snip_window");
    let body = &src[a..b];
    assert!(body.contains(".visible(false)"), "the overlay is built hidden");
    assert!(body.contains(".inner_size(") && body.contains(".position("), "the overlay is built tiny and off-screen");
    assert!(body.contains("set_background_color"), "the overlay never shows the default white backdrop");
    // The reveal puts the full bounds on before the show, on the reuse path and the shared reveal.
    let r = src.find("pub(crate) async fn reveal_snip").expect("reveal_snip");
    let rend = r + src[r..].find("\n}\n").expect("end of reveal_snip");
    let reveal = &src[r..rend];
    let size = reveal.find("set_size(").expect("reveal sets size");
    let pos = reveal.find("set_position(").expect("reveal sets position");
    let show = reveal.find("win.show()").expect("reveal shows");
    assert!(size < show && pos < show, "reveal_snip must set size and position before show");
}

// A finished snip must not leave the overlay hidden at full desktop size: it goes
// back to the tiny off-screen resting place, so a stray show can never put a
// desktop-sized window on screen.
#[test]
fn ending_a_snip_parks_the_overlay_tiny_and_off_screen() {
    let src = production_sources();
    let a = src.find("pub(crate) fn close_all_snip").expect("close_all_snip");
    let b = a + src[a..].find("
}
").expect("end of close_all_snip");
    assert!(src[a..b].contains("park_snip_window(&win)"), "close_all_snip must park the overlay");
    let c = src.find("pub(crate) fn park_snip_window").expect("park_snip_window");
    let d = c + src[c..].find("
}
").expect("end of park_snip_window");
    let body = &src[c..d];
    assert!(body.contains("snip_prewarm_spec()") && body.contains(".hide()") && body.contains("set_size(") && body.contains("set_position("));
}

#[test]
fn even_dim_rounds_down_to_even_with_a_floor_of_two() {
    assert_eq!(recording::even_dim(1008), 1008);
    assert_eq!(recording::even_dim(163), 162);
    assert_eq!(recording::even_dim(1921), 1920);
    assert_eq!(recording::even_dim(2), 2);
    assert_eq!(recording::even_dim(3), 2);
    assert_eq!(recording::even_dim(1), 2);
    assert_eq!(recording::even_dim(0), 2);
}

#[test]
fn discard_empty_output_removes_only_an_empty_file() {
    let dir = std::env::temp_dir().join(format!("ps-discard-empty-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let empty = dir.join("rec-empty.mp4");
    fs::write(&empty, b"").unwrap();
    assert!(recording::discard_empty_output(&empty));
    assert!(!empty.exists());
    let full = dir.join("rec-full.mp4");
    fs::write(&full, b"data").unwrap();
    assert!(!recording::discard_empty_output(&full));
    assert!(full.exists());
    assert!(!recording::discard_empty_output(&dir.join("missing.mp4")));
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn uia_class_order_prefers_the_eight_class_and_falls_back() {
    use windows::Win32::UI::Accessibility::{CUIAutomation, CUIAutomation8};
    let order = keylog::uia_class_order();
    assert_eq!(order, [CUIAutomation8, CUIAutomation]);
    // Eight works: the original class is never tried.
    let mut tried = Vec::new();
    let got = keylog::first_ready_uia(&order, |c| {
        tried.push(*c);
        Some(1)
    });
    assert_eq!(got, Some(1));
    assert_eq!(tried, vec![CUIAutomation8]);
    // Eight fails: falls back to the original class.
    let mut tried = Vec::new();
    let got = keylog::first_ready_uia(&order, |c| {
        tried.push(*c);
        (*c == CUIAutomation).then_some(2)
    });
    assert_eq!(got, Some(2));
    assert_eq!(tried, vec![CUIAutomation8, CUIAutomation]);
    // Neither works: None, so the gap-everything path runs.
    assert_eq!(keylog::first_ready_uia::<u8>(&order, |_| None), None);
}

#[test]
fn snip_overlay_preview_keeps_full_chroma_for_coloured_text() {
    // Below quality 90 the encoder halves the colour resolution and one-pixel coloured
    // strokes smear into each other; the overlay preview must stay above that line.
    let rgba = red_blue_columns(32, 16);
    let low = snip::encode_snip_jpeg(&rgba, 32, 16, 80).expect("q80");
    let used = snip::encode_snip_jpeg(&rgba, 32, 16, snip::SNIP_PREVIEW_Q).expect("preview");
    assert!(red_blue_separation(&low) < 300, "q80 was expected to smear this pattern");
    assert!(
        red_blue_separation(&used) > 500,
        "the overlay preview quality {} smears coloured one-pixel strokes",
        snip::SNIP_PREVIEW_Q
    );
}

#[test]
fn two_instances_never_share_a_snip_preview_file_name() {
    assert_ne!(snip::snip_preview_name(100, 0), snip::snip_preview_name(200, 0));
    let name = snip::snip_preview_name(100, 7);
    assert!(name.starts_with(&format!("{}-snip-", brand::TEMP_PREFIX)) && name.ends_with(".jpg"), "the sweep and the uninstaller glob match on this shape");
}
