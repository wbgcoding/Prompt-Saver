// Audio side of local dictation, free of the speech engine itself so every piece runs in unit tests:
// capture format to 16 kHz mono, splitting a live stream into phrases at pauses, WAV reading for the
// file path, the language-tag mapping and the cleanup of an engine result.
use std::collections::VecDeque;

pub(crate) const WHISPER_RATE: u32 = 16_000;
// One analysis frame: 30 ms.
const FRAME: usize = 480;
// A phrase ends after this much silence (34 frames, about 1 s). A thinking pause inside a sentence
// is shorter than that, and every cut costs accuracy: the rig scores 17.1 % wrong words with a
// cut after 600 ms and 12.9 % with one after a second, for the same speech.
const PHRASE_GAP_FRAMES: usize = 34;
// A phrase never grows past this. A longer one is cut at its quietest frame within the last
// CUT_SEARCH_FRAMES and the rest starts the next phrase, so a word is rarely split. Short
// phrases also keep the wait after a stop short: only the last one is still to be transcribed.
pub(crate) const PHRASE_MAX_SECS: usize = 25;
const CUT_SEARCH_FRAMES: usize = 50;
// Quiet lead-in kept before the first loud frame so the start of a word is not clipped.
const PRE_ROLL_FRAMES: usize = 10;
// The background level is the quietest frame of the last two seconds. Speech always has
// quieter moments between words, so the level follows the microphone's own noise and not the
// voice. The window starts filled with the fixed threshold, so the first two seconds behave
// as if the microphone were quiet.
const FLOOR_WINDOW_FRAMES: usize = 66;
// Silence kept after the last loud frame when the phrase is cut at a pause.
const TAIL_KEEP_FRAMES: usize = 5;
// A phrase with fewer loud frames than this (about 200 ms) is a click or a bump, not speech.
const MIN_SPEECH_FRAMES: usize = 7;
// A frame is loud above this level and above the background level times the margin. Both are
// low on purpose: a quiet voice or a far microphone sits near 0.005 RMS, and a higher floor
// cut the start of phrases or dropped whole sentences. Weak bumps are still filtered by
// MIN_SPEECH_FRAMES and by the engine's own voice detection.
const SPEECH_FLOOR_RMS: f32 = 0.003;
const NOISE_MARGIN: f32 = 1.6;

// How a live stream is cut into phrases: the pause that ends one and the longest one allowed.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct PhraseLimits {
    pub(crate) gap_frames: usize,
    pub(crate) max_secs: usize,
}

impl PhraseLimits {
    pub(crate) const DEFAULT: Self = Self { gap_frames: PHRASE_GAP_FRAMES, max_secs: PHRASE_MAX_SECS };

    // A pause in milliseconds (rounded up to whole 30 ms frames) and a cap in seconds.
    #[cfg(test)]
    pub(crate) fn new(gap_ms: usize, max_secs: usize) -> Self {
        Self { gap_frames: gap_ms.div_ceil(30).max(1), max_secs: max_secs.max(1) }
    }

    fn max_samples(&self) -> usize {
        self.max_secs * WHISPER_RATE as usize
    }
}

// The capture queue's fixed format (see rec_engine): 48 kHz interleaved stereo, three input
// frames per 16 kHz output sample.
const CAPTURE_RATE: u32 = crate::REC_AUDIO_SAMPLE_RATE;
const CAPTURE_CHANNELS: u32 = crate::REC_AUDIO_CHANNELS;
#[cfg(test)]
const CAPTURE_GROUP: usize = (CAPTURE_RATE / WHISPER_RATE * CAPTURE_CHANNELS) as usize;
const DECIMATION: usize = (CAPTURE_RATE / WHISPER_RATE) as usize;

