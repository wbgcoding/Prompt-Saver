// Hardcoded user-facing text check.
//
// Every text the user reads comes from ui/i18n/<lang>.js (t("key")) or from the
// backend through ui/errors.js. This scan finds literal words that reach the screen
// from a place that bypasses the dictionaries:
//   * ui/*.html: text nodes without data-i18n / data-brand, and title, placeholder,
//     aria-label and alt attributes without their data-i18n-* twin;
//   * ui/*.js: string literals assigned to a text sink (textContent, innerText, title,
//     placeholder, aria-label, alt, label), passed to toast()/alert()/confirm()/
//     infoDialog()/confirmDialog() or written into markup through innerHTML.
// A hit that is technical (a language's own name, a unit, a format code) is listed in
// ALLOW with the reason. A new real hit fails the test: move the text to an i18n key.
//
// Run:  node tests/hardcoded_text_check.js      Exit: 0 = clean, 1 = problems.
const fs = require("fs");
const path = require("path");

const UI = path.join(__dirname, "..", "ui");
const { I18N } = require("./i18n_load.js");
const vm = require("vm");

// "<file>|<literal text>" -> why the literal is no translatable text.
const ALLOW = {
  // HTML fallbacks that script replaces before the window is shown.
  "index.html|Remove examples": "static fallback, views.js sets the counted examplesDismiss text on boot",
  "index.html|Update": "static fallback, about.js sets updateAvailable / whatsNewTitle before it opens",
  "index.html|© 2026 BGCoding": "copyright line, fixed by the brand rules",
  "snip.js|rgb( , , )": "CSS color function notation of the picked color",
};
// A language picker lists every language by its own name, never translated.
const ENDONYMS = new Set(["Deutsch", "English", "Español", "Français", "Italiano", "Nederlands", "Polski", "Português", "Română", "Türkçe", "日本語", "中文"]);
// A shortcut shown next to a label: key names are not translated.
const KEY_HINT = /^\(?(?:ESC|Enter|Ctrl|Shift|Alt)(?:\+\w+)*\)?$/;

// The snip overlay seeds its hint texts (en/de) before the dictionary has loaded, so a
// German user never sees an English flash. Each seed must equal the real text.
const SEED_KEYS = { hint: "snipHint", failed: "snipFailed", pick: "pickHint", pickFailed: "pickFailed", ocrNoLang: "snipOcrNoLang", recHint: "recPickHint" };
const seedTexts = new Set();
{
  const src = fs.readFileSync(path.join(UI, "snip.js"), "utf8").replace(/\r\n/g, "\n");
  const m = src.match(/const SEED = (\{[\s\S]*?\n\});/);
  const seed = m ? vm.runInNewContext("(" + m[1] + ")") : null;
  const problems0 = [];
  for (const lang of ["en", "de"]) {
    for (const [field, key] of Object.entries(SEED_KEYS)) {
      const have = seed && seed[lang] && seed[lang][field];
      if (have !== I18N[lang][key]) problems0.push(`snip.js SEED.${lang}.${field} differs from i18n '${key}'`);
      if (have) seedTexts.add(have);
    }
  }
  var seedProblems = problems0;
}

// Files whose literals are the translated text itself: the help articles carry their
// EN and DE text in one table (tests/help_style_check.js and help_paths_check.js guard it).
const CONTENT_FILES = new Set(["help.js", "helpContentEn.js", "helpContentDe.js"]);
const WORD = /\p{L}{3,}/u;
const hits = [...seedProblems];
const used = new Set();
function report(file, line, kind, text) {
  const clean = text.replace(/\s+/g, " ").trim();
  if (!WORD.test(clean)) return;
  // Object properties and node APIs also carry keys, ids and option names: only a
  // literal that reads like prose (a space, or a capitalised word) counts there.
  if ((kind === "prop" || kind === "node") && !/\s|^\p{Lu}\p{Ll}/u.test(clean)) return;
  const key = `${file}|${clean}`;
  if (key in ALLOW) { used.add(key); return; }
  if (CONTENT_FILES.has(file) || clean.startsWith("<")) return;
  if (file === "snip.js" && seedTexts.has(clean)) return;
  if (ENDONYMS.has(clean) || KEY_HINT.test(clean)) return;
  hits.push(`${file}:${line} ${kind} ${JSON.stringify(clean.slice(0, 70))}`);
}

