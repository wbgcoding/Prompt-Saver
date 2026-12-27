// A locked confidential prompt copied by shortcut or tray asks in a window that is brought to the
// front first, and a vault that locks while the placeholder question is open ends that copy.
// Runs the real extracted source in a node vm; UI_CHECK_DIR points it at another copy of ui/.
// Run:  node tests/ui/locked_copy_check.js      Exit: 0 = clean, 1 = problems.
const fs = require("fs");
const path = require("path");
const vm = require("vm");

const uiDir = process.env.UI_CHECK_DIR || path.join(__dirname, "..", "..", "ui");
const read = (name) => fs.readFileSync(path.join(uiDir, name), "utf8").replace(/\r\n/g, "\n");
function between(src, from, to) {
  const a = src.indexOf(from);
  const b = src.indexOf(to, a);
  if (a === -1 || b === -1) throw new Error(`could not find (text changed?): ${from}`);
  return src.slice(a, b);
}
// A top-level function ends at the first brace on a line of its own.
const fn = (src, head) => between(src, head, "\n}\n") + "\n}\n";

const flow = read("copyFlow.js"), lib = read("libraryCopy.js"), chain = read("chain.js"), vars = read("promptVars.js");
const code = [
  "var chainMode = false; const chainSel = [], chainTexts = new Map(), chainRaw = new Map(), chainSecret = new Set();",
  fn(vars, "export async function resolveVars("),
  fn(vars, "export async function resolveVarsList("),
  fn(lib, "export async function readyForCopy("),
  fn(lib, "export async function copyResolved("),
  between(flow, "const rotatingInFlight", "// ---- Keyboard navigation"),
  fn(flow, "export async function activateTile("),
  fn(flow, "export async function onPromptHotkey("),
  fn(flow, "export async function copyOutsideApp("),
  between(chain, "let chainPushSeq", "// Reflect one tile's chain state"),
  between(chain, "export const chainPicking", "// The tile's own chain-start button"),
  "Object.assign(globalThis, { onPromptHotkey, activateTile, copyResolved, toggleChainPick, chainSel, chainSecret, chainTexts });",
].join("\n").replace(/^export /gm, "");

const TOKEN = /\{\?(\w+)\}/g;
const tokensIn = (text) => [...(text || "").matchAll(TOKEN)].map((m) => m[1]);
// `stored` is what the backend holds; the page's list carries no text for a locked prompt.
function make(stored, { open = true, lockDuringVars = false } = {}) {
  const vault = { open, statusFails: false };
  const log = [];
  const view = (p) => (p.secret && !vault.open ? { ...p, locked: true, text: "", variants: [] } : { ...p, locked: false });
  const sandbox = {
    log, vault,
    prompts: stored.map(view),
    renderGrid: async () => { sandbox.prompts.splice(0, sandbox.prompts.length, ...stored.map(view)); },
    ensureSecretVaultUnlocked: async () => {
      if (vault.open) return true;
      log.push("ask");
      vault.open = true;
      return true;
    },
    promptVarsWindow: async (ask) => {
      log.push("vars");
      if (lockDuringVars) vault.open = false;
      return Object.fromEntries(ask.map((t) => [t, "filled"]));
    },
    invoke: async (cmd) => {
      if (cmd === "secret_vault_status") return vault.statusFails ? null : { unlocked: vault.open };
      if (cmd === "focus_main_window") log.push("focus");
      if (cmd === "copy_text" || cmd === "copy_prompt" || cmd === "rotation_arm_session") { log.push("copy"); return true; }
      if (cmd === "rotation_peek") return { text: "entry {?n}", index: 0 };
      return null;
    },
    copyTextChecked: async () => { log.push("copy"); },
    serialInvoke: async () => { log.push("copy"); return true; },
    errToast: (e) => log.push("toast:" + e),
    toast() {}, t: (k) => k, flag: () => true, gridEl: { querySelector: () => null }, CSS: { escape: (x) => x },
    extractVars: tokensIn, parseVar: (tok) => ({ name: tok }), isDynVar: () => false, dynName: (n) => n,
    fillVars: (text, values) => text.replace(TOKEN, (_, k) => values[k]),
    varTokens: (p, text) => tokensIn(text ?? p.text),
    dialogTokens: (p, text) => tokensIn(text ?? p.text),
    peekRotatedText: async (p) => ((p.variants || []).length ? "entry {?n}" : p.text),
    anyEntryHasVars: (p) => [p.text, ...(p.variants || [])].some((e) => tokensIn(e).length),
    varsWindowPending: null, isTextPrompt: () => true, blockedByCooldown: () => false, copyOnCooldown: () => false,
    chainSeparator: () => " ", chainText: () => "block", CHAIN_SEPARATORS: { blank: "\n\n" },
    refreshChainUi() {}, recordToolUsage() {}, recordCopy() {}, showCopied() {}, maybeCloseOnCopy() {}, autoPasteNow: async () => {},
  };
  vm.createContext(sandbox);
  vm.runInContext(code, sandbox);
  return sandbox;
}

