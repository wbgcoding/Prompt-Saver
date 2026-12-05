use super::*;

// ---------- Screen recording: recording engine core ----------
//
// Windows Graphics Capture (via the windows-capture crate) plus its own Media Foundation
// H.264 encoder. Three behaviours of the crate shape this design:
// - CaptureControl::stop() posts WM_QUIT to the capture thread and skips on_closed(), so the
//   encoder must be finalised before stop() is called, never inside on_closed().
// - CaptureControl::halt_handle() is the same flag stop() sets, not a pause; pause is
//   tracked with our own clock.
// - send_frame(&Frame) times video from WGC's per-frame timestamp, which keeps advancing
//   during a pause and bakes a frozen-frame gap into the output. send_frame_buffer(bytes,
//   own_timestamp) with a clock that stops while paused avoids that.
//
// Everything without a Windows-specific type lives outside the #[cfg(windows)] module so it
// stays unit-testable on any platform.

// The recording state machine: pure functions of the current phase, so the
// allowed transitions are testable without a capture session.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum RecPhase {
    Idle,
    Recording,
    Paused,
}
pub(crate) fn rec_can_start(phase: RecPhase) -> bool {
    phase == RecPhase::Idle
}
pub(crate) fn rec_can_pause(phase: RecPhase) -> bool {
    phase == RecPhase::Recording
}
pub(crate) fn rec_can_resume(phase: RecPhase) -> bool {
    phase == RecPhase::Paused
}
// The name the "recording-state" event carries; no session at all reads as idle.
pub(crate) fn rec_state_name(phase: Option<RecPhase>) -> &'static str {
    match phase {
        None | Some(RecPhase::Idle) => "idle",
        Some(RecPhase::Recording) => "recording",
        Some(RecPhase::Paused) => "paused",
    }
}
pub(crate) fn rec_can_finish(phase: RecPhase) -> bool {
    // stop and cancel are reachable from the same two phases.
    matches!(phase, RecPhase::Recording | RecPhase::Paused)
}

// The "active recording time" a pause must not advance, in 100ns ticks (the unit
// VideoEncoder::send_frame_buffer expects). Pure, so pause-freezes-time is testable without
// a real clock.
pub(crate) fn rec_clock_ticks(accumulated_ticks: i64, active_segment_elapsed_ticks: Option<i64>) -> i64 {
    accumulated_ticks.saturating_add(active_segment_elapsed_ticks.unwrap_or(0))
}

// rec-YYYY-MM-DD_HHMMSS.mp4, built from already-split components so the
// formatting is testable without touching the system clock.
pub(crate) fn rec_filename(year: i32, month: u32, day: u32, hour: u32, minute: u32, second: u32) -> String {
    format!("rec-{year:04}-{month:02}-{day:02}_{hour:02}{minute:02}{second:02}.mp4")
}

// True while any file of a take with this stem is still around: the mp4, a converted sibling
// (conversion deletes the mp4), a sidecar, or the first continuation part. The local-time stamp
// repeats at the clock's fall-back hour, and a taken stem would let the new take overwrite the
// kept take's mic and key sidecars or replace its converted file.
// Any continuation part of the take (`<stem>_part<N>.<ext>`), whichever of them are left: a
// user may have deleted part 2 and kept part 3.
pub(crate) fn has_continuation_part(dir: &Path, stem: &str) -> bool {
    let prefix = format!("{stem}_part");
    let Ok(entries) = fs::read_dir(dir) else { return false };
    entries.flatten().any(|e| {
        let name = e.file_name().to_string_lossy().to_string();
        name.strip_prefix(&prefix).is_some_and(|rest| rest.starts_with(|c: char| c.is_ascii_digit()))
    })
}

pub(crate) fn rec_stem_taken(dir: &Path, stem: &str) -> bool {
    let video = |name: String| VIDEO_FORMATS.iter().any(|ext| dir.join(format!("{name}.{ext}")).exists());
    video(stem.to_string())
        || has_continuation_part(dir, stem)
        || dir.join(format!("{stem}.mic.wav")).exists()
        || dir.join(format!("{stem}.{KEYS_SIDECAR_EXT}")).exists()
        || dir.join(format!("{stem}.{CAM_SIDECAR_EXT}")).exists()
}

// The first free name for a new recording: `name` itself, else the same name with -2, -3 ...
// before the extension. The one-second timestamp repeats when a take is stopped and the next
// one starts within the second, or when the clock steps back; the encoder truncates its output,
// so a taken name would silently overwrite a kept recording.
pub(crate) fn free_rec_path(dir: &Path, name: &str) -> PathBuf {
    let (stem, ext) = name.rsplit_once('.').unwrap_or((name, "mp4"));
    let first = dir.join(name);
    if !rec_stem_taken(dir, stem) {
        return first;
    }
    (2u32..)
        .map(|n| (n, dir.join(format!("{stem}-{n}.{ext}"))))
        .find(|(n, _)| !rec_stem_taken(dir, &format!("{stem}-{n}")))
        .map(|(_, p)| p)
        .unwrap_or(first)
}

// Instant-based wrapper around rec_clock_ticks: accumulates active time across
// pauses and converts to 100ns ticks.
pub(crate) struct RecordClock {
    pub(crate) paused: std::sync::atomic::AtomicBool,
    pub(crate) accumulated_ticks: std::sync::atomic::AtomicI64,
    pub(crate) segment_start: Mutex<Option<std::time::Instant>>,
}
impl RecordClock {
    pub(crate) fn new() -> Self {
        Self {
            paused: std::sync::atomic::AtomicBool::new(false),
            accumulated_ticks: std::sync::atomic::AtomicI64::new(0),
            segment_start: Mutex::new(Some(std::time::Instant::now())),
        }
    }
    pub(crate) fn is_paused(&self) -> bool {
        self.paused.load(std::sync::atomic::Ordering::SeqCst)
    }
    pub(crate) fn now_ticks(&self) -> i64 {
        // Both values are read under the segment lock: pause() moves the running span into
        // accumulated_ticks under the same lock, so reading outside it could count it twice.
        let seg = self.segment_start.lock().unwrap_or_else(|e| e.into_inner());
        let elapsed = seg.map(|t0| (t0.elapsed().as_nanos() / 100) as i64);
        rec_clock_ticks(self.accumulated_ticks.load(std::sync::atomic::Ordering::SeqCst), elapsed)
    }
    pub(crate) fn pause(&self) {
        if self.paused.swap(true, std::sync::atomic::Ordering::SeqCst) {
            return; // already paused
        }
        let mut seg = self.segment_start.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(t0) = seg.take() {
            let add = (t0.elapsed().as_nanos() / 100) as i64;
            self.accumulated_ticks.fetch_add(add, std::sync::atomic::Ordering::SeqCst);
        }
    }
    pub(crate) fn resume(&self) {
        if !self.paused.swap(false, std::sync::atomic::Ordering::SeqCst) {
            return; // was not paused
        }
        *self.segment_start.lock().unwrap_or_else(|e| e.into_inner()) = Some(std::time::Instant::now());
    }
}

