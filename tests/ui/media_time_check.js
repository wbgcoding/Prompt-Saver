// Video control bar (ui/media.js): a video that is not playing sends no timeupdate, so the time
// label is filled as soon as the length is known.
// Run:  node tests/ui/media_time_check.js      Exit: 0 = clean, 1 = problems.
const fs = require("fs");
const path = require("path");
const vm = require("vm");

const src = fs.readFileSync(path.join(__dirname, "..", "..", "ui", "media.js"), "utf8")
  .replace(/\r\n/g, "\n").replace(/^import .*$/gm, "").replace(/^export /gm, "");

const finished = require("../finish_guard.js")();

function el(tag) {
  const on = {};
  return {
    tag, children: [], textContent: "", className: "", value: 0, on,
    classList: { add() {}, remove() {}, toggle() {}, contains: () => false },
    addEventListener: (type, fn) => { (on[type] ||= []).push(fn); },
    append(...kids) { this.children.push(...kids); },
    appendChild(kid) { this.children.push(kid); },
    setAttribute() {},
    fire(type) { for (const fn of on[type] || []) fn({ stopPropagation() {} }); },
  };
}
const label = (node) => (node.className === "media-time" ? node : node.children.map(label).find(Boolean));

const problems = [];
const made = [];
const sb = { popIcon() {}, document: { createElement: (tag) => { made.push(el(tag)); return made.at(-1); } }, window: el("window"), clearTimeout, setTimeout };
vm.createContext(sb);
vm.runInContext(src + "\nthis.build = buildMediaBar;", sb);

const video = Object.assign(el("video"), { currentTime: 0, duration: NaN, paused: true, loop: false, muted: true, volume: 1 });
const bar = sb.build(video, {});
video.duration = 65;
video.fire("loadedmetadata");
if (label(bar)?.textContent !== "0:00 / 1:05") problems.push(`after loadedmetadata the label reads "${label(bar)?.textContent}"`);
video.duration = 70;
video.fire("durationchange");
if (label(bar)?.textContent !== "0:00 / 1:10") problems.push(`after durationchange the label reads "${label(bar)?.textContent}"`);
const known = sb.build(video, {});
if (label(known)?.textContent !== "0:00 / 1:10") problems.push(`a bar built for a loaded video reads "${label(known)?.textContent}"`);

finished();
if (problems.length) {
  console.error("media_time_check: FAILED\n  " + problems.join("\n  "));
  process.exit(1);
}
console.log("media_time_check: ok");
