// Clearing the copy history offers Undo, so none of the three questions may call it final, in
// any language (a ticked "delete from backups" box says that for itself).
// Run:  node tests/ui/history_confirm_text_check.js      Exit: 0 = clean, 1 = problems.
const fs = require("fs");
const path = require("path");

const dir = path.join(__dirname, "..", "..", "ui", "i18n");
const KEYS = ["clearHistoryConfirm", "clearHistoryConfirmBoth", "clearClipConfirm"];
// What each language says for "cannot be undone".
const FINAL = {
  de: "rückgängig", en: "undone", es: "deshacer", fr: "irréversible", it: "irreversibile", ja: "元に戻せ",
  nl: "ongedaan", pl: "cofnąć", pt: "desfeito", ro: "ireversibil", tr: "geri alınamaz", zh: "撤销",
};
const problems = [];
const files = fs.readdirSync(dir).filter((f) => /^[a-z]{2}\.js$/.test(f));
for (const file of files) {
  const lang = file.slice(0, -3);
  if (!FINAL[lang]) { problems.push(`${lang}: no wording listed for this language`); continue; }
  const src = fs.readFileSync(path.join(dir, file), "utf8");
  for (const key of KEYS) {
    const m = new RegExp(`^\\s*${key}: "(.*)",\\r?$`, "m").exec(src);
    if (!m) problems.push(`${lang}: ${key} not found`);
    else if (m[1].includes(FINAL[lang])) problems.push(`${lang}: ${key} says it cannot be undone`);
  }
}
if (files.length !== Object.keys(FINAL).length) problems.push(`${files.length} language files, ${Object.keys(FINAL).length} expected`);
for (const p of problems) console.log("FAIL: " + p);
if (!problems.length) console.log("history_confirm_text_check: ok");
process.exit(problems.length ? 1 : 0);