// Pure byte-shuffle: crops to (crop_x, crop_y, crop_w, crop_h) within a possibly padded,
// top-down source (row spacing `stride`), copying into a tightly packed, bottom-up
// destination, which is what VideoEncoder::send_frame_buffer expects. A full-frame flip is
// this with the crop set to the whole frame; region recording uses a real sub-rectangle,
// since WGC always delivers the whole monitor. Independent of any capture-frame type, so it
// is unit-testable without a GPU.
#[allow(clippy::too_many_arguments)]
pub(crate) fn crop_and_flip_rows_bottom_up(
    raw: &[u8],
    src_width: usize,
    src_height: usize,
    stride: usize,
    crop_x: usize,
    crop_y: usize,
    crop_w: usize,
    crop_h: usize,
) -> Vec<u8> {
    let row_bytes = crop_w * 4;
    let mut out = vec![0u8; row_bytes * crop_h];
    // Only the part of the crop that lies inside the frame is copied; the rest stays black.
    let copy_w = crop_w.min(src_width.saturating_sub(crop_x));
    let copy_bytes = copy_w * 4;
    if copy_bytes == 0 {
        return out;
    }
    for row in 0..crop_h {
        let sy = crop_y + row;
        if sy >= src_height {
            break;
        }
        let src = sy * stride + crop_x * 4;
        if src + copy_bytes > raw.len() {
            break;
        }
        let dst_row = crop_h - 1 - row;
        let dst = dst_row * row_bytes;
        out[dst..dst + copy_bytes].copy_from_slice(&raw[src..src + copy_bytes]);
    }
    out
}

// Re-anchors a top-down BGRA frame of its live (width, height) into a fixed (target_w,
// target_h) top-down canvas at the top-left, black-padding what the smaller frame does not
// cover. Used when a Window target shrank mid-capture; a grown frame goes through
// scale_to_fit_frame_top_down instead, since cropping would cut off what grew past the canvas.
pub(crate) fn letterbox_frame_top_down(
    raw: &[u8], width: usize, height: usize, stride: usize, target_w: usize, target_h: usize,
) -> (Vec<u8>, usize) {
    let dst_stride = target_w * 4;
    let mut out = vec![0u8; dst_stride * target_h];
    let copy_w = width.min(target_w);
    let copy_h = height.min(target_h);
    for row in 0..copy_h {
        let src = row * stride;
        let dst = row * dst_stride;
        if src + copy_w * 4 > raw.len() {
            break; // defensive -- a stale row_pitch must not panic the capture thread
        }
        out[dst..dst + copy_w * 4].copy_from_slice(&raw[src..src + copy_w * 4]);
    }
    (out, dst_stride)
}

// When the live frame is bigger than the encoder's fixed canvas in either dimension, scale
// the whole frame down (aspect ratio preserved, nearest-neighbour: cheap enough for the
// capture thread and fine for the brief span of a live resize) and centre it, so nothing
// recorded is lost to a resize.
pub(crate) fn scale_to_fit_frame_top_down(
    raw: &[u8], width: usize, height: usize, stride: usize, target_w: usize, target_h: usize,
) -> (Vec<u8>, usize) {
    let dst_stride = target_w * 4;
    let mut out = vec![0u8; dst_stride * target_h];
    if width == 0 || height == 0 || target_w == 0 || target_h == 0 {
        return (out, dst_stride);
    }
    let scale = (target_w as f64 / width as f64).min(target_h as f64 / height as f64);
    let scaled_w = ((width as f64 * scale).round() as usize).clamp(1, target_w);
    let scaled_h = ((height as f64 * scale).round() as usize).clamp(1, target_h);
    let (off_x, off_y) = ((target_w - scaled_w) / 2, (target_h - scaled_h) / 2);
    for dy in 0..scaled_h {
        let sy = ((dy as f64 / scale) as usize).min(height - 1);
        let src_row = sy * stride;
        if src_row + width * 4 > raw.len() {
            break; // defensive -- a stale row_pitch must not panic the capture thread
        }
        let dst_row = (off_y + dy) * dst_stride + off_x * 4;
        for dx in 0..scaled_w {
            let sx = ((dx as f64 / scale) as usize).min(width - 1);
            let (s, d) = (src_row + sx * 4, dst_row + dx * 4);
            out[d..d + 4].copy_from_slice(&raw[s..s + 4]);
        }
    }
    (out, dst_stride)
}

// Places a top-down BGRA frame of its live (width, height) at (at_x, at_y) inside a fixed
// (canvas_w, canvas_h) top-down output buffer, black-padding what it does not cover and
// clipping whatever falls outside any edge. A multi-display canvas can start at a negative
// coordinate (a display left of or above the first), and a window dragged to the canvas edge
// can overhang it by a pixel or two; both are ordinary here. `letterbox_frame_top_down` is the
// (0, 0) case, kept under its own name because tests call it directly.
#[allow(clippy::too_many_arguments)]
pub(crate) fn place_frame_in_canvas(
    raw: &[u8], width: usize, height: usize, stride: usize,
    canvas_w: usize, canvas_h: usize, at_x: i64, at_y: i64,
) -> (Vec<u8>, usize) {
    let dst_stride = canvas_w * 4;
    let mut out = vec![0u8; dst_stride * canvas_h];
    for row in 0..height {
        let dy = at_y + row as i64;
        if dy < 0 || dy as usize >= canvas_h {
            continue;
        }
        let src = row * stride;
        // Clip horizontally: skip source columns that would land left of
        // x=0, then stop at the buffer's right edge.
        let src_x0 = if at_x < 0 { (-at_x) as usize } else { 0 };
        if src_x0 >= width {
            continue;
        }
        let dst_x0 = (at_x + src_x0 as i64).max(0) as usize;
        if dst_x0 >= canvas_w {
            continue;
        }
        let copy_w = (width - src_x0).min(canvas_w - dst_x0);
        if copy_w == 0 {
            continue;
        }
        let src_off = src + src_x0 * 4;
        if src_off + copy_w * 4 > raw.len() {
            continue; // defensive -- a stale row_pitch must not panic the capture thread
        }
        let dst_off = (dy as usize) * dst_stride + dst_x0 * 4;
        out[dst_off..dst_off + copy_w * 4].copy_from_slice(&raw[src_off..src_off + copy_w * 4]);
    }
    (out, dst_stride)
}

// The in-place variants below write the final bottom-up output (what
// VideoEncoder::send_frame_buffer expects) straight into a caller-owned buffer, so a
// recording needs one reusable buffer per frame instead of a zero-filled top-down canvas plus
// a second zero-filled flipped copy. The buffer is only resized when the output size changes
// (a window resize, a monitor switch); every byte is then either copied from the source or
// cleared, so stale content from the previous frame can never show through. Only the margins
// (rows and columns the source does not cover) are cleared, never the whole frame. Each is
// byte-identical to the allocating pipeline it replaces:
//   place_and_flip_into        == place_frame_in_canvas + full-frame crop_and_flip_rows_bottom_up
//   letterbox_and_flip_into    == letterbox_frame_top_down + full-frame crop_and_flip_rows_bottom_up
//   scale_to_fit_and_flip_into == scale_to_fit_frame_top_down + full-frame crop_and_flip_rows_bottom_up
//   crop_and_flip_rows_bottom_up_into == crop_and_flip_rows_bottom_up
// They are meant for the capture handler, which owns the per-session buffers.

// Sets the buffer's length to `len`; any byte it keeps from an earlier frame is overwritten
// or cleared by the caller before the buffer is used.
fn prepare_frame_buf(out: &mut Vec<u8>, len: usize) {
    if out.len() > len {
        out.truncate(len);
    } else if out.len() < len {
        out.resize(len, 0);
    }
}

// One output row: black up to `x` bytes, the source bytes, black to the end of the row.
fn write_row_with_margins(dst_row: &mut [u8], x: usize, src: &[u8]) {
    let end = x + src.len();
    dst_row[..x].fill(0);
    dst_row[x..end].copy_from_slice(src);
    dst_row[end..].fill(0);
}

