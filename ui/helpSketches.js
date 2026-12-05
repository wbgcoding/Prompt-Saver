// Seven small diagrams for the in-app help and the video editor's help. Plain shapes with theme-coloured
// lines and text (currentColor everywhere), never a screenshot, so they stay
// correct through any redesign of the window they describe. English and
// German labels only, matching help.js's own EN/DE scope; every other
// language falls back to the English sketch the same way the surrounding
// article text does.

const box = (x, y, w, h) => `<rect x="${x}" y="${y}" width="${w}" height="${h}" rx="6" fill="none" stroke="currentColor" stroke-width="1.5"/>`;
const arrow = (x1, y, x2) => `<line x1="${x1}" y1="${y}" x2="${x2 - 8}" y2="${y}" stroke="currentColor" stroke-width="1.5"/>` +
  `<path d="M ${x2 - 10} ${y - 4} L ${x2} ${y} L ${x2 - 10} ${y + 4}" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linejoin="round"/>`;
const label = (x, y, text, opts = {}) =>
  `<text x="${x}" y="${y}" font-size="${opts.size || 11}" fill="currentColor" text-anchor="${opts.anchor || "middle"}">${text}</text>`;

function flowToTarget(lang) {
  const words = lang === "de"
    ? { create: "Prompt anlegen", copy: "kopieren", paste: "einfügen", ways: ["Kachel", "Tastenkürzel", "Schwebe-Button", "Infobereich"] }
    : { create: "Create prompt", copy: "Copy", paste: "Paste", ways: ["Tile", "Hotkey", "Floating button", "Tray"] };
  const wayX = [10, 147, 284, 421];
  return `<svg viewBox="0 0 560 124" xmlns="http://www.w3.org/2000/svg" role="img">` +
    box(10, 10, 140, 36) + label(80, 33, words.create, { size: 14 }) +
    arrow(150, 28, 210) +
    box(210, 10, 140, 36) + label(280, 33, words.copy, { size: 14 }) +
    arrow(350, 28, 410) +
    box(410, 10, 140, 36) + label(480, 33, words.paste, { size: 14 }) +
    `<line x1="280" y1="46" x2="280" y2="78" stroke="currentColor" stroke-width="1" stroke-dasharray="2 2"/>` +
    words.ways.map((w, i) => box(wayX[i], 78, 129, 36) + label(wayX[i] + 64.5, 101, w, { size: 13 })).join("") +
    `</svg>`;
}

function folderTypes(lang) {
  const words = lang === "de"
    ? { view: "Ansichtsgruppe", pill: "Desktop-Ordner", tile: "Raster-Ordner" }
    : { view: "View group", pill: "Desktop folder", tile: "Grid folder" };
  return `<svg viewBox="0 0 560 124" xmlns="http://www.w3.org/2000/svg" role="img">` +
    // View group: a tab strip inside a tab.
    box(20, 10, 150, 76) + box(30, 20, 40, 16) + box(74, 20, 40, 16) + box(30, 44, 130, 32) +
    label(95, 112, words.view, { size: 14 }) +
    // Desktop folder: a row of small floating round buttons.
    `<circle cx="240" cy="48" r="18" fill="none" stroke="currentColor" stroke-width="1.5"/>` +
    `<circle cx="285" cy="48" r="18" fill="none" stroke="currentColor" stroke-width="1.5"/>` +
    `<circle cx="330" cy="48" r="18" fill="none" stroke="currentColor" stroke-width="1.5"/>` +
    label(285, 112, words.pill, { size: 14 }) +
    // Grid folder: one tile holding a 2x2 preview of its members.
    box(420, 10, 110, 76) +
    box(447, 18, 26, 26) + box(477, 18, 26, 26) + box(447, 48, 26, 26) + box(477, 48, 26, 26) +
    label(475, 112, words.tile, { size: 14 }) +
    `</svg>`;
}

function placeholderAnatomy(lang) {
  const words = lang === "de"
    ? { name: "Name", def: "Vorgabe", choices: "Auswahlliste" }
    : { name: "Name", def: "Default", choices: "Choice list" };
  // Every piece of the markup is its own monospace run, stretched to exactly CH px per
  // character (textLength), so the bracket under each part sits on it in any font.
  const CH = 11;
  const parts = [["{?"], ["Kunde", words.name], ["="], ["Meier", words.def], ["|"], ["Meier, Schulz", words.choices], ["}"]];
  let x = 20;
  let out = "";
  for (const [text, name] of parts) {
    const w = text.length * CH;
    out += `<text x="${x}" y="34" font-size="17" font-family="Consolas, ui-monospace, monospace" textLength="${w}" lengthAdjust="spacingAndGlyphs" fill="currentColor"${name ? "" : ' opacity="0.55"'}>${text}</text>`;
    if (name) {
      const mid = x + w / 2;
      out += `<path d="M ${x + 1} 44 V 50 H ${x + w - 1} V 44" fill="none" stroke="currentColor" stroke-width="1.5"/>` +
        `<line x1="${mid}" y1="50" x2="${mid}" y2="64" stroke="currentColor" stroke-width="1.5"/>` +
        label(mid, 80, name, { size: 12 });
    }
    x += w;
  }
  // Same 560 wide canvas as the other sketches, so it is drawn at their scale.
  return `<svg viewBox="0 0 560 92" xmlns="http://www.w3.org/2000/svg" role="img">${out}</svg>`;
}

