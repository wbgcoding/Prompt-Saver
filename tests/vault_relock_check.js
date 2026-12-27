// Confidential prompts and the vault timeout (ui/views.js armVaultRelock, ui/library.js
// copyResolved). The backend drops the key lazily and tells no window, so:
//   * while decrypted confidential text is shown, one refetch is timed for the moment
//     the key expires, and a later, shorter timeout moves that timer forward,
//   * a copy of a confidential prompt asks the backend first and goes the locked way
//     when the key is gone, instead of trusting the cached "unlocked" copy.
// Runs the real extracted source in a node vm. Run:  node tests/vault_relock_check.js
const vm = require("vm");
const src = require("./ui_sources.js").mainWindowSource().replace(/\r\n/g, "\n");

function extractBlock(marker) {
  const start = src.indexOf(marker);
  if (start === -1) throw new Error(`could not find ${marker} (source text changed?)`);
  const braceStart = src.indexOf("{", start);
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

function sandbox(status) {
  const sb = {
    now: 1_000_000,
    timers: [], // { id, delay, fn, live }
    calls: [],
    status,
    prompts: [{ id: "s", secret: true, locked: false, text: "plain", variants: [] }],
    renders: 0,
    unlockAsked: 0,
    unlockAnswer: false,
  };
  sb.Date = { now: () => sb.now };
  sb.setTimeout = (fn, delay) => { const t = { id: sb.timers.length + 1, delay, fn, live: true }; sb.timers.push(t); return t.id; };
  sb.clearTimeout = (id) => { const t = sb.timers.find((x) => x.id === id); if (t) t.live = false; };
  sb.invoke = async (cmd) => {
    sb.calls.push(cmd);
    if (cmd === "secret_vault_status") return sb.status;
    if (cmd === "copy_prompt") return true;
    return null;
  };
  sb.renderGrid = async () => {
    sb.renders++;
    // The refetch brings the locked shape back when the key is gone.
    if (!sb.status.unlocked) sb.prompts = sb.prompts.map((p) => ({ ...p, locked: true, text: "" }));
  };
  sb.renderLibrary = () => {};
  sb.closeGlobalSearch = () => {};
  sb.$ = () => ({ childElementCount: 0 }); // no copy history drawn
  sb.hideTileTip = () => {};
  sb.shown = false; // confidential text in the editor or the compare view
  sb.locks = 0;
  sb.confidentialOnShow = () => sb.shown;
  sb.lockOpenViews = () => { sb.locks++; };
  sb.libraryEl = { classList: { contains: () => true } };
  sb.ensureSecretVaultUnlocked = async () => { sb.unlockAsked++; return sb.unlockAnswer; };
  sb.varTokens = () => [];
  sb.errToast = () => {};
  vm.createContext(sb);
  sb.stateWrites = 0; // no write under way unless a case runs the real writeState
  sb.writesStarted = 0;
  sb.writesSettled = () => null;
  vm.runInContext("let vaultRelockTimer = 0; let vaultRelockAt = 0; let vaultRelockAsking = false; let vaultRelocking = false;", sb);
  vm.runInContext(extractBlock("async function armVaultRelock() {"), sb);
  vm.runInContext(extractBlock("async function relockViews("), sb);
  vm.runInContext(extractBlock("async function readyForCopy(p, beforeAsk) {"), sb);
  vm.runInContext(extractBlock("async function copyResolved("), sb);
  // The placeholder, formatted and hotkey copies share the same re-check through this.
  sb.resolveVars = async (x) => x;
  sb.recordToolUsage = () => {};
  vm.runInContext("const rotatingInFlight = new Set();\n" + extractBlock("async function peekResolveCommit(p, copyFn, opts) {"), sb);
  return sb;
}

const live = (sb) => sb.timers.filter((t) => t.live);

const finished = require("./finish_guard.js")();
(async () => {
  // The relock refetch is timed for the moment the key expires (plus a second).
  {
    const sb = sandbox({ unlocked: true, configured: true, remaining_secs: 300 });
    await sb.armVaultRelock();
    check("one timer armed", live(sb).map((t) => t.delay), [301_000]);
    // Same expiry again: the waiting timer stays.
    await sb.armVaultRelock();
    check("an unchanged expiry keeps the timer", live(sb).length, 1);
    check("no second timer", sb.timers.length, 1);
    // The timeout was shortened: the key now expires sooner, the timer moves forward.
    sb.status = { unlocked: true, configured: true, remaining_secs: 20 };
    await sb.armVaultRelock();
    check("a shorter expiry replaces the timer", live(sb).map((t) => t.delay), [21_000]);
    // A longer one never pushes it back: the early refetch just re-arms itself.
    sb.status = { unlocked: true, configured: true, remaining_secs: 900 };
    await sb.armVaultRelock();
    check("a longer expiry leaves the sooner timer", live(sb).map((t) => t.delay), [21_000]);
    // The timer fires: the refetch runs and a new round may be armed.
    sb.status = { unlocked: false, configured: true, remaining_secs: null };
    await live(sb)[0].fn();
    check("the refetch ran", sb.renders, 1);
    check("the locked shape is back", sb.prompts[0].locked, true);
  }
  // An open editor or compare view arms the timer by itself, and the timer locks them.
  {
    const sb = sandbox({ unlocked: true, configured: true, remaining_secs: 5 });
    sb.prompts = [];
    sb.shown = true;
    await sb.armVaultRelock();
    check("open view: timer armed", live(sb).map((t) => t.delay), [6_000]);
    sb.status = { unlocked: true, configured: true, remaining_secs: 0 };
    await live(sb)[0]?.fn();
    check("open view: locked when the key ran out", sb.locks, 1);
  }
  {
    const sb = sandbox({ unlocked: true, configured: true, remaining_secs: 5 });
    await sb.armVaultRelock();
    sb.status = { unlocked: true, configured: true, remaining_secs: 600 };
    await live(sb)[0].fn();
    check("an extended key leaves the open views alone", sb.locks, 0);
  }
  // The timeout was set to "never" while an older timer waited: the open vault has no seconds left to count.
  {
    const sb = sandbox({ unlocked: true, configured: true, remaining_secs: 5 });
    await sb.armVaultRelock();
    sb.status = { unlocked: true, configured: true, remaining_secs: null };
    await live(sb)[0].fn();
    check("no timeout any more: the open views stay", sb.locks, 0);
  }
  {
    const sb = sandbox({ unlocked: false, configured: true, remaining_secs: null });
    sb.shown = true;
    await sb.armVaultRelock();
    check("already locked: the open view is locked at once", sb.locks, 1);
  }
  // The key ran out before a timer was armed: the decrypted text goes from the list as well.
  {
    const sb = sandbox({ unlocked: false, configured: true, remaining_secs: null });
    await sb.armVaultRelock();
    check("expired on arming: refetched", sb.renders, 1);
    check("expired on arming: the locked shape is back", sb.prompts[0].locked, true);
    // A fetch that brings nothing new is not asked for over and over.
    const stuck = sandbox({ unlocked: false, configured: true, remaining_secs: null });
    stuck.renderGrid = async () => { stuck.renders++; stuck.armVaultRelock(); };
    await stuck.armVaultRelock();
    await new Promise((r) => setTimeout(r, 0));
    check("expired on arming, failed fetch: one try", stuck.renders, 1);
  }
  // A write under way when the timeout runs out holds the fetch back: nothing is drawn from the
  // unlocked list meanwhile.
  {
    const sb = sandbox({ unlocked: true, configured: true, remaining_secs: 5 });
    const plain = sb.prompts;
    const answer = sb.invoke;
    sb.invoke = async (cmd) => cmd === "get_state"
      ? { prompts: sb.status.unlocked ? plain : plain.map((p) => ({ ...p, locked: true, text: "" })), settings: {} }
      : answer(cmd);
    sb.assignPrompts = (p) => { sb.prompts = p; };
    sb.assignSettings = () => {};
    sb.settings = {};
    sb.updateExamplesBanner = async () => {};
    const drawn = [];
    sb.libraryEl = { classList: { contains: () => false } };
    sb.renderLibrary = () => drawn.push(sb.prompts[0].text);
    const from = src.indexOf("let renderGridSeq = 0;");
    const code = src.slice(from, src.indexOf("  armVaultRelock();\n  const view = activeView();", from)).replace(/export /g, "") + "}";
    vm.runInContext(code, sb);
    await sb.armVaultRelock();
    let finishWrite;
    const write = sb.writeState(() => new Promise((r) => { finishWrite = r; }));
    sb.status = { unlocked: false, configured: true, remaining_secs: null };
    const fired = live(sb)[0].fn();
    await new Promise((r) => setTimeout(r, 0));
    check("relock during a write: nothing drawn yet", drawn, []);
    finishWrite();
    await Promise.all([write, fired]);
    check("relock during a write: drawn from the locked shape", drawn, [""]);
  }
  // Nothing decrypted shown, "until quit" and a locked vault arm nothing.
  {
    const sb = sandbox({ unlocked: true, configured: true, remaining_secs: null });
    await sb.armVaultRelock();
    check("no timeout, no timer", sb.timers.length, 0);
    const locked = sandbox({ unlocked: false, configured: true, remaining_secs: null });
    await locked.armVaultRelock();
    check("locked vault, no timer", locked.timers.length, 0);
    const plain = sandbox({ unlocked: true, configured: true, remaining_secs: 60 });
    plain.prompts = [{ id: "a", secret: false }];
    await plain.armVaultRelock();
    check("nothing confidential shown, no status call", plain.calls, []);
  }
  // A copy re-checks the vault: the cached copy says unlocked, the backend says no.
  {
    const sb = sandbox({ unlocked: false, configured: true, remaining_secs: null });
    const ok = await sb.copyResolved(sb.prompts[0]);
    check("expired key: the grid is refetched", sb.renders, 1);
    check("expired key: the password is asked for", sb.unlockAsked, 1);
    check("expired key: no copy without it", sb.calls.includes("copy_prompt"), false);
    check("expired key: the copy fails", ok, false);
  }
  {
    const sb = sandbox({ unlocked: true, configured: true, remaining_secs: 100 });
    const ok = await sb.copyResolved(sb.prompts[0]);
    check("live key: no refetch", sb.renders, 0);
    check("live key: no password question", sb.unlockAsked, 0);
    check("live key: copied", [ok, sb.calls.includes("copy_prompt")], [true, true]);
  }
  // Every copy path re-checks, not only copyResolved: a placeholder copy of a confidential
  // prompt after the key expired asks for the password first.
  {
    const sb = sandbox({ unlocked: false, configured: true, remaining_secs: null });
    let copied = 0;
    const ok = await sb.peekResolveCommit(sb.prompts[0], async () => { copied++; return true; });
    check("peek copy, expired key: the password is asked for", sb.unlockAsked, 1);
    check("peek copy, expired key: nothing is copied", [ok, copied], [false, 0]);
    let asked = 0;
    await sb.peekResolveCommit(sb.prompts[0], async () => true, { beforeAsk: () => { asked++; } });
    check("peek copy: the caller hook runs before the password question", asked, 1);
    const live = sandbox({ unlocked: true, configured: true, remaining_secs: 100 });
    const ok2 = await live.peekResolveCommit(live.prompts[0], async () => true);
    check("peek copy, live key: copied without a question", [ok2, live.unlockAsked], [true, 0]);
  }

  // Only a wrong password is reported as one; a failed save or a changed vault says so itself.
  {
    const marker = "async function unlockVault(";
    const start = src.indexOf(marker);
    const body = src.indexOf(") {\n", start) + 2;
    const fn = src.slice(start, body) + extractBlock(src.slice(body, src.indexOf("\n", body + 2)));
    for (const code of ["wrong-password", "save-failed", "vault-changed", "corrupt-vault"]) {
      const said = [];
      const sb = {
        invoke: async (cmd) => {
          if (cmd === "secret_vault_status") return { unlocked: false, configured: true, recovery: true };
          throw code;
        },
        confirmDialog: async () => "a password",
        recoveryDateSuffix: () => "",
        t: (k) => k,
        toast: (m) => said.push(["toast", m]), failToast: (m) => said.push(["failToast", m]),
        errToast: (e) => said.push(["errToast", String(e)]),
      };
      vm.createContext(sb);
      vm.runInContext(fn, sb);
      check(`${code}: not unlocked`, await sb.unlockVault(), false);
      check(`${code}: message`, said, [code === "wrong-password" ? ["failToast", "secretWrongPassword"] : ["errToast", code]]);
    }
  }

  for (const p of problems) console.log("FAIL", p);
  finished();
  console.log(problems.length ? `${problems.length} problem(s)` : "PASS");
  process.exit(problems.length ? 1 : 0);
})().catch((e) => { console.error(e); process.exit(1); });
