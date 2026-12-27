// Accuracy check of the local speech recognition on recorded speech. Needs the model files and
// WAV clips on disk, so it is ignored by default and never touches the network:
//
//   WHISPER_EVAL_DIR=<dir> cargo test --lib whisper_eval -- --ignored --nocapture
//
// <dir>/models holds the pinned model files (and the voice-activity file), <dir>/clips holds
// pairs of <name>.wav and <name>.txt (the spoken text); a name starting with "de" is German,
// "en" English. The word error rate is printed per model and language.

use std::fs;
use std::path::{Path, PathBuf};

// A whole number as German words, the way it is read aloud ("neunzehnhundertneunzig" for a year,
// "einundzwanzig" for 21), so a digit string and the spelled number count as the same word.
// None above 999 999 (read as digits, which both sides then share).
fn german_number(n: u64) -> Option<String> {
    const ONES: [&str; 20] = [
        "null", "ein", "zwei", "drei", "vier", "fünf", "sechs", "sieben", "acht", "neun", "zehn", "elf", "zwölf",
        "dreizehn", "vierzehn", "fünfzehn", "sechzehn", "siebzehn", "achtzehn", "neunzehn",
    ];
    const TENS: [&str; 10] = ["", "", "zwanzig", "dreißig", "vierzig", "fünfzig", "sechzig", "siebzig", "achtzig", "neunzig"];
    // 1 to 99, with "ein" as the attributive one.
    fn below_100(n: u64) -> String {
        match n {
            0..=19 => ONES[n as usize].to_string(),
            _ if n.is_multiple_of(10) => TENS[(n / 10) as usize].to_string(),
            _ => format!("{}und{}", ONES[(n % 10) as usize], TENS[(n / 10) as usize]),
        }
    }
    fn below_1000(n: u64) -> String {
        let (h, r) = (n / 100, n % 100);
        let mut s = String::new();
        if h > 0 {
            s.push_str(&format!("{}hundert", ONES[h as usize]));
        }
        if r > 0 {
            s.push_str(&below_100(r));
        }
        s
    }
    if n == 0 {
        return Some("null".to_string());
    }
    let with_final_eins = |s: String| if s.ends_with("ein") { format!("{s}s") } else { s };
    Some(match n {
        1..=999 => with_final_eins(below_1000(n)),
        1100..=1999 => with_final_eins(format!("{}hundert{}", below_100(n / 100), if !n.is_multiple_of(100) { below_100(n % 100) } else { String::new() })),
        1000..=999_999 => {
            let (th, r) = (n / 1000, n % 1000);
            let mut s = format!("{}tausend", below_1000(th));
            if r > 0 {
                s.push_str(&below_1000(r));
            }
            with_final_eins(s)
        }
        _ => return None,
    })
}

