// Local dictation session: the loop that turns the microphone into phrases and the phrases into
// `voice-text` events, the cache that keeps the speech model in memory for a while after a session,
// and the engine that wraps whisper.cpp. Everything except the engine itself runs in unit tests
// with a fake one.
#[cfg_attr(not(feature = "whisper"), allow(unused_imports))]
use super::*;
use crate::whisper::FileStamp;
use crate::whisper_audio::*;
use crate::whisper_progress::{wait_for_load, LoadWait};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::time::{Duration, Instant};

use crate::whisper_keep::KeepClock;
// How often the session loop looks at the microphone queue and the stop channel. The capture
// queue holds 2 s, so this stays far below that.
pub(crate) const SESSION_POLL: Duration = Duration::from_millis(100);

// ---------- Model cache ----------

struct CacheEntry<T> {
    id: String,
    // The model file as it was when it was loaded.
    stamp: Option<FileStamp>,
    model: Arc<T>,
    // None while a session uses the model; the moment the last one ended otherwise.
    idle_since: Option<Instant>,
}

struct CacheState<T> {
    entry: Option<CacheEntry<T>>,
    // A release timer is already waiting, so no second one is started.
    sweeper: bool,
}

pub(crate) enum Sweep {
    // Nothing left to watch: the model is gone (or was never there).
    Done,
    // Look again after this long.
    Wait(Duration),
}

// One loaded model, shared by consecutive sessions. Generic so the timing rules are tested with a
// stand-in instead of a real model file.
pub(crate) struct ModelCache<T> {
    inner: Mutex<CacheState<T>>,
}

impl<T> ModelCache<T> {
    pub(crate) const fn new() -> Self {
        Self { inner: Mutex::new(CacheState { entry: None, sweeper: false }) }
    }

    fn state(&self) -> std::sync::MutexGuard<'_, CacheState<T>> {
        self.inner.lock().unwrap_or_else(|e| e.into_inner())
    }

    // The loaded model with this id and file stamp (marking it in use), or the one `load` builds.
    // A different model that is loaded, or an older content of the file, is freed first, so two are
    // never in memory at once.
    pub(crate) fn acquire(&self, id: &str, stamp: Option<FileStamp>, load: impl FnOnce() -> Result<T, String>) -> Result<Arc<T>, String> {
        let mut s = self.state();
        if let Some(e) = s.entry.as_mut() {
            if e.id == id && e.stamp == stamp {
                e.idle_since = None;
                return Ok(e.model.clone());
            }
        }
        s.entry = None;
        let model = Arc::new(load()?);
        s.entry = Some(CacheEntry { id: id.to_string(), stamp, model: model.clone(), idle_since: None });
        Ok(model)
    }

    // The session is over. True when the caller has to start the release timer.
    pub(crate) fn release(&self, now: Instant) -> bool {
        self.release_unless(now, || false)
    }

    // The same, but the model is left alone when `in_use` says a session holds it. Asked under the
    // cache's own lock, so a session that starts while this call still waits for it counts.
    pub(crate) fn release_unless(&self, now: Instant, in_use: impl FnOnce() -> bool) -> bool {
        let mut s = self.state();
        if in_use() {
            return false;
        }
        if let Some(e) = s.entry.as_mut() {
            e.idle_since = Some(now);
        }
        if s.entry.is_some() && !s.sweeper {
            s.sweeper = true;
            return true;
        }
        false
    }

    // The release timer's check: frees the model once it has been idle for `keep`.
    pub(crate) fn sweep(&self, now: Instant, keep: Duration) -> Sweep {
        let mut s = self.state();
        let Some(e) = s.entry.as_ref() else {
            s.sweeper = false;
            return Sweep::Done;
        };
        match e.idle_since {
            None => Sweep::Wait(keep),
            Some(since) => {
                let idle = now.saturating_duration_since(since);
                if model_expired(idle, keep) {
                    s.entry = None;
                    s.sweeper = false;
                    Sweep::Done
                } else {
                    Sweep::Wait(keep - idle)
                }
            }
        }
    }

    // Frees the model with this id, when it is the loaded one: its file goes or is no longer
    // listed. A session that still holds it keeps it until it ends.
    pub(crate) fn forget(&self, id: &str) {
        let mut s = self.state();
        if s.entry.as_ref().is_some_and(|e| e.id == id) {
            s.entry = None;
        }
    }

    // The model goes now. A release timer that is waiting stays the only one: it ends itself
    // when it finds nothing, or watches whatever was loaded since.
    pub(crate) fn clear(&self) {
        self.state().entry = None;
    }

    // The release timer could not be started: the model goes, and the next release may try again.
    fn without_timer(&self) {
        let mut s = self.state();
        s.entry = None;
        s.sweeper = false;
    }

    #[cfg(test)]
    pub(crate) fn is_loaded(&self) -> bool {
        self.state().entry.is_some()
    }
}

// Starts the timer that frees the model once it has been idle for the clock's keep time; a changed
// keep time wakes the timer. A refused thread frees the model at once instead of leaving one
// nothing would ever release.
pub(crate) fn spawn_sweeper<T: Send + Sync + 'static>(cache: &'static ModelCache<T>, clock: &'static KeepClock) {
    let spawned = std::thread::Builder::new().name("whisper-release".into()).spawn(move || {
        let mut seen = clock.generation();
        let mut wait = clock.keep();
        loop {
            clock.nap(wait, seen);
            seen = clock.generation();
            match cache.sweep(Instant::now(), clock.keep()) {
                Sweep::Done => break,
                Sweep::Wait(d) => wait = d,
            }
        }
    });
    if spawned.is_err() {
        cache.without_timer();
    }
}

// What a loader does with what it built once the session may have given up on it: an engine
// nobody will use goes, and `release` marks its model idle so the keep time can free it.
#[cfg_attr(not(feature = "whisper"), allow(dead_code))]
pub(crate) fn settle_load<T>(abort: &AtomicBool, built: Result<T, String>, release: impl FnOnce()) -> Result<T, String> {
    if !abort.load(Ordering::SeqCst) {
        return built;
    }
    drop(built);
    release();
    Err(crate::whisper::VOICE_ERR_LOAD.to_string())
}

// What follows a model load that failed: the microphone closes first, so whatever `work` takes
// is not recorded and does not keep the device open.
#[cfg_attr(not(feature = "whisper"), allow(dead_code))]
pub(crate) fn after_closing<T>(mic_stop: &AtomicBool, work: impl FnOnce() -> T) -> T {
    mic_stop.store(true, Ordering::SeqCst);
    work()
}

// The last two steps of a session: giving the model back and telling the window it is over.
// `late`: a load given up on may still hold the cache, and the release waits for it. The window
// hears of the end first then; the release still follows, or the model that arrives later would
// never be marked idle.
#[cfg_attr(not(feature = "whisper"), allow(dead_code))]
pub(crate) fn end_session(late: bool, release: impl FnOnce(), report: impl FnOnce()) {
    if late {
        report();
        release();
    } else {
        release();
        report();
    }
}

// ---------- Active model marker ----------

// Holds the "this model is in use" marker for as long as it lives, so a delete cannot take the
// file out from under a session or a file transcription, whichever way that ends.
pub(crate) struct ActiveModelGuard<'a> {
    slot: &'a Mutex<Option<String>>,
}

