use super::*;
use super::recording_audio_common::*;

// ---- Audio mixing/resampling + the WASAPI-producer queue, no hardware needed ----

#[test]
fn audio_f32_to_i16_clamps_and_scales() {
    assert_eq!(audio_f32_to_i16(0.0), 0);
    assert_eq!(audio_f32_to_i16(1.0), i16::MAX);
    assert_eq!(audio_f32_to_i16(-1.0), -i16::MAX);
    assert_eq!(audio_f32_to_i16(2.0), i16::MAX); // over-range clips, never wraps
    assert_eq!(audio_f32_to_i16(-2.0), -i16::MAX);
}

#[test]
fn audio_convert_to_target_passthrough_when_format_already_matches() {
    let samples = [0.5f32, -0.5, 0.25, -0.25];
    let out = audio_convert_to_target(&samples, 2, 48_000, 2, 48_000);
    assert_eq!(out.len(), samples.len());
    assert_eq!(out[0], audio_f32_to_i16(0.5));
}

#[test]
fn audio_convert_to_target_mono_to_stereo_duplicates_the_one_channel() {
    let samples = [1.0f32, -1.0]; // 2 mono frames
    let out = audio_convert_to_target(&samples, 1, 48_000, 2, 48_000);
    assert_eq!(out, vec![i16::MAX, i16::MAX, -i16::MAX, -i16::MAX]);
}

#[test]
fn audio_convert_to_target_resamples_to_the_requested_rate() {
    // 4 stereo frames at 48kHz downsampled to 24kHz -> half as many frames.
    let samples: Vec<f32> = (0..8).map(|i| i as f32 / 10.0).collect();
    let out = audio_convert_to_target(&samples, 2, 48_000, 2, 24_000);
    assert_eq!(out.len(), 4); // 2 frames * 2 channels
}

#[test]
fn a_resampler_carried_across_packets_matches_one_pass_over_the_whole_signal() {
    for in_rate in [44_100u32, 96_000] {
        let signal = sine_mono(in_rate as usize, in_rate);
        let whole = audio_convert_to_target(&signal, 1, in_rate, 2, REC_AUDIO_SAMPLE_RATE);
        let mut r = AudioResampler::new(1, in_rate, 2, REC_AUDIO_SAMPLE_RATE);
        let mut chunked = Vec::new();
        let mut at = 0usize;
        for size in [441usize, 480, 333, 1024, 97].iter().cycle() {
            if at >= signal.len() {
                break;
            }
            let end = (at + size).min(signal.len());
            chunked.extend(r.convert(&signal[at..end]));
            at = end;
        }
        assert_eq!(chunked, whole, "{in_rate} Hz: a packet boundary must not change a sample");
        let max_step = chunked.chunks(2).map(|f| f[0] as i32).collect::<Vec<_>>().windows(2).map(|w| (w[1] - w[0]).abs()).max().unwrap();
        assert!(max_step < 1_000, "{in_rate} Hz: a 440 Hz sine steps at most ~950, got {max_step}");
    }
}

#[test]
fn a_resampler_keeps_the_rate_ratio_over_ten_seconds_of_packets() {
    let in_rate = 44_100u32;
    let packet = 440usize; // 478.9 output frames each
    let mut r = AudioResampler::new(1, in_rate, 2, REC_AUDIO_SAMPLE_RATE);
    let chunk = sine_mono(packet, in_rate);
    let mut out_frames = 0usize;
    for _ in 0..1003 {
        out_frames += r.convert(&chunk).len() / 2;
    }
    let expected = 1003 * packet * REC_AUDIO_SAMPLE_RATE as usize / in_rate as usize; // about 10 s
    // A per-packet floor would lose almost one output frame per packet (about 1000 over this run).
    assert!(expected - out_frames <= 2, "got {out_frames}, expected {expected}");
}

#[test]
fn audio_convert_to_target_empty_input_never_panics() {
    assert!(audio_convert_to_target(&[], 2, 48_000, 2, 48_000).is_empty());
    assert!(audio_convert_to_target(&[0.1, 0.2], 0, 48_000, 2, 48_000).is_empty());
}

