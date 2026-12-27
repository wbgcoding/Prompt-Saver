// Copying a library prompt: the vault gate, variables, rotation, the toast.
import { CLIPBOARD_BUSY, COPIED_MS, copyTextChecked } from "./floatShared.js";
import { $, LANG, errToast, flag, invoke, prompts, t, toast } from "./core.js";
import { anyEntryHasVars, dialogTokens, peekRotatedText, resolveVars, resolveVarsList, varTokens } from "./promptVars.js";
import { autoPasteDouble, autoPasteNow } from "./tiles.js";
import { copyOnCooldown, peekResolveCommit, recordCopy } from "./copyFlow.js";
import { ensureSecretVaultUnlocked } from "./editor.js";
import { recordToolUsage } from "./management.js";
import { renderGrid } from "./views.js";
import { hideLibrary } from "./libraryList.js";
import { swapIcon } from "./motion.js";

// Copy a prompt, filling {?variables} first when applicable: reserved names resolve
// silently, the rest go through the dialog. Returns false if the copy failed or the user
// cancelled. The single copy entry point for every path that skips the dialog's own
// double-click handling (grid, library, journal).
// The vault re-check every copy path shares (copyResolved, and peekResolveCommit for the
// placeholder, formatted and hotkey copies): a confidential prompt whose vault has no key right
// now asks for it first, as for a click on a locked tile. The cached copy can say "unlocked"
// after the backend dropped the key (idle timeout, or a sleep that held the relock timer), so
// the backend is asked before the cached text is trusted. Resolves to the prompt to copy (a
// fresh copy when the grid was refetched) or null when the copy must not go on (cancelled or
// wrong password). `beforeAsk` runs just before a password question, for a caller whose window
// may be hidden.
export async function readyForCopy(p, beforeAsk) {
  if (p.secret && !p.locked) {
    const st = await invoke("secret_vault_status").catch(() => null);
    if (st && !st.unlocked) {
      await renderGrid();
      const now = prompts.find((x) => x.id === p.id);
      if (!now) return null;
      p = now;
    }
  }
  if (p.locked) {
    await beforeAsk?.();
    if (!(await ensureSecretVaultUnlocked())) return null;
    await renderGrid(); // pulls the now-decrypted text into `prompts`
    const fresh = prompts.find((x) => x.id === p.id);
    if (!fresh || fresh.locked) return null;
    p = fresh;
  }
  return p;
}

// Resolves a prompt (vault, variables, rotation) and copies it. `out`, when given, receives the
// text that reached the clipboard, so a caller can count what was really copied. `beforeAsk`
// is for a caller whose window may be hidden (see readyForCopy).
export async function copyResolved(p, out = null, beforeAsk) {
  p = await readyForCopy(p, beforeAsk);
  if (!p) return false;
  const asking = { secret: !!p.secret, beforeAsk };
  const copyText = async (text, extra) => {
    const ok = await copyTextChecked(invoke, text, { ...extra, secret: !!p.secret }).then(() => true, (e) => { errToast(e); return false; });
    if (ok && out) out.text = text;
    return ok;
  };
  // Rotating prompt: peek the entry copy_prompt would use, resolve variables on that text, and
  // commit only once the copy reaches the clipboard, so a cancelled variable dialog never burns
  // an entry.
  if ((p.variants || []).length) {
    // Auto-advance with placeholders in any entry: every entry is filled from one dialog up
    // front so later pastes of the session deliver filled text. The backend moves the pointer
    // itself here, so no commit follows.
    if (p.rotate_auto && flag("rotatingPrompts") && flag("rotateAuto") && anyEntryHasVars(p)) {
      const resolved = await resolveVarsList([p.text, ...p.variants], asking);
      if (!resolved) return false;
      if (await invoke("rotation_arm_session", { id: p.id, resolved }).catch(() => false)) {
        recordToolUsage("rotation_advance");
        if (out) out.text = resolved[0];
        return true;
      }
    }
    // Handing the id over lets the backend open an auto-advance session for an eligible prompt;
    // without it the Auto switch would do nothing on this path, unlike the floating buttons
    // (which copy through copy_prompt).
    const armId = p.rotate_auto && !anyEntryHasVars(p) ? p.id : undefined;
    return peekResolveCommit(p, (text) => copyText(text, { id: armId }), {
      vaultChecked: true,
      resolve: (raw) => (varTokens(p, raw).length ? resolveVars(raw, asking) : raw),
    });
  }
  if (varTokens(p).length) {
    const text = await resolveVars(p.text, asking);
    if (text === null) return false;
    return copyText(text);
  }
  const res = await invoke("copy_prompt", { id: p.id }).catch((e) => { errToast(e); return null; });
  if (res === false) errToast(CLIPBOARD_BUSY);
  const ok = res === true;
  if (ok && out) out.text = p.text || "";
  return ok;
}

// A blink says "something happened"; the character count says the whole prompt reached the
// clipboard, the doubt a long one leaves. `text` is what was really copied (a rotation entry,
// filled variables); left out, the stored text is counted.
export function toastCopied(p, text) {
  const n = (text ?? p?.text ?? "").length;
  toast(n > 0 ? t("copiedChars").replace("{n}", n.toLocaleString(LANG)) : t("copied"));
}

// The row of the last copy shows a check for a moment. A copy re-renders the list (usage counts
// change), so the list asks again after building its rows.
let justCopied = null; // { id, until }
export function showRowCheck() {
  const left = justCopied ? justCopied.until - performance.now() : 0;
  if (left <= 0) return;
  const row = $("library-list").querySelector(`:scope > .lib-item[data-id="${CSS.escape(justCopied.id)}"]`);
  swapIcon(row?.querySelector(":scope > .lib-body")?.previousElementSibling, "check", left);
}

export async function libraryCopy(p) {
  // Prompts that still need input skip the double-click shortcut: they must reach the dialog
  // (copyResolved) so variables are asked before copy and auto-paste.
  if (!dialogTokens(p, await peekRotatedText(p)).length && autoPasteDouble(p.id)) { await autoPasteNow(null); return; } // 2nd fast click pastes
  if (copyOnCooldown(p.id)) return;
  const copied = {};
  if (!(await copyResolved(p, copied))) return;
  recordCopy(p.id);
  toastCopied(p, copied.text);
  if (flag("closeAfterCopy")) { hideLibrary(); return; }
  justCopied = { id: p.id, until: performance.now() + COPIED_MS };
  showRowCheck();
}
