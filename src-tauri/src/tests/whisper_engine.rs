use super::*;
use crate::whisper_audio::*;
use crate::whisper::FileStamp;
use crate::whisper_engine::*;
use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use crate::whisper_keep::KeepClock;
use crate::rec_engine::AudioQueueShared;
use crate::whisper_progress::LoadWait;
use std::time::{Duration, Instant};

const RATE: f32 = 16_000.0;

fn tone(secs: f32, amp: f32) -> Vec<f32> {
    (0..(secs * RATE) as usize).map(|i| amp * (i as f32 * 2.0 * std::f32::consts::PI * 440.0 / RATE).sin()).collect()
}

fn quiet(secs: f32) -> Vec<f32> {
    vec![0.0; (secs * RATE) as usize]
}

fn cat(parts: &[Vec<f32>]) -> Vec<f32> {
    parts.iter().flatten().copied().collect()
}

// All phrases the segmenter cuts out of a signal, fed in chunks of the given size.
fn phrases_of(samples: &[f32], chunk: usize) -> Vec<Vec<f32>> {
    let mut seg = Segmenter::new();
    let mut out = Vec::new();
    for c in samples.chunks(chunk) {
        out.extend(seg.push(c));
    }
    out.extend(seg.flush());
    out
}

fn secs(n: &[f32]) -> f32 {
    n.len() as f32 / RATE
}

// ---------- Resampling ----------

// A stereo tone at the capture rate, both channels alike, as i16.
fn capture_tone(freq: f32, secs: f32, amp: f32) -> Vec<i16> {
    let frames = (48_000.0 * secs) as usize;
    (0..frames)
        .flat_map(|i| {
            let v = (amp * (i as f32 * 2.0 * std::f32::consts::PI * freq / 48_000.0).sin() * 32767.0) as i16;
            [v, v]
        })
        .collect()
}

fn rms_of(x: &[f32]) -> f32 {
    (x.iter().map(|s| s * s).sum::<f32>() / x.len().max(1) as f32).sqrt()
}

// The output without the filter's start-up and tail.
fn settled(out: &[f32]) -> &[f32] {
    &out[out.len() / 10..out.len() - out.len() / 10]
}

#[test]
fn capture_format_mixes_both_channels_and_keeps_the_level() {
    // Left at half scale, right silent: the mono mix is a quarter, and a constant stays constant.
    let pcm: Vec<i16> = (0..6000).flat_map(|_| [16384i16, 0]).collect();
    let out = mono16k_from_capture(&pcm, &mut Vec::new());
    assert!(out.len() >= 1900 && out.len() <= 2000, "{} samples", out.len());
    assert!(settled(&out).iter().all(|s| (s - 0.25).abs() < 1e-3), "{:?}", &out[100..104]);
}

#[test]
fn the_low_pass_keeps_speech_and_removes_what_would_fold_into_it() {
    let rms_in = |pcm: &[i16]| pcm.iter().map(|&s| (s as f32 / 32768.0).powi(2)).sum::<f32>() / pcm.len() as f32;
    for (freq, lo, hi) in [(1_000.0f32, 0.97f32, 1.03f32), (4_000.0, 0.97, 1.03), (6_000.0, 0.9, 1.05)] {
        let pcm = capture_tone(freq, 1.0, 0.5);
        let out = mono16k_from_capture(&pcm, &mut Vec::new());
        let gain = rms_of(settled(&out)) / rms_in(&pcm).sqrt();
        assert!((lo..=hi).contains(&gain), "{freq} Hz: gain {gain}");
    }
    // 9 kHz is above the new Nyquist frequency; a plain average would let it through at 0.59 and
    // it would come back as a 7 kHz tone.
    let pcm = capture_tone(9_000.0, 1.0, 0.5);
    let out = mono16k_from_capture(&pcm, &mut Vec::new());
    let gain = rms_of(settled(&out)) / rms_in(&pcm).sqrt();
    assert!(gain < 0.01, "9 kHz tone passes with gain {gain}");
    let mut plain = Vec::new();
    let avg = mono16k_from_capture_avg(&pcm, &mut plain);
    assert!(rms_of(settled(&avg)) / rms_in(&pcm).sqrt() > 0.5, "the plain average is what the filter beats");
}

#[test]
fn capture_conversion_keeps_the_unfinished_tail_for_the_next_call() {
    let pcm = capture_tone(1_000.0, 0.2, 0.5);
    let whole = mono16k_from_capture(&pcm, &mut Vec::new());
    let mut carry = Vec::new();
    // Too little for the filter's look-ahead: nothing comes out yet and nothing is lost.
    assert!(mono16k_from_capture(&pcm[..100], &mut carry).is_empty());
    assert!(!carry.is_empty());
    let joined = mono16k_from_capture(&pcm[100..], &mut carry);
    assert_eq!(joined.len(), whole.len());
    assert_eq!(joined, whole);
}

#[test]
fn capture_conversion_is_the_same_for_any_chunking() {
    let pcm: Vec<i16> = (0..6000).map(|i| ((i * 37) % 2000) as i16 - 1000).collect();
    let whole = mono16k_from_capture(&pcm, &mut Vec::new());
    for chunk in [1usize, 2, 5, 7, 100, 1001] {
        let mut carry = Vec::new();
        let mut joined = Vec::new();
        for c in pcm.chunks(chunk) {
            joined.extend(mono16k_from_capture(c, &mut carry));
        }
        assert_eq!(joined, whole, "chunk size {chunk}");
    }
}

#[test]
fn resampling_changes_the_length_by_the_rate_ratio() {
    let src = tone(1.0, 0.5);
    assert_eq!(resample_to_16k(&src, 16_000), src);
    assert_eq!(resample_to_16k(&src, 0), src);
    assert!(resample_to_16k(&[], 44_100).is_empty());
    let up: Vec<f32> = (0..8000).map(|i| (i as f32 * 0.05).sin()).collect();
    assert_eq!(resample_to_16k(&up, 8_000).len(), 16_000);
    let down: Vec<f32> = (0..48_000).map(|i| (i as f32 * 0.01).sin()).collect();
    assert_eq!(resample_to_16k(&down, 48_000).len(), 16_000);
    let cd: Vec<f32> = vec![0.1; 44_100];
    assert_eq!(resample_to_16k(&cd, 44_100).len(), 16_000);
}

#[test]
fn resampling_keeps_the_pitch() {
    // A 440 Hz tone sampled at 48 kHz still crosses zero about 880 times a second at 16 kHz.
    let src: Vec<f32> = (0..48_000).map(|i| (i as f32 * 2.0 * std::f32::consts::PI * 440.0 / 48_000.0).sin()).collect();
    let out = resample_to_16k(&src, 48_000);
    let crossings = out.windows(2).filter(|w| (w[0] < 0.0) != (w[1] < 0.0)).count();
    assert!((860..=900).contains(&crossings), "{crossings} zero crossings");
}

// ---------- Phrase splitting ----------

#[test]
fn silence_tone_silence_is_one_phrase() {
    let signal = cat(&[quiet(1.0), tone(1.0, 0.3), quiet(1.0)]);
    let phrases = phrases_of(&signal, 1600);
    assert_eq!(phrases.len(), 1);
    // The tone plus a little lead-in and tail, never the whole second of silence either side.
    let len = secs(&phrases[0]);
    assert!((1.0..1.8).contains(&len), "{len} s");
}

#[test]
fn a_pause_of_a_second_or_more_splits_two_phrases_and_a_shorter_one_does_not() {
    let split = cat(&[tone(0.8, 0.3), quiet(1.2), tone(0.8, 0.3), quiet(1.5)]);
    assert_eq!(phrases_of(&split, 1600).len(), 2);
    let joined = cat(&[tone(0.8, 0.3), quiet(0.8), tone(0.8, 0.3), quiet(1.5)]);
    let phrases = phrases_of(&joined, 1600);
    assert_eq!(phrases.len(), 1);
    assert!(secs(&phrases[0]) > 2.0);
}

#[test]
fn a_click_is_not_a_phrase_but_a_short_word_is() {
    assert!(phrases_of(&cat(&[quiet(1.0), tone(0.1, 0.5), quiet(1.5)]), 1600).is_empty());
    assert_eq!(phrases_of(&cat(&[quiet(1.0), tone(0.4, 0.3), quiet(1.5)]), 1600).len(), 1);
}

#[test]
fn quiet_audio_never_produces_a_phrase() {
    assert!(phrases_of(&quiet(5.0), 1600).is_empty());
    let hiss: Vec<f32> = (0..80_000).map(|i| 0.002 * ((i * 7919) % 13) as f32 / 13.0).collect();
    assert!(phrases_of(&hiss, 1600).is_empty());
}

// Speech-like: half a second of voice, then 120 ms between words, over and over.
fn talk(secs: f32) -> Vec<f32> {
    let mut out = Vec::new();
    while (out.len() as f32) < secs * RATE {
        out.extend(tone(0.5, 0.3));
        out.extend(quiet(0.12));
    }
    out.truncate((secs * RATE) as usize);
    out
}

// Deterministic hiss with the given RMS level (uniform noise, RMS = amplitude / sqrt(3)).
fn noise(secs: f32, rms: f32, seed: u32) -> Vec<f32> {
    let amp = rms * 3f32.sqrt();
    let mut x = seed.wrapping_mul(2_654_435_761).max(1);
    (0..(secs * RATE) as usize)
        .map(|_| {
            x ^= x << 13;
            x ^= x >> 17;
            x ^= x << 5;
            amp * ((x as f32 / u32::MAX as f32) * 2.0 - 1.0)
        })
        .collect()
}

fn mix(a: &[f32], b: &[f32]) -> Vec<f32> {
    a.iter().zip(b).map(|(x, y)| x + y).collect()
}

#[test]
fn a_long_phrase_is_cut_at_a_quiet_moment_and_the_rest_is_kept() {
    let total = PHRASE_MAX_SECS as f32 + 8.0;
    let signal = talk(total);
    let mut seg = Segmenter::new();
    let mut done = Vec::new();
    for c in signal.chunks(1600) {
        done.extend(seg.push(c));
    }
    assert_eq!(done.len(), 1);
    let first = secs(&done[0]);
    assert!(first <= PHRASE_MAX_SECS as f32 + 0.05, "{first} s");
    assert!(first >= PHRASE_MAX_SECS as f32 - 1.6, "{first} s");
    // The cut lies in a pause between words, not in the middle of one.
    let last_frame = &done[0][done[0].len() - 480..];
    assert!(last_frame.iter().all(|s| s.abs() < 1e-6), "cut inside a word");
    let rest = seg.flush().expect("the remainder is a phrase");
    assert!((first + secs(&rest) - total).abs() < 0.2, "{first} s + {} s", secs(&rest));
}

