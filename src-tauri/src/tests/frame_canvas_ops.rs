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

// ---- in-place frame placement (per-session reused buffers) ----

// The allocating pipelines the capture handler used before: top-down placement into a fresh
// canvas, then a full-frame bottom-up copy. Kept here verbatim as the reference the in-place
// writers must match byte for byte.
#[allow(clippy::too_many_arguments)]
fn ref_place(raw: &[u8], w: usize, h: usize, stride: usize, cw: usize, ch: usize, ax: i64, ay: i64) -> Vec<u8> {
    let (padded, ps) = place_frame_in_canvas(raw, w, h, stride, cw, ch, ax, ay);
    crop_and_flip_rows_bottom_up(&padded, cw, ch, ps, 0, 0, cw, ch)
}
fn ref_letterbox(raw: &[u8], w: usize, h: usize, stride: usize, cw: usize, ch: usize) -> Vec<u8> {
    let (padded, ps) = letterbox_frame_top_down(raw, w, h, stride, cw, ch);
    crop_and_flip_rows_bottom_up(&padded, cw, ch, ps, 0, 0, cw, ch)
}
fn ref_scale(raw: &[u8], w: usize, h: usize, stride: usize, cw: usize, ch: usize) -> Vec<u8> {
    let (padded, ps) = scale_to_fit_frame_top_down(raw, w, h, stride, cw, ch);
    crop_and_flip_rows_bottom_up(&padded, cw, ch, ps, 0, 0, cw, ch)
}

// A BGRA frame with row padding; no pixel is zero, so a missed clear or copy shows up.
fn test_frame(w: usize, h: usize, pad_px: usize, seed: u8) -> (Vec<u8>, usize) {
    let stride = (w + pad_px) * 4;
    let mut raw = vec![0u8; stride * h];
    for (i, b) in raw.iter_mut().enumerate() {
        *b = ((i as u32).wrapping_mul(2654435761) >> 24) as u8 | 1;
        *b = b.wrapping_add(seed) | 1;
    }
    (raw, stride)
}

// Dirty and wrong-sized on purpose: stale content must never survive into the output.
fn dirty_buf(len: usize) -> Vec<u8> {
    vec![0xAB; len]
}

#[test]
fn place_and_flip_into_matches_the_allocating_path_for_many_sizes_and_offsets() {
    // (frame w, frame h, canvas w, canvas h): odd sizes, window smaller and larger than the canvas.
    let sizes = [
        (7, 5, 20, 15), (20, 15, 7, 5), (1, 1, 3, 3), (13, 9, 13, 9), (1919, 1081, 2000, 1200),
        (2001, 1201, 2000, 1200), (5, 40, 41, 6), (64, 64, 1, 1), (3, 3, 0, 4), (3, 3, 4, 0),
    ];
    let offsets = [(0, 0), (3, 2), (-2, -1), (5, -3), (-4, 6), (100, 100), (-100, -100), (19, 14), (-6, 0)];
    let mut out = dirty_buf(11);
    for &(w, h, cw, ch) in &sizes {
        let (raw, stride) = test_frame(w, h, 3, (w + h) as u8);
        for &(ax, ay) in &offsets {
            place_and_flip_into(&mut out, &raw, w, h, stride, cw, ch, ax, ay);
            assert_eq!(out, ref_place(&raw, w, h, stride, cw, ch, ax, ay), "{w}x{h} in {cw}x{ch} at {ax},{ay}");
        }
    }
}

#[test]
fn place_and_flip_into_rejects_a_short_buffer_like_the_old_path() {
    // A stale row pitch: the buffer is shorter than the frame claims.
    let (raw, stride) = test_frame(8, 8, 0, 1);
    let short = &raw[..stride * 5 + 10];
    let mut out = dirty_buf(3);
    place_and_flip_into(&mut out, short, 8, 8, stride, 12, 12, 2, 1);
    assert_eq!(out, ref_place(short, 8, 8, stride, 12, 12, 2, 1));
}

