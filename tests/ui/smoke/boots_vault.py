"""Single-boot probes for the confidential entry, its recovery file and the crash-draft restore."""


# 458: a confidential entry, both while locked and after unlocking it with the
# right password (plus a wrong one in between). Its own boot -- window.__SECRET_TEST__
# adds one confidential fixture (id "psecret") and turns the secretPrompts flag on,
# window.__SECRET_PRECONFIGURED__ makes the stub vault act already set up from an
# earlier session, so this probe exercises the plain unlock dialog rather than
# first-time setup (see tauri_stub.js).
SECRET_PROBE = """
<script>
(async () => {
  const errs = [];
  const sleep = (ms) => new Promise(r => setTimeout(r, ms));
  const beat = setInterval(() => {
    document.documentElement.style.setProperty('--secret-tick', String(Date.now()));
    document.body.getBoundingClientRect();
  }, 40);
  const visible = (el) => !!el && !el.classList.contains('hidden');
  const clickTile = (el) => {
    const r = el.getBoundingClientRect();
    const x = r.left + r.width / 2, y = r.top + r.height / 2;
    el.dispatchEvent(new PointerEvent('pointerdown', { bubbles: true, button: 0, clientX: x, clientY: y }));
    window.dispatchEvent(new PointerEvent('pointerup', { bubbles: true, button: 0, clientX: x, clientY: y }));
  };
  // Excludes every <script> (this probe's own source text literally names the
  // marker it is looking for) so the check only ever sees rendered content.
  const bodyHasLeaked = () => {
    const clone = document.body.cloneNode(true);
    clone.querySelectorAll('script').forEach((s) => s.remove());
    return clone.textContent.includes('REAL_TEXT_MARKER') || clone.innerHTML.includes('REAL_TEXT_MARKER');
  };
  try {
    const cm = document.getElementById('confirm-modal');
    for (let i = 0; i < 80 && !visible(cm); i++) await sleep(100);
    if (visible(cm)) { document.getElementById('confirm-cancel').click(); await sleep(300); }

    // ---- Balken: a locked confidential tile shows a bar, never the real text ----
    const tile = document.querySelector('.tile[data-id=\\"psecret\\"]');
    if (!tile) {
      errs.push('the confidential prompt has no tile at all');
    } else {
      if (!tile.classList.contains('tile-locked')) errs.push('a locked confidential tile carries no tile-locked class');
      if (!tile.querySelector('.tile-lock-badge')) errs.push('a locked confidential tile shows no lock badge');
    }
    if (bodyHasLeaked()) {
      errs.push('the confidential prompt\\'s real text is present in the DOM while locked');
    }

    // ---- Sperre + Passwortfrage: clicking a locked tile asks for the password ----
    if (tile) {
      clickTile(tile);
      let asked = false;
      for (let i = 0; i < 40; i++) { if (visible(cm)) { asked = true; break; } await sleep(50); }
      if (!asked) {
        errs.push('clicking a locked confidential tile opened no password dialog');
      } else {
        const title = document.getElementById('confirm-title').textContent.trim();
        const msg = document.getElementById('confirm-msg').textContent.trim();
        const row = document.getElementById('confirm-input-row');
        const field = document.getElementById('confirm-input');
        if (!title || /^secretUnlock/.test(title)) errs.push('the unlock dialog title is empty or a raw i18n key: ' + title);
        if (!msg || /^secretUnlock/.test(msg)) errs.push('the unlock dialog message is empty or a raw i18n key: ' + msg);
        if (!visible(row)) errs.push('the unlock dialog has no password field');
        if (field.type !== 'password') errs.push('the unlock field is not masked: type=' + field.type);
        if (document.getElementById('confirm-checkbox-row') && visible(document.getElementById('confirm-checkbox-row'))) {
          errs.push('the plain unlock dialog also shows the first-time setup checkbox');
        }

        // A wrong password must fail cleanly: no copy, tile stays locked, no reopened
        // dialog forced on the user (a fresh click may ask again, this one may not).
        field.value = 'nope';
        document.getElementById('confirm-ok').click();
        await sleep(300);
        if (visible(cm)) errs.push('the dialog is still open after answering a wrong password');
        if (!tile.classList.contains('tile-locked')) errs.push('a wrong password unlocked the tile anyway');
        if (bodyHasLeaked()) {
          errs.push('a wrong password leaked the real text into the DOM');
        }
        if ((window.__SMOKE_CALLS__ || []).includes('copy_text')) {
          errs.push('a wrong password still let the entry reach the clipboard');
        }

        // The right password unlocks it and the click that started this now goes
        // through as a real copy.
        clickTile(tile);
        asked = false;
        for (let i = 0; i < 40; i++) { if (visible(cm)) { asked = true; break; } await sleep(50); }
        if (!asked) {
          errs.push('a second click on the still-locked tile did not ask again');
        } else {
          document.getElementById('confirm-input').value = 'right';
          document.getElementById('confirm-ok').click();
          await sleep(400);
          const freshTile = document.querySelector('.tile[data-id=\\"psecret\\"]');
          if (!freshTile || freshTile.classList.contains('tile-locked')) {
            errs.push('the right password did not unlock the tile');
          }
          if (window.__LAST_COPY__ !== 'REAL_TEXT_MARKER') {
            errs.push('unlocking did not copy the real text: ' + JSON.stringify(window.__LAST_COPY__));
          }

          // ---- Ablauf: the idle timeout drops the key; nothing tells this window, so
          // the relock timer (status remaining_secs + 1 s) must bring the bar back ----
          if (freshTile) {
            await sleep(5200);
            const after = document.querySelector('.tile[data-id=\\"psecret\\"]');
            if (!after || !after.classList.contains('tile-locked')) {
              errs.push('the tile stayed unlocked after the vault timeout ran out');
            }
            if (bodyHasLeaked()) errs.push('the real text stayed in the DOM after the vault timeout');
            if (!(window.__SMOKE_CALLS__ || []).includes('secret_vault_status')) {
              errs.push('the relock timer never asked the vault for its remaining time');
            }
          }
        }
      }
    }
  } catch (e) { errs.push('probe: ' + e.message); }
  clearInterval(beat);
  const pre = document.createElement('pre');
  pre.id = 'SMOKE';
  pre.textContent = JSON.stringify(errs);
  document.body.appendChild(pre);
})();
</script>
"""