// The low-pass in front of the decimation: a Blackman-windowed sinc, 193 taps at 48 kHz, half
// amplitude at 7.5 kHz and about 74 dB down from 8.2 kHz on. Whatever lies above the new Nyquist
// frequency (8 kHz) would otherwise fold into the speech band; a plain three-sample average only
// takes 4.6 dB off a 9 kHz tone.
const LOWPASS_HALF: usize = 96;
const LOWPASS_CUTOFF_HZ: f64 = 7_500.0;

fn lowpass_kernel() -> &'static [f32] {
    static KERNEL: std::sync::OnceLock<Vec<f32>> = std::sync::OnceLock::new();
    KERNEL.get_or_init(|| {
        use std::f64::consts::PI;
        let fc = LOWPASS_CUTOFF_HZ / CAPTURE_RATE as f64;
        let n = 2 * LOWPASS_HALF + 1;
        let taps: Vec<f64> = (0..n)
            .map(|i| {
                let x = i as f64 - LOWPASS_HALF as f64;
                let sinc = if x == 0.0 { 2.0 * fc } else { (2.0 * PI * fc * x).sin() / (PI * x) };
                let a = 2.0 * PI * i as f64 / (n - 1) as f64;
                sinc * (0.42 - 0.5 * a.cos() + 0.08 * (2.0 * a).cos())
            })
            .collect();
        let sum: f64 = taps.iter().sum();
        taps.iter().map(|t| (t / sum) as f32).collect()
    })
}

// Converts captured 48 kHz stereo i16 into 16 kHz mono f32: both channels averaged, low-passed,
// every third sample kept. `carry` holds what the next call still needs: the filter's look-back,
// the frames not yet used and a partial frame, so the output is the same for any chunk size. The
// signal is delayed by the filter's half length (2 ms), and the first call starts from silence.
pub(crate) fn mono16k_from_capture(pcm: &[i16], carry: &mut Vec<i16>) -> Vec<f32> {
    let ch = CAPTURE_CHANNELS as usize;
    if carry.is_empty() && !pcm.is_empty() {
        carry.resize(LOWPASS_HALF * ch, 0);
    }
    carry.extend_from_slice(pcm);
    let frames = carry.len() / ch;
    let mono: Vec<f32> = carry[..frames * ch]
        .chunks_exact(ch)
        .map(|f| f.iter().map(|&s| s as f32).sum::<f32>() / (ch as f32 * 32768.0))
        .collect();
    let kernel = lowpass_kernel();
    let mut out = Vec::with_capacity(frames / DECIMATION);
    // Output j is centred on frame LOWPASS_HALF + 3 j and needs LOWPASS_HALF frames after it.
    let mut centre = LOWPASS_HALF;
    while centre + LOWPASS_HALF < frames {
        let window = &mono[centre - LOWPASS_HALF..=centre + LOWPASS_HALF];
        out.push(window.iter().zip(kernel).map(|(a, b)| a * b).sum());
        centre += DECIMATION;
    }
    carry.drain(..(centre - LOWPASS_HALF) * ch);
    out
}

// The plain three-sample average this replaced, kept so the measuring rig can compare the two.
#[cfg(test)]
pub(crate) fn mono16k_from_capture_avg(pcm: &[i16], carry: &mut Vec<i16>) -> Vec<f32> {
    carry.extend_from_slice(pcm);
    let usable = carry.len() / CAPTURE_GROUP * CAPTURE_GROUP;
    let out = carry[..usable]
        .chunks(CAPTURE_GROUP)
        .map(|g| g.iter().map(|&s| s as f32).sum::<f32>() / (CAPTURE_GROUP as f32 * 32768.0))
        .collect();
    carry.drain(..usable);
    out
}

