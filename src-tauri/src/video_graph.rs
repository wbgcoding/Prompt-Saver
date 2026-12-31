use serde::Deserialize;

#[path = "video_graph_keys.rs"]
mod keys;

const MAX_GIF_DIM: u32 = 1280;

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct GraphSource {
    duration_ms: f64,
    width: u32,
    height: u32,
    sar: Option<(u32, u32)>,
    fps: f64,
    sys: Option<AudioTrack>,
    mic: Option<AudioTrack>,
    keys_font: Option<String>,
    key_sidecar: Option<KeySidecar>,
    // What the keyboard layout prints on its character keys, for the key overlay's caps.
    #[serde(default)]
    key_chars: std::collections::HashMap<String, String>,
}

#[derive(Debug, Clone, Copy, Deserialize)]
struct AudioTrack {
    mute: bool,
    vol: f64,
}

#[derive(Debug, Deserialize)]
struct KeySidecar {
    hold_ms: Option<f64>,
    #[serde(default)]
    events: Vec<KeyEvent>,
}

#[derive(Debug, Deserialize)]
struct KeyEvent {
    vk: u32,
    t_ms: f64,
    down: bool,
}

#[derive(Debug, Clone, Copy, Deserialize)]
pub(crate) struct Rect {
    x: f64,
    y: f64,
    w: f64,
    h: f64,
}

#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Range {
    start_ms: f64,
    end_ms: f64,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct OverlayRange {
    #[serde(flatten)]
    range: Range,
    #[serde(default)]
    z: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
enum ClipPosition {
    Start,
    Cut,
    End,
    #[serde(other)]
    Other,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Clip {
    path: String,
    position: ClipPosition,
    duration_ms: f64,
    at_ms: Option<f64>,
    rot_quarters: Option<f64>,
    #[serde(default)]
    missing: bool,
    #[serde(default)]
    has_audio: bool,
    #[serde(skip)]
    file_start_s: f64,
}

impl Clip {
    fn shift_from_file_start(&self, filter: &str) -> String {
        from_file_start(self.file_start_s, filter)
    }
}

// A movie= source keeps the file's own clock; this moves it to the zero the picture and the
// sound of the file share.
fn from_file_start(start_s: f64, filter: &str) -> String {
    if start_s.abs() < 0.001 {
        return String::new();
    }
    format!("{filter}=PTS-({})/TB,", fixed(start_s, 6))
}

// A track that starts late is filled with silence from zero, or its sound would move up.
const FROM_ZERO: &str = "aresample=async=1:first_pts=0";

// Silence up to the end of a piece. apad gives no timestamps when the piece lies wholly behind the
// end of the sound, and the encoder refuses such a track, so the samples are counted from zero.
const PAD_SILENCE: &str = "apad,asetpts=N/SR/TB";

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct VideoOverlay {
    #[serde(flatten)]
    timing: OverlayRange,
    rect: Rect,
    path: String,
    opacity: Option<f64>,
    rot_quarters: Option<f64>,
    video_duration_ms: Option<f64>,
    volume: Option<f64>,
    #[serde(default)]
    missing: bool,
    #[serde(default)]
    has_audio: bool,
    #[serde(default, rename = "loop")]
    looping: bool,
    #[serde(skip)]
    file_start_s: f64,
    // Where the picture ends on the file's clock: one pass of a repeating overlay.
    #[serde(skip)]
    picture_s: f64,
}

#[derive(Debug)]
pub(crate) struct Color(String);

impl<'de> Deserialize<'de> for Color {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let value = String::deserialize(deserializer)?;
        let hex = value.strip_prefix('#').unwrap_or(&value);
        if hex.len() != 6 || !hex.bytes().all(|byte| byte.is_ascii_hexdigit()) {
            return Err(serde::de::Error::custom("expected a six-digit hex color"));
        }
        Ok(Self(hex.to_owned()))
    }
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) enum FrameStyle {
    Double,
    Soft,
    #[default]
    #[serde(other)]
    Solid,
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) enum TextBack {
    Plate,
    Outline,
    #[default]
    #[serde(other)]
    None,
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) enum Shape {
    Round,
    Ellipse,
    #[default]
    #[serde(other)]
    Rect,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) enum KeyPreset {
    Full,
    Half,
    Game,
    Custom,
    Pressed,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct KeysOverlay {
    #[serde(flatten)]
    timing: OverlayRange,
    rect: Rect,
    preset: KeyPreset,
    color: Color,
    active_color: Color,
    opacity: Option<f64>,
    #[serde(default)]
    keys: Vec<u32>,
}

#[derive(Debug, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub(crate) enum EditOp {
    Trim(Range),
    Cut(Range),
    Clip(Clip),
    Speed {
        rate: f64,
        pitch: Option<bool>,
    },
    Crop {
        rect: Rect,
    },
    Scale {
        w: u32,
        h: u32,
    },
    Fade {
        in_ms: f64,
        out_ms: f64,
    },
    Image {
        #[serde(flatten)]
        timing: OverlayRange,
        rect: Rect,
        path: String,
        opacity: Option<f64>,
        #[serde(default)]
        rot_quarters: Option<f64>,
        #[serde(default)]
        animated: bool,
    },
    Video(VideoOverlay),
    Frame {
        #[serde(flatten)]
        timing: OverlayRange,
        rect: Rect,
        color: Color,
        thickness: f64,
        opacity: Option<f64>,
        #[serde(default)]
        style: FrameStyle,
    },
    Text {
        #[serde(flatten)]
        timing: OverlayRange,
        x: f64,
        y: f64,
        font_px: f64,
        font: Option<String>,
        color: Color,
        text: String,
        outline_px: Option<f64>,
        #[serde(default)]
        back: TextBack,
    },
    Pixelate {
        #[serde(flatten)]
        timing: OverlayRange,
        rect: Rect,
        block_px: f64,
        #[serde(default)]
        shape: Shape,
    },
    Spotlight {
        #[serde(flatten)]
        timing: OverlayRange,
        rect: Rect,
        dim: f64,
        #[serde(default)]
        shape: Shape,
    },
    Keys(KeysOverlay),
}

impl EditOp {
    pub(crate) fn media_path(&self) -> Option<&str> {
        match self {
            Self::Clip(Clip { path, .. }) | Self::Image { path, .. } | Self::Video(VideoOverlay { path, .. }) => Some(path),
            _ => None,
        }
    }

    // A file whose sound is mixed in and the place for the start of its clock, which only the
    // file can tell.
    pub(crate) fn clock_start_mut(&mut self) -> Option<(&str, &mut f64)> {
        match self {
            Self::Clip(Clip { path, file_start_s, .. }) | Self::Video(VideoOverlay { path, file_start_s, .. }) => {
                Some((path.as_str(), file_start_s))
            }
            _ => None,
        }
    }

    // A repeating overlay and the place for the length of its picture, which only the file can tell.
    pub(crate) fn pass_length_mut(&mut self) -> Option<(&str, &mut f64)> {
        match self {
            Self::Video(VideoOverlay { path, picture_s, looping: true, missing: false, .. }) => Some((path.as_str(), picture_s)),
            _ => None,
        }
    }

    fn overlay_timing(&self) -> Option<&OverlayRange> {
        match self {
            Self::Image { timing, .. } | Self::Video(VideoOverlay { timing, .. })
            | Self::Frame { timing, .. } | Self::Text { timing, .. }
            | Self::Pixelate { timing, .. } | Self::Spotlight { timing, .. }
            | Self::Keys(KeysOverlay { timing, .. }) => Some(timing),
            _ => None,
        }
    }
}

#[derive(Default)]
pub(crate) struct ExportGraphs {
    pub(crate) video: Option<String>,
    pub(crate) audio: Option<String>,
    // A GIF only: the graph of the first pass, which writes the palette that `video` takes as its
    // second input.
    pub(crate) palette: Option<String>,
}

impl ExportGraphs {
    pub(crate) fn copy_mix() -> Self {
        Self { audio: Some("[0:a:0][0:a:1]amix=inputs=2:normalize=0[aout]".to_owned()), ..Self::default() }
    }
}

#[derive(Clone, Copy)]
enum Entry<'a> {
    Main(Range),
    Clip(&'a Clip),
}

struct Timeline<'a> {
    entries: Vec<Entry<'a>>,
    rate: f64,
    source_ms: f64,
}

