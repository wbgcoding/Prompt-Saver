use super::*;

// True when the text, after any leading apostrophes, starts with a formula character. The
// exporter adds one apostrophe to such a cell and the importer removes exactly one, so text
// that already begins with `'-` or `'@` survives the round trip.
pub(crate) fn starts_with_guarded_char(s: &str) -> bool {
    matches!(s.trim_start_matches('\'').as_bytes().first(), Some(b'=' | b'+' | b'-' | b'@' | b'\t' | b'\r'))
}

pub(crate) fn csv_cell(s: &str) -> String {
    // CSV formula injection: a cell starting with =, +, -, @ or a tab is read as a
    // formula by Excel/LibreOffice once reopened: CSV-quoting only protects the
    // CSV syntax, not spreadsheet evaluation. A leading single quote forces text.
    let needs_prefix = starts_with_guarded_char(s);
    let s = if needs_prefix { format!("'{s}") } else { s.to_string() };
    format!("\"{}\"", s.replace('"', "\"\""))
}

// One CSV row: every cell guarded and joined with ';'.
pub(crate) fn csv_row(cells: &[&str]) -> String {
    cells.iter().map(|c| csv_cell(c)).collect::<Vec<_>>().join(";")
}

// Joins/splits a rotating prompt's entries for every text-based export format (CSV cell,
// TXT body, Markdown-sync body) with one marker. Not a bare "---": to_txt joins different
// prompts on "\n\n---\n\n" and prompt_to_md's header is bounded by bare "---" lines, so one
// inside a body would be ambiguous. An HTML-comment marker collides with neither and reads
// as generated to someone editing the Markdown-sync file by hand.
pub(crate) const VARIANT_SEP: &str = "\n<!-- next -->\n";

// Line breaks as the app stores them. A Windows or old Mac break would hide a separator line
// from the text formats, which compare whole lines.
pub(crate) fn unix_line_breaks(text: &str) -> String {
    text.replace("\r\n", "\n").replace('\r', "\n")
}

// A marker line inside an entry is escaped line by line: one more backslash after "<!-- ",
// so it never equals the marker. The escape is exactly reversible for any number of
// backslashes, and for marker lines that follow each other (a substring replace would let
// two neighbours share their newline and escape only the first).
pub(crate) fn variant_marker_backslashes(line: &str) -> Option<usize> {
    let inner = line.strip_prefix("<!-- ")?.strip_suffix("next -->")?;
    inner.chars().all(|c| c == '\\').then_some(inner.len())
}