impl<'a> ActiveModelGuard<'a> {
    pub(crate) fn set(slot: &'a Mutex<Option<String>>, id: &str) -> Self {
        *slot.lock().unwrap_or_else(|e| e.into_inner()) = Some(id.to_string());
        Self { slot }
    }
}

impl Drop for ActiveModelGuard<'_> {
    fn drop(&mut self) {
        *self.slot.lock().unwrap_or_else(|e| e.into_inner()) = None;
    }
}

// ---------- Listening while the model loads ----------

// What the microphone delivered while the model loaded, and the stop that arrived meanwhile.
pub(crate) struct EarlyAudio {
    samples: Vec<f32>,
    // The resampler's unfinished tail, taken over by the live source.
    carry: Vec<i16>,
    // "manual" or "shutdown".
    pub(crate) stopped: Option<&'static str>,
}

// Waits for the loader's answer and collects the microphone's audio meanwhile, as its queue
// holds only about two seconds. A stop ends the capture at once: what arrived before it is kept
// for the recognition after the load, nothing later is taken. A shutdown, or a sender that went
// away, drops that audio too. The wait itself goes on either way, so a loaded model is handed
// over and released as usual.
pub(crate) fn load_while_listening<T>(
    answers: &mpsc::Receiver<T>,
    poll: Duration,
    deadline: Instant,
    stop_rx: &mpsc::Receiver<&'static str>,
    queue: &AudioQueueShared,
    cap_stop: &AtomicBool,
    tick: &mut dyn FnMut(),
) -> (LoadWait<T>, EarlyAudio) {
    let mut early = EarlyAudio { samples: Vec::new(), carry: Vec::new(), stopped: None };
    let mut listen = || {
        let heard = match stop_rx.try_recv() {
            Ok(reason) => Some(reason),
            Err(mpsc::TryRecvError::Disconnected) => Some("shutdown"),
            Err(mpsc::TryRecvError::Empty) => None,
        };
        if early.stopped.is_none() {
            early.samples.extend(mono16k_from_capture(&queue.drain_available(usize::MAX), &mut early.carry));
            if heard.is_some() {
                cap_stop.store(true, Ordering::SeqCst);
                early.stopped = heard;
            }
        }
        if heard == Some("shutdown") {
            early.stopped = heard;
            early.samples.clear();
        }
    };
    let wait = wait_for_load(answers, poll, deadline, &mut || {
        tick();
        listen();
    });
    // A stop that came with the answer ends the capture too.
    listen();
    (wait, early)
}

impl EarlyAudio {
    // The session's audio source: first what was collected during the load, then the microphone.
    // After a stop during the load the microphone's queue is left alone.
    pub(crate) fn source(self, queue: Arc<AudioQueueShared>) -> impl FnMut() -> Result<Vec<f32>, &'static str> {
        let EarlyAudio { mut samples, mut carry, stopped } = self;
        move || {
            if stopped.is_some() {
                return Ok(std::mem::take(&mut samples));
            }
            let pcm = queue.drain_available(usize::MAX);
            if pcm.is_empty() && samples.is_empty() && queue.is_lost() {
                return Err("voice-mic");
            }
            let mut out = std::mem::take(&mut samples);
            out.extend(mono16k_from_capture(&pcm, &mut carry));
            Ok(out)
        }
    }
}

// ---------- Session loop ----------

pub(crate) struct SessionConfig {
    // The engine's language code; None lets it detect the language.
    pub(crate) lang: Option<&'static str>,
    // 0 = off; otherwise the pause without speech that ends the session.
    pub(crate) auto_stop_sec: u32,
    pub(crate) max_sec: u32,
    pub(crate) poll: Duration,
    // Live preview of the phrase being spoken (the voiceInterim setting).
    pub(crate) interim: bool,
    // The pause and the length that cut the stream into phrases.
    pub(crate) phrase: PhraseLimits,
}

// ---------- Per-pass engine settings ----------

// Settings of the engine's own voice-activity filter.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct VadSettings {
    pub(crate) threshold: f32,
    pub(crate) min_silence_ms: i32,
    pub(crate) speech_pad_ms: i32,
}

impl VadSettings {
    // What the engine uses when nothing is set.
    pub(crate) const ENGINE_DEFAULT: Self = Self { threshold: 0.5, min_silence_ms: 100, speech_pad_ms: 30 };
    // Gentler: only a long pause counts as silence and every kept stretch gets generous padding.
    #[cfg(test)]
    pub(crate) const TUNED: Self = Self { threshold: 0.4, min_silence_ms: 500, speech_pad_ms: 300 };
}

// The voice filter on a final pass.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum FinalVad {
    #[cfg(test)]
    Off,
    EngineDefault,
    #[cfg(test)]
    Tuned,
}

// How much of the engine's 30 s window a final pass looks at.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Window {
    // Fitted to the phrase (see fitted_audio_ctx).
    Fitted,
    // The window the model was trained on.
    Full,
}

// The recognition choices that differ between a final pass and a preview, kept apart from the
// engine so the choice is a plain value the tests pin and the measuring rig switches.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Tuning {
    pub(crate) vad: FinalVad,
    pub(crate) window: Window,
    // Beam width of the final pass; None decodes greedily.
    pub(crate) beam: Option<i32>,
    // Whether the text recognized so far in the session is handed to the next final pass.
    pub(crate) context: bool,
}

impl Tuning {
    // What the app used before the recognition quality work; the rig's baseline.
    pub(crate) const LEGACY: Self = Self { vad: FinalVad::EngineDefault, window: Window::Fitted, beam: None, context: false };
    // What the app runs a model with, apart from the window (see production_tuning).
    pub(crate) const PRODUCTION: Self = Self::LEGACY;
}

// The settings a final pass runs a model with. The engine's window is 30 s, what the models were
// trained on; shrinking it to the phrase makes turbo fall into loops ("Die. Die. Die.", a sentence
// said three times: 49.8 % of the words wrong against 5.7 % with the full window on the measuring
// rig), so every large-v3 family model (turbo included) always gets the full one. The small model gains less from it (12.5 % against
// 10.8 %) for 2.6 times the final-pass time, so it keeps the fitted window. A beam of 5 lowers
// turbo's error a little more (5.4 % against 5.7 %) at the same mean final-pass time; for the small
// model it changed nothing and cost time, so only the large-v3 family gets it. Handing the previous text on as the
// start of the next phrase lowers turbo's error again (4.8 % against 5.1 %) and leaves the small model's
// as it was or worse (13.3 % against 12.9 %), so again only the large-v3 family gets it.
pub(crate) fn production_tuning(model_id: &str) -> Tuning {
    if whisper_model(model_id).is_some_and(|m| m.large_v3) {
        Tuning { window: Window::Full, beam: Some(5), context: true, ..Tuning::PRODUCTION }
    } else {
        Tuning::PRODUCTION
    }
}

// What one engine pass is run with.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct PassParams {
    pub(crate) beam: Option<i32>,
    pub(crate) vad: Option<VadSettings>,
    pub(crate) full_window: bool,
    pub(crate) use_context: bool,
    pub(crate) single_segment: bool,
    // Stops a segment after this many tokens: a trial pass only has to run the decoder, not finish.
    pub(crate) max_tokens: Option<i32>,
    // Keeps the decoder from starting the whole pass again at a higher temperature when the first
    // try looks bad; noise always looks bad, and a retry is the same work twice.
    pub(crate) no_retry: bool,
}