impl<'a> Timeline<'a> {
    fn new(ops: &'a [EditOp], source_ms: f64, rate: f64) -> Self {
        let trim = ops.iter().rev().find_map(|op| match op {
            EditOp::Trim(range) => Some(*range),
            _ => None,
        });
        let start = trim.map_or(0.0, |trim| trim.start_ms.clamp(0.0, source_ms));
        let end = trim.map_or(source_ms, |trim| trim.end_ms.clamp(start, source_ms));
        let mut cuts: Vec<_> = ops.iter().filter_map(|op| {
            let EditOp::Cut(range) = op else { return None };
            let a = range.start_ms.min(range.end_ms).clamp(start, end);
            let b = range.start_ms.max(range.end_ms).clamp(start, end);
            (b > a).then_some(Range { start_ms: a, end_ms: b })
        }).collect();
        cuts.sort_by(|a, b| a.start_ms.total_cmp(&b.start_ms));
        let mut kept = Vec::new();
        let mut cursor = start;
        for cut in cuts {
            if cut.start_ms > cursor {
                kept.push(Range { start_ms: cursor, end_ms: cut.start_ms });
            }
            cursor = cursor.max(cut.end_ms);
        }
        if end > cursor {
            kept.push(Range { start_ms: cursor, end_ms: end });
        }
        if kept.is_empty() {
            kept.push(Range { start_ms: start, end_ms: start });
        }

        let clips = || ops.iter().filter_map(|op| match op {
            EditOp::Clip(clip) if !clip.missing => Some(clip),
            _ => None,
        });
        let mut insertions: Vec<_> = clips().filter(|clip| clip.position == ClipPosition::Cut).collect();
        insertions.sort_by(|a, b| a.at_ms.unwrap_or(f64::INFINITY).total_cmp(&b.at_ms.unwrap_or(f64::INFINITY)));
        let mut insertions = insertions.into_iter().peekable();
        let mut entries: Vec<_> = clips().filter(|clip| clip.position == ClipPosition::Start).map(Entry::Clip).collect();
        let mut elapsed = 0.0;
        for Range { start_ms, end_ms } in kept {
            let mut from = start_ms;
            let mut start_out = elapsed;
            elapsed += (end_ms - start_ms) / rate;
            // Stored insertion positions count only kept main footage on the output clock.
            while let Some(at) = insertions.peek().and_then(|clip| clip.at_ms) {
                if at < start_out || at > elapsed {
                    break;
                }
                let split = (from + (at - start_out) * rate).clamp(from, end_ms);
                if split > from {
                    entries.push(Entry::Main(Range { start_ms: from, end_ms: split }));
                }
                entries.push(Entry::Clip(insertions.next().expect("peeked insertion")));
                from = split;
                start_out = at;
            }
            if end_ms > from {
                entries.push(Entry::Main(Range { start_ms: from, end_ms }));
            }
        }
        // An insertion beyond a later trim still belongs at the end of the export.
        entries.extend(insertions.map(Entry::Clip));
        entries.extend(clips().filter(|clip| clip.position == ClipPosition::End).map(Entry::Clip));
        Self { entries, rate, source_ms }
    }

    fn mains(&self) -> Vec<Range> {
        self.entries.iter().filter_map(|entry| match entry {
            Entry::Main(range) => Some(*range),
            Entry::Clip(_) => None,
        }).collect()
    }