// Linear resampling of a mono signal to 16 kHz, for audio files at other rates.
#[cfg(any(test, debug_assertions))]
pub(crate) fn resample_to_16k(mono: &[f32], rate: u32) -> Vec<f32> {
    if rate == WHISPER_RATE || rate == 0 || mono.is_empty() {
        return mono.to_vec();
    }
    let ratio = rate as f64 / WHISPER_RATE as f64;
    let out_len = (mono.len() as f64 / ratio).floor() as usize;
    (0..out_len)
        .map(|i| {
            let pos = i as f64 * ratio;
            let at = pos.floor() as usize;
            let frac = (pos - at as f64) as f32;
            let a = mono[at.min(mono.len() - 1)];
            let b = mono[(at + 1).min(mono.len() - 1)];
            a + (b - a) * frac
        })
        .collect()
}

fn frame_rms(frame: &[f32]) -> f32 {
    if frame.is_empty() {
        return 0.0;
    }
    (frame.iter().map(|s| s * s).sum::<f32>() / frame.len() as f32).sqrt()
}

// Cuts a live 16 kHz mono stream into phrases. Feed it samples in any chunk size; every finished
// phrase comes back from `push` (a pause of about 1 s ends one) or from `flush` at the end of the session.
pub(crate) struct Segmenter {
    pending: Vec<f32>,
    pre_roll: VecDeque<(Vec<f32>, f32)>,
    phrase: Vec<f32>,
    // One entry per frame of `phrase`: its level and whether it was loud.
    phrase_frames: Vec<(f32, bool)>,
    in_phrase: bool,
    speech_frames: usize,
    trailing_silence: usize,
    // The phrase is the rest of one that hit its cap and went out: however short, it is speech.
    continues_cut: bool,
    levels: VecDeque<f32>,
    // Whether any frame of the most recent push was loud.
    loud_in_push: bool,
    limits: PhraseLimits,
}

impl Segmenter {
    #[cfg(any(test, debug_assertions))]
    pub(crate) fn new() -> Self {
        Self::with_limits(PhraseLimits::DEFAULT)
    }

    pub(crate) fn with_limits(limits: PhraseLimits) -> Self {
        Self {
            pending: Vec::new(),
            pre_roll: VecDeque::new(),
            phrase: Vec::new(),
            phrase_frames: Vec::new(),
            in_phrase: false,
            speech_frames: 0,
            trailing_silence: 0,
            continues_cut: false,
            levels: std::iter::repeat_n(SPEECH_FLOOR_RMS / NOISE_MARGIN, FLOOR_WINDOW_FRAMES).collect(),
            loud_in_push: false,
            limits,
        }
    }

    // Whether the most recent push held speech: the session's idle clock restarts while it is
    // true. Any loud frame counts, so on a noisy line, where loud frames are sparse, a person
    // still talking is not taken for a pause.
    pub(crate) fn speaking(&self) -> bool {
        self.loud_in_push
    }

    // The phrase being spoken right now, once it holds enough speech to be worth a preview.
    pub(crate) fn in_progress(&self) -> Option<&[f32]> {
        (self.in_phrase && self.speech_frames >= MIN_SPEECH_FRAMES).then_some(self.phrase.as_slice())
    }

    pub(crate) fn push(&mut self, samples: &[f32]) -> Vec<Vec<f32>> {
        let mut done = Vec::new();
        self.loud_in_push = false;
        self.pending.extend_from_slice(samples);
        while self.pending.len() >= FRAME {
            let frame: Vec<f32> = self.pending.drain(..FRAME).collect();
            self.frame(frame, &mut done);
        }
        done
    }

    // The phrase still in progress, if it holds speech.
    pub(crate) fn flush(&mut self) -> Option<Vec<f32>> {
        let mut done = Vec::new();
        if self.in_phrase {
            self.finish(&mut done);
        }
        self.pending.clear();
        done.pop()
    }