function editorTimeline(lang) {
  const words = lang === "de"
    ? { timeline: "Zeitleiste", cut: "Schnittmarke", overlay: "Überlagerung", audio: "Tonspur" }
    : { timeline: "Timeline", cut: "Cut mark", overlay: "Overlay", audio: "Audio track" };
  // 26 waves of 20 px span the same 520 px as the timeline above them.
  const wave = "M 20 128 q 10 -12 20 0" + " t 20 0".repeat(25);
  return `<svg viewBox="0 0 560 140" xmlns="http://www.w3.org/2000/svg" role="img">` +
    box(80, 8, 160, 30) + label(160, 28, words.overlay, { size: 14 }) +
    box(20, 50, 520, 28) + label(380, 69, words.timeline, { size: 13 }) +
    `<line x1="250" y1="44" x2="250" y2="84" stroke="currentColor" stroke-width="2"/>` +
    label(250, 100, words.cut, { size: 13 }) +
    `<path d="${wave}" fill="none" stroke="currentColor" stroke-width="1"/>` +
    label(540, 100, words.audio, { size: 13, anchor: "end" }) +
    `</svg>`;
}

function chainSteps(lang) {
  const words = lang === "de" ? { step: "Schritt" } : { step: "Step" };
  const stepX = [20, 220, 420];
  return `<svg viewBox="0 0 560 70" xmlns="http://www.w3.org/2000/svg" role="img">` +
    stepX.map((x, i) => box(x, 26, 120, 36) + label(x + 60, 49, `${words.step} ${i + 1}`, { size: 14 })).join("") +
    arrow(140, 44, 220) + label(180, 20, "{?X}", { size: 13 }) +
    arrow(340, 44, 420) + label(380, 20, "{?Y}", { size: 13 }) +
    `</svg>`;
}

// The video editor's two sketches are drawn as small schematic screens: filled panels, an accent
// highlight on what the section explains, and theme colours through the .sk-* classes in
// styles/video.css (the sketches only ever show inside the video editor's help dialog).
const sk = {
  panel: (x, y, w, h, r = 8, cls = "sk-panel") => `<rect class="${cls}" x="${x}" y="${y}" width="${w}" height="${h}" rx="${r}"/>`,
  line: (x1, y1, x2, y2, cls = "sk-line") => `<line class="${cls}" x1="${x1}" y1="${y1}" x2="${x2}" y2="${y2}"/>`,
  text: (x, y, s, opts = {}) => label(x, y, s, { size: opts.size || 12.5, anchor: opts.anchor }).replace("<text ", `<text class="${opts.muted ? "sk-text-muted" : "sk-text"}" `),
};

function videoEditorLayout(lang) {
  const words = lang === "de"
    ? { preview: "Vorschau", controls: "Wiedergabe und Ton", timeline: "Zeitleiste", tabs: ["Bearbeiten", "Überlagerungen", "Export"] }
    : { preview: "Preview", controls: "Playback and sound", timeline: "Timeline", tabs: ["Edit", "Overlays", "Export"] };
  // The preview: a picture glyph (frame, sun, hills) over its name.
  const preview = sk.panel(10, 10, 368, 118, 10) +
    sk.panel(166, 28, 56, 40, 6, "sk-inset") +
    `<circle class="sk-solid-muted" cx="181" cy="41" r="5"/>` +
    `<path class="sk-fill-muted" d="M 170 64 L 186 50 L 196 58 L 205 47 L 218 64 Z"/>` +
    sk.text(194, 100, words.preview, { size: 14 });
  // The playback bar: a play button, the name, and two sound sliders (system and microphone).
  const controls = sk.panel(10, 136, 368, 30, 8) +
    `<circle class="sk-solid-muted" cx="30" cy="151" r="9"/><path class="sk-play" d="M 27 146.5 L 34.5 151 L 27 155.5 Z"/>` +
    sk.text(150, 156, words.controls, { size: 12.5 }) +
    [292, 336].map((x) => `<path class="sk-fill-muted" d="M ${x} 148 h 4 l 5 -4 v 14 l -5 -4 h -4 Z"/>` + sk.line(x + 13, 151, x + 30, 151, "sk-line sk-thin")).join("");
  // The timeline: a ruler of ticks, the kept strip and the playhead.
  const ticks = Array.from({ length: 11 }, (_, i) => sk.line(96 + i * 26, 191, 96 + i * 26, 195, "sk-line sk-thin")).join("");
  const timeline = sk.panel(10, 174, 368, 54, 8) +
    sk.text(22, 190, words.timeline, { size: 12.5, anchor: "start" }) + ticks +
    sk.panel(22, 198, 344, 20, 5, "sk-inset") +
    sk.line(150, 195, 150, 224, "sk-line sk-accent-line") + `<path class="sk-solid" d="M 144 192 h 12 l -6 7 Z"/>`;
  // The side panel: the tab control (the first tab chosen) with its three names, and the empty form below.
  const rows = words.tabs.map((w, i) => {
    const y = 78 + i * 28;
    return `<rect class="${i === 0 ? "sk-solid" : "sk-inset"}" x="402" y="${y - 8}" width="26" height="14" rx="7"/>` +
      sk.text(437, y + 4, w, { size: 12.5, anchor: "start" });
  }).join("");
  const side = sk.panel(390, 10, 160, 218, 10) +
    sk.panel(400, 20, 140, 28, 14, "sk-inset") + `<rect class="sk-hi" x="403" y="23" width="44" height="22" rx="11"/>` +
    `<rect class="sk-bar" x="455" y="31" width="20" height="6" rx="3"/><rect class="sk-bar" x="500" y="31" width="30" height="6" rx="3"/>` +
    rows +
    [166, 186, 206].map((y, i) => `<rect class="sk-bar" x="402" y="${y}" width="${[120, 96, 108][i]}" height="8" rx="4"/>`).join("");
  return `<svg class="ve-sk" viewBox="0 0 560 236" xmlns="http://www.w3.org/2000/svg" role="img">` + preview + controls + timeline + side + `</svg>`;
}