    fn trimmed(&self, mains: &[Range]) -> bool {
        mains.len() != 1 || self.entries.len() != mains.len()
            || mains[0].start_ms > 0.0 || mains[0].end_ms < self.source_ms
    }

    fn total_ms(&self) -> f64 {
        self.entries.iter().map(|entry| match entry {
            Entry::Main(range) => (range.end_ms - range.start_ms) / self.rate,
            Entry::Clip(clip) => clip.duration_ms / self.rate,
        }).sum()
    }

    fn out_ms(&self, src_ms: f64, at_end: bool) -> f64 {
        let mut elapsed = 0.0;
        let mut pending = 0.0;
        for entry in &self.entries {
            match entry {
                Entry::Clip(clip) => pending += clip.duration_ms / self.rate,
                Entry::Main(range) => {
                    // A clip at the start of a range precedes it. A clip at its end follows it.
                    // A range that opens in front of it (trimmed or cut away) opens with it.
                    if src_ms < range.start_ms || (at_end && src_ms == range.start_ms) {
                        if !at_end {
                            elapsed += pending;
                        }
                        break;
                    }
                    elapsed += pending;
                    pending = 0.0;
                    elapsed += (src_ms.min(range.end_ms) - range.start_ms) / self.rate;
                    if src_ms < range.end_ms {
                        break;
                    }
                }
            }
        }
        elapsed
    }

    // The output time at which the frame holding `src_ms` starts. It counts whole frames, because
    // every piece is cut on the frame grid and so does not start exactly where out_ms puts it.
    fn frame_start_ms(&self, src_ms: f64, fps: f64) -> f64 {
        let per_ms = fps / 1000.0;
        // The first frame a trim keeps; the graph writes its times in whole milliseconds.
        let first = |ms: f64| (ms.round() * per_ms - 1e-6).ceil();
        let mut frames = 0.0;
        for entry in &self.entries {
            match entry {
                Entry::Clip(clip) => frames += first(clip.duration_ms),
                Entry::Main(range) if src_ms < range.end_ms => {
                    frames += ((src_ms * per_ms + 1e-6).floor() - first(range.start_ms)).max(0.0);
                    break;
                }
                Entry::Main(range) => frames += first(range.end_ms) - first(range.start_ms),
            }
        }
        frames / per_ms / self.rate
    }

    fn window(&self, range: Range) -> (f64, f64) {
        let start = self.out_ms(range.start_ms.clamp(0.0, self.source_ms), false);
        let end = self.out_ms(range.end_ms.clamp(0.0, self.source_ms), true);
        (start, end)
    }

    fn video_window(&self, op: &VideoOverlay) -> (f64, f64) {
        let (start, end) = self.window(op.timing.range);
        let end = match op.video_duration_ms {
            Some(duration) if !op.looping && duration != 0.0 => end.min(start + duration),
            _ => end,
        };
        (start, end)
    }
}

struct Graph {
    prefix: char,
    next: usize,
    parts: Vec<String>,
}

impl Graph {
    fn new(prefix: char) -> Self {
        Self { prefix, next: 0, parts: Vec::new() }
    }

    fn label(&mut self) -> String {
        let label = format!("{}{}", self.prefix, self.next);
        self.next += 1;
        label
    }

    fn push(&mut self, part: String) {
        self.parts.push(part);
    }

    fn chain(&mut self, input: &str, filter: &str) -> String {
        let out = self.label();
        self.push(format!("[{input}]{filter}[{out}]"));
        out
    }

    fn split(&mut self, input: &str, filter: &str, count: usize) -> Vec<String> {
        let outputs: Vec<_> = (0..count).map(|_| self.label()).collect();
        self.push(format!("[{input}]{filter}={count}{}", pads(&outputs)));
        outputs
    }

    fn concat(&mut self, inputs: &[String], streams: &str) -> Option<String> {
        match inputs {
            [] => None,
            [only] => Some(only.clone()),
            _ => {
                let out = self.label();
                self.push(format!("{}concat=n={}:{streams}[{out}]", pads(inputs), inputs.len()));
                Some(out)
            }
        }
    }

    fn finish(self) -> String {
        self.parts.join(";")
    }
}

fn pads(labels: &[String]) -> String {
    labels.iter().map(|label| format!("[{label}]")).collect()
}

pub(crate) fn path_arg(path: &str) -> String {
    // The graph parser consumes the outer quotes before the option parser reads the colon.
    path.replace('\\', "/").replace(':', r"\:").replace('\'', r"'\\\''")
}

fn text_arg(text: &str) -> String {
    // Drawtext drops ASCII apostrophes and trims unescaped edge whitespace.
    let text = text.replace('\'', "’").replace("\r\n", " ").replace('\n', " ");
    let start = text.len() - text.trim_start_matches([' ', '\t']).len();
    let end = text.trim_end_matches([' ', '\t']).len();
    let mut escaped = String::new();
    for (i, ch) in text.char_indices() {
        if matches!(ch, '\\' | ':') || (matches!(ch, ' ' | '\t') && (i < start || i >= end)) {
            escaped.push('\\');
        }
        escaped.push(ch);
    }
    escaped
}

fn fixed(value: f64, places: usize) -> String {
    // JavaScript toFixed rounds exact halfway values away from zero. FMA distinguishes an
    // exact halfway value from one rounded to halfway by the multiplication.
    let factor = match places { 2 => 100.0, 3 => 1000.0, 6 => 1_000_000.0, _ => unreachable!() };
    let value = if value == 0.0 { 0.0 } else { value };
    let scaled = value.abs() * factor;
    if scaled.fract() == 0.5 && scaled.floor() % 2.0 == 0.0 && value.abs().mul_add(factor, -scaled) == 0.0 {
        return format!("{:.*}", places, (scaled.ceil() / factor).copysign(value));
    }
    format!("{value:.places$}")
}