# Recovery file for the confidential vault: the offer after a first setup and after an
# unlock of an older vault, the unlock with a file, and a recovery file that does not fit.
# One boot per scenario (SCENARIO is replaced below); the stub only models the answers.
SECRET_RECOVERY_PROBE = """
<script>
(async () => {
  const SCENARIO = '__SCENARIO__';
  const errs = [];
  const sleep = (ms) => new Promise(r => setTimeout(r, ms));
  const beat = setInterval(() => {
    document.documentElement.style.setProperty('--secret-tick', String(Date.now()));
    document.body.getBoundingClientRect();
  }, 40);
  const visible = (el) => !!el && !el.classList.contains('hidden');
  const calls = () => window.__SMOKE_CALLS__ || [];
  const waitFor = async (fn) => { for (let i = 0; i < 60; i++) { if (fn()) return true; await sleep(50); } return false; };
  const clickTile = (el) => {
    const r = el.getBoundingClientRect();
    const x = r.left + r.width / 2, y = r.top + r.height / 2;
    el.dispatchEvent(new PointerEvent('pointerdown', { bubbles: true, button: 0, clientX: x, clientY: y }));
    window.dispatchEvent(new PointerEvent('pointerup', { bubbles: true, button: 0, clientX: x, clientY: y }));
  };
  try {
    const cm = document.getElementById('confirm-modal');
    for (let i = 0; i < 80 && !visible(cm); i++) await sleep(100);
    if (visible(cm)) { document.getElementById('confirm-cancel').click(); await sleep(300); }
    const tile = document.querySelector('.tile[data-id=\\"psecret\\"]');
    if (!tile) throw new Error('no confidential tile');
    const title = () => document.getElementById('confirm-title').textContent.trim();
    const alt = document.getElementById('confirm-alt');
    const field = document.getElementById('confirm-input');
    const raw = (txt) => !txt || /^(secret|backup|err)[A-Z]/.test(txt);
    if (SCENARIO === 'card') {
      // The backup page keeps a button for saving the recovery file again, at any time.
      document.getElementById('gear').click();
      await sleep(300);
      document.getElementById('settings-backup-btn').click();
      await sleep(500);
      const btn = document.getElementById('backup-recovery-save');
      if (!btn) {
        errs.push('the backup page has no recovery file button although the vault is set up');
      } else {
        if (!btn.closest('.backup-bind-card')) errs.push('the recovery file button is outside its card');
        if (raw(btn.textContent.trim())) errs.push('the recovery file button is empty or a raw key');
        const info = btn.closest('.backup-bind-card').querySelector('.modal-hint');
        if (!info || raw(info.textContent.trim())) errs.push('the recovery file card has no explanation');
        btn.click();
        // The vault is locked: it asks for the password first, then saves the file.
        if (!(await waitFor(() => visible(cm)))) {
          errs.push('saving the recovery file from the backup page did not ask for the locked vault password');
        } else {
          field.value = 'right';
          document.getElementById('confirm-ok').click();
          await sleep(500);
          if (visible(cm)) errs.push('the backup page offered a second recovery dialog after the unlock');
          if (!calls().includes('secret_recovery_save')) errs.push('the backup page button did not save a recovery file');
          const sentSave = (window.__SMOKE_ARGS__ || []).find((c) => c[0] === 'secret_recovery_save');
          if (!sentSave || !sentSave[1] || sentSave[1].password !== 'right') errs.push('the recovery save did not carry the typed vault password');
          await sleep(300);
          const when = document.getElementById('backup-recovery-date');
          if (!when || !/[0-9]{2}/.test(when.textContent) || raw(when.textContent.trim())) errs.push('the backup card does not show when the recovery file was saved');
          // Renewing the vault key sits in the same card, asks for the password, and a password
          // under the minimum gets a new one chosen before the key is replaced.
          const renew = document.getElementById('backup-vault-renew');
          if (!renew) {
            errs.push('the backup page has no renew vault key button');
          } else {
            if (!renew.closest('.backup-bind-card')) errs.push('the renew button is outside the recovery card');
            if (raw(renew.textContent.trim())) errs.push('the renew button is empty or a raw key');
            const rinfo = document.getElementById('backup-renew-info');
            if (!rinfo || raw(rinfo.textContent.trim())) errs.push('the renew button has no explanation');
            renew.click();
            if (!(await waitFor(() => visible(cm)))) {
              errs.push('renewing the vault key did not ask for the vault password');
            } else {
              if (raw(title())) errs.push('the renew dialog has no title');
              field.value = 'right';
              document.getElementById('confirm-ok').click();
              if (!(await waitFor(() => visible(cm) && !!document.getElementById('confirm-input2') && !document.getElementById('confirm-input2').closest('.hidden')))) {
                errs.push('a password under the minimum was not asked for a new one when renewing');
              } else {
                const fill = (el, v) => { el.value = v; el.dispatchEvent(new Event('input', { bubbles: true })); };
                fill(field, 'renewed-vault-password');
                fill(document.getElementById('confirm-input2'), 'renewed-vault-password');
                await sleep(80);
                document.getElementById('confirm-ok').click();
                await sleep(600);
                const renews = (window.__SMOKE_ARGS__ || []).filter((c) => c[0] === 'secret_vault_renew');
                const last = renews[renews.length - 1];
                if (!last || !last[1] || last[1].password !== 'right' || last[1].newPassword !== 'renewed-vault-password') errs.push('the renewal did not carry the password and the new one');
                if (visible(cm)) errs.push('the renewal asked another question after the new password');
              }
            }
          }
        }
      }
    } else {
    clickTile(tile);
    if (!(await waitFor(() => visible(cm)))) throw new Error('no password dialog');

    if (SCENARIO === 'offer') {
      if (visible(alt)) errs.push('the unlock dialog offers the recovery file although none was saved');
      field.value = 'right';
      const unlockTitle = title();
      document.getElementById('confirm-ok').click();
      await sleep(150);
      if (!(await waitFor(() => visible(cm) && title() !== unlockTitle))) {
        errs.push('an older vault without a recovery file was not offered one after unlocking');
      } else {
        if (raw(title())) errs.push('the offer title is empty or a raw key: ' + title());
        if (raw(document.getElementById('confirm-msg').textContent.trim())) errs.push('the offer text is empty or a raw key');
        if (raw(document.getElementById('confirm-cancel').textContent.trim())) errs.push('the not-now label is empty or a raw key');
        document.getElementById('confirm-cancel').click();
        await sleep(400);
      }
      if (!calls().includes('secret_recovery_offered')) errs.push('declining the offer did not note that it was shown');
      if (calls().includes('secret_recovery_save')) errs.push('declining the offer still saved a recovery file');
      if (window.__LAST_COPY__ !== 'REAL_TEXT_MARKER') errs.push('the unlock the offer followed did not carry on to the copy');
    } else if (SCENARIO === 'setup') {
      const fill = (el, v) => { el.value = v; el.dispatchEvent(new Event('input', { bubbles: true })); };
      const okBtn = document.getElementById('confirm-ok');
      const cb = document.getElementById('confirm-cb-understand');
      if (cb) cb.click();
      fill(field, 'newpw');
      await sleep(80);
      if (!okBtn.disabled) errs.push('the vault setup accepts a password under 15 characters');
      const again = document.getElementById('confirm-input2');
      if (!again || again.closest('.hidden')) errs.push('the vault setup has no repeat field');
      fill(field, 'a-new-vault-password');
      fill(again, 'a-new-vault-passworX');
      await sleep(80);
      if (!okBtn.disabled) errs.push('the vault setup accepts a repeat that differs');
      fill(again, 'a-new-vault-password');
      await sleep(80);
      if (okBtn.disabled) errs.push('the vault setup rejects a matching 15 character password');
      const setupTitle = title();
      document.getElementById('confirm-ok').click();
      await sleep(150);
      if (!(await waitFor(() => visible(cm) && title() !== setupTitle))) {
        errs.push('a new vault was not offered a recovery file');
      } else {
        document.getElementById('confirm-ok').click();
        await sleep(400);
        if (!calls().includes('secret_recovery_save')) errs.push('accepting the offer did not save a recovery file');
        const toastText = document.getElementById('toast').textContent.trim();
        if (raw(toastText)) errs.push('no saved notice after the recovery file: ' + toastText);
      }
    } else {
      if (!visible(alt)) {
        errs.push('the unlock dialog has no recovery file choice although one was saved');
      } else {
        if (raw(alt.textContent.trim())) errs.push('the recovery file choice is empty or a raw key');
        const unlockTitle = title();
        alt.click();
        await sleep(150);
        if (!(await waitFor(() => visible(cm) && title() !== unlockTitle))) {
          errs.push('the recovery file choice opened no new password dialog');
        } else {
          if (!visible(document.getElementById('confirm-input-row'))) errs.push('the new password dialog has no field');
          if (field.type !== 'password') errs.push('the new password field is not masked');
          const fill = (el, v) => { el.value = v; el.dispatchEvent(new Event('input', { bubbles: true })); };
          const again = document.getElementById('confirm-input2');
          if (!again || again.closest('.hidden')) errs.push('the new password dialog has no repeat field');
          fill(field, 'brandnew-password-1');
          fill(again, 'brandnew-password-1');
          await sleep(80);
          document.getElementById('confirm-ok').click();
          await sleep(500);
          const sent = (window.__SMOKE_ARGS__ || []).find((c) => c[0] === 'secret_recovery_unlock');
          if (!sent || !sent[1] || sent[1].newPassword !== 'brandnew-password-1') errs.push('the recovery unlock did not get the new password');
          const now = document.querySelector('.tile[data-id=\\"psecret\\"]');
          const toastText = document.getElementById('toast').textContent.trim();
          if (SCENARIO === 'file') {
            if (!now || now.classList.contains('tile-locked')) errs.push('the recovery file did not unlock the tile');
            if (raw(toastText)) errs.push('no notice after the recovery unlock: ' + toastText);
            // The key itself is unchanged by a reset: renewing it is offered once, and can be declined.
            if (!visible(cm) || raw(title())) {
              errs.push('the recovery unlock did not offer to renew the vault key');
            } else {
              document.getElementById('confirm-cancel').click();
              await sleep(200);
              if (visible(cm)) errs.push('declining the renewal offer left a dialog open');
              if ((window.__SMOKE_ARGS__ || []).some((c) => c[0] === 'secret_vault_renew')) errs.push('declining the renewal offer renewed the vault anyway');
            }
          } else {
            if (!now || !now.classList.contains('tile-locked')) errs.push('a recovery file that does not fit unlocked the tile');
            if (raw(toastText) || !/recovery/i.test(toastText)) errs.push('a wrong recovery file shows no recovery message: ' + toastText);
          }
        }
      }
    }
    }
  } catch (e) { errs.push('probe: ' + e.message); }
  clearInterval(beat);
  const pre = document.createElement('pre');
  pre.id = 'SMOKE';
  pre.textContent = JSON.stringify(errs);
  document.body.appendChild(pre);
})();
</script>
"""