    fn frame(&mut self, frame: Vec<f32>, done: &mut Vec<Vec<f32>>) {
        let rms = frame_rms(&frame);
        let floor = self.levels.iter().copied().fold(f32::INFINITY, f32::min);
        self.levels.push_back(rms);
        while self.levels.len() > FLOOR_WINDOW_FRAMES {
            self.levels.pop_front();
        }
        let loud = rms > SPEECH_FLOOR_RMS.max(floor * NOISE_MARGIN);
        self.loud_in_push |= loud;
        if !loud && !self.in_phrase {
            // Quiet and between phrases: keep the lead-in.
            self.pre_roll.push_back((frame, rms));
            while self.pre_roll.len() > PRE_ROLL_FRAMES {
                self.pre_roll.pop_front();
            }
            return;
        }
        if loud && !self.in_phrase {
            self.in_phrase = true;
            self.speech_frames = 0;
            self.trailing_silence = 0;
            self.continues_cut = false;
            self.phrase.clear();
            self.phrase_frames.clear();
            for (f, level) in self.pre_roll.drain(..) {
                self.phrase.extend_from_slice(&f);
                self.phrase_frames.push((level, false));
            }
        }
        self.phrase.extend_from_slice(&frame);
        self.phrase_frames.push((rms, loud));
        if loud {
            self.speech_frames += 1;
            self.trailing_silence = 0;
        } else {
            self.trailing_silence += 1;
            if self.trailing_silence >= self.limits.gap_frames {
                self.finish(done);
                return;
            }
        }
        if self.phrase.len() >= self.limits.max_samples() {
            self.cut_at_quietest(done);
        }
    }

    // The phrase hit its cap: everything up to and including the quietest recent frame goes
    // out, the rest stays as the start of the next phrase.
    fn cut_at_quietest(&mut self, done: &mut Vec<Vec<f32>>) {
        let n = self.phrase_frames.len();
        let from = n.saturating_sub(CUT_SEARCH_FRAMES);
        let cut = (from..n)
            .min_by(|&a, &b| self.phrase_frames[a].0.total_cmp(&self.phrase_frames[b].0))
            .map_or(n, |i| i + 1);
        let tail = self.phrase.split_off(cut * FRAME);
        let tail_frames = self.phrase_frames.split_off(cut);
        let head_speech = self.phrase_frames.iter().filter(|f| f.1).count();
        let head = std::mem::replace(&mut self.phrase, tail);
        self.phrase_frames = tail_frames;
        self.continues_cut = head_speech >= MIN_SPEECH_FRAMES;
        if self.continues_cut {
            done.push(head);
        }
        self.speech_frames = self.phrase_frames.iter().filter(|f| f.1).count();
        self.trailing_silence = self.phrase_frames.iter().rev().take_while(|f| !f.1).count();
        if self.phrase.is_empty() {
            self.in_phrase = false;
            self.pre_roll.clear();
        }
    }

    fn finish(&mut self, done: &mut Vec<Vec<f32>>) {
        let drop_frames = self.trailing_silence.saturating_sub(TAIL_KEEP_FRAMES);
        let keep = self.phrase.len().saturating_sub(drop_frames * FRAME);
        self.phrase.truncate(keep);
        let phrase = std::mem::take(&mut self.phrase);
        self.phrase_frames.clear();
        if self.speech_frames >= MIN_SPEECH_FRAMES || (self.continues_cut && self.speech_frames > 0) {
            done.push(phrase);
        }
        self.continues_cut = false;
        self.in_phrase = false;
        self.speech_frames = 0;
        self.trailing_silence = 0;
        self.pre_roll.clear();
    }
}

// The engine's audio window, in its 20 ms steps, fitted to a phrase instead of the full 30 s it
// pads every input to: the encoder's work shrinks with it, so a short phrase is done several
// times faster. A margin keeps the end of the phrase well inside the window. A very small window
// makes the engine repeat or invent words on a short phrase over a noisy line, so it never goes
// below about 7.7 s, which costs nothing measurable.
pub(crate) const FULL_AUDIO_CTX: i32 = 1500;
pub(crate) const MIN_AUDIO_CTX: i32 = 384;
pub(crate) fn fitted_audio_ctx(samples: usize) -> i32 {
    let steps = samples.div_ceil(320) + 64;
    i32::try_from(steps).unwrap_or(FULL_AUDIO_CTX).clamp(MIN_AUDIO_CTX, FULL_AUDIO_CTX)
}