fn secs(ms: f64) -> String {
    fixed(ms / 1000.0, 3)
}

fn round(value: f64) -> f64 {
    let floor = value.floor();
    if value - floor < 0.5 { floor } else { floor + 1.0 }
}

fn number(value: f64) -> String {
    if value == 0.0 { "0".to_owned() } else { value.to_string() }
}

impl Color {
    fn ff(&self, opacity: f64) -> String {
        format!("0x{}@{}", self.0, fixed(opacity.clamp(0.0, 100.0) / 100.0, 2))
    }

    fn outline(&self) -> &'static str {
        let rgb = u32::from_str_radix(&self.0, 16).expect("validated hex color");
        let lin = |shift| {
            let c = f64::from((rgb >> shift) & 255u32) / 255.0;
            if c <= 0.03928 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
        };
        let luminance = 0.2126 * lin(16) + 0.7152 * lin(8) + 0.0722 * lin(0);
        if luminance > 0.179 { "0x111111@1.00" } else { "0xffffff@1.00" }
    }
}

fn font_path(fonts_dir: &str, font: Option<&str>) -> String {
    let file = match font {
        Some("arial") => "arial.ttf",
        Some("arialbd") => "arialbd.ttf",
        Some("consola") => "consola.ttf",
        Some("georgia") => "georgia.ttf",
        _ => "segoeui.ttf",
    };
    path_arg(&format!("{fonts_dir}/{file}"))
}

fn between(start: f64, end: f64) -> String {
    format!("between(t,{},{})", secs(start), secs(end))
}

fn enable(start: f64, end: f64) -> Option<String> {
    (end > start).then(|| format!("enable='{}'", between(start, end)))
}

// The length of one pass of a repeating overlay in seconds and how many passes its window needs.
// None where it shows the file once at most.
fn repeat(op: &VideoOverlay, start: f64, end: f64) -> Option<(f64, f64)> {
    let file_ms = op.video_duration_ms.filter(|duration| op.looping && *duration != 0.0)?;
    let pass = if op.picture_s > 0.0 { op.picture_s } else { file_ms / 1000.0 };
    let passes = ((end - start) / 1000.0 / pass).ceil();
    (passes > 1.0).then_some((pass, passes))
}

fn turned_movie(graph: &mut Graph, input: String, quarters: Option<f64>) -> String {
    // A movie source, unlike the main input, ignores its display matrix.
    let filter = match round(quarters.unwrap_or_default()).rem_euclid(4.0) as u8 {
        1 => "transpose=cclock",
        2 => "hflip,vflip",
        3 => "transpose=clock",
        _ => return input,
    };
    graph.chain(&input, filter)
}

fn fade_filters(fade: Option<(f64, f64)>, timeline: &Timeline<'_>, filter: &str) -> impl Iterator<Item = String> {
    let (fade_in, fade_out) = fade.unwrap_or_default();
    [
        (fade_in > 0.0).then(|| format!("{filter}=t=in:st=0:d={}", secs(fade_in))),
        (fade_out > 0.0).then(|| {
            let start = (timeline.total_ms() / 1000.0 - fade_out / 1000.0).max(0.0);
            format!("{filter}=t=out:st={}:d={}", fixed(start, 3), secs(fade_out))
        }),
    ].into_iter().flatten()
}

pub(crate) fn build_graphs(
    source: &GraphSource, ops: &[EditOp], format: &str, fonts_dir: &str,
) -> Result<ExportGraphs, String> {
    let mut speed = None;
    let mut crop = None;
    let mut scale = None;
    let mut fade = None;
    let mut overlays = Vec::new();
    for op in ops {
        match *op {
            EditOp::Speed { rate, pitch } => speed = Some((rate, pitch)),
            EditOp::Crop { rect } => crop = Some(rect),
            EditOp::Scale { w, h } => scale = Some((w, h)),
            EditOp::Fade { in_ms, out_ms } => fade = Some((in_ms, out_ms)),
            _ => {}
        }
        if let Some(timing) = op.overlay_timing() {
            overlays.push((timing.z, op));
        }
    }
    let rate = speed.map_or(1.0, |(rate, _)| rate);
    if !(0.1..=10.0).contains(&rate) || source.duration_ms < 0.0 {
        return Err("invalid export timeline".to_owned());
    }
    let timeline = Timeline::new(ops, source.duration_ms, rate);
    let mains = timeline.mains();
    let silent = format == "gif";
    let mut palette = None;
    let video = if timeline.trimmed(&mains) || crop.is_some() || speed.is_some() || fade.is_some()
        || scale.is_some() || !overlays.is_empty() || silent
    {
        // This order is stable for overlays added before the editor stored a z value.
        overlays.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut graph = Graph::new('v');
        let mut cur = video_timeline(&mut graph, &timeline, &mains, source);
        // Overlay positions are source coordinates, but their ranges use the sped-up clock.
        if (rate - 1.0).abs() > 0.001 {
            cur = graph.chain(&cur, &format!("setpts=PTS/{}", number(rate)));
        }
        let full = Rect { x: 0.0, y: 0.0, w: f64::from(source.width), h: f64::from(source.height) };
        let picture = crop.unwrap_or(full);
        for (_, op) in overlays {
            cur = video_overlay(&mut graph, cur, op, source, &timeline, picture, fonts_dir);
        }
        if let Some(rect) = crop {
            cur = graph.chain(&cur, &crop_filter(rect));
        }
        for filter in fade_filters(fade, &timeline, "fade") {
            cur = graph.chain(&cur, &filter);
        }
        if let Some((w, h)) = scale {
            let (in_w, in_h) = crop.map_or((f64::from(source.width), f64::from(source.height)), |r| (r.w, r.h));
            let flags = if f64::from(w) > in_w || f64::from(h) > in_h { ":flags=lanczos" } else { "" };
            cur = graph.chain(&cur, &format!("scale={w}:{h}{flags}"));
        }
        if silent {
            let (first_pass, second_pass) = gif_graphs(graph, cur);
            palette = Some(first_pass);
            Some(second_pass)
        } else {
            graph.push(format!("[{cur}]null[vout]"));
            Some(graph.finish())
        }
    } else {
        None
    };
    let audio = if silent { None } else { audio_graph(source, ops, &timeline, &mains, speed, fade)? };
    Ok(ExportGraphs { video, audio, palette })
}

