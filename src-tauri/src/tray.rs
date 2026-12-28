use super::*;

// ---------- tray quick-copy sections ----------

// A prompt name ends up in an OS menu, so it is stripped and capped first.
pub(crate) const TRAY_LABEL_MAX: usize = 40;
// How far back from the cap tray_label may look for a word break.
pub(crate) const TRAY_LABEL_WORD_BACK: usize = 12;
// Namespace for the dynamic entries. Every other menu id is a fixed keyword, so a
// click can be routed back to a prompt without ever guessing.
pub(crate) const TRAY_COPY_PREFIX: &str = "psc:";
// How long a burst of store changes is collected before the menu is rebuilt.
pub(crate) const TRAY_DEBOUNCE_MS: u64 = 400;

// Whether the installed menu currently carries quick-copy entries, and whether a
// rebuild is already scheduled. Both flags off + nothing installed = no work at all.
pub(crate) static TRAY_EXTRAS: AtomicBool = AtomicBool::new(false);
pub(crate) static TRAY_PENDING: AtomicBool = AtomicBool::new(false);

// What the two sections should contain, read from the expert settings.
pub(crate) struct TrayCfg {
    pub(crate) recent: bool,
    pub(crate) recent_n: usize,
    pub(crate) favs: bool,
    pub(crate) fav_n: usize,
    pub(crate) label_max: usize,
}

pub(crate) fn tray_cfg(settings: &Settings) -> TrayCfg {
    let count = |key: &str| ui_value(settings, key) as usize;
    TrayCfg {
        recent: settings.ui_flags.get("trayRecent") != Some(&false), // on by default
        recent_n: count("trayRecentN"),
        favs: settings.ui_flags.get("trayFavs") != Some(&false), // on by default
        fav_n: count("trayFavN"),
        label_max: TRAY_LABEL_MAX,
    }
}

// Whether the tray menu's filter row is drawn at all.
pub(crate) fn tray_search_on(settings: &Settings) -> bool {
    settings.ui_flags.get("traySearch") != Some(&false) // on by default
}

// Menu text for a prompt. Control characters (a pasted newline lands in the name)
// collapse to spaces, `&` is doubled because a Win32 menu reads a single one as a
// mnemonic, and the cut counts CHARACTERS: a byte cut would split a multi-byte
// name in the middle of a character. An over-long name is cut back to the last word
// break in the tail rather than mid-word, so the entry still reads as words.
pub(crate) fn tray_label(name: &str, max: usize) -> String {
    let flat: String = name.chars().map(|c| if c.is_control() { ' ' } else { c }).collect();
    let mut text = flat.split_whitespace().collect::<Vec<_>>().join(" ");
    if text.chars().count() > max {
        let mut cut: String = text.chars().take(max - 1).collect();
        if let Some(space) = cut.rfind(' ') {
            // Only when the break is near the end: otherwise a single long word
            // would shrink the label to almost nothing.
            if cut[..space].chars().count() >= max.saturating_sub(TRAY_LABEL_WORD_BACK) {
                cut.truncate(space);
            }
        }
        text = cut.trim_end().to_string();
        text.push('…');
    }
    if text.is_empty() {
        text.push('\u{2014}'); // a nameless prompt still needs something clickable
    }
    text.replace('&', "&&")
}

// The custom tray window draws text as it is, so the doubled `&` a Win32 menu needs
// (see tray_label) goes back to one.
pub(crate) fn tray_plain_label(label: &str) -> String {
    label.replace("&&", "&")
}

pub(crate) fn tray_item_id(prompt_id: &str) -> String {
    format!("{TRAY_COPY_PREFIX}{prompt_id}")
}

// Route a clicked menu id back to a prompt. Anything that is not one of our own
// quick-copy ids is ignored instead of being looked up.
pub(crate) fn tray_copy_target(menu_id: &str) -> Option<&str> {
    match menu_id.strip_prefix(TRAY_COPY_PREFIX) {
        Some(id) if !id.is_empty() => Some(id),
        _ => None,
    }
}

// What a quick-copy entry actually delivers. It decides the entry's menu icon, so
// the media kind of a prompt is readable straight from the tray.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum TrayKind {
    Text,
    Image,
    Media,
    File,
}

// The image fields are not exclusive: a picture can be the payload (copy_image), the
// tile's face (show_image) or just a decoration next to the text. Only the first two
// make the entry a picture: a decorated text prompt still copies text.
pub(crate) fn tray_kind(p: &Prompt) -> TrayKind {
    if !p.file_path.trim().is_empty() {
        TrayKind::File
    } else if !p.icon_path.trim().is_empty() {
        TrayKind::Media
    } else if !p.image.is_empty() && (p.copy_image || p.show_image) {
        TrayKind::Image
    } else {
        TrayKind::Text
    }
}