# 443: a crash draft found at the next start offers to restore it exactly
# once; declining discards it right away, and a later ordinary editor open
# must never ask about it again (the offer is a one-time boot check, not tied
# to openModal).
EDITOR_DRAFT_PROBE = """
<script>
window.__EDITOR_DRAFT_FIXTURE__ = {
  promptId: "neu",
  name: "",
  text: "Recovered body text that should show up in the preview.",
  variants: "[]",
  updatedAt: Math.floor(Date.now() / 1000) - 120,
};
(async () => {
  const errs = [];
  const sleep = (ms) => new Promise(r => setTimeout(r, ms));
  const calls = () => (window.__SMOKE_CALLS__ = window.__SMOKE_CALLS__ || []);
  try {
    const cm = document.getElementById('confirm-modal');
    // Earlier boot dialogs (the store-takeover offer, an unsealed-store
    // warning) can show first -- dismiss whichever of those come up until the
    // recovery question itself, identified by its own title, appears.
    let shown = false;
    for (let i = 0; i < 60 && !shown; i++) {
      await sleep(300);
      if (cm.classList.contains('hidden')) continue;
      const title = document.getElementById('confirm-title').textContent;
      if (/restore/i.test(title)) { shown = true; break; }
      document.getElementById('confirm-cancel').click();
    }
    if (!shown) {
      errs.push('443: no recovery question appeared for a found draft');
    } else {
      const title = document.getElementById('confirm-title').textContent.trim();
      const msg = document.getElementById('confirm-msg').textContent.trim();
      if (!/restore/i.test(title)) errs.push('443: recovery dialog title does not read as a restore question: ' + title);
      if (!msg.includes('Recovered body text')) errs.push('443: recovery dialog does not preview the draft text: ' + msg);
      const loadCalls = calls().filter((c) => c === 'load_editor_draft').length;
      if (loadCalls !== 1) errs.push('443: load_editor_draft was called ' + loadCalls + ' times at boot, expected exactly once');

      document.getElementById('confirm-alt').click(); // Discard: the explicit decline (a plain dismiss keeps the draft)
      await sleep(200);
      if (!cm.classList.contains('hidden')) errs.push('443: declining the recovery question left it open');
      if (!calls().includes('discard_editor_draft')) errs.push('443: declining the recovery question never discarded the draft');

      // An ordinary editor open right afterward must never ask again.
      const input = document.getElementById('input');
      const save = document.getElementById('save');
      input.value = 'A fresh prompt typed after declining the draft.';
      input.dispatchEvent(new Event('input', { bubbles: true }));
      save.click();
      await sleep(200);
      const modal = document.getElementById('modal');
      if (modal.classList.contains('hidden')) errs.push('443: the editor did not open for the fresh prompt');
      if (!cm.classList.contains('hidden')) errs.push('443: opening the editor normally re-asked the recovery question');
      document.getElementById('modal-close-x').click();
      await sleep(200);
      if (!cm.classList.contains('hidden')) {
        // The ordinary discard-confirmation for a still-open create modal --
        // unrelated to the recovery question, just closing it out cleanly.
        document.getElementById('confirm-ok').click();
        await sleep(150);
      }
    }
  } catch (e) { errs.push('443 probe: ' + e.message); }
  const pre = document.createElement('pre');
  pre.id = 'SMOKE';
  pre.textContent = JSON.stringify(errs);
  document.body.appendChild(pre);
})();
</script>
"""