// The two passes of a GIF, limited in size and frame rate: the first writes the palette, the
// second applies it. The palette exists only after the last frame, so one graph that makes and
// applies it holds every frame in memory. The second output of the first pass only reports progress.
fn gif_graphs(mut graph: Graph, cur: String) -> (String, String) {
    let cur = graph.chain(&cur, &format!("scale='min(iw,{MAX_GIF_DIM})':'min(ih,{MAX_GIF_DIM})':force_original_aspect_ratio=decrease"));
    let cur = graph.chain(&cur, "fps=15");
    let (first, second) = (graph.label(), graph.label());
    let picture = graph.finish();
    (
        format!("{picture};[{cur}]split[{first}][{second}];[{first}]palettegen=stats_mode=diff[vout];[{second}]null[vtick]"),
        format!("{picture};[{cur}][1:v]paletteuse=dither=bayer[vout]"),
    )
}

// A whole recording as a GIF, with no edits.
pub(crate) fn plain_gif_graphs() -> ExportGraphs {
    let (palette, video) = gif_graphs(Graph::new('v'), "0:v".to_owned());
    ExportGraphs { video: Some(video), audio: None, palette: Some(palette) }
}

// The frame rate the picture is forced to.
fn output_fps(source: &GraphSource) -> f64 {
    if source.fps > 0.0 { (source.fps * 1000.0).round() / 1000.0 } else { 30.0 }
}

// Picture and sound are joined separately, so every piece must have its planned length: a
// picture that starts late or ends early holds its first or last frame, for at most the whole
// length; the trim behind it takes the piece out.
fn held_picture(fps: &str, duration_ms: f64) -> String {
    format!("fps={fps}:start_time=0,tpad=stop_mode=clone:stop_duration={}", secs(duration_ms))
}

fn video_timeline(graph: &mut Graph, timeline: &Timeline<'_>, mains: &[Range], source: &GraphSource) -> String {
    // Normalize variable frame rate before trimming so the pieces track their audio.
    let fps = if source.fps > 0.0 { rounded_number(source.fps, 3) } else { "30".to_owned() };
    let initial = graph.label();
    // concat refuses segments whose pixel aspect differs, so with an inserted section every segment is
    // labelled with the recording's own, and the section is fitted into the shape the recording is shown in.
    let aspect = source.sar.filter(|&(num, den)| num > 0 && den > 0 && num != den);
    let sar = aspect.map_or_else(|| "1".to_owned(), |(num, den)| format!("{num}/{den}:max=65535"));
    let shown = aspect.map_or(u64::from(source.width), |(num, den)| {
        ((u64::from(source.width) * u64::from(num) + u64::from(den) / 2) / u64::from(den)).max(1)
    });
    let inserted = timeline.entries.iter().any(|entry| matches!(entry, Entry::Clip(_)));
    let relabel = if inserted { format!(",setsar={sar}") } else { String::new() };
    // pad rounds down to even in subsampled formats, which fails for an odd-sized recording.
    let odd = source.width % 2 == 1 || source.height % 2 == 1 || shown % 2 == 1;
    let (unsampled, resampled) = if odd { ("format=yuv444p,", ",format=yuv420p") } else { ("", "") };
    let steady = held_picture(&fps, source.duration_ms);
    let splits = if mains.len() > 1 {
        graph.split("0:v", &format!("{steady},split"), mains.len())
    } else {
        Vec::new()
    };
    let main_labels: Vec<_> = mains.iter().enumerate().map(|(i, seg)| {
        let fps_filter = if splits.is_empty() { format!("{steady},") } else { String::new() };
        let input = splits.get(i).map_or("0:v", String::as_str);
        graph.chain(input, &format!("{fps_filter}trim=start={}:end={},setpts=PTS-STARTPTS{relabel}", secs(seg.start_ms), secs(seg.end_ms)))
    }).collect();
    let mut main_labels = main_labels.into_iter();
    let labels: Vec<_> = timeline.entries.iter().map(|entry| match entry {
        Entry::Main(_) => main_labels.next().expect("label for every main segment"),
        Entry::Clip(clip) => {
            let input = graph.label();
            let out = graph.label();
            let path = path_arg(&clip.path);
            graph.push(format!("movie='{path}'[{input}]"));
            let turned = turned_movie(graph, input, clip.rot_quarters);
            let GraphSource { width: w, height: h, .. } = source;
            // A clip with non-square pixels is stretched to its shown width first, whatever the
            // recording has; a square one passes unchanged.
            let squeeze = aspect.map_or(String::new(), |_| format!(",scale={w}:{h}"));
            let length = secs(clip.duration_ms);
            let shift = clip.shift_from_file_start("setpts");
            let held = held_picture(&fps, clip.duration_ms);
            graph.push(format!("[{turned}]{shift}{held},trim=duration={length},scale=iw*sar:ih,scale={shown}:{h}:force_original_aspect_ratio=decrease,{unsampled}pad={shown}:{h}:(ow-iw)/2:(oh-ih)/2:color=black{squeeze}{resampled},setsar={sar},setpts=PTS-STARTPTS[{out}]"));
            out
        }
    }).collect();
    graph.concat(&labels, "v=1:a=0").unwrap_or_else(|| {
        graph.push(format!("[0:v]fps={fps},trim=start=0:end=0,setpts=PTS-STARTPTS[{initial}]"));
        initial
    })
}

