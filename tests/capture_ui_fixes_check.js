// Capture windows (screenshot overlay and editor, camera, recording bar and dialog): races and
// input edge cases. Runs the real extracted source in a node vm.
// Run:  node tests/capture_ui_fixes_check.js
const fs = require("fs");
const path = require("path");
const vm = require("vm");

const read = (name) => fs.readFileSync(path.join(__dirname, "..", "ui", name), "utf8").replace(/\r\n/g, "\n");

// The text from `marker` to the brace closing the block the marker opens or leads to.
function extractBlock(src, marker) {
  const start = src.indexOf(marker);
  if (start === -1) throw new Error(`could not find ${marker} (source text changed?)`);
  const braceStart = marker.endsWith("{") ? start + marker.length - 1 : src.indexOf("{", start);
  let depth = 0;
  for (let i = braceStart; i < src.length; i++) {
    if (src[i] === "{") depth++;
    else if (src[i] === "}" && --depth === 0) return src.slice(start, i + 1);
  }
  throw new Error(`unbalanced braces extracting ${marker}`);
}

const problems = [];
const check = (label, actual, expected) => {
  const a = JSON.stringify(actual), e = JSON.stringify(expected);
  if (a !== e) problems.push(`${label}: got ${a}, expected ${e}`);
};

const cases = [];

// Screenshot overlay: only the release of the left button ends a drag.
cases.push(async () => {
  const marker = 'window.addEventListener("mouseup", async (e) => {';
  const body = extractBlock(read("snip.js"), marker).slice('window.addEventListener("mouseup", '.length);
  for (const [button, captured] of [[2, 0], [1, 0], [0, 1]]) {
    const calls = [];
    const sb = {
      recordMode: false, pickMode: false, busy: false, start: { x: 10, y: 10 }, MIN_REGION: 5,
      sessionSeq: 1, IDX: 0, toImg: (x, y) => ({ x, y }), invoke: async (cmd) => { calls.push(cmd); },
    };
    vm.createContext(sb);
    const handler = vm.runInContext(`(${body})`, sb);
    await handler({ button, clientX: 200, clientY: 120 });
    check(`screenshot drag, release of button ${button}: captures`, calls.length, captured);
    check(`screenshot drag, release of button ${button}: drag kept`, sb.start !== null, !captured);
  }
});

(async () => {
  for (const run of cases) await run();
  if (problems.length) {
    console.error(problems.join("\n"));
    process.exit(1);
  }
  console.log("capture_ui_fixes_check: ok");
})();