const problems = [];
const check = (what, got, want) => {
  if (String(got) !== String(want)) problems.push(`${what}: got [${got}], expected [${want}]`);
};
const settle = () => new Promise((r) => setTimeout(r, 0));

const plain = { id: "p", text: "hello", secret: false };
const secret = { id: "s", text: "key", secret: true };
const asking = { id: "s", text: "key {?n}", secret: true };
const rotating = { ...asking, variants: ["other {?n}"] };

const finished = require("../finish_guard.js")();
(async () => {
  // The password question comes up in a window that was brought to the front first.
  let s = make([secret], { open: false });
  await s.onPromptHotkey("s", false);
  check("shortcut or tray copy of a locked prompt", s.log, ["focus", "ask", "copy"]);
  s = make([secret]);
  s.vault.open = false; // the page still holds the text
  await s.onPromptHotkey("s", false);
  check("shortcut copy after the key was dropped", s.log, ["focus", "ask", "copy"]);
  s = make([secret], { open: false });
  s.chainMode = true;
  await s.onPromptHotkey("s", false);
  await settle();
  check("shortcut pick of a locked prompt in chain mode", s.log.slice(0, 2), ["focus", "ask"]);
  s = make([plain, secret]);
  s.chainMode = true;
  await s.onPromptHotkey("s", false);
  await settle();
  s.log.length = 0;
  s.vault.open = false;
  await s.onPromptHotkey("p", false);
  await settle();
  check("shortcut pick into a chain that holds a locked step", s.log.slice(0, 2), ["focus", "ask"]);
  s.log.length = 0;
  s.vault.open = false;
  await s.onPromptHotkey("p", false); // takes the step out again
  await settle();
  check("shortcut removal from a chain that holds a locked step", s.log.slice(0, 2), ["focus", "ask"]);
  s = make([secret]);
  await s.onPromptHotkey("s", false);
  check("an open vault copies without showing the window", s.log, ["copy"]);
  s = make([secret], { open: false });
  await s.activateTile("s", false);
  check("a click in the window needs no focus call", s.log, ["ask", "copy"]);

  // Locked while the placeholder question was open: nothing is copied, no second password question.
  const paths = [
    ["library or grid copy", asking, (x) => x.copyResolved(x.prompts[0]), ["vars", "toast:secret-locked"]],
    ["rotating copy", rotating, (x) => x.copyResolved(x.prompts[0]), ["vars", "toast:secret-locked"]],
    ["auto-advance session", { ...rotating, rotate_auto: true }, (x) => x.copyResolved(x.prompts[0]), ["vars", "toast:secret-locked"]],
    ["tile click", asking, (x) => x.copyTextWithVars(x.prompts[0], null, false), ["vars", "toast:secret-locked"]],
    ["shortcut or tray", asking, (x) => x.onPromptHotkey("s", false), ["vars", "focus", "toast:secret-locked"]],
    ["chain pick", asking, (x) => x.toggleChainPick(x.prompts[0]), ["vars", "toast:secret-locked"]],
  ];
  for (const [what, p, go, want] of paths) {
    s = make([p], { lockDuringVars: true });
    s.chainMode = what === "chain pick";
    await go(s);
    await settle();
    check(`${what}, locked during the question`, s.log, want);
    if (s.chainMode) check("the refused step is not picked", s.chainSel.length, 0);
    s = make([p]);
    s.chainMode = what === "chain pick";
    await go(s);
    await settle();
    check(`${what}, still unlocked`, s.log, ["vars", "copy"]);
  }
  s = make([asking]);
  s.vault.statusFails = true;
  await s.copyResolved(s.prompts[0]);
  check("an unreadable vault state copies nothing confidential", s.log, ["vars", "toast:secret-locked"]);
  s = make([{ ...plain, text: "hi {?n}" }], { lockDuringVars: true });
  await s.copyResolved(s.prompts[0]);
  check("an ordinary prompt is copied all the same", s.log, ["vars", "copy"]);

  finished();
  if (problems.length) {
    console.log(problems.join("\n"));
    console.log(`locked_copy_check: ${problems.length} problem(s)`);
    process.exit(1);
  }
  console.log("locked_copy_check: ok");
})().catch((e) => { console.log(String(e.stack || e)); process.exit(1); });