#[test]
fn audio_mix_i16_sums_and_hard_clips_instead_of_wrapping() {
    assert_eq!(audio_mix_i16(&[100, -100], &[200, -200]), vec![300, -300]);
    assert_eq!(audio_mix_i16(&[i16::MAX, i16::MIN], &[100, -100]), vec![i16::MAX, i16::MIN]);
}

#[test]
fn audio_queue_drain_zero_pads_on_underrun_and_never_blocks() {
    let q = AudioQueueShared::new();
    q.push(&[1, 2, 3]);
    let out = q.drain(5);
    assert_eq!(out, vec![1, 2, 3, 0, 0]);
    // fully drained: a second pull is pure silence.
    assert_eq!(q.drain(2), vec![0, 0]);
}

#[test]
fn audio_queue_push_caps_at_two_seconds_and_drops_the_oldest() {
    let q = AudioQueueShared::new();
    let cap = (REC_AUDIO_SAMPLE_RATE * REC_AUDIO_CHANNELS * 2) as usize;
    q.push(&vec![7i16; cap]);
    q.push(&[9, 9]); // pushes the queue 2 samples over cap
    let out = q.drain(cap);
    // the two oldest 7s were evicted; the tail is the freshly pushed 9s.
    assert_eq!(&out[out.len() - 2..], &[9, 9]);
    assert_eq!(out.len(), cap);
}

#[test]
fn mp4_track_durations_secs_reads_two_tracks_from_a_synthetic_container() {
    let video_mdia = mp4_box(b"mdia", &mp4_mdhd_v0(30_000, 300_000)); // 10.0s @ 30000
    let audio_mdia = mp4_box(b"mdia", &mp4_mdhd_v0(48_000, 480_500)); // 10.0104...s
    let video_trak = mp4_box(b"trak", &video_mdia);
    let audio_trak = mp4_box(b"trak", &audio_mdia);
    let mut moov_body = video_trak;
    moov_body.extend_from_slice(&audio_trak);
    let moov = mp4_box(b"moov", &moov_body);
    // ftyp ahead of moov, like a real file, to prove top-level scanning
    // does not get confused by an earlier unrelated box.
    let mut file = mp4_box(b"ftyp", b"isom");
    file.extend_from_slice(&moov);

    let durations = mp4_track_durations_secs(&file);
    assert_eq!(durations.len(), 2);
    assert!((durations[0] - 10.0).abs() < 1e-9);
    assert!((durations[1] - 480_500.0 / 48_000.0).abs() < 1e-9);
}

#[test]
fn mp4_track_durations_secs_empty_on_garbage_input() {
    assert!(mp4_track_durations_secs(&[]).is_empty());
    assert!(mp4_track_durations_secs(&[0u8; 4]).is_empty()); // too short for even a box header
    assert!(mp4_track_durations_secs(&[1, 2, 3, 4, 5, 6, 7, 8]).is_empty()); // no moov at all
}

#[test]
fn audio_queue_lost_flag_starts_false_and_latches_true() {
    let q = AudioQueueShared::new();
    assert!(!q.is_lost());
    q.mark_lost();
    assert!(q.is_lost());
}

#[test]
fn audio_queue_drain_available_takes_whole_frames_and_never_pads() {
    let ch = REC_AUDIO_CHANNELS as usize;
    let q = AudioQueueShared::new();
    assert!(q.drain_available(100).is_empty());
    q.push(&vec![5i16; ch * 3 + 1]);
    assert_eq!(q.drain_available(ch * 2 + 1).len(), ch * 2);
    assert_eq!(q.drain_available(100).len(), ch);
}

#[test]
fn a_silent_packet_without_a_data_pointer_still_counts_toward_the_timeline() {
    use crate::audio::packet_has_audio;
    assert!(packet_has_audio(true, 480, false));
    assert!(packet_has_audio(false, 480, true), "silent packets may carry no pointer");
    assert!(!packet_has_audio(false, 480, false), "a non-silent packet needs its data");
    assert!(!packet_has_audio(true, 0, true), "an empty packet adds nothing");
}