// A preview is quick and throwaway (greedy, one segment, no filter, no context); it takes the
// window of the tuning, because a fitted one makes a large-v3 model loop in the text shown while
// speaking (see production_tuning). A final pass follows the tuning.
pub(crate) fn pass_params(final_pass: bool, t: &Tuning) -> PassParams {
    if !final_pass {
        return PassParams { beam: None, vad: None, full_window: t.window == Window::Full, use_context: false, single_segment: true, max_tokens: None, no_retry: false };
    }
    PassParams {
        beam: t.beam,
        vad: match t.vad {
            #[cfg(test)]
            FinalVad::Off => None,
            FinalVad::EngineDefault => Some(VadSettings::ENGINE_DEFAULT),
            #[cfg(test)]
            FinalVad::Tuned => Some(VadSettings::TUNED),
        },
        full_window: t.window == Window::Full,
        use_context: t.context,
        single_segment: false,
        max_tokens: None,
        no_retry: false,
    }
}

// Tokens a trial pass decodes at most.
const WARMUP_MAX_TOKENS: i32 = 8;

// The trial passes that run once after a model is loaded on the graphics card: the same shape as
// a real pass, so the graphics pipelines are built before the first phrase, but without the voice
// filter (which would skip the noise and with it the work) and without context. Their text is
// thrown away. They stop after a few tokens and never retry, so the time the worker needs to report
// ready stays short on a large model.
pub(crate) fn warmup_pass(final_pass: bool, t: &Tuning) -> PassParams {
    PassParams { vad: None, use_context: false, max_tokens: Some(WARMUP_MAX_TOKENS), no_retry: true, ..pass_params(final_pass, t) }
}

// About a second of faint noise, deterministic: long enough for a real pass, quiet enough to
// decode to nothing.
pub(crate) fn warmup_samples() -> Vec<f32> {
    let mut seed = 0x2545_f491_u32;
    (0..16_800)
        .map(|_| {
            seed ^= seed << 13;
            seed ^= seed >> 17;
            seed ^= seed << 5;
            (seed as f32 / u32::MAX as f32 - 0.5) * 0.02
        })
        .collect()
}

// How much of the session's earlier text goes into the next final pass: about 200 tokens.
const CONTEXT_MAX_CHARS: usize = 600;

// The end of `history`, at most CONTEXT_MAX_CHARS long, starting at a word.
pub(crate) fn context_tail(history: &str) -> &str {
    let h = history.trim();
    if h.chars().count() <= CONTEXT_MAX_CHARS {
        return h;
    }
    let cut = h.char_indices().rev().nth(CONTEXT_MAX_CHARS - 1).map_or(0, |(i, _)| i);
    let tail = &h[cut..];
    // A cut inside a word drops that partial word.
    if h[..cut].ends_with(char::is_whitespace) {
        return tail;
    }
    match tail.find(char::is_whitespace) {
        Some(i) => tail[i..].trim_start(),
        None => tail,
    }
}

// The words of `text` as compared between phrases: lower case, without punctuation or hyphens.
fn compared_words(text: &str) -> Vec<String> {
    text.split_whitespace()
        .map(|w| w.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).filter(|c| *c != '\u{307}').collect::<String>())
        .filter(|w| !w.is_empty())
        .collect()
}

// How many words a phrase must share with the end of the session's earlier text before the
// final pass is checked without that text; a shorter phrase counts when all of it is shared.
const ECHO_MIN_WORDS: usize = 2;

// Whether `heard` starts or ends with the end of the session's earlier text. A final pass that
// is given that text as context can write it out again over a cough, a click or a breath after
// a phrase, so the phrase appears twice in the field.
pub(crate) fn repeats_context(history: &str, heard: &str) -> bool {
    let past = compared_words(context_tail(history));
    let now = compared_words(heard);
    if past.is_empty() || now.is_empty() {
        return false;
    }
    let need = now.len().min(ECHO_MIN_WORDS);
    let shared_end = past.iter().rev().zip(now.iter().rev()).take_while(|(a, b)| a == b).count();
    shared_end >= need || (need..=now.len().min(past.len())).any(|k| now[..k] == past[past.len() - k..])
}

// The text of a final pass given the session's earlier text as context. When it repeats the end
// of that text, the same audio is decoded again without it (`again`) and that result is kept:
// words the user really said twice come out of the second pass too, an echo does not. A second
// pass that fails costs nothing: what the first one heard stays.
pub(crate) fn without_context_echo(history: &str, heard: String, again: impl FnOnce() -> Result<String, String>) -> String {
    if repeats_context(history, &clean_text(&heard)) {
        again().unwrap_or(heard)
    } else {
        heard
    }
}

pub(crate) struct SessionOutcome {
    // manual | silence | max | error | shutdown, the same words the window already knows.
    pub(crate) reason: &'static str,
    // How many phrases produced text.
    pub(crate) phrases: u32,
    // The code the window gets; a RAM shortage carries the GB needed ("voice-whisper-ram:6").
    pub(crate) error: Option<String>,
}

// A preview needs this much speech before the first pass, and this much more for each later one.
const INTERIM_FIRST_SAMPLES: usize = WHISPER_RATE as usize;
const INTERIM_STEP_SAMPLES: usize = WHISPER_RATE as usize * 7 / 10;

// What the worker is handed: a finished phrase, or a snapshot of the phrase still being spoken
// with the flag that makes it worthless once that phrase is finished.
enum Job {
    // The flag marks the phrase a stop cut off: its audio ends mid-word, so the engine's voice
    // filter may take it for no speech at all.
    Final(Vec<f32>, bool),
    Preview(Vec<f32>, Arc<AtomicBool>),
}

pub(crate) type TextSink = Arc<dyn Fn(String) + Send + Sync>;

