// Floating pill and folder window: the copy sound plays only for a real copy, and the parked
// marker is asked again as soon as the backend says the parking has ended.
// Runs the real extracted functions and listeners in a node vm.
// Run:  node tests/ui/float_marker_sound_check.js      Exit: 0 = clean, 1 = problems.
const fs = require("fs");
const path = require("path");
const vm = require("vm");

const read = (name) => fs.readFileSync(path.join(__dirname, "..", "..", "ui", name), "utf8").replace(/\r\n/g, "\n");
const problems = [];
const check = (ok, text) => { if (!ok) problems.push(text); };

function fnBlock(src, name) {
  const at = src.indexOf(`function ${name}(`);
  const end = src.indexOf("\n}\n", at);
  if (at === -1 || end === -1) throw new Error(`could not find ${name} (source text changed?)`);
  return src.slice(at, end + 2);
}

function sounds(page, name, call) {
  let played = 0;
  const el = () => ({ textContent: "", classList: { add() {}, remove() {} }, querySelector: () => null });
  const sb = {
    copyPrefs: { copySoundOn: true, copySoundVolume: 50 }, playCopySound: () => { played += 1; },
    document: { getElementById: el }, pill: { classList: el().classList, clientWidth: 100, clientHeight: 40 },
    gridEl: { querySelector: () => null }, CSS: { escape: (s) => s }, TXT: { copied: "Copied!" },
    copiedText: "Copied!", copiedTimer: 0, copySizeLevel: 0, COPIED_MS: 1,
    flashTimers: new Map(), swapIcon() {}, fitText() {}, applyCopySizeLevel() {},
    setTimeout: () => 0, clearTimeout() {},
  };
  vm.createContext(sb);
  vm.runInContext(fnBlock(read(page), name), sb);
  call(sb);
  return played;
}

check(sounds("floating.js", "showCopied", (sb) => sb.showCopied()) === 1, "pill: a copy plays no sound");
check(sounds("floating.js", "showCopied", (sb) => sb.showCopied("not copied")) === 0, "pill: the sound plays for a notice");
check(sounds("folder.js", "flash", (sb) => sb.flash("p1")) === 1, "folder: a copy plays no sound");
check(sounds("folder.js", "flash", (sb) => sb.flash("p1", "not copied")) === 0, "folder: the sound plays for a notice");

for (const [page, idName] of [["floating.js", "promptId"], ["folder.js", "folderId"]]) {
  const line = read(page).split("\n").find((l) => l.startsWith('listen("parked-changed"'));
  const asked = [];
  if (line) {
    const sb = {
      listen: (_n, fn) => fn({}), invoke: null, parkedBadge: null, [idName]: "x1",
      refreshParkedBadge: (_invoke, id) => asked.push(id),
    };
    vm.createContext(sb);
    vm.runInContext(line, sb);
  }
  check(asked.join() === "x1", `${page}: the end of a parking does not refresh the marker`);
}

if (problems.length) {
  console.error("float_marker_sound_check: FAILED\n  " + problems.join("\n  "));
  process.exit(1);
}
console.log("float_marker_sound_check: ok");