#[test]
fn a_noisy_microphone_still_splits_phrases_at_pauses() {
    // Background hiss well above the fixed threshold, as from a cheap USB microphone. The
    // speech bursts on top of it must still come out one by one, and the hiss between and
    // after them must count as quiet so the pause limit can run out.
    let bed = noise(12.0, 0.02, 7);
    let mut voice = quiet(4.0);
    voice.extend(talk(1.5));
    voice.extend(quiet(1.5));
    voice.extend(talk(1.5));
    voice.extend(quiet(3.5));
    let signal = mix(&bed, &voice);
    let mut seg = Segmenter::new();
    let mut done = Vec::new();
    for c in signal.chunks(1600) {
        done.extend(seg.push(c));
    }
    assert!(!seg.speaking(), "the hiss after the speech still counts as speech");
    assert!(seg.flush().is_none(), "a phrase is still open in the hiss");
    // The two bursts are the last two phrases (the first seconds, before the level is known,
    // may yield one phrase of hiss), each about as long as the burst.
    assert!(done.len() >= 2, "{} phrases", done.len());
    for p in &done[done.len() - 2..] {
        assert!((1.4..2.6).contains(&secs(p)), "{} s", secs(p));
    }
}

#[test]
fn a_quiet_voice_over_faint_hiss_keeps_every_phrase_whole() {
    // A far or quiet microphone: speech near 0.006 RMS over a 0.002 RMS bed. Each of the three
    // sentences must come out as its own phrase with its start intact.
    let gap = quiet(1.4);
    let voice = cat(&[quiet(2.5), tone(1.5, 0.009), gap.clone(), tone(1.5, 0.009), gap, tone(1.5, 0.009), quiet(1.6)]);
    let signal = mix(&noise(voice.len() as f32 / RATE, 0.002, 5), &voice);
    let phrases = phrases_of(&signal, 1600);
    assert_eq!(phrases.len(), 3, "{} phrases", phrases.len());
    for p in &phrases {
        // 1.5 s of voice plus the lead-in and the tail kept around it, nothing clipped.
        assert!((1.5..2.3).contains(&secs(p)), "{} s", secs(p));
    }
}

#[test]
fn steady_hiss_makes_no_phrases_once_its_level_is_known() {
    // A fan or a noisy preamp at 0.004 RMS: above the fixed floor, so the first two seconds may
    // produce one phrase of hiss, but never anything after the background level is known.
    let signal = noise(20.0, 0.004, 9);
    let mut seg = Segmenter::new();
    let mut done = Vec::new();
    for c in signal.chunks(1600) {
        done.extend(seg.push(c));
    }
    assert!(done.len() <= 1, "{} phrases of hiss", done.len());
    assert!(!seg.speaking());
    assert!(seg.flush().is_none());
}

#[test]
fn splitting_does_not_depend_on_how_the_audio_is_chunked() {
    let signal = cat(&[quiet(0.5), tone(0.9, 0.3), quiet(1.2), tone(0.5, 0.3), quiet(1.5)]);
    let whole = phrases_of(&signal, 1600);
    for chunk in [1usize, 77, 480, 481, 5000] {
        assert_eq!(phrases_of(&signal, chunk), whole, "chunk size {chunk}");
    }
    assert_eq!(whole.len(), 2);
}

#[test]
fn flush_gives_the_phrase_in_progress_and_then_nothing() {
    let mut seg = Segmenter::new();
    assert!(seg.push(&cat(&[quiet(0.3), tone(0.8, 0.3)])).is_empty());
    assert!(seg.speaking());
    assert!(seg.flush().is_some());
    assert!(seg.flush().is_none());
    let mut idle = Segmenter::new();
    idle.push(&quiet(1.0));
    assert!(!idle.speaking());
    assert!(idle.flush().is_none());
}

// ---------- Language and text ----------

#[test]
fn language_tags_map_to_engine_codes() {
    assert_eq!(whisper_lang("de-DE"), Some("de"));
    assert_eq!(whisper_lang("en-US"), Some("en"));
    assert_eq!(whisper_lang("pt_BR"), Some("pt"));
    assert_eq!(whisper_lang("zh-Hans-CN"), Some("zh"));
    assert_eq!(whisper_lang("ZH"), Some("zh"));
    assert_eq!(whisper_lang("nb-NO"), Some("no"));
    assert_eq!(whisper_lang("fil-PH"), Some("tl"));
    assert_eq!(whisper_lang("yue"), Some("yue"));
}

#[test]
fn unknown_or_automatic_language_lets_the_engine_detect() {
    assert_eq!(whisper_lang("auto"), None);
    assert_eq!(whisper_lang(""), None);
    assert_eq!(whisper_lang("  "), None);
    assert_eq!(whisper_lang("xx-YY"), None);
    assert_eq!(whisper_lang("-"), None);
}

#[test]
fn every_interface_language_is_a_known_engine_language() {
    for code in crate::model::LANG_CODES {
        assert!(whisper_lang(code).is_some(), "{code}");
    }
}

#[test]
fn the_reported_language_is_the_chosen_one_or_the_interface_language() {
    assert_eq!(resolved_lang_tag("de-DE", "en"), "de-DE");
    assert_eq!(resolved_lang_tag("auto", "fr"), "fr");
    assert_eq!(resolved_lang_tag("AUTO", "fr"), "fr");
    assert_eq!(resolved_lang_tag("", "ja"), "ja");
    assert_eq!(resolved_lang_tag("  ", "ja"), "ja");
}

#[test]
fn engine_placeholders_for_no_speech_become_empty_text() {
    for raw in ["[BLANK_AUDIO]", " (silence) ", "*music*", "[ Silence ]", "", "   "] {
        assert_eq!(clean_text(raw), "", "{raw:?}");
    }
    assert_eq!(clean_text("  Hello there. "), "Hello there.");
    assert_eq!(clean_text("Das ist (fast) alles"), "Das ist (fast) alles");
    assert_eq!(clean_text("*"), "*");
}

#[test]
fn a_noise_tag_next_to_speech_takes_only_itself_away() {
    assert_eq!(clean_text("(clears throat) Sentence one. Sentence two. [Music]"), "Sentence one. Sentence two.");
    assert_eq!(clean_text("[Musik] [Applaus] Hallo zusammen."), "Hallo zusammen.");
    assert_eq!(clean_text("*lacht* Okay."), "Okay.");
    assert_eq!(clean_text("Ja, (sehr) gut. Danke"), "Ja, (sehr) gut. Danke");
}

#[test]
fn the_audio_window_fits_the_phrase_with_a_margin() {
    // One step is 20 ms; the margin is 64 steps; never below 384 steps.
    assert_eq!(fitted_audio_ctx(0), 384);
    assert_eq!(fitted_audio_ctx(16_000), 384);
    assert_eq!(fitted_audio_ctx(320 * 320), 384);
    assert_eq!(fitted_audio_ctx(320 * 321), 385);
    assert_eq!(fitted_audio_ctx(320 * 321 + 1), 386);
    assert_eq!(fitted_audio_ctx(10 * 16_000), 500 + 64);
    // Never wider than the engine's own 30 s window.
    assert_eq!(fitted_audio_ctx(29 * 16_000), FULL_AUDIO_CTX);
    assert_eq!(fitted_audio_ctx(usize::MAX), FULL_AUDIO_CTX);
}

#[test]
fn a_sparse_loud_frame_still_counts_as_talking() {
    let mut seg = Segmenter::new();
    seg.push(&quiet(2.0));
    // One loud frame early in a 100 ms piece, the rest of it quiet.
    let piece = cat(&[tone(0.03, 0.3), quiet(0.07)]);
    seg.push(&piece);
    assert!(seg.speaking());
    seg.push(&quiet(0.1));
    assert!(!seg.speaking());
}

#[test]
fn threads_follow_the_physical_cores_up_to_eight() {
    assert_eq!(engine_threads(0), 1);
    assert_eq!(engine_threads(1), 1);
    assert_eq!(engine_threads(6), 6);
    assert_eq!(engine_threads(8), 8);
    assert_eq!(engine_threads(20), 8);
}

// ---------- WAV reading ----------

fn wav(format: u16, channels: u16, rate: u32, bits: u16, data: &[u8]) -> Vec<u8> {
    let mut v = Vec::new();
    v.extend_from_slice(b"RIFF");
    v.extend_from_slice(&(36 + data.len() as u32).to_le_bytes());
    v.extend_from_slice(b"WAVEfmt ");
    v.extend_from_slice(&16u32.to_le_bytes());
    v.extend_from_slice(&format.to_le_bytes());
    v.extend_from_slice(&channels.to_le_bytes());
    v.extend_from_slice(&rate.to_le_bytes());
    v.extend_from_slice(&(rate * channels as u32 * bits as u32 / 8).to_le_bytes());
    v.extend_from_slice(&(channels * bits / 8).to_le_bytes());
    v.extend_from_slice(&bits.to_le_bytes());
    v.extend_from_slice(b"data");
    v.extend_from_slice(&(data.len() as u32).to_le_bytes());
    v.extend_from_slice(data);
    v
}

fn pcm16(samples: &[f32]) -> Vec<u8> {
    samples.iter().flat_map(|s| ((s * 32767.0) as i16).to_le_bytes()).collect()
}

#[test]
fn wav_16_bit_mono_reads_back() {
    let src = tone(0.5, 0.4);
    let (rate, mono) = parse_wav(&wav(1, 1, 16_000, 16, &pcm16(&src))).unwrap();
    assert_eq!(rate, 16_000);
    assert_eq!(mono.len(), src.len());
    assert!(mono.iter().zip(&src).all(|(a, b)| (a - b).abs() < 1e-3));
}

#[test]
fn wav_stereo_is_averaged_to_mono() {
    let data: Vec<u8> = [16384i16, -16384, 16384, 0].iter().flat_map(|s| s.to_le_bytes()).collect();
    let (_, mono) = parse_wav(&wav(1, 2, 44_100, 16, &data)).unwrap();
    assert_eq!(mono.len(), 2);
    assert!(mono[0].abs() < 1e-6);
    assert!((mono[1] - 0.25).abs() < 1e-4);
}