// One quick-copy entry, ready to become a menu item.
#[derive(Clone, PartialEq, Eq, Debug)]
pub(crate) struct TrayEntry {
    pub(crate) id: String,
    pub(crate) label: String,
    pub(crate) kind: TrayKind,
    // The prompt's own tile colour ("" = tint the icon by kind instead).
    pub(crate) color: String,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum TraySection {
    Favorites,
    Recent,
}

// The menu's dynamic part, in the order it is drawn: pinned favourites first, then
// recents: the Windows jump-list idiom, so the curated section never moves under
// the user while the recents below it churn. A favourite is not repeated in the
// recents; those backfill with the next unlisted prompt instead of leaving a gap.
// Pure, so ordering, caps, dedupe and truncation stay testable: the menu API cannot.
pub(crate) fn tray_plan(
    prompts: &[Prompt],
    last_used: &HashMap<String, u64>,
    cfg: &TrayCfg,
) -> Vec<(TraySection, Vec<TrayEntry>)> {
    let entry = |p: &Prompt| TrayEntry {
        id: tray_item_id(&p.id),
        label: tray_label(&p.name, cfg.label_max),
        kind: tray_kind(p),
        color: p.color.clone(),
    };
    let mut out = Vec::new();
    let mut listed: Vec<&str> = Vec::new();
    if cfg.favs {
        let mut starred: Vec<&Prompt> = prompts.iter().filter(|p| p.favorite).collect();
        starred.sort_by_key(|p| (p.name.to_lowercase(), p.id.clone()));
        starred.truncate(cfg.fav_n);
        listed.extend(starred.iter().map(|p| p.id.as_str()));
        let favs: Vec<TrayEntry> = starred.into_iter().map(entry).collect();
        if !favs.is_empty() {
            out.push((TraySection::Favorites, favs));
        }
    }
    if cfg.recent {
        let mut used: Vec<(&Prompt, u64)> = prompts
            .iter()
            .filter(|p| !listed.contains(&p.id.as_str()))
            .filter_map(|p| last_used.get(&p.id).map(|ts| (p, *ts)))
            .collect();
        // Same second for two prompts: fall back to the name so the order is stable.
        used.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.name.cmp(&b.0.name)));
        used.truncate(cfg.recent_n);
        let recent: Vec<TrayEntry> = used.into_iter().map(|(p, _)| entry(p)).collect();
        if !recent.is_empty() {
            out.push((TraySection::Recent, recent));
        }
    }
    out
}

// ---------- menu icons ----------
// A menu icon is a 16x16 chip: the prompt's tile colour (or the media kind's own
// tint) with a glyph on top. It is FULLY OPAQUE on purpose. The Win32 menu path
// turns an icon into a bitmap through a monochrome AND mask that is only built
// correctly when every pixel is opaque, so a glyph with transparent padding comes
// out striped instead of clean.
pub(crate) const TRAY_ICON_PX: u32 = 16;

pub(crate) fn hex_rgb(hex: &str) -> Option<[u8; 3]> {
    let c = hex_to_color(hex.trim())?;
    Some([c.0, c.1, c.2])
}

// WCAG relative luminance, 0..1: decides whether the glyph is drawn light or dark.
pub(crate) fn tray_relative_luminance(c: [u8; 3]) -> f64 {
    let lin = |v: u8| {
        let v = v as f64 / 255.0;
        if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
    };
    0.2126 * lin(c[0]) + 0.7152 * lin(c[1]) + 0.0722 * lin(c[2])
}

// Blend `c` toward `to` by `amount` percent.
pub(crate) fn tray_mix(c: [u8; 3], to: [u8; 3], amount: u32) -> [u8; 3] {
    let f = |a: u8, b: u8| ((a as u32 * (100 - amount) + b as u32 * amount) / 100) as u8;
    [f(c[0], to[0]), f(c[1], to[1]), f(c[2], to[2])]
}

pub(crate) fn tray_kind_tint(kind: TrayKind) -> [u8; 3] {
    match kind {
        TrayKind::Text => [90, 100, 114],
        TrayKind::Image => [47, 111, 237],
        TrayKind::Media => [139, 92, 246],
        TrayKind::File => [224, 138, 30],
    }
}

// A 16x16 chip under construction. Every write is bounds-checked, so a glyph that
// runs over an edge is clipped instead of wrapping onto the next row.
pub(crate) struct TrayChip {
    pub(crate) px: Vec<u8>,
}

impl TrayChip {
    pub(crate) fn new(fill: [u8; 3]) -> Self {
        let n = (TRAY_ICON_PX * TRAY_ICON_PX) as usize;
        let mut px = Vec::with_capacity(n * 4);
        for _ in 0..n {
            px.extend_from_slice(&[fill[0], fill[1], fill[2], 255]);
        }
        Self { px }
    }
    pub(crate) fn dot(&mut self, x: i32, y: i32, c: [u8; 3]) {
        let n = TRAY_ICON_PX as i32;
        if x < 0 || y < 0 || x >= n || y >= n {
            return;
        }
        let i = ((y * n + x) * 4) as usize;
        self.px[i] = c[0];
        self.px[i + 1] = c[1];
        self.px[i + 2] = c[2];
    }
    pub(crate) fn row(&mut self, x0: i32, x1: i32, y: i32, c: [u8; 3]) {
        for x in x0..=x1 {
            self.dot(x, y, c);
        }
    }
    pub(crate) fn bar(&mut self, x0: i32, x1: i32, y0: i32, y1: i32, c: [u8; 3]) {
        for y in y0..=y1 {
            self.row(x0, x1, y, c);
        }
    }
    pub(crate) fn frame(&mut self, x0: i32, y0: i32, x1: i32, y1: i32, c: [u8; 3]) {
        self.row(x0, x1, y0, c);
        self.row(x0, x1, y1, c);
        for y in y0..=y1 {
            self.dot(x0, y, c);
            self.dot(x1, y, c);
        }
    }
}