#[allow(dead_code)]
#[allow(clippy::too_many_arguments)]
pub(crate) fn crop_and_flip_rows_bottom_up_into(
    out: &mut Vec<u8>,
    raw: &[u8],
    src_width: usize,
    src_height: usize,
    stride: usize,
    crop_x: usize,
    crop_y: usize,
    crop_w: usize,
    crop_h: usize,
) {
    let row_bytes = crop_w * 4;
    prepare_frame_buf(out, row_bytes * crop_h);
    let copy_bytes = crop_w.min(src_width.saturating_sub(crop_x)) * 4;
    if copy_bytes == 0 {
        out.fill(0);
        return;
    }
    // Rows are taken from the top of the crop until the first one the source cannot supply;
    // that row and everything below it stay black.
    let mut valid_rows = 0;
    for row in 0..crop_h {
        let sy = crop_y + row;
        let src = sy * stride + crop_x * 4;
        if sy >= src_height || src + copy_bytes > raw.len() {
            break;
        }
        let dst = (crop_h - 1 - row) * row_bytes;
        out[dst..dst + copy_bytes].copy_from_slice(&raw[src..src + copy_bytes]);
        out[dst + copy_bytes..dst + row_bytes].fill(0);
        valid_rows = row + 1;
    }
    out[..(crop_h - valid_rows) * row_bytes].fill(0);
}

// Places a top-down BGRA frame at (at_x, at_y) inside a (canvas_w, canvas_h) canvas, clipping
// whatever falls outside any edge, and writes the canvas bottom-up into `out`.
#[allow(dead_code)]
#[allow(clippy::too_many_arguments)]
pub(crate) fn place_and_flip_into(
    out: &mut Vec<u8>,
    raw: &[u8], width: usize, height: usize, stride: usize,
    canvas_w: usize, canvas_h: usize, at_x: i64, at_y: i64,
) {
    let dst_stride = canvas_w * 4;
    prepare_frame_buf(out, dst_stride * canvas_h);
    if dst_stride == 0 {
        return;
    }
    let src_x0 = if at_x < 0 { (-at_x) as usize } else { 0 };
    let dst_x0 = (at_x + src_x0 as i64).max(0) as usize;
    let copy_w = if src_x0 >= width || dst_x0 >= canvas_w { 0 } else { (width - src_x0).min(canvas_w - dst_x0) };
    for (i, dst_row) in out.chunks_exact_mut(dst_stride).enumerate() {
        let canvas_row = (canvas_h - 1 - i) as i64;
        let src_row = canvas_row - at_y;
        let src_off = if src_row >= 0 && (src_row as usize) < height && copy_w > 0 {
            let off = src_row as usize * stride + src_x0 * 4;
            // defensive -- a stale row_pitch must not panic the capture thread
            (off + copy_w * 4 <= raw.len()).then_some(off)
        } else {
            None
        };
        match src_off {
            Some(off) => write_row_with_margins(dst_row, dst_x0 * 4, &raw[off..off + copy_w * 4]),
            None => dst_row.fill(0),
        }
    }
}

// The (0, 0) case of place_and_flip_into: a live frame that shrank is re-anchored top-left
// and black-padded.
#[allow(dead_code)]
pub(crate) fn letterbox_and_flip_into(
    out: &mut Vec<u8>, raw: &[u8], width: usize, height: usize, stride: usize, target_w: usize, target_h: usize,
) {
    place_and_flip_into(out, raw, width, height, stride, target_w, target_h, 0, 0);
}

// scale_to_fit_frame_top_down, written bottom-up into `out`.
#[allow(dead_code)]
pub(crate) fn scale_to_fit_and_flip_into(
    out: &mut Vec<u8>, raw: &[u8], width: usize, height: usize, stride: usize, target_w: usize, target_h: usize,
) {
    let dst_stride = target_w * 4;
    prepare_frame_buf(out, dst_stride * target_h);
    if width == 0 || height == 0 || target_w == 0 || target_h == 0 {
        out.fill(0);
        return;
    }
    let scale = (target_w as f64 / width as f64).min(target_h as f64 / height as f64);
    let scaled_w = ((width as f64 * scale).round() as usize).clamp(1, target_w);
    let scaled_h = ((height as f64 * scale).round() as usize).clamp(1, target_h);
    let (off_x, off_y) = ((target_w - scaled_w) / 2, (target_h - scaled_h) / 2);
    for (i, dst_row) in out.chunks_exact_mut(dst_stride).enumerate() {
        let top_down_row = target_h - 1 - i;
        if top_down_row < off_y || top_down_row >= off_y + scaled_h {
            dst_row.fill(0);
            continue;
        }
        let dy = top_down_row - off_y;
        let sy = ((dy as f64 / scale) as usize).min(height - 1);
        let src_row = sy * stride;
        if src_row + width * 4 > raw.len() {
            dst_row.fill(0); // defensive -- a stale row_pitch must not panic the capture thread
            continue;
        }
        dst_row[..off_x * 4].fill(0);
        for dx in 0..scaled_w {
            let sx = ((dx as f64 / scale) as usize).min(width - 1);
            let (s, d) = (src_row + sx * 4, (off_x + dx) * 4);
            dst_row[d..d + 4].copy_from_slice(&raw[s..s + 4]);
        }
        dst_row[(off_x + scaled_w) * 4..].fill(0);
    }
}

// Recycled frame buffers for one recording. The capture callback takes a buffer per frame, the
// feeder gives it back once the encoder has read it; a buffer is only reallocated when the
// output size changes. Bounded, so a feeder that never gives buffers back (or a stalled
// encoder) cannot make it grow: past the cap a returned buffer is simply freed.
#[allow(dead_code)]
pub(crate) struct FramePool {
    free: Mutex<Vec<Vec<u8>>>,
}
#[allow(dead_code)]
impl FramePool {
    // The queue, the frame the capture callback is filling, the one the feeder is encoding and
    // the held last frame.
    pub(crate) const CAP: usize = REC_QUEUE_CAP + 3;

    pub(crate) fn new() -> Self {
        Self { free: Mutex::new(Vec::new()) }
    }
    // A buffer of exactly `len` bytes with unspecified content: the `*_into` writers above
    // overwrite or clear every byte of it.
    pub(crate) fn take(&self, len: usize) -> Vec<u8> {
        let mut buf = self.free.lock().unwrap_or_else(|e| e.into_inner()).pop().unwrap_or_default();
        prepare_frame_buf(&mut buf, len);
        buf
    }
    // How many buffers are waiting to be reused.
    pub(crate) fn idle(&self) -> usize {
        self.free.lock().unwrap_or_else(|e| e.into_inner()).len()
    }
    pub(crate) fn give(&self, buf: Vec<u8>) {
        let mut free = self.free.lock().unwrap_or_else(|e| e.into_inner());
        if free.len() < Self::CAP {
            free.push(buf);
        }
    }
}

// The combined-display rectangle (the default recording canvas for a Window target), from
// the Windows desktop-geometry metrics: a four-integer query that is already the union of
// every display.
#[cfg(windows)]
pub(crate) fn virtual_screen_bounds() -> Result<(i32, i32, u32, u32), String> {
    #[link(name = "user32")]
    extern "system" {
        fn GetSystemMetrics(index: i32) -> i32;
    }
    const SM_XVIRTUALSCREEN: i32 = 76;
    const SM_YVIRTUALSCREEN: i32 = 77;
    const SM_CXVIRTUALSCREEN: i32 = 78;
    const SM_CYVIRTUALSCREEN: i32 = 79;
    let (x, y, w, h) = unsafe {
        (
            GetSystemMetrics(SM_XVIRTUALSCREEN),
            GetSystemMetrics(SM_YVIRTUALSCREEN),
            GetSystemMetrics(SM_CXVIRTUALSCREEN),
            GetSystemMetrics(SM_CYVIRTUALSCREEN),
        )
    };
    if w <= 0 || h <= 0 {
        return Err("could not read the combined display size".to_string());
    }
    Ok((x, y, w as u32, h as u32))
}

