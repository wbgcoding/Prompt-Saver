// The video editor help marks a control's name as [[Name]] in its translated text. The renderer
// (ui/videoCore.js: appendHelpText) turns each mark into a .ve-help-ui chip made of DOM nodes and
// never parses the text as HTML; every language carries well-formed marks in the same bodies.
// Run:  node tests/video_help_check.js      Exit: 0 = clean, 1 = problems.
const fs = require("fs");
const path = require("path");
const vm = require("vm");
const { I18N, LANGS } = require("./i18n_load.js");

const problems = [];
const check = (label, ok, detail) => { if (!ok) problems.push(`${label}${detail ? ": " + detail : ""}`); };

const src = fs.readFileSync(path.join(__dirname, "..", "ui", "videoCore.js"), "utf8").replace(/\r\n/g, "\n");
const fn = src.match(/export function appendHelpText\(parent, text\) \{[\s\S]*?\n\}\n/);
check("appendHelpText exists in videoCore.js", !!fn);

// A minimal DOM: elements and text nodes, enough to see what the renderer builds. Any HTML
// parsing would have to go through innerHTML / insertAdjacentHTML, which this fake lacks.
class Node_ {
  constructor(type, tag) { this.type = type; this.tag = tag; this.children = []; this.className = ""; this.textContent = ""; }
  appendChild(c) { this.children.push(c); return c; }
  get innerHTML() { throw new Error("innerHTML read"); }
  set innerHTML(_) { throw new Error("innerHTML written"); }
  insertAdjacentHTML() { throw new Error("insertAdjacentHTML called"); }
}
const document = { createElement: (tag) => new Node_("el", tag), createTextNode: (text) => Object.assign(new Node_("text"), { textContent: text }) };

if (fn) {
  const body = fn[0].replace("export function", "function");
  const ctx = { document };
  vm.runInNewContext(body + "\nthis.appendHelpText = appendHelpText;", ctx);
  const run = (text) => { const p = new Node_("el", "p"); ctx.appendHelpText(p, text); return p.children; };

  const a = run("Press [[Export]] now, or [[Save as…]].");
  check("chips are created", a.filter((n) => n.className === "ve-help-ui").length === 2);
  check("chip text is the name without marks", a.filter((n) => n.className === "ve-help-ui").map((n) => n.textContent).join("|") === "Export|Save as…");
  check("text around chips stays", a.filter((n) => n.type === "text").map((n) => n.textContent).join("|") === "Press | now, or |.");
  check("chips are spans", a.every((n) => n.type === "text" || n.tag === "span"));

  const b = run("<b>bold</b> [[<i>x</i>]] & <img src=x onerror=alert(1)>");
  check("markup in the text stays text", b.every((n) => n.type === "text" || n.tag === "span") && b[0].textContent === "<b>bold</b> ");
  check("markup inside a mark stays text", b[1].className === "ve-help-ui" && b[1].textContent === "<i>x</i>");
  check("no mark, one text node", run("plain").length === 1 && run("plain")[0].textContent === "plain");
  check("empty text, no nodes", run("").length === 0);
  check("an open mark stays text", run("a [[b").map((n) => n.textContent).join("") === "a [[b");
}

check("renderHelp never writes translated text as HTML", !/innerHTML\s*=\s*t\(/.test(src) && !/\.innerHTML\s*=[^;]*bodyKey/.test(src));
check("the paragraph is filled through appendHelpText", /appendHelpText\(p, para\)/.test(src));

// Every language marks its control names, closes every mark, and has no quoted control names left over
// from before the marks. The English and German bodies carry the same number of marks in the sections
// that list buttons (a language may add one for an extra row, never lose most of them).
const BODIES = ["veHelpNavBody", "veHelpCutBody", "veHelpEditBody", "veHelpOvBody", "veHelpExportBody"];
for (const lang of LANGS) {
  for (const key of BODIES) {
    const text = I18N[lang][key];
    check(`${lang}.${key} exists`, typeof text === "string");
    if (typeof text !== "string") continue;
    const opens = (text.match(/\[\[/g) || []).length;
    const closes = (text.match(/\]\]/g) || []).length;
    const whole = (text.match(/\[\[[^\[\]]+\]\]/g) || []).length;
    check(`${lang}.${key} marks are balanced`, opens === closes && opens === whole, `${opens} open, ${closes} close, ${whole} whole`);
    const en = (I18N.en[key].match(/\[\[/g) || []).length;
    check(`${lang}.${key} has about the marks of English`, Math.abs(opens - en) <= 1, `${opens} vs ${en}`);
    check(`${lang}.${key} has no stray quote pairs around names`, !/[„“«»「」]/.test(text.replace(/\[\[[^\]]*\]\]/g, "")), "a quoted name was left");
  }
}

if (problems.length) { console.error(problems.join("\n")); process.exit(1); }
console.log("video_help_check: ok");
