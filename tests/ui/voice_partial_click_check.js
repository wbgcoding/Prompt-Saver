// Dictation into a field (ui/dictation.js): while a live partial is shown, the user clicks into
// the field, moves the cursor or types somewhere else. The partial must still be replaced by its
// phrase's next result instead of staying as plain text next to it (the phrase would then appear
// twice), and the cursor stays where the user put it. A partial the user edited is theirs: the
// result goes in beside it and never overwrites it.
//
// The real source text of the helpers is extracted and run in a vm against a fake text field.
// Run:  node tests/ui/voice_partial_click_check.js      Exit: 0 = clean, 1 = problems.
const path = require("path");
const vm = require("vm");

const src = require(path.join(__dirname, "..", "ui_sources.js")).mainWindowSource().replace(/\r\n/g, "\n");
function extractBlock(marker, optional) {
  const start = src.indexOf(marker);
  if (start === -1) {
    if (optional) return "";
    throw new Error(`could not find in the main window source (text changed?): ${marker}`);
  }
  const braceStart = src.indexOf("{", start);
  let depth = 0;
  for (let i = braceStart; i < src.length; i++) {
    if (src[i] === "{") depth++;
    else if (src[i] === "}" && --depth === 0) return src.slice(start, i + 1);
  }
  throw new Error(`unbalanced braces after: ${marker}`);
}
const code = [
  "let voiceInterim = null;",
  "let voiceSuppressInput = false;",
  "let voiceTargetEl = null;",
  "let voiceModalSession = 0;",
  extractBlock("function voiceInterimAt(", true),
  extractBlock("function voiceJoiner("),
  extractBlock("function voiceFieldTakes("),
  extractBlock("function carryVoiceIntoRotation("),
  extractBlock("function insertVoiceText("),
  extractBlock("function voiceWatchDiscard("),
].join("\n");

function make(insertMode) {
  const handlers = {};
  const el = {
    value: "",
    selectionStart: 0,
    selectionEnd: 0,
    classList: { contains: () => false },
    addEventListener: (name, fn) => { handlers[name] = fn; },
    dispatchEvent: (e) => { if (e.type === "input" && handlers.input) handlers.input(e); },
  };
  const sandbox = {
    el,
    Event: class { constructor(type) { this.type = type; } },
    txt: (k) => (k === "voiceInsert" ? insertMode || "caret" : ""),
    voiceFieldStale: () => false,
    modal: { text: null }, // not the editor field: nothing is carried into a rotation
  };
  vm.createContext(sandbox);
  vm.runInContext(code, sandbox);
  vm.runInContext("voiceTargetEl = el; voiceWatchDiscard(el);", sandbox);
  const run = (js) => vm.runInContext(js, sandbox);
  // What the user does: a click puts the cursor somewhere, typing changes the text and fires input.
  const click = (pos) => { el.selectionStart = el.selectionEnd = pos; handlers.click(); };
  const type = (at, s) => {
    el.value = el.value.slice(0, at) + s + el.value.slice(at);
    el.selectionStart = el.selectionEnd = at + s.length;
    handlers.input({ type: "input" });
  };
  return { el, run, click, type };
}

const problems = [];
const check = (what, got, want) => {
  if (JSON.stringify(got) !== JSON.stringify(want)) problems.push(`${what}: got ${JSON.stringify(got)}, want ${JSON.stringify(want)}`);
};

// 1. No user action: the final replaces the partial, the cursor follows the text (as before).
{
  const { el, run } = make();
  el.value = "Intro."; el.selectionStart = el.selectionEnd = 6;
  run('insertVoiceText("hello wor", true); insertVoiceText("hello world", false);');
  check("untouched field: the final replaces the partial", el.value, "Intro. hello world");
  check("untouched field: the cursor ends after the final", [el.selectionStart, el.selectionEnd], [18, 18]);
}

// 2. The user clicks into the field while the partial is shown: the final still replaces it, once.
{
  const { el, run, click } = make();
  el.value = "Intro."; el.selectionStart = el.selectionEnd = 6;
  run('insertVoiceText("hello wor", true);');
  click(0);
  run('insertVoiceText("hello world", false);');
  check("click during the partial: the phrase is written once", el.value, "Intro. hello world");
  check("click during the partial: the cursor stays where the user put it", [el.selectionStart, el.selectionEnd], [0, 0]);
}

// 3. An arrow key, then a longer partial of the same phrase and its final: never a second copy.
{
  const { el, run, click } = make();
  run('insertVoiceText("one two", true);');
  click(3);
  run('insertVoiceText("one two three", true); insertVoiceText("one two three four", false);');
  check("cursor moved, later partials: one copy of the phrase", el.value, "one two three four");
  check("cursor moved, later partials: the cursor inside the span goes to its end", el.selectionStart, 18);
}

// 4. The user types in front of the partial: the partial moves, the final still replaces it.
{
  const { el, run, type } = make();
  el.value = "A."; el.selectionStart = el.selectionEnd = 2;
  run('insertVoiceText("hello wor", true);');
  type(0, ">> ");
  run('insertVoiceText("hello world", false);');
  check("typing before the partial: one copy, the typed text kept", el.value, ">> A. hello world");
  check("typing before the partial: the cursor stays after the typed text", el.selectionStart, 3);
}

// 5. The user types right behind the partial: the typed text stays behind the final.
{
  const { el, run, type } = make();
  run('insertVoiceText("hello wor", true);');
  type(9, " X");
  run('insertVoiceText("hello world", false);');
  check("typing after the partial: one copy, the typed text kept", el.value, "hello world X");
  check("typing after the partial: the cursor moves with the typed text", el.selectionStart, 13);
}

// 6. The user edits the partial itself: it is theirs, the final goes in beside it.
{
  const { el, run, type } = make("end");
  run('insertVoiceText("hello wor", true);');
  type(5, ",");
  run('insertVoiceText("hello world", false);');
  check("edited partial: never overwritten", el.value, "hello, wor hello world");
}

// 7. Always-at-the-end mode with a click: the partial is replaced in place, not appended again.
{
  const { el, run, click } = make("end");
  el.value = "Start"; el.selectionStart = el.selectionEnd = 5;
  run('insertVoiceText("good mor", true);');
  click(2);
  run('insertVoiceText("good morning", false); insertVoiceText("next", false);');
  check("end mode with a click: each phrase once, in order", el.value, "Start good morning next");
}

// 8. An empty partial clears the preview; the phrase's final then goes in once, joined normally.
{
  const { el, run } = make();
  el.value = "Hi."; el.selectionStart = el.selectionEnd = 3;
  run('insertVoiceText("wor", true); insertVoiceText("", true); insertVoiceText("world", false);');
  check("cleared partial: the final once, with one joining space", el.value, "Hi. world");
}

if (problems.length) {
  console.log(`voice partial click check: ${problems.length} problem(s)`);
  for (const p of problems) console.log(`  - ${p}`);
  process.exit(1);
}
console.log("voice partial click check: OK");