# The composer text survives a restart: a kept draft lands back in the empty
# bottom field at boot, every edit is written shortly after typing stops, and
# emptying the field (its clear button) removes the draft.
COMPOSER_DRAFT_PROBE = """
<script>
window.__COMPOSER_DRAFT_FIXTURE__ = "Kept composer text\\nsecond line";
(async () => {
  const errs = [];
  const sleep = (ms) => new Promise(r => setTimeout(r, ms));
  const writes = () => (window.__SMOKE_ARGS__ || []).filter((c) => c[0] === 'save_composer_draft').map((c) => c[1].text);
  try {
    const input = document.getElementById('input');
    const save = document.getElementById('save');
    let restored = false;
    for (let i = 0; i < 40 && !restored; i++) { await sleep(150); restored = input.value === window.__COMPOSER_DRAFT_FIXTURE__; }
    if (!restored) errs.push('the kept composer text was not restored at boot: ' + JSON.stringify(input.value));
    if (save.disabled) errs.push('the save button stays disabled for a restored composer text');
    if (writes().length) errs.push('restoring the composer text wrote it straight back: ' + JSON.stringify(writes()));

    input.value = 'Edited composer text';
    input.dispatchEvent(new Event('input', { bubbles: true }));
    await sleep(100);
    if (writes().length) errs.push('the composer draft was written before typing paused');
    let last = null;
    for (let i = 0; i < 20 && last !== 'Edited composer text'; i++) { await sleep(100); last = writes().slice(-1)[0]; }
    if (last !== 'Edited composer text') errs.push('an edit was not saved as the composer draft: ' + JSON.stringify(writes()));

    const clear = input.parentNode.querySelector('.clear-btn');
    if (!clear) errs.push('the composer has no clear button');
    else {
      clear.click();
      let gone = false;
      for (let i = 0; i < 20 && !gone; i++) { await sleep(100); gone = writes().slice(-1)[0] === ''; }
      if (!gone) errs.push('clearing the composer did not remove the draft: ' + JSON.stringify(writes()));
    }
  } catch (e) { errs.push('composer probe: ' + e.message); }
  const pre = document.createElement('pre');
  pre.id = 'SMOKE';
  pre.textContent = JSON.stringify(errs);
  document.body.appendChild(pre);
})();
</script>
"""


