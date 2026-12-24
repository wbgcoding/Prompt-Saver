// Loads the in-app help content (HELP_CONTENT from ui/help.js) for the Node tests and
// tools. The articles live in ui/helpContentEn.js and ui/helpContentDe.js, assembled by
// ui/help.js; they are ES modules inside a package that is not one, so the files are
// copied into a throwaway folder marked as module scope and imported from there.
const fs = require("fs");
const os = require("os");
const path = require("path");
const { pathToFileURL } = require("url");

const UI = path.join(__dirname, "..", "ui");
const FILES = ["help.js", "helpContentEn.js", "helpContentDe.js", "brand.js"];

async function loadHelp() {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), "help-load-"));
  try {
    fs.writeFileSync(path.join(dir, "package.json"), '{"type":"module"}');
    for (const name of FILES) fs.copyFileSync(path.join(UI, name), path.join(dir, name));
    return (await import(pathToFileURL(path.join(dir, "help.js")).href)).HELP_CONTENT;
  } finally {
    fs.rmSync(dir, { recursive: true, force: true });
  }
}

// The help sources as one text, for the checks that scan the raw lines.
const helpSource = () => FILES.map((name) => fs.readFileSync(path.join(UI, name), "utf8")).join("\n");

module.exports = { loadHelp, helpSource, HELP_FILES: FILES };