// What a live session reports besides the final text: the preview of the phrase being spoken,
// the moment the microphone first delivers audio, the moment listening ends (with its
// reason), before the queued phrases are written out, and every phrase handed over to be
// recognized (the window shows that the text is on its way).
#[derive(Default)]
pub(crate) struct LiveHooks {
    pub(crate) partial: Option<TextSink>,
    pub(crate) listening_started: Option<Box<dyn Fn() + Send>>,
    pub(crate) listening_ended: Option<Box<dyn Fn(&'static str) + Send>>,
    pub(crate) phrase_end: Option<Box<dyn Fn() + Send>>,
    // The stop that already arrived while the model loaded: the listening is over before the
    // loop starts.
    pub(crate) stopped: Option<&'static str>,
}

// The session without a live preview; see run_pipeline_with.
#[cfg(test)]
pub(crate) fn run_pipeline(
    cfg: &SessionConfig,
    engine: Box<dyn Transcribe + Send>,
    pull: &mut dyn FnMut() -> Result<Vec<f32>, &'static str>,
    stop_rx: &mpsc::Receiver<&'static str>,
    abort: &Arc<AtomicBool>,
    on_text: TextSink,
) -> SessionOutcome {
    run_pipeline_with(cfg, engine, pull, stop_rx, abort, on_text, LiveHooks::default())
}

// The session proper. `pull` hands over the 16 kHz mono samples that arrived since its last
// call (Err = the microphone is gone); `engine` runs on a worker thread so listening goes on
// while a phrase is transcribed; `on_text` gets every non-empty result in order.
//
// With `on_partial` and `cfg.interim`, the phrase still being spoken is transcribed whenever the
// worker has nothing else to do, and the result goes to `on_partial` as text the next result
// replaces. A finished phrase always comes first: a preview is only started while nothing is
// queued, and a running one is cancelled as soon as a phrase is finished. An empty `on_partial`
// clears a preview whose phrase turned out to hold no text.
//
// A manual stop, the pause limit and the time limit end the listening but let the phrase in
// progress and the ones still queued come out. A shutdown, or a sender that went away,
// abandons them and sets `abort`, which the engine watches so even a long phrase ends quickly.
pub(crate) fn run_pipeline_with(
    cfg: &SessionConfig,
    mut engine: Box<dyn Transcribe + Send>,
    pull: &mut dyn FnMut() -> Result<Vec<f32>, &'static str>,
    stop_rx: &mpsc::Receiver<&'static str>,
    abort: &Arc<AtomicBool>,
    on_text: TextSink,
    hooks: LiveHooks,
) -> SessionOutcome {
    let on_partial = hooks.partial;
    let (job_tx, job_rx) = mpsc::channel::<Job>();
    let (err_tx, err_rx) = mpsc::channel::<&'static str>();
    let heard = Arc::new(AtomicU32::new(0));
    // Jobs handed over and not yet done: a preview starts only when this is 0.
    let pending = Arc::new(AtomicU32::new(0));
    let (w_abort, w_heard, w_pending, lang) = (abort.clone(), heard.clone(), pending.clone(), cfg.lang);
    let w_partial = on_partial.clone();
    let spawned = std::thread::Builder::new().name("whisper-worker".into()).spawn(move || {
        // Whether the window shows a preview that the next final result has to replace.
        let mut preview_shown = false;
        for job in job_rx {
            if w_abort.load(Ordering::SeqCst) {
                break;
            }
            match job {
                Job::Preview(samples, cancel) => {
                    if !cancel.load(Ordering::SeqCst) {
                        // A preview that fails or is cut short is simply not shown.
                        if let Ok(raw) = engine.transcribe_cancellable(&samples, lang, &cancel) {
                            let text = clean_text(&raw);
                            if !text.is_empty() && !cancel.load(Ordering::SeqCst) && !w_abort.load(Ordering::SeqCst) {
                                if let Some(p) = &w_partial {
                                    preview_shown = true;
                                    p(text);
                                }
                            }
                        }
                    }
                }
                Job::Final(phrase, cut_by_stop) => match engine.transcribe(&phrase, lang) {
                    Ok(raw) => {
                        let mut text = clean_text(&raw);
                        // The person saw words for this phrase, or the stop cut it off while it
                        // was spoken, so an empty final pass is the engine's mistake (its voice
                        // filter can drop a short or cut-off sentence whole): one more pass the
                        // way the preview read it, so the sentence is not lost.
                        if text.is_empty() && (preview_shown || cut_by_stop) && !w_abort.load(Ordering::SeqCst) {
                            let keep = Arc::new(AtomicBool::new(false));
                            if let Ok(again) = engine.transcribe_cancellable(&phrase, lang, &keep) {
                                text = clean_text(&again);
                            }
                        }
                        let aborted = w_abort.load(Ordering::SeqCst);
                        if !aborted && !text.is_empty() {
                            w_heard.fetch_add(1, Ordering::SeqCst);
                            on_text(text);
                        } else if !aborted {
                            // A phrase that came out empty ends with an empty partial: it clears
                            // a shown preview and tells the window nothing more is coming for it.
                            if let Some(p) = &w_partial {
                                p(String::new());
                            }
                        }
                        preview_shown = false;
                    }
                    Err(_) => {
                        let _ = err_tx.send("voice-failed");
                        break;
                    }
                },
            }
            w_pending.fetch_sub(1, Ordering::SeqCst);
        }
    });
    let Ok(worker) = spawned else {
        return SessionOutcome { reason: "error", phrases: 0, error: Some("voice-failed".to_string()) };
    };

    let previews = cfg.interim && on_partial.is_some();
    // The running preview's cancel flag, and how long its phrase was when it was taken.
    let mut preview_cancel: Option<Arc<AtomicBool>> = None;
    let mut preview_len = 0usize;
    let send_final = |phrase: Vec<f32>, cut_by_stop: bool, preview_cancel: &mut Option<Arc<AtomicBool>>| {
        if let Some(c) = preview_cancel.take() {
            c.store(true, Ordering::SeqCst);
        }
        pending.fetch_add(1, Ordering::SeqCst);
        // The end is reported before the worker gets the phrase: its first output (the empty
        // preview of a phrase without text) must never overtake the hook on a fast worker.
        if let Some(end) = &hooks.phrase_end {
            end();
        }
        let _ = job_tx.send(Job::Final(phrase, cut_by_stop));
    };

    let started = Instant::now();
    let mut idle_since = started;
    let mut segmenter = Segmenter::with_limits(cfg.phrase);
    let mut loop_error: Option<&'static str> = None;
    let mut heard_mic = false;
    let reason: &'static str = loop {
        if let Some(r) = hooks.stopped {
            break r;
        }
        match stop_rx.recv_timeout(cfg.poll) {
            Ok(r) => break r,
            Err(mpsc::RecvTimeoutError::Disconnected) => break "shutdown",
            Err(mpsc::RecvTimeoutError::Timeout) => {}
        }
        match err_rx.try_recv() {
            // The worker reported its failure (read again after the wait below), or it died
            // without a word: only a panic ends it while the job channel is still open here.
            Ok(_) | Err(mpsc::TryRecvError::Disconnected) => break "error",
            Err(mpsc::TryRecvError::Empty) => {}
        }
        match pull() {
            Ok(samples) => {
                // The microphone is open once audio arrives; until then a pull returns nothing.
                if !heard_mic && !samples.is_empty() {
                    heard_mic = true;
                    if let Some(started) = &hooks.listening_started {
                        started();
                    }
                }
                for phrase in segmenter.push(&samples) {
                    send_final(phrase, false, &mut preview_cancel);
                    preview_len = 0;
                }
                if segmenter.speaking() {
                    idle_since = Instant::now();
                }
            }
            Err(key) => {
                loop_error = Some(key);
                break "error";
            }
        }
        if previews && pending.load(Ordering::SeqCst) == 0 {
            match segmenter.in_progress() {
                Some(cur) if cur.len() >= INTERIM_FIRST_SAMPLES && cur.len() >= preview_len + INTERIM_STEP_SAMPLES => {
                    let cancel = Arc::new(AtomicBool::new(false));
                    preview_cancel = Some(cancel.clone());
                    preview_len = cur.len();
                    pending.fetch_add(1, Ordering::SeqCst);
                    let _ = job_tx.send(Job::Preview(cur.to_vec(), cancel));
                }
                Some(_) => {}
                None => preview_len = 0,
            }
        }
        if let Some(r) = crate::voice::should_stop(idle_since.elapsed(), started.elapsed(), cfg.auto_stop_sec, cfg.max_sec) {
            break r;
        }
    };
    // The end sound answers the start sound: a session that never heard the microphone (a quick
    // cancel, a device that delivers nothing) played no start sound and gets no end sound.
    if heard_mic {
        if let Some(ended) = &hooks.listening_ended {
            ended(reason);
        }
    }