fn crop_filter(rect: Rect) -> String {
    let Rect { x, y, w, h } = rect;
    format!("crop={w}:{h}:{x}:{y}")
}

fn rounded_number(value: f64, places: usize) -> String {
    let result = fixed(value, places);
    let result = result.trim_end_matches('0').trim_end_matches('.');
    if result == "-0" { "0".to_owned() } else { result.to_owned() }
}

fn video_overlay(
    graph: &mut Graph, mut cur: String, op: &EditOp, source: &GraphSource, timeline: &Timeline<'_>, picture: Rect,
    fonts_dir: &str,
) -> String {
    let Some(timing) = op.overlay_timing() else { return cur };
    let (start, end) = match op {
        EditOp::Video(video) if video.missing => return cur,
        EditOp::Video(video) => timeline.video_window(video),
        _ => timeline.window(timing.range),
    };
    let Some(enable) = enable(start, end) else { return cur };
    // Nothing of an overlay file may outlast its window: the export runs until the longest input ends.
    let cut = format!("trim=end={}", secs(end));
    match op {
        EditOp::Image { rect: Rect { x, y, w, h }, path, opacity, rot_quarters, animated, .. } => {
            let input = graph.label();
            let path = path_arg(path);
            let alpha = fixed(opacity.unwrap_or(100.0).clamp(5.0, 100.0) / 100.0, 2);
            graph.push(format!("movie='{path}'[{input}]"));
            // A phone photo is stored sideways with a tag the movie source does not apply.
            let upright = turned_movie(graph, input, *rot_quarters);
            let look = format!("scale={w}:{h},format=rgba,colorchannelmixer=aa={alpha}");
            // A moving picture starts over for as long as it shows. The loop has no end of its
            // own, so the cut has to come after it, and it holds its frames in memory, so they
            // are scaled behind it.
            let steps = if *animated {
                format!("loop=loop=-1:size=32767,setpts=PTS-STARTPTS+{}/TB,{cut},{look}", secs(start))
            } else {
                format!("{cut},{look}")
            };
            let scaled = graph.chain(&upright, &steps);
            cur = graph.chain(&format!("{cur}][{scaled}"), &format!("overlay={x}:{y}:{enable}"));
        }
        EditOp::Video(video) => {
            let Rect { x, y, w, h } = video.rect;
            let input = graph.label();
            let scaled = graph.label();
            let out = graph.label();
            let path = path_arg(&video.path);
            let passes = repeat(video, start, end);
            let loops = passes.map_or_else(String::new, |(_, passes)| format!(":loop={passes}"));
            let alpha = fixed(video.opacity.unwrap_or(100.0).clamp(5.0, 100.0) / 100.0, 2);
            graph.push(format!("movie='{path}'{loops}[{input}]"));
            let turned = turned_movie(graph, input, video.rot_quarters);
            let offset = secs(start);
            // The picture keeps its place on the file's clock, as the sound does: a track that starts
            // late shows late. Read again, a file starts its timestamps over, so each step back
            // adds one pass. No frame is held for it.
            let zero = from_file_start(video.file_start_s, "setpts");
            let timed = passes.map_or_else(
                || format!("setpts=PTS+{offset}/TB"),
                |(pass, _)| format!("setpts='st(0,ld(0)+lt(PTS,PREV_INPTS));PTS+ld(0)*{}/TB+{offset}/TB'", fixed(pass, 6)),
            );
            graph.push(format!("[{turned}]{zero}{timed},{cut},scale=iw*sar:ih,scale={w}:{h}:force_original_aspect_ratio=decrease,pad={w}:{h}:(ow-iw)/2:(oh-ih)/2:color=black,format=rgba,colorchannelmixer=aa={alpha}[{scaled}]"));
            graph.push(format!("[{cur}][{scaled}]overlay={x}:{y}:{enable}[{out}]"));
            cur = out;
        }
        EditOp::Frame { rect: Rect { x, y, w, h }, color, thickness, opacity, style, .. } => {
            let opacity = opacity.unwrap_or(100.0);
            let ink = color.ff(opacity);
            cur = graph.chain(&cur, &format!("drawbox=x={x}:y={y}:w={w}:h={h}:color={ink}:t={thickness}:{enable}"));
            match style {
                FrameStyle::Double => {
                    let gap = thickness * 2.0;
                    cur = graph.chain(&cur, &format!("drawbox=x={}:y={}:w={}:h={}:color={ink}:t={thickness}:{enable}",
                        x + gap, y + gap, (w - 2.0 * gap).max(2.0), (h - 2.0 * gap).max(2.0)));
                }
                FrameStyle::Soft => {
                    let halo = thickness * 3.0;
                    // A halo past the edge of the picture would be cut off, so there it turns inward.
                    let outside = x - halo < picture.x || y - halo < picture.y
                        || x + w + halo > picture.x + picture.w || y + h + halo > picture.y + picture.h;
                    let (hx, hy, hw, hh) = if outside {
                        (x + thickness, y + thickness, (w - 2.0 * thickness).max(2.0), (h - 2.0 * thickness).max(2.0))
                    } else {
                        (x - halo, y - halo, w + 2.0 * halo, h + 2.0 * halo)
                    };
                    cur = graph.chain(&cur, &format!("drawbox=x={hx}:y={hy}:w={hw}:h={hh}:color={}:t={halo}:{enable}",
                        color.ff(opacity * 0.4)));
                }
                FrameStyle::Solid => {}
            }
        }
        EditOp::Text { x, y, font_px, font, color, text, outline_px, back, .. } => {
            let font = font_path(fonts_dir, font.as_deref());
            let background = match back {
                TextBack::Plate => format!(":box=1:boxcolor=black@0.5:boxborderw={}", round(font_px / 4.0).max(4.0)),
                TextBack::Outline => format!(":borderw={}:bordercolor={}", outline_px.filter(|w| *w != 0.0).unwrap_or(3.0), color.outline()),
                TextBack::None => String::new(),
            };
            let ink = color.ff(100.0);
            // Captions can contain literal percent characters.
            cur = graph.chain(&cur, &format!("drawtext=fontfile='{font}':x={x}:y={y}:y_align=font:fontsize={font_px}:fontcolor={ink}:expansion=none{background}:{enable}:text='{}'", text_arg(text)));
        }
        EditOp::Pixelate { rect, block_px, shape, .. } => {
            // It hides something, so it starts with the frame the mark was set in, as the preview
            // does, and a little below it: the window is written in whole milliseconds.
            let fps = output_fps(source);
            let step = 1000.0 / fps / timeline.rate;
            let marked = timing.range.start_ms.clamp(0.0, timeline.source_ms);
            let from = timeline.frame_start_ms(marked, fps) - (step / 2.0).min(1.0);
            let enable = format!("enable='{}'", between(from.min(start).max(0.0), end));
            cur = pixelate(graph, &cur, *rect, *block_px, shape, &enable);
        }
        EditOp::Spotlight { rect, dim, shape, .. } => {
            cur = spotlight(graph, &cur, *rect, *dim, shape, &enable);
        }
        EditOp::Keys(op) => {
            for filter in keys::filters(op, source, timeline, fonts_dir, &enable) {
                cur = graph.chain(&cur, &filter);
            }
        }
        _ => {}
    }
    cur
}

