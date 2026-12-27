// The one themed confirm/info dialog, shared by the main window and the video
// editor. A window using it needs the confirm-modal markup (see index.html) and
// one initDialogs() call before anything can open a dialog.
import { revealPassword } from "./motion.js";

const $ = (id) => document.getElementById(id);
let t = (key) => key;
let toast = () => {};

export function initDialogs({ t: translate, toast: showToast }) {
  t = translate;
  toast = showToast;
}

const COPY_SVG = '<svg viewBox="0 0 24 24" width="16" height="16" aria-hidden="true"><rect x="9" y="9" width="11" height="11" rx="2" fill="none" stroke="currentColor" stroke-width="2"/><path fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" d="M5 15V6a2 2 0 0 1 2-2h9"/></svg>';
export const EYE_SVG ='<svg viewBox="0 0 24 24" width="16" height="16" aria-hidden="true"><path fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" d="M2 12s3.6-6 10-6 10 6 10 6-3.6 6-10 6-10-6-10-6Z"/><circle cx="12" cy="12" r="2.6" fill="none" stroke="currentColor" stroke-width="2"/></svg>';

// One dialog is on screen at a time: a question that arrives while another is open
// (an event from another window, say) waits and is shown, with its own focus restore,
// once the open one is answered. It never answers the open one in the user's place.
// On an idle queue a dialog opens at once, in the same tick as the call.
const dialogQueue = [];
let dialogOpen = false;
let openOpts = null; // the options of the dialog on screen
export function confirmDialog(opts) {
  return new Promise((resolve, reject) => {
    const item = { opts, resolve, reject };
    if (!dialogOpen && !dialogQueue.length) showItem(item);
    else dialogQueue.push(item);
  });
}
function showItem(item) {
  dialogOpen = true;
  openOpts = item.opts;
  try {
    showConfirmDialog(item.opts, onDialogClosed).then(item.resolve, item.reject);
  } catch (err) {
    dialogOpen = false;
    item.reject(err);
    showNextDialog();
  }
}
// Runs inside the answer itself, before the caller continues, so a dialog opened by
// that caller finds the queue idle.
function onDialogClosed() {
  dialogOpen = false;
  openOpts = null;
  // The next waiting dialog shows after a tick, so the answered caller can still read
  // its checkboxes and input before they are rebuilt.
  if (dialogQueue.length) setTimeout(showNextDialog, 0);
}
function showNextDialog() {
  if (dialogOpen) return;
  const next = dialogQueue.shift();
  if (next) showItem(next);
}

// Takes back a question whose subject is gone, on screen or still waiting: it answers as Cancel does.
export function withdrawDialog(opts) {
  if (openOpts === opts) { dismissConfirm(); return; }
  const at = dialogQueue.findIndex((item) => item.opts === opts);
  if (at >= 0) dialogQueue.splice(at, 1)[0].resolve(opts.input ? null : false);
}