    // A microphone that is pulled out ends the session with an error, yet what was already said is
    // still written out.
    if matches!(reason, "manual" | "silence" | "max") || loop_error.is_some() {
        // What arrived since the last poll belongs to the session too (a manual stop breaks the
        // loop before its pull), then the phrase in progress.
        if let Ok(samples) = pull() {
            for phrase in segmenter.push(&samples) {
                send_final(phrase, false, &mut preview_cancel);
            }
        }
        if let Some(last) = segmenter.flush() {
            send_final(last, true, &mut preview_cancel);
        }
        if let Some(c) = preview_cancel.take() {
            c.store(true, Ordering::SeqCst);
        }
    } else {
        abort.store(true, Ordering::SeqCst);
    }
    drop(job_tx);
    // Let the worker finish what is queued; a shutdown that arrives meanwhile cuts it short.
    let mut shutdown = reason == "shutdown";
    while !worker.is_finished() {
        match stop_rx.recv_timeout(cfg.poll) {
            Ok("shutdown") | Err(mpsc::RecvTimeoutError::Disconnected) => {
                shutdown = true;
                abort.store(true, Ordering::SeqCst);
                break;
            }
            _ => {}
        }
    }
    let worker_panicked = worker.join().is_err();
    let worker_failed = worker_panicked || err_rx.try_recv().is_ok() || (reason == "error" && loop_error.is_none());
    let (reason, error) = if let Some(key) = loop_error {
        ("error", Some(key.to_string()))
    } else if shutdown {
        // The engine failing to finish an aborted phrase is not an error.
        ("shutdown", None)
    } else if worker_failed {
        ("error", Some("voice-failed".to_string()))
    } else {
        (reason, None)
    };
    SessionOutcome { reason, phrases: heard.load(Ordering::SeqCst), error }
}

// The file path of the pipeline, used by the test hook and by the unit tests: a WAV through
// the same phrase splitting and engine as a live session.
#[cfg(any(test, debug_assertions))]
pub(crate) fn transcribe_wav_bytes(t: &mut dyn Transcribe, bytes: &[u8], lang: Option<&str>) -> Result<Vec<String>, String> {
    let (rate, mono) = parse_wav(bytes)?;
    transcribe_samples(t, &resample_to_16k(&mono, rate), lang)
}

// The tag `voice_start` reports back: the one the user chose, or the interface language when
// the choice is "auto" (the engine detects the spoken language, but text commands need one).
pub(crate) fn resolved_lang_tag(setting: &str, ui_lang: &str) -> String {
    let s = setting.trim();
    if s.is_empty() || s.eq_ignore_ascii_case("auto") {
        ui_lang.to_string()
    } else {
        s.to_string()
    }
}

// The language the engine is told to recognize: the dictation language when one is set, else the
// interface language when the engine knows it, and only as the last resort None (the engine
// detects the language itself, per phrase, which short or accented phrases get wrong).
pub(crate) fn session_lang(setting: &str, ui_lang: &str) -> Option<&'static str> {
    crate::whisper_audio::whisper_lang(setting).or_else(|| crate::whisper_audio::whisper_lang(ui_lang))
}

// What the session thread is told at start.
#[cfg(feature = "whisper")]
pub(crate) struct SessionArgs {
    pub(crate) app: AppHandle,
    pub(crate) id: u64,
    pub(crate) token: u64,
    pub(crate) model: &'static WhisperModel,
    pub(crate) use_gpu: crate::whisper_gpu::GpuChoice,
    // settings_epoch() from before `model` and `use_gpu` were read.
    pub(crate) epoch: u64,
    pub(crate) mic_id: String,
    pub(crate) mic_name: Option<String>,
    pub(crate) lang_tag: String,
    pub(crate) cfg: SessionConfig,
    pub(crate) ended: Arc<AtomicBool>,
    pub(crate) stop_rx: mpsc::Receiver<&'static str>,
}

// ---------- The whisper.cpp engine ----------

#[cfg(feature = "whisper")]
pub(crate) mod real {
    use super::*;
    use crate::whisper_noise::{voiced_from_probs, PassSignals, Voiced};
    use whisper_rs::{FullParams, SamplingStrategy, WhisperContext, WhisperContextParameters, WhisperState, WhisperVadContext, WhisperVadContextParams, WhisperVadParams};
    use windows::Win32::Media::Audio::eCapture;
    use crate::whisper_progress::{LoadReporter, VoiceLoadingEvent, LOAD_CAP};

    static CACHE: ModelCache<WhisperContext> = ModelCache::new();

    // The engine wants at least a second of audio; a short phrase is padded with silence.
    const MIN_SAMPLES: usize = 16_800;

    pub(crate) struct WhisperTranscriber {
        state: WhisperState,
        threads: i32,
        vad: Option<String>,
        abort: Arc<AtomicBool>,
        tuning: Tuning,
        // The text of this session's final passes so far, the context of the next one.
        history: String,
        // The model's end-of-text token: every token id from here on is a marker, not text.
        eot: i32,
        // The voice filter run on its own over each phrase that produced text; None without its file.
        speech: Option<WhisperVadContext>,
        // What the last pass heard and how it was judged, for the measuring rig.
        #[cfg(test)]
        last: Option<LastPass>,
    }

    // The raw text of a pass, its signals and whether it was dropped as noise.
    #[cfg(test)]
    #[derive(Clone, Debug)]
    pub(crate) struct LastPass {
        pub(crate) raw: String,
        pub(crate) signals: PassSignals,
        pub(crate) dropped: bool,
    }

    // The text of one engine pass and the engine's own view of it.
    struct Heard {
        text: String,
        no_speech: f32,
        avg_logprob: f32,
    }

    // Voice-activity detection from the given model file. The library panics when VAD is
    // switched on before its model path is set, so the path goes first.
    pub(crate) fn apply_vad(params: &mut FullParams, vad_model: &str, settings: VadSettings) {
        params.set_vad_model_path(Some(vad_model));
        let mut v = WhisperVadParams::new();
        v.set_threshold(settings.threshold);
        v.set_min_silence_duration(settings.min_silence_ms);
        v.set_speech_pad(settings.speech_pad_ms);
        params.set_vad_params(v);
        params.enable_vad(true);
    }

    impl Transcribe for WhisperTranscriber {
        fn transcribe(&mut self, samples: &[f32], lang: Option<&str>) -> Result<String, String> {
            self.run(samples, lang, None)
        }

        fn transcribe_cancellable(&mut self, samples: &[f32], lang: Option<&str>, cancel: &Arc<AtomicBool>) -> Result<String, String> {
            self.run(samples, lang, Some(cancel.clone()))
        }
    }

    // What one engine pass watches: the session's abort and, for a preview, its own cancel flag.
    struct AbortWatch {
        session: Arc<AtomicBool>,
        cancel: Option<Arc<AtomicBool>>,
    }

    unsafe extern "C" fn should_abort(user_data: *mut std::ffi::c_void) -> bool {
        // SAFETY: user_data is the AbortWatch that `run` keeps alive for the whole pass.
        let w = unsafe { &*(user_data as *const AbortWatch) };
        w.session.load(Ordering::Relaxed) || w.cancel.as_ref().is_some_and(|c| c.load(Ordering::Relaxed))
    }

    impl WhisperTranscriber {
        // Starts a new session on a loaded engine: what the last one heard no longer
        // serves as context.
        pub(crate) fn reset_session(&mut self) {
            self.history.clear();
        }