// The text with digits turned into words, so "10 %" and "zehn Prozent" read alike: a thousands
// dot goes, a decimal comma or point becomes "komma", "%" becomes "prozent".
fn spell_numbers(text: &str) -> String {
    let c: Vec<char> = text.chars().collect();
    let digit = |i: usize| c.get(i).is_some_and(char::is_ascii_digit);
    let mut flat = String::new();
    for (i, &ch) in c.iter().enumerate() {
        let between = i > 0 && digit(i - 1) && digit(i + 1);
        match ch {
            '.' if between && digit(i + 2) && digit(i + 3) && !digit(i + 4) => {}
            ',' | '.' if between => flat.push_str(" komma "),
            '%' => flat.push_str(" prozent "),
            _ => flat.push(ch),
        }
    }
    flat.split(|ch: char| !ch.is_alphanumeric())
        .filter(|t| !t.is_empty())
        .map(|t| {
            if t.chars().all(|ch| ch.is_ascii_digit()) {
                t.parse::<u64>().ok().and_then(german_number).unwrap_or_else(|| t.to_string())
            } else {
                t.to_string()
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

// The words of a text after the normalising that makes two spellings of the same speech equal:
// case, punctuation and numbers.
fn words(text: &str) -> Vec<String> {
    spell_numbers(&text.to_lowercase()).split_whitespace().map(str::to_string).collect()
}

#[test]
fn numbers_are_compared_as_words() {
    assert_eq!(german_number(21).as_deref(), Some("einundzwanzig"));
    assert_eq!(german_number(1).as_deref(), Some("eins"));
    assert_eq!(german_number(403).as_deref(), Some("vierhundertdrei"));
    assert_eq!(german_number(1990).as_deref(), Some("neunzehnhundertneunzig"));
    assert_eq!(german_number(2012).as_deref(), Some("zweitausendzwölf"));
    assert_eq!(german_number(1000).as_deref(), Some("eintausend"));
    assert_eq!(german_number(80).as_deref(), Some("achtzig"));
    assert_eq!(words("Etwa 10 % von 1.500 und 2,5 km"), words("etwa zehn Prozent von fünfzehnhundert und zwei komma fünf km"));
}

// Word-level edit distance (substitutions, insertions, deletions).
fn edit_distance(a: &[String], b: &[String]) -> usize {
    let mut prev: Vec<usize> = (0..=b.len()).collect();
    for i in 1..=a.len() {
        let mut cur = vec![i; b.len() + 1];
        for j in 1..=b.len() {
            let sub = prev[j - 1] + usize::from(a[i - 1] != b[j - 1]);
            cur[j] = sub.min(prev[j] + 1).min(cur[j - 1] + 1);
        }
        prev = cur;
    }
    prev[b.len()]
}

// The words of `text` that are spoken completely when `share` of the clip has played, taking
// every word to last as long as its letters plus one.
fn spoken_before(text: &str, share: f64) -> String {
    let all: Vec<&str> = text.split_whitespace().collect();
    let total: usize = all.iter().map(|w| w.chars().count() + 1).sum();
    let mut used = 0usize;
    let mut kept = Vec::new();
    for w in all {
        used += w.chars().count() + 1;
        if used as f64 <= share * total as f64 {
            kept.push(w);
        }
    }
    kept.join(" ")
}

// Errors against the words spoken before a stop: the word cut in half by the stop may or may
// not have been heard, so a trailing extra word is not counted.
fn prefix_errors(reference: &[String], heard: &[String]) -> usize {
    let all = edit_distance(reference, heard);
    match heard.split_last() {
        Some((_, rest)) => all.min(edit_distance(reference, rest)),
        None => all,
    }
}

#[test]
fn the_words_before_a_stop_are_counted_without_the_cut_word() {
    let w = |s: &str| words(s);
    assert_eq!(spoken_before("aa bb cc dd", 0.5), "aa bb");
    assert_eq!(prefix_errors(&w("a b c"), &w("a b c d")), 0);
    assert_eq!(prefix_errors(&w("a b c"), &w("a b")), 1);
    assert_eq!(prefix_errors(&w("a b c"), &[]), 3);
}

#[test]
fn word_error_rate_counts_each_kind_of_mistake() {
    let w = |s: &str| words(s);
    assert_eq!(edit_distance(&w("a b c"), &w("a b c")), 0);
    assert_eq!(edit_distance(&w("a b c"), &w("a x c")), 1);
    assert_eq!(edit_distance(&w("a b c"), &w("a c")), 1);
    assert_eq!(edit_distance(&w("a b c"), &w("a b x c")), 1);
    assert_eq!(words("Ten o'clock, E-Mail!"), ["ten", "o", "clock", "e", "mail"]);
}

// The models live where the app looks for them: <local app data>/<app folder>/whisper.
// The guard puts LOCALAPPDATA back when the rig ends.
fn stage_models(eval: &Path) -> (PathBuf, super::data_lock_common::EnvVarGuard) {
    let base = eval.join("la");
    let dir = base.join(crate::brand::DATA_FOLDER).join("whisper");
    fs::create_dir_all(&dir).expect("model folder");
    for entry in fs::read_dir(eval.join("models")).expect("models folder").flatten() {
        let to = dir.join(entry.file_name());
        if !to.exists() {
            fs::hard_link(entry.path(), &to).or_else(|_| fs::copy(entry.path(), &to).map(|_| ())).expect("stage model");
        }
    }
    let env = super::data_lock_common::EnvVarGuard::set("LOCALAPPDATA", &base.to_string_lossy());
    (dir, env)
}

#[cfg(feature = "whisper")]
#[test]
#[ignore = "needs model files and clips on disk (WHISPER_EVAL_DIR)"]
fn whisper_eval_word_error_rate_per_model_and_language() {
    let Some(eval) = std::env::var_os("WHISPER_EVAL_DIR").map(PathBuf::from) else {
        panic!("set WHISPER_EVAL_DIR to a folder with models/ and clips/");
    };
    let _staged = stage_models(&eval);
    let mut clips: Vec<(String, Vec<u8>, String)> = Vec::new();
    for entry in fs::read_dir(eval.join("clips")).expect("clips folder").flatten() {
        let path = entry.path();
        if path.extension().is_some_and(|e| e == "wav") {
            let name = path.file_stem().unwrap().to_string_lossy().to_string();
            let text = fs::read_to_string(path.with_extension("txt")).expect("reference text");
            clips.push((name, fs::read(&path).expect("clip"), text));
        }
    }
    clips.sort_by(|a, b| a.0.cmp(&b.0));
    assert!(!clips.is_empty(), "no clips found");
    for id in ["base", "small", "turbo"] {
        let model = crate::whisper::whisper_model(id).expect("catalog model");
        for lang in ["de", "en"] {
            let (mut errors, mut total) = (0usize, 0usize);
            for (name, wav, reference) in clips.iter().filter(|c| c.0.starts_with(lang)) {
                let started = std::time::Instant::now();
                let phrases = crate::whisper_engine::real::transcribe_file(model, wav, Some(lang)).expect("transcribe");
                let heard = phrases.join(" ");
                let (r, h) = (words(reference), words(&heard));
                let e = edit_distance(&r, &h);
                errors += e;
                total += r.len();
                println!("[{id} {name}] {e}/{} errors, {} ms: {}", r.len(), started.elapsed().as_millis(), heard.trim());
            }
            println!("WER {id} {lang}: {:.1} % ({errors}/{total})", 100.0 * errors as f64 / total.max(1) as f64);
        }
    }
}

// A copy of the model folder without the voice-activity file, to compare both.
fn stage_without_vad(eval: &Path, with_vad: &Path) -> PathBuf {
    let dir = eval.join("novad");
    fs::create_dir_all(&dir).expect("folder");
    for entry in fs::read_dir(with_vad).expect("models").flatten() {
        let name = entry.file_name();
        if !name.to_string_lossy().contains("silero") && !dir.join(&name).exists() {
            fs::hard_link(entry.path(), dir.join(&name)).or_else(|_| fs::copy(entry.path(), dir.join(&name)).map(|_| ())).expect("stage model");
        }
    }
    dir
}

// The clip over a steady background hiss, like a cheap headset.
fn with_hiss(clean: &[f32]) -> Vec<f32> {
    let mut x: u32 = 0x9e37_79b9;
    clean
        .iter()
        .map(|s| {
            x ^= x << 13;
            x ^= x >> 17;
            x ^= x << 5;
            s + 0.012 * 1.732 * ((x as f32 / u32::MAX as f32) * 2.0 - 1.0)
        })
        .collect()
}

// Live behaviour on recorded speech: each clip is fed at real speed through the same pipeline as
// a session (phrase splitting, live preview, final text), once clean and once over background
// hiss, with and without the voice-activity file. Prints when each preview and each final text
// arrived, so lost sentences and slow previews show up.
//
//   WHISPER_EVAL_DIR=<dir> cargo test --lib whisper_live_replay -- --ignored --nocapture
//
// WHISPER_EVAL_MODEL picks the model (default small), WHISPER_EVAL_ONLY filters clip names.
// WHISPER_EVAL_STOP_AT=0.6 presses stop at that share of each clip, usually in the middle of a
// word, and then asks for the words spoken up to there (word error rate of that prefix at most
// 15 %); WHISPER_EVAL_INTERIM=0 runs without the live preview.
#[cfg(feature = "whisper")]
#[test]
#[ignore = "needs model files and clips on disk (WHISPER_EVAL_DIR)"]
fn whisper_live_replay() {
    use crate::whisper_engine::{run_pipeline_with, LiveHooks, SessionConfig, TextSink};
    use std::sync::atomic::AtomicBool;
    use std::sync::{mpsc, Arc, Mutex};
    use std::time::{Duration, Instant};
    let Some(eval) = std::env::var_os("WHISPER_EVAL_DIR").map(PathBuf::from) else {
        panic!("set WHISPER_EVAL_DIR to a folder with models/ and clips/");
    };
    let (with_vad, _env) = stage_models(&eval);
    let without_vad = stage_without_vad(&eval, &with_vad);
    let model_id = std::env::var("WHISPER_EVAL_MODEL").unwrap_or_else(|_| "small".into());
    let model = crate::whisper::whisper_model(&model_id).expect("catalog model");
    let only = std::env::var("WHISPER_EVAL_ONLY").unwrap_or_default();
    let mut clips: Vec<PathBuf> = fs::read_dir(eval.join("clips"))
        .expect("clips")
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|e| e == "wav") && only.split('|').any(|o| p.to_string_lossy().contains(o)))
        .collect();
    clips.sort();
    for clip in &clips {
        let (rate, mono) = crate::whisper_audio::parse_wav(&fs::read(clip).expect("clip")).expect("wav");
        let mut clean = crate::whisper_audio::resample_to_16k(&mono, rate);
        let full_reference = fs::read_to_string(clip.with_extension("txt")).unwrap_or_default();
        let stop_at: Option<f64> = std::env::var("WHISPER_EVAL_STOP_AT").ok().and_then(|v| v.parse().ok());
        let interim = std::env::var("WHISPER_EVAL_INTERIM").map_or(true, |v| v != "0");
        let lang: &'static str = if clip.file_name().is_some_and(|n| n.to_string_lossy().starts_with("en")) { "en" } else { "de" };
        let reference = match stop_at {
            Some(share) => {
                clean.truncate((clean.len() as f64 * share) as usize);
                spoken_before(&full_reference, share)
            }
            None => full_reference,
        };
        let hiss = with_hiss(&clean);
        for (noise, audio) in [("clean", &clean), ("hiss", &hiss)] {
            for (vad, dir) in [("vad", &with_vad), ("novad", &without_vad)] {
                let engine = crate::whisper_engine::real::build_engine(model, dir, Arc::new(AtomicBool::new(false))).expect("engine");
                let t0 = Instant::now();
                let log: Arc<Mutex<Vec<String>>> = Arc::default();
                let finals: Arc<Mutex<Vec<String>>> = Arc::default();
                let (l1, f1, l2) = (log.clone(), finals.clone(), log.clone());
                let on_text: TextSink = Arc::new(move |t: String| {
                    l1.lock().unwrap().push(format!("{:>6} ms FINAL   {t}", t0.elapsed().as_millis()));
                    f1.lock().unwrap().push(t);
                });
                let on_partial: TextSink = Arc::new(move |t: String| {
                    l2.lock().unwrap().push(format!("{:>6} ms preview {t}", t0.elapsed().as_millis()));
                });
                let total = audio.len();
                let audio = audio.clone();
                let mut fed = 0usize;
                let mut pull = move || -> Result<Vec<f32>, &'static str> {
                    let due = ((t0.elapsed().as_secs_f64() * 16_000.0) as usize).min(total);
                    let out = audio[fed..due].to_vec();
                    fed = due;
                    Ok(out)
                };
                let (stop_tx, stop_rx) = mpsc::channel();
                let clip_ms = (total as u64 * 1000) / 16_000;
                let stop_ms = clip_ms + if stop_at.is_some() { 0 } else { 200 };
                // The stop button, pressed right after the clip; the sender stays alive so the
                // session drains what is queued instead of treating it as a shutdown.
                let stopper = std::thread::spawn(move || {
                    std::thread::sleep(Duration::from_millis(stop_ms));
                    let _ = stop_tx.send("manual");
                    std::thread::sleep(Duration::from_secs(120));
                });
                let cfg = SessionConfig { lang: Some(lang), auto_stop_sec: 0, max_sec: 600, poll: Duration::from_millis(100), interim, phrase: crate::whisper_audio::PhraseLimits::DEFAULT };
                let outcome = run_pipeline_with(&cfg, engine, &mut pull, &stop_rx, &Arc::new(AtomicBool::new(false)), on_text, LiveHooks { partial: Some(on_partial), ..Default::default() });
                drop(stopper);
                let heard = finals.lock().unwrap().join(" ");
                let e = prefix_errors(&words(&reference), &words(&heard));
                println!(
                    "=== {} {noise} {vad}: {} phrases, {e}/{} word errors, done {} ms after the stop",
                    clip.file_stem().unwrap().to_string_lossy(),
                    outcome.phrases,
                    words(&reference).len(),
                    t0.elapsed().as_millis().saturating_sub(stop_ms as u128)
                );
                for line in log.lock().unwrap().iter() {
                    println!("  {line}");
                }
                if stop_at.is_some() {
                    let n = words(&reference).len().max(1);
                    assert!(e * 100 <= n * 15, "{} {noise} {vad}: {e}/{n} word errors in the words spoken before the stop, heard: {heard:?}", clip.display());
                }
            }
        }
    }
}

// ---------- Measuring rig: live-path replay with switches ----------
//
// Every clip is fed the way a live session gets its audio: 48 kHz stereo i16 in 20 ms chunks
// through `mono16k_from_capture`, then the session pipeline (phrase segmenter, worker, final
// passes) exactly as `session_body` runs it, only without the microphone and the wait. Prints
// the word error rate (case, punctuation and numbers normalised), the time the final passes
// took per second of audio, and the per-phrase final pass time, per model and variant.
//
//   WHISPER_EVAL_DIR=<dir> cargo test --lib whisper_eval_rig -- --ignored --nocapture
//
// <dir>/clips holds <name>.wav (48 kHz, any channel count) + <name>.txt for German clips named
// de*. Switches (environment):
//   WHISPER_EVAL_MODELS    comma list of catalog ids (default small,turbo)
//   WHISPER_EVAL_ONLY      only clips whose name contains one of these (| separated)
//   WHISPER_EVAL_PAUSE_MS  silence of this length inserted at the quietest spot of the middle third of
//                          every clip, like a thinking pause inside a sentence (default 0)
//   Every clip runs all variants one after the other, so a busy machine slows them alike and the
//   times of two variants stay comparable.
//   WHISPER_EVAL_VARIANTS  ';' separated `name:key=value,key=value`; an empty list gives the
//                          app's own settings as one variant called "default". Keys: lang (de, auto),
//                          base (legacy = the settings before the quality work),
//                          vad (off, engine, tuned), window (fitted, full), beam (0 = greedy, or a
//                          width), context (on, off), gap (pause that ends a phrase, ms), cap (longest
//                          phrase, s), resample (avg, sinc). Keys that are left out keep the value of
//                          the "default" variant.

// What a variant changes against the settings the app uses; a key that is left out keeps the app's.
#[derive(Clone, Copy, Debug, Default)]
struct Overrides {
    legacy: bool,
    vad: Option<crate::whisper_engine::FinalVad>,
    window: Option<crate::whisper_engine::Window>,
    beam: Option<Option<i32>>,
    context: Option<bool>,
}

#[derive(Clone, Debug)]
struct Variant {
    name: String,
    lang: Option<&'static str>,
    over: Overrides,
    plain_average: bool,
    limits: crate::whisper_audio::PhraseLimits,
}

impl Variant {
    // The per-pass settings for a model: what the app uses for it, then the variant's changes.
    fn tuning_for(&self, model_id: &str) -> crate::whisper_engine::Tuning {
        let mut t = if self.over.legacy { crate::whisper_engine::Tuning::LEGACY } else { crate::whisper_engine::production_tuning(model_id) };
        t.vad = self.over.vad.unwrap_or(t.vad);
        t.window = self.over.window.unwrap_or(t.window);
        t.beam = self.over.beam.unwrap_or(t.beam);
        t.context = self.over.context.unwrap_or(t.context);
        t
    }
}

// The app's own choices for German speech with the interface in German.
fn default_variant() -> Variant {
    Variant { name: "default".into(), lang: Some("de"), over: Overrides::default(), plain_average: false, limits: crate::whisper_audio::PhraseLimits::DEFAULT }
}

fn parse_variant(spec: &str) -> Variant {
    use crate::whisper_engine::{FinalVad, Window};
    let (name, keys) = spec.split_once(':').unwrap_or((spec, ""));
    let mut v = default_variant();
    v.name = name.trim().to_string();
    let (mut gap_ms, mut cap_s) = (None, None);
    for kv in keys.split(',').map(str::trim).filter(|k| !k.is_empty()) {
        let (k, val) = kv.split_once('=').unwrap_or_else(|| panic!("variant switch {kv:?} needs key=value"));
        match (k, val) {
            ("lang", "auto") => v.lang = None,
            ("lang", "de") => v.lang = Some("de"),
            ("base", "legacy") => v.over.legacy = true,
            ("vad", "off") => v.over.vad = Some(FinalVad::Off),
            ("vad", "engine") => v.over.vad = Some(FinalVad::EngineDefault),
            ("vad", "tuned") => v.over.vad = Some(FinalVad::Tuned),
            ("window", "fitted") => v.over.window = Some(Window::Fitted),
            ("window", "full") => v.over.window = Some(Window::Full),
            ("beam", n) => v.over.beam = Some(n.parse::<i32>().ok().filter(|b| *b > 0)),
            ("context", "on") => v.over.context = Some(true),
            ("context", "off") => v.over.context = Some(false),
            ("gap", n) => gap_ms = n.parse::<usize>().ok(),
            ("cap", n) => cap_s = n.parse::<usize>().ok(),
            ("resample", "avg") => v.plain_average = true,
            ("resample", "sinc") => v.plain_average = false,
            _ => panic!("unknown variant switch {kv:?}"),
        }
    }
    if gap_ms.is_some() || cap_s.is_some() {
        let d = crate::whisper_audio::PhraseLimits::DEFAULT;
        v.limits = crate::whisper_audio::PhraseLimits::new(gap_ms.unwrap_or(d.gap_frames * 30), cap_s.unwrap_or(d.max_secs));
    }
    v
}

// The totals of one variant over all clips.
#[derive(Default)]
struct Acc {
    errors: usize,
    total: usize,
    phrases: u32,
    audio: f64,
    final_ms: Vec<u128>,
    empty: u32,
    retries: u32,
}

// What the engine reported to the rig for one clip.
#[derive(Default)]
struct ProbeStats {
    final_ms: Vec<u128>,
    retries: u32,
    empty_finals: u32,
}

// Wraps the real engine to time every final pass and count the empty ones and their retries.
struct Probe {
    inner: Box<dyn crate::whisper_audio::Transcribe + Send>,
    stats: std::sync::Arc<std::sync::Mutex<ProbeStats>>,
}

impl crate::whisper_audio::Transcribe for Probe {
    fn transcribe(&mut self, samples: &[f32], lang: Option<&str>) -> Result<String, String> {
        let t0 = std::time::Instant::now();
        let r = self.inner.transcribe(samples, lang);
        let mut s = self.stats.lock().unwrap();
        s.final_ms.push(t0.elapsed().as_millis());
        if r.as_ref().is_ok_and(|t| crate::whisper_audio::clean_text(t).is_empty()) {
            s.empty_finals += 1;
        }
        r
    }

    fn transcribe_cancellable(&mut self, samples: &[f32], lang: Option<&str>, cancel: &std::sync::Arc<std::sync::atomic::AtomicBool>) -> Result<String, String> {
        self.stats.lock().unwrap().retries += 1;
        self.inner.transcribe_cancellable(samples, lang, cancel)
    }
}

// Capture-format audio of a clip: 48 kHz interleaved stereo i16 (the mono signal on both
// channels), with a pause after the speech like the one before a person presses stop.
fn capture_pcm(clip: &Path, pause_ms: usize) -> (Vec<i16>, f64) {
    let (rate, mut mono) = crate::whisper_audio::parse_wav(&fs::read(clip).expect("clip")).expect("wav");
    assert_eq!(rate, crate::REC_AUDIO_SAMPLE_RATE, "{} must be recorded at the capture rate", clip.display());
    if pause_ms > 0 {
        // The quietest 20 ms stretch of the middle third is where a speaker would hesitate.
        let win = rate as usize / 50;
        let (from, to) = (mono.len() / 3, (mono.len() * 2 / 3).saturating_sub(win));
        let at = (from..to)
            .step_by(win / 2)
            .min_by(|a, b| {
                let e = |i: &usize| mono[*i..*i + win].iter().map(|x| x * x).sum::<f32>();
                e(a).total_cmp(&e(b))
            })
            .unwrap_or(from);
        let gap = vec![0.0f32; rate as usize * pause_ms / 1000];
        mono.splice(at..at, gap);
    }
    let secs = mono.len() as f64 / rate as f64;
    let mut pcm = Vec::with_capacity((mono.len() + rate as usize * 2) * 2);
    for s in mono.iter().copied().chain(std::iter::repeat_n(0.0, rate as usize * 2)) {
        let v = (s * 32768.0).round().clamp(-32768.0, 32767.0) as i16;
        pcm.push(v);
        pcm.push(v);
    }
    (pcm, secs)
}

#[cfg(feature = "whisper")]
#[test]
#[ignore = "needs model files and clips on disk (WHISPER_EVAL_DIR)"]
fn whisper_eval_rig() {
    use crate::whisper_engine::{real, run_pipeline_with, LiveHooks, SessionConfig, TextSink};
    use std::sync::atomic::AtomicBool;
    use std::sync::{mpsc, Arc, Mutex};
    use std::time::{Duration, Instant};
    let Some(eval) = std::env::var_os("WHISPER_EVAL_DIR").map(PathBuf::from) else {
        panic!("set WHISPER_EVAL_DIR to a folder with models/ and clips/");
    };
    let (dir, _env) = stage_models(&eval);
    let only = std::env::var("WHISPER_EVAL_ONLY").unwrap_or_default();
    let pause_ms: usize = std::env::var("WHISPER_EVAL_PAUSE_MS").ok().and_then(|v| v.parse().ok()).unwrap_or(0);
    let mut clips: Vec<PathBuf> = fs::read_dir(eval.join("clips"))
        .expect("clips")
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            let name = p.file_stem().unwrap().to_string_lossy().to_string();
            p.extension().is_some_and(|e| e == "wav") && name.starts_with("de") && (only.is_empty() || only.split('|').any(|o| name.contains(o)))
        })
        .collect();
    clips.sort();
    assert!(!clips.is_empty(), "no German clips found");
    let data: Vec<(String, Vec<i16>, f64, String)> = clips
        .iter()
        .map(|p| {
            let (pcm, secs) = capture_pcm(p, pause_ms);
            (p.file_stem().unwrap().to_string_lossy().to_string(), pcm, secs, fs::read_to_string(p.with_extension("txt")).expect("reference text"))
        })
        .collect();
    let models = std::env::var("WHISPER_EVAL_MODELS").unwrap_or_else(|_| "small,turbo".into());
    let spec = std::env::var("WHISPER_EVAL_VARIANTS").unwrap_or_default();
    let variants: Vec<Variant> = if spec.trim().is_empty() {
        vec![default_variant()]
    } else {
        spec.split(';').map(str::trim).filter(|s| !s.is_empty()).map(parse_variant).collect()
    };
    let audio_total: f64 = data.iter().map(|d| d.2).sum();
    println!("RIG clips={} audio={audio_total:.1} s pause={pause_ms} ms", data.len());
    for id in models.split(',').map(str::trim).filter(|m| !m.is_empty()) {
        let model = crate::whisper::whisper_model(id).expect("catalog model");
        let mut acc: Vec<Acc> = variants.iter().map(|_| Acc::default()).collect();
        for (name, pcm, secs, reference) in &data {
            for (v, acc) in variants.iter().zip(acc.iter_mut()) {
                let stats: Arc<Mutex<ProbeStats>> = Arc::default();
                let inner = real::build_engine_tuned(model, &dir, Arc::new(AtomicBool::new(false)), v.tuning_for(id), None).expect("engine");
                let engine = Box::new(Probe { inner, stats: stats.clone() });
                // The capture path, chunk by chunk like the capture queue hands it over.
                let mut carry: Vec<i16> = Vec::new();
                let mut mono: Vec<f32> = Vec::new();
                for chunk in pcm.chunks(960 * 2) {
                    if v.plain_average {
                        mono.extend(crate::whisper_audio::mono16k_from_capture_avg(chunk, &mut carry));
                    } else {
                        mono.extend(crate::whisper_audio::mono16k_from_capture(chunk, &mut carry));
                    }
                }
                let mut once = Some(mono);
                let mut pull = move || -> Result<Vec<f32>, &'static str> { Ok(once.take().unwrap_or_default()) };
                let finals: Arc<Mutex<Vec<String>>> = Arc::default();
                let f1 = finals.clone();
                let on_text: TextSink = Arc::new(move |t: String| f1.lock().unwrap().push(t));
                // The stop is already pressed when the session starts looking, so it takes the
                // whole clip as the audio that arrived since its last look and finishes it the
                // way a stop does; the sender stays alive so that is not taken for a shutdown.
                let (stop_tx, stop_rx) = mpsc::channel();
                stop_tx.send("manual").unwrap();
                let cfg = SessionConfig { lang: v.lang, auto_stop_sec: 0, max_sec: 600, poll: Duration::from_millis(100), interim: false, phrase: v.limits };
                let t0 = Instant::now();
                let outcome = run_pipeline_with(&cfg, engine, &mut pull, &stop_rx, &Arc::new(AtomicBool::new(false)), on_text, LiveHooks::default());
                let ms = t0.elapsed().as_millis();
                drop(stop_tx);
                let heard = finals.lock().unwrap().join(" ");
                let (r, h) = (words(reference), words(&heard));
                let e = edit_distance(&r, &h);
                acc.errors += e;
                acc.total += r.len();
                acc.phrases += outcome.phrases;
                acc.audio += secs;
                let s = stats.lock().unwrap();
                acc.final_ms.extend(s.final_ms.iter().copied());
                acc.empty += s.empty_finals;
                acc.retries += s.retries;
                println!("[{id} {} {name}] {e}/{} errors, {ms} ms for {secs:.1} s, {} phrases: {}", v.name, r.len(), outcome.phrases, heard.trim());
            }
        }
        for (v, a) in variants.iter().zip(&acc) {
            let sum: u128 = a.final_ms.iter().sum();
            let mean = sum as f64 / a.final_ms.len().max(1) as f64;
            let max = a.final_ms.iter().copied().max().unwrap_or(0);
            println!(
                "RIG {id} {} | WER {:.2} % ({}/{}) | {:.0} ms per audio s | final pass mean {mean:.0} ms max {max} ms | {} phrases | {} empty finals | {} retries",
                v.name,
                100.0 * a.errors as f64 / a.total.max(1) as f64,
                a.errors,
                a.total,
                sum as f64 / a.audio.max(1e-9),
                a.phrases,
                a.empty,
                a.retries
            );
        }
    }
}

