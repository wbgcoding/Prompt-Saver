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
const asked = []; // whether each fill-in question was marked confidential
const copyTextChecked = async (invoke, text, extra = {}) => { sent.push({ text, ...extra }); };
const secretPrompt = { id: "s", text: "key {?n}", secret: true };
const plainPrompt = { id: "p", text: "hello", secret: false };

const finished = require("../finish_guard.js")();
(async () => {
  // libraryCopy.js copyResolved: the filled-placeholder path and the rotation path.
  const library = run(between(read("libraryCopy.js"), "export async function copyResolved", "// A blink says") + "\n;globalThis.go = copyResolved;", {
    readyForCopy: async (p) => p, copyTextChecked, errToast() {}, invoke: async () => true,
    anyEntryHasVars: () => false, flag: () => true, varTokens: () => ["n"], recordToolUsage() {},
    resolveVars: async (text, opts) => { asked.push(!!opts?.secret); return "filled"; },
    resolveVarsList: async (texts, opts) => { asked.push(!!opts?.secret); return texts.slice(); },
    peekResolveCommit: async (p, copyFn, opts) => { await opts.resolve("variant"); return copyFn("variant"); },
  });
  await library.go(secretPrompt);
  check(sent.pop()?.secret === true, "library copy with placeholders drops the confidential mark");
  await library.go({ ...secretPrompt, variants: ["b"] });
  check(sent.pop()?.secret === true, "library copy of a rotation entry drops the confidential mark");
  await library.go(plainPrompt);
  check(sent.pop()?.secret === false, "a plain prompt stays an ordinary copy");
  asked.length = 0;
  await library.go(secretPrompt);
  await library.go({ ...secretPrompt, variants: ["b"] });
  library.anyEntryHasVars = () => true;
  await library.go({ ...secretPrompt, variants: ["b"], rotate_auto: true });
  library.anyEntryHasVars = () => false;
  check(asked.join() === "true,true,true", `library copies ask for the values of a confidential prompt as confidential, got ${asked}`);
  asked.length = 0;
  await library.go(plainPrompt);
  check(asked.join() === "false", "library copy of a plain prompt asks as usual");

  // copyFlow.js peekResolveCommit: the fill-in path of tiles, hotkeys and the tray.
  const commit = run(
    between(read("copyFlow.js"), "const rotatingInFlight", "// ---- Keyboard navigation") + "\n;globalThis.tile = copyTextWithVars;",
    {
      varsWindowPending: null, copyTextChecked, errToast() {}, flag: () => false, invoke: async () => null,
      readyForCopy: async (p) => p, showCopied() {}, recordCopy() {}, autoPasteNow: async () => {}, maybeCloseOnCopy() {},
      recordToolUsage() {}, resolveVars: async (text, opts) => { asked.push(!!opts?.secret); return "filled"; },
    });
  asked.length = 0;
  await commit.tile(secretPrompt, null, false);
  await commit.tile(plainPrompt, null, false);
  check(asked.join() === "true,false", `the fill-in copy asks for a confidential prompt as confidential, got ${asked}`);
  sent.length = 0;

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
  // The vault stub: open answers at once, closed waits for the test to answer the question.
  let vaultOpen = true, questions = 0, answer = null;
  const ensureSecretVaultUnlocked = () => {
    if (vaultOpen) return Promise.resolve(true);
    questions++;
    return new Promise((r) => { answer = (ok) => { vaultOpen = ok; r(ok); }; });
  };
  const chain = run(
    "let chainMode = true, chainLock = false;\n" + decls
      + between(chainSrc, "export function chainText()", "// Reflect one tile's chain state")
      + between(chainSrc, "const lockedSteps", "// The chain overview strip")
      + between(chainSrc, "export const chainPicking", "// The tile's own chain-start button")
      + between(chainSrc, "export function pruneChain", "// The overview is rebuilt")
      + "\n;globalThis.pick = toggleChainPick; globalThis.push = pushChainClipboard; globalThis.prune = pruneChain;"
      + " globalThis.sel = chainSel; globalThis.clear = () => { chainSel.length = 0; chainTexts.clear(); chainSecret.clear(); };",
    {
      prompts, isTextPrompt: () => true, chainSeparator: () => "\n\n", CHAIN_SEPARATORS: { blank: "\n\n" },
      serialInvoke: async (key, cmd, args) => { writes.push(args); return true; },
      invoke: async () => null, errToast() {}, recordToolUsage() {}, refreshChainUi() {},
      readyForCopy: async (p) => p, varTokens: () => [], resolveVars: async (x) => x, ensureSecretVaultUnlocked,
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

  // A locked vault: the chain asks before it copies confidential text again.
  const reorder = () => { chain.sel.reverse(); chain.push(); };
  chain.clear(); prompts.splice(1, 1, secret);
  await chain.pick(plain); await chain.pick(secret); await tick();
  vaultOpen = false; writes.length = 0;
  reorder(); await tick();
  check(questions === 1 && writes.length === 0, "a locked vault: the chain asks and writes nothing before the answer");
  reorder(); await tick();
  check(questions === 1, "two fast changes share one question");
  answer(false); await tick();
  check(writes.length === 0 && chain.sel.length === 2, "a declined question leaves the clipboard and both steps alone");
  reorder(); await tick(); answer(true); await tick();
  check(writes.length === 1 && writes[0].secret === true && writes[0].text === "key\n\nhello",
    `the password copies the new order once, got ${JSON.stringify(writes)}`);
  vaultOpen = false; writes.length = 0;
  reorder(); await tick();
  chain.clear(); // the chain was ended while the question was open
  answer(true); await tick();
  check(writes.length === 0, "a chain ended during the question copies nothing");
  vaultOpen = false; questions = 0;
  await chain.pick(plain); await tick();
  check(questions === 0 && writes.length === 1 && writes[0].secret === false, "a chain without a confidential step never asks");

  // A step picked as an ordinary prompt that turns confidential keeps that mark.
  vaultOpen = true; chain.clear(); writes.length = 0;
  const later = { id: "l", text: "later", secret: false };
  prompts.push(later);
  await chain.pick(later); await tick();
  later.secret = true;
  chain.prune(); // the redraw after the change
  prompts.splice(prompts.indexOf(later), 1); // then another view
  chain.push(); await tick();
  check(writes.at(-1)?.secret === true, "a step that turned confidential after its pick is copied as ordinary text");

  // editorLock.js: a copy or cut in a confidential editor or compare view goes out as a private one.
  const lockFile = path.join(uiDir, "editorLock.js");
  check(fs.existsSync(lockFile), "nothing handles Ctrl+C in the editor: the text lands in the clipboard history");
  if (fs.existsSync(lockFile)) {
    const calls = [], deleted = [];
    const field = { value: "one two", selectionStart: 4, selectionEnd: 7, readOnly: false };
    const root = (hidden, has) => ({ classList: { contains: () => hidden }, contains: (x) => has.includes(x) });
    const box = {}, cell = {};
    let editor = true, compare = false, selected = "";
    const copy = run(between(read("editorLock.js"), "function privateCopy", "export function bindEditorLock") + "\n;globalThis.go = privateCopy;", {
      modal: { root: root(false, [field, box]) }, $: () => root(false, [cell]), errToast() {},
      editorConfidential: () => editor, compareConfidential: () => compare,
      window: { getSelection: () => ({ containsNode: () => false, toString: () => selected }) },
      document: { activeElement: field, execCommand: (c) => deleted.push(c) },
      invoke: async (cmd, args) => { calls.push({ cmd, ...args }); },
      copyTextChecked: async (invoke, text, extra) => { await invoke("copy_text", { text, ...extra }); },
    });
    const fire = (type, target) => { let stopped = false; copy.go({ type, target, preventDefault() { stopped = true; } }); return stopped; };
    check(fire("copy", field), "a copy in a confidential editor keeps the browser copy");
    check(JSON.stringify(calls) === JSON.stringify([{ cmd: "copy_text", text: "two", secret: true }]), `private copy of the selection, got ${JSON.stringify(calls)}`);
    check(!deleted.length, "a copy deletes nothing");
    fire("cut", field);
    await tick();
    check(deleted.join() === "delete", "a cut removes the selection through the undoable edit");
    calls.length = 0; editor = false;
    check(!fire("copy", field) && !calls.length, "a plain prompt keeps the ordinary copy");
    compare = true; selected = "diff words";
    check(fire("copy", cell) && calls[0]?.secret === true && calls[0]?.text === "diff words", "a copy in the compare view is private");
    calls.length = 0;
    check(!fire("copy", {}) && !calls.length, "a copy elsewhere stays ordinary");
  }

  finished();
  if (problems.length) {
    console.log(problems.join("\n"));
    console.log(`secret_copy_check: ${problems.length} problem(s)`);
    process.exit(1);
  }
  console.log("secret_copy_check: ok");
})().catch((e) => { console.log(String(e.stack || e)); process.exit(1); });