        // One pass of the engine; it stops early on the session's abort or on `cancel`.
        pub(crate) fn run(&mut self, samples: &[f32], lang: Option<&str>, cancel: Option<Arc<AtomicBool>>) -> Result<String, String> {
            let preview = cancel.is_some();
            let params = pass_params(!preview, &self.tuning);
            let mut heard = self.pass(samples, lang, cancel.clone(), params)?;
            if params.use_context && !self.history.is_empty() {
                let history = self.history.clone();
                let mut again = None;
                without_context_echo(&history, heard.text.clone(), || {
                    let h = self.pass(samples, lang, cancel, PassParams { use_context: false, ..params })?;
                    let text = h.text.clone();
                    again = Some(h);
                    Ok(text)
                });
                if let Some(h) = again {
                    heard = h;
                }
            }
            let text = self.unless_noise(samples, heard);
            if !preview {
                let heard = clean_text(&text);
                if !heard.is_empty() {
                    if !self.history.is_empty() {
                        self.history.push(' ');
                    }
                    self.history.push_str(&heard);
                    // Only the end is ever used; keep the string from growing over a long session.
                    if self.history.len() > CONTEXT_MAX_CHARS * 4 {
                        let keep = context_tail(&self.history).to_string();
                        self.history = keep;
                    }
                }
            }
            Ok(text)
        }

        // The text of a pass, or nothing when the signals say the engine wrote it over noise.
        // Previews are judged too: an empty final is retried the way a preview reads the phrase,
        // and that retry must not bring the invented line back.
        fn unless_noise(&mut self, samples: &[f32], heard: Heard) -> String {
            let cleaned = clean_text(&heard.text);
            let mut signals = PassSignals { no_speech: heard.no_speech, avg_logprob: heard.avg_logprob, voiced: None };
            if cleaned.is_empty() {
                #[cfg(test)]
                {
                    self.last = Some(LastPass { raw: heard.text.clone(), signals, dropped: false });
                }
                return heard.text;
            }
            signals.voiced = self.voiced(samples);
            let dropped = crate::whisper_noise::is_noise(&cleaned, &signals);
            #[cfg(test)]
            {
                self.last = Some(LastPass { raw: heard.text.clone(), signals, dropped });
            }
            if dropped {
                String::new()
            } else {
                heard.text
            }
        }

        // How much of `samples` the voice filter hears as speech.
        fn voiced(&mut self, samples: &[f32]) -> Option<Voiced> {
            let vad = self.speech.as_mut()?;
            vad.detect_speech(samples).ok()?;
            let probs = vad.probabilities();
            if probs.is_empty() {
                return Some(Voiced::default());
            }
            let frame_secs = samples.len() as f32 / probs.len() as f32 / WHISPER_RATE as f32;
            Some(voiced_from_probs(probs, frame_secs))
        }

        #[cfg(test)]
        pub(crate) fn last_pass(&self) -> Option<&LastPass> {
            self.last.as_ref()
        }

        // One preview-shaped and one final-shaped pass over faint noise, so the first real phrase
        // does not pay for building the graphics pipelines. What they decode is dropped and the
        // session context stays as it was.
        pub(crate) fn warm_up(&mut self) {
            let samples = warmup_samples();
            for final_pass in [false, true] {
                let params = warmup_pass(final_pass, &self.tuning);
                let _ = self.pass(&samples, Some("en"), None, params);
            }
        }

        fn pass(&mut self, samples: &[f32], lang: Option<&str>, cancel: Option<Arc<AtomicBool>>, pass: PassParams) -> Result<Heard, String> {
            let strategy = match pass.beam {
                Some(beam_size) => SamplingStrategy::BeamSearch { beam_size, patience: -1.0 },
                None => SamplingStrategy::Greedy { best_of: 1 },
            };
            let mut params = FullParams::new(strategy);
            params.set_language(Some(lang.unwrap_or("auto")));
            params.set_n_threads(self.threads);
            params.set_translate(false);
            params.set_no_context(true);
            params.set_suppress_blank(true);
            params.set_print_special(false);
            params.set_print_progress(false);
            params.set_print_realtime(false);
            params.set_print_timestamps(false);
            params.set_no_timestamps(true);
            if pass.single_segment {
                params.set_single_segment(true);
            }
            if let Some(tokens) = pass.max_tokens {
                params.set_max_tokens(tokens);
            }
            if pass.no_retry {
                params.set_temperature_inc(0.0);
            }
            if let (Some(settings), Some(vad)) = (pass.vad, &self.vad) {
                apply_vad(&mut params, vad, settings);
            }
            let prompt = (pass.use_context && !self.history.is_empty()).then(|| context_tail(&self.history).replace('\0', " "));
            if let Some(p) = &prompt {
                params.set_initial_prompt(p);
            }
            // The engine asks the watch whether to stop. The watch lives on this stack frame and the
            // engine only calls it inside `full` below, so nothing is allocated or kept per pass.
            let watch = AbortWatch { session: self.abort.clone(), cancel };
            // SAFETY: the pointer is read only by `should_abort`, only during `self.state.full`,
            // which returns before `watch` goes out of scope.
            unsafe {
                params.set_abort_callback(Some(should_abort));
                params.set_abort_callback_user_data(std::ptr::from_ref(&watch).cast_mut().cast());
            }
            let padded;
            let audio: &[f32] = if samples.len() < MIN_SAMPLES {
                let mut v = samples.to_vec();
                v.resize(MIN_SAMPLES, 0.0);
                padded = v;
                &padded
            } else {
                samples
            };
            params.set_audio_ctx(if pass.full_window { 0 } else { fitted_audio_ctx(audio.len()) });
            self.state.full(params, audio).map_err(|e| e.to_string())?;
            let mut text = String::new();
            let (mut no_speech, mut logprob_sum, mut tokens) = (0.0f32, 0.0f32, 0u32);
            for segment in self.state.as_iter() {
                text.push_str(&segment.to_str_lossy().map_err(|e| e.to_string())?);
                no_speech = no_speech.max(segment.no_speech_probability());
                for i in 0..segment.n_tokens() {
                    let Some(token) = segment.get_token(i) else { continue };
                    let data = token.token_data();
                    if data.id < self.eot {
                        logprob_sum += data.plog;
                        tokens += 1;
                    }
                }
            }
            let avg_logprob = if tokens == 0 { 0.0 } else { logprob_sum / tokens as f32 };
            Ok(Heard { text, no_speech, avg_logprob })
        }
    }

    fn load(path: &Path, use_gpu: bool) -> Result<WhisperContext, String> {
        let p = path.to_str().ok_or_else(|| "model path".to_string())?;
        let mut params = WhisperContextParameters::default();
        params.use_gpu(use_gpu);
        WhisperContext::new_with_params(p, params).map_err(|e| e.to_string())
    }

    fn new_transcriber(context: &WhisperContext, dir: &Path, abort: Arc<AtomicBool>, tuning: Tuning) -> Result<WhisperTranscriber, String> {
        let state = context.create_state().map_err(|e| e.to_string())?;
        let vad = vad_downloaded(dir).then(|| dir.join(WHISPER_VAD.file).to_string_lossy().into_owned());
        let threads = engine_threads(system_profile().physical_cores);
        let speech = vad.as_deref().and_then(|path| {
            let mut p = WhisperVadContextParams::new();
            p.set_n_threads(1);
            WhisperVadContext::new(path, p).ok()
        });
        Ok(WhisperTranscriber {
            state,
            threads,
            vad,
            abort,
            tuning,
            history: String::new(),
            eot: context.token_eot(),
            speech,
            #[cfg(test)]
            last: None,
        })
    }

