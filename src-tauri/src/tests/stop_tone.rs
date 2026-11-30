use crate::stop_tone::*;

#[test]
fn every_end_the_person_could_miss_gets_the_sound() {
    for reason in ["manual", "silence", "max"] {
        assert!(plays_end_sound(reason), "{reason}");
    }
    for reason in ["error", "shutdown", ""] {
        assert!(!plays_end_sound(reason), "{reason}");
    }
}

#[test]
fn the_switch_is_on_unless_it_was_turned_off() {
    let mut flags = std::collections::HashMap::new();
    assert!(voice_sounds_enabled(&flags), "missing flag");
    flags.insert("voiceSounds".to_string(), true);
    assert!(voice_sounds_enabled(&flags));
    flags.insert("voiceSounds".to_string(), false);
    assert!(!voice_sounds_enabled(&flags));
}

// Zero crossings in a stretch of samples: twice the pitch times its length in seconds.
fn crossings(s: &[i16]) -> usize {
    s.windows(2).filter(|w| (w[0] < 0) != (w[1] < 0)).count()
}

#[test]
fn both_sounds_are_short_soft_and_start_and_end_in_silence() {
    for s in [start_samples(), end_samples()] {
        // 0.14 s at 44.1 kHz.
        assert_eq!(s.len(), 6_174);
        // 30 % of full scale, within one percent.
        let loudest = s.iter().map(|v| v.unsigned_abs()).max().unwrap();
        assert!((9_730..=9_930).contains(&loudest), "{loudest}");
        // Starts and ends at (near) zero, so it never clicks.
        assert!(s[0].unsigned_abs() < 50, "{}", s[0]);
        assert!(s[s.len() - 1].unsigned_abs() < 50, "{}", s[s.len() - 1]);
    }
}

#[test]
fn the_start_sound_rises_and_the_end_sound_falls() {
    let (up, down) = (start_samples(), end_samples());
    let (early, late) = (200..1_700, 3_500..5_000);
    assert!(crossings(&up[late.clone()]) > crossings(&up[early.clone()]) + 10);
    assert!(crossings(&down[early]) > crossings(&down[late]) + 10);
}

#[test]
fn the_sounds_are_valid_wav_files() {
    for (wav, samples) in [(start_wav(), start_samples()), (end_wav(), end_samples())] {
        assert_eq!(&wav[0..4], b"RIFF");
        assert_eq!(&wav[8..16], b"WAVEfmt ");
        assert_eq!(u32::from_le_bytes(wav[4..8].try_into().unwrap()) as usize, wav.len() - 8);
        assert_eq!(u16::from_le_bytes(wav[20..22].try_into().unwrap()), 1, "PCM");
        assert_eq!(u16::from_le_bytes(wav[22..24].try_into().unwrap()), 1, "mono");
        assert_eq!(u32::from_le_bytes(wav[24..28].try_into().unwrap()), 44_100);
        assert_eq!(&wav[36..40], b"data");
        assert_eq!(u32::from_le_bytes(wav[40..44].try_into().unwrap()) as usize, samples.len() * 2);
        // The same bytes the parser of the speech engine accepts.
        let (rate, mono) = crate::whisper_audio::parse_wav(&wav).expect("parses");
        assert_eq!((rate, mono.len()), (44_100, 6_174));
    }
}

#[test]
fn a_busy_store_never_stalls_the_switch_read() {
    use std::sync::atomic::AtomicBool;
    let last = AtomicBool::new(true);
    // Nothing read yet and the store is busy: the default (on).
    assert!(sounds_on_from(None, &last));
    // A read that found the switch off is remembered ...
    assert!(!sounds_on_from(Some(false), &last));
    // ... and answers while the store is held by a long backup or import.
    assert!(!sounds_on_from(None, &last));
    assert!(sounds_on_from(Some(true), &last));
    assert!(sounds_on_from(None, &last));
}
