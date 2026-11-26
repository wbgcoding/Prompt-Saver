// One source for "what's new": docs/release-notes.md.
//   * the newest versioned section equals the version in package.json, so a version bump
//     without notes (or notes without a bump) fails;
//   * an "Unreleased" section may only sit on top;
//   * the generated block of CHANGELOG.md equals what tools/gen_changelog.js builds from the
//     first section of the notes.
// Run:  node tests/release_notes_check.js      Exit: 0 = clean, 1 = problems.
"use strict";
const fs = require("fs");
const path = require("path");
const { firstSectionBody, withBlock } = require("../tools/gen_changelog.js");

const REPO = path.resolve(__dirname, "..");
const notes = fs.readFileSync(path.join(REPO, "docs", "release-notes.md"), "utf8");
const changelog = fs.readFileSync(path.join(REPO, "CHANGELOG.md"), "utf8");
const pkg = JSON.parse(fs.readFileSync(path.join(REPO, "package.json"), "utf8"));

const problems = [];
const headings = notes.replace(/\r\n/g, "\n").split("\n").filter((l) => l.startsWith("## ")).map((l) => l.slice(3).trim());
const versioned = headings.filter((h) => /\d+\.\d+/.test(h.split(/\s+/).pop()));
if (!versioned.length) problems.push("release-notes.md has no versioned section");
else if (versioned[0].split(/\s+/).pop() !== pkg.version) {
  problems.push(`newest notes section is ${versioned[0].split(/\s+/).pop()}, package.json says ${pkg.version}`);
}
headings.forEach((h, i) => {
  if (/^unreleased$/i.test(h) && i > 0) problems.push("an Unreleased section must be the first section");
});

try {
  const want = withBlock(changelog, firstSectionBody(notes));
  if (want !== changelog) problems.push("CHANGELOG.md generated block differs from release-notes.md: run node tools/gen_changelog.js");
} catch (e) {
  problems.push(e.message);
}

for (const p of problems) console.log("FAIL", p);
console.log(problems.length ? `${problems.length} problem(s)` : "PASS");
process.exit(problems.length ? 1 : 0);
