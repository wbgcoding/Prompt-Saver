use super::*;

pub(super) fn sine_mono(frames: usize, rate: u32) -> Vec<f32> {
    (0..frames).map(|i| 0.5 * (2.0 * std::f64::consts::PI * 440.0 * i as f64 / rate as f64).sin() as f32).collect()
}

pub(super) fn mp4_box(typ: &[u8; 4], body: &[u8]) -> Vec<u8> {
    let mut out = ((8 + body.len()) as u32).to_be_bytes().to_vec();
    out.extend_from_slice(typ);
    out.extend_from_slice(body);
    out
}
pub(super) fn mp4_mdhd_v0(timescale: u32, duration: u32) -> Vec<u8> {
    let mut body = vec![0u8, 0, 0, 0]; // version 0, flags
    body.extend_from_slice(&0u32.to_be_bytes()); // creation
    body.extend_from_slice(&0u32.to_be_bytes()); // modification
    body.extend_from_slice(&timescale.to_be_bytes());
    body.extend_from_slice(&duration.to_be_bytes());
    mp4_box(b"mdhd", &body)
}

// Neither source active: the plain (audio-free) feeder path is exactly
// The original code, unchanged. Still 2 "trak" boxes though: a
// real-hardware run of this test is what surfaced that windows-capture's
// MediaStreamSource is built with both a video AND an audio descriptor
// regardless of AudioSettingsBuilder::disabled (see encoder.rs's
// VideoEncoder::new): "disabled" only makes send_audio_buffer refuse to
// be called, which our audio-off feeder_loop never does anyway: so the
// container always declares an audio track, just an empty/silent one
// when no audio is enabled. Harmless (players ignore an empty track) and
// pre-existing since 191, not something to "fix" here; this test exists
// to pin the fact down so a future change that assumes "1 track = no
// audio enabled" does not get surprised by it again.
// `cargo test --lib -- --ignored rec_audio_real_recording_no_audio`.
#[test]
#[cfg(windows)]
#[ignore]
pub(super) fn rec_audio_real_recording_no_audio() {
    let dir = std::env::temp_dir().join(format!("ps-audio-probe-none-{}", std::process::id()));
    let out = recording::new_output_path(&dir).expect("output path");
    let audio = recording::AudioConfig {
        system: false, mic: false, mic_device_id: String::new(), kbps: 192,
    };
    let session = recording::start(
        recording::RecTarget::Monitor(0), out, audio, "all",
        recording::RecStartOptions {
            show_cursor: true, video_kbps: 12000, video_fps: 30, canvas_ceiling: (8192, 4320),
            disk_warn_mb: 500.0, max_min: 0.0, max_mb: 0.0,
        },
    )
    .expect("start");
    std::thread::sleep(std::time::Duration::from_secs(2));
    let (path, _dropped, _encode_error, _mic_wav, _canvas_note, _crop_rect, _canvas_size, _resize_crop_at_ms) = recording::stop(session);
    let bytes = std::fs::read(&path).expect("read output file");
    let track_count = bytes.windows(4).filter(|w| *w == b"trak").count();
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(track_count, 2, "expected 1 video + 1 empty audio track box, found {track_count}");
}

pub(super) fn start_guard_spinner(flag: &Arc<AtomicBool>, done: &Arc<AtomicBool>) -> std::thread::JoinHandle<()> {
    let (flag, done) = (flag.clone(), done.clone());
    std::thread::spawn(move || {
        while !flag.load(std::sync::atomic::Ordering::Relaxed) {
            std::thread::sleep(Duration::from_millis(5));
        }
        done.store(true, std::sync::atomic::Ordering::Relaxed);
    })
}
