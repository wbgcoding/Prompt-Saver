"""Single-boot probes for what only shows during startup: the store-sealing warning, the first-run tour, the settings-write failure, the update question and the data-folder notices."""


# A DPAPI failure makes the backend write the store in plaintext instead of
# refusing the save. That used to be reported in the error log and nowhere else.
# The same page is booted twice: once with the backend reporting a sealed store,
# once unsealed, and the run asserts BOTH directions: the warning appears when it
# should, and leaves nothing behind (no leftover box, no empty gap in the settings
# page) when it should not.
SEAL_PROBE = """
<script>
(async () => {
  const errs = [];
  const sleep = (ms) => new Promise(r => setTimeout(r, ms));
  const unsealed = window.__STORE_SEALED__ === false;
  const which = unsealed ? 'unsealed: ' : 'sealed: ';
  // Same reason the main probe keeps one: a quiet headless frame stops painting,
  // and the startup dialogs hang off a nested requestAnimationFrame.
  const beat = setInterval(() => {
    document.documentElement.style.setProperty('--seal-tick', String(Date.now()));
    document.body.getBoundingClientRect();
  }, 40);
  const visible = (el) => !!el && !el.classList.contains('hidden');
  try {
    const cm = document.getElementById('confirm-modal');
    // The portable take-over offer opens first on every launch (the stub always
    // offers one). Dismiss it, then watch for whatever the app shows next.
    for (let i = 0; i < 80 && !visible(cm); i++) await sleep(100);
    if (!visible(cm)) {
      errs.push(which + 'startup stalled before any dialog opened');
    } else {
      document.getElementById('confirm-cancel').click();
      await sleep(300);
    }
    // The seal warning is the one-button variant (infoDialog), which is what tells
    // it apart from the two-button take-over offer without reading any text.
    let warned = false;
    for (let i = 0; i < 60; i++) {
      if (visible(cm) && !visible(document.getElementById('confirm-cancel'))) { warned = true; break; }
      await sleep(50);
    }
    if (unsealed && !warned) errs.push(which + 'no warning was shown for an unencrypted store');
    if (!unsealed && warned) errs.push(which + 'a warning was shown although the store is sealed');
    if (warned) {
      const title = document.getElementById('confirm-title').textContent.trim();
      const msg = document.getElementById('confirm-msg').textContent.trim();
      const icon = document.getElementById('confirm-icon');
      if (!title) errs.push(which + 'the warning has no title');
      if (/^storeUnsealed/.test(title) || /^storeUnsealed/.test(msg)) {
        errs.push(which + 'the warning renders a raw i18n key: ' + title + ' / ' + msg);
      }
      // Two paragraphs: what happened, then what helps.
      if (!msg.includes('\\n\\n')) errs.push(which + 'the warning does not say what helps');
      if (!visible(icon) || !icon.querySelector('svg')) errs.push(which + 'the warning has no icon');
      // The way out: an encrypted manual backup does not depend on DPAPI at all,
      // so the dialog offers to make one right now instead of only explaining.
      const alt = document.getElementById('confirm-alt');
      if (!visible(alt)) {
        errs.push(which + 'the warning offers no way to back up now');
      } else {
        const altText = alt.textContent.trim();
        if (!altText || /storeUnsealed/.test(altText)) {
          errs.push(which + 'the backup button renders a raw i18n key: ' + altText);
        }
        alt.click();
        await sleep(300);
        if (!(window.__SMOKE_CALLS__ || []).includes('export_all')) {
          errs.push(which + 'the backup button did not start a backup');
        }
      }
      await sleep(400);
      // Once per session: it must not come straight back after being closed.
      if (visible(cm)) errs.push(which + 'the warning reopened after it was closed');
    }
    // ---- the permanent record in the settings dialog ------------------------
    document.getElementById('gear').click();
    await sleep(200);
    document.getElementById('expert-open').click();
    await sleep(300);
    const tabs = [...document.querySelectorAll('.expert-tab')];
    if (!tabs.length) errs.push(which + 'the expert menu shows no tabs');
    tabs[tabs.length - 1].click(); // the system tab, which holds the privacy group
    await sleep(300);
    const box = document.getElementById('expert-flags');
    const notice = box.querySelector('.expert-notice[data-notice="storeUnsealed"]');
    if (unsealed) {
      if (!notice) {
        errs.push(which + 'the privacy group carries no permanent warning row');
      } else {
        const text = notice.textContent.trim();
        if (!text) errs.push(which + 'the warning row is empty');
        if (/storeUnsealed/.test(text)) errs.push(which + 'the warning row renders a raw i18n key: ' + text);
        notice.scrollIntoView({ block: 'nearest' });
        const r = notice.getBoundingClientRect();
        if (!r.width || !r.height) errs.push(which + 'the warning row takes up no space');
        // It reports what the data is doing right now, so it must not be
        // switchable off: no control of any kind inside it.
        if (notice.querySelector('input, button, select')) {
          errs.push(which + 'the warning row offers a control to silence it');
        }
      }
    } else {
      if (notice) errs.push(which + 'a warning row is shown although the store is sealed');
      // And no hole where it would have gone: no container in the expert list
      // that occupies vertical space while holding neither text nor children.
      // Containers only - a lone <path> inside an icon is empty by nature.
      for (const el of box.querySelectorAll('div, p, section, li, label, fieldset')) {
        if (el.children.length || el.textContent.trim()) continue;
        if (el.getBoundingClientRect().height > 4) {
          errs.push(which + 'an empty box takes up space in the settings page: ' +
            (el.className || el.tagName));
          break;
        }
      }
    }
  } catch (e) { errs.push(which + 'probe: ' + e.message); }
  clearInterval(beat);
  const pre = document.createElement('pre');
  pre.id = 'SMOKE';
  pre.textContent = JSON.stringify(errs);
  document.body.appendChild(pre);
})();
</script>
"""


