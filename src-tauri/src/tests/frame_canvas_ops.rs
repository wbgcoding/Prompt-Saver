use super::*;

#[test]
fn crop_and_flip_rows_bottom_up_full_frame_reverses_row_order_and_strips_padding() {
    // 2x2 BGRA, stride padded by 4 extra bytes per row.
    let row0 = [1u8, 2, 3, 4, 5, 6, 7, 8, 0, 0, 0, 0];
    let row1 = [9u8, 10, 11, 12, 13, 14, 15, 16, 0, 0, 0, 0];
    let mut raw = Vec::new();
    raw.extend_from_slice(&row0);
    raw.extend_from_slice(&row1);
    let out = crop_and_flip_rows_bottom_up(&raw, 2, 2, 12, 0, 0, 2, 2);
    // bottom-up: row1's 8 pixel bytes first, then row0's, no padding.
    assert_eq!(out, vec![9, 10, 11, 12, 13, 14, 15, 16, 1, 2, 3, 4, 5, 6, 7, 8]);
}

#[test]
fn crop_and_flip_rows_bottom_up_region_takes_only_the_requested_sub_rectangle() {
    // 3x2 BGRA source, no padding (stride == row bytes). Crop to the right
    // 1x2 column, like a region recording's software crop would.
    let px = |n: u8| [n, n, n, 255u8];
    let mut raw = Vec::new();
    for row in 0..2u8 {
        for col in 0..3u8 {
            raw.extend_from_slice(&px(row * 3 + col));
        }
    }
    let out = crop_and_flip_rows_bottom_up(&raw, 3, 2, 12, 2, 0, 1, 2);
    // column 2 of row 0 is pixel value 2, of row 1 is pixel value 5;
    // bottom-up means row 1's pixel comes first.
    assert_eq!(out, vec![5, 5, 5, 255, 2, 2, 2, 255]);
}

