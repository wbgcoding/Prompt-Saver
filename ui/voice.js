// Turns a raw dictated sentence into what actually belongs in the text field.
// Windows' own recognizer already places some punctuation itself, so this is
// a mop-up pass: it only replaces command words the recognizer left as plain
// text, never touches a character already sitting in the sentence, and only
// capitalizes a word right after a mark IT just inserted.

export const VOICE_PUNCT = {
  en: { "period": ".", "comma": ",", "question mark": "?", "exclamation mark": "!", "exclamation point": "!", "colon": ":", "semicolon": ";", "hyphen": "-", "dash": "–", "slash": "/", "quote": "\"", "open paren": "(", "close paren": ")", "percent": "%" },
  de: { "punkt": ".", "komma": ",", "fragezeichen": "?", "ausrufezeichen": "!", "doppelpunkt": ":", "semikolon": ";", "bindestrich": "-", "gedankenstrich": "–", "schrägstrich": "/", "anführungszeichen": "\"", "klammer auf": "(", "klammer zu": ")", "prozent": "%" },
  es: { "punto": ".", "coma": ",", "signo de interrogación": "?", "signo de exclamación": "!", "dos puntos": ":", "punto y coma": ";", "guion": "-", "raya": "–", "barra": "/", "comillas": "\"", "abrir paréntesis": "(", "cerrar paréntesis": ")", "por ciento": "%" },
  it: { "punto": ".", "virgola": ",", "punto interrogativo": "?", "punto esclamativo": "!", "due punti": ":", "punto e virgola": ";", "trattino": "-", "trattino lungo": "–", "barra": "/", "virgolette": "\"", "aperta parentesi": "(", "chiusa parentesi": ")", "per cento": "%" },
  pt: { "ponto": ".", "vírgula": ",", "ponto de interrogação": "?", "ponto de exclamação": "!", "dois pontos": ":", "ponto e vírgula": ";", "hífen": "-", "travessão": "–", "barra": "/", "aspas": "\"", "abre parênteses": "(", "fecha parênteses": ")", "por cento": "%" },
  pl: { "kropka": ".", "przecinek": ",", "znak zapytania": "?", "wykrzyknik": "!", "dwukropek": ":", "średnik": ";", "łącznik": "-", "myślnik": "–", "ukośnik": "/", "cudzysłów": "\"", "otwórz nawias": "(", "zamknij nawias": ")", "procent": "%" },
  zh: { "句号": ".", "逗号": ",", "问号": "?", "感叹号": "!", "冒号": ":", "分号": ";", "连字符": "-", "破折号": "–", "斜杠": "/", "引号": "\"", "左括号": "(", "右括号": ")", "百分号": "%" },
  ja: { "句点": ".", "読点": ",", "コンマ": ",", "カンマ": ",","クエスチョンマーク": "?", "びっくりマーク": "!", "コロン": ":", "セミコロン": ";", "ハイフン": "-", "ダッシュ": "–", "スラッシュ": "/", "引用符": "\"", "かっこ": "(", "かっことじ": ")", "パーセント": "%" },
  nl: { "punt": ".", "komma": ",", "vraagteken": "?", "uitroepteken": "!", "dubbele punt": ":", "puntkomma": ";", "koppelteken": "-", "streepje": "–", "schuine streep": "/", "aanhalingsteken": "\"", "haakje openen": "(", "haakje sluiten": ")", "procent": "%" },
  tr: { "nokta": ".", "virgül": ",", "soru işareti": "?", "ünlem işareti": "!", "iki nokta": ":", "noktalı virgül": ";", "kısa çizgi": "-", "uzun çizgi": "–", "eğik çizgi": "/", "tırnak işareti": "\"", "parantez aç": "(", "parantez kapa": ")", "yüzde": "%" },
  ro: { "punct": ".", "virgulă": ",", "semn de întrebare": "?", "semn de exclamare": "!", "două puncte": ":", "punct și virgulă": ";", "cratimă": "-", "linie de pauză": "–", "bară oblică": "/", "ghilimele": "\"", "paranteză deschisă": "(", "paranteză închisă": ")", "procent": "%" },
  fr: { "point": ".", "virgule": ",", "point d'interrogation": "?", "point d'exclamation": "!", "deux-points": ":", "point-virgule": ";", "trait d'union": "-", "tiret": "–", "barre oblique": "/", "guillemets": "\"","ouvrir la parenthèse": "(", "fermer la parenthèse": ")", "pour cent": "%" },
};