# 390/455: the automatic first-run open of the tour, which the main sweep above never
# exercises (the fixture ships tourSeen: true so the automatic open never interferes with
# any other check). Its own boot, same reasoning as SEAL_PROBE: the automatic open only
# ever happens once, right at startup. window.__TOUR_FIRSTRUN_MODE__ picks Finish or Skip:
# both must close the tour and write nothing but tourSeen -- the tour changes no setting.
TOUR_FIRSTRUN_PROBE = """
<script>
(async () => {
  const errs = [];
  const sleep = (ms) => new Promise(r => setTimeout(r, ms));
  const mode = window.__TOUR_FIRSTRUN_MODE__;
  const beat = setInterval(() => {
    document.documentElement.style.setProperty('--tour-fr-tick', String(Date.now()));
    document.body.getBoundingClientRect();
  }, 40);
  const visible = (el) => !!el && !el.classList.contains('hidden');
  try {
    const cm = document.getElementById('confirm-modal');
    for (let i = 0; i < 80 && !visible(cm); i++) await sleep(100);
    const tourEl = document.getElementById('tour-modal');
    // A recording saved while the start question waits: the hints come only after its dialog.
    const recEl = document.getElementById('rec-modal');
    if (mode === 'skip') recEl.classList.remove('hidden');
    if (visible(cm)) { document.getElementById('confirm-cancel').click(); await sleep(200); }
    if (mode === 'skip') {
      await sleep(3000);
      if (visible(tourEl)) errs.push(mode + ': the tour opened over the recording dialog');
      recEl.classList.add('hidden');
    }
    for (let i = 0; i < 80 && !visible(tourEl); i++) await sleep(100);
    if (!visible(tourEl)) {
      errs.push(mode + ': the tour did not open automatically with tourSeen unset');
    } else {
      const hint = document.getElementById('tour-title').textContent.trim();
      if (!hint || /^tour[A-Z]/.test(hint)) errs.push(mode + ': the first hint is empty or a raw key (' + hint + ')');
      if (!document.querySelector('.tour-target')) errs.push(mode + ': no control is highlighted by the first hint');
      if (document.querySelector('.tour-opt-row, .tour-setup-row, .tour-restore-btn, .tour-dot')) {
        errs.push(mode + ': the tour still renders a settings row or step dots');
      }
      // A dialog opened while the hints run goes first.
      window.__SMOKE_ARGS__ = [];
      recEl.classList.remove('hidden');
      await sleep(100);
      if (visible(tourEl)) errs.push(mode + ': the tour stayed over a dialog opened later');
      recEl.classList.add('hidden');
      await sleep(100);
      if (!visible(tourEl)) errs.push(mode + ': the tour did not come back after the dialog');
      if (!document.getElementById('tour-pop').contains(document.activeElement)) errs.push(mode + ': the tour came back without the focus');
      for (let i = 0; i < 2; i++) {
        document.getElementById('tour-next').click(); // to the last hint
        await sleep(100);
      }
      window.__SMOKE_ARGS__ = [];
      if (mode === 'finish') {
        document.getElementById('tour-next').click(); // last hint's button is Finish
      } else {
        document.getElementById('tour-skip').click(); // top-right Skip, no confirmation
      }
      await sleep(200);
      if (visible(tourEl)) errs.push(mode + ': the tour did not close');
      const calls = window.__SMOKE_ARGS__ || [];
      const tourSeenCall = calls.find((c) => c[0] === 'set_state' && c[1] && c[1].key === 'tourSeen');
      if (!tourSeenCall || tourSeenCall[1].value !== true) {
        errs.push(mode + ': tourSeen was not written on close');
      }
      const others = calls.filter((c) => c !== tourSeenCall && /^set_(ui_flag|state|autostart|auto_update)$/.test(c[0]));
      if (others.length) errs.push(mode + ': closing the tour wrote more than tourSeen: ' + JSON.stringify(others.map((c) => c[0])));
    }
  } catch (e) { errs.push(mode + ': probe: ' + e.message); }
  clearInterval(beat);
  const pre = document.createElement('pre');
  pre.id = 'SMOKE';
  pre.textContent = JSON.stringify(errs);
  document.body.appendChild(pre);
})();
</script>
"""