// ---- HTML ----
const VOID_TAGS = new Set(["area", "base", "br", "col", "embed", "hr", "img", "input", "link", "meta", "source", "track", "wbr"]);
// Candidate texts of a markup string, comments and script/style already blanked: text nodes
// whose parent element carries no data-i18n / data-brand (the parent decides, also for text
// that follows an inline child), and title / placeholder / aria-label / alt attributes
// without their data-i18n-* twin. Yields { kind, text, index }.
function* htmlCandidates(s) {
  const re = /<(\/?)([a-zA-Z][a-zA-Z0-9-]*)((?:"[^"]*"|'[^']*'|[^>"'])*)>/g;
  const stack = [];
  let m, last = 0;
  while ((m = re.exec(s))) {
    const txt = s.slice(last, m.index);
    last = re.lastIndex;
    const parent = stack[stack.length - 1];
    if (parent && parent.tag !== "title" && !/data-i18n(?!-)|data-brand/.test(parent.attrs)) yield { kind: "text", text: txt, index: m.index - txt.length };
    const tag = m[2].toLowerCase();
    if (m[1]) {
      for (let k = stack.length - 1; k >= 0; k--) if (stack[k].tag === tag) { stack.length = k; break; }
    } else {
      for (const a of m[3].matchAll(/\s(title|placeholder|aria-label|alt)="([^"]*)"/g)) {
        const twin = a[1] === "aria-label" ? "aria" : a[1] === "placeholder" ? "ph" : a[1];
        if (!new RegExp(`data-i18n-${twin}\\b`).test(m[3])) yield { kind: a[1], text: a[2], index: m.index };
      }
      if (!VOID_TAGS.has(tag) && !/\/\s*$/.test(m[3])) stack.push({ tag, attrs: m[3] });
    }
  }
}
// Fixtures: text after an inline child is still the parent's text.
{
  const words = (html) => [...htmlCandidates(html)].filter((c) => WORD.test(c.text)).map((c) => c.text.trim());
  const selfTest = [
    ["<p><b>x</b> Hardcoded words</p>", ["Hardcoded words"]],
    ['<label><span class="ic"></span>Show grid</label>', ["Show grid"]],
    ['<p data-i18n="k"><b>x</b> Fallback</p>', []],
    ["<p>first<br>second line</p>", ["first", "second line"]],
  ];
  for (const [html, want] of selfTest) {
    const got = words(html);
    if (JSON.stringify(got) !== JSON.stringify(want)) hits.push(`html scan self-test ${JSON.stringify(html)}: got ${JSON.stringify(got)}, expected ${JSON.stringify(want)}`);
  }
}
for (const f of fs.readdirSync(UI).filter((n) => n.endsWith(".html"))) {
  const blank = (m) => m.replace(/[^\n]/g, " ");
  const s = fs.readFileSync(path.join(UI, f), "utf8").replace(/\r\n/g, "\n")
    .replace(/<!--[\s\S]*?--!?>/g, blank).replace(/<script\b[^>]*>[\s\S]*?<\/script\b[^>]*>/gi, blank).replace(/<style\b[^>]*>[\s\S]*?<\/style\b[^>]*>/gi, blank);
  const lineOf = (i) => s.slice(0, i).split("\n").length;
  for (const c of htmlCandidates(s)) report(f, lineOf(c.index), c.kind, c.text);
}