// ---------- Measuring rig: live session on the graphics card ----------
//
// Streams every clip in real time through the session pipeline (live preview on) with the engine on
// a real Vulkan worker, one session per clip, the worker kept between sessions the way the app's
// pool keeps it. The worker is the app's own build, named by WHISPER_RIG_WORKER_EXE.
//
//   WHISPER_RIG_WORKER_EXE=<app exe> WHISPER_RIG_MODEL_DIR=<models> WHISPER_RIG_CLIPS=<dir> WHISPER_EVAL_MODEL=turbo \
//     cargo test --lib whisper_gpu_live_rig -- --ignored --nocapture
//
// <dir> holds <name>.wav (48 kHz) and <name>.txt (the spoken text). Switches: WHISPER_EVAL_ONLY
// (names, | separated), WHISPER_EVAL_INTERIM=0 (no live preview), WHISPER_EVAL_LANG=auto,
// WHISPER_RIG_FRESH=1 (a new worker for every clip, no reuse).
#[cfg(feature = "whisper")]
#[test]
#[ignore = "needs a graphics card, model files, clips and the app build (WHISPER_RIG_*)"]
fn whisper_gpu_live_rig() {
    use crate::whisper_engine::{run_pipeline_with, LiveHooks, SessionConfig, TextSink};
    use std::sync::atomic::AtomicBool;
    use std::sync::{mpsc, Arc, Mutex};
    use std::time::{Duration, Instant};
    assert!(std::env::var_os("WHISPER_RIG_WORKER_EXE").is_some(), "set WHISPER_RIG_WORKER_EXE to the app build");
    let clips_dir = PathBuf::from(std::env::var_os("WHISPER_RIG_CLIPS").expect("set WHISPER_RIG_CLIPS"));
    let model_id = std::env::var("WHISPER_EVAL_MODEL").unwrap_or_else(|_| "turbo".into());
    let model = crate::whisper::whisper_model(&model_id).expect("catalog model");
    // The test process runs in a sandboxed app-data folder, which the worker inherits: the models
    // of the named folder are linked into it, so nothing is copied.
    let dir = crate::whisper::whisper_dir().expect("model folder");
    fs::create_dir_all(&dir).expect("sandbox model folder");
    let models = PathBuf::from(std::env::var_os("WHISPER_RIG_MODEL_DIR").expect("set WHISPER_RIG_MODEL_DIR to the folder with the model files"));
    for file in [model.asset.file, crate::whisper::WHISPER_VAD.file] {
        let to = dir.join(file);
        if !to.exists() {
            fs::hard_link(models.join(file), &to).or_else(|_| fs::copy(models.join(file), &to).map(|_| ())).expect("link model");
        }
    }
    let only = std::env::var("WHISPER_EVAL_ONLY").unwrap_or_default();
    let interim = std::env::var("WHISPER_EVAL_INTERIM").map_or(true, |v| v != "0");
    let auto = std::env::var("WHISPER_EVAL_LANG").is_ok_and(|v| v == "auto");
    let fresh = std::env::var("WHISPER_RIG_FRESH").is_ok_and(|v| v == "1");
    let mut clips: Vec<PathBuf> = fs::read_dir(&clips_dir)
        .expect("clips")
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|e| e == "wav") && (only.is_empty() || only.split('|').any(|o| p.to_string_lossy().contains(o))))
        .collect();
    clips.sort();
    let (mut errors, mut total) = (0usize, 0usize);
    for clip in &clips {
        if fresh {
            crate::whisper_gpu::rig_release();
        }
        let (rate, mono) = crate::whisper_audio::parse_wav(&fs::read(clip).expect("clip")).expect("wav");
        let audio = crate::whisper_audio::resample_to_16k(&mono, rate);
        let reference = fs::read_to_string(clip.with_extension("txt")).unwrap_or_default();
        let abort = Arc::new(AtomicBool::new(false));
        let (engine, adapter, reused, start_ms) = crate::whisper_gpu::rig_engine(model, &dir, abort.clone()).expect("worker");
        let t0 = Instant::now();
        let log: Arc<Mutex<Vec<String>>> = Arc::default();
        let finals: Arc<Mutex<Vec<String>>> = Arc::default();
        let previews: Arc<Mutex<u32>> = Arc::default();
        let (l1, f1, l2, p2) = (log.clone(), finals.clone(), log.clone(), previews.clone());
        let on_text: TextSink = Arc::new(move |t: String| {
            l1.lock().unwrap().push(format!("{:>6} ms FINAL   {t}", t0.elapsed().as_millis()));
            f1.lock().unwrap().push(t);
        });
        let on_partial: TextSink = Arc::new(move |t: String| {
            if !t.is_empty() {
                *p2.lock().unwrap() += 1;
            }
            l2.lock().unwrap().push(format!("{:>6} ms preview {t}", t0.elapsed().as_millis()));
        });
        let total_samples = audio.len();
        let mut fed = 0usize;
        let mut pull = move || -> Result<Vec<f32>, &'static str> {
            let due = ((t0.elapsed().as_secs_f64() * 16_000.0) as usize).min(total_samples);
            let out = audio[fed..due].to_vec();
            fed = due;
            Ok(out)
        };
        let (stop_tx, stop_rx) = mpsc::channel();
        let stop_ms = (total_samples as u64 * 1000) / 16_000 + 200;
        let stopper = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(stop_ms));
            let _ = stop_tx.send("manual");
            std::thread::sleep(Duration::from_secs(300));
        });
        let cfg = SessionConfig {
            lang: if auto { None } else { Some("de") },
            auto_stop_sec: 0,
            max_sec: 600,
            poll: Duration::from_millis(100),
            interim,
            phrase: crate::whisper_audio::PhraseLimits::DEFAULT,
        };
        let outcome = run_pipeline_with(&cfg, Box::new(engine), &mut pull, &stop_rx, &abort, on_text, LiveHooks { partial: Some(on_partial), ..Default::default() });
        drop(stopper);
        let heard = finals.lock().unwrap().join(" ");
        let e = edit_distance(&words(&reference), &words(&heard));
        errors += e;
        total += words(&reference).len();
        println!(
            "=== {} on {adapter}, worker {} (start {} ms): {} phrases, {} previews, {e}/{} word errors, done {} ms after the stop",
            clip.file_stem().unwrap().to_string_lossy(),
            if reused { "reused" } else { "new" },
            start_ms.as_millis(),
            outcome.phrases,
            previews.lock().unwrap(),
            words(&reference).len(),
            t0.elapsed().as_millis().saturating_sub(stop_ms as u128)
        );
        for line in log.lock().unwrap().iter() {
            println!("  {line}");
        }
    }
    crate::whisper_gpu::rig_release();
    println!("RIG {model_id} interim={interim} lang={} fresh={fresh} | WER {:.2} % ({errors}/{total})", if auto { "auto" } else { "de" }, 100.0 * errors as f64 / total.max(1) as f64);
}