# Same idea as SEAL_PROBE just above, for the failed-write notices.
# A failed disk write is backend-only, so the probe cannot trigger a real one --
# it only proves the states the window itself can show: the startup dialog, the
# banner above the grid and the permanent settings-page row, driven by the
# persist_failures() poll the stub answers from window.__SETTINGS_WRITE_FAILED__.
WRITE_FAIL_PROBE = """
<script>
(async () => {
  const errs = [];
  const sleep = (ms) => new Promise(r => setTimeout(r, ms));
  const failed = window.__SETTINGS_WRITE_FAILED__ === true;
  const which = failed ? 'failed: ' : 'ok: ';
  const beat = setInterval(() => {
    document.documentElement.style.setProperty('--wf-tick', String(Date.now()));
    document.body.getBoundingClientRect();
  }, 40);
  const visible = (el) => !!el && !el.classList.contains('hidden');
  try {
    const cm = document.getElementById('confirm-modal');
    // The portable take-over offer opens first on every launch (the stub always
    // offers one). Dismiss it, then watch for whatever the app shows next.
    for (let i = 0; i < 80 && !visible(cm); i++) await sleep(100);
    if (!visible(cm)) {
      errs.push(which + 'startup stalled before any dialog opened');
    } else {
      document.getElementById('confirm-cancel').click();
      await sleep(300);
    }
    // The write-failed dialog is the one-button variant (infoDialog), same tell
    // apart from the two-button take-over offer as the seal warning uses.
    let warned = false;
    for (let i = 0; i < 60; i++) {
      if (visible(cm) && !visible(document.getElementById('confirm-cancel'))) { warned = true; break; }
      await sleep(50);
    }
    if (failed && !warned) errs.push(which + 'no dialog was shown for a failed settings write');
    if (!failed && warned) errs.push(which + 'a dialog was shown although the write succeeded');
    if (warned) {
      const title = document.getElementById('confirm-title').textContent.trim();
      const msg = document.getElementById('confirm-msg').textContent.trim();
      const icon = document.getElementById('confirm-icon');
      if (!title) errs.push(which + 'the dialog has no title');
      if (/^settingsWriteFailed/.test(title) || /^settingsWriteFailed/.test(msg)) {
        errs.push(which + 'the dialog renders a raw i18n key: ' + title + ' / ' + msg);
      }
      if (!visible(icon) || !icon.querySelector('svg')) errs.push(which + 'the dialog has no icon');
      document.getElementById('confirm-ok').click();
      await sleep(400);
      // Once per session: it must not come straight back after being closed.
      if (visible(cm)) errs.push(which + 'the dialog reopened after it was closed');
    }
    // ---- the banner above the grid: stays up while the database refuses writes
    const banner = document.getElementById('persist-failed-banner');
    const bannerText = (document.getElementById('persist-failed-text') || {}).textContent || '';
    if (!banner) errs.push(which + 'the page has no persist-failed banner');
    else if (failed) {
      if (!visible(banner)) errs.push(which + 'the banner is hidden although the write failed');
      if (!bannerText.trim()) errs.push(which + 'the banner is empty');
      if (/^persistBanner/.test(bannerText.trim())) errs.push(which + 'the banner renders a raw i18n key: ' + bannerText);
      if (banner.classList.contains('banner-stacked')) errs.push(which + 'the banner is not in front of the other notices');
    } else if (visible(banner)) {
      errs.push(which + 'the banner is shown although every write succeeded');
    }
    // ---- the permanent record in the settings dialog ------------------------
    document.getElementById('gear').click();
    await sleep(200);
    document.getElementById('expert-open').click();
    await sleep(300);
    const tabs = [...document.querySelectorAll('.expert-tab')];
    if (!tabs.length) errs.push(which + 'the expert menu shows no tabs');
    tabs[tabs.length - 1].click(); // the system tab, which holds the privacy group
    await sleep(300);
    const box = document.getElementById('expert-flags');
    const notice = box.querySelector('.expert-notice[data-notice="settingsWriteFailed"]');
    if (failed) {
      if (!notice) {
        errs.push(which + 'the privacy group carries no permanent warning row');
      } else {
        const text = notice.textContent.trim();
        if (!text) errs.push(which + 'the warning row is empty');
        if (/settingsWriteFailed/.test(text)) errs.push(which + 'the warning row renders a raw i18n key: ' + text);
        notice.scrollIntoView({ block: 'nearest' });
        const r = notice.getBoundingClientRect();
        if (!r.width || !r.height) errs.push(which + 'the warning row takes up no space');
        // It reports what the disk is doing right now, so it must not be
        // switchable off: no control of any kind inside it.
        if (notice.querySelector('input, button, select')) {
          errs.push(which + 'the warning row offers a control to silence it');
        }
      }
    } else {
      if (notice) errs.push(which + 'a warning row is shown although the write succeeded');
      // And no hole where it would have gone: no container in the expert list
      // that occupies vertical space while holding neither text nor children.
      for (const el of box.querySelectorAll('div, p, section, li, label, fieldset')) {
        if (el.children.length || el.textContent.trim()) continue;
        if (el.getBoundingClientRect().height > 4) {
          errs.push(which + 'an empty box takes up space in the settings page: ' +
            (el.className || el.tagName));
          break;
        }
      }
    }
  } catch (e) { errs.push(which + 'probe: ' + e.message); }
  clearInterval(beat);
  const pre = document.createElement('pre');
  pre.id = 'SMOKE';
  pre.textContent = JSON.stringify(errs);
  document.body.appendChild(pre);
})();
</script>
"""