#[test]
fn letterbox_and_scale_into_match_the_allocating_path() {
    let cases = [
        (7, 5, 20, 15), (19, 11, 20, 12), (20, 12, 20, 12), (1, 1, 2, 2), (2, 2, 4, 2),
        (4, 4, 2, 2), (31, 7, 10, 10), (9, 33, 10, 10), (1921, 1081, 1920, 1080), (3840, 2160, 1280, 720),
    ];
    let mut out = dirty_buf(5);
    for &(w, h, cw, ch) in &cases {
        let (raw, stride) = test_frame(w, h, 2, (w * h) as u8);
        letterbox_and_flip_into(&mut out, &raw, w, h, stride, cw, ch);
        assert_eq!(out, ref_letterbox(&raw, w, h, stride, cw, ch), "letterbox {w}x{h} in {cw}x{ch}");
        scale_to_fit_and_flip_into(&mut out, &raw, w, h, stride, cw, ch);
        assert_eq!(out, ref_scale(&raw, w, h, stride, cw, ch), "scale {w}x{h} in {cw}x{ch}");
    }
    // Degenerate sizes and a short buffer give the same all-black result.
    scale_to_fit_and_flip_into(&mut out, &[], 0, 0, 0, 4, 4);
    assert_eq!(out, ref_scale(&[], 0, 0, 0, 4, 4));
    let (raw, stride) = test_frame(30, 30, 0, 9);
    scale_to_fit_and_flip_into(&mut out, &raw[..stride * 10], 30, 30, stride, 10, 10);
    assert_eq!(out, ref_scale(&raw[..stride * 10], 30, 30, stride, 10, 10));
}

#[test]
fn crop_and_flip_into_matches_the_allocating_path() {
    // (frame w, h, crop x, y, w, h): the whole frame, a sub-rectangle, odd sizes, an overhang.
    let cases = [
        (8, 6, 0, 0, 8, 6), (8, 6, 2, 1, 4, 3), (7, 5, 0, 0, 6, 4), (5, 5, 3, 3, 4, 4),
        (5, 5, 9, 0, 2, 2), (5, 5, 0, 2, 5, 9), (3, 3, 1, 1, 0, 2), (3, 3, 1, 1, 2, 0),
    ];
    let mut out = dirty_buf(17);
    for &(w, h, cx, cy, cw, ch) in &cases {
        let (raw, stride) = test_frame(w, h, 2, (w + cx) as u8);
        crop_and_flip_rows_bottom_up_into(&mut out, &raw, w, h, stride, cx, cy, cw, ch);
        assert_eq!(out, crop_and_flip_rows_bottom_up(&raw, w, h, stride, cx, cy, cw, ch), "{w}x{h} crop {cx},{cy} {cw}x{ch}");
    }
    let (raw, stride) = test_frame(6, 6, 0, 3);
    let short = &raw[..stride * 3 + 4];
    crop_and_flip_rows_bottom_up_into(&mut out, short, 6, 6, stride, 1, 0, 4, 6);
    assert_eq!(out, crop_and_flip_rows_bottom_up(short, 6, 6, stride, 1, 0, 4, 6));
}

#[test]
fn one_pooled_buffer_survives_a_size_change_mid_session() {
    // A session: the window moves, shrinks, grows past the canvas, and the canvas itself changes
    // (monitor switch). The same buffer goes through all of it.
    let pool = FramePool::new();
    let steps: [(usize, usize, usize, usize, i64, i64); 8] = [
        (640, 360, 1280, 720, 100, 50), (640, 360, 1280, 720, 140, 90), (601, 333, 1280, 720, 0, 0),
        (1300, 740, 1280, 720, 0, 0), (200, 100, 1280, 720, -50, -20), (200, 100, 800, 600, 10, 10),
        (801, 601, 800, 600, 0, 0), (640, 360, 1280, 720, 100, 50),
    ];
    for (n, &(w, h, cw, ch, ax, ay)) in steps.iter().enumerate() {
        let (raw, stride) = test_frame(w, h, 1, n as u8);
        let mut buf = pool.take(cw * ch * 4);
        assert_eq!(buf.len(), cw * ch * 4);
        place_and_flip_into(&mut buf, &raw, w, h, stride, cw, ch, ax, ay);
        assert_eq!(buf, ref_place(&raw, w, h, stride, cw, ch, ax, ay), "step {n}");
        if w > cw || h > ch {
            scale_to_fit_and_flip_into(&mut buf, &raw, w, h, stride, cw, ch);
            assert_eq!(buf, ref_scale(&raw, w, h, stride, cw, ch), "scaled step {n}");
        }
        pool.give(buf);
    }
}