// Themed yes/no dialog. Resolves true on confirm, false on cancel / dismiss.
// `icon` puts an SVG above the title, `input` turns it into a one-field prompt
// (then it resolves to the entered string, or null when dismissed).
let confirmCleanup = null;
// `checkboxes`: [{key, label, checked}]; rendered into #confirm-checkbox-row, read back
// by the caller via document.getElementById(`confirm-cb-${key}`) once the promise
// resolves true (the return value stays a plain bool/string). By default at least one
// must stay checked, or the confirm button would offer nothing; pass `checkboxesOptional:
// true` for a standalone toggle (e.g. "don't show this again") that never blocks either
// button.
// `altLabel` adds a third choice between Cancel and confirm and resolves to the string
// "alt": a question with two ways to go ahead (delete the old sync folder, keep it) plus
// the way out. With an `input` the alt answer is the object `{ alt: true }`, so it can never be
// mistaken for a typed text. `altDanger` gives it the red text of a destructive choice.
// `focusCancel` puts the initial focus on Cancel, so a stray Enter declines a destructive question.
// A new password asks more of its `input`: `minLength` keeps the confirm button off until that many
// characters are typed, `hint` (with {n} for the count so far) shows beside it, and `confirm:
// {placeholder, mismatchHint}` adds a second field that has to match the first. The returned value
// is still the first field's text.
function showConfirmDialog({ title, message, confirmLabel, cancelLabel, altLabel, altDanger = false, icon, input, checkboxes, checkboxesOptional = false, danger = true, oneButton = false, focusCancel = false }, onClosed) {
  // Restored once this dialog resolves, so a keyboard user's next Tab
  // continues from where they were instead of restarting from the page top.
  const opener = document.activeElement;
  const root = $("confirm-modal");
  $("confirm-title").textContent = title;
  $("confirm-msg").textContent = message;
  const iconEl = $("confirm-icon");
  iconEl.innerHTML = icon || "";
  iconEl.classList.toggle("hidden", !icon);
  const row = $("confirm-input-row");
  const field = $("confirm-input");
  const eye = $("confirm-input-eye");
  const { hint, row2, field2 } = inputExtras(row);
  row.classList.toggle("hidden", !input);
  row2.classList.toggle("hidden", !(input && input.confirm));
  hint.classList.toggle("hidden", !(input && input.hint));
  field2.value = "";
  field2.placeholder = (input && input.confirm && input.confirm.placeholder) || "";
  const ok = $("confirm-ok");
  const cancel = $("confirm-cancel");
  // Part of THIS call's own render, not toggled by the caller around await
  // confirmDialog(...): a second dialog opening while this one is pending must never flip
  // the wrong dialog's cancel button.
  const alt = $("confirm-alt");
  cancel.classList.toggle("hidden", oneButton);
  alt.classList.toggle("hidden", !altLabel);
  alt.textContent = altLabel || "";
  alt.classList.toggle("alt-danger", !!altDanger);
  ok.classList.toggle("danger-confirm", danger);
  ok.textContent = confirmLabel;
  cancel.textContent = cancelLabel || t("cancel");
  let openType = field.type;
  if (input) {
    // Defaults to a masked field; `type: "text"` makes it a plain one-line prompt
    // (renaming a tag), where the reveal eye has nothing to reveal.
    field.type = input.type || "password";
    field.value = input.value || "";
    openType = field.type;
    field.placeholder = input.placeholder || "";
    eye.innerHTML = input.copy ? COPY_SVG : EYE_SVG;
    eye.title = t(input.copy ? "copy" : "showPassword");
    eye.setAttribute("aria-label", eye.title);
    eye.classList.toggle("hidden", field.type !== "password" && !input.copy);
    // Native browser completion from the given list (e.g. existing tag names), wired only
    // when the caller passes one.
    const datalist = $("confirm-input-datalist");
    datalist.innerHTML = "";
    for (const value of input.datalist || []) {
      const opt = document.createElement("option");
      opt.value = value;
      datalist.appendChild(opt);
    }
  }
  const cbRow = $("confirm-checkbox-row");
  cbRow.innerHTML = "";
  cbRow.classList.toggle("hidden", !checkboxes);
  const minLength = (input && input.minLength) || 0;
  const syncOk = () => {
    const typed = [...field.value].length;
    const mismatch = !!(input && input.confirm) && field2.value !== field.value;
    if (input && input.hint) {
      const extra = mismatch && field2.value && input.confirm.mismatchHint ? ` ${input.confirm.mismatchHint}` : "";
      hint.textContent = input.hint.replace("{n}", () => typed) + extra;
    }
    ok.disabled = (!checkboxesOptional && !!checkboxes && !cbRow.querySelector("input:checked"))
      || typed < minLength || mismatch;
  };
  if (checkboxes) {
    for (const cb of checkboxes) {
      const label = document.createElement("label");
      label.className = "confirm-checkbox";
      const box = document.createElement("input");
      box.type = "checkbox";
      box.id = `confirm-cb-${cb.key}`;
      box.checked = cb.checked !== false;
      box.addEventListener("change", syncOk);
      label.append(box, document.createTextNode(cb.label));
      cbRow.appendChild(label);
    }
  }
  syncOk();
  root.classList.remove("hidden");
  return new Promise((resolve) => {
    const done = (val) => {
      root.classList.add("hidden");
      // The answer is already read: a typed password must not linger in the hidden field.
      field.value = "";
      field2.value = "";
      field.type = openType;
      field2.type = "password";
      ok.disabled = false;
      ok.removeEventListener("click", onOk);
      cancel.removeEventListener("click", onCancel);
      alt.removeEventListener("click", onAlt);
      root.removeEventListener("pointerdown", onBg);
      field.removeEventListener("keydown", onKey);
      field2.removeEventListener("keydown", onKey);
      field.removeEventListener("input", syncOk);
      field2.removeEventListener("input", syncOk);
      eye.removeEventListener("click", onEye);
      confirmCleanup = null;
      opener?.focus?.();
      // The editor may have been covered under this dialog, which hides the opener.
      const unlock = $("modal-unlock");
      if (unlock?.offsetParent && document.activeElement !== opener) unlock.focus();
      onClosed?.();
      resolve(val);
    };
    const finish = (okPressed) => done(input ? (okPressed ? field.value : null) : okPressed);
    const onOk = () => finish(true);
    const onCancel = () => finish(false);
    // The third choice is its own answer, never true and never the cancel answer.
    const onAlt = () => done(input ? { alt: true } : "alt");
    const onBg = (e) => { if (e.target === root) finish(false); };
    const onKey = (e) => { if (e.key === "Enter" && !e.isComposing && !ok.disabled) { e.preventDefault(); finish(true); } };
    const onEye = () => {
      if (input && input.copy) {
        field.select();
        const value = field.value;
        (navigator.clipboard?.writeText ? navigator.clipboard.writeText(value) : Promise.reject(new Error("no clipboard api"))).then(() => toast(t("copied"))).catch(() => {
          try { document.execCommand("copy"); toast(t("copied")); } catch (e) { /* nothing more to try */ }
        });
        return;
      }
      revealPassword([field, field2], field.type === "password");
      eye.title = t(field.type === "password" ? "showPassword" : "hidePassword");
      eye.setAttribute("aria-label", eye.title);
    };
    ok.addEventListener("click", onOk);
    cancel.addEventListener("click", onCancel);
    alt.addEventListener("click", onAlt);
    root.addEventListener("pointerdown", onBg);
    field.addEventListener("keydown", onKey);
    field2.addEventListener("keydown", onKey);
    field.addEventListener("input", syncOk);
    field2.addEventListener("input", syncOk);
    eye.addEventListener("click", onEye);
    // Escape comes through here, so it must map its answer exactly like Cancel
    // does: a prompt with an input field owes its caller null, never false.
    confirmCleanup = finish;
    (input ? field : (focusCancel ? cancel : ok)).focus();
    if (input && field.value) field.select();
  });
}