function videoTrimCut(lang) {
  const words = lang === "de"
    ? { trimmed: "gekürzt", sel: "Auswahl", cut: "herausgeschnitten" }
    : lang === "pl"
      ? { trimmed: "przycięte", sel: "Zaznaczenie", cut: "wycięte" }
      : { trimmed: "trimmed", sel: "Selection", cut: "cut out" };
  const top = 38;
  const h = 34;
  const mid = top + h / 2;
  // A leader from a part of the track down to its name.
  const leader = (x) => sk.line(x, top + h + 4, x, top + h + 14, "sk-line sk-thin");
  return `<svg class="ve-sk" viewBox="0 0 560 104" xmlns="http://www.w3.org/2000/svg" role="img">` +
    `<defs><pattern id="ve-sk-hatch" width="7" height="7" patternUnits="userSpaceOnUse" patternTransform="rotate(45)"><line class="sk-hatch-line" x1="0" y1="0" x2="0" y2="7"/></pattern></defs>` +
    // The whole recording, then the two trimmed ends dimmed and hatched.
    sk.panel(20, top, 520, h, 8) +
    `<path class="sk-hatch" d="M 28 ${top} H 80 V ${top + h} H 28 A 8 8 0 0 1 20 ${top + h - 8} V ${top + 8} A 8 8 0 0 1 28 ${top} Z"/>` +
    `<path class="sk-hatch" d="M 532 ${top} H 480 V ${top + h} H 532 A 8 8 0 0 0 540 ${top + h - 8} V ${top + 8} A 8 8 0 0 0 532 ${top} Z"/>` +
    sk.line(80, top - 4, 80, top + h + 4, "sk-line sk-heavy") + sk.line(480, top - 4, 480, top + h + 4, "sk-line sk-heavy") +
    // The selection from I to O.
    `<rect class="sk-hi" x="180" y="${top}" width="80" height="${h}" rx="3"/>` +
    sk.line(180, top - 8, 180, top, "sk-line sk-accent-line") + sk.line(260, top - 8, 260, top, "sk-line sk-accent-line") +
    sk.text(180, 22, "I", { size: 14, anchor: "middle" }) + sk.text(260, 22, "O", { size: 14, anchor: "middle" }) +
    // The cut: the part taken out of the middle, drawn as a dashed gap.
    `<rect class="sk-cut" x="340" y="${top + 3}" width="60" height="${h - 6}" rx="4"/>` +
    `<path class="sk-line sk-thin" d="M 361 ${mid - 6} L 379 ${mid + 6} M 379 ${mid - 6} L 361 ${mid + 6}"/>` +
    leader(50) + leader(220) + leader(370) + leader(510) +
    sk.text(50, 94, words.trimmed, { size: 12.5 }) + sk.text(220, 94, words.sel, { size: 12.5 }) +
    sk.text(370, 94, words.cut, { size: 12.5 }) + sk.text(510, 94, words.trimmed, { size: 12.5 }) +
    `</svg>`;
}

// Keyed the same way HELP_CONTENT entries reference them (`cat.sketch`).
export const HELP_SKETCHES = {
  flowToTarget,
  folderTypes,
  placeholderAnatomy,
  editorTimeline,
  chainSteps,
  videoEditorLayout,
  videoTrimCut,
};