    // A transcriber the measuring rig drives directly, to read what each pass heard.
    // `use_gpu` runs it on the graphics card inside the test process, only to measure faster.
    #[cfg(test)]
    pub(crate) fn rig_transcriber(model: &'static WhisperModel, dir: &Path, tuning: Tuning, use_gpu: bool) -> Result<WhisperTranscriber, String> {
        verify_engine_files_reporting(dir, model, None, None)?;
        if use_gpu {
            let size = std::fs::metadata(dir.join(model.asset.file)).map_err(|e| e.to_string())?.len();
            println!("GPU {}", crate::whisper_gpu::rig_select_gpu(size)?);
        }
        let path = dir.join(model.asset.file);
        let context = CACHE.acquire(model.id, FileStamp::of(&path), || load(&path, use_gpu))?;
        new_transcriber(&context, dir, Arc::new(AtomicBool::new(false)), tuning)
    }

    impl WhisperTranscriber {
        pub(crate) fn for_gpu(model: &WhisperModel, dir: &Path, abort: Arc<AtomicBool>) -> Result<Self, String> {
            new_transcriber(&load(&dir.join(model.asset.file), true)?, dir, abort, production_tuning(model.id))
        }
    }

    // The model from the cache (loaded on first use) and a transcriber with its own working state.
    pub(crate) fn build_engine(model: &'static WhisperModel, dir: &Path, abort: Arc<AtomicBool>) -> Result<Box<dyn Transcribe + Send>, String> {
        build_engine_tuned(model, dir, abort, production_tuning(model.id), None)
    }

    // The same, reporting the hashing and the load to a progress bar.
    pub(crate) fn build_engine_reporting(
        model: &'static WhisperModel,
        dir: &Path,
        abort: Arc<AtomicBool>,
        progress: &LoadReporter,
    ) -> Result<Box<dyn Transcribe + Send>, String> {
        build_engine_tuned(model, dir, abort, production_tuning(model.id), Some(progress))
    }

    // The same with explicit per-pass choices, for the measuring rig.
    pub(crate) fn build_engine_tuned(
        model: &'static WhisperModel,
        dir: &Path,
        abort: Arc<AtomicBool>,
        tuning: Tuning,
        progress: Option<&LoadReporter>,
    ) -> Result<Box<dyn Transcribe + Send>, String> {
        load_if_supported(&system_profile(), || {
            check_ram(model, &system_profile())?;
            verify_engine_files_reporting(dir, model, None, progress)?;
            // Only a load that really happens is watched: a model still in memory is handed over silently.
            let path = dir.join(model.asset.file);
            let context = CACHE.acquire(model.id, FileStamp::of(&path), || {
                if let Some(progress) = progress {
                    progress.begin_own_load(std::fs::metadata(&path).map_or(model.asset.bytes, |m| m.len()));
                }
                let loaded = load(&path, false);
                if let Some(progress) = progress {
                    progress.end_own_load();
                }
                loaded
            })?;
            Ok(Box::new(new_transcriber(&context, dir, abort, tuning)?) as Box<dyn Transcribe + Send>)
        })
    }

    // The session is over: the model stays for the keep time in case dictation starts again.
    pub(crate) fn release_model() {
        if CACHE.release(Instant::now()) {
            spawn_sweeper(&CACHE, &crate::whisper_keep::CLOCK);
        }
    }

    // The same for a session whose end was already reported: its load may only now let go of the
    // cache, and a newer session may use the model by then, whose own end releases it.
    fn release_late_model() {
        let in_use = || WHISPER_ACTIVE_MODEL.lock().unwrap_or_else(|e| e.into_inner()).is_some();
        if CACHE.release_unless(Instant::now(), in_use) {
            spawn_sweeper(&CACHE, &crate::whisper_keep::CLOCK);
        }
    }

    // Frees what is held in memory of one model, before its file is deleted or it leaves the list.
    pub(crate) fn forget_model(id: &str) {
        CACHE.forget(id);
        crate::whisper_gpu::release_pooled_model(id);
    }

    // Frees what idles in memory (the processor's model and the graphics card's worker), unless a
    // dictation uses the model right now.
    pub(crate) fn free_idle_model() {
        if WHISPER_ACTIVE_MODEL.lock().unwrap_or_else(|e| e.into_inner()).is_none() {
            CACHE.clear();
            crate::whisper_gpu::release_pool();
        }
    }

    // The steps that put the chosen model in memory, shared by a dictation start and the
    // background load: the processor check, the memory check, the file checks, then the engine.
    pub(crate) fn load_engine(
        app: &AppHandle,
        model: &'static WhisperModel,
        dir: &Path,
        abort: Arc<AtomicBool>,
        use_gpu: crate::whisper_gpu::GpuChoice,
        epoch: u64,
        progress: &LoadReporter,
    ) -> Result<Box<dyn Transcribe + Send>, String> {
        load_if_supported(&system_profile(), || {
            check_ram(model, &system_profile())?;
            verify_engine_files_reporting(dir, model, None, Some(progress))?;
            // Hashing a large file takes long enough for the caller to have given up.
            if abort.load(Ordering::Relaxed) {
                return Err(VOICE_ERR_LOAD.to_string());
            }
            crate::whisper_gpu::build_engine(app, model, dir, abort, use_gpu, epoch, progress)
        })
    }

