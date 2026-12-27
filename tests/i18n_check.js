// Translation consistency check.
//
//   * every language object must carry exactly the same keys as `en`,
//   * every t("literal") / data-i18n="…" key used in ui/ must exist in `en`,
//   * the static fallback text of every data-i18n element in ui/*.html equals its
//     `en` string (keys with {app} excepted),
//   * fails on strings defined in `en` that nothing references (allow-list: tests/i18n_keep.json).
//
// Run:  node tests/i18n_check.js      Exit: 0 = clean, 1 = problems.
const fs = require("fs");
const path = require("path");
const { LANGS, I18N, FLOAT_TXT } = require("./i18n_load.js");

const REPO = path.resolve(__dirname, "..");
const UI = path.join(REPO, "ui");

// The dictionaries live in ui/i18n/<code>.js; tests/i18n_load.js evaluates them.

const langs = Object.keys(I18N);
const en = new Set(Object.keys(I18N.en));
const problems = [];

for (const lang of langs) {
  const keys = new Set(Object.keys(I18N[lang]));
  for (const k of en) if (!keys.has(k)) problems.push(`${lang}: missing '${k}'`);
  for (const k of keys) if (!en.has(k)) problems.push(`${lang}: has '${k}' which en does not`);
  const empty = [...keys].filter((k) => !String(I18N[lang][k]).trim());
  for (const k of empty) problems.push(`${lang}: '${k}' is empty`);
  // The Escape key is written "ESC" in every visible text.
  // A help text that quotes a control names it as that language's control is labelled, and a search
  // operator is typed with the plain colon.
  const labels = new Set(Object.values(I18N[lang]));
  for (const [k, v] of Object.entries(I18N[lang])) {
    for (const m of String(v).matchAll(/\[\[(.*?)\]\]/g)) if (!labels.has(m[1])) problems.push(`${lang}: '${k}' quotes [[${m[1]}]], which no control is called`);
    if (/\b(tag|var|text|name)：/i.test(String(v))) problems.push(`${lang}: '${k}' shows a search operator with a full-width colon`);
  }
  for (const [k, v] of Object.entries(I18N[lang])) if (/\bEscape\b|\bEsc\b/.test(String(v))) problems.push(`${lang}: '${k}' names the Escape key other than "ESC"`);
  // A placeholder dropped in translation ships a sentence with a hole in it: the
  // count, the app name or the value never appears. Compare against en.
  if (lang !== "en") {
    for (const k of keys) {
      if (!en.has(k)) continue;
      // Only the tokens t()/the call sites really substitute. The variable-syntax
      // examples ("{?Name}") are translated on purpose and are not holes.
      const holes = (s) => (String(s).match(/\{(?:app|n|v|f|name|path|mode)\}/g) || []).sort().join(",");
      const want = holes(I18N.en[k]);
      const got = holes(I18N[lang][k]);
      if (want !== got) problems.push(`${lang}: '${k}' has placeholders [${got}] instead of [${want}]`);
    }
  }
}

// A text that English closes with a sentence mark is closed in every language.
const closed = (s) => /[.!?\u2026\u3002\uFF01\uFF1F\uFF0E][)\]"'\u201C\u201D\u00BB\u300D\u300F\uFF09]*\s*$/.test(String(s));
for (const lang of LANGS) {
  for (const [k, v] of Object.entries(I18N[lang])) {
    if (I18N.en[k] !== undefined && closed(I18N.en[k]) && !closed(v)) problems.push(`${lang}: '${k}' lacks the closing mark English has`);
  }
}