// Prints what a final pass makes of short sounds after a first phrase, with that phrase as the
// context: a breath, a click or noise must not bring the end of the first phrase back. Without
// the echo check a large-v3 model wrote "der T-Rex war ihm nicht gewachsen" again over loud noise.
#[cfg(feature = "whisper")]
#[test]
#[ignore = "needs model files and clips on disk (WHISPER_EVAL_DIR)"]
fn whisper_context_echo_probe() {
    use std::sync::atomic::AtomicBool;
    use std::sync::Arc;
    let eval = PathBuf::from(std::env::var_os("WHISPER_EVAL_DIR").expect("WHISPER_EVAL_DIR"));
    let (dir, _env) = stage_models(&eval);
    let model_id = std::env::var("WHISPER_EVAL_MODEL").unwrap_or_else(|_| "turbo".into());
    let model = crate::whisper::whisper_model(&model_id).expect("catalog model");
    let load = |name: &str| {
        let (rate, mono) = crate::whisper_audio::parse_wav(&fs::read(eval.join("clips").join(name)).expect("clip")).expect("wav");
        crate::whisper_audio::resample_to_16k(&mono, rate)
    };
    let first = load("de_01.wav");
    let second = load("de_02.wav");
    let mut x: u32 = 0x1234_5678;
    let mut noise = |n: usize, amp: f32| -> Vec<f32> {
        (0..n)
            .map(|_| {
                x ^= x << 13;
                x ^= x >> 17;
                x ^= x << 5;
                amp * ((x as f32 / u32::MAX as f32) * 2.0 - 1.0)
            })
            .collect()
    };
    let probes: Vec<(&str, Vec<f32>)> = vec![
        ("tail 0.4 s of the first clip", first[first.len() - 6_400..].to_vec()),
        ("head 0.5 s of the second clip", second[..8_000].to_vec()),
        ("faint noise 1 s", noise(16_000, 0.01)),
        ("loud noise 0.5 s", noise(8_000, 0.08)),
        ("cut-off word 0.25 s", second[16_000..20_000].to_vec()),
        ("second clip whole", second.clone()),
    ];
    for (label, audio) in probes {
        let mut engine = crate::whisper_engine::real::build_engine(model, &dir, Arc::new(AtomicBool::new(false))).expect("engine");
        let primed = engine.transcribe(&first, Some("de")).expect("first");
        let out = engine.transcribe(&audio, Some("de")).expect("probe");
        println!("ECHO [{model_id}] {label}\n   context: {primed}\n   heard:   {out}");
    }
}