# 838: the first-launch update question. A fresh profile (stub flag
# __UPDATE_CONSENT_TEST__) is asked before anything else; "No" stores a refusal,
# Escape stores nothing so the question comes back on the next launch. Its own
# boot per answer because the question only opens during startup.
UPDATE_CONSENT_PROBE = """
<script>
(async () => {
  // 838:
  const errs = [];
  const sleep = (ms) => new Promise(r => setTimeout(r, ms));
  const mode = window.__UPDATE_CONSENT_MODE__;
  const beat = setInterval(() => {
    document.documentElement.style.setProperty('--uc-tick', String(Date.now()));
    document.body.getBoundingClientRect();
  }, 40);
  const visible = (el) => !!el && !el.classList.contains('hidden');
  const consentCalls = () => (window.__SMOKE_ARGS__ || []).filter((c) => c[0] === 'set_update_consent');
  const checkCalls = () => (window.__SMOKE_ARGS__ || []).filter((c) => c[0] === 'run_update_check');
  try {
    const cm = document.getElementById('confirm-modal');
    // Earlier startup dialogs (the data takeover offer) are closed with Cancel
    // until the update question itself is on screen.
    for (let i = 0; i < 100; i++) {
      if (visible(cm)) {
        if (document.getElementById('confirm-title').textContent.trim() === 'Check for updates?') break;
        document.getElementById('confirm-cancel').click();
        await sleep(300);
      } else {
        await sleep(100);
      }
    }
    if (!visible(cm)) {
      errs.push('838: ' + mode + ': an unanswered profile was not asked about updates');
    } else {
      const title = document.getElementById('confirm-title').textContent.trim();
      if (!title || /updConsent/.test(title)) errs.push('838: ' + mode + ': the question title is missing or a raw key: ' + title);
      const msg = document.getElementById('confirm-msg').textContent;
      if (/updConsent/.test(msg) || msg.indexOf('{app}') >= 0 || !msg.trim()) errs.push('838: ' + mode + ': the question text is missing or unfilled: ' + msg);
      const alt = document.getElementById('confirm-alt');
      if (!visible(alt) || alt.textContent.trim() !== 'No') errs.push('838: ' + mode + ': the No button is missing: ' + (alt && alt.textContent) + ' title=' + title);
      if (consentCalls().length) errs.push('838: ' + mode + ': an answer was stored before the user chose');
      if (mode === 'no') {
        alt.click();
      } else if (mode === 'yes') {
        document.getElementById('confirm-ok').click();
      } else {
        document.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true }));
      }
      await sleep(400);
      const calls = consentCalls();
      if (mode === 'no') {
        if (calls.length !== 1 || !calls[0][1] || calls[0][1].enabled !== false) {
          errs.push('838: no: expected one set_update_consent {enabled:false}, got ' + JSON.stringify(calls));
        }
      } else if (mode === 'yes') {
        if (calls.length !== 1 || !calls[0][1] || calls[0][1].enabled !== true) {
          errs.push('838: yes: expected one set_update_consent {enabled:true}, got ' + JSON.stringify(calls));
        }
      } else if (calls.length) {
        errs.push('838: escape: Escape stored an answer: ' + JSON.stringify(calls));
      }
      if (visible(cm)) errs.push('838: ' + mode + ': the question stayed open after the answer');
      // Yes starts the first check right away, exactly once; No and Escape never go online.
      const nChecks = checkCalls().length;
      if (mode === 'yes' && nChecks !== 1) errs.push('838: yes: expected exactly one run_update_check, got ' + nChecks);
      if (mode !== 'yes' && nChecks) errs.push('838: ' + mode + ': an update check ran without a yes: ' + nChecks);
    }
  } catch (e) { errs.push('838: probe: ' + e.message); }
  clearInterval(beat);
  const pre = document.createElement('pre');
  pre.id = 'SMOKE';
  pre.textContent = JSON.stringify(errs);
  document.body.appendChild(pre);
})();
</script>
"""


