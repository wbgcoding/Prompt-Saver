// Text fitting of the grid tiles (ui/tiles.js fitTilesShared), real extracted source on a page
// that counts its layouts: the searches for all names share their steps, so a grid costs as many
// layouts as one name, and each name still gets the size its own search would have found.
// Run:  node tests/ui/tile_fit_check.js      Exit: 0 = clean, 1 = problems.
const fs = require("fs");
const path = require("path");
const vm = require("vm");

const src = fs.readFileSync(path.join(__dirname, "..", "..", "ui", "tiles.js"), "utf8").replace(/\r\n/g, "\n");
const from = src.indexOf("export const fitCache");
const to = src.indexOf("// Measurement box cached per grid state");
if (from < 0 || to < from) throw new Error("the fitting block was not found in ui/tiles.js");

const problems = [];
const check = (label, got, want) => {
  if (JSON.stringify(got) !== JSON.stringify(want)) problems.push(`${label}: got ${JSON.stringify(got)}, want ${JSON.stringify(want)}`);
};

let layouts = 0;
let dirty = false;
const inPage = new Set();

// Half as wide as high per letter, lines of 1.25 the size, broken between words only.
function textBox(text, size, width, nowrap) {
  const wide = (part) => part.length * size * 0.5;
  const words = nowrap ? [text] : text.split(" ");
  let lines = 1;
  let line = "";
  for (const word of words) {
    const next = line ? `${line} ${word}` : word;
    if (line && wide(next) > width) { lines++; line = word; } else line = next;
  }
  return { w: Math.max(width, ...words.map(wide)), h: lines * size * 1.25 };
}

function node() {
  const el = { dataset: {}, classes: new Set(), textContent: "" };
  el.style = new Proxy({}, { set(o, k, v) { if (inPage.has(el)) dirty = true; o[k] = v; return true; }, get: (o, k) => o[k] ?? "" });
  el.classList = {
    add: (c) => el.classes.add(c),
    remove: (c) => el.classes.delete(c),
    contains: (c) => el.classes.has(c),
    toggle: (c, on) => (on ? el.classes.add(c) : el.classes.delete(c)),
  };
  const box = () => {
    if (dirty) { layouts++; dirty = false; }
    return textBox(el.textContent, parseFloat(el.style.fontSize), parseFloat(el.style.width), el.style.whiteSpace === "nowrap");
  };
  Object.defineProperty(el, "scrollWidth", { get: () => box().w });
  Object.defineProperty(el, "scrollHeight", { get: () => box().h });
  el.remove = () => { inPage.delete(el); dirty = true; };
  return el;
}

const append = (...els) => { for (const el of els) inPage.add(el); dirty = true; };
const sandbox = { document: { createElement: node, body: { append, appendChild: append } } };
vm.createContext(sandbox);
vm.runInContext(`${src.slice(from, to).replace(/^export /gm, "")}\nthis.fit = fitTilesShared; this.cache = fitCache;`, sandbox);

function tile(text) {
  const el = node();
  const name = node();
  name.textContent = text;
  el.querySelector = () => name;
  el.name = name;
  return el;
}
function largest(text, maxW, maxH, nowrap) {
  for (let size = Math.max(8, Math.min(96, maxH)); size > 8; size--) {
    const b = textBox(text, size, maxW, nowrap);
    if (b.h <= maxH && b.w <= maxW) return size;
  }
  return 8;
}

const texts = ["Kurz", "Zwei Worte", "Eine Antwort an den Kunden", "Donaudampfschiffahrt", "a", "Zwei Worte",
  ...Array.from({ length: 40 }, (_, i) => `Prompt ${i} ${"wort ".repeat(i % 6)}`.trim())];
const tiles = texts.map(tile);
sandbox.fit(tiles, 200, 96);
check("mixed names wrap, each at its own size", tiles.map((t) => parseFloat(t.name.style.fontSize)), texts.map((x) => largest(x, 200, 96, false)));
check("mixed names are not forced onto one line", tiles.some((t) => t.name.classes.has("fit-one-line")), false);
if (layouts > 8) problems.push(`${tiles.length} names took ${layouts} layouts, one search takes 7`);

layouts = 0;
sandbox.fit(tiles, 200, 96);
check("known names measure nothing", layouts, 0);

const even = ["Prompt 1", "Prompt 2", "Prompt 10"];
const row = even.map(tile);
sandbox.fit(row, 200, 96);
check("names of one kind share one size on one line", row.map((t) => [parseFloat(t.name.style.fontSize), t.name.classes.has("fit-one-line")]),
  even.map(() => [largest("Prompt 10", 200, 96, true), true]));

if (problems.length) {
  console.error("tile fit check FAILED:\n  " + problems.join("\n  "));
  process.exit(1);
}
console.log("tile fit check: ok");