#[test]
fn wav_8_24_bit_and_float_are_understood() {
    let (_, m8) = parse_wav(&wav(1, 1, 8_000, 8, &[128, 255, 0])).unwrap();
    assert!(m8[0].abs() < 1e-6 && m8[1] > 0.99 && m8[2] < -0.99);
    let d24: Vec<u8> = vec![0x00, 0x00, 0x40, 0x00, 0x00, 0xC0];
    let (_, m24) = parse_wav(&wav(1, 1, 8_000, 24, &d24)).unwrap();
    assert!((m24[0] - 0.5).abs() < 1e-4 && (m24[1] + 0.5).abs() < 1e-4);
    let df: Vec<u8> = [0.25f32, -0.5].iter().flat_map(|s| s.to_le_bytes()).collect();
    let (_, mf) = parse_wav(&wav(3, 1, 8_000, 32, &df)).unwrap();
    assert_eq!(mf, vec![0.25, -0.5]);
}

#[test]
fn wav_with_extra_chunks_and_a_cut_off_data_chunk_still_reads() {
    let mut v = wav(1, 1, 16_000, 16, &pcm16(&tone(0.2, 0.3)));
    // A LIST chunk (odd size, so with a pad byte) between fmt and data.
    let at = 36;
    let mut extra = Vec::new();
    extra.extend_from_slice(b"LIST");
    extra.extend_from_slice(&3u32.to_le_bytes());
    extra.extend_from_slice(&[1, 2, 3, 0]);
    v.splice(at..at, extra);
    assert!(parse_wav(&v).is_ok());
    // The header claims more data than the file holds.
    let mut cut = wav(1, 1, 16_000, 16, &pcm16(&tone(0.2, 0.3)));
    cut.truncate(cut.len() - 7);
    assert!(parse_wav(&cut).is_ok());
}

#[test]
fn wav_garbage_is_refused_without_a_panic() {
    assert_eq!(parse_wav(b"").unwrap_err(), "wav-invalid");
    assert_eq!(parse_wav(b"RIFF").unwrap_err(), "wav-invalid");
    assert_eq!(parse_wav(&[7u8; 100]).unwrap_err(), "wav-invalid");
    assert_eq!(parse_wav(&wav(1, 0, 16_000, 16, &[0, 0])).unwrap_err(), "wav-invalid");
    assert_eq!(parse_wav(&wav(1, 1, 0, 16, &[0, 0])).unwrap_err(), "wav-invalid");
    assert_eq!(parse_wav(&wav(2, 1, 16_000, 4, &[0, 0])).unwrap_err(), "wav-unsupported");
    let no_data = wav(1, 1, 16_000, 16, &[]);
    assert!(parse_wav(&no_data[..36]).is_err());
    for cut in 0..80 {
        let _ = parse_wav(&wav(1, 1, 16_000, 16, &[1, 2, 3, 4])[..cut.min(48)]);
    }
}

// ---------- Fake engines ----------

#[derive(Default)]
struct Calls(Mutex<Vec<(usize, Option<String>)>>);

struct Numbered {
    calls: Arc<Calls>,
    fail: bool,
}

impl Transcribe for Numbered {
    fn transcribe(&mut self, samples: &[f32], lang: Option<&str>) -> Result<String, String> {
        let mut c = self.calls.0.lock().unwrap();
        c.push((samples.len(), lang.map(str::to_string)));
        if self.fail {
            return Err("engine broke".to_string());
        }
        Ok(format!("phrase {}", c.len()))
    }
}

// Blocks inside a phrase until released, and says when it got there.
struct Gated {
    started: mpsc::Sender<()>,
    release: mpsc::Receiver<()>,
}

impl Transcribe for Gated {
    fn transcribe(&mut self, _: &[f32], _: Option<&str>) -> Result<String, String> {
        let _ = self.started.send(());
        self.release.recv_timeout(Duration::from_secs(10)).map_err(|_| "never released".to_string())?;
        Ok("late words".to_string())
    }
}

// Works on a phrase until told to abort, like the real engine's abort callback.
struct Stubborn {
    started: mpsc::Sender<()>,
    abort: Arc<AtomicBool>,
}

impl Transcribe for Stubborn {
    fn transcribe(&mut self, _: &[f32], _: Option<&str>) -> Result<String, String> {
        let _ = self.started.send(());
        // Far longer than a busy machine needs to abort: text from here means nothing cut it short.
        let until = Instant::now() + Duration::from_secs(60);
        while Instant::now() < until {
            if self.abort.load(Ordering::SeqCst) {
                return Err("aborted".to_string());
            }
            std::thread::sleep(Duration::from_millis(2));
        }
        Ok("too slow".to_string())
    }
}

fn config(auto_stop_sec: u32, max_sec: u32) -> SessionConfig {
    SessionConfig { lang: Some("de"), auto_stop_sec, max_sec, poll: Duration::from_millis(1), interim: false, phrase: PhraseLimits::DEFAULT }
}

type Texts = Arc<Mutex<Vec<String>>>;

fn collector() -> (Texts, Arc<dyn Fn(String) + Send + Sync>) {
    let texts: Texts = Arc::default();
    let sink = texts.clone();
    (texts, Arc::new(move |t| sink.lock().unwrap().push(t)))
}

// Feeds a clip in 100 ms pieces, then asks for a manual stop and keeps returning nothing.
fn clip_feed(samples: Vec<f32>, stop: mpsc::Sender<&'static str>) -> impl FnMut() -> Result<Vec<f32>, &'static str> {
    let mut q: VecDeque<Vec<f32>> = samples.chunks(1600).map(|c| c.to_vec()).collect();
    move || match q.pop_front() {
        Some(c) => Ok(c),
        None => {
            let _ = stop.send("manual");
            Ok(Vec::new())
        }
    }
}

fn run_clip(clip: Vec<f32>, engine: Box<dyn Transcribe + Send>, cfg: SessionConfig) -> (SessionOutcome, Vec<String>) {
    let (tx, rx) = mpsc::channel();
    let (texts, sink) = collector();
    let mut feed = clip_feed(clip, tx);
    let outcome = run_pipeline(&cfg, engine, &mut feed, &rx, &Arc::new(AtomicBool::new(false)), sink);
    let out = texts.lock().unwrap().clone();
    (outcome, out)
}

// ---------- Session loop ----------

#[test]
fn each_phrase_is_transcribed_in_order_with_the_chosen_language() {
    let calls = Arc::new(Calls::default());
    let clip = cat(&[quiet(0.5), tone(0.8, 0.3), quiet(1.3), tone(0.6, 0.3), quiet(1.3), tone(0.5, 0.3)]);
    let (outcome, texts) = run_clip(clip, Box::new(Numbered { calls: calls.clone(), fail: false }), config(0, 600));
    assert_eq!(texts, vec!["phrase 1", "phrase 2", "phrase 3"]);
    assert_eq!(outcome.reason, "manual");
    assert_eq!(outcome.phrases, 3);
    assert!(outcome.error.is_none());
    let seen = calls.0.lock().unwrap();
    assert!(seen.iter().all(|(_, lang)| lang.as_deref() == Some("de")));
}

#[test]
fn the_phrase_still_being_spoken_when_the_user_stops_is_not_lost() {
    let (outcome, texts) = run_clip(tone(1.0, 0.3), Box::new(Numbered { calls: Arc::default(), fail: false }), config(0, 600));
    assert_eq!(texts, vec!["phrase 1"]);
    assert_eq!(outcome.reason, "manual");
}

#[test]
fn a_session_of_silence_ends_by_the_pause_limit_having_heard_nothing() {
    let (tx, rx) = mpsc::channel::<&'static str>();
    let _keep_open = tx;
    let (texts, sink) = collector();
    let mut feed = || -> Result<Vec<f32>, &'static str> {
        std::thread::sleep(Duration::from_millis(5));
        Ok(quiet(0.1))
    };
    let t0 = Instant::now();
    let outcome = run_pipeline(
        &config(1, 600),
        Box::new(Numbered { calls: Arc::default(), fail: false }),
        &mut feed,
        &rx,
        &Arc::new(AtomicBool::new(false)),
        sink,
    );
    assert_eq!(outcome.reason, "silence");
    assert_eq!(outcome.phrases, 0);
    assert!(outcome.error.is_none());
    assert!(texts.lock().unwrap().is_empty());
    assert!(t0.elapsed() >= Duration::from_secs(1) && t0.elapsed() < Duration::from_secs(4));
}

#[test]
fn speech_keeps_the_pause_limit_from_running_out() {
    // Tone with short gaps for longer than the limit: it must end by the time limit instead.
    let (tx, rx) = mpsc::channel::<&'static str>();
    let _keep_open = tx;
    let (texts, sink) = collector();
    let mut n = 0u32;
    let mut feed = move || -> Result<Vec<f32>, &'static str> {
        std::thread::sleep(Duration::from_millis(5));
        n += 1;
        Ok(if n.is_multiple_of(8) { quiet(0.1) } else { tone(0.1, 0.3) })
    };
    let outcome = run_pipeline(
        &config(1, 2),
        Box::new(Numbered { calls: Arc::default(), fail: false }),
        &mut feed,
        &rx,
        &Arc::new(AtomicBool::new(false)),
        sink,
    );
    assert_eq!(outcome.reason, "max");
    assert!(outcome.phrases >= 1);
    assert!(!texts.lock().unwrap().is_empty());
}

#[test]
fn a_lost_microphone_ends_the_session_with_the_mic_error() {
    let (_tx, rx) = mpsc::channel::<&'static str>();
    let (_texts, sink) = collector();
    let mut n = 0;
    let mut feed = move || -> Result<Vec<f32>, &'static str> {
        n += 1;
        if n > 3 { Err("voice-mic") } else { Ok(tone(0.1, 0.3)) }
    };
    let outcome = run_pipeline(
        &config(0, 600),
        Box::new(Numbered { calls: Arc::default(), fail: false }),
        &mut feed,
        &rx,
        &Arc::new(AtomicBool::new(false)),
        sink,
    );
    assert_eq!(outcome.reason, "error");
    assert_eq!(outcome.error.as_deref(), Some("voice-mic"));
}

#[test]
fn what_was_said_before_the_microphone_was_lost_is_still_written_out() {
    let (_tx, rx) = mpsc::channel::<&'static str>();
    let (texts, sink) = collector();
    let mut parts = vec![tone(0.8, 0.3), cat(&[quiet(1.3), tone(0.8, 0.3)])].into_iter();
    let mut feed = move || parts.next().ok_or("voice-mic");
    let outcome = run_pipeline(
        &config(0, 600),
        Box::new(Numbered { calls: Arc::default(), fail: false }),
        &mut feed,
        &rx,
        &Arc::new(AtomicBool::new(false)),
        sink,
    );
    assert_eq!(outcome.error.as_deref(), Some("voice-mic"));
    assert_eq!(*texts.lock().unwrap(), vec!["phrase 1", "phrase 2"]);
}