fn shape_mask(rect: Rect, shape: &Shape) -> Option<String> {
    let Rect { w, h, .. } = rect;
    let expression = match shape {
        Shape::Rect => return None,
        Shape::Ellipse => "255*lte(pow((X-W/2+0.5)/(W/2),2)+pow((Y-H/2+0.5)/(H/2),2),1)".to_owned(),
        Shape::Round => {
            let r = round(w.min(h) / 6.0).max(2.0);
            format!("255*lte(pow(max(0,max({r}-X,X-(W-1-{r}))),2)+pow(max(0,max({r}-Y,Y-(H-1-{r}))),2),{})", r * r)
        }
    };
    // One looped mask avoids recomputing the shape for every frame.
    Some(format!("color=c=black:s={w}x{h}:d=1,format=gray,geq=lum='{expression}',loop=loop=-1:size=1"))
}

fn pixelate(graph: &mut Graph, cur: &str, rect: Rect, block_px: f64, shape: &Shape, enable: &str) -> String {
    let Rect { x, y, w, h } = rect;
    let a = graph.label();
    let b = graph.label();
    let small = graph.label();
    let out = graph.label();
    let mask = shape_mask(rect, shape);
    let alpha = if mask.is_some() { ",format=yuva420p" } else { "" };
    let crop = crop_filter(rect);
    let small_w = round(w / block_px).max(1.0);
    let small_h = round(h / block_px).max(1.0);
    graph.push(format!("[{cur}]split[{a}][{b}]"));
    graph.push(format!("[{b}]{crop},scale={small_w}:{small_h},scale={w}:{h}:flags=neighbor{alpha}[{small}]"));
    let (shown, shortest) = if let Some(mask) = mask {
        let matte = graph.label();
        graph.push(format!("{mask}[{matte}]"));
        (graph.chain(&format!("{small}][{matte}"), "alphamerge"), ":shortest=1")
    } else {
        (small, "")
    };
    graph.push(format!("[{a}][{shown}]overlay={x}:{y}{shortest}:{enable}[{out}]"));
    out
}

fn spotlight(graph: &mut Graph, cur: &str, rect: Rect, dim: f64, shape: &Shape, enable: &str) -> String {
    let a = graph.label();
    let b = graph.label();
    let clear = graph.label();
    let dark = graph.label();
    let out = graph.label();
    let crop = crop_filter(rect);
    let Rect { x, y, .. } = rect;
    graph.push(format!("[{cur}]split[{a}][{b}]"));
    let shortest = if let Some(mask) = shape_mask(rect, shape) {
        let region = graph.label();
        let matte = graph.label();
        graph.push(format!("[{b}]{crop},format=yuva420p[{region}]"));
        graph.push(format!("{mask}[{matte}]"));
        graph.push(format!("[{region}][{matte}]alphamerge[{clear}]"));
        ":shortest=1"
    } else {
        graph.push(format!("[{b}]{crop}[{clear}]"));
        ""
    };
    graph.push(format!("[{a}]drawbox=x=0:y=0:w=iw:h=ih:color=black@{}:t=fill:{enable}[{dark}]", fixed(dim, 2)));
    graph.push(format!("[{dark}][{clear}]overlay={x}:{y}{shortest}:{enable}[{out}]"));
    out
}

