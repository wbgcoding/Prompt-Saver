// Every copy that hands the backend a text must say when it is confidential, or it lands in the
// clipboard history. Runs the real extracted source in a node vm; UI_CHECK_DIR points it at
// another copy of ui/.
// Run:  node tests/ui/secret_copy_check.js      Exit: 0 = clean, 1 = problems.
const fs = require("fs");
const path = require("path");
const vm = require("vm");

const uiDir = process.env.UI_CHECK_DIR || path.join(__dirname, "..", "..", "ui");
const read = (name) => fs.readFileSync(path.join(uiDir, name), "utf8").replace(/\r\n/g, "\n");
function between(src, from, to) {
  const a = src.indexOf(from);
  const b = to ? src.indexOf(to, a) : src.length;
  if (a === -1 || b === -1) throw new Error(`could not find (text changed?): ${from}`);
  return src.slice(a, b).replace(/export /g, "");
}
const problems = [];
const check = (ok, what) => { if (!ok) problems.push(what); };
const run = (code, sandbox) => { vm.createContext(sandbox); vm.runInContext(code, sandbox); return sandbox; };
const tick = () => new Promise((r) => setImmediate(r));

const sent = []; // what each path handed to copy_text
const copyTextChecked = async (invoke, text, extra = {}) => { sent.push({ text, ...extra }); };
const secretPrompt = { id: "s", text: "key {?n}", secret: true };
const plainPrompt = { id: "p", text: "hello", secret: false };

const finished = require("../finish_guard.js")();
(async () => {
  // libraryCopy.js copyResolved: the filled-placeholder path and the rotation path.
  const library = run(between(read("libraryCopy.js"), "export async function copyResolved", "// A blink says") + "\n;globalThis.go = copyResolved;", {
    readyForCopy: async (p) => p, copyTextChecked, errToast() {}, invoke: async () => true,
    anyEntryHasVars: () => false, flag: () => true, varTokens: () => ["n"], resolveVars: async () => "filled",
    peekResolveCommit: async (p, copyFn) => copyFn("variant"),
  });
  await library.go(secretPrompt);
  check(sent.pop()?.secret === true, "library copy with placeholders drops the confidential mark");
  await library.go({ ...secretPrompt, variants: ["b"] });
  check(sent.pop()?.secret === true, "library copy of a rotation entry drops the confidential mark");
  await library.go(plainPrompt);
  check(sent.pop()?.secret === false, "a plain prompt stays an ordinary copy");

  // copyFlow.js: the fill-in copy from a tile and the hotkey or tray copy from outside.
  const flowSrc = read("copyFlow.js");
  const flow = run(
    between(flowSrc, "export let varsPasteRequested", "// ---- Keyboard navigation")
      + between(flowSrc, "export async function copyOutsideApp", "// Expert opt: hide the window")
      + "\n;globalThis.tile = copyTextWithVars; globalThis.outside = copyOutsideApp;",
    {
      varsWindowPending: null, copyTextChecked, errToast() {}, invoke: async () => true, flag: () => false,
      copyOnCooldown: () => false, showCopied() {}, recordCopy() {}, autoPasteNow: async () => {}, maybeCloseOnCopy() {},
      peekResolveCommit: async (p, copyFn) => copyFn("filled"),
    });
  await flow.tile(secretPrompt, null, false);
  check(sent.pop()?.secret === true, "the fill-in copy of a tile drops the confidential mark");
  await flow.outside(secretPrompt, false);
  check(sent.pop()?.secret === true, "the hotkey copy with placeholders drops the confidential mark");
  await flow.outside(plainPrompt, false);
  check(sent.pop()?.secret === false, "a plain hotkey copy stays ordinary");

  // chain.js: one confidential step makes the whole block confidential.
  const chainSrc = read("chain.js");
  const writes = [];
  const prompts = [plainPrompt, { ...secretPrompt, text: "key" }];
  const decls = between(chainSrc, "export const chainSel", "export const isTextPrompt");
  const chain = run(
    "let chainMode = true, chainLock = false;\n" + decls
      + between(chainSrc, "export function chainText()", "// Reflect one tile's chain state")
      + between(chainSrc, "export const chainPicking", "// The tile's own chain-start button")
      + "\n;globalThis.pick = toggleChainPick;",
    {
      prompts, isTextPrompt: () => true, chainSeparator: () => "\n\n", CHAIN_SEPARATORS: { blank: "\n\n" },
      serialInvoke: async (key, cmd, args) => { writes.push(args); return true; },
      invoke: async () => null, errToast() {}, recordToolUsage() {}, refreshChainUi() {},
      readyForCopy: async (p) => p, varTokens: () => [], resolveVars: async (x) => x,
    });
  const [plain, secret] = prompts;
  await chain.pick(plain); await tick();
  check(writes.at(-1)?.secret === false, "a chain of plain prompts stays an ordinary copy");
  await chain.pick(secret); await tick();
  check(writes.at(-1)?.secret === true, "a chain with a confidential step drops the mark");
  // The grid may switch views between picks; the mark must not depend on the current list.
  prompts.splice(1, 1);
  await chain.pick(plain); await tick();
  check(writes.at(-1)?.secret === true, "the confidential step is forgotten once it leaves the view");

  finished();
  if (problems.length) {
    console.log(problems.join("\n"));
    console.log(`secret_copy_check: ${problems.length} problem(s)`);
    process.exit(1);
  }
  console.log("secret_copy_check: ok");
})().catch((e) => { console.log(String(e.stack || e)); process.exit(1); });
