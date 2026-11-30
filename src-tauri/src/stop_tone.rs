// The two short sounds of a dictation: a soft pop that rises when listening starts and one that
// falls when it ends, so a session that starts or stops while the person looks elsewhere does
// not go unnoticed. Both are synthesised once and played by Windows directly, so they sound even
// when the window is in the background and at the moment listening starts or ends, not once the
// last phrase has been written out.

use std::f64::consts::TAU;

const RATE: u32 = 44_100;
const LENGTH_SECS: f64 = 0.14;
// Share of full scale the loudest sample reaches.
const PEAK: f64 = 0.30;
// The pitch the pop starts from and ends at; the pop that starts a session goes up, the one
// that ends it goes down.
const LOW_HZ: f64 = 520.0;
const HIGH_HZ: f64 = 880.0;

// Whether a session end reason gets the end sound: every end the person asked for or could miss,
// not a failure (which has its own message) or the app closing.
pub(crate) fn plays_end_sound(reason: &str) -> bool {
    !matches!(reason, "error" | "shutdown" | "")
}

// The switch for both sounds: on unless it was turned off.
pub(crate) fn voice_sounds_enabled(flags: &std::collections::HashMap<String, bool>) -> bool {
    flags.get("voiceSounds") != Some(&false)
}

// The switch as last read from the store: on until a read finds it off.
static LAST_SOUNDS_ON: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(true);

// A fresh read of the switch (None while the store is busy) updates the remembered value; a busy
// store answers with the last one, so the caller never waits.
pub(crate) fn sounds_on_from(read: Option<bool>, last: &std::sync::atomic::AtomicBool) -> bool {
    use std::sync::atomic::Ordering::Relaxed;
    match read {
        Some(on) => {
            last.store(on, Relaxed);
            on
        }
        None => last.load(Relaxed),
    }
}

// Read at the moment a sound would play, so the switch takes effect without a restart. Never
// waits for the store: the dictation audio loop calls this, and a backup or import holding the
// store for a long run would stall the loop until its capture queue dropped what was said.
fn voice_sounds_on(app: &tauri::AppHandle) -> bool {
    use tauri::Manager;
    let read = app.try_state::<crate::Db>().map(|s| {
        crate::try_lock_ignoring_poison(&s).map(|store| voice_sounds_enabled(&store.settings.ui_flags))
    });
    match read {
        Some(read) => sounds_on_from(read, &LAST_SOUNDS_ON),
        None => true,
    }
}

// A soft pop as 16-bit mono samples: a sine whose pitch slides from `from` to `to` during the
// first 60 % of the sound, with a quiet octave on top, a soft attack, an exponential decay and
// a short fade so it never clicks.
fn pop_samples(from: f64, to: f64) -> Vec<i16> {
    let n = (RATE as f64 * LENGTH_SECS) as usize;
    let mut phase = 0.0f64;
    let wave: Vec<f64> = (0..n)
        .map(|i| {
            let t = i as f64 / RATE as f64;
            let hz = from * (to / from).powf((t / (LENGTH_SECS * 0.6)).min(1.0));
            phase += TAU * hz / RATE as f64;
            let attack = (t / 0.003).min(1.0);
            let fade = ((LENGTH_SECS - t) / 0.015).clamp(0.0, 1.0);
            attack * (-t / 0.05).exp() * fade * (phase.sin() + 0.12 * (2.0 * phase).sin())
        })
        .collect();
    let loudest = wave.iter().fold(0f64, |m, s| m.max(s.abs())).max(f64::EPSILON);
    wave.iter().map(|s| (s / loudest * PEAK * i16::MAX as f64) as i16).collect()
}

pub(crate) fn start_samples() -> Vec<i16> {
    pop_samples(LOW_HZ, HIGH_HZ)
}

pub(crate) fn end_samples() -> Vec<i16> {
    pop_samples(HIGH_HZ, LOW_HZ)
}

// 16-bit mono samples as a complete WAV file in memory.
pub(crate) fn wav_of(samples: &[i16]) -> Vec<u8> {
    let data_len = (samples.len() * 2) as u32;
    let mut wav = Vec::with_capacity(44 + data_len as usize);
    wav.extend_from_slice(b"RIFF");
    wav.extend_from_slice(&(36 + data_len).to_le_bytes());
    wav.extend_from_slice(b"WAVEfmt ");
    wav.extend_from_slice(&16u32.to_le_bytes());
    wav.extend_from_slice(&1u16.to_le_bytes());
    wav.extend_from_slice(&1u16.to_le_bytes());
    wav.extend_from_slice(&RATE.to_le_bytes());
    wav.extend_from_slice(&(RATE * 2).to_le_bytes());
    wav.extend_from_slice(&2u16.to_le_bytes());
    wav.extend_from_slice(&16u16.to_le_bytes());
    wav.extend_from_slice(b"data");
    wav.extend_from_slice(&data_len.to_le_bytes());
    for s in samples {
        wav.extend_from_slice(&s.to_le_bytes());
    }
    wav
}

pub(crate) fn start_wav() -> Vec<u8> {
    wav_of(&start_samples())
}

pub(crate) fn end_wav() -> Vec<u8> {
    wav_of(&end_samples())
}

// Plays a sound without waiting for it. A missing output device just means no sound. Windows
// reads the buffer while the sound plays, so it must live for the whole run.
#[cfg(windows)]
fn play(wav: &'static [u8]) {
    use windows::core::PCWSTR;
    use windows::Win32::Media::Audio::{PlaySoundW, SND_ASYNC, SND_MEMORY, SND_NODEFAULT};
    unsafe {
        let _ = PlaySoundW(PCWSTR(wav.as_ptr().cast()), None, SND_MEMORY | SND_ASYNC | SND_NODEFAULT);
    }
}

#[cfg(windows)]
pub(crate) fn play_start_sound(app: &tauri::AppHandle) {
    if !voice_sounds_on(app) {
        return;
    }
    static WAV: std::sync::OnceLock<Vec<u8>> = std::sync::OnceLock::new();
    play(WAV.get_or_init(start_wav));
}

// Plays the end sound when the session ended for a reason that gets one and the switch is on.
#[cfg(windows)]
pub(crate) fn play_end_sound(app: &tauri::AppHandle, reason: &str) {
    if !plays_end_sound(reason) || !voice_sounds_on(app) {
        return;
    }
    static WAV: std::sync::OnceLock<Vec<u8>> = std::sync::OnceLock::new();
    play(WAV.get_or_init(end_wav));
}

#[cfg(not(windows))]
pub(crate) fn play_start_sound(_app: &tauri::AppHandle) {}

#[cfg(not(windows))]
pub(crate) fn play_end_sound(_app: &tauri::AppHandle, _reason: &str) {}