// The 16x16 RGBA chip for one entry. `color` is the prompt's tile colour; anything
// unparseable falls back to the kind's own tint.
pub(crate) fn tray_icon_pixels(kind: TrayKind, color: &str) -> Vec<u8> {
    let fill = hex_rgb(color).unwrap_or_else(|| tray_kind_tint(kind));
    // White ink below the luminance where black and white text reach the same contrast.
    let dark = tray_relative_luminance(fill) <= 0.179;
    let ink = if dark { [255, 255, 255] } else { [24, 26, 31] };
    let edge = tray_mix(fill, if dark { [255, 255, 255] } else { [0, 0, 0] }, 28);
    let mut chip = TrayChip::new(fill);
    chip.frame(0, 0, 15, 15, edge);
    match kind {
        // Three text lines, the last one short: a paragraph at 16 px.
        TrayKind::Text => {
            chip.bar(4, 11, 4, 5, ink);
            chip.bar(4, 11, 7, 8, ink);
            chip.bar(4, 8, 10, 11, ink);
        }
        // Picture frame with a sun and a hill inside.
        TrayKind::Image => {
            chip.frame(3, 4, 12, 11, ink);
            chip.bar(5, 6, 6, 7, ink);
            for y in 7..=10 {
                let half = y - 7;
                chip.row((9 - half).max(4), (9 + half).min(11), y, ink);
            }
        }
        // Play triangle: rows taper symmetrically toward the tip on the right.
        TrayKind::Media => {
            for y in 3i32..=12 {
                let off = (2 * y - 15).abs(); // distance from the 7.5 centre, doubled
                chip.row(5, 11 - (off * 6) / 9, y, ink);
            }
        }
        // Page with a folded top-right corner and two ruled lines.
        TrayKind::File => {
            for y in 3..=13 {
                let right = if y < 7 { 7 + (y - 3) } else { 11 };
                chip.row(4, right, y, ink);
            }
            chip.bar(6, 9, 8, 8, fill);
            chip.bar(6, 9, 11, 11, fill);
        }
    }
    chip.px
}

pub(crate) fn tray_icon(kind: TrayKind, color: &str) -> tauri::image::Image<'static> {
    tauri::image::Image::new_owned(tray_icon_pixels(kind, color), TRAY_ICON_PX, TRAY_ICON_PX)
}

// One labelled section: a greyed header, the entries with their icons, a separator.
pub(crate) fn push_tray_section(
    app: &AppHandle,
    items: &mut Vec<Box<dyn IsMenuItem<tauri::Wry>>>,
    head_id: &str,
    title: &str,
    entries: &[TrayEntry],
) {
    if entries.is_empty() {
        return;
    }
    if let Ok(head) = MenuItem::with_id(app, head_id, title, false, None::<&str>) {
        items.push(Box::new(head));
    }
    for e in entries {
        if let Ok(item) = IconMenuItem::with_id(
            app,
            e.id.as_str(),
            e.label.as_str(),
            true,
            Some(tray_icon(e.kind, &e.color)),
            None::<&str>,
        ) {
            items.push(Box::new(item));
        }
    }
    if let Ok(sep) = PredefinedMenuItem::separator(app) {
        items.push(Box::new(sep));
    }
}

// The custom Windows-11-style tray window replaces the native right-click popup. Ships on;
// switching it off is the escape hatch back to the plain OS menu.
pub(crate) const TRAY_CUSTOM_MENU_KEY: &str = "trayCustomMenu";

pub(crate) fn tray_custom_menu_on(settings: &Settings) -> bool {
    settings.ui_flags.get(TRAY_CUSTOM_MENU_KEY) != Some(&false)
}

// Whether the Stop/Pause rows show while a recording runs: one rule for the native and the
// custom menu, which must agree on it.
pub(crate) fn tray_rec_entries_on(settings: &Settings) -> bool {
    capture_tools_enabled(&settings.ui_flags)
        && settings.ui_flags.get("screenRecord") != Some(&false) && settings.ui_flags.get("recTrayEntries") != Some(&false)
}

// Whether a data change has any native menu to refresh: the custom window is built fresh on
// every open, so with it on only an installed native popup (still to be detached) is stale.
pub(crate) fn tray_rebuild_due(custom: bool, sections_wanted: bool, extras_installed: bool) -> bool {
    if custom {
        extras_installed
    } else {
        sections_wanted || extras_installed
    }
}