# A chain with a confidential step after the vault has locked again: any change to the chain asks
# for the password before the block is written; declined, the clipboard stays as it is.
CHAIN_LOCK_PROBE = """
<script>
(async () => {
  const errs = [];
  const sleep = (ms) => new Promise(r => setTimeout(r, ms));
  const beat = setInterval(() => {
    document.documentElement.style.setProperty('--secret-tick', String(Date.now()));
    document.body.getBoundingClientRect();
  }, 40);
  const visible = (el) => !!el && !el.classList.contains('hidden');
  const clickTile = (id) => {
    const el = document.querySelector('.tile[data-id=\\"' + id + '\\"]');
    const r = el.getBoundingClientRect();
    const x = r.left + r.width / 2, y = r.top + r.height / 2;
    el.dispatchEvent(new PointerEvent('pointerdown', { bubbles: true, button: 0, clientX: x, clientY: y }));
    window.dispatchEvent(new PointerEvent('pointerup', { bubbles: true, button: 0, clientX: x, clientY: y }));
  };
  const writes = () => (window.__SMOKE_ARGS__ || []).filter(([cmd]) => cmd === 'copy_text').map(([, a]) => a);
  const rows = () => [...document.querySelectorAll('#chain-overview .chain-ov-row')];
  const moveFirst = () => rows()[0].dispatchEvent(
    new KeyboardEvent('keydown', { key: 'ArrowRight', altKey: true, bubbles: true, cancelable: true }));
  try {
    const cm = document.getElementById('confirm-modal');
    const asks = async () => { for (let i = 0; i < 40; i++) { if (visible(cm)) return true; await sleep(50); } return false; };
    const answer = async (pw) => {
      if (pw === null) document.getElementById('confirm-cancel').click();
      else { document.getElementById('confirm-input').value = pw; document.getElementById('confirm-ok').click(); }
      await sleep(500);
    };
    for (let i = 0; i < 80 && !visible(cm); i++) await sleep(100);
    if (visible(cm)) await answer(null);

    document.getElementById('chain-btn').click();
    await sleep(200);
    clickTile('p0');
    await sleep(500);
    if (visible(cm)) errs.push('a chain without a confidential step asked for the password');
    clickTile('psecret');
    if (!await asks()) errs.push('picking a locked confidential step asked nothing');
    await answer('right');
    if (rows().length !== 2) errs.push('the chain does not hold both steps: ' + rows().length);
    if (writes().length !== 2 || writes()[1].secret !== true) errs.push('the block with a confidential step was not copied as secret: ' + JSON.stringify(writes()));

    await sleep(3500); // the stub locks the vault again
    const before = writes().length;
    moveFirst();
    if (!await asks()) errs.push('moving a step after the lock asked nothing');
    if (writes().length !== before) errs.push('the block was written while the vault is locked');
    // Pasting the password is not a paste of the chain.
    document.getElementById('confirm-input').dispatchEvent(
      new KeyboardEvent('keydown', { key: 'v', ctrlKey: true, bubbles: true }));
    if (!document.getElementById('chain-btn').classList.contains('active')) errs.push('pasting into the password field ended the chain');
    await answer(null);
    if (rows().length !== 2) errs.push('declining the password dropped a step: ' + rows().length);
    if (writes().length !== before) errs.push('declining the password still wrote the block');

    moveFirst();
    if (!await asks()) errs.push('the next change after a declined question asked nothing');
    await answer('right');
    const fresh = writes().slice(before);
    if (fresh.length !== 1 || fresh[0].secret !== true
        || fresh[0].text !== 'Example prompt body number 1.\\n\\nREAL_TEXT_MARKER') {
      errs.push('after the password the block was not written once in the new order: ' + JSON.stringify(fresh));
    }
  } catch (e) { errs.push('probe error: ' + (e && e.stack || e)); }
  clearInterval(beat);
  const pre = document.createElement('pre'); pre.id = 'SMOKE'; pre.textContent = JSON.stringify(errs);
  document.body.appendChild(pre);
})();
</script>
"""


