// Editor vault: the confidential toggle and the vault password, recovery and renewal dialogs.
import { errToast, flag, invoke, LANG, modal, modalState, PASSWORD_MIN_CHARS, prompts, failToast, t, toast } from "./core.js";
import { confirmDialog } from "./dialog.js";
import { renderGrid } from "./views.js";
import { modalSession, modalInitial, assignModalInitial } from "./editorKernel.js";
import { modalSnapshot } from "./editorFields.js";
import { closeModal } from "./editorSession.js";
import { commitTagInput } from "./tags.js";

// Marking a prompt confidential only applies to a saved, plain text entry: an image/file
// prompt has nothing in `text` worth encrypting, and a new "create" draft has no id yet for
// set_prompt_secret.
export function updateSecretToggleUi(mode, secret, copyImage, filePath) {
  const eligible = mode === "edit" && flag("secretPrompts") && !copyImage && !filePath;
  modal.secret.classList.toggle("hidden", !eligible);
  modal.secret.classList.toggle("active", !!secret);
  modal.secret.setAttribute("aria-pressed", String(!!secret));
}

// The password field of a dialog that chooses a vault password: the minimum length with a live
// hint, and a second field that must match.
function newPasswordInput() {
  return {
    type: "password", placeholder: t("secretPasswordPh"), minLength: PASSWORD_MIN_CHARS, hint: t("pwMinHint"),
    confirm: { placeholder: t("pwConfirmPh"), mismatchHint: t("pwMismatchHint") },
  };
}

// Ensures the vault has a live session key, asking to set one up on first use
// or to unlock it otherwise. Returns false on cancel or a wrong password --
// the caller must not proceed with anything that needs the key. `offerRecovery: false` leaves
// out the offer to save a recovery file (the caller asks for one itself).
// One question at a time: a second press joins the one already open.
let unlockPending = null;
export function ensureSecretVaultUnlocked(opts) {
  unlockPending ??= unlockVault(opts).finally(() => { unlockPending = null; });
  return unlockPending;
}

async function unlockVault({ offerRecovery = true } = {}) {
  const status = await invoke("secret_vault_status").catch(() => null);
  if (!status) return false;
  if (status.unlocked) return true;
  const answer = await confirmDialog(
    status.configured
      ? {
          title: t("secretUnlockTitle"),
          message: t("secretUnlockMsg") + recoveryDateSuffix(status.recovery_at),
          confirmLabel: t("secretUnlockConfirmBtn"),
          altLabel: status.recovery ? t("secretUnlockWithFile") : undefined,
          input: { type: "password", placeholder: t("secretPasswordPh") },
          danger: false,
        }
      : {
          title: t("secretSetupTitle"),
          message: t("secretSetupMsg"),
          confirmLabel: t("secretSetupConfirmBtn"),
          input: newPasswordInput(),
          checkboxes: [{ key: "understand", label: t("secretSetupConfirm"), checked: false }],
          danger: false,
        }
  );
  if (answer && answer.alt) return unlockWithRecoveryFile();
  const pw = answer;
  if (!pw) return false;
  try {
    await invoke("secret_vault_unlock", { password: pw });
  } catch (e) {
    if (String(e) === "wrong-password") failToast(t("secretWrongPassword")); else errToast(e);
    return false;
  }
  // Refetch so the tiles drop their lock badges and the cache holds the
  // readable text, even when the caller's dialog is then cancelled.
  renderGrid().catch(() => {});
  // A new vault is offered a recovery file right away, an older one once.
  if (offerRecovery && (!status.configured || (!status.recovery && !status.recovery_offered))) await offerRecoverySave(pw);
  return true;
}

// "Recovery file last saved on <date>.", or "" when no date is known.
export function recoverySavedOn(secs) {
  return secs ? t("secretRecoverySavedOn").replace("{date}", () => new Date(secs * 1000).toLocaleDateString(LANG)) : "";
}

function recoveryDateSuffix(secs) {
  const line = recoverySavedOn(secs);
  return line ? ` ${line}` : "";
}

// Asks the backend to write a recovery key file (it opens the save dialog itself, so the key
// never reaches this window). The vault password is asked again first, because a recovery file
// opens the vault for good; `password` is passed when the caller just asked for it. Resolves
// with the password used once the file is saved (so a follow-up step need not ask again), false
// otherwise; a cancelled dialog is silent.
export async function saveSecretRecoveryKey(password) {
  let pw = password;
  if (!pw) {
    pw = await confirmDialog({
      title: t("secretReauthTitle"),
      message: t("secretReauthMsg"),
      confirmLabel: t("secretRecoverySave"),
      input: { type: "password", placeholder: t("secretPasswordPh") },
      danger: false,
    });
    if (!pw || typeof pw !== "string") return false;
  }
  try {
    // A locked vault is opened with the same password, so one prompt is enough.
    const status = await invoke("secret_vault_status");
    if (!status.unlocked) {
      await invoke("secret_vault_unlock", { password: pw });
      renderGrid().catch(() => {});
    }
    await invoke("secret_recovery_save", { password: pw });
    toast(t("secretRecoverySaved"));
    return pw;
  } catch (e) {
    if (String(e) !== "canceled") errToast(e);
    return false;
  }
}