    fn session_body(a: &SessionArgs) -> SessionOutcome {
        let (model, mic_id, cfg) = (a.model, a.mic_id.as_str(), &a.cfg);
        let fail = |key: String| SessionOutcome { reason: "error", phrases: 0, error: Some(key) };
        let Some(dir) = whisper_dir() else { return fail("voice-failed".to_string()) };
        // The microphone opens first, so what is said while the model loads is not lost.
        let queue = Arc::new(AudioQueueShared::new());
        let cap_stop = Arc::new(AtomicBool::new(false));
        if crate::audio::spawn_capture("dictation", eCapture, false, mic_id.to_string(), queue.clone(), cap_stop.clone()).is_err() {
            return fail("voice-mic".to_string());
        }
        // The window shows "listening" on the first event of a session; this engine says nothing
        // until a phrase is transcribed, so the open microphone announces itself with an empty
        // partial (the window inserts nothing for it).
        let _ = a.app.emit("voice-partial", VoiceTextEvent { id: a.id, token: a.token, text: String::new() });
        // From here on every way out, a panic included, closes the microphone.
        let _close_mic = CloseOnDrop(cap_stop.clone());
        let abort = Arc::new(AtomicBool::new(false));
        // The capture queue keeps only about two seconds, and a cold model can take longer to
        // load: the model loads on a helper thread while what is said meanwhile is collected here.
        let (load_tx, load_rx) = mpsc::channel();
        let (load_dir, load_abort) = (dir.clone(), abort.clone());
        let (app, use_gpu, epoch) = (a.app.clone(), a.use_gpu, a.epoch);
        // The bar of a load that takes noticeable time; a model already in memory shows nothing.
        let (loading_id, loading_token, loading_app) = (a.id, a.token, a.app.clone());
        let progress = Arc::new(LoadReporter::new(move |stage, pct| {
            let _ = loading_app.emit("voice-loading", VoiceLoadingEvent { id: loading_id, token: loading_token, stage, pct });
        }));
        let load_progress = progress.clone();
        let deadline = Instant::now() + LOAD_CAP;
        let load = move |dir: &Path, abort: Arc<AtomicBool>| {
            // A background load of this very model is waited for (its progress shows in the bar)
            // instead of starting a second one, for as long as the dictation may wait at all.
            crate::whisper_preload::SLOT.join(
                &mut |stage, pct| load_progress.forwarded(stage, pct),
                &|| abort.load(Ordering::Relaxed) || Instant::now() >= deadline,
            );
            if abort.load(Ordering::Relaxed) {
                return Err(VOICE_ERR_LOAD.to_string());
            }
            let built = load_engine(&app, model, dir, abort.clone(), use_gpu, epoch, &load_progress);
            settle_load(&abort, built, release_late_model)
        };
        let load_in_thread = load.clone();
        let loader = std::thread::Builder::new()
            .name("whisper-load".into())
            .spawn(move || {
                let _ = load_tx.send(load_in_thread(&load_dir, load_abort));
            });
        let mut tick = || progress.tick();
        let (wait, early) = match loader {
            Ok(_) => load_while_listening(&load_rx, cfg.poll, deadline, &a.stop_rx, &queue, &cap_stop, &mut tick),
            Err(_) => {
                let (tx, rx) = mpsc::channel();
                let _ = tx.send(load(&dir, abort.clone()));
                load_while_listening(&rx, cfg.poll, deadline, &a.stop_rx, &queue, &cap_stop, &mut tick)
            }
        };
        if matches!(wait, LoadWait::TimedOut) {
            // Whatever the loader still does is given up on: its answer has no reader.
            abort.store(true, Ordering::Relaxed);
            append_crash_log(&format!("voice: the model load took longer than {} s and was given up", LOAD_CAP.as_secs()));
        }
        // A shutdown says nothing more, a failed load included.
        if early.stopped == Some("shutdown") {
            return SessionOutcome { reason: "shutdown", phrases: 0, error: None };
        }
        let built = match wait {
            LoadWait::Done(r) => r,
            LoadWait::Lost => Err("the loader ended without a result".to_string()),
            LoadWait::TimedOut => return fail(VOICE_ERR_LOAD.to_string()),
        };
        let engine = match built {
            Ok(e) => e,
            Err(e) => {
                append_crash_log(&format!("voice: local engine did not start: {e}"));
                return fail(after_closing(&cap_stop, || load_failure_key(&e, &dir.join(model.asset.file), &model.asset)));
            }
        };
        progress.finish();
        let stopped = early.stopped;
        let mut pull = early.source(queue.clone());
        let (id, token) = (a.id, a.token);
        let app = a.app.clone();
        let on_text: TextSink = Arc::new(move |text| {
            let _ = app.emit("voice-text", VoiceTextEvent { id, token, text });
        });
        let app = a.app.clone();
        let on_partial: TextSink = Arc::new(move |text| {
            let _ = app.emit("voice-partial", VoiceTextEvent { id, token, text });
        });
        // The sounds mark the microphone opening and closing, not the last phrase being written out.
        let app = a.app.clone();
        let listening_started: Box<dyn Fn() + Send> = Box::new(move || crate::stop_tone::play_start_sound(&app));
        let app = a.app.clone();
        let listening_ended: Box<dyn Fn(&'static str) + Send> = Box::new(move |reason| crate::stop_tone::play_end_sound(&app, reason));
        let app = a.app.clone();
        let phrase_end: Box<dyn Fn() + Send> = Box::new(move || {
            let _ = app.emit("voice-phrase-end", VoicePhraseEndEvent { id, token });
        });
        let hooks = LiveHooks {
            partial: Some(on_partial),
            listening_started: Some(listening_started),
            listening_ended: Some(listening_ended),
            phrase_end: Some(phrase_end),
            stopped,
        };
        run_pipeline_with(cfg, engine, &mut pull, &a.stop_rx, &abort, on_text, hooks)
    }

    // Sets the capture thread's stop flag when dropped.
    struct CloseOnDrop(Arc<AtomicBool>);
    impl Drop for CloseOnDrop {
        fn drop(&mut self) {
            self.0.store(true, Ordering::SeqCst);
        }
    }

    // The error a failed model load is reported with. A model file that no longer matches its
    // pinned checksum is damaged: it is removed so the models window offers the download again.
    // Anything else (most often too little free memory) gets its own message. A memory shortage
    // keeps its ":<GB needed>" suffix, so the window names the model that actually failed.
    pub(crate) fn load_failure_key(err: &str, path: &Path, asset: &WhisperAsset) -> String {
        if err == VOICE_ERR_CPU {
            return VOICE_ERR_CPU.to_string();
        }
        if err.starts_with(VOICE_ERR_RAM) {
            return err.to_string();
        }
        if err == VOICE_ERR_MODEL_DAMAGED || err == crate::whisper_custom::VOICE_ERR_CUSTOM_MISSING {
            return err.to_string();
        }
        // A file with no pin is the user's own: a failed load never deletes it.
        if !asset.sha256.is_empty() && damaged_since_verified(path, asset, &mut || read_against_pin(path, asset, &mut |_| {})) {
            let _ = std::fs::remove_file(path);
            VOICE_ERR_MODEL_DAMAGED.to_string()
        } else {
            VOICE_ERR_LOAD.to_string()
        }
    }

    // Runs on the session thread for the whole session and always ends it the way the window
    // expects: an error first (if any), then voice-stopped. Never logs what was recognized.
    pub(crate) fn run_session(a: SessionArgs, active: ActiveModelGuard<'static>) {
        let started = Instant::now();
        append_crash_log(&format!(
            "voice: local session start model={} lang={} auto_stop={}s max={}s",
            a.model.id,
            a.lang_tag,
            a.cfg.auto_stop_sec,
            a.cfg.max_sec
        ));
        let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| session_body(&a)))
            .unwrap_or(SessionOutcome { reason: "error", phrases: 0, error: Some("voice-failed".to_string()) });
        let error = outcome.error.or_else(|| (outcome.reason == "silence" && outcome.phrases == 0).then(|| "voice-nothing-heard".to_string()));
        // A load that ran out of time, or one a stop did not wait for, may still be running.
        let late = error.as_deref() == Some(VOICE_ERR_LOAD) || outcome.reason == "shutdown";
        let release: fn() = if late { release_late_model } else { release_model };
        end_session(late, release, move || {
            // Before `ended`: dropped later, the guard would clear the marker of a new session.
            drop(active);
            append_crash_log(&format!(
                "voice: local session end reason={} phrases={} error={} after {} ms",
                outcome.reason,
                outcome.phrases,
                error.as_deref().unwrap_or("-"),
                started.elapsed().as_millis()
            ));
            a.ended.store(true, Ordering::SeqCst);
            crate::voice::emit_end_events(&a.app, a.id, a.token, outcome.reason, error.as_deref(), a.mic_name.as_deref());
        });
    }

    // A WAV file through the live pipeline, for the test hook.
    #[cfg(any(test, debug_assertions))]
    pub(crate) fn transcribe_file(model: &'static WhisperModel, bytes: &[u8], lang: Option<&str>) -> Result<Vec<String>, String> {
        let dir = whisper_dir().ok_or_else(|| "no per-user folder".to_string())?;
        let _active = ActiveModelGuard::set(&WHISPER_ACTIVE_MODEL, model.id);
        let result = build_engine(model, &dir, Arc::new(AtomicBool::new(false)))
            .and_then(|mut engine| transcribe_wav_bytes(&mut *engine, bytes, lang));
        release_model();
        result
    }
}