// What the tray menu is built from: language, entries, custom-window flag, recording rows flag.
type TrayInputs = (&'static str, Vec<(TraySection, Vec<TrayEntry>)>, bool, bool);

pub(crate) fn tray_inputs(store: &Store) -> TrayInputs {
    let custom = tray_custom_menu_on(&store.settings);
    // The custom window needs no plan: skip the sort and the label allocations.
    let plan = if custom {
        Vec::new()
    } else {
        let cfg = tray_cfg(&store.settings);
        tray_plan(&store.prompts, &store.settings.last_used, &cfg)
    };
    (resolve_lang(&store.settings.language), plan, custom, tray_rec_entries_on(&store.settings))
}

// Build the tray menu from the current store and install it. The store lock is
// dropped before the first menu call: building a menu while holding it is the
// classic deadlock shape here. Callers include the event-loop thread, so a busy store (a
// backup or import) never makes this wait: a worker thread takes the turn instead.
pub(crate) fn apply_tray_menu(app: &AppHandle) {
    let Some(state) = app.try_state::<Db>() else { return };
    let inputs = try_lock_ignoring_poison(&state).map(|store| tray_inputs(&store));
    match inputs {
        Some(inputs) => install_tray_menu(app, inputs),
        None => {
            let app2 = app.clone();
            std::thread::spawn(move || {
                let Some(state) = app2.try_state::<Db>() else { return };
                let inputs = tray_inputs(&lock(&state));
                install_tray_menu(&app2, inputs);
            });
        }
    }
}

fn install_tray_menu(app: &AppHandle, (lang, plan, custom, rec_entries_on): TrayInputs) {
    if custom {
        TRAY_EXTRAS.store(false, Ordering::SeqCst); // no native extras remain once the popup is detached
        // The custom window's content is prepared fresh (tray_open_prep) on every right-click, so
        // nothing is precomputed here: just detach any native popup so it cannot fight the window
        // for the right-click, which also skips every rebuild this function would otherwise do
        // while the toggle stays on.
        if let Some(tray) = app.tray_by_id("tray") {
            let _ = tray.set_menu::<Menu<tauri::Wry>>(None);
        }
        return;
    }
    TRAY_EXTRAS.store(!plan.is_empty(), Ordering::SeqCst);
    let (open_label, quit_label) = tray_labels(lang);
    let (recent_title, favs_title) = tray_section_labels(lang);
    let mut items: Vec<Box<dyn IsMenuItem<tauri::Wry>>> = Vec::new();
    // While a recording runs, two extra entries at the very top: the
    // tray-menu counterpart of the bar's own Stop/Pause buttons, same commands.
    if rec_entries_on {
        if let Some(phase) = recording_phase(app) {
            let paused = phase == RecPhase::Paused;
            if let (Ok(stop), Ok(pause)) = (
                MenuItem::with_id(app, "rec-stop", tray_rec_stop_label(lang), true, None::<&str>),
                MenuItem::with_id(app, "rec-pause-toggle", tray_rec_pause_label(lang, paused), true, None::<&str>),
            ) {
                items.push(Box::new(stop));
                items.push(Box::new(pause));
                if let Ok(sep) = PredefinedMenuItem::separator(app) {
                    items.push(Box::new(sep));
                }
            }
        }
    }
    for (section, entries) in &plan {
        let (head_id, title) = match section {
            TraySection::Favorites => ("tray-head-favs", favs_title),
            TraySection::Recent => ("tray-head-recent", recent_title),
        };
        push_tray_section(app, &mut items, head_id, title, entries);
    }
    let (Ok(show), Ok(quit)) = (
        MenuItem::with_id(app, "show", open_label, true, None::<&str>),
        MenuItem::with_id(app, "quit", quit_label, true, None::<&str>),
    ) else {
        return;
    };
    items.push(Box::new(show));
    if let Ok(sep) = PredefinedMenuItem::separator(app) {
        items.push(Box::new(sep));
    }
    items.push(Box::new(quit));
    let refs: Vec<&dyn IsMenuItem<tauri::Wry>> = items.iter().map(|b| b.as_ref()).collect();
    if let (Some(tray), Ok(menu)) = (app.tray_by_id("tray"), Menu::with_items(app, &refs)) {
        let _ = tray.set_menu(Some(menu));
    }
}

// A tray menu is static, so anything that changes prompts, stars or usage has to
// rebuild it. Bursts (a batch action, an import, a run of copies) are collected
// into a single rebuild off the UI thread; with both features off and no entries
// installed there is nothing to do at all.
pub(crate) fn rebuild_tray(app: &AppHandle) {
    let (wanted, custom) = match app.try_state::<Db>() {
        Some(state) => {
            let store = lock(&state);
            let cfg = tray_cfg(&store.settings);
            (cfg.recent || cfg.favs, tray_custom_menu_on(&store.settings))
        }
        None => (false, false),
    };
    if !tray_rebuild_due(custom, wanted, TRAY_EXTRAS.load(Ordering::SeqCst)) {
        return; // the legacy menu is already what the settings ask for
    }
    if TRAY_PENDING.swap(true, Ordering::SeqCst) {
        return; // a rebuild is already due and will pick these changes up
    }
    let app = app.clone();
    std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_millis(TRAY_DEBOUNCE_MS));
        TRAY_PENDING.store(false, Ordering::SeqCst);
        apply_tray_menu(&app);
    });
}

// A tray entry runs the very same activation a tile click does (copy, usage,
// chains, placeholder dialog): but never the hotkey auto-paste: the click leaves
// the tray in the foreground, so there is no text field to paste into.
pub(crate) fn fire_tray_copy(app: &AppHandle, id: &str) {
    let _ = app.emit_to("main", "prompt-tray-copy", id.to_string());
}