// Whether an output size of (w, h) is small enough to attempt, guarding against the memory
// cost (and possible refusal) of a very large combined-display output. build_encoder is still
// tried on top and can still fail.
pub(crate) fn canvas_within_ceiling(w: u32, h: u32, ceiling_w: u32, ceiling_h: u32) -> bool {
    w <= ceiling_w && h <= ceiling_h
}

// A value from an imported settings file or a manual edit can be anything; any string that
// is not one of the three known modes falls back to the most conservative one ("window").
pub(crate) fn sanitize_canvas_mode(raw: &str) -> &'static str {
    match raw {
        "monitor" => "monitor",
        "all" => "all",
        _ => "window",
    }
}

// Largest width and height, in pixels, the recording canvas may reach. A set
// of screens wider than this falls back to the screen the window is on.
pub(crate) const REC_CANVAS_MAX_PX: u32 = 8192;

// How much of one 1-second watch tick counts as recorded time.
pub(crate) fn active_tick_secs(paused: bool) -> u64 {
    if paused { 0 } else { 1 }
}

// Seconds between two free-space checks of the destination drive. The hard stop leaves a quarter
// of the warning threshold, so the gap must stay short enough that the highest bitrate cannot
// write that much between two checks and fill the drive before the stop fires.
pub(crate) const DISK_CHECK_SECS: u64 = 2;

// Pure predicate for the two safety nets (recMaxMin and recMaxMb, 0 = off), free of
// the watch thread's sleep loop so it is testable without a real recording.
pub(crate) fn recording_limit_reached(elapsed_secs: u64, file_len: u64, max_min: f64, max_mb: f64) -> bool {
    let by_time = max_min > 0.0 && elapsed_secs >= (max_min * 60.0) as u64;
    let by_size = max_mb > 0.0 && file_len >= (max_mb * 1024.0 * 1024.0) as u64;
    by_time || by_size
}

// The bounds of the display a window (rect as left, top, right, bottom) is mostly on, the
// "display the window is on" fallback tier; uses the same Win32 lookup as resolve_region_monitor.
// The whole rect is looked up, not its corner: a maximized window overhangs its display by the
// frame width, so its corner can lie on the neighbouring display.
#[cfg(windows)]
pub(crate) fn monitor_rect_for_window(rect: (i32, i32, i32, i32)) -> Option<(i32, i32, u32, u32)> {
    let (l, t, r, b) = rect;
    let (w, h) = (r.saturating_sub(l).max(1), b.saturating_sub(t).max(1));
    let (hmon, ..) = resolve_region_monitor(l, t, w as u32, h as u32).ok()?;
    let (left, top, right, bottom) = monitor_bounds(hmon as isize)?;
    Some((left, top, (right - left).max(1) as u32, (bottom - top).max(1) as u32))
}

// The part of a frame placed at (at_x, at_y) that lands on the canvas, as (x, y, w, h), or
// None. The used-area crop built from these must stay inside the encoded picture, or ffmpeg
// refuses the crop.
pub(crate) fn visible_canvas_rect(at_x: i64, at_y: i64, width: usize, height: usize, canvas_w: usize, canvas_h: usize) -> Option<(u32, u32, u32, u32)> {
    let x0 = at_x.max(0);
    let y0 = at_y.max(0);
    let x1 = (at_x + width as i64).min(canvas_w as i64);
    let y1 = (at_y + height as i64).min(canvas_h as i64);
    if x1 <= x0 || y1 <= y0 {
        return None;
    }
    Some((x0 as u32, y0 as u32, (x1 - x0) as u32, (y1 - y0) as u32))
}

// Tracks the union of every placed frame's rectangle, so the post-capture crop knows the
// smallest rectangle containing everything shown, not the full output size (mostly black
// once it covers every display). Four AtomicU32s rather than a Mutex<Rect>:
// on_frame_arrived runs on the capture thread and must never block behind a lock a slow
// reader holds.
pub(crate) struct UsedAreaTracker {
    pub(crate) min_x: std::sync::atomic::AtomicU32,
    pub(crate) min_y: std::sync::atomic::AtomicU32,
    pub(crate) max_x: std::sync::atomic::AtomicU32, // exclusive (x + w)
    pub(crate) max_y: std::sync::atomic::AtomicU32, // exclusive (y + h)
    pub(crate) seen: std::sync::atomic::AtomicBool,
}
impl UsedAreaTracker {
    pub(crate) fn new() -> Self {
        Self {
            min_x: std::sync::atomic::AtomicU32::new(u32::MAX),
            min_y: std::sync::atomic::AtomicU32::new(u32::MAX),
            max_x: std::sync::atomic::AtomicU32::new(0),
            max_y: std::sync::atomic::AtomicU32::new(0),
            seen: std::sync::atomic::AtomicBool::new(false),
        }
    }
    // (x, y) is the frame's top-left placement in output coordinates
    // (already clamped by the caller), (w, h) its size.
    pub(crate) fn update(&self, x: u32, y: u32, w: u32, h: u32) {
        use std::sync::atomic::Ordering::Relaxed;
        self.min_x.fetch_min(x, Relaxed);
        self.min_y.fetch_min(y, Relaxed);
        self.max_x.fetch_max(x + w, Relaxed);
        self.max_y.fetch_max(y + h, Relaxed);
        self.seen.store(true, Relaxed);
    }
    // The union rectangle over every update() call so far, or None if there
    // was never one.
    pub(crate) fn get(&self) -> Option<(u32, u32, u32, u32)> {
        use std::sync::atomic::Ordering::Relaxed;
        if !self.seen.load(Relaxed) {
            return None;
        }
        let (min_x, min_y) = (self.min_x.load(Relaxed), self.min_y.load(Relaxed));
        let (max_x, max_y) = (self.max_x.load(Relaxed), self.max_y.load(Relaxed));
        Some((min_x, min_y, max_x.saturating_sub(min_x), max_y.saturating_sub(min_y)))
    }
}

// `recBitrateKbps` is the rate for a full-canvas recording, so when the canvas is larger than
// the window (the every-display case) the bitrate is scaled down by the fraction the window
// occupies, or a small window on a huge canvas would spend its budget on black pixels. It is
// floored well above zero and never scaled up past the configured value.
pub(crate) fn scale_bitrate_to_used_area(full_canvas_kbps: u32, used_w: u32, used_h: u32, canvas_w: u32, canvas_h: u32) -> u32 {
    if canvas_w == 0 || canvas_h == 0 {
        return full_canvas_kbps;
    }
    let fraction = (used_w as f64 * used_h as f64) / (canvas_w as f64 * canvas_h as f64);
    ((full_canvas_kbps as f64 * fraction).round() as u32).clamp(500, full_canvas_kbps)
}

// ---------- Screen recording: audio (loopback + microphone) ----------
//
// windows-capture's VideoEncoder accepts an AAC audio track (AudioSettingsBuilder,
// send_audio_buffer) but does not capture audio. That is plain WASAPI (system loopback on
// the default render endpoint, the microphone on the default or a chosen capture endpoint),
// converted to this fixed target format before it reaches the encoder, so only the capture
// side adapts to a device's native format.
pub(crate) const REC_AUDIO_SAMPLE_RATE: u32 = 48_000;
pub(crate) const REC_AUDIO_CHANNELS: u32 = 2;