// The second password field and the hint line are added on first use, so the markup of the
// windows that share this dialog (index.html, video.html) stays as it is.
function inputExtras(row) {
  if (!$("confirm-input2")) {
    const row2 = document.createElement("div");
    row2.id = "confirm-input2-row";
    row2.className = "confirm-input-row hidden";
    const field2 = document.createElement("input");
    field2.id = "confirm-input2";
    field2.className = "modal-input";
    field2.type = "password";
    field2.autocomplete = "off";
    field2.setAttribute("aria-labelledby", "confirm-title");
    row2.appendChild(field2);
    const hint = document.createElement("p");
    hint.id = "confirm-input-hint";
    hint.className = "modal-hint hidden";
    row.after(row2);
    row2.after(hint);
  }
  return { hint: $("confirm-input-hint"), row2: $("confirm-input2-row"), field2: $("confirm-input2") };
}

// Same dialog with nothing to decide: one button, used to report a result.
export async function infoDialog(title, message, icon) {
  await confirmDialog({ title, message, confirmLabel: t("close"), icon, danger: false, oneButton: true });
}

// Closes an open dialog the way Cancel does. Returns whether one was open, so
// an Escape handler knows the key was consumed.
export function dismissConfirm() {
  if (!confirmCleanup) return false;
  confirmCleanup(false);
  return true;
}