// One place for what a tray menu id DOES, shared by the native popup's
// on_menu_event and the custom tray window's tray_window_activate command --
// the two menus must never drift into behaving differently for the same id.
pub(crate) fn handle_tray_menu_id(app: &AppHandle, id: &str) {
    match id {
        "show" => show_main(app),
        "quit" => request_app_quit(app),
        "rec-stop" => trigger_rec_stop_hotkey(app),
        "rec-pause-toggle" => trigger_rec_pause_hotkey(app),
        other => {
            if let Some(id) = tray_copy_target(other) {
                fire_tray_copy(app, id);
            }
        }
    }
}

// ---------- Custom Windows-11-style tray window ----------
// The native TrackPopupMenu cannot be rounded or restyled. apply_tray_menu() detaches the
// native menu while trayCustomMenu is on, and this window takes over the right-click,
// drawing its own content from the plan below.

pub(crate) const TRAY_WIN_LABEL: &str = "tray-menu";
pub(crate) const TRAY_WIN_W: f64 = 240.0; // logical px; keep in sync with .tray-menu-card in floating.css
pub(crate) const TRAY_WIN_ROW_H: f64 = 30.0;
pub(crate) const TRAY_WIN_HEAD_H: f64 = 22.0;
pub(crate) const TRAY_WIN_SEP_H: f64 = 9.0; // 1px line + 4px margin top/bottom, one per section, plus the one above Quit
pub(crate) const TRAY_WIN_CHROME: f64 = 20.0; // card padding, independent of row count

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub(crate) struct TrayWinEntry {
    pub(crate) id: String,
    pub(crate) label: String,
    pub(crate) kind: String,
    pub(crate) color: String,
}

#[derive(Serialize, Clone)]
pub(crate) struct TrayWinSection {
    pub(crate) title: String,
    pub(crate) entries: Vec<TrayWinEntry>,
}

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub(crate) struct TrayWinPlan {
    // 0 or 2 entries (Stop, Pause/Resume): no header, own separator,
    // rendered before every other row. ui/tray.js draws them with no icon,
    // exactly like show/quit below.
    pub(crate) rec_entries: Vec<TrayWinEntry>,
    pub(crate) sections: Vec<TrayWinSection>,
    pub(crate) show_label: String,
    pub(crate) quit_label: String,
    // Whether the search row at the top is drawn (traySearch, default on);
    // tray_window_logical_height reserves a row for it only then.
    pub(crate) search_on: bool,
    pub(crate) search_ph: String,
}

pub(crate) fn tray_kind_str(kind: TrayKind) -> &'static str {
    match kind {
        TrayKind::Text => "text",
        TrayKind::Image => "image",
        TrayKind::Media => "media",
        TrayKind::File => "file",
    }
}

// Same content and order as the native menu (tray_plan/tray_labels): a restyle, not a
// second menu with its own rules. Built fresh on every open, so there is no
// rebuild-on-change path to keep in sync. Takes plain data so the store lock is the only
// thing the caller holds and the content is testable without an app handle; the recording
// phase is read before the lock (it has its own mutex).
pub(crate) fn tray_win_plan_from_store(store: &Store, phase: Option<RecPhase>) -> TrayWinPlan {
    let cfg = tray_cfg(&store.settings);
    let plan = tray_plan(&store.prompts, &store.settings.last_used, &cfg);
    let lang = resolve_lang(&store.settings.language);
    let (open_label, quit_label) = tray_labels(lang);
    let (recent_title, favs_title) = tray_section_labels(lang);
    let rec_entries_on = tray_rec_entries_on(&store.settings);
    let search_on = tray_search_on(&store.settings);
    let rec_entries = if rec_entries_on {
        match phase {
            Some(phase) => {
                let paused = phase == RecPhase::Paused;
                vec![
                    TrayWinEntry { id: "rec-stop".to_string(), label: tray_rec_stop_label(lang).to_string(), kind: "text".to_string(), color: String::new() },
                    TrayWinEntry { id: "rec-pause-toggle".to_string(), label: tray_rec_pause_label(lang, paused).to_string(), kind: "text".to_string(), color: String::new() },
                ]
            }
            None => Vec::new(),
        }
    } else {
        Vec::new()
    };
    let sections = plan
        .into_iter()
        .map(|(section, entries)| TrayWinSection {
            title: match section {
                TraySection::Favorites => favs_title,
                TraySection::Recent => recent_title,
            }
            .to_string(),
            entries: entries
                .into_iter()
                .map(|e| TrayWinEntry { id: e.id, label: tray_plain_label(&e.label), kind: tray_kind_str(e.kind).to_string(), color: e.color })
                .collect(),
        })
        .collect();
    TrayWinPlan {
        rec_entries,
        sections,
        show_label: open_label.to_string(),
        quit_label: quit_label.to_string(),
        search_on,
        search_ph: tray_search_placeholder(lang).to_string(),
    }
}

// Everything a right-click on the tray icon needs from the store, taken under ONE
// lock: None while the custom window is switched off (the native popup owns the
// click then), otherwise the plan and the capture-exclusion flag. Runs on a worker
// thread: the store lock can be held for a long time by a backup or an index run,
// and waiting for it on the event-loop thread froze every window.
pub(crate) fn tray_open_prep(app: &AppHandle) -> Option<(TrayWinPlan, bool)> {
    let phase = recording_phase(app);
    let state = app.try_state::<Db>()?;
    let store = lock(&state);
    tray_open_prep_from_store(&store, phase)
}

