// ---------- Tile and pill fonts ----------

// The six fonts a tile, a pill or the whole grid may use. Keys match `ui/fonts.js`.
pub(crate) const FONT_KEYS: [&str; 6] = ["system", "arial", "verdana", "georgia", "mono", "script"];

// Keys and display names an older version stored, each with the kept font that looks closest.
// Names are compared case-insensitively; the plain-text import writes display names.
const FONT_ALIASES: &[(&str, &str)] = &[
    ("segoe ui", "system"),
    ("calibri", "system"),
    ("bahnschrift", "system"),
    ("candara", "system"),
    ("corbel", "system"),
    ("sans-serif", "system"),
    ("helvetica", "arial"),
    ("impact", "arial"),
    ("tahoma", "verdana"),
    ("trebuchet", "verdana"),
    ("trebuchet ms", "verdana"),
    ("times", "georgia"),
    ("times new roman", "georgia"),
    ("cambria", "georgia"),
    ("garamond", "georgia"),
    ("palatino", "georgia"),
    ("palatino linotype", "georgia"),
    ("serif", "georgia"),
    ("consolas", "mono"),
    ("courier", "mono"),
    ("courier new", "mono"),
    ("lucida", "mono"),
    ("lucida console", "mono"),
    ("monospace", "mono"),
    ("segoe print", "script"),
    ("segoe script", "script"),
    ("comic", "script"),
    ("comic sans", "script"),
    ("comic sans ms", "script"),
    ("cursive", "script"),
];

// A stored font reduced to one of the six kept keys. An empty value stays empty (a prompt
// without its own font); a name nobody knows comes back empty too, so the caller falls back to
// the default font.
pub(crate) fn canonical_font(stored: &str) -> String {
    let name = stored.trim().to_lowercase();
    if FONT_KEYS.contains(&name.as_str()) {
        return name;
    }
    FONT_ALIASES
        .iter()
        .find(|(alias, _)| *alias == name)
        .map(|(_, key)| key.to_string())
        .unwrap_or_default()
}