#[test]
fn a_failing_engine_ends_the_session_with_an_error() {
    let clip = cat(&[tone(0.8, 0.3), quiet(1.0), tone(0.8, 0.3), quiet(1.0)]);
    let (outcome, texts) = run_clip(clip, Box::new(Numbered { calls: Arc::default(), fail: true }), config(0, 600));
    assert_eq!(outcome.reason, "error");
    assert_eq!(outcome.error.as_deref(), Some("voice-failed"));
    assert!(texts.is_empty());
}

#[test]
fn a_dropped_stop_channel_counts_as_a_shutdown() {
    let (tx, rx) = mpsc::channel::<&'static str>();
    drop(tx);
    let (_texts, sink) = collector();
    let mut feed = || -> Result<Vec<f32>, &'static str> { Ok(Vec::new()) };
    let outcome = run_pipeline(
        &config(0, 600),
        Box::new(Numbered { calls: Arc::default(), fail: false }),
        &mut feed,
        &rx,
        &Arc::new(AtomicBool::new(false)),
        sink,
    );
    assert_eq!(outcome.reason, "shutdown");
    assert!(outcome.error.is_none());
}

#[test]
fn a_manual_stop_during_transcription_waits_for_the_text() {
    let (stop_tx, stop_rx) = mpsc::channel::<&'static str>();
    let (started_tx, started_rx) = mpsc::channel();
    let (release_tx, release_rx) = mpsc::channel();
    let (texts, sink) = collector();
    let handle = std::thread::spawn(move || {
        // A phrase, then endless silence: only the stop message ends the session.
        let mut q: VecDeque<Vec<f32>> = cat(&[tone(0.8, 0.3), quiet(0.9)]).chunks(1600).map(|c| c.to_vec()).collect();
        let mut feed = move || -> Result<Vec<f32>, &'static str> {
            std::thread::sleep(Duration::from_millis(2));
            Ok(q.pop_front().unwrap_or_else(|| quiet(0.1)))
        };
        run_pipeline(
            &config(0, 600),
            Box::new(Gated { started: started_tx, release: release_rx }),
            &mut feed,
            &stop_rx,
            &Arc::new(AtomicBool::new(false)),
            sink,
        )
    });
    started_rx.recv_timeout(Duration::from_secs(5)).expect("the phrase reached the engine");
    stop_tx.send("manual").unwrap();
    std::thread::sleep(Duration::from_millis(150));
    assert!(!handle.is_finished(), "the session ended before the engine finished the phrase");
    release_tx.send(()).unwrap();
    let outcome = handle.join().unwrap();
    assert_eq!(outcome.reason, "manual");
    assert_eq!(outcome.phrases, 1);
    assert_eq!(texts.lock().unwrap().clone(), vec!["late words"]);
}

fn shutdown_while_transcribing(first_stop: Option<&'static str>) -> (SessionOutcome, Vec<String>) {
    let (stop_tx, stop_rx) = mpsc::channel::<&'static str>();
    let (started_tx, started_rx) = mpsc::channel();
    let abort = Arc::new(AtomicBool::new(false));
    let engine_abort = abort.clone();
    let (texts, sink) = collector();
    let handle = std::thread::spawn(move || {
        let mut q: VecDeque<Vec<f32>> = cat(&[tone(0.8, 0.3), quiet(0.9)]).chunks(1600).map(|c| c.to_vec()).collect();
        let mut feed = move || -> Result<Vec<f32>, &'static str> {
            std::thread::sleep(Duration::from_millis(2));
            Ok(q.pop_front().unwrap_or_else(|| quiet(0.1)))
        };
        run_pipeline(&config(0, 600), Box::new(Stubborn { started: started_tx, abort: engine_abort }), &mut feed, &stop_rx, &abort, sink)
    });
    started_rx.recv_timeout(Duration::from_secs(60)).expect("the phrase reached the engine");
    // The channel keeps the order, so the pipeline reads the first stop before the shutdown.
    if let Some(first) = first_stop {
        stop_tx.send(first).unwrap();
    }
    stop_tx.send("shutdown").unwrap();
    let outcome = handle.join().unwrap();
    let out = texts.lock().unwrap().clone();
    (outcome, out)
}

#[test]
fn a_shutdown_during_transcription_aborts_the_engine_at_once() {
    let (outcome, texts) = shutdown_while_transcribing(None);
    assert_eq!(outcome.reason, "shutdown");
    assert!(outcome.error.is_none(), "an aborted phrase is not a failure");
    assert!(texts.is_empty(), "the engine was not aborted: {texts:?}");
}

#[test]
fn a_shutdown_while_a_manual_stop_is_still_waiting_for_text_cuts_it_short() {
    let (outcome, texts) = shutdown_while_transcribing(Some("manual"));
    assert_eq!(outcome.reason, "shutdown");
    assert!(outcome.error.is_none());
    assert!(texts.is_empty(), "the engine was not aborted: {texts:?}");
}

#[test]
fn a_wav_file_goes_through_the_same_pipeline() {
    let clip = cat(&[quiet(0.5), tone(0.8, 0.3), quiet(1.3), tone(0.6, 0.3), quiet(0.5)]);
    // At 48 kHz, as most recorders write it: the resampler runs before the phrase splitter.
    let at48: Vec<f32> = clip.iter().flat_map(|s| [*s, *s, *s]).collect();
    let bytes = wav(1, 1, 48_000, 16, &pcm16(&at48));
    let calls = Arc::new(Calls::default());
    let mut engine = Numbered { calls: calls.clone(), fail: false };
    let out = transcribe_wav_bytes(&mut engine, &bytes, Some("en")).unwrap();
    assert_eq!(out, vec!["phrase 1", "phrase 2"]);
    assert!(calls.0.lock().unwrap().iter().all(|(_, l)| l.as_deref() == Some("en")));
    assert_eq!(transcribe_wav_bytes(&mut engine, b"nope", None).unwrap_err(), "wav-invalid");
    let mut failing = Numbered { calls: Arc::default(), fail: true };
    assert!(transcribe_wav_bytes(&mut failing, &bytes, None).is_err());
}

#[test]
fn a_file_with_only_silence_gives_no_text() {
    let bytes = wav(1, 1, 16_000, 16, &pcm16(&quiet(2.0)));
    let mut engine = Numbered { calls: Arc::default(), fail: false };
    assert!(transcribe_wav_bytes(&mut engine, &bytes, None).unwrap().is_empty());
}

// ---------- Model cache ----------

#[test]
fn the_cache_loads_once_per_model_and_reuses_it() {
    let cache: ModelCache<u32> = ModelCache::new();
    let loads = AtomicBool::new(false);
    let a = cache.acquire("base", None, || Ok(7)).unwrap();
    let b = cache.acquire("base", None, || {
        loads.store(true, Ordering::SeqCst);
        Ok(8)
    });
    assert_eq!(*a, 7);
    assert_eq!(*b.unwrap(), 7);
    assert!(!loads.load(Ordering::SeqCst), "a loaded model must not load again");
    let c = cache.acquire("small", None, || Ok(9)).unwrap();
    assert_eq!(*c, 9);
    assert!(cache.is_loaded());
}

// A load that outlived its limit still holds the cache: the window has to hear of the end anyway,
// and the model that arrives later must not stay in memory for good.
#[test]
fn a_late_end_is_reported_while_the_load_still_holds_the_cache() {
    let cache: Arc<ModelCache<u32>> = Arc::new(ModelCache::new());
    let (inside_tx, inside_rx) = mpsc::channel();
    let (go_tx, go_rx) = mpsc::channel::<()>();
    let loading = cache.clone();
    let loader = std::thread::spawn(move || {
        let load = move || {
            inside_tx.send(()).unwrap();
            let _ = go_rx.recv();
            Ok(1)
        };
        loading.acquire("base", None, load).map(|_| ())
    });
    inside_rx.recv_timeout(Duration::from_secs(10)).unwrap();
    let (report_tx, report_rx) = mpsc::channel();
    let releasing = cache.clone();
    let session = std::thread::spawn(move || {
        let release = move || {
            releasing.release(Instant::now());
        };
        end_session(true, release, move || report_tx.send(()).unwrap());
    });
    report_rx.recv_timeout(Duration::from_secs(10)).expect("the end is reported while the load still runs");
    go_tx.send(()).unwrap();
    loader.join().unwrap().unwrap();
    session.join().unwrap();
    let keep = Duration::from_secs(300);
    assert!(matches!(cache.sweep(Instant::now() + keep, keep), Sweep::Done));
    assert!(!cache.is_loaded(), "the late model is marked idle and freed after the keep time");
}

#[test]
fn a_late_release_leaves_the_model_of_a_newer_session_alone() {
    let cache: ModelCache<u32> = ModelCache::new();
    cache.acquire("base", None, || Ok(1)).unwrap();
    let keep = Duration::from_secs(300);
    assert!(!cache.release_unless(Instant::now(), || true));
    assert!(matches!(cache.sweep(Instant::now() + keep, keep), Sweep::Wait(_)));
    assert!(cache.is_loaded(), "a model in use is never marked idle");
    assert!(cache.release_unless(Instant::now(), || false), "without a user it is released as before");
}

#[test]
fn a_replaced_model_file_loads_again() {
    let cache: ModelCache<u32> = ModelCache::new();
    let before = Some(FileStamp { size: 10, modified_ns: 1 });
    let after = Some(FileStamp { size: 10, modified_ns: 2 });
    assert_eq!(*cache.acquire("own", before, || Ok(1)).unwrap(), 1);
    assert_eq!(*cache.acquire("own", before, || Ok(2)).unwrap(), 1);
    assert_eq!(*cache.acquire("own", after, || Ok(3)).unwrap(), 3);
}

#[test]
fn forgetting_a_model_frees_only_that_one() {
    let cache: ModelCache<u32> = ModelCache::new();
    cache.acquire("base", None, || Ok(1)).unwrap();
    cache.forget("small");
    assert!(cache.is_loaded(), "another model's delete must not free this one");
    cache.forget("base");
    assert!(!cache.is_loaded());
}

#[test]
fn a_failed_load_leaves_the_cache_empty() {
    let cache: ModelCache<u32> = ModelCache::new();
    cache.acquire("base", None, || Ok(1)).unwrap();
    assert_eq!(cache.acquire("small", None, || Err("broken file".to_string())).unwrap_err(), "broken file");
    assert!(!cache.is_loaded());
}

