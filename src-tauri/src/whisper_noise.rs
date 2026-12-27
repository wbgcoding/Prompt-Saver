// Telling the text the engine invents over noise from text that was spoken. Over a cough, a click
// or a breath after a phrase, Whisper writes lines it saw in its training subtitles ("Vielen
// Dank.", "Untertitelung des ZDF, 2020", "Thanks for watching!"). The engine's own numbers and the
// voice filter decide first; the list of known lines only helps where those numbers are unsure.

// How much of a phrase's audio the voice filter heard as speech.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Voiced {
    // Seconds of frames at or above the speech threshold.
    pub(crate) secs: f32,
    // The highest speech probability of any frame.
    pub(crate) peak: f32,
}

// What one engine pass reports about its audio besides the text.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct PassSignals {
    // The engine's probability that its window holds no speech (the highest of its segments).
    pub(crate) no_speech: f32,
    // The mean log probability of the text tokens; 0 when there are none.
    pub(crate) avg_logprob: f32,
    // None when the voice filter file is missing or failed.
    pub(crate) voiced: Option<Voiced>,
}

// A frame counts as speech from this voice filter probability on (the filter's own default).
pub(crate) const SPEECH_PROB: f32 = 0.5;

// Seconds of speech and the peak probability from the voice filter's per-frame probabilities;
// `frame_secs` is the length of one frame.
pub(crate) fn voiced_from_probs(probs: &[f32], frame_secs: f32) -> Voiced {
    let frames = probs.iter().filter(|p| **p >= SPEECH_PROB).count();
    let peak = probs.iter().copied().fold(0.0f32, f32::max);
    Voiced { secs: frames as f32 * frame_secs, peak }
}

// The text as compared with the known lines: lower case letters and digits only, so case,
// punctuation and spacing never matter ("Vielen Dank!" and "vielen dank" are the same).
// Lower-casing the Turkish dotted capital I leaves a combining dot, which goes too.
fn key(text: &str) -> String {
    text.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).filter(|c| *c != '\u{307}').collect()
}

// Whether `k` is `line` once or several times in a row ("Vielen Dank. Vielen Dank.").
fn repeats(k: &str, line: &str) -> bool {
    !line.is_empty() && k.len().is_multiple_of(line.len()) && k.as_bytes().chunks(line.len()).all(|c| c == line.as_bytes())
}

// Lines Whisper writes over noise in the languages of the interface. Each one is also something
// a person says, so a match alone never drops a phrase; see is_noise.
const STOCK_LINES: &[&str] = &[
    // German
    "Vielen Dank.",
    "Vielen Dank für Ihre Aufmerksamkeit.",
    "Vielen Dank fürs Zuschauen.",
    "Danke.",
    "Danke schön.",
    "Dankeschön.",
    "Danke fürs Zuschauen.",
    "Bis zum nächsten Mal.",
    "Tschüss.",
    // English
    "Thank you.",
    "Thank you very much.",
    "Thank you for watching.",
    "Thanks for watching!",
    "Thanks for watching and see you next time.",
    "Please subscribe.",
    "Bye.",
    "You",
    // Spanish
    "Gracias.",
    "Muchas gracias.",
    "¡Gracias por ver!",
    "Gracias por ver el video.",
    // French
    "Merci.",
    "Merci beaucoup.",
    "Merci d'avoir regardé !",
    "Au revoir.",
    // Italian
    "Grazie.",
    "Grazie mille.",
    "Grazie per la visione!",
    "Grazie a tutti.",
    // Dutch
    "Bedankt.",
    "Dank je wel.",
    "Bedankt voor het kijken.",
    // Polish
    "Dziękuję.",
    "Dziękuję bardzo.",
    "Dziękuję za uwagę.",
    "Dzięki za obejrzenie!",
    // Portuguese
    "Obrigado.",
    "Obrigada.",
    "Muito obrigado.",
    "Obrigado por assistir!",
    // Romanian
    "Mulțumesc.",
    "Vă mulțumesc!",
    "Mulțumesc pentru vizionare!",
    // Turkish
    "Teşekkürler.",
    "Teşekkür ederim.",
    "İzlediğiniz için teşekkürler.",
    // Japanese
    "ありがとうございました。",
    "ご視聴ありがとうございました。",
    // Chinese
    "谢谢。",
    "谢谢观看。",
    "感谢观看。",
    "谢谢大家。",
];