// ---- JS ----
// Comments out, string contents kept: a line-wise scan is enough because every sink
// and its literal sit in one statement. Block comments are blanked first.
const SINK_ASSIGN = /\.(?:textContent|innerText|title|placeholder|ariaLabel|alt|label)\s*=(?!=)\s*([^;]*)/g;
const SINK_ATTR = /setAttribute\(\s*["'](?:title|aria-label|placeholder|alt)["']\s*,\s*([^;]*)/g;
const SINK_CALL = /(?<![\w.$])(?:alert|confirm|toast|infoDialog|confirmDialog)\(([^;]*)/g;
// A literal in an options object or a text node API.
const SINK_PROP = /(?<![\w$.])(?:title|message|label|text|body|hint|tip|tooltip|confirmLabel|cancelLabel|okLabel|placeholder|caption|heading|description|msg|detail|reason)\s*:\s*([^;]*)/g;
const SINK_NODE = /(?:createTextNode|new Option|insertAdjacentText|\.append|\.prepend|\.replaceChildren|\.setAttribute\(\s*["'](?:data-tip|data-tip-name|data-tip-hint)["']\s*,|dataset\.(?:tip|tipName|tipHint)\s*=(?!=))\s*\(?([^;]*)/g;
const SINK_HTML = /(?:\.innerHTML\s*\+?=|insertAdjacentHTML\([^,]+,)\s*([^;]*)/g;

// Calls whose arguments are keys, selectors, ids or formats, never text: their whole
// argument list is cut out before the literals are read.
const KEY_CALLS = /(?<![\w$])(?:t|tx|fill|flag|optFlag|includes|startsWith|endsWith|indexOf|invoke|getAttribute|hasAttribute|replace|replaceAll|toLocaleString|toLocaleDateString|toLocaleTimeString|fmtUnit|errMessageLogged|muteKey|querySelector|querySelectorAll|closest|matches|classList\.\w+|setProperty|getPropertyValue|dispatchEvent|Intl\.\w+)\(/g;
function cutCalls(expr) {
  for (let m; (m = KEY_CALLS.exec(expr));) {
    let depth = 1, i = KEY_CALLS.lastIndex;
    while (i < expr.length && depth) {
      const c = expr[i];
      if (c === '"' || c === "'" || c === "`") { const q = c; for (i++; i < expr.length && expr[i] !== q; i++) if (expr[i] === "\\") i++; }
      else if (c === "(") depth++;
      else if (c === ")") depth--;
      i++;
    }
    expr = expr.slice(0, m.index) + " " + expr.slice(i);
    KEY_CALLS.lastIndex = m.index;
  }
  return expr;
}
// String literals of an expression, ${...} parts cut out.
function literals(expr) {
  // A comparison against a literal ("state === \"done\"") is logic, not text.
  expr = cutCalls(expr).replace(/[=!]==?\s*(["'`])(?:(?!\1).)*\1/g, " ");
  const out = [];
  const re = /"((?:[^"\\]|\\.)*)"|'((?:[^'\\]|\\.)*)'|`((?:[^`\\]|\\.)*)`/g;
  let m;
  while ((m = re.exec(expr))) {
    const body = m[1] ?? m[2] ?? m[3];
    out.push(body.replace(/\$\{[^}]*\}/g, " "));
  }
  return out;
}
// Words between tags of a markup literal (attribute values and tag names are not text).
function markupText(lit) {
  return lit.split(/<[^>]*>/).join(" ");
}

for (const f of fs.readdirSync(UI).filter((n) => n.endsWith(".js"))) {
  const src = fs.readFileSync(path.join(UI, f), "utf8").replace(/\r\n/g, "\n")
    .replace(/\/\*[\s\S]*?\*\//g, (m) => m.replace(/[^\n]/g, " "));
  src.split("\n").forEach((raw, i) => {
    // A line comment starts at "//" outside a string; the cheap test is enough here
    // because a "//" inside a literal (a URL) never carries a word we would miss.
    const line = raw.replace(/^\s*\/\/.*$/, "").replace(/\s\/\/\s.*$/, "");
    if (!line.trim()) return;
    for (const [re, kind] of [[SINK_ASSIGN, "assign"], [SINK_ATTR, "attr"], [SINK_CALL, "call"], [SINK_PROP, "prop"], [SINK_NODE, "node"]]) {
      re.lastIndex = 0;
      for (let m; (m = re.exec(line));) for (const lit of literals(m[1])) report(f, i + 1, kind, lit);
    }
    SINK_HTML.lastIndex = 0;
    for (let m; (m = SINK_HTML.exec(line));) for (const lit of literals(m[1])) report(f, i + 1, "markup", markupText(lit));
  });
}

for (const k of Object.keys(ALLOW)) if (!used.has(k)) hits.push(`stale ALLOW entry: ${k}`);

if (hits.length) {
  console.log(hits.join("\n"));
  console.log(`FAIL: ${hits.length} hardcoded text problem(s)`);
  process.exit(1);
}
console.log("PASS");