// f32 sample in [-1.0, 1.0] (WASAPI's shared-mode mix format is virtually
// always IEEE float) -> i16 PCM, hard-clipped rather than wrapped.
pub(crate) fn audio_f32_to_i16(sample: f32) -> i16 {
    (sample.clamp(-1.0, 1.0) * i16::MAX as f32).round() as i16
}

// Down/up-mixes interleaved f32 packets from `in_channels` to `out_channels` (mono -> stereo
// duplicates the channel; N>2 -> stereo keeps the first two) and resamples to `out_rate` with
// linear interpolation, which is adequate for speech and system audio. One instance lives per
// capture thread and carries its position across packets: the output frame count follows the
// rate ratio exactly over a long take, and the interpolation runs through each packet boundary
// from the previous packet's last frame. Returns interleaved i16 PCM at `out_channels`/`out_rate`.
pub(crate) struct AudioResampler {
    in_channels: u32,
    in_rate: u32,
    out_channels: u32,
    out_rate: u32,
    // Output frames produced and input frames consumed in earlier packets: the next output
    // frame sits at source position out_count * in_rate / out_rate, exact in integers.
    out_count: u64,
    consumed: u64,
    prev: Vec<f32>,
}

impl AudioResampler {
    pub(crate) fn new(in_channels: u32, in_rate: u32, out_channels: u32, out_rate: u32) -> Self {
        Self { in_channels, in_rate, out_channels, out_rate, out_count: 0, consumed: 0, prev: Vec::new() }
    }

    pub(crate) fn convert(&mut self, samples: &[f32]) -> Vec<i16> {
        if self.in_channels == 0 || self.out_channels == 0 || self.in_rate == 0 || self.out_rate == 0 {
            return Vec::new();
        }
        let oc_n = self.out_channels as usize;
        let in_frames = samples.len() / self.in_channels as usize;
        // Channel-adapt first, in f32, one row per output channel.
        let mut adapted = vec![0f32; in_frames * oc_n];
        for frame in 0..in_frames {
            for oc in 0..oc_n {
                let ic = if self.in_channels == 1 { 0 } else { oc.min(self.in_channels as usize - 1) };
                adapted[frame * oc_n + oc] = samples[frame * self.in_channels as usize + ic];
            }
        }
        if self.in_rate == self.out_rate {
            return adapted.into_iter().map(audio_f32_to_i16).collect();
        }
        if in_frames == 0 {
            return Vec::new();
        }
        let mut out = Vec::new();
        loop {
            let num = self.out_count * self.in_rate as u64;
            let i0 = (num / self.out_rate as u64) as i64 - self.consumed as i64;
            // The pair (i0, i0 + 1) must both be known; the rest waits for the next packet.
            if i0 + 1 > in_frames as i64 - 1 {
                break;
            }
            let frac = (num % self.out_rate as u64) as f32 / self.out_rate as f32;
            for oc in 0..oc_n {
                let a = if i0 < 0 { self.prev[oc] } else { adapted[i0 as usize * oc_n + oc] };
                let b = adapted[(i0 + 1) as usize * oc_n + oc];
                out.push(audio_f32_to_i16(a + (b - a) * frac));
            }
            self.out_count += 1;
        }
        self.consumed += in_frames as u64;
        self.prev = adapted[(in_frames - 1) * oc_n..].to_vec();
        out
    }
}

// One packet through a fresh resampler, for the tests that only look at a single buffer.
#[cfg(test)]
pub(crate) fn audio_convert_to_target(
    samples: &[f32],
    in_channels: u32,
    in_rate: u32,
    out_channels: u32,
    out_rate: u32,
) -> Vec<i16> {
    AudioResampler::new(in_channels, in_rate, out_channels, out_rate).convert(samples)
}

// Sums two equal-length interleaved i16 buffers (both sources active) with saturating
// addition: clipping on loud combined peaks is less objectionable than wraparound noise.
pub(crate) fn audio_mix_i16(a: &[i16], b: &[i16]) -> Vec<i16> {
    a.iter().zip(b.iter()).map(|(&x, &y)| x.saturating_add(y)).collect()
}

// Minimal MP4 box walker, used only to measure each track's declared duration for the
// audio/video drift check below; the file's box tree carries the answer, so no extra
// dependency or Media Foundation reader is needed.
#[cfg(test)]
pub(crate) fn mp4_child_boxes(data: &[u8]) -> Vec<(String, std::ops::Range<usize>)> {
    let mut out = Vec::new();
    let mut i = 0usize;
    while i + 8 <= data.len() {
        let size32 = u32::from_be_bytes(data[i..i + 4].try_into().unwrap()) as u64;
        let typ = String::from_utf8_lossy(&data[i + 4..i + 8]).into_owned();
        let (header_len, box_size) = if size32 == 1 {
            if i + 16 > data.len() {
                break;
            }
            (16usize, u64::from_be_bytes(data[i + 8..i + 16].try_into().unwrap()))
        } else if size32 == 0 {
            (8usize, (data.len() - i) as u64)
        } else {
            (8usize, size32)
        };
        if box_size < header_len as u64 || box_size > (data.len() - i) as u64 {
            break;
        }
        let end = i + box_size as usize;
        if end <= i {
            break;
        }
        out.push((typ, (i + header_len)..end));
        i = end;
    }
    out
}

// Descends `path` (e.g. ["moov", "trak"]), fanning out at every level with more than one
// match (two "trak" boxes once audio is on); returns every leaf box matching the full path,
// in file order.
#[cfg(test)]
#[allow(clippy::single_range_in_vec_init)] // a Vec<Range> search scope, not an index list
pub(crate) fn mp4_find_path(data: &[u8], path: &[&str]) -> Vec<std::ops::Range<usize>> {
    let mut current = vec![0..data.len()];
    for name in path {
        let mut next = Vec::new();
        for range in &current {
            for (typ, r) in mp4_child_boxes(&data[range.clone()]) {
                if typ == *name {
                    next.push((range.start + r.start)..(range.start + r.end));
                }
            }
        }
        current = next;
    }
    current
}

// Handler-type fourCC per track (moov/trak/mdia/hdlr), e.g. "vide"/"soun", to verify which
// declared duration in mp4_track_durations_secs belongs to which stream instead of assuming
// trak order.
#[cfg(test)]
pub(crate) fn mp4_track_handler_types(data: &[u8]) -> Vec<String> {
    let mut out = Vec::new();
    for trak in mp4_find_path(data, &["moov", "trak"]) {
        let trak_bytes = &data[trak.clone()];
        let Some(hdlr) = mp4_find_path(trak_bytes, &["mdia", "hdlr"]).into_iter().next() else { continue };
        let b = &trak_bytes[hdlr];
        if b.len() >= 12 {
            out.push(String::from_utf8_lossy(&b[8..12]).into_owned());
        }
    }
    out
}

// One track's declared duration in seconds, from its mdhd box (moov/trak/mdia/mdhd). Version
// 0 uses 32-bit fields, version 1 64-bit creation/modification/duration with a 32-bit
// timescale.
#[cfg(test)]
pub(crate) fn mp4_track_durations_secs(data: &[u8]) -> Vec<f64> {
    let mut out = Vec::new();
    for trak in mp4_find_path(data, &["moov", "trak"]) {
        let trak_bytes = &data[trak.clone()];
        let Some(mdhd) = mp4_find_path(trak_bytes, &["mdia", "mdhd"]).into_iter().next() else { continue };
        let b = &trak_bytes[mdhd];
        if b.is_empty() {
            continue;
        }
        let version = b[0];
        let (timescale, duration) = if version == 0 && b.len() >= 20 {
            let timescale = u32::from_be_bytes(b[12..16].try_into().unwrap()) as u64;
            let duration = u32::from_be_bytes(b[16..20].try_into().unwrap()) as u64;
            (timescale, duration)
        } else if version == 1 && b.len() >= 32 {
            let timescale = u32::from_be_bytes(b[20..24].try_into().unwrap()) as u64;
            let duration = u64::from_be_bytes(b[24..32].try_into().unwrap());
            (timescale, duration)
        } else {
            continue;
        };
        if timescale > 0 {
            out.push(duration as f64 / timescale as f64);
        }
    }
    out
}