pub(crate) fn tray_open_prep_from_store(store: &Store, phase: Option<RecPhase>) -> Option<(TrayWinPlan, bool)> {
    if !tray_custom_menu_on(&store.settings) {
        return None;
    }
    Some((tray_win_plan_from_store(store, phase), capture_excluded(&store.settings)))
}

// Pure, so the row/header/separator arithmetic stays testable without an app
// handle: mirrors tray_plan's own reasoning for why it takes plain data.
// The rows, headers and the filter row grow with the Windows text size (`text_scale`, 1.0 at
// 100 %), as the stylesheet does; the card padding and the separator lines stay as they are.
pub(crate) fn tray_window_logical_height(plan: &TrayWinPlan, text_scale: f64) -> f64 {
    let row = TRAY_WIN_ROW_H * text_scale;
    let head = TRAY_WIN_HEAD_H * text_scale;
    // show + quit always present, with the separator between them
    let mut logical_h = TRAY_WIN_CHROME + 2.0 * row + TRAY_WIN_SEP_H;
    if plan.search_on {
        logical_h += row; // the filter row at the very top
    }
    if !plan.rec_entries.is_empty() {
        logical_h += plan.rec_entries.len() as f64 * row + TRAY_WIN_SEP_H;
    }
    for s in &plan.sections {
        logical_h += head + s.entries.len() as f64 * row + TRAY_WIN_SEP_H;
    }
    logical_h
}

// clamp_to_work only repositions, it cannot shrink a window taller than the work area, and
// at the 10-favorites/10-recents limits the content can reach ~742 logical px and overhang
// a small or heavily scaled display, leaving the lower rows (Quit included) unreachable.
// Capped to the work area with an 8px margin so it never sits flush against the edge;
// floating.css makes the card scroll once content no longer fits. Split out of
// tray_window_rect so the cap math is testable without an AppHandle.
pub(crate) fn tray_window_capped_height(plan: &TrayWinPlan, work_h: f64, dpi: f64, text_scale: f64) -> f64 {
    (tray_window_logical_height(plan, text_scale) * dpi).min((work_h - 8.0 * dpi).max(TRAY_WIN_ROW_H * text_scale * dpi))
}

// The window width: the 240 px card at 100 % text size, wider as the text grows, held inside the
// work area with the same 8 px margin.
pub(crate) fn tray_window_width(work_w: f64, dpi: f64, text_scale: f64) -> f64 {
    (TRAY_WIN_W * text_scale * dpi).min((work_w - 8.0 * dpi).max(TRAY_WIN_W * dpi))
}

pub(crate) fn tray_window_rect(app: &AppHandle, plan: &TrayWinPlan) -> Rect {
    let (work, dpi, cursor) = work_and_dpi_at_cursor(app);
    let text_scale = current_text_scale();
    let w = tray_window_width(work.w, dpi, text_scale);
    let h = tray_window_capped_height(plan, work.h, dpi, text_scale);
    let (x, y) = clamp_to_work(work, w, h, cursor.x, cursor.y);
    Rect { x, y, w, h }
}

// The plan of the open that is waiting for the page to draw it. Set on the main
// thread by open_tray_window, taken once by the page (tray_window_plan).
pub(crate) static TRAY_WIN_PENDING: std::sync::Mutex<Option<TrayWinPlan>> = std::sync::Mutex::new(None);
// Where the current open puts the menu, and whether it is already on screen. The
// counter tells a late watchdog that a newer open replaced the one it was started for.
static TRAY_WIN_RECT: std::sync::Mutex<Option<Rect>> = std::sync::Mutex::new(None);
static TRAY_WIN_GEN: AtomicU64 = AtomicU64::new(0);
static TRAY_WIN_SHOWN: AtomicBool = AtomicBool::new(false);
// How long the page gets to draw before the window is put on screen regardless.
pub(crate) const TRAY_REVEAL_WATCHDOG_MS: u64 = 400;

// The menu window is built once and then only hidden between opens: building a
// WebView2 window costs up to seconds on a busy machine, and paying that on every
// right-click made the menu feel hung. Born hidden, unfocused and far off-screen,
// so the warm-up never shows or steals anything; each open sets the real bounds.
pub(crate) fn build_tray_window(app: &AppHandle) -> Option<tauri::WebviewWindow> {
    let win = crate::webview_profile::main_profile(WebviewWindowBuilder::new(app, TRAY_WIN_LABEL, WebviewUrl::App("tray.html".into())))
        .title(brand::DISPLAY_NAME)
        .inner_size(TRAY_WIN_W, TRAY_WIN_W) // placeholder: set_bounds_phys owns the real box
        .position(-32000.0, -32000.0)
        .decorations(false)
        .transparent(true)
        .always_on_top(true)
        .skip_taskbar(true)
        .resizable(false)
        .shadow(false)
        .focused(false)
        .visible(false)
        .build()
        .ok()?;
    let _ = win.set_background_color(Some(tauri::webview::Color(0, 0, 0, 0)));
    // Between opens the window is hidden and must not hold the keyboard: what the user types then
    // belongs to the main window in front of them, a password question for one.
    let app2 = app.clone();
    win.on_window_event(move |event| {
        if matches!(event, tauri::WindowEvent::Focused(true)) {
            let visible = |label: &str| app2.get_webview_window(label).is_some_and(|w| w.is_visible().unwrap_or(false));
            if hidden_menu_yields(visible(TRAY_WIN_LABEL), visible("main")) {
                if let Some(main) = app2.get_webview_window("main") {
                    let _ = main.set_focus();
                }
            }
        }
    });
    Some(win)
}

