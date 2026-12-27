use crate::whisper_noise::*;

// Speech the voice filter is sure of, and a pass the engine is sure of.
fn spoken(secs: f32) -> PassSignals {
    PassSignals { no_speech: 0.0, avg_logprob: -0.2, voiced: Some(Voiced { secs, peak: 0.99 }) }
}

// Audio the voice filter heard no speech in.
fn silent() -> PassSignals {
    PassSignals { no_speech: 0.0, avg_logprob: -0.3, voiced: Some(Voiced { secs: 0.0, peak: 0.02 }) }
}

#[test]
fn text_over_audio_without_any_speech_is_dropped() {
    // Measured on the large-v3 turbo model: a second of silence came out as "Vielen Dank." with a
    // no-speech probability of 0 and a confident log probability; only the voice filter knew.
    assert!(is_noise("Vielen Dank.", &silent()));
    assert!(is_noise("Amen.", &silent()));
    assert!(is_noise("Der Hund bellt.", &silent()));
}

#[test]
fn the_engines_own_no_speech_rule_drops_a_phrase() {
    let s = PassSignals { no_speech: 0.8, avg_logprob: -1.4, voiced: None };
    assert!(is_noise("Was auch immer.", &s));
    // Unsure text over audio the engine thinks is speech stays.
    assert!(!is_noise("Was auch immer.", &PassSignals { no_speech: 0.1, ..s }));
    // Confident text stays even with a high no-speech probability.
    assert!(!is_noise("Was auch immer.", &PassSignals { avg_logprob: -0.4, ..s }));
}

#[test]
fn a_plain_thank_you_spoken_clearly_stays() {
    for line in ["Vielen Dank.", "Thank you.", "Danke schön.", "Merci.", "Gracias.", "Thanks for watching!"] {
        assert!(is_stock_line(line), "{line} is a known line");
        assert!(!is_noise(line, &spoken(0.6)), "{line} was spoken");
    }
    // A single short word, as a voice reads it: about 0.28 s of voiced frames.
    assert!(!is_noise("Bye.", &spoken(0.28)));
    assert!(!is_noise("Danke.", &spoken(0.28)));
}

#[test]
fn a_known_line_over_weak_audio_is_dropped() {
    // A short burst the voice filter barely took for speech (a cough).
    let cough = PassSignals { no_speech: 0.0, avg_logprob: -0.3, voiced: Some(Voiced { secs: 0.1, peak: 0.7 }) };
    assert!(is_noise("Vielen Dank.", &cough));
    assert!(is_noise("Thank you.", &cough));
    assert!(is_noise("ご視聴ありがとうございました", &cough));
    // The engine's doubt is enough too, also without the voice filter file.
    let doubt = PassSignals { no_speech: 0.5, avg_logprob: -0.3, voiced: None };
    assert!(is_noise("Danke.", &doubt));
    // Other text over the same audio is left to the other checks.
    assert!(!is_noise("Hallo Welt.", &cough));
    assert!(!is_noise("Hallo Welt.", &doubt));
}

#[test]
fn known_lines_match_whole_and_ignore_case_punctuation_and_repeats() {
    assert!(is_stock_line("vielen dank"));
    assert!(is_stock_line("  Vielen Dank! "));
    assert!(is_stock_line("Vielen Dank. Vielen Dank."));
    assert!(is_stock_line("THANK YOU"));
    assert!(is_stock_line("Mulțumesc."));
    assert!(is_stock_line("izlediğiniz için teşekkürler"));
    assert!(is_stock_line("İzlediğiniz için teşekkürler."));
    assert!(is_stock_line("谢谢观看"));
    assert!(!is_stock_line("Vielen Dank für die Blumen."));
    assert!(!is_stock_line("Thank you, Anna."));
    assert!(!is_stock_line("Vielen Dank. Und jetzt weiter."));
    assert!(!is_stock_line(""));
}

#[test]
fn a_subtitle_credit_is_dropped_on_its_text() {
    let credits = [
        "Untertitelung des ZDF, 2020",
        "Untertitel im Auftrag des ZDF für funk, 2017",
        "Untertitelung aufgrund der Amara.org-Community",
        "Untertitel der Amara.org-Community",
        "Sous-titres réalisés par la communauté d'Amara.org",
        "Subtitles by the Amara.org community",
        "Subtítulos realizados por la comunidad de Amara.org",
        "Sottotitoli creati dalla comunità Amara.org",
        "Ondertiteld door de Amara.org gemeenschap",
        "Napisy stworzone przez społeczność Amara.org",
        "Legendas pela comunidade Amara.org",
        "Subtitrare realizată de comunitatea Amara.org",
        "字幕由Amara.org社区提供",
    ];
    for line in credits {
        assert!(is_credit_line(line), "{line}");
        assert!(is_noise(line, &spoken(2.0)), "{line} is dropped even over clear audio");
    }
}

// "community" and "funk" are words people say: a credit naming only those goes over weak audio,
// like the stock lines.
#[test]
fn a_credit_naming_a_common_word_needs_weak_audio() {
    for line in ["Untertitel der Community", "Subtitles by the community", "Untertitel für funk, 2017"] {
        assert!(is_noise(line, &spoken(0.05)), "{line} over noise");
        assert!(!is_noise(line, &spoken(2.0)), "{line} was spoken");
    }
}

#[test]
fn dictated_text_about_subtitles_stays() {
    for text in [
        "Untertitel sind mir zu klein.",
        "Die Untertitel im ZDF waren gestern falsch.",
        "Untertitel für den Standard-Export einschalten.",
        "Subtitles by default should be on.",
        "Copyright notice goes at the bottom.",
        "Untertitel für unsere Community schreiben",
        "Copyright notice for the community page",
        "Untertitel zum Thema funk prüfen",
        "Untertitelung des ZDF ist bei Livesendungen oft zu spät, weil die Redaktion die Texte erst nach der Ausstrahlung bekommt.",
    ] {
        assert!(!is_credit_line(text), "{text}");
        assert!(!is_noise(text, &spoken(2.0)), "{text}");
    }
}

#[test]
fn speech_seconds_and_peak_come_from_the_frame_probabilities() {
    let v = voiced_from_probs(&[0.1, 0.6, 0.9, 0.4, 0.5], 0.032);
    assert!((v.secs - 3.0 * 0.032).abs() < 1e-6);
    assert!((v.peak - 0.9).abs() < 1e-6);
    assert_eq!(voiced_from_probs(&[], 0.032), Voiced::default());
}