#[test]
fn frame_pool_reuses_buffers_and_stays_bounded() {
    let pool = FramePool::new();
    let first = pool.take(64);
    let ptr = first.as_ptr();
    pool.give(first);
    let again = pool.take(64);
    assert_eq!(again.as_ptr(), ptr, "a returned buffer of the same size is reused, not reallocated");
    assert_eq!(again.len(), 64);
    pool.give(again);
    let smaller = pool.take(16);
    assert_eq!(smaller.len(), 16);
    let bigger = pool.take(256);
    assert_eq!(bigger.len(), 256);
    for _ in 0..FramePool::CAP + 5 {
        pool.give(vec![0u8; 8]);
    }
    assert_eq!(pool.idle(), FramePool::CAP);
}

#[test]
fn a_frame_the_queue_drops_goes_back_to_the_pool() {
    let shared = RecFeederShared::new();
    for ts in 0..(REC_QUEUE_CAP as i64 + 2) {
        shared.push(RecFrameItem { bytes: vec![1u8; 32], ts });
    }
    assert_eq!(shared.frames.idle(), 2);
}

// Per-frame cost of the old and the new path. Run by hand:
//   cargo test --lib --release bench_frame_placement -- --ignored --nocapture
#[test]
#[ignore]
fn bench_frame_placement() {
    for (label, w, h) in [("1080p", 1920usize, 1080usize), ("4K", 3840, 2160)] {
        // Window half the canvas, placed off the origin: the multi-display placement path.
        let (fw, fh) = (w / 2, h / 2);
        let (raw, stride) = test_frame(fw, fh, 0, 5);
        let (ax, ay) = (w as i64 / 4, h as i64 / 4);
        let frames = 60;
        let t = Instant::now();
        for _ in 0..frames {
            std::hint::black_box(ref_place(&raw, fw, fh, stride, w, h, ax, ay));
        }
        let before = t.elapsed().as_secs_f64() * 1000.0 / frames as f64;
        let pool = FramePool::new();
        let t = Instant::now();
        for _ in 0..frames {
            let mut buf = pool.take(w * h * 4);
            place_and_flip_into(&mut buf, &raw, fw, fh, stride, w, h, ax, ay);
            std::hint::black_box(&buf);
            pool.give(buf);
        }
        let after = t.elapsed().as_secs_f64() * 1000.0 / frames as f64;
        // Full-size frame, the ordinary monitor path (no placement).
        let (raw2, stride2) = test_frame(w, h, 0, 6);
        let t = Instant::now();
        for _ in 0..frames {
            std::hint::black_box(crop_and_flip_rows_bottom_up(&raw2, w, h, stride2, 0, 0, w, h));
        }
        let mon_before = t.elapsed().as_secs_f64() * 1000.0 / frames as f64;
        let t = Instant::now();
        for _ in 0..frames {
            let mut buf = pool.take(w * h * 4);
            crop_and_flip_rows_bottom_up_into(&mut buf, &raw2, w, h, stride2, 0, 0, w, h);
            std::hint::black_box(&buf);
            pool.give(buf);
        }
        let mon_after = t.elapsed().as_secs_f64() * 1000.0 / frames as f64;
        println!("{label}: placement {before:.2} ms -> {after:.2} ms per frame; monitor {mon_before:.2} ms -> {mon_after:.2} ms per frame");
    }
}