#[test]
fn letterbox_frame_top_down_pads_a_smaller_live_frame_with_black() {
    // 1x1 live frame, black-padded up to the encoder's fixed 2x2 canvas.
    let raw = vec![9u8, 8, 7, 255];
    let (out, stride) = letterbox_frame_top_down(&raw, 1, 1, 4, 2, 2);
    assert_eq!(stride, 8);
    // top-left pixel is the source, the other three are black/transparent.
    assert_eq!(out, vec![9, 8, 7, 255, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
}

#[test]
fn letterbox_frame_top_down_crops_a_larger_live_frame() {
    // 2x2 live frame, cropped down to the encoder's fixed 1x1 canvas --
    // only the top-left source pixel should survive.
    let px = |n: u8| [n, n, n, 255u8];
    let mut raw = Vec::new();
    for n in 0..4u8 {
        raw.extend_from_slice(&px(n));
    }
    let (out, stride) = letterbox_frame_top_down(&raw, 2, 2, 8, 1, 1);
    assert_eq!(stride, 4);
    assert_eq!(out, vec![0, 0, 0, 255]);
}

#[test]
fn letterbox_frame_top_down_is_place_frame_in_canvas_at_the_origin() {
    // The placement helper must reproduce the existing (0, 0) case
    // byte-for-byte: letterbox_frame_top_down is only ever this now.
    let raw = vec![9u8, 8, 7, 255];
    assert_eq!(letterbox_frame_top_down(&raw, 1, 1, 4, 2, 2), place_frame_in_canvas(&raw, 1, 1, 4, 2, 2, 0, 0));
}

#[test]
fn place_frame_in_canvas_pads_at_a_positive_offset() {
    // 1x1 live frame placed at (1,1) inside a 3x3 canvas: everything but
    // that one destination pixel stays black.
    let raw = vec![9u8, 8, 7, 255];
    let (out, stride) = place_frame_in_canvas(&raw, 1, 1, 4, 3, 3, 1, 1);
    assert_eq!(stride, 12);
    let mut expected = vec![0u8; 12 * 3];
    let off = 12 + 4;
    expected[off..off + 4].copy_from_slice(&[9, 8, 7, 255]);
    assert_eq!(out, expected);
}

#[test]
fn place_frame_in_canvas_clips_a_negative_offset() {
    // 2x2 live frame placed at (-1,-1): only its bottom-right pixel is
    // still inside the canvas, landing at (0,0): the "display placed
    // left of/above the first one" case.
    let px = |n: u8| [n, n, n, 255u8];
    let mut raw = Vec::new();
    for n in 0..4u8 {
        raw.extend_from_slice(&px(n));
    }
    let (out, stride) = place_frame_in_canvas(&raw, 2, 2, 8, 2, 2, -1, -1);
    assert_eq!(stride, 8);
    assert_eq!(out, vec![3, 3, 3, 255, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
}

#[test]
fn place_frame_in_canvas_clips_a_frame_hanging_past_the_right_edge() {
    // 2x1 live frame placed at (1,0) inside a 2x1 canvas: only its first
    // column fits, the second is clipped off.
    let px = |n: u8| [n, n, n, 255u8];
    let mut raw = Vec::new();
    raw.extend_from_slice(&px(5));
    raw.extend_from_slice(&px(6));
    let (out, stride) = place_frame_in_canvas(&raw, 2, 1, 8, 2, 1, 1, 0);
    assert_eq!(stride, 8);
    assert_eq!(out, vec![0, 0, 0, 0, 5, 5, 5, 255]);
}

#[test]
fn canvas_within_ceiling_accepts_up_to_and_rejects_past_the_limit() {
    assert!(canvas_within_ceiling(8192, 4320, 8192, 4320));
    assert!(!canvas_within_ceiling(8193, 4320, 8192, 4320));
    assert!(!canvas_within_ceiling(7680, 4321, 8192, 4320));
}

#[test]
fn scale_to_fit_frame_top_down_downsamples_uniformly() {
    // 4x4 live frame shrunk to fit a 2x2 canvas (scale 0.5): nearest-
    // neighbour picks source (0,0), (2,0), (0,2), (2,2).
    let px = |n: u8| [n, n, n, 255u8];
    let mut raw = Vec::new();
    for row in 0..4u8 {
        for col in 0..4u8 {
            raw.extend_from_slice(&px(row * 4 + col));
        }
    }
    let (out, stride) = scale_to_fit_frame_top_down(&raw, 4, 4, 16, 2, 2);
    assert_eq!(stride, 8);
    assert_eq!(out, vec![0, 0, 0, 255, 2, 2, 2, 255, 8, 8, 8, 255, 10, 10, 10, 255]);
}

#[test]
fn scale_to_fit_frame_top_down_letterboxes_a_mismatched_aspect_ratio() {
    // 2x2 live frame grown into a 4x2 canvas: scale stays 1 (the taller
    // side already fits), so the whole picture survives centred with a
    // black column on either side instead of a crop losing the corners.
    let px = |n: u8| [n, n, n, 255u8];
    let mut raw = Vec::new();
    for n in 1..5u8 {
        raw.extend_from_slice(&px(n));
    }
    let (out, stride) = scale_to_fit_frame_top_down(&raw, 2, 2, 8, 4, 2);
    assert_eq!(stride, 16);
    assert_eq!(
        out,
        vec![
            0, 0, 0, 0, 1, 1, 1, 255, 2, 2, 2, 255, 0, 0, 0, 0,
            0, 0, 0, 0, 3, 3, 3, 255, 4, 4, 4, 255, 0, 0, 0, 0,
        ]
    );
}

#[test]
fn crop_and_flip_rows_bottom_up_rejects_an_out_of_range_crop_without_panicking() {
    let raw: Vec<u8> = (1..=16).collect(); // 2x2, no padding
    let out = crop_and_flip_rows_bottom_up(&raw, 2, 2, 8, 1, 1, 5, 5);
    assert_eq!(out.len(), 5 * 5 * 4);
    // Only the one pixel inside the frame is copied, into the bottom output row; the rest stays black.
    assert_eq!(out[80..84], [13, 14, 15, 16]);
    assert!(out[..80].iter().all(|&b| b == 0));
}

#[test]
fn clip_region_to_frame_keeps_the_pixels_that_lie_on_the_monitor() {
    // Inside: unchanged.
    assert_eq!(recording::clip_region_to_frame(100, 50, 400, 300, 1920, 1080), Some((100, 50, 400, 300)));
    // Negative origin: the visible part keeps its size minus the overhang.
    assert_eq!(recording::clip_region_to_frame(-100, -20, 400, 300, 1920, 1080), Some((0, 0, 300, 280)));
    // Overhang past the right/bottom edge.
    assert_eq!(recording::clip_region_to_frame(1800, 1000, 400, 300, 1920, 1080), Some((1800, 1000, 120, 80)));
    // No overlap at all.
    assert_eq!(recording::clip_region_to_frame(2000, 0, 100, 100, 1920, 1080), None);
    assert_eq!(recording::clip_region_to_frame(-500, 0, 100, 100, 1920, 1080), None);
    assert_eq!(recording::clip_region_to_frame(0, 0, 0, 100, 1920, 1080), None);
}

#[test]
fn crop_and_flip_rows_bottom_up_copies_the_overlap_of_a_crop_that_overhangs_the_frame() {
    // 2x2 frame, pixels 1..4 (first byte distinct), crop 3 wide starting at x=1.
    let raw: Vec<u8> = vec![1, 1, 1, 1, 2, 2, 2, 2, 3, 3, 3, 3, 4, 4, 4, 4];
    let out = crop_and_flip_rows_bottom_up(&raw, 2, 2, 8, 1, 0, 3, 2);
    // Bottom-up: row 1 (pixel 4) first, then row 0 (pixel 2); the missing columns stay black.
    assert_eq!(out, vec![4, 4, 4, 4, 0, 0, 0, 0, 0, 0, 0, 0, 2, 2, 2, 2, 0, 0, 0, 0, 0, 0, 0, 0]);
}

// A maximized window overhangs its display by the frame width: the display lookup must follow the
// window's bulk, not its top-left corner, which can lie on the neighbouring display.
#[cfg(windows)]
#[test]
fn a_window_overhanging_the_primary_display_resolves_to_the_primary_display() {
    let (x, y, w, h) = monitor_rect_for_window((-8, -8, 640, 480)).expect("a display");
    let (x, y, w, h) = (i64::from(x), i64::from(y), i64::from(w), i64::from(h));
    assert!(x <= 0 && y <= 0 && x + w > 0 && y + h > 0, "the display holding the origin, got {x},{y} {w}x{h}");
}

#[test]
fn the_rec_bar_falls_back_to_the_windows_monitor_when_its_rect_is_unusable() {
    use crate::rec_bar::rec_bar_monitor;
    assert_eq!(rec_bar_monitor("window", 42, |_| 7, || 1), 7);
    assert_eq!(rec_bar_monitor("window", 42, |_| 0, || 1), 1);
    assert_eq!(rec_bar_monitor("monitor", 5, |_| 7, || 1), 5);
    assert_eq!(rec_bar_monitor("monitor", 0, |_| 7, || 1), 1);
}
