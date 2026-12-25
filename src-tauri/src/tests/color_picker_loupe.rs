use super::*;
use super::tray_pills_common::*;

// ---- Colour picker ----

#[test]
fn hex_is_uppercase_and_padded() {
    assert_eq!(rgb_to_hex(26, 43, 60), "#1A2B3C");
    assert_eq!(rgb_to_hex(0, 0, 0), "#000000");
    assert_eq!(rgb_to_hex(255, 255, 255), "#FFFFFF");
    assert_eq!(rgb_to_hex(1, 2, 3), "#010203"); // single digits keep their zero
}

#[test]
fn hsl_handles_the_degenerate_cases() {
    // Pure grey: hue and saturation are undefined, so both report 0.
    assert_eq!(rgb_to_hsl(128, 128, 128), (0, 0, 50));
    assert_eq!(rgb_to_hsl(0, 0, 0), (0, 0, 0));
    assert_eq!(rgb_to_hsl(255, 255, 255), (0, 0, 100));
    // Pure red sits at 0°, never at 360°.
    assert_eq!(rgb_to_hsl(255, 0, 0), (0, 100, 50));
    // Just below red wraps back down instead of rounding up to 360.
    assert_eq!(rgb_to_hsl(255, 0, 1).0, 0);
    assert_eq!(rgb_to_hsl(0, 255, 0), (120, 100, 50));
    assert_eq!(rgb_to_hsl(0, 0, 255), (240, 100, 50));
    // Each of the three max branches, with rounded integer output.
    assert_eq!(rgb_to_hsl(26, 43, 60), (210, 40, 17));
    assert_eq!(rgb_to_hsl(255, 128, 0), (30, 100, 50));
    assert_eq!(rgb_to_hsl(128, 0, 255), (270, 100, 50));
    // A negative raw hue is shifted before rounding; the overlay readout must agree.
    assert_eq!(rgb_to_hsl(34, 26, 33).0, 308);
    assert_eq!(rgb_to_hsl(36, 12, 33).0, 308);
}

#[test]
fn every_format_writes_its_own_notation() {
    assert_eq!(format_color("hex", 26, 43, 60), "#1A2B3C");
    assert_eq!(format_color("rgb", 26, 43, 60), "rgb(26,43,60)");
    assert_eq!(format_color("hsl", 26, 43, 60), "hsl(210,40%,17%)");
    // An unknown or empty stored notation falls back to hex, never to nothing.
    assert_eq!(format_color("", 26, 43, 60), "#1A2B3C");
    assert_eq!(format_color("cmyk", 26, 43, 60), "#1A2B3C");
}

#[test]
fn picker_settings_are_clamped_to_their_range() {
    let mut s = Settings::default();
    let d = pick_cfg(&s);
    assert_eq!((d.zoom, d.format.as_str()), (4, "hex"));
    s.ui_values.insert("loupeZoom".into(), 99.0);
    assert_eq!(pick_cfg(&s).zoom, 16);
    s.ui_values.insert("loupeZoom".into(), 0.0);
    assert_eq!(pick_cfg(&s).zoom, 4);
    s.ui_texts.insert("pickerFormat".into(), "hsl".into());
    assert_eq!(pick_cfg(&s).format, "hsl");
    s.ui_texts.insert("pickerFormat".into(), "nonsense".into());
    assert_eq!(pick_cfg(&s).format, "hex");
}

#[test]
fn stitch_offset_places_each_monitor_at_its_own_column() {
    // Left monitor starts the image; the primary starts one full width in.
    assert_eq!(stitch_offset(-2560, -2560), 0);
    assert_eq!(stitch_offset(0, -2560), 2560);
    // Vertical works the same, including a monitor above the primary.
    assert_eq!(stitch_offset(-300, -300), 0);
    assert_eq!(stitch_offset(0, -300), 300);
}

#[test]
fn sampling_hits_the_right_pixel_on_either_monitor() {
    let (caps, lx, rx) = mixed_dpi_desktop();
    assert_eq!(sample_frozen(&caps, lx as i32, 0), Some([26, 43, 60]));
    assert_eq!(sample_frozen(&caps, rx as i32, 0), Some([255, 128, 0]));
    assert_eq!(sample_frozen(&caps, rx as i32 + 1919, 1079), Some([1, 2, 3]));
    // The neighbouring pixel is a different colour: no off-by-one smearing.
    assert_eq!(sample_frozen(&caps, rx as i32 - 1, 0), Some([0, 0, 0]));
    // Outside the desktop nothing is sampled at all (never a clamped neighbour).
    assert_eq!(sample_frozen(&caps, -1, 0), None);
    assert_eq!(sample_frozen(&caps, 0, -1), None);
    assert_eq!(sample_frozen(&caps, 4480, 0), None);
    assert_eq!(sample_frozen(&caps, 0, 1440), None);
    assert_eq!(sample_frozen(&[], 0, 0), None);
}

#[test]
fn the_tile_handed_to_the_loupe_is_packed_rgb() {
    let mut img = image::RgbaImage::new(2, 1);
    img.put_pixel(0, 0, image::Rgba([26, 43, 60, 255]));
    img.put_pixel(1, 0, image::Rgba([255, 128, 0, 128]));
    // Alpha is dropped: three bytes per pixel, in row order.
    assert_eq!(crop_rgb(&img, 0, 0, 2, 1), vec![26, 43, 60, 255, 128, 0]);
}

#[test]
fn a_loupe_tile_reads_the_rows_it_was_asked_for() {
    // 3x3 where every pixel encodes its own coordinate, so a wrong stride shows up.
    let mut img = image::RgbaImage::new(3, 3);
    for y in 0..3u32 {
        for x in 0..3u32 {
            img.put_pixel(x, y, image::Rgba([x as u8, y as u8, 9, 255]));
        }
    }
    assert_eq!(
        crop_rgb(&img, 1, 1, 2, 2),
        vec![1, 1, 9, 2, 1, 9, 1, 2, 9, 2, 2, 9],
        "the tile must be the requested rect, not the top-left corner"
    );
}

#[test]
fn a_tile_that_leaves_the_frame_returns_nothing() {
    let img = image::RgbaImage::new(4, 4);
    assert!(crop_rgb(&img, 3, 0, 2, 1).is_empty()); // runs off the right edge
    assert!(crop_rgb(&img, 0, 3, 1, 2).is_empty()); // runs off the bottom edge
    assert!(crop_rgb(&img, 0, 0, 0, 4).is_empty()); // empty rect
    assert!(crop_rgb(&img, u32::MAX, 0, 4, 4).is_empty()); // would wrap
    assert_eq!(crop_rgb(&img, 0, 0, 4, 4).len(), 4 * 4 * 3); // the whole frame still fits
}

#[test]
fn snip_background_still_loads_without_the_picker_fields() {
    // The overlay reads the mode off SnipBg; serializing keeps the snake_case
    // names snip.js indexes.
    let bg = SnipBg {
        src: "x".into(), is_file: true, width: 4, height: 2,
        pick: true, pick_zoom: 12, pick_format: "rgb".into(), pick_cells: 21,
        pick_history: vec!["#FF0000".into()],
        record: false, origin_x: 0, origin_y: 0,
    };
    let j = serde_json::to_value(&bg).unwrap();
    assert_eq!(j["pick"], serde_json::json!(true));
    assert_eq!(j["pick_zoom"], serde_json::json!(12));
    assert_eq!(j["pick_format"], serde_json::json!("rgb"));
    assert_eq!(j["pick_cells"], serde_json::json!(21));
    assert_eq!(j["pick_history"], serde_json::json!(["#FF0000"]));
}