#[test]
fn the_model_is_freed_only_after_the_keep_time_idle() {
    let cache: ModelCache<u32> = ModelCache::new();
    let keep = Duration::from_secs(300);
    cache.acquire("base", None, || Ok(1)).unwrap();
    let t0 = Instant::now();
    // In use: never freed, however long it takes.
    assert!(matches!(cache.sweep(t0 + keep * 3, keep), Sweep::Wait(d) if d == keep));
    assert!(cache.is_loaded());
    assert!(cache.release(t0), "the first release asks for a timer");
    assert!(!cache.release(t0), "a second one does not");
    match cache.sweep(t0 + Duration::from_secs(100), keep) {
        Sweep::Wait(d) => assert_eq!(d, Duration::from_secs(200)),
        Sweep::Done => panic!("freed too early"),
    }
    assert!(cache.is_loaded());
    assert!(matches!(cache.sweep(t0 + keep, keep), Sweep::Done));
    assert!(!cache.is_loaded());
    // Nothing left: the timer ends, and a later session can start a new one.
    assert!(matches!(cache.sweep(t0 + keep * 2, keep), Sweep::Done));
    cache.acquire("base", None, || Ok(2)).unwrap();
    assert!(cache.release(t0 + keep * 2));
}

#[test]
fn using_the_model_again_restarts_the_idle_time() {
    let cache: ModelCache<u32> = ModelCache::new();
    let keep = Duration::from_secs(300);
    cache.acquire("base", None, || Ok(1)).unwrap();
    let t0 = Instant::now();
    cache.release(t0);
    cache.acquire("base", None, || Ok(2)).unwrap();
    assert!(matches!(cache.sweep(t0 + keep * 2, keep), Sweep::Wait(_)), "a model in use stays");
    cache.release(t0 + keep * 2);
    assert!(matches!(cache.sweep(t0 + keep * 2 + Duration::from_secs(10), keep), Sweep::Wait(_)));
    assert!(cache.is_loaded());
}

#[test]
fn the_release_timer_really_frees_an_idle_model() {
    let cache: &'static ModelCache<u32> = Box::leak(Box::new(ModelCache::new()));
    cache.acquire("base", None, || Ok(1)).unwrap();
    assert!(cache.release(Instant::now()));
    spawn_sweeper(cache, Box::leak(Box::new(KeepClock::new(Duration::from_millis(60)))));
    let until = Instant::now() + Duration::from_secs(5);
    while cache.is_loaded() && Instant::now() < until {
        std::thread::sleep(Duration::from_millis(10));
    }
    assert!(!cache.is_loaded());
}

// ---------- Active model marker ----------

#[test]
fn the_active_marker_is_set_for_the_guard_and_cleared_on_every_way_out() {
    let slot: Mutex<Option<String>> = Mutex::new(None);
    {
        let _g = ActiveModelGuard::set(&slot, "small");
        assert_eq!(slot.lock().unwrap().as_deref(), Some("small"));
    }
    assert!(slot.lock().unwrap().is_none());
    let panicked = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let _g = ActiveModelGuard::set(&slot, "base");
        panic!("session blew up");
    }));
    assert!(panicked.is_err());
    assert!(slot.lock().unwrap().is_none(), "a panic must not leave the model locked");
}