export const VOICE_FUNCS = {
  en: { "new line": "\n", "next line": "\n", "new paragraph": "\n\n", "tab": "\t" },
  de: { "neue zeile": "\n", "nächste zeile": "\n", "neuer absatz": "\n\n", "tabulator": "\t" },
  es: { "nueva línea": "\n", "nuevo párrafo": "\n\n", "tabulador": "\t" },
  it: { "nuova riga": "\n", "nuovo paragrafo": "\n\n", "tabulatore": "\t" },
  pt: { "nova linha": "\n", "novo parágrafo": "\n\n", "tabulação": "\t" },
  pl: { "nowa linia": "\n", "nowy akapit": "\n\n", "tabulator": "\t" },
  zh: { "换行": "\n", "新段落": "\n\n", "制表符": "\t" },
  ja: { "改行": "\n", "新しい段落": "\n\n", "タブ": "\t" },
  nl: { "nieuwe regel": "\n", "nieuwe alinea": "\n\n", "tab": "\t" },
  tr: { "yeni satır": "\n", "yeni paragraf": "\n\n", "sekme": "\t" },
  ro: { "rând nou": "\n", "paragraf nou": "\n\n", "tab": "\t" },
  fr: { "nouvelle ligne": "\n", "à la ligne": "\n", "nouveau paragraphe": "\n\n", "tabulation": "\t" },
};

export const VOICE_LITERAL_WORD = { en: "literal", de: "wörtlich", es: "literal", it: "letterale", pt: "literal", pl: "dosłownie", zh: "字面量", ja: "文字通り", nl: "letterlijk", tr: "harfi harfine", ro: "literal", fr: "littéralement" };

const SENTENCE_END = new Set([".", "!", "?"]);

function voiceCommandIndex(lang) {
  const punct = VOICE_PUNCT[lang] || VOICE_PUNCT.en;
  const funcs = VOICE_FUNCS[lang] || VOICE_FUNCS.en;
  const map = new Map();
  let maxWords = 1;
  for (const [phrase, value] of Object.entries(punct)) {
    map.set(phrase, { type: "punct", value });
    maxWords = Math.max(maxWords, phrase.split(" ").length);
  }
  for (const [phrase, value] of Object.entries(funcs)) {
    map.set(phrase, { type: "func", value });
    maxWords = Math.max(maxWords, phrase.split(" ").length);
  }
  return { map, maxWords };
}