// Whether a menu window that was just given the keyboard passes it on to the main window.
pub(crate) fn hidden_menu_yields(menu_visible: bool, main_visible: bool) -> bool {
    !menu_visible && main_visible
}

// Warm-up shortly after launch, only while the custom menu is on (the native popup
// needs no window). Runs on the main thread like every other window build.
pub(crate) fn prewarm_tray_window(app: &AppHandle) {
    if app.get_webview_window(TRAY_WIN_LABEL).is_none() {
        let _ = build_tray_window(app);
    }
}

// Runs on the event-loop thread, so it takes the plan prepared by tray_open_prep and
// touches no lock but the tiny pending slots. Opens at the cursor, clamped into that
// monitor's work area like every other cursor-anchored popup. A hidden WebView2 is
// throttled (paused timers and IPC), so the window is first shown at its final size far
// off-screen to wake the page; the page draws the plan and asks for the reveal
// (tray_window_reveal), which only moves it into place, so a stale menu from the last open
// never flashes. A watchdog reveals it anyway if the page never asks.
pub(crate) fn open_tray_window(app: &AppHandle, plan: TrayWinPlan, excluded: bool) {
    let rect = tray_window_rect(app, &plan);
    *TRAY_WIN_PENDING.lock().unwrap_or_else(|e| e.into_inner()) = Some(plan);
    *TRAY_WIN_RECT.lock().unwrap_or_else(|e| e.into_inner()) = Some(rect);
    TRAY_WIN_SHOWN.store(false, Ordering::SeqCst);
    let gen = TRAY_WIN_GEN.fetch_add(1, Ordering::SeqCst) + 1;
    let win = match app.get_webview_window(TRAY_WIN_LABEL) {
        Some(w) => w,
        None => {
            // Not warmed up (custom menu switched on after launch): built now, and its
            // page takes the pending plan as soon as it has booted.
            append_crash_log("tray window: about to build");
            let Some(w) = build_tray_window(app) else { return };
            append_crash_log("tray window: build ok");
            w
        }
    };
    set_capture_exclusion(&win, excluded);
    set_bounds_phys(&win, tray_wake_rect(rect, &monitor_scales(app)));
    let _ = win.show();
    let _ = app.emit_to(TRAY_WIN_LABEL, "tray-open", ());
    let app2 = app.clone();
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(std::time::Duration::from_millis(TRAY_REVEAL_WATCHDOG_MS)).await;
        if TRAY_WIN_GEN.load(Ordering::SeqCst) == gen && !TRAY_WIN_SHOWN.load(Ordering::SeqCst) {
            let app3 = app2.clone();
            let _ = app2.run_on_main_thread(move || reveal_tray_window(&app3));
        }
    });
}

// The waking spot: the final size, outside every monitor. Windows gives an off-screen window
// the DPI of the nearest monitor, so a far-away spot can wake the menu at another scale than
// the monitor it opens on (a 150 % screen at the far left, the tray on a 100 % one). The page
// then draws at the wrong zoom and each reveal crosses a DPI boundary, which rescales the
// window. So the spot sits right beside the menu's own monitor, on a side no monitor covers,
// where that monitor (or one at the same scale) is the nearest. `monitors` holds each
// monitor's full physical rect and scale factor.
pub(crate) fn tray_wake_rect(r: Rect, monitors: &[(Rect, f64)]) -> Rect {
    const GAP: f64 = 2.0;
    let far = Rect { x: -32000.0, y: -32000.0, w: r.w, h: r.h };
    let (cx, cy) = r.center();
    let contains = |m: &Rect| cx >= m.x && cx < m.right() && cy >= m.y && cy < m.bottom();
    let Some((target, scale)) = monitors.iter().find(|(m, _)| contains(m)).copied() else { return far };
    let dist = |a: &Rect, b: &Rect| {
        let dx = (b.x - a.right()).max(a.x - b.right()).max(0.0);
        let dy = (b.y - a.bottom()).max(a.y - b.bottom()).max(0.0);
        dx * dx + dy * dy
    };
    let candidates = [
        (r.x, target.bottom() + GAP),
        (r.x, target.y - r.h - GAP),
        (target.right() + GAP, r.y),
        (target.x - r.w - GAP, r.y),
    ];
    candidates
        .into_iter()
        .map(|(x, y)| Rect { x, y, w: r.w, h: r.h })
        .find(|c| {
            if monitors.iter().any(|(m, _)| m.overlaps(c)) {
                return false;
            }
            let nearest = monitors
                .iter()
                .min_by(|a, b| dist(c, &a.0).total_cmp(&dist(c, &b.0)))
                .map(|(_, s)| *s);
            nearest.is_some_and(|s| (s - scale).abs() < 0.01)
        })
        .unwrap_or(far)
}