#[test]
fn a_model_held_by_a_guard_cannot_be_deleted() {
    let slot: Mutex<Option<String>> = Mutex::new(None);
    let dir = std::env::temp_dir().join(format!("ps-whisper-guard-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let model = &WHISPER_MODELS[0];
    std::fs::write(dir.join(model.asset.file), b"x").unwrap();
    {
        let _g = ActiveModelGuard::set(&slot, model.id);
        assert!(delete_model_in(&dir, model, &slot).is_err());
        assert!(dir.join(model.asset.file).exists());
    }
    assert!(delete_model_in(&dir, model, &slot).is_ok());
    assert!(!dir.join(model.asset.file).exists());
    let _ = std::fs::remove_dir_all(&dir);
}

// ---------- Test hooks ----------

#[test]
fn the_test_hooks_refuse_without_the_start_up_variable() {
    use crate::whisper_cmds::*;
    // The unit-test process never ran the start-up read with the variable set.
    assert_eq!(require_test_hooks(false), Err(TEST_HOOKS_OFF.to_string()));
    assert!(require_test_hooks(true).is_ok());
    assert_eq!(whisper_transcribe_file("none.wav".to_string(), None, None), Err(TEST_HOOKS_OFF.to_string()));
    assert_eq!(whisper_test_corrupt_next_download(), Err(TEST_HOOKS_OFF.to_string()));
    assert!(!WHISPER_CORRUPT_NEXT.load(Ordering::SeqCst), "a refused hook must not arm anything");
}

#[test]
fn the_file_hook_treats_unc_and_device_paths_as_not_local() {
    use crate::whisper_cmds::is_network_or_device_path;
    for p in [r"\\server\share\a.wav", "//server/share/a.wav", r"\\?\C:\a.wav", r"\/server\a.wav"] {
        assert!(is_network_or_device_path(p), "{p}");
    }
    for p in [r"C:\Users\Public\example\a.wav", "a.wav", r"\a.wav", "/a.wav", ""] {
        assert!(!is_network_or_device_path(p), "{p}");
    }
}

#[test]
fn an_armed_download_arrives_damaged_once_and_the_hash_rejects_it() {
    use std::io::{Cursor, Read};
    let body: Vec<u8> = (0..5000u32).map(|i| (i % 251) as u8).collect();
    let dir = std::env::temp_dir().join(format!("ps-whisper-corrupt-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let hash: &'static str = Box::leak(hex_lower(&sha256(&body)).into_boxed_str());
    let asset = WhisperAsset { file: "m.bin", url: "https://example.invalid/m.bin", bytes: body.len() as u64, sha256: hash };
    let armed = AtomicBool::new(true);
    let served = body.clone();
    let open = |_: &str| -> Result<WhisperBody, String> {
        let plain: WhisperBody = (Box::new(Cursor::new(served.clone())) as Box<dyn Read>, Some(served.len() as u64));
        Ok(maybe_corrupt(plain, &armed))
    };
    let cancel = AtomicBool::new(false);
    assert_eq!(fetch_asset(&asset, &dir, &cancel, &open, &mut |_, _| {}).unwrap_err(), WHISPER_ERR_DAMAGED);
    assert!(!dir.join("m.bin").exists());
    assert!(!dir.join("m.bin.part").exists());
    assert!(!armed.load(Ordering::SeqCst), "the damage happens once");
    // The next download is clean again.
    assert!(fetch_asset(&asset, &dir, &cancel, &open, &mut |_, _| {}).is_ok());
    assert_eq!(std::fs::read(dir.join("m.bin")).unwrap(), body);
    let _ = std::fs::remove_dir_all(&dir);
}

// The library panics when voice-activity detection is enabled before its model path is set;
// the transcriber must not hit that on any phrase.
#[cfg(feature = "whisper")]
#[test]
fn voice_activity_detection_is_set_up_without_a_panic() {
    use whisper_rs::{FullParams, SamplingStrategy};
    let mut params = FullParams::new(SamplingStrategy::Greedy { best_of: 1 });
    crate::whisper_engine::real::apply_vad(&mut params, "silero.bin", VadSettings::TUNED);
}

// A memory shortage reaches the window with the GB the failing model needs, so the message
// names that model even when a fallback model was the one loaded.
#[cfg(feature = "whisper")]
#[test]
fn a_memory_shortage_keeps_its_gb_suffix_through_the_load_failure_key() {
    use crate::whisper_engine::real::load_failure_key;
    let asset = &WHISPER_MODELS[0].asset;
    let missing = std::path::Path::new("no-such-dir").join("none.bin");
    assert_eq!(load_failure_key("voice-whisper-ram:6", &missing, asset), "voice-whisper-ram:6");
    assert_eq!(load_failure_key(VOICE_ERR_CPU, &missing, asset), VOICE_ERR_CPU);
}

// ---------- Live preview ----------

type Log = Arc<Mutex<Vec<(&'static str, String)>>>;

// Answers a preview with `preview` and a finished phrase with `last`; the preview-style pass
// that follows a final pass (the retry of an empty one) answers `retry`.
struct Previewing {
    preview: &'static str,
    last: &'static str,
    retry: &'static str,
    after_final: bool,
}

fn previewing(preview: &'static str, last: &'static str, retry: &'static str) -> Previewing {
    Previewing { preview, last, retry, after_final: false }
}

impl Transcribe for Previewing {
    fn transcribe(&mut self, _: &[f32], _: Option<&str>) -> Result<String, String> {
        self.after_final = self.last.is_empty();
        Ok(self.last.to_string())
    }
    fn transcribe_cancellable(&mut self, _: &[f32], _: Option<&str>, _: &Arc<AtomicBool>) -> Result<String, String> {
        if std::mem::take(&mut self.after_final) {
            return Ok(self.retry.to_string());
        }
        Ok(self.preview.to_string())
    }
}

fn run_with_previews(clip: Vec<f32>, engine: Previewing, interim: bool) -> (SessionOutcome, Vec<(&'static str, String)>) {
    let (tx, rx) = mpsc::channel();
    let log: Log = Arc::default();
    let (l1, l2) = (log.clone(), log.clone());
    let on_text: TextSink = Arc::new(move |t| l1.lock().unwrap().push(("text", t)));
    let on_partial: TextSink = Arc::new(move |t| l2.lock().unwrap().push(("partial", t)));
    // 100 ms pieces with a short real pause each, so the worker gets idle moments between them.
    let mut q: VecDeque<Vec<f32>> = clip.chunks(1600).map(|c| c.to_vec()).collect();
    let mut feed = move || -> Result<Vec<f32>, &'static str> {
        std::thread::sleep(Duration::from_millis(3));
        match q.pop_front() {
            Some(c) => Ok(c),
            None => {
                let _ = tx.send("manual");
                Ok(Vec::new())
            }
        }
    };
    let mut cfg = config(0, 600);
    cfg.interim = interim;
    let outcome = run_pipeline_with(&cfg, Box::new(engine), &mut feed, &rx, &Arc::new(AtomicBool::new(false)), on_text, LiveHooks { partial: Some(on_partial), ..Default::default() });
    let out = log.lock().unwrap().clone();
    (outcome, out)
}

#[test]
fn a_preview_shows_while_speaking_and_the_final_text_follows_once() {
    let clip = cat(&[quiet(0.5), talk(4.0), quiet(1.0)]);
    let (outcome, log) = run_with_previews(clip, previewing("so far", "all of it", "unused"), true);
    assert_eq!(outcome.phrases, 1);
    let finals: Vec<usize> = log.iter().enumerate().filter(|(_, e)| e.0 == "text").map(|(i, _)| i).collect();
    assert_eq!(finals.len(), 1, "{log:?}");
    assert_eq!(log[finals[0]].1, "all of it");
    let previews = log.iter().filter(|e| e.0 == "partial" && e.1 == "so far").count();
    assert!(previews >= 1, "no preview before the final: {log:?}");
    // Nothing of that phrase comes after its final text.
    assert!(log[finals[0] + 1..].iter().all(|e| e.0 != "partial" || e.1.is_empty()), "{log:?}");
}

#[test]
fn without_the_setting_there_is_no_preview() {
    let clip = cat(&[quiet(0.5), talk(4.0), quiet(1.0)]);
    let (_, log) = run_with_previews(clip, previewing("so far", "all of it", "unused"), false);
    assert_eq!(log, vec![("text", "all of it".to_string())]);
}

#[test]
fn a_preview_whose_phrase_holds_no_text_is_cleared() {
    let clip = cat(&[quiet(0.5), talk(3.0), quiet(1.0)]);
    let (outcome, log) = run_with_previews(clip, previewing("noise words", "", ""), true);
    assert_eq!(outcome.phrases, 0);
    assert!(log.iter().any(|e| e.1 == "noise words"), "fixture: no preview shown: {log:?}");
    assert_eq!(log.last(), Some(&("partial", String::new())), "{log:?}");
    assert!(log.iter().all(|e| e.0 != "text"));
}

#[test]
fn an_empty_final_pass_after_a_shown_preview_is_tried_once_more() {
    let clip = cat(&[quiet(0.5), talk(3.0), quiet(1.0)]);
    let (outcome, log) = run_with_previews(clip, previewing("half a sen", "", "half a sentence"), true);
    assert_eq!(outcome.phrases, 1);
    let texts: Vec<&str> = log.iter().filter(|e| e.0 == "text").map(|e| e.1.as_str()).collect();
    assert_eq!(texts, ["half a sentence"], "{log:?}");
}

#[test]
fn an_empty_final_pass_without_a_preview_is_not_tried_again() {
    let clip = cat(&[quiet(0.5), talk(3.0), quiet(1.0)]);
    // Previews off: nothing was shown, so an empty phrase stays empty.
    let (outcome, log) = run_with_previews(clip, previewing("unused", "", "should not appear"), false);
    assert_eq!(outcome.phrases, 0);
    // Only the empty end-of-phrase partial: no text, and no second pass.
    assert!(log.iter().all(|e| e.0 == "partial" && e.1.is_empty()), "{log:?}");
}

#[test]
fn an_empty_final_pass_for_the_phrase_the_stop_cut_off_is_tried_once_more() {
    // No pause after the speech: the stop ends the phrase in the middle, and with the live
    // preview off nothing was shown, yet the cut-off words must not be lost.
    let clip = cat(&[quiet(0.5), talk(3.0)]);
    let (outcome, log) = run_with_previews(clip, previewing("unused", "", "the words before the stop"), false);
    assert_eq!(outcome.phrases, 1, "{log:?}");
    let texts: Vec<&str> = log.iter().filter(|e| e.0 == "text").map(|e| e.1.as_str()).collect();
    assert_eq!(texts, ["the words before the stop"], "{log:?}");
}

#[test]
fn what_arrived_just_before_a_manual_stop_is_still_transcribed() {
    // The stop is already waiting when the loop looks for it, so the speech handed over by the
    // same poll would be lost without one last pull.
    let (tx, rx) = mpsc::channel();
    let (texts, sink) = collector();
    let mut n = 0;
    let mut feed = move || -> Result<Vec<f32>, &'static str> {
        n += 1;
        match n {
            1 => {
                let _ = tx.send("manual");
                Ok(quiet(0.3))
            }
            2 => Ok(tone(1.0, 0.3)),
            _ => Ok(Vec::new()),
        }
    };
    let outcome = run_pipeline(&config(0, 600), Box::new(Numbered { calls: Arc::default(), fail: false }), &mut feed, &rx, &Arc::new(AtomicBool::new(false)), sink);
    assert_eq!(outcome.reason, "manual");
    assert_eq!(*texts.lock().unwrap(), vec!["phrase 1".to_string()]);
}

// Takes its time over every phrase, like a big model on a slow computer.
struct Slow;

impl Transcribe for Slow {
    fn transcribe(&mut self, _: &[f32], _: Option<&str>) -> Result<String, String> {
        std::thread::sleep(Duration::from_millis(1500));
        Ok("late text".to_string())
    }
}

// Returns its text only once the end of listening has been reported (or after ten seconds, so a
// regression fails instead of hanging): the order does not depend on how fast the host is.
struct LateUntilEnded(mpsc::Receiver<()>);

impl Transcribe for LateUntilEnded {
    fn transcribe(&mut self, _: &[f32], _: Option<&str>) -> Result<String, String> {
        let _ = self.0.recv_timeout(Duration::from_secs(10));
        Ok("late text".to_string())
    }
}

#[test]
fn the_end_of_listening_is_reported_before_the_last_phrase_is_written() {
    let (_tx, rx) = mpsc::channel::<&'static str>();
    let (ended_tx, ended_rx) = mpsc::channel::<()>();
    let log: Log = Arc::default();
    let (l1, l2) = (log.clone(), log.clone());
    let on_text: TextSink = Arc::new(move |t| l1.lock().unwrap().push(("text", t)));
    let ended: Box<dyn Fn(&'static str) + Send> = Box::new(move |r| {
        l2.lock().unwrap().push(("ended", r.to_string()));
        let _ = ended_tx.send(());
    });
    let started = Instant::now();
    let clip = cat(&[quiet(0.3), talk(1.0)]);
    let mut q: VecDeque<Vec<f32>> = clip.chunks(1600).map(|c| c.to_vec()).collect();
    // After the speech the microphone only delivers silence, until the pause limit ends it.
    let mut feed = move || -> Result<Vec<f32>, &'static str> { Ok(q.pop_front().unwrap_or_else(|| quiet(0.1))) };
    let hooks = LiveHooks { listening_ended: Some(ended), ..Default::default() };
    let outcome = run_pipeline_with(&config(1, 600), Box::new(LateUntilEnded(ended_rx)), &mut feed, &rx, &Arc::new(AtomicBool::new(false)), on_text, hooks);
    assert_eq!(outcome.reason, "silence");
    assert_eq!(outcome.phrases, 1);
    let log = log.lock().unwrap().clone();
    assert_eq!(log, vec![("ended", "silence".to_string()), ("text", "late text".to_string())]);
    assert!(started.elapsed() < Duration::from_secs(10));
}

// The number of pulls made when the start hook fired, per firing, so a sound cannot play for a
// microphone that has not delivered anything yet.
fn pulls_when_the_start_hook_fired(empty_first: usize, audio: Vec<f32>) -> Vec<usize> {
    let (tx, rx) = mpsc::channel();
    let pulls = Arc::new(AtomicUsize::new(0));
    let fired: Arc<Mutex<Vec<usize>>> = Arc::default();
    let (p, f) = (pulls.clone(), fired.clone());
    let started: Box<dyn Fn() + Send> = Box::new(move || f.lock().unwrap().push(p.load(Ordering::SeqCst)));
    let mut inner = clip_feed(audio, tx);
    let mut empties = empty_first;
    let mut feed = move || -> Result<Vec<f32>, &'static str> {
        pulls.fetch_add(1, Ordering::SeqCst);
        if empties > 0 {
            empties -= 1;
            return Ok(Vec::new());
        }
        inner()
    };
    let (_texts, sink) = collector();
    let hooks = LiveHooks { listening_started: Some(started), ..Default::default() };
    run_pipeline_with(&config(60, 600), Box::new(previewing("", "", "")), &mut feed, &rx, &Arc::new(AtomicBool::new(false)), sink, hooks);
    let fired = fired.lock().unwrap().clone();
    fired
}

#[test]
fn the_start_hook_fires_once_after_the_first_pull_that_returns_audio() {
    assert_eq!(pulls_when_the_start_hook_fired(4, quiet(0.5)), vec![5]);
    assert_eq!(pulls_when_the_start_hook_fired(0, quiet(0.5)), vec![1]);
}

#[test]
fn the_start_hook_stays_silent_while_the_microphone_delivers_nothing() {
    assert!(pulls_when_the_start_hook_fired(3, Vec::new()).is_empty());
}

// Runs a session whose manual stop comes after the feed has returned `audio` (possibly nothing),
// and returns the start and end hooks in the order they fired.
fn hook_order_for_a_feed(audio: Vec<f32>) -> Vec<String> {
    let (tx, rx) = mpsc::channel();
    let log: Arc<Mutex<Vec<String>>> = Arc::default();
    let (l1, l2) = (log.clone(), log.clone());
    let started: Box<dyn Fn() + Send> = Box::new(move || l1.lock().unwrap().push("started".to_string()));
    let ended: Box<dyn Fn(&'static str) + Send> = Box::new(move |r| l2.lock().unwrap().push(format!("ended {r}")));
    let mut feed = clip_feed(audio, tx);
    let (_texts, sink) = collector();
    let hooks = LiveHooks { listening_started: Some(started), listening_ended: Some(ended), ..Default::default() };
    run_pipeline_with(&config(60, 600), Box::new(previewing("", "", "")), &mut feed, &rx, &Arc::new(AtomicBool::new(false)), sink, hooks);
    let order = log.lock().unwrap().clone();
    order
}

#[test]
fn the_end_hook_stays_silent_when_the_start_hook_never_fired() {
    assert!(hook_order_for_a_feed(Vec::new()).is_empty());
}

#[test]
fn both_hooks_fire_once_the_microphone_delivered_audio() {
    assert_eq!(hook_order_for_a_feed(quiet(0.5)), vec!["started".to_string(), "ended manual".to_string()]);
}

// Runs a clip with the phrase-end hook logged next to the texts and partials.
fn run_with_phrase_hook(clip: Vec<f32>, engine: Box<dyn Transcribe + Send>, cfg: SessionConfig) -> Vec<(&'static str, String)> {
    run_with_phrase_hook_after(clip, engine, cfg, Duration::ZERO)
}

// The same with the phrase-end hook taking `hook_delay` before it logs, as a busy host would.
fn run_with_phrase_hook_after(clip: Vec<f32>, engine: Box<dyn Transcribe + Send>, cfg: SessionConfig, hook_delay: Duration) -> Vec<(&'static str, String)> {
    let (tx, rx) = mpsc::channel();
    let log: Log = Arc::default();
    let (l1, l2, l3) = (log.clone(), log.clone(), log.clone());
    let on_text: TextSink = Arc::new(move |t| l1.lock().unwrap().push(("text", t)));
    let on_partial: TextSink = Arc::new(move |t| l2.lock().unwrap().push(("partial", t)));
    let end: Box<dyn Fn() + Send> = Box::new(move || {
        std::thread::sleep(hook_delay);
        l3.lock().unwrap().push(("phrase-end", String::new()));
    });
    let mut feed = clip_feed(clip, tx);
    let hooks = LiveHooks { partial: Some(on_partial), phrase_end: Some(end), ..Default::default() };
    run_pipeline_with(&cfg, engine, &mut feed, &rx, &Arc::new(AtomicBool::new(false)), on_text, hooks);
    let out = log.lock().unwrap().clone();
    out
}

#[test]
fn a_phrase_end_is_reported_when_the_phrase_is_handed_over_not_when_its_text_is_ready() {
    // A pause closes the phrase; the slow engine needs a while for it.
    let clip = cat(&[quiet(0.3), talk(1.0), quiet(1.0)]);
    let log = run_with_phrase_hook(clip, Box::new(Slow), config(0, 600));
    assert_eq!(log, vec![("phrase-end", String::new()), ("text", "late text".to_string())]);
}

#[test]
fn the_phrase_a_stop_cuts_off_is_reported_as_ended_too() {
    let clip = cat(&[quiet(0.3), talk(1.5)]);
    let log = run_with_phrase_hook(clip, Box::new(Slow), config(0, 600));
    assert_eq!(log, vec![("phrase-end", String::new()), ("text", "late text".to_string())]);
}

#[test]
fn a_phrase_without_text_ends_with_an_empty_partial_after_its_phrase_end() {
    let clip = cat(&[quiet(0.3), talk(1.0), quiet(1.0)]);
    let log = run_with_phrase_hook(clip, Box::new(previewing("unused", "", "")), config(0, 600));
    assert_eq!(log, vec![("phrase-end", String::new()), ("partial", String::new())]);
}

// The order is the contract, so it must not depend on how fast the worker is: the phrase-end hook
// is slow here and the worker still never gets ahead of it.
#[test]
fn the_phrase_end_comes_before_the_empty_partial_however_slow_the_hook_is() {
    let clip = cat(&[quiet(0.3), talk(1.0), quiet(1.0)]);
    let log = run_with_phrase_hook_after(clip, Box::new(previewing("unused", "", "")), config(0, 600), Duration::from_millis(250));
    assert_eq!(log, vec![("phrase-end", String::new()), ("partial", String::new())]);
}

// An engine whose pass panics, as a crash inside the recognizer would.
struct Panics;

impl Transcribe for Panics {
    fn transcribe(&mut self, _: &[f32], _: Option<&str>) -> Result<String, String> {
        panic!("engine crashed");
    }
}

#[test]
fn a_worker_that_panics_ends_the_session_as_a_failure_not_at_the_time_limit() {
    // The stop sender stays alive and unused, so only the dead worker can end the session early.
    let (stop_tx, stop_rx) = mpsc::channel::<&'static str>();
    let (done_tx, done_rx) = mpsc::channel();
    std::thread::spawn(move || {
        let mut audio: VecDeque<Vec<f32>> =
            cat(&[quiet(0.3), tone(0.8, 0.3), quiet(1.0)]).chunks(1600).map(|c| c.to_vec()).collect();
        let mut feed = move || -> Result<Vec<f32>, &'static str> {
            std::thread::sleep(Duration::from_millis(5));
            Ok(audio.pop_front().unwrap_or_else(|| quiet(0.1)))
        };
        // The time limit lies far behind the wait below: only the dead worker can end it in time.
        let cfg = SessionConfig { lang: Some("de"), auto_stop_sec: 0, max_sec: 600, poll: Duration::from_millis(10), interim: false, phrase: PhraseLimits::DEFAULT };
        let (_texts, sink) = collector();
        let outcome = run_pipeline(&cfg, Box::new(Panics), &mut feed, &stop_rx, &Arc::new(AtomicBool::new(false)), sink);
        let _ = done_tx.send(outcome);
    });
    let outcome = done_rx.recv_timeout(Duration::from_secs(60)).expect("the session must end once the worker is dead");
    drop(stop_tx);
    assert_eq!(outcome.reason, "error");
    assert_eq!(outcome.error.as_deref(), Some("voice-failed"));
}

// ---------- Per-pass settings, language choice, context ----------

fn rich_tuning() -> Tuning {
    Tuning { vad: FinalVad::Tuned, window: Window::Full, beam: Some(5), context: true }
}

#[test]
fn a_preview_pass_is_always_quick_whatever_the_tuning() {
    for t in [Tuning::LEGACY, Tuning::PRODUCTION, rich_tuning()] {
        let p = pass_params(false, &t);
        let quick = PassParams { beam: None, vad: None, full_window: false, use_context: false, single_segment: true, max_tokens: None, no_retry: false };
        assert_eq!(p, PassParams { full_window: t.window == Window::Full, ..quick });
    }
}

#[test]
fn a_large_v3_preview_never_runs_on_a_fitted_window() {
    // A fitted window makes these models loop ("Die. Die. Die."), which a preview shows while
    // the user is still speaking; the small model keeps the cheap one.
    for id in ["turbo", "turbo-f16", "large-q5", "large-f16"] {
        let m = whisper_model(id).expect("a catalog model");
        assert!(m.large_v3, "{id}");
        assert!(pass_params(false, &production_tuning(id)).full_window, "{id}");
    }
    assert!(!pass_params(false, &production_tuning("small")).full_window);
}

#[test]
fn a_final_pass_follows_the_tuning() {
    let p = pass_params(true, &rich_tuning());
    assert_eq!(p.beam, Some(5));
    assert_eq!(p.vad, Some(VadSettings::TUNED));
    assert!(p.full_window && p.use_context && !p.single_segment);
    let legacy = pass_params(true, &Tuning::LEGACY);
    assert_eq!(legacy.beam, None);
    assert_eq!(legacy.vad, Some(VadSettings::ENGINE_DEFAULT));
    assert!(!legacy.full_window && !legacy.use_context);
    let off = pass_params(true, &Tuning { vad: FinalVad::Off, ..Tuning::LEGACY });
    assert_eq!(off.vad, None);
}

#[test]
fn a_trial_pass_keeps_the_shape_of_a_real_one_but_skips_the_filter_and_the_context() {
    for t in [Tuning::LEGACY, Tuning::PRODUCTION, rich_tuning()] {
        for final_pass in [false, true] {
            let real = pass_params(final_pass, &t);
            let trial = warmup_pass(final_pass, &t);
            // The work done on the card is the same: beam, window and segmenting follow the real pass.
            assert_eq!((trial.beam, trial.full_window, trial.single_segment), (real.beam, real.full_window, real.single_segment));
            // The voice filter would skip the noise and with it the work; the context would be a prompt.
            assert_eq!(trial.vad, None);
            assert!(!trial.use_context);
            // Noise would otherwise decode to the end and be retried at higher temperatures.
            assert!(trial.max_tokens.is_some_and(|n| n > 0 && n <= 16));
            assert!(trial.no_retry);
            assert_eq!((real.max_tokens, real.no_retry), (None, false), "a real pass is never cut short");
        }
    }
}

#[test]
fn the_trial_audio_is_a_second_of_faint_repeatable_noise() {
    let a = warmup_samples();
    assert_eq!(a, warmup_samples(), "the noise differs between calls");
    assert!(a.len() >= 16_000, "shorter than a second");
    assert!(a.iter().all(|s| s.abs() <= 0.011), "louder than faint noise");
    assert!(a.iter().any(|s| *s != a[0]), "a constant is not noise");
}

#[test]
fn the_worker_warms_up_before_it_reports_ready_and_the_bar_counts_it() {
    let src = include_str!("../whisper_gpu.rs").replace("\r\n", "\n");
    let worker = src.split_once("fn run_worker(").expect("worker loop").1;
    let warm = worker.find("engine.warm_up()").expect("the worker never warms up");
    let ready = worker.find("Reply::Ready(luid)").expect("the worker never reports ready");
    assert!(warm < ready, "ready is reported before the trial passes");
    assert!(src.contains("progress.warming("), "the loading bar does not show the trial passes");
    // A pooled worker is reused through Reset and never warms up again.
    let reuse = src.split_once("fn reuse(").expect("reuse").1;
    assert!(!reuse.split_once("\n        }\n").unwrap().0.contains("warm"), "a reused worker warms up again");
}

#[test]
fn the_gentler_voice_filter_waits_longer_and_pads_more_than_the_engine_default() {
    let (t, d) = (VadSettings::TUNED, VadSettings::ENGINE_DEFAULT);
    assert_eq!((t.threshold, t.min_silence_ms, t.speech_pad_ms), (0.4, 500, 300));
    assert!(t.threshold < d.threshold && t.min_silence_ms > d.min_silence_ms && t.speech_pad_ms > d.speech_pad_ms);
}

#[test]
fn the_recognition_language_is_the_setting_then_the_interface_language_then_detection() {
    assert_eq!(session_lang("de-DE", "en"), Some("de"));
    assert_eq!(session_lang("auto", "de"), Some("de"));
    assert_eq!(session_lang("", "fr"), Some("fr"));
    assert_eq!(session_lang("auto", "zz"), None);
    // A tag the engine does not know falls through to the interface language.
    assert_eq!(session_lang("xx-XX", "es"), Some("es"));
}

#[test]
fn phrase_limits_round_the_pause_up_to_whole_frames() {
    assert_eq!(PhraseLimits::new(600, 12), PhraseLimits { gap_frames: 20, max_secs: 12 });
    assert_eq!(PhraseLimits::new(1000, 25), PhraseLimits::DEFAULT);
    assert_eq!(PhraseLimits::new(0, 0), PhraseLimits { gap_frames: 1, max_secs: 1 });
}

#[test]
fn the_context_is_the_end_of_what_was_recognized_starting_at_a_word() {
    assert_eq!(context_tail("  kurz  "), "kurz");
    assert_eq!(context_tail(""), "");
    let long = "wort ".repeat(400);
    let tail = context_tail(&long);
    assert!(tail.chars().count() <= 600 && tail.chars().count() > 590, "{}", tail.chars().count());
    assert!(tail.starts_with("wort") && tail.ends_with("wort"));
    // A text of multibyte characters is cut on a character boundary.
    let umlauts = "äöü ".repeat(300);
    assert!(context_tail(&umlauts).starts_with("äöü"));
}

// What the turbo model wrote over half a second of loud noise right after the first sentence.
const SAID: &str = "Er griff auch alles an, was ins Wasser kam. Selbst ein großer Dinosaurier wie der T-Rex war ihm nicht gewachsen.";
const ECHO: &str = "Der T-Rex war die T-Rex war ihm nicht gewachsen.";

#[test]
fn a_phrase_that_repeats_the_end_of_the_context_is_caught() {
    assert!(repeats_context(SAID, ECHO));
    // The echo can also stand in front of what was really said.
    assert!(repeats_context(SAID, "Ihm nicht gewachsen. Und dann kam der Regen."));
    // One shared word is enough when the phrase has only that word.
    assert!(repeats_context(SAID, "Gewachsen!"));
    assert!(!repeats_context(SAID, "Der Bus fährt regelmäßig nach Sintra."));
    assert!(!repeats_context(SAID, "Wie der Wal im Wasser."));
    assert!(!repeats_context(SAID, "Das ist schön gewachsen."));
    assert!(!repeats_context("", ECHO));
    assert!(!repeats_context(SAID, " ... "));
}

#[test]
fn an_echo_of_the_context_is_decoded_again_without_it() {
    let again = || Ok("Untertitel".to_string());
    assert_eq!(without_context_echo(SAID, ECHO.to_string(), again), "Untertitel");
    // A user who really says the same words again gets them from the second pass as well.
    let same = || Ok(" ihm nicht gewachsen.".to_string());
    assert_eq!(without_context_echo(SAID, " Ihm nicht gewachsen.".to_string(), same), " ihm nicht gewachsen.");
    // A phrase that does not repeat the context costs no second pass.
    let never = || -> Result<String, String> { panic!("no second pass expected") };
    assert_eq!(without_context_echo(SAID, " Der Bus fährt.".to_string(), never), " Der Bus fährt.");
    // A second pass that fails leaves what the first one heard.
    assert_eq!(without_context_echo(SAID, ECHO.to_string(), || Err("broke".to_string())), ECHO);
}

#[test]
fn every_large_v3_model_gets_the_full_window_the_beam_and_the_context_by_default() {
    assert!(WHISPER_MODELS.iter().filter(|m| m.large_v3).count() >= 5);
    for m in WHISPER_MODELS.iter() {
        let t = production_tuning(m.id);
        if m.large_v3 {
            assert_eq!((t.window, t.beam, t.context), (Window::Full, Some(5), true), "{}", m.id);
        } else {
            assert_eq!((t.window, t.beam, t.context), (Window::Fitted, None, false), "{}", m.id);
        }
        assert_eq!(t.vad, Tuning::PRODUCTION.vad, "{}", m.id);
    }
    // The ids the family flag must cover, so a flag dropped from an entry shows up by name.
    for id in ["turbo", "turbo-q8", "turbo-f16", "large-q5", "large-f16"] {
        assert!(whisper_model(id).unwrap().large_v3, "{id}");
    }
    for id in ["small", "base"] {
        assert!(!whisper_model(id).unwrap().large_v3, "{id}");
    }
}

// ---------- Stop while the model loads ----------

// Keeps every sample it was given.
struct Keeps(Arc<Mutex<Vec<f32>>>);

impl Transcribe for Keeps {
    fn transcribe(&mut self, samples: &[f32], _: Option<&str>) -> Result<String, String> {
        self.0.lock().unwrap().extend_from_slice(samples);
        Ok("said before".to_string())
    }
}

struct LoadStop {
    // The capture's stop flag was set while the load still ran.
    capture_ended: bool,
    outcome: SessionOutcome,
    heard: Vec<f32>,
    texts: Vec<String>,
}

// A second of speech, then `stop` while a slow load still runs, then much louder speech.
fn stop_while_loading(stop: &'static str) -> LoadStop {
    let queue = Arc::new(AudioQueueShared::new());
    let cap_stop = Arc::new(AtomicBool::new(false));
    queue.push(&capture_tone(440.0, 0.3, 0.0));
    queue.push(&capture_tone(440.0, 0.8, 0.3));
    let (stop_tx, stop_rx) = mpsc::channel::<&'static str>();
    let (load_tx, load_rx) = mpsc::channel();
    // The load ends only once the capture was looked at, so a busy machine cannot overtake it.
    let (seen_tx, seen_rx) = mpsc::channel::<()>();
    let loader = std::thread::spawn(move || {
        let _ = seen_rx.recv_timeout(Duration::from_secs(8));
        let _ = load_tx.send(());
    });
    let heard: Arc<Mutex<Vec<f32>>> = Arc::default();
    let (texts, sink) = collector();
    let (q, off, engine) = (queue.clone(), cap_stop.clone(), Keeps(heard.clone()));
    let session = std::thread::spawn(move || {
        let poll = Duration::from_millis(100);
        let (wait, early) = load_while_listening(&load_rx, poll, Instant::now() + Duration::from_secs(10), &stop_rx, &q, &off, &mut || {});
        assert_eq!(wait, LoadWait::Done(()));
        let hooks = LiveHooks { stopped: early.stopped, ..Default::default() };
        let mut pull = early.source(q.clone());
        run_pipeline_with(&config(0, 600), Box::new(engine), &mut pull, &stop_rx, &Arc::new(AtomicBool::new(false)), sink, hooks)
    });
    std::thread::sleep(Duration::from_millis(250));
    let asked = Instant::now();
    stop_tx.send(stop).unwrap();
    while !cap_stop.load(Ordering::SeqCst) && asked.elapsed() < Duration::from_secs(5) {
        std::thread::sleep(Duration::from_millis(2));
    }
    let capture_ended = cap_stop.load(Ordering::SeqCst);
    queue.push(&capture_tone(440.0, 0.5, 0.9));
    let _ = seen_tx.send(());
    loader.join().unwrap();
    let outcome = session.join().unwrap();
    let heard = heard.lock().unwrap().clone();
    let texts = texts.lock().unwrap().clone();
    LoadStop { capture_ended, outcome, heard, texts }
}

#[test]
fn a_manual_stop_during_the_load_ends_the_capture_and_keeps_what_was_said() {
    let run = stop_while_loading("manual");
    assert!(run.capture_ended, "the capture was still open after the stop");
    assert_eq!(run.outcome.reason, "manual");
    assert!(run.outcome.error.is_none());
    assert_eq!(run.texts, vec!["said before"]);
    let peak = run.heard.iter().fold(0.0f32, |m, s| m.max(s.abs()));
    assert!(peak > 0.2 && peak < 0.5, "audio from after the stop was recognized: peak {peak}");
}

#[test]
fn a_shutdown_during_the_load_ends_without_output() {
    let run = stop_while_loading("shutdown");
    assert!(run.capture_ended, "the capture was still open after the shutdown");
    assert_eq!(run.outcome.reason, "shutdown");
    assert!(run.outcome.error.is_none());
    assert!(run.heard.is_empty() && run.texts.is_empty());
}

#[test]
fn without_a_stop_the_capture_stays_open_and_the_microphone_is_read_after_the_load() {
    let queue = Arc::new(AudioQueueShared::new());
    let cap_stop = AtomicBool::new(false);
    queue.push(&capture_tone(440.0, 0.5, 0.3));
    let (_stop_tx, stop_rx) = mpsc::channel::<&'static str>();
    let (load_tx, load_rx) = mpsc::channel();
    load_tx.send(()).unwrap();
    let (wait, early) = load_while_listening(&load_rx, Duration::from_millis(1), Instant::now() + Duration::from_secs(10), &stop_rx, &queue, &cap_stop, &mut || {});
    assert_eq!(wait, LoadWait::Done(()));
    assert!(early.stopped.is_none() && !cap_stop.load(Ordering::SeqCst));
    let mut pull = early.source(queue.clone());
    let first = pull().unwrap().len();
    assert!((7_000..=8_000).contains(&first), "{first} samples");
    queue.push(&capture_tone(440.0, 0.5, 0.3));
    let next = pull().unwrap().len();
    assert!((7_000..=9_000).contains(&next), "{next} samples");
}

#[test]
fn a_load_that_finishes_after_the_give_up_does_not_stay_in_memory() {
    let cache: ModelCache<u32> = ModelCache::new();
    let keep = Duration::from_secs(60);
    let abort = AtomicBool::new(false);
    // The session gave up and released while there was nothing to release yet.
    assert!(!cache.release(Instant::now()));
    abort.store(true, Ordering::SeqCst);
    let built = cache.acquire("m", None, || Ok(7));
    let settled = settle_load(&abort, built, || {
        cache.release(Instant::now());
    });
    assert_eq!(settled.err(), Some(crate::whisper::VOICE_ERR_LOAD.to_string()));
    cache.sweep(Instant::now() + keep + Duration::from_secs(1), keep);
    assert!(!cache.is_loaded(), "the late model stays in memory");
}

#[test]
fn a_load_nobody_gave_up_on_is_handed_over_untouched() {
    let abort = AtomicBool::new(false);
    let mut released = false;
    assert_eq!(settle_load(&abort, Ok(7), || released = true), Ok(7));
    assert!(!released);
    let src = include_str!("../whisper_engine.rs").replace("\r\n", "\n");
    let session = src.split_once("fn session_body").expect("session body").1;
    let joined = session.find("SLOT.join(").expect("no wait for the background load");
    let looked = session.find("abort.load(Ordering::Relaxed) {").expect("no give-up check before the load");
    assert!(joined < looked, "the give-up is not looked at after the wait");
    assert!(session.contains("settle_load(&abort, "), "the session loader keeps what it built too late");
}

#[test]
fn a_few_words_left_after_a_cut_are_not_dropped_as_a_click() {
    // Whole 30 ms frames of one level: speech with short gaps, one dead quiet frame near the cap
    // where the cut falls, and five loud frames after it.
    let frame = |level: f32| vec![level; 480];
    let mut signal = Vec::new();
    for _ in 0..40 {
        signal.extend(frame(0.0));
    }
    for i in 0..818 {
        signal.extend(frame(if i % 20 >= 16 { 0.001 } else { 0.3 }));
    }
    signal.extend(frame(0.0));
    for _ in 0..5 {
        signal.extend(frame(0.3));
    }
    let done = phrases_of(&signal, 1600);
    assert_eq!(done.len(), 2, "the rest of the cut phrase was lost");
    assert_eq!(done[1].len(), 5 * 480);
}

#[test]
fn the_microphone_is_closed_before_a_failed_load_is_looked_into() {
    let stop = AtomicBool::new(false);
    let closed_during_work = after_closing(&stop, || stop.load(Ordering::SeqCst));
    assert!(closed_during_work);
}
