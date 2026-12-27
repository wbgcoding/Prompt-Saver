// Language pack dialog (ui/dictation.js, openLangsModal / langRow, real extracted source in a vm):
// the speech dialog shows no hint text (and never a raw i18n key), the OCR dialog keeps its hint,
// and a not-installed row has no status text: its download button takes the right-hand slot,
// while an installed row keeps the "Installed" chip and the check mark.
// Run:  node tests/ui/lang_row_layout_check.js      Exit: 0 = clean, 1 = problems.
const path = require("path");
const vm = require("vm");

const src = require(path.join(__dirname, "..", "ui_sources.js")).mainWindowSource().replace(/\r\n/g, "\n");
function extractBlock(marker) {
  const start = src.indexOf(marker);
  if (start === -1) throw new Error(`could not find (source text changed?): ${marker}`);
  const braceStart = src.indexOf("{", start);
  let depth = 0;
  for (let i = braceStart; i < src.length; i++) {
    if (src[i] === "{") depth++;
    else if (src[i] === "}" && --depth === 0) return src.slice(start, i + 1);
  }
  throw new Error(`unbalanced braces after: ${marker}`);
}

class El {
  constructor(tag) { this.tag = tag; this.children = []; this.className = ""; this.textContent = ""; this.hiddenFlag = false; this.title = ""; this.disabled = false; }
  get classList() {
    const self = this;
    return {
      add() {}, remove() {},
      toggle(name, on) { if (name === "hidden") self.hiddenFlag = !!on; },
    };
  }
  append(...c) { this.children.push(...c); }
  appendChild(c) { this.children.push(c); return c; }
  addEventListener() {}
  get lastChild() { return this.children[this.children.length - 1]; }
}
const dom = {};
const $ = (id) => (dom[id] = dom[id] || new El("div"));
const t = (k) => `T:${k}`;
const state = () => ({ cache: [], checked: 0, installTimers: {}, installPending: {}, installErrors: {}, installing: new Set(), lateInstall: new Set(), installChain: {}, elevTimer: null, elevRunning: false });
const sandbox = {
  $, t, EMPTY_VALUE: "-", LANG: "en", fmtBytes: (n) => `${n} B`,
  document: { createElement: (tag) => new El(tag) },
  LANG_DIALOG: { ocr: state(), speech: state() },
  langDialogKind: "ocr",
  rememberOpener() {}, renderLangsLoading() {}, pollElevatedCaps() {}, loadLangCaps() {}, pollLangInstall() {},
  startLangInstall() {},
};
vm.createContext(sandbox);
vm.runInContext([extractBlock("function openLangsModal("), extractBlock("function langRow(")].join("\n"), sandbox);

const problems = [];
vm.runInContext('openLangsModal("speech")', sandbox);
if (!dom["ocr-langs-hint"].hiddenFlag) problems.push("speech dialog: the hint is not hidden");
if (/voiceLangsHint/.test(dom["ocr-langs-hint"].textContent)) problems.push("speech dialog: a raw hint key shows");
if (dom["ocr-langs-hint"].textContent !== "") problems.push("speech dialog: the hint still has text");
vm.runInContext('openLangsModal("ocr")', sandbox);
if (dom["ocr-langs-hint"].hiddenFlag) problems.push("OCR dialog: the hint is hidden");
if (dom["ocr-langs-hint"].textContent !== "T:ocrLangsHint") problems.push("OCR dialog: the hint text is missing");

for (const kind of ["ocr", "speech"]) {
  const missing = sandbox.langRow(kind, { name: "x", tag: "de-DE", label: "German", version: "1", state: "NotPresent", download_size: 5 });
  const text = JSON.stringify(missing);
  if (text.includes("ocrLangsNotInstalled")) problems.push(`${kind}: a not-installed row still shows the status text`);
  if (missing.children.some((c) => /lang-row-chip/.test(c.className))) problems.push(`${kind}: a not-installed row still has a status chip`);
  const slot = missing.lastChild;
  if (!slot || !/clip-actions/.test(slot.className) || !slot.children.some((c) => c.tag === "button")) problems.push(`${kind}: the download button is not in the right-hand slot`);
  const done = sandbox.langRow(kind, { name: "y", tag: "en-US", label: "English", version: "1", state: "Installed", install_size: 5 });
  const chip = done.children.find((c) => /lang-row-chip/.test(c.className));
  if (!chip || chip.textContent !== "T:ocrLangsInstalled") problems.push(`${kind}: an installed row lost its chip`);
}

if (problems.length) {
  console.error("lang_row_layout_check: FAILED\n  " + problems.join("\n  "));
  process.exit(1);
}
console.log("lang_row_layout_check: ok");