#[cfg(windows)]
#[test]
fn packed_24_bit_and_8_bit_samples_become_floats() {
    use crate::audio::{int24_to_f32, uint8_to_f32};
    let v = int24_to_f32(&[0, 0, 0, 0xff, 0xff, 0x7f, 0x01, 0x00, 0x80, 0xff, 0xff, 0xff, 9]);
    assert_eq!(v.len(), 4, "a trailing partial sample is dropped");
    assert_eq!(v[0], 0.0);
    assert_eq!(v[1], 1.0);
    assert!((v[2] + 1.0).abs() < 1e-6, "{}", v[2]);
    assert!(v[3] < 0.0 && v[3] > -1e-6, "{}", v[3]);
    let u = uint8_to_f32(&[128, 255, 1]);
    assert_eq!(u, vec![0.0, 1.0, -1.0]);
}

// One drain of the feeder: 20 ms.
const TICK: usize = (REC_AUDIO_SAMPLE_RATE as usize / 50) * REC_AUDIO_CHANNELS as usize;

#[test]
fn late_samples_take_the_place_of_the_silence_written_for_them() {
    let q = AudioQueueShared::new();
    for _ in 0..10 {
        q.drain(TICK);
    }
    for i in 1..=11 {
        q.push(&vec![i; TICK]);
    }
    assert_eq!(q.drain_available(usize::MAX), vec![11; TICK]);
}

#[test]
fn a_source_that_was_quiet_loses_nothing_when_it_starts_again() {
    let q = AudioQueueShared::new();
    for _ in 0..500 {
        q.drain(TICK);
    }
    for _ in 0..5 {
        q.push(&vec![3; TICK / 2]);
        q.push(&vec![3; TICK / 2]);
        assert_eq!(q.drain(TICK), vec![3; TICK]);
    }
}

#[test]
fn muting_and_clearing_owe_no_silence() {
    let q = AudioQueueShared::new();
    q.set_muted(true);
    for _ in 0..10 {
        q.drain(TICK);
    }
    q.set_muted(false);
    q.push(&vec![4; TICK * 5]);
    assert_eq!(q.drain_available(usize::MAX).len(), TICK * 5);
    for _ in 0..10 {
        q.drain(TICK);
    }
    q.clear();
    q.push(&vec![4; TICK * 5]);
    assert_eq!(q.drain_available(usize::MAX).len(), TICK * 5);
}

// The samples left after `drains` rounds of one push and one drain on a standing backlog.
fn left_after(backlog: usize, drains: usize) -> usize {
    let q = AudioQueueShared::new();
    let start = std::time::Instant::now();
    q.push(&vec![1; backlog]);
    for i in 0..drains {
        q.push(&vec![1; TICK]);
        q.drain_at(TICK, start + std::time::Duration::from_millis(20 * i as u64));
    }
    q.drain_available(usize::MAX).len()
}

#[test]
fn a_delay_that_stays_for_a_second_is_trimmed() {
    assert_eq!(left_after(TICK * 5, 50), TICK * 5, "not before a second has passed");
    assert_eq!(left_after(TICK * 5, 51), TICK, "100 ms standing for a second");
    assert_eq!(left_after(TICK * 3, 500), TICK * 3, "60 ms is normal");
}

#[test]
fn a_delay_that_dips_in_between_is_left_alone() {
    let q = AudioQueueShared::new();
    q.push(&vec![1; TICK * 5]);
    for _ in 0..2 {
        for _ in 0..40 {
            q.push(&vec![1; TICK]);
            q.drain(TICK);
        }
        q.drain(TICK * 2); // down to 60 ms once
        q.push(&vec![1; TICK * 2]);
    }
    assert_eq!(q.drain_available(usize::MAX).len(), TICK * 5);
}