// Every language file under ui/i18n/ (float.js aside) must belong to a code in LANGS,
// and every code in LANGS must have its file.
const files = fs.readdirSync(path.join(UI, "i18n")).filter((f) => f.endsWith(".js") && f !== "float.js").map((f) => f.slice(0, -3));
for (const f of files) if (!LANGS.includes(f)) problems.push(`ui/i18n/${f}.js has no matching code in LANGS`);
for (const c of LANGS) if (!files.includes(c)) problems.push(`LANGS lists '${c}' but ui/i18n/${c}.js is missing`);
// The settings section and the expert tab for the same area carry the same name in every language.
for (const lang of langs) {
  if (I18N[lang].settingsSecAppearance !== I18N[lang].expTabAppearance) problems.push(`settings section and expert tab name the same area differently: ${lang}`);
}
// A tooltip that names a label plus its right-click action is two lines: the label, then
// "Right-click: ..." on its own line. A trailing "(...)" or a missing line break fails.
const TWO_LINE_TIPS = ["snipBtnTip", "recordBtnTip", "pickerTitle", "addFile", "ocrBtnTitle"];
for (const lang of langs) {
  for (const k of TWO_LINE_TIPS) {
    const v = String(I18N[lang][k]);
    const lines = v.split("\n");
    if (lines.length !== 2 || !lines[0].trim() || !lines[1].trim()) problems.push(`${lang}: '${k}' must be a label line plus a right-click line`);
    else if (/[(（][^()（）]*[)）]\s*$/.test(lines[1])) problems.push(`${lang}: '${k}' keeps the right-click hint in parentheses`);
  }
}
// The loader's own list must be the same set (it cannot be required from Node: it is
// an ES module that imports the DOM-side helpers).
const loaderLangs = (fs.readFileSync(path.join(UI, "i18n.js"), "utf8").match(/export const LANGS = \[([^\]]*)\]/) || [])[1];
const loaderSet = (loaderLangs || "").match(/"([a-z]+)"/g) || [];
if (loaderSet.map((x) => x.slice(1, -1)).join(",") !== LANGS.join(",")) problems.push("ui/i18n.js LANGS differs from the language files");

// Compact strings (FLOAT_TXT): every language carries exactly the en keys and the
// same {...} tokens as en.
{
  const fen = new Set(Object.keys(FLOAT_TXT.en));
  const tok = (s) => (String(s).match(/\{[^}]*\}/g) || []).sort().join(",");
  for (const lang of LANGS) {
    const dict = FLOAT_TXT[lang];
    if (!dict) { problems.push(`FLOAT_TXT: no block for '${lang}'`); continue; }
    for (const k of fen) if (!(k in dict)) problems.push(`FLOAT_TXT ${lang}: missing '${k}'`);
    for (const k of Object.keys(dict)) {
      if (!fen.has(k)) { problems.push(`FLOAT_TXT ${lang}: has '${k}' which en does not`); continue; }
      if (!String(dict[k]).trim()) problems.push(`FLOAT_TXT ${lang}: '${k}' is empty`);
      if (tok(dict[k]) !== tok(FLOAT_TXT.en[k])) problems.push(`FLOAT_TXT ${lang}: '${k}' has tokens [${tok(dict[k])}] instead of [${tok(FLOAT_TXT.en[k])}]`);
    }
  }
}