// Producer (a WASAPI capture thread) / consumer (the feeder's fixed-cadence audio tick)
// queue of converted interleaved i16 PCM in the target format above. Capped at 2s so a
// capture thread that gets ahead does not grow it without bound; audio arrives in small,
// frequent bursts, so that is generous.
pub(crate) struct AudioQueueShared {
    pub(crate) samples: Mutex<std::collections::VecDeque<i16>>,
    pub(crate) lost: std::sync::atomic::AtomicBool,
    // The rec bar's mute buttons flip this instead of stopping the WASAPI capture thread: push()
    // stops feeding the queue while it is set and drain()'s zero-pad on underflow turns the muted
    // span into real silence, with no change to timing.
    pub(crate) muted: std::sync::atomic::AtomicBool,
}
impl AudioQueueShared {
    pub(crate) fn new() -> Self {
        Self {
            samples: Mutex::new(std::collections::VecDeque::new()),
            lost: std::sync::atomic::AtomicBool::new(false),
            muted: std::sync::atomic::AtomicBool::new(false),
        }
    }
    pub(crate) fn push(&self, chunk: &[i16]) {
        if self.muted.load(std::sync::atomic::Ordering::Relaxed) {
            return;
        }
        let cap = (REC_AUDIO_SAMPLE_RATE * REC_AUDIO_CHANNELS * 2) as usize; // ~2s
        let mut q = self.samples.lock().unwrap_or_else(|e| e.into_inner());
        q.extend(chunk.iter().copied());
        while q.len() > cap {
            q.pop_front();
        }
    }
    pub(crate) fn set_muted(&self, muted: bool) {
        self.muted.store(muted, std::sync::atomic::Ordering::Relaxed);
    }
    pub(crate) fn is_muted(&self) -> bool {
        self.muted.load(std::sync::atomic::Ordering::Relaxed)
    }
    // Drains exactly `n` samples, zero-padding with silence if fewer are available: the tick
    // must never block or shrink, to keep the encoder's monotonic audio clock in step with wall
    // time.
    pub(crate) fn drain(&self, n: usize) -> Vec<i16> {
        let mut q = self.samples.lock().unwrap_or_else(|e| e.into_inner());
        let mut out = Vec::with_capacity(n);
        for _ in 0..n {
            out.push(q.pop_front().unwrap_or(0));
        }
        out
    }
    // Takes at most `max` queued samples without padding, a whole number of frames, for the
    // last write at stop time: silence added there would lengthen the track.
    pub(crate) fn drain_available(&self, max: usize) -> Vec<i16> {
        let mut q = self.samples.lock().unwrap_or_else(|e| e.into_inner());
        let ch = REC_AUDIO_CHANNELS as usize;
        let n = q.len().min(max) / ch * ch;
        q.drain(..n).collect()
    }
    pub(crate) fn mark_lost(&self) {
        self.lost.store(true, std::sync::atomic::Ordering::Relaxed);
    }
    pub(crate) fn is_lost(&self) -> bool {
        self.lost.load(std::sync::atomic::Ordering::Relaxed)
    }
    // Discards what is queued. Called once, when the first video frame arrives, to throw away
    // audio captured during WGC's startup latency (a few hundred ms). Audio ticking starts with
    // the feeder thread, well before any video, so without this the audio "time zero" would
    // precede video's (the first frame's timestamp) and the audio track would run ~0.3s longer.
    pub(crate) fn clear(&self) {
        self.samples.lock().unwrap_or_else(|e| e.into_inner()).clear();
    }
}

// A same-stem "<name>.mic.wav" sidecar for the microphone track when a recording captures
// both system and mic audio. The encoder (windows-capture's VideoEncoder) cannot write a
// second selectable audio stream, and a custom Media Foundation sink writer would put risk
// on the stabilised recording engine. So capture writes one AAC track (system, when present)
// into the mp4 and the second source goes to this PCM sidecar; the editor muxes the two into
// a two-track mp4 the first time it opens the recording (see video_editor::mux_mic_track).
// The RIFF/WAVE header is hand-rolled: the format is small and fixed (mono/stereo 16-bit PCM).
// It is 80 bytes: RIFF, WAVE, a 28-byte JUNK chunk (room for a 64-bit size table), fmt,
// data. Up to 4 GiB the file is an ordinary WAV (readers skip the JUNK); past that finish()
// turns the same bytes into an RF64 file whose JUNK chunk becomes the ds64 table.
pub(crate) const REC_WAV_HEADER_BYTES: u64 = 80;
const REC_WAV_DATA_SIZE_OFFSET: u64 = 76;

pub(crate) struct RecWavWriter {
    pub(crate) file: fs::File,
    pub(crate) data_bytes: u64,
    block_align: u16,
}
impl RecWavWriter {
    pub(crate) fn create(path: &Path, sample_rate: u32, channels: u16) -> std::io::Result<Self> {
        use std::io::Write;
        let mut file = fs::File::create(path)?;
        let bits_per_sample: u16 = 16;
        let block_align = channels * (bits_per_sample / 8);
        let byte_rate = sample_rate * block_align as u32;
        file.write_all(b"RIFF")?;
        file.write_all(&0u32.to_le_bytes())?; // patched by finish()
        file.write_all(b"WAVE")?;
        file.write_all(b"JUNK")?;
        file.write_all(&28u32.to_le_bytes())?;
        file.write_all(&[0u8; 28])?; // becomes the ds64 table past 4 GiB
        file.write_all(b"fmt ")?;
        file.write_all(&16u32.to_le_bytes())?;
        file.write_all(&1u16.to_le_bytes())?; // PCM
        file.write_all(&channels.to_le_bytes())?;
        file.write_all(&sample_rate.to_le_bytes())?;
        file.write_all(&byte_rate.to_le_bytes())?;
        file.write_all(&block_align.to_le_bytes())?;
        file.write_all(&bits_per_sample.to_le_bytes())?;
        file.write_all(b"data")?;
        file.write_all(&0u32.to_le_bytes())?; // patched by finish()
        Ok(Self { file, data_bytes: 0, block_align })
    }
    pub(crate) fn write_samples(&mut self, samples: &[i16]) -> std::io::Result<()> {
        use std::io::Write;
        // One write per chunk: a WriteFile call per sample (about 96000 a second) is more than a
        // slow disk or a scanning virus guard can keep up with.
        let mut bytes = Vec::with_capacity(samples.len() * 2);
        for s in samples {
            bytes.extend_from_slice(&s.to_le_bytes());
        }
        self.file.write_all(&bytes)?;
        self.data_bytes = self.data_bytes.saturating_add(samples.len() as u64 * 2);
        Ok(())
    }
    // Seeks back to patch the placeholder sizes once the real total is known; streamed WAV puts
    // its length in the header, so it cannot be written until the last sample landed.
    pub(crate) fn finish(mut self) -> std::io::Result<()> {
        use std::io::{Seek, SeekFrom, Write};
        // Everything after the first 8 bytes: the header minus RIFF and its size, plus the data.
        let riff_size = (REC_WAV_HEADER_BYTES - 8).saturating_add(self.data_bytes);
        if riff_size <= u32::MAX as u64 {
            self.file.seek(SeekFrom::Start(4))?;
            self.file.write_all(&(riff_size as u32).to_le_bytes())?;
            self.file.seek(SeekFrom::Start(REC_WAV_DATA_SIZE_OFFSET))?;
            self.file.write_all(&(self.data_bytes as u32).to_le_bytes())?;
        } else {
            let samples = self.data_bytes / self.block_align.max(1) as u64;
            self.file.seek(SeekFrom::Start(0))?;
            self.file.write_all(b"RF64")?;
            self.file.write_all(&u32::MAX.to_le_bytes())?; // the real size lives in ds64
            self.file.seek(SeekFrom::Start(12))?;
            self.file.write_all(b"ds64")?;
            self.file.seek(SeekFrom::Start(20))?;
            self.file.write_all(&riff_size.to_le_bytes())?;
            self.file.write_all(&self.data_bytes.to_le_bytes())?;
            self.file.write_all(&samples.to_le_bytes())?;
            self.file.write_all(&0u32.to_le_bytes())?; // no extra size table entries
            self.file.seek(SeekFrom::Start(REC_WAV_DATA_SIZE_OFFSET))?;
            self.file.write_all(&u32::MAX.to_le_bytes())?;
        }
        Ok(())
    }
}