# The data-folder lock: while another machine's lock is fresh, the app opens
# read-only and says so in a persistent line in the window itself, not only in
# the expert menu -- a user who never opens the expert menu still has to see
# it. Same two-boot shape as the settings-write-failure pair above.
DATA_DIR_READONLY_PROBE = """
<script>
(async () => {
  const errs = [];
  const sleep = (ms) => new Promise(r => setTimeout(r, ms));
  const readOnly = window.__DATA_DIR_READONLY__ === true;
  const which = readOnly ? 'read-only: ' : 'writable: ';
  const beat = setInterval(() => {
    document.documentElement.style.setProperty('--ddro-tick', String(Date.now()));
    document.body.getBoundingClientRect();
  }, 40);
  const visible = (el) => !!el && !el.classList.contains('hidden');
  try {
    const cm = document.getElementById('confirm-modal');
    for (let i = 0; i < 80 && !visible(cm); i++) await sleep(100);
    if (visible(cm)) {
      document.getElementById('confirm-cancel').click();
      await sleep(300);
    }
    // ---- the persistent line in the window itself --------------------------
    for (let i = 0; i < 40; i++) {
      const b = document.getElementById('data-dir-readonly-banner');
      if (readOnly ? visible(b) : true) break;
      await sleep(50);
    }
    const banner = document.getElementById('data-dir-readonly-banner');
    if (readOnly) {
      if (!visible(banner)) {
        errs.push(which + 'no persistent banner shown although the folder is read-only');
      } else {
        const text = document.getElementById('data-dir-readonly-text').textContent.trim();
        if (!text) errs.push(which + 'the banner is empty');
        if (/dataDirReadOnly/.test(text)) errs.push(which + 'the banner renders a raw i18n key: ' + text);
        if (!text.includes('OTHER-PC')) errs.push(which + 'the banner does not name the other machine: ' + text);
      }
    } else if (visible(banner)) {
      errs.push(which + 'the banner is shown although this machine owns the lock');
    }
    // ---- the permanent record in the settings dialog ------------------------
    document.getElementById('gear').click();
    await sleep(200);
    document.getElementById('expert-open').click();
    await sleep(300);
    const tabs = [...document.querySelectorAll('.expert-tab')];
    if (!tabs.length) errs.push(which + 'the expert menu shows no tabs');
    tabs[tabs.length - 1].click(); // the system tab, which holds this notice
    await sleep(300);
    const box = document.getElementById('expert-flags');
    const notice = box.querySelector('.expert-notice[data-notice="dataDirReadOnly"]');
    if (readOnly && !notice) {
      errs.push(which + 'the system group carries no read-only warning row');
    } else if (!readOnly && notice) {
      errs.push(which + 'a read-only warning row is shown although this machine owns the lock');
    }
  } catch (e) { errs.push(which + 'probe: ' + e.message); }
  clearInterval(beat);
  const pre = document.createElement('pre');
  pre.id = 'SMOKE';
  pre.textContent = JSON.stringify(errs);
  document.body.appendChild(pre);
})();
</script>
"""