// Whether the whole of `text` is one of the known lines, maybe said more than once.
pub(crate) fn is_stock_line(text: &str) -> bool {
    let k = key(text);
    !k.is_empty() && STOCK_LINES.iter().any(|line| repeats(&k, &key(line)))
}

// How subtitle credits start, per language.
const CREDIT_STARTS: &[&str] = &[
    "untertitel",
    "untertitelung",
    "copyright",
    "subtitles by",
    "subtitled by",
    "sous-titres",
    "sous-titrage",
    "subtítulos",
    "sottotitoli",
    "ondertiteld",
    "ondertiteling",
    "napisy",
    "legendas",
    "subtitrare",
    "altyazı",
    "字幕",
];

// What a subtitle credit names beyond doubt: a broadcaster or the volunteer platform.
const CREDIT_SOURCES: &[&str] = &["amara.org", "zdf", "wdr", "swr", "ndr", "ard", "radio-canada", "qtss"];

// Sources that are also everyday words ("Untertitel für unsere Community schreiben").
const COMMON_SOURCES: &[&str] = &[
    "funk", "community", "communauté", "comunidad", "comunità", "gemeenschap", "społeczność", "comunidade", "comunitatea",
    "社区",
];

// Words a credit line may hold besides its start and its source; anything else is dictated text.
const CREDIT_LONGEST_WORDS: usize = 12;

// Whether the whole of `text` starts like a subtitle credit and names one of `sources`.
fn credit_naming(text: &str, sources: &[&str]) -> bool {
    let t = text.trim().to_lowercase();
    if t.split_whitespace().count() > CREDIT_LONGEST_WORDS {
        return false;
    }
    let starts = CREDIT_STARTS.iter().any(|s| t.starts_with(s));
    let names = sources.iter().any(|s| {
        t.match_indices(s).any(|(i, _)| {
            // A source is a whole word ("ard", never the "ard" inside "Standard"); a Chinese
            // character next to it is no Latin letter, so "由Amara.org社区" still counts.
            let before = t[..i].chars().next_back().is_none_or(|c| !c.is_ascii_alphanumeric());
            let after = t[i + s.len()..].chars().next().is_none_or(|c| !c.is_ascii_alphanumeric());
            before && after
        })
    });
    starts && names
}

// Whether the whole of `text` is a subtitle credit ("Untertitelung des ZDF, 2020", "Sous-titres
// réalisés par la communauté d'Amara.org"). Nobody dictates such a line, so it is dropped on its
// text alone.
pub(crate) fn is_credit_line(text: &str) -> bool {
    credit_naming(text, CREDIT_SOURCES)
}

// The voice filter heard no frame above this probability: the phrase holds no speech at all.
pub(crate) const SILENT_PEAK: f32 = 0.2;
// The engine's own rule for a window without speech (whisper.cpp's defaults): no-speech
// probability above this ...
pub(crate) const NO_SPEECH: f32 = 0.6;
// ... and a mean token log probability below this.
pub(crate) const LOW_LOGPROB: f32 = -1.0;
// A known line counts as invented when the voice filter heard less speech than this (a clearly
// spoken "Bye." still holds about 0.28 s of voiced frames) ...
pub(crate) const STOCK_MAX_VOICED_SECS: f32 = 0.12;
// ... or the engine's no-speech probability is above this.
pub(crate) const STOCK_NO_SPEECH: f32 = 0.2;

// Whether the audio behind a known line is too weak to have carried it.
fn weak(s: &PassSignals) -> bool {
    s.no_speech > STOCK_NO_SPEECH || s.voiced.is_some_and(|v| v.secs < STOCK_MAX_VOICED_SECS)
}

// Whether `text` (cleaned engine output, not empty) was written over noise and is dropped.
pub(crate) fn is_noise(text: &str, s: &PassSignals) -> bool {
    if s.voiced.is_some_and(|v| v.peak < SILENT_PEAK) {
        return true;
    }
    if s.no_speech > NO_SPEECH && s.avg_logprob < LOW_LOGPROB {
        return true;
    }
    is_credit_line(text) || (weak(s) && (is_stock_line(text) || credit_naming(text, COMMON_SOURCES)))
}