// Puts another number of backslashes on every marker line. A row stored with Windows line
// breaks keeps a CR at the end of each line, which stays where it is.
fn shift_variant_markers(entry: &str, shift: impl Fn(usize) -> Option<usize>) -> String {
    entry
        .split('\n')
        .map(|line| {
            let bare = line.trim_end_matches('\r');
            match variant_marker_backslashes(bare).and_then(&shift) {
                Some(n) => format!("<!-- {}next -->{}", "\\".repeat(n), &line[bare.len()..]),
                None => line.to_string(),
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
}

pub(crate) fn escape_variant_markers(entry: &str) -> String {
    shift_variant_markers(entry, |n| Some(n + 1))
}

pub(crate) fn unescape_variant_markers(entry: &str) -> String {
    shift_variant_markers(entry, |n| n.checked_sub(1))
}

pub(crate) fn join_variants(text: &str, variants: &[String]) -> String {
    // Escaped even with no further entries: a single text that contains the marker
    // verbatim must not come back split in two.
    // A CR at the very end would pair with the newline that follows and lose a line break.
    let escape = |entry: &str| {
        if entry.ends_with('\r') {
            escape_variant_markers(&unix_line_breaks(entry))
        } else {
            escape_variant_markers(entry)
        }
    };
    if variants.is_empty() {
        return escape(text);
    }
    std::iter::once(escape(text))
        .chain(variants.iter().map(|s| escape(s)))
        .collect::<Vec<_>>()
        .join(VARIANT_SEP)
}

pub(crate) fn split_variants(joined: &str) -> (String, Vec<String>) {
    // A separator is a marker line with a newline on both sides, so a marker at the very start
    // or end of the text is plain content, as before.
    let lines: Vec<&str> = joined.split('\n').collect();
    let last = lines.len() - 1;
    let mut parts: Vec<Vec<&str>> = vec![Vec::new()];
    for (i, line) in lines.iter().enumerate() {
        if *line == "<!-- next -->" && i > 0 && i < last {
            parts.push(Vec::new());
        } else if let Some(cur) = parts.last_mut() {
            cur.push(line);
        }
    }
    let mut parts = parts.into_iter().map(|p| unescape_variant_markers(&p.join("\n")));
    let text = parts.next().unwrap_or_default();
    (text, parts.collect())
}

// ---- Static placeholder resolution (export, Markdown sync) ----
// A background write (export, Markdown sync folder) cannot show the fill-in dialog, so it
// resolves the dialog's priority minus the interactive step: a remembered value, then the
// text's own {?name=default}, then blank. The raw {?...} markup never leaks into an export or
// someone else's Markdown folder. A dynamic name ({?@date}, {?@uuid}, ...) stays as written:
// its value only exists at the moment of copy.
pub(crate) fn parse_ui_text_map(settings: &Settings, key: &str) -> HashMap<String, String> {
    let raw = if is_state_text_key(key) { settings.state_text(key) } else { settings.ui_texts.get(key).map(String::as_str) };
    raw.and_then(|s| serde_json::from_str::<HashMap<String, String>>(s).ok()).unwrap_or_default()
}

// Same token shape as the frontend's VAR_RE: `{?` + a body that starts with a
// letter, digit, `_` or `@`, holds no `}` or newline and is at most 200
// characters, + `}`. Returns (start, end, trimmed body) triples in source
// order, char-indexed and non-overlapping.
pub(crate) fn find_var_tokens(text: &str) -> Vec<(usize, usize, String)> {
    let chars: Vec<char> = text.chars().collect();
    let n = chars.len();
    let mut out = Vec::new();
    let mut i = 0usize;
    while i + 3 <= n {
        if chars[i] == '{'
            && chars.get(i + 1) == Some(&'?')
            && chars.get(i + 2).is_some_and(|c| c.is_alphanumeric() || *c == '_' || *c == '@')
        {
            let body_start = i + 2;
            let mut j = body_start;
            let mut found_end = None;
            while j < n && j - body_start <= 200 {
                if chars[j] == '}' {
                    if j > body_start && j - body_start <= 200 {
                        found_end = Some(j);
                    }
                    break;
                }
                if chars[j] == '\n' {
                    break;
                }
                j += 1;
            }
            if let Some(end) = found_end {
                let body: String = chars[body_start..end].iter().collect();
                out.push((i, end + 1, body.trim().to_string()));
                i = end + 1;
                continue;
            }
        }
        i += 1;
    }
    out
}

// The retired spelling `{#{` + body + `}#}`, kept only so the one-time upgrade (store_upgrade.rs
// `upgrade_placeholders`) can find what to rewrite. Same return shape as find_var_tokens.
pub(crate) fn find_old_var_tokens(text: &str) -> Vec<(usize, usize, String)> {
    let chars: Vec<char> = text.chars().collect();
    let n = chars.len();
    let mut out = Vec::new();
    let mut i = 0usize;
    while i + 3 <= n {
        if chars[i] == '{' && chars.get(i + 1) == Some(&'#') && chars.get(i + 2) == Some(&'{') {
            let body_start = i + 3;
            let mut j = body_start;
            let mut found_end = None;
            while j < n && j - body_start <= 200 {
                if chars.get(j) == Some(&'}') && chars.get(j + 1) == Some(&'#') && chars.get(j + 2) == Some(&'}') {
                    found_end = Some(j);
                    break;
                }
                if chars[j] == '}' || chars[j] == '\n' {
                    break;
                }
                j += 1;
            }
            if let Some(end) = found_end {
                let body: String = chars[body_start..end].iter().collect();
                out.push((i, end + 3, body.trim().to_string()));
                i = end + 3;
                continue;
            }
        }
        i += 1;
    }
    out
}

// name, options (the choice list, empty for a plain variable) and default, split like the
// frontend's parseVar: a bar starts the option list, an equals sign before it (or before
// the whole token with no bar) sets the default. A bar with no usable options falls back to
// a plain variable.
pub(crate) fn parse_var_token(token: &str) -> (String, Vec<String>, String) {
    let raw = token.trim();
    let (name_part, options): (&str, Vec<String>) = match raw.find('|') {
        Some(bar) => {
            let opts: Vec<String> = raw[bar + 1..]
                .split(',')
                .map(|o| o.trim().to_string())
                .filter(|o| !o.is_empty())
                .collect();
            (&raw[..bar], opts)
        }
        None => (raw, Vec::new()),
    };
    let (name, default) = match name_part.find('=') {
        Some(eq) => (name_part[..eq].trim().to_string(), name_part[eq + 1..].trim().to_string()),
        None => (name_part.trim().to_string(), String::new()),
    };
    if name.is_empty() || (options.is_empty() && raw.contains('|')) {
        (raw.to_string(), Vec::new(), String::new())
    } else {
        (name, options, default)
    }
}

// A name written as @name, with a name from DYN_NAMES (the list the frontend keeps
// in step), is a reserved dynamic variable (date, uuid, the clipboard, ...),
// meaningful only at the moment of copy. Any other @word is an ordinary variable.
pub(crate) fn is_dyn_var_name(name: &str) -> bool {
    name.strip_prefix('@').is_some_and(|rest| DYN_NAMES.contains(&rest))
}

pub(crate) fn resolve_static_vars(text: &str, remembered: &HashMap<String, String>) -> String {
    let tokens = find_var_tokens(text);
    if tokens.is_empty() {
        return text.to_string();
    }
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::with_capacity(text.len());
    let mut cursor = 0usize;
    for (start, end, body) in tokens {
        out.extend(chars[cursor..start].iter().copied());
        let (name, options, default) = parse_var_token(&body);
        if name.is_empty() || is_dyn_var_name(&name) {
            out.extend(chars[start..end].iter().copied()); // left exactly as written
        } else if options.is_empty() {
            let value = remembered.get(&name).cloned().unwrap_or(default);
            out.push_str(&value);
        } else {
            let remembered_pick = remembered.get(&name).cloned().filter(|v| options.contains(v));
            let default_pick = if options.contains(&default) { Some(default.clone()) } else { None };
            let pick = remembered_pick.or(default_pick).unwrap_or_else(|| options[0].clone());
            out.push_str(&pick);
        }
        cursor = end;
    }
    out.extend(chars[cursor..].iter().copied());
    out
}

// Resolves a prompt's text and every rotating-entry variant the same way, for a caller
// about to export or sync it (never the live prompt).
pub(crate) fn resolved_for_export(p: &Prompt, remembered: &HashMap<String, String>) -> Prompt {
    let mut rp = p.clone();
    rp.text = resolve_static_vars(&rp.text, remembered);
    rp.variants = rp.variants.iter().map(|v| resolve_static_vars(v, remembered)).collect();
    rp
}