#[cfg(windows)]
#[test]
fn the_capture_follows_the_default_device_but_never_swaps_a_picked_one() {
    use crate::audio::reopen_on_default;
    assert!(!reopen_on_default("", "speakers", Some("speakers"), false));
    assert!(reopen_on_default("", "speakers", Some("headset"), false));
    assert!(!reopen_on_default("", "speakers", None, false), "no answer keeps the stream");
    assert!(reopen_on_default("", "speakers", Some("speakers"), true));
    assert!(reopen_on_default("", "speakers", None, true), "unplugged: try the default first");
    assert!(!reopen_on_default("mic", "mic", Some("other"), false));
    assert!(!reopen_on_default("mic", "mic", Some("other"), true));
}

#[test]
fn a_default_device_that_does_not_open_leaves_the_working_stream() {
    use crate::audio::{follow_default, Followed};
    use std::sync::atomic::AtomicBool;
    let stop = AtomicBool::new(false);
    let refuse = || Err::<&str, _>(windows::core::Error::from(windows::core::HRESULT(-1)));
    let mut stream = "speakers";
    let mut drained = 0;
    let kept = follow_default(&mut stream, false, &stop, refuse, |_| drained += 1);
    assert_eq!(kept.unwrap(), Followed::Kept);
    assert_eq!(stream, "speakers");
    assert!(drained > 0, "read on while the new one is tried");
    assert!(follow_default(&mut stream, true, &stop, refuse, |_| {}).is_err(), "nothing left to read");
    let switched = follow_default(&mut stream, false, &stop, || Ok("headset"), |_| {});
    assert_eq!((switched.unwrap(), stream), (Followed::Switched, "headset"));
    let loop_body = include_str!("../audio.rs").split("pub fn spawn_capture(").nth(1).unwrap();
    assert!(loop_body.contains("follow_default(&mut stream"), "the capture thread follows this way");
}

// A held-up feeder catches up with drains that take no time: the sound they are about to use must
// not be thrown away, while a source that really stays behind for a second is still cut.
#[test]
fn catching_up_after_a_stall_keeps_the_sound() {
    let tick = 1920;
    let q = AudioQueueShared::new();
    q.push(&vec![7i16; tick * 80]);
    let now = std::time::Instant::now();
    let mut silent = 0;
    for _ in 0..80 {
        silent += q.drain_at(tick, now).iter().filter(|s| **s == 0).count();
    }
    assert_eq!(silent, 0, "samples replaced by silence");
    q.push(&vec![7i16; tick * 20]);
    q.drain_at(tick, now);
    q.drain_at(tick, now + std::time::Duration::from_secs(1));
    assert!(q.drain_available(tick * 40).len() <= tick, "a lasting delay is still cut down");
}

// The sound beat makes up for missed time beat by beat, with a pause for the encoder in between,
// and is back in step afterwards.
#[test]
fn the_sound_beat_catches_up_and_lets_the_encoder_breathe() {
    use crate::awake_clock::AwakeInstant;
    use std::time::Duration;
    let start = AwakeInstant::now();
    let mut ticker = crate::recording::Ticker::new(start);
    assert_eq!(ticker.wait(start), Duration::from_millis(20));
    let late = start + Duration::from_secs(10);
    let waits: Vec<Duration> = (0..499).map(|_| ticker.wait(late)).collect();
    assert_eq!(waits.iter().filter(|w| !w.is_zero()).count(), 9, "a break after every second of sound");
    assert!(waits.iter().all(|w| *w <= Duration::from_millis(5)));
    assert_eq!(ticker.wait(late), Duration::from_millis(20), "caught up");
}

// Instant keeps counting on Windows while the PC sleeps; no clock of a take may use it.
#[test]
fn the_clocks_of_a_take_stand_still_while_the_pc_sleeps() {
    let engine = include_str!("../rec_engine.rs");
    let clock = &engine[engine.find("struct RecordClock").unwrap()..engine.find("fn prepare_frame_buf").unwrap()];
    assert!(clock.contains("AwakeInstant::now()") && !clock.contains("time::Instant"));
    assert!(include_str!("../keylog.rs").contains("OnceLock<AwakeInstant>"));
    let a = crate::awake_clock::AwakeInstant::now();
    std::thread::sleep(std::time::Duration::from_millis(30));
    let ms = a.elapsed_ticks() / 10_000;
    assert!((25..2000).contains(&ms), "{ms}");
}