// What the engine does with one phrase; the real one wraps whisper.cpp, tests use a fake.
pub(crate) trait Transcribe {
    fn transcribe(&mut self, samples: &[f32], lang: Option<&str>) -> Result<String, String>;

    // The same for a live preview, which a newer finished phrase makes worthless: an engine that
    // can stop early does so once `cancel` is set. The default just runs to the end.
    fn transcribe_cancellable(&mut self, samples: &[f32], lang: Option<&str>, cancel: &std::sync::Arc<std::sync::atomic::AtomicBool>) -> Result<String, String> {
        let _ = cancel;
        self.transcribe(samples, lang)
    }
}

// The file path of the pipeline: all samples through the segmenter, every phrase through the
// engine, the non-empty results in order.
#[cfg(any(test, debug_assertions))]
pub(crate) fn transcribe_samples(t: &mut dyn Transcribe, mono16k: &[f32], lang: Option<&str>) -> Result<Vec<String>, String> {
    let mut seg = Segmenter::new();
    let mut phrases = Vec::new();
    for chunk in mono16k.chunks(FRAME * 10) {
        phrases.extend(seg.push(chunk));
    }
    phrases.extend(seg.flush());
    let mut out = Vec::new();
    for phrase in phrases {
        let text = clean_text(&t.transcribe(&phrase, lang)?);
        if !text.is_empty() {
            out.push(text);
        }
    }
    Ok(out)
}

// Engine output to the text that is inserted: trimmed, without the tags the engine writes for
// sounds that are not speech ("[BLANK_AUDIO]", "(silence)", "*music*"). A tag at either end goes
// and the speech next to it stays ("(clears throat) Hello there." keeps "Hello there."); words in
// brackets inside a sentence are dictated text and stay.
pub(crate) fn clean_text(raw: &str) -> String {
    const PAIRS: [(char, char); 4] = [('[', ']'), ('(', ')'), ('*', '*'), ('\u{266a}', '\u{266a}')];
    let mut t = raw.trim();
    loop {
        let before = t;
        for (open, close) in PAIRS {
            if let Some(rest) = t.strip_prefix(open) {
                if let Some(j) = rest.find(close) {
                    t = rest[j + close.len_utf8()..].trim_start();
                }
            }
            if let Some(rest) = t.strip_suffix(close) {
                if let Some(j) = rest.rfind(open) {
                    t = rest[..j].trim_end();
                }
            }
        }
        if t == before {
            return t.to_string();
        }
    }
}

// The engine's language codes.
const WHISPER_LANGS: [&str; 100] = [
    "en", "zh", "de", "es", "ru", "ko", "fr", "ja", "pt", "tr", "pl", "ca", "nl", "ar", "sv", "it", "id", "hi", "fi", "vi",
    "he", "uk", "el", "ms", "cs", "ro", "da", "hu", "ta", "no", "th", "ur", "hr", "bg", "lt", "la", "mi", "ml", "cy", "sk",
    "te", "fa", "lv", "bn", "sr", "az", "sl", "kn", "et", "mk", "br", "eu", "is", "hy", "ne", "mn", "bs", "kk", "sq", "sw",
    "gl", "mr", "pa", "si", "km", "sn", "yo", "so", "af", "oc", "ka", "be", "tg", "sd", "gu", "am", "yi", "lo", "uz", "fo",
    "ht", "ps", "tk", "nn", "mt", "sa", "lb", "my", "bo", "tl", "mg", "as", "tt", "haw", "ln", "ha", "ba", "jw", "su", "yue",
];