// The compact windows (pill, pill folder, quick launcher, placeholder prompt) take
// their texts from compactTexts() through a static import: no dynamic import of the
// loader, no full dictionary, no reach into a language file.
for (const f of ["floating.js", "folder.js", "launcher.js", "vars.js"]) {
  const text = fs
    .readFileSync(path.join(UI, f), "utf8")
    .replace(/\/\*[\s\S]*?\*\//g, "")
    .replace(/^\s*\/\/.*$/gm, "");
  if (/import\(\s*["'`]\.\/i18n/.test(text)) problems.push(`ui/${f} imports the text loader dynamically`);
  if (/\b(fullTexts|loadLang)\b/.test(text)) problems.push(`ui/${f} uses the full dictionary loader`);
  if (/i18n\//.test(text)) problems.push(`ui/${f} reaches into a path under i18n/`);
}

// No window besides the loader and main.js touches a dictionary object: the others
// go through compactTexts() or fullTexts() only, and a window uses just one of the two
// (the compact windows never ask for the full dictionary, the big ones never read the
// compact strings).
const stripComments = (text) => text.replace(/\/\*[\s\S]*?\*\//g, "").replace(/^\s*\/\/.*$/gm, "");
const COMPACT_WINDOWS = ["floating.js", "folder.js", "launcher.js", "vars.js"];
const FULL_WINDOWS = ["camera.js", "videoCore.js", "recbar.js", "snip.js"];
for (const f of fs.readdirSync(UI).filter((n) => n.endsWith(".js") && n !== "i18n.js" && n !== "main.js")) {
  const text = stripComments(fs.readFileSync(path.join(UI, f), "utf8"));
  if (/\bI18N\b/.test(text)) problems.push(`ui/${f} reads the I18N dictionary directly`);
  if (/FLOAT_TXT\[/.test(text)) problems.push(`ui/${f} reads FLOAT_TXT directly`);
  if (FULL_WINDOWS.includes(f) && /\bcompactTexts\b/.test(text)) problems.push(`ui/${f} should use fullTexts only`);
  if (FULL_WINDOWS.includes(f) && !/\bfullTexts\b/.test(text)) problems.push(`ui/${f} never calls fullTexts`);
  if (COMPACT_WINDOWS.includes(f) && !/\bcompactTexts\b/.test(text)) problems.push(`ui/${f} never calls compactTexts`);
}

// Keys actually referenced from the UI code.
const code = fs
  .readdirSync(UI)
  .filter((f) => f.endsWith(".js") || f.endsWith(".html"))
  .filter((f) => f !== "i18n.js")
  .map((f) => fs.readFileSync(path.join(UI, f), "utf8"))
  .join("\n");

const used = new Set();
for (const m of code.matchAll(/\bt\("([^"]+)"\)/g)) used.add(m[1]);
for (const m of code.matchAll(/data-i18n(?:-title|-ph|-aria)?="([^"]+)"/g)) used.add(m[1]);

for (const k of used) if (!en.has(k)) problems.push(`ui code uses '${k}', which en does not define`);

// The static text of every data-i18n element in a ui/*.html page is only a
// fallback shown until applyI18n() runs. It must equal the English string, or
// the page flashes (or, when the script fails, keeps) a different wording.
// Keys whose English string carries {app} are skipped: the fallback cannot spell
// the product name.
const decodeEntities = (s) =>
  s
    .replace(/&hellip;/g, "…")
    .replace(/&times;/g, "×")
    .replace(/&lt;/g, "<")
    .replace(/&gt;/g, ">")
    .replace(/&quot;/g, '"')
    .replace(/&#39;/g, "'")
    .replace(/&amp;/g, "&");
const squash = (s) => s.replace(/\s+/g, " ").trim();
for (const file of fs.readdirSync(UI).filter((f) => f.endsWith(".html"))) {
  const html = fs.readFileSync(path.join(UI, file), "utf8");
  const re = /<([a-z0-9]+)[^>]*\sdata-i18n="([^"]+)"[^>]*>([^<]*)<\/\1>/g;
  for (const m of html.matchAll(re)) {
    const key = m[2];
    const fallback = squash(decodeEntities(m[3]));
    if (!fallback || typeof I18N.en[key] !== "string") continue;
    if (I18N.en[key].includes("{app}")) continue;
    const want = squash(I18N.en[key]);
    if (fallback === want) continue;
    const line = html.slice(0, m.index).split("\n").length;
    problems.push(`fallback: ${file}:${line} ${key} html="${fallback}" en="${want}"`);
  }
}

// Strings that nothing references are dead weight in twelve files. A key counts as
// used when it appears as a quoted literal (or as `.key` off the language object) in
// the UI code, in the backend sources (tray, error and model labels travel as keys),
// or in tools/, or when it belongs to a family the code builds at runtime. The families:
//   tip<Setting>       one per entry of EXPERT_TIPS in ui/expertConfig.js
//   optRecFormat<Ext>  one per entry of VIDEO_FORMATS in ui/floatShared.js
//   optVeScale<N>[pct] one per entry of the scale presets in ui/videoEditPanel.js
// A key used in a way this scan cannot see goes into tests/i18n_keep.json with the
// reason; an entry that is no longer needed fails too.
const walkFiles = (dir, exts, skip, out = []) => {
  for (const e of fs.readdirSync(dir, { withFileTypes: true })) {
    if (skip.includes(e.name)) continue;
    const p = path.join(dir, e.name);
    if (e.isDirectory()) walkFiles(p, exts, skip, out);
    else if (exts.some((x) => e.name.endsWith(x))) out.push(p);
  }
  return out;
};
const sourceText = [
  ...walkFiles(UI, [".js", ".html"], ["i18n", "assets", "styles"]).filter((f) => path.basename(f) !== "i18n.js"),
  ...walkFiles(path.join(REPO, "src-tauri", "src"), [".rs"], ["tests"]),
  ...(fs.existsSync(path.join(REPO, "tools")) ? walkFiles(path.join(REPO, "tools"), [".js", ".py", ".ps1"], []) : []),
].map((f) => stripComments(fs.readFileSync(f, "utf8"))).join("\n");

const listIn = (file, name) => {
  const m = fs.readFileSync(path.join(UI, file), "utf8").match(new RegExp(`\\b${name}\\s*=\\s*\\[([\\s\\S]*?)\\n?\\];?`));
  const items = m ? stripComments(m[1]).match(/"[^"]+"|\d+/g) : null;
  if (!items) problems.push(`ui/${file}: could not read ${name} (the unused-key scan needs it)`);
  return (items || []).map((s) => s.replace(/"/g, ""));
};
const cap = (s) => s[0].toUpperCase() + s.slice(1);
const familyKeys = new Set([
  ...listIn("expertConfig.js", "EXPERT_TIPS").map((k) => "tip" + cap(k)),
  ...listIn("floatShared.js", "VIDEO_FORMATS").map((f) => "optRecFormat" + cap(f)),
  ...listIn("videoEditPanel.js", "SCALE_HEIGHT_PRESETS").map((h) => `optVeScale${h}`),
  ...listIn("videoEditPanel.js", "SCALE_PERCENT_PRESETS").map((p) => `optVeScale${p}pct`),
]);
const isReferenced = (k) =>
  used.has(k) ||
  familyKeys.has(k) ||
  new RegExp(`["'\`]${k}["'\`]|\\.${k}\\b`).test(sourceText);

const keepFile = path.join(__dirname, "i18n_keep.json");
const keep = fs.existsSync(keepFile) ? JSON.parse(fs.readFileSync(keepFile, "utf8")) : {};
for (const [k, why] of Object.entries(keep)) {
  if (!en.has(k)) problems.push(`i18n_keep.json: '${k}' is not a key of en`);
  else if (!String(why).trim()) problems.push(`i18n_keep.json: '${k}' has no reason`);
  else if (isReferenced(k)) problems.push(`i18n_keep.json: '${k}' is referenced after all, drop the entry`);
}
for (const k of en) if (!isReferenced(k) && !(k in keep)) problems.push(`unused key '${k}': remove it from every language or list it in tests/i18n_keep.json`);

console.log(`languages: ${langs.length}, keys per language: ${en.size}`);
// The language picker lists "auto" first, then the Latin-script names sorted by their own
// spelling, then the non-Latin ones (zh, ja), and offers exactly the codes in LANGS.
{
  const html = fs.readFileSync(path.join(UI, "index.html"), "utf8");
  const from = html.indexOf('<select id="lang-select"');
  const sel = from < 0 ? "" : html.slice(from, html.indexOf("</select>", from));
  const opts = [...sel.matchAll(/<option value="([^"]*)"[^>]*>([^<]*)<\/option>/g)].map((m) => ({ code: m[1], name: m[2].trim() }));
  if (!opts.length) problems.push("ui/index.html: no #lang-select options found");
  else {
    if (opts[0].code !== "auto") problems.push("lang-select: 'auto' must be the first option");
    const rest = opts.filter((o) => o.code !== "auto");
    if ([...rest.map((o) => o.code)].sort().join(",") !== [...LANGS].sort().join(",")) problems.push("lang-select: option values differ from LANGS");
    const latin = rest.filter((o) => /^[\p{Script=Latin}]/u.test(o.name));
    const other = rest.filter((o) => !/^[\p{Script=Latin}]/u.test(o.name));
    if (rest.slice(0, latin.length).some((o, i) => o !== latin[i])) problems.push("lang-select: Latin-script names must come before the others");
    for (let i = 1; i < latin.length; i++) if (latin[i - 1].name.localeCompare(latin[i].name, "en") > 0) problems.push(`lang-select: '${latin[i - 1].name}' must not come before '${latin[i].name}'`);
    if (other.map((o) => o.code).join(",") !== "zh,ja") problems.push("lang-select: the non-Latin names must be zh, then ja");
  }
}

// Wording that must stay true to what the app does, and one spelling per language.
const banned = (lang, keys, re, why) => {
  for (const k of keys || Object.keys(I18N[lang])) if (re.test(String(I18N[lang][k]))) problems.push(`${lang}: '${k}' ${why}`);
};
const cropKeys = ["recCropNoticeMsg", "flagRecCropNotice", "tipRecCropNotice"];
banned("en", cropKeys, /cut off/i, "says part of the picture is lost");
banned("de", cropKeys, /fehlt|abgeschnitten/i, "says part of the picture is lost");
if (!/backup/i.test(I18N.en.deleteDataTip)) problems.push("en: deleteDataTip does not name the safety backup");
if (!/Sicherung/.test(I18N.de.deleteDataTip)) problems.push("de: deleteDataTip does not name the safety backup");
banned("en", ["secretRenewMsg"], /new password/i, "promises a new password");
banned("de", ["secretRenewMsg"], /neue Passwort/, "promises a new password");
// One item must not read "1 prompts": these counts stand behind a colon instead.
const counts = ["helpHits", "batchTagAddDone", "batchDeleteDone", "exportDone", "batchArchiveDone", "secretExportMsg", "secretExportSkipMsg", "tagMergeTargetMsg", "backupFolderMoved", "backupFolderLeft"];
banned("en", counts, /\{n\}\)?\s+(confidential\s+)?(prompts|results|backups)/i, "needs a singular");
banned("pt", null, /ficheiro|(^|[^\p{L}])definições|aceder|^A \p{L}+[aei]r /u, "is European Portuguese");
banned("ro", null, /Folosiți|Alegeți|Apăsați|\bdosar/, "breaks address or folder wording");
banned("tr", Object.keys(I18N.tr).filter((k) => k !== "flagVoicePunct" && k !== "flagBarToggles"), /komut/i, "calls a prompt a command");
for (const lang of ["zh", "ja"]) banned(lang, null, /[\u3040-\u30ff\u3400-\u9fff][,:?!;][\u3040-\u30ff\u3400-\u9fff]/, "has a half-width mark between CJK characters");
for (const lang of LANGS) banned(lang, null, /Prompt[ -]Saver/, "spells the product name instead of {app}");

// Sync states and restore share their verbs with the buttons; one word per thing and language.
banned("zh", Object.keys(I18N.zh).filter((k) => k !== "winRestore"), /还原/, "restores with another verb than the buttons");
banned("zh", null, /录像/, "names a recording differently than the rest");
banned("ja", Object.keys(I18N.ja).filter((k) => k !== "example3Text"), /[\u3040-\u30ff\u3400-\u9fff」』）}]:|(?<!\b(?:tag|var)):\s?[\u3040-\u30ff\u3400-\u9fff「]/, "has a half-width colon in Japanese text");
banned("nl", null, /[‘][^’]*’|\bopnames\b/, "breaks the quote style or the plural of opname");
banned("fr", null, /’/, "uses the curved apostrophe");
banned("it", null, /’/, "uses the curved apostrophe");
banned("pt", null, /prévia/i, "calls the preview something else");
banned("tr", null, /senkron|kitaplık|(^|[^\p{L}])öge|ses (kanal|parça)/iu, "leaves the Turkish glossary");
banned("tr", ["veTrimToSel", "veTrimGroup", "veSkTrimmed", "veHelpCutTitle", "veCutOutside"], /kırp/i, "calls trimming cropping");
banned("pl", null, /(^|[\s(])two(i|ich|je|ja|im|imi|jej|ją)(?!\p{L})/u, "writes the address in lower case");
for (const lang of ["fr", "ro"]) if (I18N[lang].optRecQualityHigh !== I18N[lang].veQualityHigh) problems.push(`${lang}: the two 'High' quality levels differ`);
// A button named in [[...]] in the video editor help is written exactly like its label.
for (const lang of LANGS) {
  for (const [key, text] of Object.entries(I18N[lang])) {
    for (const [, name] of String(I18N.en[key] || "").matchAll(/\[\[([^\]]+)\]\]/g)) {
      const at = [...String(I18N.en[key]).matchAll(/\[\[([^\]]+)\]\]/g)].map((m) => m[1]).indexOf(name);
      const used = [...String(text).matchAll(/\[\[([^\]]+)\]\]/g)].map((m) => m[1]);
      const labels = Object.keys(I18N.en).filter((k) => I18N.en[k] === name);
      if (labels.length && at >= 0 && !used.some((u) => labels.some((k) => I18N[lang][k] === u))) problems.push(`${lang}: '${key}' quotes a button that is not called '${name}'`);
    }
  }
}

for (const p of problems) console.log("FAIL", p);
console.log(problems.length ? `${problems.length} problem(s)` : "PASS");
process.exit(problems.length ? 1 : 0);