// The video a sidecar named "<stem>.<something>" belongs to. A recording is captured as mp4
// but a format conversion leaves "<stem>.webm" (or gif, avi) beside the same sidecars, so an
// existing sibling of any video format wins and the mp4 name is the answer when none exists.
fn sidecar_owner_video(path: &Path, stem: &str) -> PathBuf {
    for ext in VIDEO_FORMATS {
        let candidate = path.with_file_name(format!("{stem}.{ext}"));
        if candidate.is_file() {
            return candidate;
        }
    }
    path.with_file_name(format!("{stem}.mp4"))
}

// The video sibling of a "<name>.mic.wav" sidecar, or None if `path` is not one.
pub(crate) fn mic_sidecar_video_path(path: &Path) -> Option<PathBuf> {
    let name = path.file_name()?.to_str()?;
    let stem = name.strip_suffix(".mic.wav")?;
    Some(sidecar_owner_video(path, stem))
}

// The video sibling of a "<name>.keys.json" sidecar, or None. Same shape as
// mic_sidecar_video_path, kept free of the keylog module (and its cfg(windows) gate)
// because the stale-recordings sweep must reason about `.keys.json` on every target;
// otherwise the sweep would treat a key-overlay sidecar as unreferenced and delete it from
// under a kept recording once it aged past the stale window.
pub(crate) fn keys_sidecar_video_path(path: &Path) -> Option<PathBuf> {
    let name = path.file_name()?.to_str()?;
    let stem = name.strip_suffix(".keys.json")?;
    Some(sidecar_owner_video(path, stem))
}

pub(crate) const REC_QUEUE_CAP: usize = 4; // bounded frame queue -- drop-oldest once the feeder falls behind

pub(crate) struct RecFrameItem {
    pub(crate) bytes: Vec<u8>,
    pub(crate) ts: i64,
}

// Shared between the WGC capture callback (producer) and the encoder feeder thread
// (consumer). windows-capture's own channel to its transcode thread is unbounded and
// un-instrumentable, so a slow encoder must be caught here: a full queue drops the oldest
// frame rather than block the capture callback (and with it the desktop compositor).
// Dropped frames are counted and logged.
pub(crate) struct RecFeederShared {
    pub(crate) queue: Mutex<std::collections::VecDeque<RecFrameItem>>,
    pub(crate) cv: std::sync::Condvar,
    pub(crate) dropped: std::sync::atomic::AtomicU64,
    pub(crate) stopping: std::sync::atomic::AtomicBool,
    // First unrecoverable encoder write failure (e.g. disk full), surfaced to the user rather
    // than left as a silently truncated recording. Only the first is kept: a failing encoder
    // tends to fail identically on every following frame.
    pub(crate) encode_error: Mutex<Option<String>>,
    // Set once, when the audio feeder sees its first video frame. Lets the parallel mic-sidecar
    // writer thread (RecWavWriter, spawned when both system and mic are captured) discard its
    // pre-roll at the same "time zero" as the main track without taking frames from the feeder's
    // single-consumer queue.
    pub(crate) first_frame: std::sync::atomic::AtomicBool,
    // keylog::mono_ms() when that first frame was taken, plus one so 0 means "not yet". The video
    // track starts at that frame, so the key overlay's time zero has to move there too.
    pub(crate) first_frame_mono_ms_plus_one: std::sync::atomic::AtomicU64,
    // Written only by the capture callback, in the resize safety net (scale_to_fit_frame_top_down)
    // that shrinks a grown window's picture to fit the encoder's original canvas, which is when
    // content starts being lost off the edge. Largest frame size seen (only the timestamp is
    // shown today) plus the timestamp of the first such frame as ms + 1, so 0 means "never
    // happened".
    pub(crate) resize_crop_max_w: std::sync::atomic::AtomicU32,
    pub(crate) resize_crop_max_h: std::sync::atomic::AtomicU32,
    pub(crate) resize_crop_first_ms_plus_one: std::sync::atomic::AtomicU64,
    // Set at most once per recording, by the disk-space watch thread, the first time free space
    // drops below the warning threshold; read and cleared by the recording_status poll so the
    // control bar shows it once without stopping the recording (the hard "low-disk-space" stop
    // is a separate threshold at warn_mb/4).
    pub(crate) disk_low: Mutex<Option<(u64, u64)>>,
    // Output buffers of this recording; a frame the queue drops is recycled here too.
    #[allow(dead_code)]
    pub(crate) frames: FramePool,
}
impl RecFeederShared {
    pub(crate) fn new() -> Self {
        Self {
            frames: FramePool::new(),
            queue: Mutex::new(std::collections::VecDeque::new()),
            cv: std::sync::Condvar::new(),
            dropped: std::sync::atomic::AtomicU64::new(0),
            stopping: std::sync::atomic::AtomicBool::new(false),
            encode_error: Mutex::new(None),
            first_frame: std::sync::atomic::AtomicBool::new(false),
            first_frame_mono_ms_plus_one: std::sync::atomic::AtomicU64::new(0),
            resize_crop_max_w: std::sync::atomic::AtomicU32::new(0),
            resize_crop_max_h: std::sync::atomic::AtomicU32::new(0),
            resize_crop_first_ms_plus_one: std::sync::atomic::AtomicU64::new(0),
            disk_low: Mutex::new(None),
        }
    }
    // Called only from on_frame_arrived's resize-safety-net branch, when a grown window's picture
    // is shrunk to fit the canvas; never from the placement-canvas branch, whose canvas is
    // oversized on purpose and cannot lose content this way.
    pub(crate) fn mark_resize_crop(&self, width: u32, height: u32, ts_ticks: i64) {
        use std::sync::atomic::Ordering::Relaxed;
        self.resize_crop_max_w.fetch_max(width, Relaxed);
        self.resize_crop_max_h.fetch_max(height, Relaxed);
        let ts_ms = (ts_ticks / 10_000).max(0) as u64;
        let _ = self.resize_crop_first_ms_plus_one.compare_exchange(0, ts_ms + 1, Relaxed, Relaxed);
    }
    // Call only once the capture callback is provably done (after finish_and_stop ran
    // session.control.stop()): like the used-area tracker, it is written only by the capture
    // thread and read only after that thread stopped writing.
    pub(crate) fn resize_crop_at_ms(&self) -> Option<u64> {
        use std::sync::atomic::Ordering::Relaxed;
        let plus_one = self.resize_crop_first_ms_plus_one.load(Relaxed);
        (plus_one > 0).then(|| plus_one - 1)
    }
    // The instant is stored before the flag, so whoever sees the flag also sees the instant.
    pub(crate) fn mark_first_frame(&self, mono_ms: u64) {
        self.first_frame_mono_ms_plus_one.store(mono_ms.saturating_add(1), std::sync::atomic::Ordering::Release);
        self.first_frame.store(true, std::sync::atomic::Ordering::Relaxed);
    }
    pub(crate) fn first_frame_mono_ms(&self) -> Option<u64> {
        let plus_one = self.first_frame_mono_ms_plus_one.load(std::sync::atomic::Ordering::Acquire);
        (plus_one > 0).then(|| plus_one - 1)
    }
    pub(crate) fn has_first_frame(&self) -> bool {
        self.first_frame.load(std::sync::atomic::Ordering::Relaxed)
    }
    pub(crate) fn note_disk_low(&self, free_mb: u64, est_seconds: u64) {
        let mut d = self.disk_low.lock().unwrap_or_else(|e| e.into_inner());
        if d.is_none() {
            *d = Some((free_mb, est_seconds));
        }
    }
    // Consuming: recording_status() takes it once, so the control bar's toast fires once per
    // recording, not on every poll tick.
    pub(crate) fn take_disk_low(&self) -> Option<(u64, u64)> {
        self.disk_low.lock().unwrap_or_else(|e| e.into_inner()).take()
    }
    pub(crate) fn set_encode_error(&self, msg: String) {
        let mut e = self.encode_error.lock().unwrap_or_else(|e| e.into_inner());
        if e.is_none() {
            *e = Some(msg);
        }
    }
    // Non-consuming: the live status poll and the final stop payload both read this, and the
    // poll must not eat it before the stop payload.
    pub(crate) fn peek_encode_error(&self) -> Option<String> {
        self.encode_error.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }
    pub(crate) fn push(&self, item: RecFrameItem) {
        let mut q = self.queue.lock().unwrap_or_else(|e| e.into_inner());
        if q.len() >= REC_QUEUE_CAP {
            if let Some(old) = q.pop_front() {
                self.frames.give(old.bytes);
            }
            self.dropped.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        }
        q.push_back(item);
        drop(q);
        self.cv.notify_one();
    }
    pub(crate) fn pop_or_stop(&self) -> Option<RecFrameItem> {
        let mut q = self.queue.lock().unwrap_or_else(|e| e.into_inner());
        loop {
            if let Some(item) = q.pop_front() {
                return Some(item);
            }
            if self.stopping.load(std::sync::atomic::Ordering::Relaxed) {
                return None;
            }
            q = self.cv.wait(q).unwrap_or_else(|e| e.into_inner());
        }
    }
    // Non-blocking pop for the audio-tick feeder loop: video frames are drained whenever
    // available between ticks, never waited on, so the tick's pacing does not stall behind an
    // empty video queue.
    pub(crate) fn try_pop(&self) -> Option<RecFrameItem> {
        let mut q = self.queue.lock().unwrap_or_else(|e| e.into_inner());
        q.pop_front()
    }
    pub(crate) fn request_stop(&self) {
        // Stored under the queue lock: the feeder checks the flag under it and then waits, so a
        // store landing in between would send its wakeup into the void and the stop would hang.
        let q = self.queue.lock().unwrap_or_else(|e| e.into_inner());
        self.stopping.store(true, std::sync::atomic::Ordering::Relaxed);
        drop(q);
        self.cv.notify_all();
    }
    // Lets the capture callback stop pushing new frames the instant a stop is requested,
    // symmetric with the audio capture threads stopping on audio_stop. Otherwise video would keep
    // accepting frames while WGC stays alive (control.stop() runs only after the encoder is
    // finalised) and end up longer than the audio track.
    pub(crate) fn is_stopping(&self) -> bool {
        self.stopping.load(std::sync::atomic::Ordering::Relaxed)
    }
}