// Case follows the spoken language: Turkish pairs "i" with "İ".
function voiceEmitWord(word, capNext, outSoFar, lang, hug) {
  // No space right after our own newline/tab, or after an opening bracket we
  // just inserted: "(" should hug the word that follows it.
  // `hug` does the same after a mark that joins the word behind it (hyphen, slash, opening quote).
  const needsSpace = !hug && outSoFar.length > 0 && !/[\n\t(]$/.test(outSoFar);
  const w = capNext ? word.charAt(0).toLocaleUpperCase(lang) + word.slice(1) : word;
  return (needsSpace ? " " : "") + w;
}

// zh/ja carry no spaces between words at all: splitting on whitespace would
// hand the whole sentence back as one unmatched token, so command phrases are
// never recognized. Scanned by raw character position instead. Capitalization
// does not apply to either script, so autoCaps is simply not consulted here.
const CJK_LANGS = new Set(["zh", "ja"]);
// A kana command word directly followed by more kana is part of a longer word
// ("かっこいい", "ダッシュボード", "タブレット"), and a katakana one right after
// katakana is the tail of one; neither is a command.
const KANA = /[぀-ヿ]/;
const KATAKANA = /[゠-ヿ]/;
function cjkCommandStandsAlone(text, start, phrase) {
  const next = text[start + phrase.length];
  if (next && KANA.test(next) && KANA.test(phrase[phrase.length - 1])) return false;
  const prev = start > 0 ? text[start - 1] : "";
  return !(prev && KATAKANA.test(prev) && KATAKANA.test(phrase[0]));
}
function applyVoiceCommandsCjk(text, commands, literalWord) {
  let maxLen = literalWord.length;
  for (const phrase of commands.keys()) maxLen = Math.max(maxLen, phrase.length);
  let out = "";
  let forceLiteral = false;
  for (let i = 0; i < text.length; ) {
    if (forceLiteral) {
      // Keep the escaped command phrase whole; one character would leave its tail to be
      // read as another command ("百分号" must not become "百" plus the semicolon "分号").
      let len = Math.min(maxLen, text.length - i);
      while (len > 1 && !commands.has(text.slice(i, i + len))) len--;
      out += text.slice(i, i + len);
      forceLiteral = false;
      i += len;
      continue;
    }
    let matched = false;
    for (let len = Math.min(maxLen, text.length - i); len >= 1; len--) {
      const chunk = text.slice(i, i + len);
      if (chunk === literalWord) {
        i += len;
        // Nothing follows in this segment to escape: emit the word itself instead of
        // dropping it.
        if (i < text.length) forceLiteral = true; else out += chunk;
        matched = true;
        break;
      }
      if (commands.has(chunk) && cjkCommandStandsAlone(text, i, chunk)) {
        out += commands.get(chunk).value;
        i += len;
        matched = true;
        break;
      }
    }
    if (!matched) { out += text[i]; i++; }
  }
  return out;
}

// The local Whisper engine writes its own punctuation and numbers ("zehn Prozent" becomes "10 %",
// "der Punkt ist" stays a sentence), so a command word means a command only when the whole phrase
// is that word (what a person says alone after a pause), with or without the literal escape word
// in front. Anything else is left exactly as the engine wrote it.
const EDGE_MARKS = /^[\s\p{P}\p{S}]+|[\s\p{P}\p{S}]+$/gu;
function applyVoiceCommandsWholePhrase(text, commands, literalWord, lang) {
  const bare = text.replace(EDGE_MARKS, "");
  const key = bare.toLocaleLowerCase(lang);
  if (commands.has(key)) return commands.get(key).value;
  const lead = CJK_LANGS.has(lang) ? literalWord : literalWord + " "; // no spaces between words there
  if (key.startsWith(lead) && commands.has(key.slice(lead.length).trim())) return bare.slice(lead.length).trim();
  return text;
}

// opts: { punct: bool (voicePunct), autoCaps: bool (voiceAutoCaps), lang, engine: "windows" (default,
// command words anywhere in the text) | "whisper" (only a phrase that is a command word) }
export function applyVoiceCommands(text, opts) {
  const o = opts || {};
  const lang = o.lang || "en";
  if (!o.punct || !text) return text;
  const literalWord = (VOICE_LITERAL_WORD[lang] || VOICE_LITERAL_WORD.en).toLocaleLowerCase(lang);
  const { map: commands, maxWords } = voiceCommandIndex(lang);
  if (o.engine === "whisper") return applyVoiceCommandsWholePhrase(text, commands, literalWord, lang);
  if (CJK_LANGS.has(lang)) return applyVoiceCommandsCjk(text, commands, literalWord);
  const tokens = text.split(/\s+/).filter(Boolean);
  // The escape word can itself be several words ("harfi harfine").
  const literalTokens = literalWord.split(/\s+/);
  const isLiteralAt = (i) => literalTokens.every((word, k) => (tokens[i + k] || "").toLocaleLowerCase(lang) === word);
  let out = "";
  let capNext = false;
  let forceLiteral = false;
  let hug = false;
  // Opening and closing quote are the same command: they alternate within one phrase.
  let quoteOpen = false;
  const emitWord = (word) => {
    out += voiceEmitWord(word, capNext, out, lang, hug);
    capNext = false;
    hug = false;
  };
  for (let i = 0; i < tokens.length; i++) {
    if (forceLiteral) {
      // Keep a whole command phrase literal: its tail may be a command of its own
      // ("punto y coma" must not become "punto y" plus a comma).
      let span = 1;
      for (let w = Math.min(maxWords, tokens.length - i); w >= 2; w--) {
        if (commands.has(tokens.slice(i, i + w).join(" ").toLocaleLowerCase(lang))) { span = w; break; }
      }
      for (let k = 0; k < span; k++) emitWord(tokens[i + k]);
      i += span - 1;
      forceLiteral = false;
      continue;
    }
    if (isLiteralAt(i)) {
      // Nothing follows in this segment to escape (the word landed at a recognizer
      // utterance boundary): emit it as ordinary text instead of discarding what the user
      // said.
      if (i + literalTokens.length >= tokens.length) {
        for (let k = 0; k < literalTokens.length; k++) emitWord(tokens[i + k]);
        i += literalTokens.length - 1;
        continue;
      }
      i += literalTokens.length - 1;
      forceLiteral = true;
      continue;
    }
    let matched = null;
    let consumed = 1;
    for (let w = Math.min(maxWords, tokens.length - i); w >= 1; w--) {
      const phrase = tokens.slice(i, i + w).join(" ").toLocaleLowerCase(lang);
      if (commands.has(phrase)) { matched = commands.get(phrase); consumed = w; break; }
    }
    if (matched) {
      i += consumed - 1;
      // An opening bracket, an opening quote and the long dash take the space in front of them;
      // every other mark sticks to the word before it.
      const mark = matched.value;
      const opensQuote = mark === '"' && !quoteOpen;
      if (mark === '"') quoteOpen = !quoteOpen;
      const spaced = mark === "(" || mark === "\u2013" || opensQuote;
      out += spaced ? voiceEmitWord(mark, false, out, lang, hug) : mark;
      hug = mark === "-" || mark === "/" || opensQuote;
      if (o.autoCaps && (SENTENCE_END.has(matched.value) || matched.value === "\n\n")) capNext = true;
      continue;
    }
    emitWord(tokens[i]);
  }
  return out;
}
