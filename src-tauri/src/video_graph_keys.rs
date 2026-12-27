use super::{between, font_path, round, text_arg, GraphSource, KeyEvent, KeyPreset, KeysOverlay, Range, Rect, Timeline};
use std::collections::HashMap;

const FULL: &[&[u32]] = &[
    &[0x1b, 0x70, 0x71, 0x72, 0x73, 0x74, 0x75, 0x76, 0x77, 0x78, 0x79, 0x7a, 0x7b],
    &[0xc0, 0x31, 0x32, 0x33, 0x34, 0x35, 0x36, 0x37, 0x38, 0x39, 0x30, 0xbd, 0xbb, 0x08],
    &[0x09, 0x51, 0x57, 0x45, 0x52, 0x54, 0x59, 0x55, 0x49, 0x4f, 0x50, 0xdb, 0xdd],
    &[0x14, 0x41, 0x53, 0x44, 0x46, 0x47, 0x48, 0x4a, 0x4b, 0x4c, 0xba, 0xde, 0x0d],
    &[0x10, 0x5a, 0x58, 0x43, 0x56, 0x42, 0x4e, 0x4d, 0xbc, 0xbe, 0xbf],
    &[0x11, 0x12, 0x20, 0x25, 0x26, 0x27, 0x28],
];
const HALF: &[&[u32]] = &[
    FULL[1],
    &[0x09, 0x51, 0x57, 0x45, 0x52, 0x54, 0x59, 0x55, 0x49, 0x4f, 0x50],
    &[0x41, 0x53, 0x44, 0x46, 0x47, 0x48, 0x4a, 0x4b, 0x4c, 0x0d],
    &[0x10, 0x5a, 0x58, 0x43, 0x56, 0x42, 0x4e, 0x4d, 0x20],
];
const GAME: &[&[u32]] = &[
    &[0x31, 0x32, 0x33, 0x34, 0x35],
    &[0x51, 0x57, 0x45, 0x52],
    &[0x41, 0x53, 0x44, 0x46],
    &[0x10, 0x20, 0x11],
    &[0x25, 0x26, 0x27, 0x28],
];

// The cap of a key: the character the keyboard layout prints on it (`chars`, by the name
// `key_labels` answers with), otherwise the English name. ui/videoKeys.js keeps the same table.
fn label(vk: u32, chars: &HashMap<String, String>) -> String {
    let own = crate::shortcuts::layout_keys()
        .find(|&(_, code)| code == vk)
        .and_then(|(name, _)| chars.get(name))
        .filter(|own| !own.is_empty());
    if let Some(own) = own {
        let upper = own.to_uppercase();
        // "ß" has no single capital.
        return if upper.chars().count() == own.chars().count() { upper } else { own.clone() };
    }
    match vk {
        0x41..=0x5a | 0x30..=0x39 => return char::from(vk as u8).to_string(),
        0x60..=0x69 => return format!("Num {}", vk - 0x60),
        0x70..=0x87 => return format!("F{}", vk - 0x6f),
        0x08 => "Back",
        0x09 => "Tab",
        0x0d => "Enter",
        0x10 | 0xa0 | 0xa1 => "Shift",
        0x11 | 0xa2 | 0xa3 => "Ctrl",
        0x12 | 0xa4 | 0xa5 => "Alt",
        0x13 => "Pause",
        0x14 => "Caps",
        0x1b => "ESC",
        0x20 => "Space",
        0x21 => "PgUp",
        0x22 => "PgDn",
        0x23 => "End",
        0x24 => "Home",
        0x25 => "←",
        0x26 => "↑",
        0x27 => "→",
        0x28 => "↓",
        0x2c => "PrtSc",
        0x2d => "Ins",
        0x2e => "Del",
        0x5b | 0x5c => "Win",
        0x5d => "Menu",
        0x6a => "Num *",
        0x6b => "Num +",
        0x6c => "Num ,",
        0x6d => "Num -",
        0x6e => "Num .",
        0x6f => "Num /",
        0x90 => "NumLk",
        0x91 => "ScrLk",
        0xad => "Mute",
        0xae => "Vol -",
        0xaf => "Vol +",
        0xb0 => "Next",
        0xb1 => "Prev",
        0xb2 => "Stop",
        0xb3 => "Play",
        0xba => ";",
        0xbb => "=",
        0xbc => ",",
        0xbd => "-",
        0xbe => ".",
        0xbf => "/",
        0xc0 => "\u{60}",
        0xdb => "[",
        0xdc => "\\",
        0xdd => "]",
        0xde => "'",
        0xe2 => "\\",
        _ => return format!("#{vk}"),
    }.to_owned()
}