// Renews the vault key: a new key seals everything again and a new recovery file is saved. The
// vault password is asked again (unless the caller just did), and a password under the minimum
// length gets a new one chosen, which becomes the renewed vault's password. The session ends, so
// the vault opens again with the password. Resolves true once it is renewed; a cancelled file
// dialog is silent.
export async function renewVaultKey(password) {
  let pw = password;
  if (!pw) {
    pw = await confirmDialog({
      title: t("secretRenewTitle"),
      message: t("secretRenewMsg"),
      confirmLabel: t("backupRenewBtn"),
      input: { type: "password", placeholder: t("secretPasswordPh") },
      danger: true,
    });
    if (!pw || typeof pw !== "string") return false;
  }
  let next = null;
  for (let attempt = 0; attempt < 2; attempt++) {
    try {
      const status = await invoke("secret_vault_status");
      if (!status.unlocked) {
        await invoke("secret_vault_unlock", { password: pw });
        renderGrid().catch(() => {});
      }
      await invoke("secret_vault_renew", { password: pw, newPassword: next });
      toast(t("secretRenewed"));
      renderGrid().catch(() => {});
      return true;
    } catch (err) {
      if (String(err) === "password-too-short" && next === null) {
        next = await confirmDialog({
          title: t("secretRenewNewPwTitle"),
          message: t("secretRenewNewPwMsg"),
          confirmLabel: t("backupRenewBtn"),
          input: newPasswordInput(),
          danger: false,
        });
        if (!next || typeof next !== "string") return false;
        continue;
      }
      if (String(err) !== "canceled") errToast(err);
      return false;
    }
  }
  return false;
}

// After a replaced recovery file or a password reset the data key is still the old one: offers
// the renewal once, with the password the caller already holds when there is one.
export async function offerVaultRenew(password) {
  const go = await confirmDialog({
    title: t("secretRenewOfferTitle"),
    message: t("secretRenewOfferMsg"),
    confirmLabel: t("backupRenewBtn"),
    cancelLabel: t("secretRecoveryLater"),
    danger: false,
  });
  return go ? renewVaultKey(password) : false;
}

async function offerRecoverySave(password) {
  const save = await confirmDialog({
    title: t("secretRecoveryOfferTitle"),
    message: t("secretRecoveryOfferMsg"),
    confirmLabel: t("secretRecoverySave"),
    cancelLabel: t("secretRecoveryLater"),
    danger: false,
  });
  await invoke("secret_recovery_offered").catch(() => {});
  if (save) await saveSecretRecoveryKey(password);
}

// The way back in after a forgotten password: a new password first, then the backend asks for
// the recovery file and opens the vault with it. The old password no longer opens this vault; the
// vault key itself is unchanged, which the renewal offered afterwards takes care of.
async function unlockWithRecoveryFile() {
  const pw = await confirmDialog({
    title: t("secretRecoveryNewPwTitle"),
    message: t("secretRecoveryNewPwMsg"),
    confirmLabel: t("secretRecoveryPickBtn"),
    input: newPasswordInput(),
    danger: false,
  });
  if (!pw || typeof pw !== "string") return false;
  try {
    await invoke("secret_recovery_unlock", { newPassword: pw });
  } catch (e) {
    if (String(e) !== "canceled") errToast(e);
    return false;
  }
  toast(t("secretRecoveryUnlocked"));
  renderGrid().catch(() => {});
  await offerVaultRenew(pw);
  return true;
}

// The one click handler for the editor's confidential toggle, on or off: both directions
// re-encrypt/decrypt the stored text with the vault key (set_prompt_secret), so any unsaved
// edit in the field is saved first or it would be discarded.
export async function onModalSecretToggle() {
  if (!modalState || modalState.mode !== "edit") return;
  commitTagInput(); // a tag still in the input is an unsaved edit too
  if (modalSnapshot() !== modalInitial) {
    toast(t("secretNeedsSaveFirst"));
    return;
  }
  const id = modalState.id;
  const session = modalSession;
  const next = !modalState.secret;
  // Inert until the toggle is through: what is typed meanwhile would be dropped.
  const box = modal.root.querySelector(":scope > .modal");
  box.inert = true;
  try {
    await toggleSecret(id, session, next);
  } finally {
    box.inert = false;
    if (modalState && session === modalSession) modal.secret.focus();
  }
}

async function toggleSecret(id, session, next) {
  if (!(await ensureSecretVaultUnlocked())) return;
  try {
    await invoke("set_prompt_secret", { id, secret: next });
  } catch (e) {
    errToast(e);
    return;
  }
  // The editor was closed (or switched to another entry) while the vault answered: the backend
  // change stands, there is just no dialog left to update.
  if (!modalState || session !== modalSession) return;
  modalState.secret = next;
  updateSecretToggleUi(modalState.mode, next, modalState.copyImage, modalState.filePath);
  await renderGrid();
  if (session !== modalSession) return; // closed and reopened while the grid refreshed
  if (next) {
    // The field now holds ciphertext at rest: closing avoids the editor
    // resaving the plain text it still shows over that.
    closeModal();
  } else {
    const fresh = prompts.find((x) => x.id === id);
    if (fresh) {
      modal.text.value = fresh.text;
      assignModalInitial(modalSnapshot());
    }
  }
}
