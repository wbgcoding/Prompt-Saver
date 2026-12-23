// Terms check: the shipped texts name the unit this app stores ("prompt", and its
// forms in each language) and keep the English word out of the languages that have their own.
// Run:  node tests/terms_check.js   Exit: 0 = clean, 1 = problems.
const fs = require("fs");
const path = require("path");

const REPO = path.resolve(__dirname, "..");

// How the unit is written in each language TODAY. Not derived: Polish and Romanian
// inflect it, Turkish agglutinates, and Chinese has a near-miss word (提示 = "hint")
// that must not be caught.
const FAMILY = {
  en: /\bprompts?\b/gi,
  de: /\bprompts?\b/gi,
  es: /\bprompts?\b/gi,
  it: /\bprompts?\b/gi,
  pt: /\bprompts?\b/gi,
  nl: /\bprompts?\b/gi,
  pl: /\bprompt\w*\b/gi,
  ro: /\bprompt\w*\b/gi,
  fr: /\bprompts?\b/gi,
  tr: /\bistem(?:ler)?(?:i|e|le|iyle|leri)?\b/gi,
  zh: /提示词/g,
  ja: /プロンプト/g,
};

const { I18N, FLOAT_TXT: FLOAT } = require("./i18n_load.js");

// A language whose own FAMILY pattern does not match the Latin word "Prompt" (tr, zh, ja)
// must not carry it in a visible string: a leaked "Prompt" there is a translation gap.
// The few places where the Latin word is deliberate are listed per language below, as the
// i18n key (or "float:<key>" for the compact floating-button strings). A new use fails
// until it is translated or added here on purpose; an entry that no longer matches fails
// too, so the list never goes stale.
const LOANWORD = /\bprompts?\b/gi;
const LOANWORD_ALLOWED = {
  // The literal "promt" / "prompt" typo pair is the example the text is about.
  zh: ["tipFuzzySearch"],
  ja: ["tipFuzzySearch"],
};

// Languages that must not contain the loanword at all: their FAMILY pattern cannot match "Prompt".
const nativeForm = (lang) => "Prompt".match(FAMILY[lang]) !== null;

// Problem lines for one language: every string with the loanword that is not allowed, and
// every allowed key that no longer carries it. The dictionaries are passed in for the self-check.
function loanwordProblems(lang, i18nLang, floatLang, allowed) {
  const out = [];
  const hits = new Set();
  const scan = (dict, prefix) => {
    for (const [k, v] of Object.entries(dict || {})) {
      if (!String(v).match(LOANWORD)) continue;
      hits.add(prefix + k);
      if (!allowed.includes(prefix + k)) out.push(`${lang} ${prefix}${k}: contains the English word "Prompt" (translate it, or allow it in LOANWORD_ALLOWED)`);
    }
  };
  scan(i18nLang, "");
  scan(floatLang, "float:");
  for (const k of allowed) if (!hits.has(k)) out.push(`${lang} ${k}: allowed in LOANWORD_ALLOWED but no longer contains the word (remove the entry)`);
  return out;
}