DATA_DIR_UNREACHABLE_PROBE = """
<script>
(async () => {
  const errs = [];
  const sleep = (ms) => new Promise(r => setTimeout(r, ms));
  const beat = setInterval(() => {
    document.documentElement.style.setProperty('--ddun-tick', String(Date.now()));
    document.body.getBoundingClientRect();
  }, 40);
  const visible = (el) => !!el && !el.classList.contains('hidden');
  try {
    const cm = document.getElementById('confirm-modal');
    for (let i = 0; i < 80 && !visible(cm); i++) await sleep(100);
    if (visible(cm)) { document.getElementById('confirm-cancel').click(); await sleep(300); }
    const banner = document.getElementById('data-dir-unreachable-banner');
    for (let i = 0; i < 40 && !visible(banner); i++) await sleep(50);
    const want = window.__DATA_DIR_UNREACHABLE__;
    if (!want) {
      if (visible(banner)) errs.push('unreachable: banner shown although the folder was reached');
    } else if (!visible(banner)) {
      errs.push('unreachable: no banner although the data folder could not be reached');
    } else {
      const text = document.getElementById('data-dir-unreachable-text').textContent.trim();
      if (/dataDirUnreachable/.test(text)) errs.push('unreachable: raw i18n key: ' + text);
      if (!text.includes(want)) errs.push('unreachable: the banner does not name the folder: ' + text);
      if (banner.classList.contains('banner-stacked')) errs.push('unreachable: the banner is stacked away behind another');
    }
  } catch (e) { errs.push('unreachable: probe: ' + e.message); }
  clearInterval(beat);
  const pre = document.createElement('pre');
  pre.id = 'SMOKE';
  pre.textContent = JSON.stringify(errs);
  document.body.appendChild(pre);
})();
</script>
"""


