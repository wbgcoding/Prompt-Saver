// Voice command post-processing checks (ui/voice.js).
// Run:  node tests/voice_check.js      Exit: 0 = clean, 1 = problems.
const path = require("path");
const { pathToFileURL } = require("url");

const finished = require("./finish_guard.js")();
async function main() {
  const { applyVoiceCommands, VOICE_PUNCT, VOICE_FUNCS, VOICE_LITERAL_WORD } = await import(pathToFileURL(path.join(__dirname, "..", "ui", "voice.js")).href);
  const source = require("fs").readFileSync(path.join(__dirname, "..", "ui", "dictation.js"), "utf8").replace(/\r\n/g, "\n");
  const from = source.indexOf("export function voiceJoiner(");
  const voiceJoiner = new Function(`${source.slice(from, source.indexOf("\n}\n", from) + 2).replace("export ", "")}; return voiceJoiner;`)();

  const problems = [];
  const check = (label, actual, expected) => {
    if (actual !== expected) problems.push(`${label}: got ${JSON.stringify(actual)}, expected ${JSON.stringify(expected)}`);
  };

  const on = (text, extra) => applyVoiceCommands(text, { punct: true, autoCaps: true, lang: "de", ...extra });

  // Dictation hands the chosen engine to every post-processing call, so Whisper text gets the
  // whole-phrase command rules.
  const dictation = require("fs").readFileSync(path.join(__dirname, "..", "ui", "dictation.js"), "utf8");
  const calls = dictation.match(/applyVoiceCommands\([^;]*?\}\)/gs) || [];
  check("dictation calls found", calls.length >= 2, true);
  for (const c of calls) check("dictation call passes the engine", /engine:\s*txt\("voiceEngine"\)/.test(c), true);

  // Phrases said one after another (a pause between them) read like one phrase.
  for (const lang of Object.keys(VOICE_PUNCT)) {
    const cjk = lang === "zh" || lang === "ja";
    const [a, b] = cjk ? ["你好", "世界"] : ["alpha", "beta"];
    const word = (table, value) => Object.keys(table[lang]).find((k) => table[lang][k] === value);
    const cases = [
      [a, word(VOICE_PUNCT, ","), b, word(VOICE_PUNCT, "?")],
      [a, word(VOICE_FUNCS, "\n"), b],
      [a, word(VOICE_PUNCT, "-"), b],
      [a, word(VOICE_PUNCT, "/"), b],
      [a, word(VOICE_PUNCT, "("), b, word(VOICE_PUNCT, ")")],
      [a, word(VOICE_PUNCT, '"'), b, word(VOICE_PUNCT, '"')],
    ];
    for (const phrases of cases) {
      const say = (s) => applyVoiceCommands(s, { punct: true, autoCaps: false, lang });
      let whole = say(phrases.join(cjk ? "" : " "));
      // The quote command alternates inside one phrase only, so each phrase is judged alone.
      if (phrases.includes(word(VOICE_PUNCT, '"'))) whole = cjk ? `${a}"${b}"` : `${a} "${b}"`;
      let text = "";
      for (const p of phrases) { const chunk = say(p); text += voiceJoiner(text, chunk) + chunk; }
      check(`${lang} in pieces: ${phrases.join(" | ")}`, text, whole);
    }
  }
  check("zh: two sentences without a blank", "你好。" + voiceJoiner("你好。", "世界") + "世界", "你好。世界");
  check("a negative number keeps its blank", voiceJoiner("it is", "-5 degrees"), " ");
  check("a word starting with a dot keeps its blank", voiceJoiner("use", ".NET"), " ");

  // Punctuation sticks to the previous word, no space before it.
  check("punct sticks", on("Test Komma und weiter"), "Test, und weiter");

  // Multi-word commands win over a single-word reading.
  check("multi-word wins", on("neuer Absatz beginnt"), "\n\nBeginnt"); // auto-caps after a paragraph break too
  check("multi-word wins (klammer)", on("Klammer auf Text Klammer zu"), "(Text)");
  check("space before an opening bracket", on("siehe Klammer auf Seite zwei Klammer zu"), "siehe (Seite zwei)");

  // Quote, hyphen, slash and the long dash each sit on their own side of the neighbouring words.
  check("quotes wrap the words between them", on("he said quote yes quote now", { lang: "en" }), 'he said "yes" now');
  check("hyphen joins both words", on("e hyphen mail", { lang: "en" }), "e-mail");
  check("slash joins both words", on("und Schrägstrich oder"), "und/oder");
  check("long dash keeps a space on both sides", on("Ergebnis Gedankenstrich gut"), "Ergebnis \u2013 gut");

  // Capitalization only right after a mark WE just inserted.
  check("caps after sentence end", on("Das ist gut Punkt weiter geht es"), "Das ist gut. Weiter geht es");
  check("no caps mid-sentence", on("eins zwei drei"), "eins zwei drei");

  // Escape word: the next word is emitted literally, not command-matched.
  check("literal escape word", on("sag wörtlich Punkt jetzt"), "sag Punkt jetzt");

  // Disabled -> text passes through completely unchanged.
  check("disabled leaves text alone", applyVoiceCommands("Test Komma weiter.", { punct: false, lang: "de" }), "Test Komma weiter.");

  // The Whisper engine writes its own punctuation: a command word counts only when the whole
  // phrase (trimmed of punctuation) is that word; the Windows engine keeps its behaviour.
  const wh = (text, extra) => applyVoiceCommands(text, { punct: true, autoCaps: true, lang: "de", engine: "whisper", ...extra });
  check("whisper: lone command word", wh("Punkt."), ".");
  check("whisper: lone word with marks around", wh("  \u201EKomma\u201C, "), ",");
  check("whisper: lone multi-word command", wh("Neuer Absatz"), "\n\n");
  check("whisper: bracket command", wh("Klammer auf."), "(");
  check("whisper: percent word in a sentence stays", wh("Es sind zehn Prozent."), "Es sind zehn Prozent.");
  check("whisper: sentence with Prozent unchanged", wh("Der Anteil liegt bei Prozent und Komma weiter"), "Der Anteil liegt bei Prozent und Komma weiter");
  check("whisper: Punkt inside a sentence stays", wh("Der Punkt ist wichtig."), "Der Punkt ist wichtig.");
  check("whisper: literal word before a command", wh("wörtlich Punkt"), "Punkt");
  check("whisper: ordinary phrase unchanged", wh("Das ist gut."), "Das ist gut.");
  check("whisper: disabled setting passes", applyVoiceCommands("Punkt.", { punct: false, lang: "de", engine: "whisper" }), "Punkt.");
  check("windows engine keeps in-sentence commands", on("Es sind zehn Prozent", { engine: "windows" }), "Es sind zehn%");

  // Mixed already-punctuated text: existing marks are never touched, only bare
  // command words are still replaced.
  check("mixed text", on("Das ist ein Test. Weiter Komma dann Schluss"), "Das ist ein Test. Weiter, dann Schluss");

  // Double application must be safe: running an already-processed (already
  // punctuated, no leftover command words) string through again changes nothing.
  const once = on("Test Komma weiter Punkt");
  check("double application is a no-op", on(once), once);

  // English table sanity (hand-written, same shape as German).
  check("english punctuation", applyVoiceCommands("Test comma more period", { punct: true, autoCaps: true, lang: "en" }), "Test, more.");
  check("french multi-word punctuation wins over point", applyVoiceCommands("bonjour point d'interrogation", { punct: true, autoCaps: false, lang: "fr" }), "bonjour?");
  check("french period", applyVoiceCommands("bonjour point", { punct: true, autoCaps: false, lang: "fr" }), "bonjour.");

  // A trailing escape word with nothing after it (the recognizer's segment
  // boundary landed right there) must not silently vanish -- it is emitted as
  // ordinary text instead of being eaten with no output at all.
  check("trailing literal word is not swallowed", on("sag jetzt wörtlich"), "sag jetzt wörtlich");

  // CJK carries no spaces between words -- command phrases are matched by
  // scanning raw characters, not by splitting on whitespace (which would hand
  // the whole sentence back as a single unmatched token).
  const zh = (text) => applyVoiceCommands(text, { punct: true, autoCaps: true, lang: "zh" });
  check("zh command matches without spaces", zh("你好句号世界"), "你好.世界");
  check("zh literal escape word", zh("说字面量句号完"), "说句号完");
  check("zh trailing literal word is not swallowed", zh("说完字面量"), "说完字面量");
  // The escaped phrase is kept whole: its tail must not be read as another command.
  check("zh literal escape keeps a longer phrase whole", zh("说字面量百分号完"), "说百分号完");

  // The escape word keeps a whole multi-word command literal: its tail (itself a command in
  // these languages) must not turn into a symbol. Latin-script languages only; zh/ja are
  // covered above. The English table has no three-word command, so en uses a two-word one.
  const literalCases = [
    ["en", "new paragraph"],
    ["es", "punto y coma"],
    ["it", "punto e virgola"],
    ["pt", "ponto e vírgula"],
    ["ro", "punct și virgulă"],
    ["tr", "noktalı virgül"],
    ["nl", "dubbele punt"],
    ["fr", "à la ligne"],
  ];
  for (const [lang, phrase] of literalCases) {
    const lit = VOICE_LITERAL_WORD[lang];
    const o = { punct: true, autoCaps: false, lang };
    check(`${lang} literal keeps "${phrase}" whole`, applyVoiceCommands(`${lit} ${phrase}`, o), phrase);
    check(`${lang} literal keeps "${phrase}" whole mid-sentence`, applyVoiceCommands(`ab ${lit} ${phrase} cd`, o), `ab ${phrase} cd`);
  }
  // With no command phrase after the escape word, only the single next word is escaped.
  check("literal escapes a single plain word only", applyVoiceCommands("literal hello comma", { punct: true, autoCaps: false, lang: "en" }), "hello,");

  // "point" used to be a synonym for "period", but it is also completely
  // ordinary English ("the point is ...") and got silently swallowed into a
  // full stop mid-sentence -- removed on purpose. "period" stays, it is
  // unambiguous in a dictation context. Asserted here so a future change to
  // this trade-off is a deliberate edit to this test, not a silent regression.
  check("english 'point' is plain text, not a punctuation command", applyVoiceCommands("the point is clear", { punct: true, autoCaps: false, lang: "en" }), "the point is clear");
  check("english 'period' still is a punctuation command", applyVoiceCommands("the end period", { punct: true, autoCaps: false, lang: "en" }), "the end.");

  // Japanese command words inside ordinary words stay text.
  const ja = (t) => applyVoiceCommands(t, { punct: true, autoCaps: false, lang: "ja" });
  check("ja verb ending is not a period", ja("会議が始まる"), "会議が始まる");
  check("ja 'kakkoii' is not a paren", ja("かっこいい"), "かっこいい");
  check("ja 'dashboard' is not a dash", ja("ダッシュボード"), "ダッシュボード");
  check("ja 'tablet' is not a tab", ja("タブレット"), "タブレット");
  check("ja 'Colombia' is not a colon", ja("コロンビア"), "コロンビア");
  check("ja period and comma commands", ja("こんにちは読点元気です句点"), "こんにちは,元気です.");
  check("ja paren command before a kanji", ja("かっこ注意かっことじ"), "(注意)");
  check("zh comma inside a sentence", applyVoiceCommands("你好逗号再见句号", { punct: true, autoCaps: false, lang: "zh" }), "你好,再见.");

  const tr = (text, extra) => applyVoiceCommands(text, { punct: true, autoCaps: true, lang: "tr", ...extra });
  check("tr whisper: a capital dotted I is a command", tr("İki nokta.", { engine: "whisper" }), ":");
  check("tr: a capital dotted I is a command", tr("İki nokta"), ":");
  check("tr: a sentence starts with a dotted capital I", tr("geldi nokta iyi"), "geldi. İyi");

  check("zh whisper: the literal word needs no space", applyVoiceCommands("字面量句号", { punct: true, lang: "zh", engine: "whisper" }), "句号");
  check("ja whisper: the literal word needs no space", applyVoiceCommands("文字通り句点", { punct: true, lang: "ja", engine: "whisper" }), "句点");
  check("zh whisper: a space after the literal word is fine", applyVoiceCommands("字面量 句号。", { punct: true, lang: "zh", engine: "whisper" }), "句号");

  // Per-language command-key parity: every language must define the same
  // concepts (punctuation + function words + the literal escape word) as DE --
  // same parity discipline as tests/i18n_check.js, just for this file's own
  // recognition tables instead of ui/i18n.js.
  // Compared by VALUE set, not key count -- a language may use more than one
  // word for the same mark, it just has to cover every mark/function DE covers.
  const LANGS = ["en", "de", "es", "it", "pt", "pl", "zh", "ja", "nl", "tr", "ro", "fr"];
  const dePunctValues = new Set(Object.values(VOICE_PUNCT.de));
  const deFuncValues = new Set(Object.values(VOICE_FUNCS.de));
  for (const lang of LANGS) {
    if (!VOICE_PUNCT[lang]) { problems.push(`${lang}: missing from VOICE_PUNCT`); continue; }
    if (!VOICE_FUNCS[lang]) { problems.push(`${lang}: missing from VOICE_FUNCS`); continue; }
    if (!VOICE_LITERAL_WORD[lang]) problems.push(`${lang}: missing from VOICE_LITERAL_WORD`);
    const pv = new Set(Object.values(VOICE_PUNCT[lang]));
    for (const v of dePunctValues) if (!pv.has(v)) problems.push(`${lang}: VOICE_PUNCT has no word for '${v}'`);
    const fv = new Set(Object.values(VOICE_FUNCS[lang]));
    for (const v of deFuncValues) if (!fv.has(v)) problems.push(`${lang}: VOICE_FUNCS has no word for the '${JSON.stringify(v)}' function`);
  }

  // The voice tip names words to say: its command words and, last, the escape word must be the
  // ones the code knows, and it says how a command works with Whisper.
  const { LANGS: textLangs, I18N } = require("./i18n_load.js");
  for (const lang of textLangs) {
    const tip = I18N[lang].tipVoicePunct;
    const quoted = [...tip.matchAll(/[\u201C\u201E\u00AB\u300C]\s*([^\u201C\u201D\u201E\u00AB\u00BB\u300C\u300D]+?)\s*[\u201C\u201D\u00BB\u300D]/g)].map((m) => m[1].toLocaleLowerCase(lang));
    check(`${lang}: the tip quotes two command words and the escape word`, quoted.length, 3);
    for (const word of quoted.slice(0, 2)) check(`${lang}: '${word}' from the tip is a command`, word in VOICE_PUNCT[lang] || word in VOICE_FUNCS[lang], true);
    check(`${lang}: the tip names the escape word`, quoted[quoted.length - 1], VOICE_LITERAL_WORD[lang].toLocaleLowerCase(lang));
    check(`${lang}: the tip covers Whisper`, tip.includes("Whisper"), true);
  }
  for (const word of ["\u30B3\u30F3\u30DE", "\u30AB\u30F3\u30DE"]) check(`ja: '${word}' is a comma`, on(word, { lang: "ja" }), ",");

  finished();
  if (problems.length) {
    console.log(`voice_check: ${problems.length} problem(s)`);
    for (const p of problems) console.log(" -", p);
    process.exit(1);
  }
  console.log("voice_check: clean");
}

main().catch((e) => { console.error(e); process.exit(1); });