// One term per thing (the glossary): Prompt = the content, tile = a cell of the
// grid, floating button = the small always-on-top copy button over other apps (German
// "Schwebeknopf", English "floating button"). A tile is never called a button, and the
// floating button has no second name. Plain controls ("Button", "button") stay as they are.
const FORBIDDEN = {
  de: [
    [/[Ss]chwebend\w*\s+Buttons?/, "floating button is Schwebeknopf, not schwebender Button"],
    [/\bKn(?:opf|öpfe|opfs|öpfen)\b/, "a bare Knopf is no term; say Schwebeknopf, or Button for a control"],
    [/\bPill/i, "floating button is Schwebeknopf, not Pill"],
    [/[Aa]ls Button\b/, "a tile is a Kachel, not a Button"],
    [/\bPipette/, "the screen tool is the Farbpipette, not Pipette"],
    [/\b[Dd]ikt(?:at|ier)/, "Spracheingabe, not Diktat"],
    [/(?<!\()\bOCR\b/, "Texterkennung; OCR only in brackets behind it"],
    [/\bErfassen-/, "Aufnahmewerkzeuge, not Erfassen-Werkzeuge"],
    [/\bVerkettung/, "Kette, not Verkettung"],
    [/Wiederherstellungsschlüssel/, "Wiederherstellungsdatei, not Wiederherstellungsschlüssel"],
    [/[Vv]ertrauliche\w* (?:Kachel|Eintr)/, "vertrauliche Prompts, not Kacheln or Einträge"],
    [/Screenshot-Tool/, "Screenshot-Werkzeug, not Screenshot-Tool"],
    [/Bearbeiten-Dialog/, "Editor, not Bearbeiten-Dialog"],
    [/\bWebcam/, "Kamera, not Webcam"],
    [/\bMonitor/, "Bildschirm, not Monitor"],
    [/\b(?:Ansichts)?[Rr]eiter/, "Tab, not Reiter"],
  ],
  en: [
    [/\bpills?\b/i, "floating button, not pill"],
    [/\bfloating (?:tile|icon|bubble|pill)s?\b/i, "floating button, not floating tile or icon"],
    [/\b(?:attach|save|add)(?:ed)? as (?:a )?button\b/i, "a tile is a tile, not a button"],
    [/\bpipette/i, "color picker, not pipette"],
    [/\bdictat/i, "voice input, not dictation"],
    [/(?<!\()\bOCR\b/, "text recognition; OCR only in brackets behind it"],
    [/\brecovery keys?\b/i, "recovery file, not recovery key"],
    [/\bconfidential (?:tile|entr)/i, "confidential prompts, not tiles or entries"],
    [/\bedit dialog/i, "editor, not edit dialog"],
    [/\bwebcam/i, "camera, not webcam"],
    [/\bmonitors?\b/i, "screen, not monitor"],
  ],
};

// The editor's eyedropper picks a colour inside an open picture: another tool than the color picker.
const OTHER_THING = new Set(["snipEditEyedrop", "snipEditEyedropTip"]);

// The word for "tile" in each language; the two actions that create a tile from a capture
// ("save as ...", "attach as ...") must use it instead of the word for a button.
const TILE = {
  en: /\btile\b/i, de: /Kachel/, es: /mosaico/i, fr: /vignette/i, it: /riquadro/i, pt: /bloco/i,
  nl: /tegel/i, pl: /kafelek/i, ro: /dală/i, tr: /kutucuk/i, ja: /タイル/, zh: /磁贴/,
};
const TILE_KEYS = ["recAsTile", "snipKeepBtn"];

const problems = [];

const { HELP_FILES } = require("./help_load.js");
const helpSrc = HELP_FILES.map((name) => [name, fs.readFileSync(path.join(REPO, "ui", name), "utf8")]);
for (const [lang, rules] of Object.entries(FORBIDDEN)) {
  const texts = [
    ...Object.entries(I18N[lang] || {}),
    ...Object.entries(FLOAT[lang] || {}),
  ];
  for (const [re, why] of rules) {
    for (const [key, v] of texts) {
      if (OTHER_THING.has(key)) continue;
      if (re.test(String(v))) problems.push(`${lang} ${key}: ${why}`);
    }
    // The help files carry both languages; only a language's own forbidden
    // pattern can match its own text, so the raw sources are scanned for German and English.
    for (const [name, src] of helpSrc) {
      src.split("\n").forEach((line, i) => {
        if (re.test(line)) problems.push(`${name}:${i + 1} (${lang}): ${why}`);
      });
    }
  }
}
for (const lang of Object.keys(TILE)) {
  for (const key of TILE_KEYS) {
    const v = I18N[lang] && I18N[lang][key];
    if (!v || !TILE[lang].test(v)) problems.push(`${lang} ${key}: must name the tile ("${v}")`);
  }
}

// Self-check: a leaked loanword fails, an allowed key passes, a stale allowance fails.
if (loanwordProblems("tr", { a: "Yeni Prompt" }, {}, []).length !== 1 ||
    loanwordProblems("tr", { a: "Prompt" }, {}, ["a"]).length !== 0 ||
    loanwordProblems("tr", { a: "istem" }, {}, ["a"]).length !== 1) {
  problems.push("loanwordProblems no longer separates a leak, an allowed use and a stale allowance");
}
for (const lang of Object.keys(FAMILY)) {
  if (nativeForm(lang)) continue;
  problems.push(...loanwordProblems(lang, I18N[lang], FLOAT[lang], LOANWORD_ALLOWED[lang] || []));
}

for (const p of problems) console.log("FAIL", p);
console.log(problems.length ? `${problems.length} problem(s)` : "PASS");
process.exit(problems.length ? 1 : 0);