UPDATE_INTERVAL_PROBE = """
<script>
(async () => {
  const errs = [];
  const sleep = (ms) => new Promise(r => setTimeout(r, ms));
  try {
    const cm = document.getElementById('confirm-modal');
    for (let i = 0; i < 80 && cm.classList.contains('hidden'); i++) await sleep(100);
    if (!cm.classList.contains('hidden')) { document.getElementById('confirm-cancel').click(); await sleep(300); }

    document.getElementById('gear').click();
    await sleep(150);

    // 646: the Auto update switch alone turns checks off and nothing here asks the
    // backend to check for an update. There is no interval list any more.
    {
      const sw = document.getElementById('opt-autoupdate');
      const argsOf = (cmd) => (window.__SMOKE_ARGS__ || []).filter((c) => c[0] === cmd);
      const checks = () => (window.__SMOKE_CALLS__ || []).filter((c) => c === 'check_update' || c === 'run_update_check').length;
      const checksBefore = checks();
      if (document.getElementById('opt-update-interval')) errs.push('646: the update interval select is still in Settings');
      if (!sw.checked) errs.push('646: Auto update should default to on');
      sw.checked = false;
      sw.dispatchEvent(new Event('change', { bubbles: true }));
      await sleep(100);
      if (!argsOf('set_auto_update').some((c) => c[1].enabled === false)) errs.push('646: switching Auto update off did not store it');
      sw.checked = true;
      sw.dispatchEvent(new Event('change', { bubbles: true }));
      await sleep(100);
      if (!argsOf('set_auto_update').some((c) => c[1].enabled === true)) errs.push('646: switching Auto update on did not store it');
      if (checks() !== checksBefore) errs.push('646: changing the update setting made a check_update or run_update_check call');
    }

    // 646-result: a manual check shows a spinner for at least 600 ms and then one result line under the version row.
    {
      const btn = document.getElementById('update-btn');
      const res = document.getElementById('update-result');
      const ver = document.getElementById('update-version');
      const toastBox = document.getElementById('toast');
      if (!btn || !res) errs.push('646-result: the check button or the result line is missing');
      else {
        const realCheck = window.__STUB_RESULTS__.check_update;
        const realDelay = window.__STUB_DELAY_MS__;
        const busy = () => btn.classList.contains('is-busy') && btn.getAttribute('aria-busy') === 'true';
        const verBefore = ver.textContent;
        window.__STUB_RESULTS__.check_update = () => ({ available: false });
        window.__STUB_DELAY_MS__ = { check_update: 50 };
        if (!res.classList.contains('hidden')) errs.push('646-result: the result line is visible before any check');
        btn.click();
        await sleep(20);
        if (!busy()) errs.push('646-result: the button shows no busy state right after the click');
        const callsA = (window.__SMOKE_CALLS__ || []).filter((c) => c === 'check_update').length;
        btn.click();
        await sleep(280);
        if ((window.__SMOKE_CALLS__ || []).filter((c) => c === 'check_update').length !== callsA) errs.push('646-result: a click while busy started a second check');
        if (!busy()) errs.push('646-result: the busy state ended before 300 ms');
        await sleep(420);
        if (busy()) errs.push('646-result: the busy state is still on at 700 ms');
        if (res.classList.contains('hidden') || !/[0-9]/.test(res.textContent) || /updateResult/.test(res.textContent)) {
          errs.push('646-result: no readable result line with the time: ' + res.textContent);
        }
        if (ver.textContent !== verBefore) errs.push('646-result: the version label changed from ' + verBefore + ' to ' + ver.textContent);
        // A failing check shows the error in the result line, not in a toast.
        window.__STUB_RESULTS__.check_update = () => { throw 'update check failed'; };
        toastBox.textContent = '';
        btn.click();
        await sleep(750);
        if (!res.classList.contains('update-result-error') || res.classList.contains('hidden')) errs.push('646-result: a failed check shows no error line');
        if (!res.textContent.trim() || /errUpdate/.test(res.textContent)) errs.push('646-result: the error line is empty or a raw key: ' + res.textContent);
        if (toastBox.textContent.trim()) errs.push('646-result: a failed check also raised a toast: ' + toastBox.textContent);
        // A good check afterwards clears the error look.
        window.__STUB_RESULTS__.check_update = () => ({ available: false });
        btn.click();
        await sleep(750);
        if (res.classList.contains('update-result-error')) errs.push('646-result: the error look stays after a good check');
        window.__STUB_RESULTS__.check_update = realCheck;
        window.__STUB_DELAY_MS__ = realDelay;
      }
    }
  } catch (e) { errs.push('646 probe: ' + e.message); }
  errs.push(...(window.__SMOKE_ERRORS__ || []));
  const pre = document.createElement('pre');
  pre.id = 'SMOKE';
  pre.textContent = JSON.stringify(errs);
  document.body.appendChild(pre);
})();
</script>
"""