fn audio_graph(
    source: &GraphSource, ops: &[EditOp], timeline: &Timeline<'_>, mains: &[Range],
    speed: Option<(f64, Option<bool>)>, fade: Option<(f64, f64)>,
) -> Result<Option<String>, String> {
    let mut tracks: Vec<_> = [("0:a:0", source.sys), ("0:a:1", source.mic)].into_iter()
        .filter_map(|(input, track)| track.map(|track| (Some(input), track))).collect();
    let overlays: Vec<_> = ops.iter().filter_map(|op| match op {
        EditOp::Video(video) if !video.missing && video.has_audio && video.volume.unwrap_or_default() > 0.0 => Some(video),
        _ => None,
    }).collect();
    let clip_sound = timeline.entries.iter().any(|entry| matches!(entry, Entry::Clip(clip) if clip.has_audio));
    if tracks.is_empty() && overlays.is_empty() && !clip_sound {
        return Ok(None);
    }
    // Carry clip sound on one audible track. If every recorded track is silent, give it a
    // dedicated track so the recorded mute or zero volume does not mute the inserted clip.
    let clip_host = clip_sound.then(|| {
        tracks.iter().position(|(_, track)| !track.mute && track.vol > 0.0).unwrap_or_else(|| {
            tracks.push((None, AudioTrack { mute: false, vol: 100.0 }));
            tracks.len() - 1
        })
    });
    let (rate, pitch) = speed.unwrap_or((1.0, None));
    let adjusted_speed = (rate - 1.0).abs() > 0.001;
    let touched = timeline.trimmed(mains) || adjusted_speed || fade.is_some() || tracks.len() > 1
        || tracks.iter().any(|(_, track)| track.mute || track.vol != 100.0) || !overlays.is_empty();
    if !touched {
        return Ok(None);
    }

    let mut graph = Graph::new('a');
    let mut outs = Vec::new();
    for (i, (input, state)) in tracks.into_iter().enumerate() {
        let Some(mut cur) = audio_timeline(&mut graph, timeline, mains, input, Some(i) == clip_host) else {
            return Err("invalid export timeline".to_owned());
        };
        let gain = if state.mute { 0.0 } else { state.vol.clamp(0.0, 200.0) / 100.0 };
        cur = graph.chain(&cur, &format!("volume={}", fixed(gain, 2)));
        if adjusted_speed {
            let filter = if pitch == Some(false) {
                format!("aresample=48000,asetrate=48000*{},aresample=48000", number(rate))
            } else {
                atempo(rate)
            };
            cur = graph.chain(&cur, &filter);
        }
        for filter in fade_filters(fade, timeline, "afade") {
            cur = graph.chain(&cur, &filter);
        }
        outs.push(cur);
    }

    // Overlay audio follows the same output window as its video, independently of track gain.
    for video in overlays {
        let (start, end) = timeline.video_window(video);
        if end <= start {
            continue;
        }
        let input = graph.label();
        let path = path_arg(&video.path);
        // Each pass is filled with silence up to the picture's length or cut there, so a late or
        // short or long sound track stays in step with the picture in every pass.
        let passes = repeat(video, start, end).map_or_else(String::new, |(pass, passes)| {
            let size = round(pass * 48000.0);
            format!("apad,atrim=end_sample={size},asetpts=N/SR/TB,aloop=loop={}:size={size},asetpts=N/SR/TB,", passes - 1.0)
        });
        let delay = round(start).max(0.0);
        let duration = secs(end - start);
        let gain = fixed(video.volume.unwrap_or_default().clamp(0.0, 200.0) / 100.0, 2);
        graph.push(format!("amovie='{path}'[{input}]"));
        let from_zero = from_file_start(video.file_start_s, "asetpts");
        let mut cur = graph.chain(&input, &format!("aresample=48000,aformat=channel_layouts=stereo,{from_zero}{FROM_ZERO},{passes}atrim=0:{duration},asetpts=PTS-STARTPTS,adelay={delay}|{delay},volume={gain}"));
        // The stream starts at output time 0 (adelay), so the fade lines up with the picture's.
        for filter in fade_filters(fade, timeline, "afade") {
            cur = graph.chain(&cur, &filter);
        }
        outs.push(cur);
    }

    match outs.as_slice() {
        [] => return Ok(None),
        [only] => graph.push(format!("[{only}]anull[aout]")),
        _ => graph.push(format!("{}amix=inputs={}:normalize=0[aout]", pads(&outs), outs.len())),
    }
    Ok(Some(graph.finish()))
}

fn audio_timeline(
    graph: &mut Graph, timeline: &Timeline<'_>, mains: &[Range], input: Option<&str>, clip_host: bool,
) -> Option<String> {
    let splits = input.filter(|_| mains.len() > 1).map(|input| graph.split(input, &format!("{FROM_ZERO},asplit"), mains.len()));
    let mut main_index = 0;
    let labels: Vec<_> = timeline.entries.iter().map(|entry| {
        let out = graph.label();
        let filter = match entry {
            Entry::Main(range) if input.is_some() => {
                let (input, from_zero) = splits.as_ref().map_or_else(
                    || (input.unwrap_or_default(), format!("{FROM_ZERO},")),
                    |splits| (splits[main_index].as_str(), String::new()),
                );
                main_index += 1;
                format!(
                    "[{input}]{from_zero}atrim=start={}:end={},asetpts=PTS-STARTPTS,{PAD_SILENCE},atrim=0:{}",
                    secs(range.start_ms), secs(range.end_ms), secs(range.end_ms - range.start_ms),
                )
            }
            Entry::Main(range) => silence(range.end_ms - range.start_ms),
            Entry::Clip(clip) if clip_host && clip.has_audio => format!(
                "amovie='{}',aresample=48000,aformat=channel_layouts=stereo,{}{FROM_ZERO},{PAD_SILENCE},atrim=0:{}",
                path_arg(&clip.path), clip.shift_from_file_start("asetpts"), secs(clip.duration_ms),
            ),
            Entry::Clip(clip) => silence(clip.duration_ms),
        };
        graph.push(format!("{filter}[{out}]"));
        out
    }).collect();
    graph.concat(&labels, "v=0:a=1")
}

fn silence(duration: f64) -> String {
    format!("anullsrc=channel_layout=stereo:sample_rate=48000,atrim=0:{},asetpts=PTS-STARTPTS", secs(duration))
}

fn atempo(mut rate: f64) -> String {
    // Multiple stages keep the tempo within the range that preserves pitch cleanly.
    let mut stages = Vec::new();
    while rate > 2.0001 {
        stages.push("atempo=2".to_owned());
        rate /= 2.0;
    }
    while rate < 0.4999 {
        stages.push("atempo=0.5".to_owned());
        rate *= 2.0;
    }
    stages.push(format!("atempo={}", rounded_number(rate, 6)));
    stages.join(",")
}