# The vault timing out under an open editor or compare view. SCENARIO picks what is open.
SECRET_VIEWS_PROBE = """
<script>
(async () => {
  const SCENARIO = '__SCENARIO__';
  const errs = [];
  const sleep = (ms) => new Promise(r => setTimeout(r, ms));
  const beat = setInterval(() => {
    document.documentElement.style.setProperty('--secret-tick', String(Date.now()));
    document.body.getBoundingClientRect();
  }, 40);
  const $ = (id) => document.getElementById(id);
  const visible = (el) => !!el && !el.classList.contains('hidden');
  const calls = () => window.__SMOKE_CALLS__ || [];
  const waitFor = async (fn) => { for (let i = 0; i < 80; i++) { if (fn()) return true; await sleep(100); } return false; };
  // Markup, text and field values, without the scripts that name the marker themselves.
  const readable = (mark) => {
    const clone = document.body.cloneNode(true);
    clone.querySelectorAll('script').forEach((s) => s.remove());
    return clone.innerHTML.includes(mark)
      || [...document.querySelectorAll('input, textarea')].some((f) => f.value.includes(mark));
  };
  const unlock = async () => { $('confirm-input').value = 'right'; $('confirm-ok').click(); await sleep(400); };
  try {
    const cm = $('confirm-modal');
    if (await waitFor(() => visible(cm))) { $('confirm-cancel').click(); await sleep(300); }
    const open = async () => {
      window.__FIRE__('edit-prompt', 'psecret');
      if (await waitFor(() => visible(cm))) await unlock();
      if (!(await waitFor(() => visible($('modal'))))) throw new Error('the editor did not open');
    };
    if (SCENARIO === 'compare') {
      await open();
      $('modal-close-x').click();
      await sleep(300);
      $('library-btn').click();
      await sleep(400);
      $('library-select-btn').click();
      await sleep(200);
      document.querySelector('#library-list [data-id="psecret"]').click();
      await sleep(100);
      [...document.querySelectorAll('#library-list [data-id]')].find((r) => r.dataset.id !== 'psecret').click();
      await sleep(100);
      $('lib-batch-compare').click();
      if (!(await waitFor(() => visible($('compare-modal'))))) throw new Error('the compare view did not open');
      if (!readable('REAL_TEXT_MARKER')) errs.push('the compare view does not show the text at all');
      await sleep(4500);
      if (visible($('compare-modal'))) errs.push('the compare view stayed open after the vault locked');
      if ($('compare-body').textContent.includes('REAL_TEXT_MARKER')) errs.push('the closed compare view still holds the text');
    } else if (SCENARIO === 'clean') {
      await open();
      await sleep(4500);
      if (visible($('modal'))) errs.push('an unchanged editor stayed open after the vault locked');
      if (visible(cm)) errs.push('closing the unchanged editor asked a question');
    } else {
      await open();
      const text = $('modal-text'), notes = $('modal-notes-text');
      text.value = 'REAL_TEXT_MARKER UNSAVED_EDIT';
      text.dispatchEvent(new Event('input', { bubbles: true }));
      notes.value = 'UNSAVED_NOTE';
      await sleep(4500);
      if (!visible($('modal'))) throw new Error('an editor with unsaved edits was closed by the lock');
      if (!visible($('modal-lock'))) errs.push('no lock face over the editor');
      for (const mark of ['REAL_TEXT_MARKER', 'UNSAVED_EDIT', 'UNSAVED_NOTE']) {
        if (readable(mark)) errs.push('still readable while locked: ' + mark);
      }
      if (text.getBoundingClientRect().height || $('modal-confirm').getBoundingClientRect().height) errs.push('fields or Save are still shown while locked');
      // Closing asks without offering to save, and Keep editing keeps everything.
      $('modal-close-x').click();
      if (!(await waitFor(() => visible(cm)))) errs.push('closing a locked editor with edits dropped them without a question');
      else {
        if (visible($('confirm-alt'))) errs.push('the question over a locked editor still offers to save');
        $('confirm-cancel').click();
        await sleep(300);
      }
      text.dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', ctrlKey: true, bubbles: true }));
      await sleep(300);
      if (calls().includes('update_prompt')) errs.push('a locked editor was saved');
      if ($('modal-unlock')) {
        $('modal-unlock').click();
        if (!(await waitFor(() => visible(cm)))) errs.push('the unlock button asks for no password');
        else await unlock();
        if (text.value !== 'REAL_TEXT_MARKER UNSAVED_EDIT' || notes.value !== 'UNSAVED_NOTE') {
          errs.push('the unsaved edit did not come back: ' + JSON.stringify([text.value, notes.value]));
        }
        if (visible($('modal-lock'))) errs.push('the lock face stayed after unlocking');
      }
    }
  } catch (e) { errs.push('probe: ' + e.message); }
  clearInterval(beat);
  const pre = document.createElement('pre');
  pre.id = 'SMOKE';
  pre.textContent = JSON.stringify(errs);
  document.body.appendChild(pre);
})();
</script>
"""
