// The rendered half of a text copy. A prompt with Markdown syntax goes to the clipboard
// as plain text (the source, exactly as typed) AND as CF_HTML, so Word, Outlook or a
// browser shows the formatting while a plain text field still gets the Markdown text.
//
// The prompt body is untrusted text. It is HTML-escaped once, up front, and every
// transform below only slices that escaped string, so nothing typed can come out as
// markup. A link keeps its label and loses its target, so the HTML carries no href.
// The rules follow the editor's own preview (`ui/markdown.js`), minus colouring.
use regex::Regex;
use std::sync::OnceLock;

// Past this the plain text is still copied, just without a rendered twin.
const MD_MAX_CHARS: usize = 100_000;

fn esc(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + s.len() / 8);
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            _ => out.push(c),
        }
    }
    out
}

fn re(cell: &'static OnceLock<Regex>, pattern: &str) -> &'static Regex {
    cell.get_or_init(|| Regex::new(pattern).expect("markdown pattern"))
}

fn fence_re() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    re(&R, r"^\s{0,3}(`{3,}|~{3,})\s*([A-Za-z0-9+#._-]*)\s*$")
}
fn head_re() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    re(&R, r"^\s{0,3}(#{1,6})\s+(.*)$")
}
// ">" is already escaped when the line patterns run.
fn quote_re() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    re(&R, r"^\s{0,3}&gt;\s?(.*)$")
}
fn ul_re() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    re(&R, r"^\s{0,3}[-*+]\s+(.*)$")
}
fn ol_re() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    re(&R, r"^\s{0,3}\d{1,9}[.)]\s+(.*)$")
}
fn inline_re() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    re(&R, r"`([^`\n]+)`|\[([^\]\n]*)\]\([^)\n]*\)|\*\*([^*\n]+)\*\*|__([^_\n]+)__|\*([^*\n]+)\*|_([^_\n]+)_")
}

// Three or more of one rule character, only whitespace between them.
fn is_rule(line: &str) -> bool {
    let t = line.trim_end();
    let lead = t.chars().take_while(|c| c.is_whitespace()).count();
    if lead > 3 {
        return false;
    }
    let body = &t[t.char_indices().nth(lead).map_or(t.len(), |(i, _)| i)..];
    let Some(mark) = body.chars().next().filter(|c| matches!(c, '-' | '*' | '_')) else {
        return false;
    };
    body.chars().all(|c| c == mark || c.is_whitespace()) && body.chars().filter(|&c| c == mark).count() >= 3
}