// Every monitor's physical rect and scale factor, for tray_wake_rect.
pub(crate) fn monitor_scales(app: &AppHandle) -> Vec<(Rect, f64)> {
    let Some(win) = app.get_webview_window("main").or_else(|| app.webview_windows().into_values().next()) else {
        return Vec::new();
    };
    win.available_monitors()
        .unwrap_or_default()
        .iter()
        .map(|m| {
            let (p, s) = (m.position(), m.size());
            (Rect { x: p.x as f64, y: p.y as f64, w: s.width as f64, h: s.height as f64 }, m.scale_factor())
        })
        .collect()
}

fn reveal_tray_window(app: &AppHandle) {
    if TRAY_WIN_SHOWN.swap(true, Ordering::SeqCst) {
        return;
    }
    let rect = *TRAY_WIN_RECT.lock().unwrap_or_else(|e| e.into_inner());
    if let (Some(win), Some(rect)) = (app.get_webview_window(TRAY_WIN_LABEL), rect) {
        set_bounds_phys(&win, rect);
        // A move across a DPI boundary (no free spot at the menu's scale for the wake) makes
        // the window rescale itself on arrival; the second call puts the size back.
        set_bounds_phys(&win, rect);
        let _ = win.show();
        let _ = win.set_focus();
    }
}

// The pending plan, handed out once; None when no open is waiting (the warm-up boot,
// or a second take for the same open).
#[tauri::command]
pub(crate) fn tray_window_plan() -> Option<TrayWinPlan> {
    TRAY_WIN_PENDING.lock().unwrap_or_else(|e| e.into_inner()).take()
}

// The page has drawn the plan: now the window moves into place and takes the focus.
#[tauri::command]
pub(crate) fn tray_window_reveal(app: AppHandle) {
    reveal_tray_window(&app);
}

fn hide_tray_window(app: &AppHandle) {
    // A plan nobody has taken yet belongs to a newer open: this close is about the one before.
    if TRAY_WIN_PENDING.lock().unwrap_or_else(|e| e.into_inner()).is_some() {
        return;
    }
    // A watchdog still pending for this open must not bring the menu back.
    TRAY_WIN_SHOWN.store(true, Ordering::SeqCst);
    if let Some(win) = app.get_webview_window(TRAY_WIN_LABEL) {
        let _ = win.hide();
    }
}

#[tauri::command]
pub(crate) fn tray_window_activate(app: AppHandle, id: String) {
    handle_tray_menu_id(&app, &id);
    hide_tray_window(&app);
}

#[tauri::command]
pub(crate) fn tray_window_close(app: AppHandle) {
    hide_tray_window(&app);
}

// The tray filter row hands its first keystroke to the quick launcher: the typed text
// becomes the launcher's starting query and the launcher is built, but appears
// (launcher_ready) only once its page is up. The tray window keeps focus and every key
// until then, passes on the complete text (tray_launcher_prefill) when the launcher takes
// focus, and closes itself. Must stay async: it builds a window, and window creation from
// a sync command deadlocks on Windows.
#[tauri::command]
pub(crate) async fn tray_open_launcher(app: AppHandle, query: String) {
    *LAUNCHER_PREFILL.lock().unwrap_or_else(|e| e.into_inner()) = launcher_prefill_text(&query);
    open_launcher_window(&app, true);
}

// The launcher page has loaded and is listening: now the window may appear and take the
// focus. The tray notices it lost the focus and passes on everything typed so far.
#[tauri::command]
pub(crate) fn launcher_ready(app: AppHandle) {
    reveal_launcher(&app);
}

// Everything typed in the tray before the launcher took the focus: the newer text replaces
// the pending starting query and is pushed to the launcher, which puts it in front of any
// key it received on its own since.
#[tauri::command]
pub(crate) fn tray_launcher_prefill(app: AppHandle, query: String) {
    let text = launcher_prefill_text(&query);
    *LAUNCHER_PREFILL.lock().unwrap_or_else(|e| e.into_inner()) = text.clone();
    let _ = app.emit_to(LAUNCHER_WIN_LABEL, "launcher-prefill", text);
}

// The starting query is user input crossing a window boundary: capped like the launcher's own field.
pub(crate) fn launcher_prefill_text(q: &str) -> String {
    q.chars().take(200).collect()
}

// A result picked in the quick-launcher runs the very same activation the tray
// does (fire_tray_copy): placeholder dialog, cooldown, chains, everything already
// tested for "a copy that started outside the grid": then the launcher itself closes.
#[tauri::command]
pub(crate) fn launcher_select(app: AppHandle, id: String) -> Result<(), String> {
    fire_tray_copy(&app, &id);
    if let Some(win) = app.get_webview_window(LAUNCHER_WIN_LABEL) {
        let _ = win.close();
    }
    Ok(())
}

#[tauri::command]
pub(crate) fn launcher_close(app: AppHandle) -> Result<(), String> {
    if let Some(win) = app.get_webview_window(LAUNCHER_WIN_LABEL) {
        let _ = win.close();
    }
    Ok(())
}