// Prints, for sounds without speech and for short and long real speech, what a final pass wrote,
// the engine's no-speech probability and mean token log probability, the voice filter's speech
// seconds and peak, and whether the noise check dropped the text. Noise is fed to a fresh engine
// and to one that just heard a phrase (its context); speech to a fresh one.
//
//   WHISPER_EVAL_DIR=<dir> cargo test --lib whisper_noise_probe -- --ignored --nocapture
//
// WHISPER_EVAL_MODELS picks the models (default turbo,small), WHISPER_EVAL_PROBE the parts
// (noise,speech), WHISPER_EVAL_GPU=1 runs the engine on the graphics card. <dir>/tts holds short
// spoken phrases (<name>.wav, <name>.txt; the name starts with the language), <dir>/clips the
// read speech. The word error rate of the speech is printed before and after the noise check.
#[cfg(feature = "whisper")]
#[test]
#[ignore = "needs model files and clips on disk (WHISPER_EVAL_DIR)"]
fn whisper_noise_probe() {
    let eval = PathBuf::from(std::env::var_os("WHISPER_EVAL_DIR").expect("WHISPER_EVAL_DIR"));
    let (dir, _env) = stage_models(&eval);
    let load = |path: &Path| {
        let (rate, mono) = crate::whisper_audio::parse_wav(&fs::read(path).expect("clip")).expect("wav");
        crate::whisper_audio::resample_to_16k(&mono, rate)
    };
    let mut x: u32 = 0x1234_5678;
    let mut white = move |n: usize| -> Vec<f32> {
        (0..n)
            .map(|_| {
                x ^= x << 13;
                x ^= x >> 17;
                x ^= x << 5;
                (x as f32 / u32::MAX as f32) * 2.0 - 1.0
            })
            .collect()
    };
    let rate = 16_000usize;
    // Noise shaped by a one-pole low-pass and an envelope over `secs`.
    let mut shaped = |secs: f32, amp: f32, smooth: f32, env: &dyn Fn(f32) -> f32| -> Vec<f32> {
        let n = (secs * rate as f32) as usize;
        let mut y = 0.0f32;
        white(n)
            .into_iter()
            .enumerate()
            .map(|(i, w)| {
                y += (w - y) * smooth;
                amp * y * env(i as f32 / n as f32)
            })
            .collect()
    };
    let pad = |mut v: Vec<f32>, before: f32, after: f32| -> Vec<f32> {
        let mut out = vec![0.0f32; (before * rate as f32) as usize];
        out.append(&mut v);
        out.extend(std::iter::repeat_n(0.0, (after * rate as f32) as usize));
        out
    };
    let burst = |t: f32, at: f32, len: f32| -> f32 {
        if t < at || t > at + len {
            0.0
        } else {
            let u = (t - at) / len;
            (u * 8.0).min(1.0) * (1.0 - u).powi(2)
        }
    };
    let first = load(&eval.join("clips").join("de_01.wav"));
    let mut noises: Vec<(String, Vec<f32>)> = vec![
        ("silence 1 s".into(), vec![0.0; rate]),
        ("dither 2 s".into(), shaped(2.0, 0.001, 1.0, &|_| 1.0)),
        ("faint hiss 1 s".into(), shaped(1.0, 0.01, 1.0, &|_| 1.0)),
        ("loud hiss 0.5 s".into(), shaped(0.5, 0.08, 1.0, &|_| 1.0)),
        ("cough".into(), pad(shaped(0.5, 0.5, 0.35, &|t| burst(t, 0.0, 0.45)), 0.3, 0.4)),
        ("double cough".into(), pad(shaped(0.9, 0.5, 0.35, &|t| burst(t, 0.0, 0.3) + burst(t, 0.45, 0.3)), 0.3, 0.4)),
        ("breath".into(), pad(shaped(0.9, 0.06, 0.08, &|t| (t * std::f32::consts::PI).sin()), 0.3, 0.3)),
        ("click".into(), pad({
            let mut v = vec![0.0f32; rate / 2];
            for (k, s) in v.iter_mut().take(80).enumerate() {
                *s = 0.6 * (-(k as f32) / 12.0).exp() * if k % 2 == 0 { 1.0 } else { -1.0 };
            }
            v
        }, 0.3, 0.3)),
        ("keyboard".into(), {
            let mut v = vec![0.0f32; rate * 3 / 2];
            for start in [2_000usize, 5_500, 8_100, 12_300, 16_900, 20_400] {
                for k in 0..60 {
                    v[start + k] = 0.3 * (-(k as f32) / 10.0).exp() * if k % 3 == 0 { 1.0 } else { -0.7 };
                }
            }
            v
        }),
        ("hum 1.5 s".into(), (0..rate * 3 / 2).map(|i| {
            let t = i as f32 / rate as f32;
            0.02 * (2.0 * std::f32::consts::PI * 50.0 * t).sin() + 0.01 * (2.0 * std::f32::consts::PI * 150.0 * t).sin()
        }).collect()),
    ];
    // The quietest second of a few recordings: real room tone of the read speech.
    for name in ["de_05", "de_17", "de_29"] {
        let clip = load(&eval.join("clips").join(format!("{name}.wav")));
        let win = rate;
        if clip.len() > win {
            let at = (0..clip.len() - win).step_by(rate / 10).min_by(|a, b| {
                let e = |i: &usize| clip[*i..*i + win].iter().map(|s| s * s).sum::<f32>();
                e(a).total_cmp(&e(b))
            }).unwrap_or(0);
            noises.push((format!("room tone of {name}"), clip[at..at + win].to_vec()));
            noises.push((format!("room tone of {name} x8"), clip[at..at + win].iter().map(|s| s * 8.0).collect()));
        }
    }
    let mut speech: Vec<(String, &'static str, Vec<f32>, String)> = Vec::new();
    let tts = eval.join("tts");
    if let Ok(entries) = fs::read_dir(&tts) {
        let mut paths: Vec<PathBuf> = entries.flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|e| e == "wav")).collect();
        paths.sort();
        for p in paths {
            let name = p.file_stem().unwrap().to_string_lossy().to_string();
            let lang: &'static str = if name.starts_with("de") { "de" } else { "en" };
            let text = fs::read_to_string(p.with_extension("txt")).unwrap_or_default().trim_start_matches('\u{feff}').to_string();
            let audio = load(&p);
            speech.push((format!("{name} quiet"), lang, audio.iter().map(|s| s * 0.08).collect(), text.clone()));
            speech.push((format!("{name} over hiss"), lang, with_hiss(&audio), text.clone()));
            speech.push((name, lang, audio, text));
        }
    }
    let mut clips: Vec<PathBuf> = fs::read_dir(eval.join("clips")).expect("clips").flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|e| e == "wav")).collect();
    clips.sort();
    for p in clips {
        let text = fs::read_to_string(p.with_extension("txt")).unwrap_or_default();
        speech.push((p.file_stem().unwrap().to_string_lossy().to_string(), "de", load(&p), text));
    }
    let show = |label: &str, t: &crate::whisper_engine::real::WhisperTranscriber, out: &str| {
        let Some(last) = t.last_pass() else {
            println!("  {label:<32} | (nothing)");
            return;
        };
        let s = last.signals;
        let (vs, vp) = s.voiced.map_or((-1.0, -1.0), |v| (v.secs, v.peak));
        println!(
            "  {label:<32} | nsp {:.3} lp {:+.3} voiced {vs:.2} s peak {vp:.3} | {} | raw {:?} -> {:?}",
            s.no_speech,
            s.avg_logprob,
            if last.dropped { "DROP" } else { "keep" },
            last.raw.trim(),
            out.trim()
        );
    };
    let raw_of = |t: &crate::whisper_engine::real::WhisperTranscriber| t.last_pass().map_or(String::new(), |l| crate::whisper_audio::clean_text(&l.raw));
    let sections = std::env::var("WHISPER_EVAL_PROBE").unwrap_or_else(|_| "noise,speech".into());
    let gpu = std::env::var("WHISPER_EVAL_GPU").is_ok_and(|v| v == "1");
    let models = std::env::var("WHISPER_EVAL_MODELS").unwrap_or_else(|_| "turbo,small".into());
    for id in models.split(',').map(str::trim).filter(|m| !m.is_empty()) {
        let model = crate::whisper::whisper_model(id).expect("catalog model");
        let tuning = crate::whisper_engine::production_tuning(id);
        if sections.contains("noise") {
            println!("NOISE [{id}]");
            let (mut invented, mut left) = (0u32, 0u32);
            for (label, audio) in &noises {
                for primed in [false, true] {
                    let mut t = crate::whisper_engine::real::rig_transcriber(model, &dir, tuning, gpu).expect("engine");
                    if primed {
                        t.run(&first, Some("de"), None).expect("first");
                    }
                    let t0 = std::time::Instant::now();
                    let out = t.run(audio, Some("de"), None).expect("probe");
                    invented += u32::from(!raw_of(&t).is_empty());
                    left += u32::from(!crate::whisper_audio::clean_text(&out).is_empty());
                    show(&format!("{label}{} {} ms", if primed { " after phrase" } else { "" }, t0.elapsed().as_millis()), &t, &out);
                }
            }
            println!("NOISE [{id}] {} probes: text before the check {invented}, after {left}", noises.len() * 2);
        }
        if sections.contains("speech") {
            println!("SPEECH [{id}]");
            let (mut before, mut after, mut total, mut dropped) = (0usize, 0usize, 0usize, 0u32);
            for (label, lang, audio, text) in &speech {
                let mut t = crate::whisper_engine::real::rig_transcriber(model, &dir, tuning, gpu).expect("engine");
                let out = t.run(audio, Some(lang), None).expect("speech");
                let reference = words(text);
                let b = edit_distance(&reference, &words(&raw_of(&t)));
                let a = edit_distance(&reference, &words(&crate::whisper_audio::clean_text(&out)));
                before += b;
                after += a;
                total += reference.len();
                dropped += u32::from(t.last_pass().is_some_and(|l| l.dropped));
                show(&format!("{label} ({a} err)"), &t, &out);
            }
            println!(
                "SPEECH [{id}] WER before the check {:.2} % ({before}/{total}), after {:.2} % ({after}/{total}), {dropped} dropped",
                100.0 * before as f64 / total.max(1) as f64,
                100.0 * after as f64 / total.max(1) as f64
            );
        }
    }
}
