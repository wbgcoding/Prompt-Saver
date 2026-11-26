// Every ui script that writes the clipboard through copy_text must look at the boolean answer:
// the backend returns false when another program holds the clipboard, and a caller that drops
// it shows no message. Source scan over every ui/*.js file. Calls go through copyTextChecked
// (floatShared.js); snip.js checks the boolean itself; a chain push needs an `ok === false`
// branch.
// Run:  node tests/copy_text_result_check.js      Exit: 0 = clean, 1 = problems.
const fs = require("fs");
const path = require("path");

const uiDir = path.join(__dirname, "..", "ui");
const ALLOW = new Set([
  "floatShared.js", // the checked helper itself
  "snip.js", // checks the boolean itself
]);
const problems = [];
let files = 0;
for (const name of fs.readdirSync(uiDir).filter((f) => f.endsWith(".js")).sort()) {
  files++;
  const lines = fs.readFileSync(path.join(uiDir, name), "utf8").split(/\r?\n/);
  lines.forEach((line, i) => {
    if (!ALLOW.has(name) && /invoke\("copy_text"/.test(line)) {
      problems.push(`${name}:${i + 1}: invoke("copy_text") outside copyTextChecked drops a false answer`);
    }
    if (/^library[A-Z]\w*\.js$/.test(name) && /invoke\("copy_prompt"/.test(line)) {
      const next = lines.slice(i, i + 4).join("\n");
      if (!/=== false\) errToast\(CLIPBOARD_BUSY\)/.test(next)) problems.push(`${name}:${i + 1}: copy_prompt without a busy-clipboard toast on a false answer`);
    }
    if (/invoke\("copy_formatted"/.test(line) && name !== "floatShared.js") {
      problems.push(`${name}:${i + 1}: invoke("copy_formatted") outside copyFormattedChecked drops a false answer`);
    }
    if (/serialInvoke\("chain-clipboard", "copy_text"/.test(line)) {
      const next = lines.slice(i, i + 7).join("\n");
      if (!/ok === false/.test(next)) problems.push(`${name}:${i + 1}: chain-clipboard copy_text without an ok === false branch`);
    }
  });
}
if (problems.length) {
  console.log(problems.join("\n"));
  console.log(`copy_text_result_check: ${problems.length} problem(s)`);
  process.exit(1);
}
console.log(`copy_text_result_check: ok (${files} files scanned)`);