// BCP-47 tag to the engine's language code. "auto", an empty tag and anything the engine does not
// know give None, which means it detects the language itself.
pub(crate) fn whisper_lang(tag: &str) -> Option<&'static str> {
    let primary = tag.split(['-', '_']).next().unwrap_or("").trim().to_ascii_lowercase();
    let primary = match primary.as_str() {
        "nb" => "no",
        "iw" => "he",
        "jv" => "jw",
        "fil" => "tl",
        other => other,
    };
    WHISPER_LANGS.iter().copied().find(|c| *c == primary)
}

// Worker threads for the engine: the physical cores, at most 8 (more only add contention).
pub(crate) fn engine_threads(physical_cores: u32) -> i32 {
    physical_cores.clamp(1, 8) as i32
}

// Whether a loaded model is past its idle time and should be freed.
pub(crate) fn model_expired(idle: std::time::Duration, keep: std::time::Duration) -> bool {
    idle >= keep
}

#[cfg(any(test, debug_assertions))]
const MAX_WAV_BYTES: usize = 200 * 1024 * 1024;

// Reads a RIFF/WAVE file (8/16/24-bit PCM or 32-bit float, any channel count) into mono f32 and
// its sample rate.
#[cfg(any(test, debug_assertions))]
pub(crate) fn parse_wav(bytes: &[u8]) -> Result<(u32, Vec<f32>), String> {
    if bytes.len() > MAX_WAV_BYTES {
        return Err("wav-too-large".to_string());
    }
    if bytes.len() < 12 || &bytes[0..4] != b"RIFF" || &bytes[8..12] != b"WAVE" {
        return Err("wav-invalid".to_string());
    }
    let u16_at = |i: usize| u16::from_le_bytes([bytes[i], bytes[i + 1]]);
    let u32_at = |i: usize| u32::from_le_bytes([bytes[i], bytes[i + 1], bytes[i + 2], bytes[i + 3]]);
    let (mut format, mut channels, mut rate, mut bits) = (0u16, 0u16, 0u32, 0u16);
    let mut data: Option<&[u8]> = None;
    let mut at = 12usize;
    while at + 8 <= bytes.len() {
        let id = &bytes[at..at + 4];
        let size = u32_at(at + 4) as usize;
        let body = at + 8;
        let end = body.saturating_add(size).min(bytes.len());
        if id == b"fmt " && end - body >= 16 {
            format = u16_at(body);
            channels = u16_at(body + 2);
            rate = u32_at(body + 4);
            bits = u16_at(body + 14);
            // WAVE_FORMAT_EXTENSIBLE: the real format tag leads the sub-format GUID.
            if format == 0xFFFE && end - body >= 26 {
                format = u16_at(body + 24);
            }
        } else if id == b"data" {
            data = Some(&bytes[body..end]);
            break;
        }
        at = body.saturating_add(size).saturating_add(size & 1);
    }
    let data = data.ok_or_else(|| "wav-invalid".to_string())?;
    if channels == 0 || rate == 0 {
        return Err("wav-invalid".to_string());
    }
    if !matches!((format, bits), (1, 8) | (1, 16) | (1, 24) | (3, 32)) {
        return Err("wav-unsupported".to_string());
    }
    let sample = |chunk: &[u8]| -> f32 {
        match bits {
            8 => (chunk[0] as f32 - 128.0) / 128.0,
            16 => i16::from_le_bytes([chunk[0], chunk[1]]) as f32 / 32768.0,
            24 => (i32::from_le_bytes([0, chunk[0], chunk[1], chunk[2]]) >> 8) as f32 / 8_388_608.0,
            _ => f32::from_le_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]),
        }
    };
    let width = (bits / 8) as usize;
    let mono = data
        .chunks_exact(width * channels as usize)
        .map(|frame| frame.chunks_exact(width).map(sample).sum::<f32>() / channels as f32)
        .collect();
    Ok((rate, mono))
}