#[cfg(windows)]
pub(crate) struct RecordingState(pub(crate) Mutex<Option<recording::RecSession>>);

#[derive(serde::Serialize, Clone)]
pub(crate) struct RecordingStoppedPayload {
    pub(crate) path: String,
    pub(crate) dropped_frames: u64,
    pub(crate) encode_error: Option<String>,
    // Set when both system and mic were captured; the video editor merges this sidecar into the
    // mp4's second AAC track on open.
    pub(crate) mic_wav_path: Option<String>,
    // One sentence naming the canvas a window recording used (e.g. "every display", "the display
    // the window is on", "the window's own size"); None for Monitor/Region targets.
    pub(crate) canvas_note: Option<String>,
    // True when the window used less of its canvas than the canvas itself, leaving a black margin
    // the frontend trims (crop_recording_to_used_area) before showing the result. Always false
    // for Monitor/Region and the "window's own size" tier.
    pub(crate) needs_crop: bool,
    // Milliseconds into the recording when the "window size" canvas default first had to shrink
    // the picture (the window grew past its starting size); None if never. Drives the notice
    // offering to switch recCanvasMode to "all".
    pub(crate) resize_crop_at_ms: Option<u64>,
    // Every earlier part of this recording, oldest first, when "finish and continue" was used;
    // empty for a plain recording. The frontend chains [...parts, { path, mic_wav_path }] for the
    // full sequence, e.g. to open every part in the video editor with its mic sidecar muxed in.
    pub(crate) parts: Vec<RecordingPartInfo>,
}

#[derive(serde::Serialize, Clone)]
pub(crate) struct RecordingPartInfo {
    pub(crate) path: String,
    pub(crate) mic_wav_path: Option<String>,
    // The result dialog can retry a crop that could not start during the recording.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) pending_crop: Option<(u32, u32, u32, u32)>,
    // The last file of the take this part belongs to, set when the take stops. Two takes can
    // wait in the result list at once (a new result while the dialog still shows the earlier
    // take), and Save or Discard of one must not move the other's parts.
    #[serde(skip)]
    pub(crate) take: String,
}

// A cancel discards the whole take: every earlier part a "finish and continue" chain closed
// goes with it (video, mic audio and key-overlay sidecar), into the holding area when
// possible. Best-effort: a file already moved or deleted by the user does not fail the
// cancel.
#[cfg(windows)]
pub(crate) fn remove_recording_part_files(part: &RecordingPartInfo, trash_root: &Path) {
    crate::media_files::discard_or_remove_take(Path::new(&part.path), trash_root);
    if let Some(w) = &part.mic_wav_path {
        let _ = std::fs::remove_file(w);
    }
    let _ = std::fs::remove_file(sidecar_path(Path::new(&part.path), KEYS_SIDECAR_EXT));
}

#[derive(serde::Serialize, Clone)]
pub(crate) struct RecordingContinuedPayload {
    // The just-finished part's outcome, surfaced here because this part gets no result dialog;
    // the final stop is the only place a dropped-frame count or encode error becomes visible to
    // the user, via `RecordingStoppedPayload.parts`.
    pub(crate) finished_part_path: String,
    pub(crate) finished_part_dropped_frames: u64,
    pub(crate) finished_part_encode_error: Option<String>,
    pub(crate) new_path: String,
    pub(crate) part_number: u32,
    // How long the switch took, shown briefly in the control bar so the moment missing between
    // the two files is not hidden from the user.
    pub(crate) gap_ms: u64,
}