fn general_key(vk: u32) -> u32 {
    match vk {
        0xa0 | 0xa1 => 0x10,
        0xa2 | 0xa3 => 0x11,
        0xa4 | 0xa5 => 0x12,
        _ => vk,
    }
}

fn key_spans(events: &[KeyEvent], vk: u32, hold: f64) -> Vec<(f64, f64)> {
    let mut down = None;
    let mut spans = Vec::new();
    for event in events.iter().filter(|event| general_key(event.vk) == vk) {
        if event.down {
            down.get_or_insert(event.t_ms);
        } else if let Some(start) = down.take() {
            spans.push((start, event.t_ms + hold));
        }
    }
    if let Some(start) = down {
        spans.push((start, events.last().map_or(start, |event| event.t_ms) + hold));
    }
    spans
}

fn pressed_spans(events: &[KeyEvent], hold: f64) -> Vec<(u32, f64, f64)> {
    let mut down = HashMap::new();
    let mut spans = Vec::new();
    for (index, event) in events.iter().enumerate() {
        if event.down {
            down.entry(event.vk).or_insert((index, event.t_ms));
        } else if let Some((_, start)) = down.remove(&event.vk) {
            spans.push((event.vk, start, event.t_ms + hold));
        }
    }
    // Equal start times retain the event order, including keys still down at the end.
    let end = events.last().map_or(0.0, |event| event.t_ms) + hold;
    let mut open: Vec<_> = down.into_iter().collect();
    open.sort_by_key(|(_, (index, _))| *index);
    spans.extend(open.into_iter().map(|(vk, (_, start))| (vk, start, end)));
    spans.sort_by(|a, b| a.1.total_cmp(&b.1));
    spans
}

// ffmpeg refuses an expression nested deeper than about a hundred levels, and every term of a
// flat sum adds one, so a long list is split into bracketed halves.
fn sum(terms: &[String]) -> String {
    if terms.len() <= 16 {
        return terms.join("+");
    }
    let (left, right) = terms.split_at(terms.len() / 2);
    format!("({})+({})", sum(left), sum(right))
}

// Puts a press on top of what its row already shows. Presses arrive in start order, so only the
// newest pieces of the row can reach into it.
fn show(row: &mut Vec<(f64, f64, String)>, start: f64, end: f64, label: String) {
    let mut under = Vec::new();
    while row.last().is_some_and(|piece| piece.1 > start) {
        under.extend(row.pop());
    }
    under.reverse();
    row.extend(under.iter().filter(|piece| piece.0 < start).map(|piece| (piece.0, start, piece.2.clone())));
    row.push((start, end, label));
    row.extend(under.into_iter().filter(|piece| piece.1 > end).map(|piece| (piece.0.max(end), piece.1, piece.2)));
}

fn keys_enable(timeline: &Timeline<'_>, range: Range, spans: impl IntoIterator<Item = (f64, f64)>) -> Option<String> {
    let spans: Vec<_> = spans.into_iter().filter_map(|(start, end)| {
        let start = start.max(range.start_ms);
        let end = end.min(range.end_ms);
        if end <= start {
            return None;
        }
        let start = timeline.out_ms(start, false);
        let end = timeline.out_ms(end, true);
        // A press removed by a cut must stay dark at the frame on the cut boundary.
        (end > start).then(|| between(start, end))
    }).collect();
    (!spans.is_empty()).then(|| format!("enable='{}'", sum(&spans)))
}