fn word_char(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

// The inline matches of an escaped line, in order. Underscore emphasis needs a word
// boundary on both sides, so snake_case names and placeholder names keep their underscores.
fn inline_matches(s: &str) -> Vec<(usize, usize, regex::Captures<'_>)> {
    let mut found = Vec::new();
    let mut pos = 0;
    while pos <= s.len() {
        let Some(caps) = inline_re().captures_at(s, pos) else { break };
        let m = caps.get(0).expect("whole match");
        let (start, end) = (m.start(), m.end());
        if caps.get(4).is_some() || caps.get(6).is_some() {
            let before = s[..start].chars().next_back();
            let after = s[end..].chars().next();
            if before.is_some_and(word_char) || after.is_some_and(word_char) {
                pos = start + s[start..].chars().next().map_or(1, char::len_utf8);
                continue;
            }
        }
        found.push((start, end, caps));
        pos = end;
    }
    found
}

fn inline(s: &str) -> String {
    let mut out = String::new();
    let mut last = 0;
    for (start, end, caps) in inline_matches(s) {
        out.push_str(&s[last..start]);
        if let Some(m) = caps.get(1) {
            out.push_str(&format!("<code>{}</code>", m.as_str()));
        } else if let Some(m) = caps.get(2) {
            out.push_str(m.as_str()); // the label only, no target
        } else if let Some(m) = caps.get(3).or_else(|| caps.get(4)) {
            out.push_str(&format!("<strong>{}</strong>", m.as_str()));
        } else if let Some(m) = caps.get(5).or_else(|| caps.get(6)) {
            out.push_str(&format!("<em>{}</em>", m.as_str()));
        }
        last = end;
    }
    out.push_str(&s[last..]);
    out
}

fn normalised(text: &str) -> String {
    text.replace("\r\n", "\n").replace('\r', "\n")
}

// Whether `text` has any Markdown the renderer would act on. Plain prose, a bare snake_case
// name or a placeholder like {?name} is not Markdown: those stay a text-only copy.
pub(crate) fn has_markdown(text: &str) -> bool {
    if text.is_empty() {
        return false;
    }
    let src = esc(&normalised(text));
    src.split('\n').any(|l| {
        fence_re().is_match(l)
            || head_re().is_match(l)
            || is_rule(l)
            || quote_re().is_match(l)
            || ul_re().is_match(l)
            || ol_re().is_match(l)
    }) || !inline_matches(&src).is_empty()
}

// The HTML for a chain of prompts joined by a blank line. Rich editors drop the gap
// between two paragraphs, so an explicit empty paragraph keeps the prompts visibly apart.
// None when no part has Markdown (the plain text already carries the blank line) or the
// whole chain is too long to render.
pub(crate) fn chain_html(parts: &[String]) -> Option<String> {
    let total: usize = parts.iter().map(|p| p.chars().count()).sum();
    if total > MD_MAX_CHARS || !parts.iter().any(|p| has_markdown(p)) {
        return None;
    }
    let blocks: Vec<String> = parts
        .iter()
        .map(|p| {
            markdown_to_html(p).unwrap_or_else(|| {
                let text = esc(&normalised(p));
                format!("<p>{}</p>", text.split('\n').collect::<Vec<_>>().join("<br>"))
            })
        })
        .collect();
    Some(blocks.join("<p><br></p>"))
}

// The HTML fragment for `text`, or None when the copy stays text only (no Markdown in it,
// or too long to render).
pub(crate) fn markdown_to_html(text: &str) -> Option<String> {
    if text.chars().count() > MD_MAX_CHARS || !has_markdown(text) {
        return None;
    }
    let src = esc(&normalised(text));
    let lines: Vec<&str> = src.split('\n').collect();
    let mut out: Vec<String> = Vec::new();
    let mut para: Vec<String> = Vec::new();
    let mut quote: Vec<String> = Vec::new();
    let mut list = "";
    // Prompt text lives on its line breaks, so a wrapped paragraph keeps them as <br>.
    fn flush(out: &mut Vec<String>, para: &mut Vec<String>, quote: &mut Vec<String>, list: &mut &str, which: u8) {
        if which & 1 != 0 && !para.is_empty() {
            out.push(format!("<p>{}</p>", para.iter().map(|l| inline(l)).collect::<Vec<_>>().join("<br>")));
            para.clear();
        }
        if which & 2 != 0 && !quote.is_empty() {
            out.push(format!(
                "<blockquote>{}</blockquote>",
                quote.iter().map(|l| inline(l)).collect::<Vec<_>>().join("<br>")
            ));
            quote.clear();
        }
        if which & 4 != 0 && !list.is_empty() {
            out.push(format!("</{list}>"));
            *list = "";
        }
    }
    let mut i = 0;
    while i < lines.len() {
        let line = lines[i];
        if let Some(f) = fence_re().captures(line) {
            flush(&mut out, &mut para, &mut quote, &mut list, 7);
            let mark = f[1].chars().next().unwrap_or('`');
            let min_len = f[1].len();
            // A longer opening fence is only closed by one as long.
            let closes = |l: &str| {
                let t = l.trim();
                t.len() >= min_len && t.chars().all(|c| c == mark)
            };
            let mut body: Vec<&str> = Vec::new();
            i += 1;
            while i < lines.len() && !closes(lines[i]) {
                body.push(lines[i]);
                i += 1;
            }
            out.push(format!("<pre><code>{}</code></pre>", body.join("\n")));
            i += 1; // steps over the closing fence
            continue;
        }
        i += 1;
        if line.trim().is_empty() {
            flush(&mut out, &mut para, &mut quote, &mut list, 7);
            continue;
        }
        if let Some(h) = head_re().captures(line) {
            flush(&mut out, &mut para, &mut quote, &mut list, 7);
            let n = h[1].len();
            out.push(format!("<h{n}>{}</h{n}>", inline(&h[2])));
            continue;
        }
        if is_rule(line) {
            flush(&mut out, &mut para, &mut quote, &mut list, 7);
            out.push("<hr>".into());
            continue;
        }
        if let Some(q) = quote_re().captures(line) {
            flush(&mut out, &mut para, &mut quote, &mut list, 5);
            quote.push(q[1].to_string());
            continue;
        }
        let ul = ul_re().captures(line);
        let ol = if ul.is_some() { None } else { ol_re().captures(line) };
        if let Some(item) = ul.as_ref().or(ol.as_ref()) {
            flush(&mut out, &mut para, &mut quote, &mut list, 3);
            let want = if ul.is_some() { "ul" } else { "ol" };
            if list != want {
                flush(&mut out, &mut para, &mut quote, &mut list, 4);
                out.push(format!("<{want}>"));
                list = want;
            }
            // Task list markers become check boxes; plain HTML has no list syntax for them.
            let body = &item[1];
            let (mark, rest) = if let Some(rest) = body.strip_prefix("[ ] ") {
                ("\u{2610} ", rest)
            } else if let Some(rest) = body.strip_prefix("[x] ").or_else(|| body.strip_prefix("[X] ")) {
                ("\u{2611} ", rest)
            } else {
                ("", body)
            };
            out.push(format!("<li>{mark}{}</li>", inline(rest)));
            continue;
        }
        flush(&mut out, &mut para, &mut quote, &mut list, 6);
        para.push(line.trim().to_string());
    }
    flush(&mut out, &mut para, &mut quote, &mut list, 7);
    Some(out.concat())
}