pub(super) fn filters(
    op: &KeysOverlay, source: &GraphSource, timeline: &Timeline<'_>, fonts_dir: &str, enable: &str,
) -> Vec<String> {
    let mut filters = Vec::new();
    let (events, hold) = source.key_sidecar.as_ref().map_or((&[][..], 400.0), |sidecar| {
        (sidecar.events.as_slice(), sidecar.hold_ms.filter(|hold| *hold != 0.0).unwrap_or(400.0))
    });
    let font = font_path(fonts_dir, source.keys_font.as_deref());
    let opacity = op.opacity.unwrap_or(100.0);
    let active = op.active_color.ff(opacity);
    let Rect { x, y, w, h } = op.rect;
    let range = op.timing.range;
    if matches!(op.preset, KeyPreset::Pressed) {
        let slots = (h / 28.0).floor().clamp(1.0, 4.0) as usize;
        let row_h = h / slots as f64;
        let mut slot_ends = vec![f64::NEG_INFINITY; slots];
        let mut rows = vec![Vec::new(); slots];
        for (vk, start, end) in pressed_spans(events, hold) {
            // Reuse the first slot on overflow so a crowded recording still shows every key.
            let slot = slot_ends.iter().position(|slot_end| *slot_end <= start).unwrap_or(0);
            slot_ends[slot] = end;
            show(&mut rows[slot], start, end, label(vk, &source.key_chars));
        }
        // One box and caption per row and key, however often it was pressed: every filter costs
        // memory and time, and a long typing recording holds thousands of presses.
        let mut shown = Vec::new();
        let mut index = HashMap::new();
        for (slot, row) in rows.into_iter().enumerate() {
            for (start, end, label) in row {
                let at = *index.entry((slot, label.clone())).or_insert_with(|| {
                    shown.push((slot, label, Vec::<(f64, f64)>::new()));
                    shown.len() - 1
                });
                shown[at].2.push((start, end));
            }
        }
        shown.sort_by(|a, b| a.2[0].0.total_cmp(&b.2[0].0));
        for (slot, label, spans) in shown {
            let Some(enable) = keys_enable(timeline, range, spans) else { continue };
            let y = round(y + slot as f64 * row_h);
            let h = (round(row_h) - 4.0).max(12.0);
            let font_size = round(h * 0.6).max(10.0);
            filters.push(format!("drawbox=x={x}:y={y}:w={w}:h={h}:color={active}:t=fill:{enable}"));
            filters.push(format!("drawtext=fontfile='{font}':x={}:y={}:y_align=font:fontsize={font_size}:fontcolor=0xffffff@1.00:expansion=none:{enable}:text='{}'",
                x + 8.0, y + round(h / 10.0), text_arg(&label)));
        }
        return filters;
    }

    let custom = [op.keys.as_slice()];
    let rows = match op.preset {
        KeyPreset::Full => FULL,
        KeyPreset::Half => HALF,
        KeyPreset::Game => GAME,
        KeyPreset::Custom => &custom,
        KeyPreset::Pressed => unreachable!(),
    };
    let max_cols = rows.iter().map(|row| row.len()).max().unwrap_or_default();
    if max_cols == 0 {
        return filters;
    }
    let color = op.color.ff(opacity);
    let cell_w = w / max_cols as f64;
    let cell_h = h / rows.len() as f64;
    let key_w = (round(cell_w) - 2.0).max(1.0);
    let key_h = (round(cell_h) - 2.0).max(1.0);
    for (i, row) in rows.iter().enumerate() {
        let key_y = round(y + i as f64 * cell_h);
        let left = x + (w - row.len() as f64 * cell_w) / 2.0;
        for (j, &vk) in row.iter().enumerate() {
            let key_x = round(left + j as f64 * cell_w);
            let geometry = format!("x={key_x}:y={key_y}:w={key_w}:h={key_h}");
            filters.push(format!("drawbox={geometry}:color={color}:t=2:{enable}"));
            if let Some(enable) = keys_enable(timeline, range, key_spans(events, vk, hold)) {
                filters.push(format!("drawbox={geometry}:color={active}:t=fill:{enable}"));
            }
            let label = label(vk, &source.key_chars);
            let by_width = (key_w / (label.encode_utf16().count() as f64 * 0.6 + 0.4)).floor();
            let font_size = round(key_h * 0.4).min(by_width).max(6.0);
            filters.push(format!("drawtext=fontfile='{font}':x={key_x}+({key_w}-text_w)/2:y={key_y}+({key_h}-text_h)/2:fontsize={font_size}:fontcolor={color}:expansion=none:{enable}:text='{}'", text_arg(&label)));
        }
    }
    filters
}
