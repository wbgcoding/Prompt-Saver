"""Single-boot probes for the about and statistics dialogs and the video editor's extra-source limit."""


# 404: the "whats new" toast on startup, the window it opens (with an
# injected script tag that must render as text, never run), the same window
# reopened current-version-only from the About dialog, and its GitHub button.
WHATS_NEW_PROBE = """
<script>
window.__WHATS_NEW_FIXTURE__ = {
  sections: [
    { version: "1.1.0", markdown: "## Prompt Saver 1.1.0\\n\\nFirst new thing." },
    { version: "1.2.0", markdown: "## Prompt Saver 1.2.0\\n\\n<script>window.__SMOKE_XSS__ = true;<" + "/script> Second new thing." },
  ],
};
(async () => {
  const errs = [];
  const sleep = (ms) => new Promise(r => setTimeout(r, ms));
  const beat = setInterval(() => {
    document.documentElement.style.setProperty('--whats-new-tick', String(Date.now()));
    document.body.getBoundingClientRect();
  }, 40);
  const waitFor = async (pred, tries) => {
    for (let i = 0; i < tries; i++) { if (pred()) return true; await sleep(100); }
    return pred();
  };
  try {
    const cm = document.getElementById('confirm-modal');
    for (let i = 0; i < 80 && cm.classList.contains('hidden'); i++) await sleep(100);
    if (!cm.classList.contains('hidden')) { document.getElementById('confirm-cancel').click(); await sleep(300); }

    const toastEl = document.getElementById('toast');
    const toastUp = await waitFor(() => toastEl.classList.contains('show') && toastEl.classList.contains('actionable'), 60);
    if (!toastUp) {
      errs.push('404: no whats-new toast appeared on startup');
    } else {
      const btn = toastEl.querySelector('.toast-btn');
      if (!btn) errs.push('404: the whats-new toast has no action button');
      else btn.click();
      await sleep(150);
      const modal = document.getElementById('update-modal');
      if (!modal || modal.classList.contains('hidden')) {
        errs.push('404: clicking the toast did not open the whats-new window');
      } else {
        const notes = document.getElementById('update-modal-notes');
        if (!document.getElementById('update-modal-install').classList.contains('hidden')
            || !document.getElementById('update-modal-skip').classList.contains('hidden')) {
          errs.push('404: the notes view of the update dialog still offers install or skip');
        }
        if (document.getElementById('update-modal-github').classList.contains('hidden')) {
          errs.push('404: the notes view of the update dialog has no GitHub button');
        }
        const text = notes.textContent || '';
        if (!text.includes('First new thing')) errs.push('404: the window is missing the older of the two new sections');
        if (!text.includes('Second new thing')) errs.push('404: the window is missing the newer of the two new sections');
        if (!text.includes('<script>')) {
          errs.push('404: an inserted script tag did not survive as literal text: ' + text);
        }
        if (window.__SMOKE_XSS__) errs.push('404: an inserted script tag in the list actually ran');
        document.getElementById('update-modal-cancel').click();
        await sleep(150);
        if (!modal.classList.contains('hidden')) errs.push('404: the whats-new window did not close');
      }
    }

    document.getElementById('gear').click();
    await sleep(150);
    document.getElementById('about-btn').click();
    await sleep(150);
    const aboutBtn = document.getElementById('about-whats-new');
    if (!aboutBtn) {
      errs.push('404: the About dialog has no whats-new button');
    } else {
      const aboutModal = document.getElementById('about-modal');
      aboutBtn.click();
      await sleep(150);
      const modal = document.getElementById('update-modal');
      const notes = document.getElementById('update-modal-notes');
      const text = (notes && notes.textContent) || '';
      if (!modal || modal.classList.contains('hidden')) {
        errs.push('404: the About dialog button did not open the whats-new window');
      } else {
        if (!aboutModal.classList.contains('hidden')) {
          errs.push('517: the About dialog stays open behind the whats-new window');
        }
        const r = modal.getBoundingClientRect();
        const topEl = document.elementFromPoint(r.left + r.width / 2, r.top + r.height / 2);
        if (!modal.contains(topEl)) {
          errs.push('517: the whats-new window is not the topmost element at its own centre point');
        }
        if (!text.includes('Current version only')) {
          errs.push('404: the About-triggered window does not show the current version own section');
        }
        if (text.includes('First new thing')) {
          errs.push('404: the About-triggered window shows the startup range instead of the current version only');
        }
        const githubBtn = document.getElementById('update-modal-github');
        if (githubBtn.textContent.trim() !== 'View on GitHub') {
          errs.push('404: the whats-new GitHub button reads ' + githubBtn.textContent.trim());
        }
        const repoCalls = () => (window.__SMOKE_ARGS__ || []).filter((c) => c[0] === 'open_repo' && c[1] && c[1].page === 'releases').length;
        const repoBefore = repoCalls();
        githubBtn.click();
        await sleep(150);
        if (repoCalls() !== repoBefore + 1) {
          errs.push('404: the View on GitHub button did not open the releases page');
        }
        if (!(notes.textContent || '').includes('Current version only')) {
          errs.push('404: the View on GitHub button replaced the shipped list');
        }
        document.getElementById('update-modal-cancel').click();
        await sleep(150);
        if (aboutModal.classList.contains('hidden')) {
          errs.push('517: closing the whats-new window opened from About did not return to About');
        }
        // Escape takes the same way back as the Close button.
        aboutBtn.click();
        await sleep(150);
        document.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true }));
        await sleep(150);
        if (!modal.classList.contains('hidden')) errs.push('404: Escape did not close the whats-new window');
        if (aboutModal.classList.contains('hidden')) errs.push('517: Escape on the whats-new window did not return to About');
        document.getElementById('about-close').click();
        await sleep(150);
      }
    }
  } catch (e) { errs.push('404 probe: ' + e.message); }
  clearInterval(beat);
  const pre = document.createElement('pre');
  pre.id = 'SMOKE';
  pre.textContent = JSON.stringify(errs);
  document.body.appendChild(pre);
})();
</script>
"""


# 451: the About window's third-party license list -- section present, expanding
# an entry shows its license text, and no entry (including the note-only,
# text-less one) ever expands to a blank panel.
LICENSES_PROBE = """
<script>
(async () => {
  const errs = [];
  const sleep = (ms) => new Promise(r => setTimeout(r, ms));
  try {
    await window.__CAPTURE_READY__; // a click before the page is wired goes nowhere
    document.getElementById('gear').click();
    await sleep(150);
    document.getElementById('about-btn').click();
    await sleep(150);
    // privacy-link: About expands a short privacy summary in place; the full policy opens from its link.
    const privacyBtn = document.getElementById('about-privacy');
    const privacyBody = document.getElementById('about-privacy-body');
    const privacyLink = document.getElementById('about-privacy-link');
    const repoCalls = () => (window.__SMOKE_ARGS__ || []).filter(([c]) => c === 'open_repo').length;
    if (!privacyBtn || !privacyBody || !privacyLink) errs.push('privacy-link: the About dialog has no privacy button, summary or link');
    else {
      const callsBefore = repoCalls();
      privacyBtn.click();
      await sleep(80);
      if (repoCalls() !== callsBefore) errs.push('privacy-link: the privacy button opened the browser instead of the summary');
      if (privacyBody.classList.contains('hidden') || privacyBtn.getAttribute('aria-expanded') !== 'true') {
        errs.push('privacy-link: the privacy button did not expand the summary');
      }
      const privacyText = privacyBody.querySelector('[data-i18n="aboutPrivacyText"]');
      if (!privacyText || !privacyText.textContent.trim() || /aboutPrivacy/.test(privacyText.textContent)) {
        errs.push('privacy-link: the summary text is empty or a raw key');
      }
      if (privacyBody.scrollWidth > privacyBody.clientWidth + 1) errs.push('privacy-link: the summary overflows horizontally');
      privacyLink.click();
      await sleep(80);
      const opened = (window.__SMOKE_ARGS__ || []).filter(([c]) => c === 'open_repo').at(-1);
      if (!opened || !opened[1] || opened[1].page !== 'privacy') {
        errs.push('privacy-link: the summary link did not open the privacy page: ' + JSON.stringify(opened));
      }
      privacyBtn.click();
      await sleep(80);
      if (!privacyBody.classList.contains('hidden') || privacyBtn.getAttribute('aria-expanded') !== 'false') {
        errs.push('privacy-link: a second click did not collapse the summary');
      }
    }
    const openBtn = document.getElementById('about-licenses');
    if (!openBtn) {
      errs.push('451: the About dialog has no third-party licenses button');
    } else {
      openBtn.click();
      await sleep(150);
      const modal = document.getElementById('about-licenses-body');
      if (!modal || modal.classList.contains('hidden') || openBtn.getAttribute('aria-expanded') !== 'true') {
        errs.push('451: clicking the button did not expand the license list inside About');
      } else {
        const rows = Array.from(modal.querySelectorAll('.license-row'));
        if (rows.length !== 3) errs.push('451: expected 3 rows from the fixture, found ' + rows.length);
        for (const row of rows) {
          const toggle = row.querySelector('.license-row-toggle');
          const body = row.querySelector('.license-row-body');
          toggle.click();
          await sleep(50);
          if (body.classList.contains('hidden')) errs.push('451: expanding ' + toggle.textContent + ' did not reveal its panel');
          if (!body.textContent || !body.textContent.trim()) {
            errs.push('451: expanded panel for ' + toggle.textContent + ' is empty');
          }
        }
        const mitRow = rows.find((r) => r.textContent.includes('examplecrate'));
        if (!mitRow || !mitRow.querySelector('.license-row-text')) {
          errs.push('451: the MIT-resolved crate does not show its license text');
        }
        const sqliteRow = rows.find((r) => r.textContent.includes('SQLite'));
        if (!sqliteRow || !sqliteRow.querySelector('.license-row-body').textContent.includes('Public Domain')) {
          errs.push('451: the no-text public-domain entry does not fall back to showing its license label');
        }
        openBtn.click();
        await sleep(150);
        if (!modal.classList.contains('hidden') || openBtn.getAttribute('aria-expanded') !== 'false') {
          errs.push('451: clicking the licenses head again did not collapse the list');
        }
      }
    }
  } catch (e) { errs.push('451 probe: ' + e.message); }
  const pre = document.createElement('pre');
  pre.id = 'SMOKE';
  pre.textContent = JSON.stringify(errs);
  document.body.appendChild(pre);
})();
</script>
"""


# 475: the extra-video-source limit is a fixed ten; the probe fills the list
# through the stub and proves the eleventh source is refused with the limit toast.
EXTRA_CLIPS_MAX_PROBE = """
<script>
(async () => {
  const errs = [];
  const sleep = (ms) => new Promise(r => setTimeout(r, ms));
  const until = async (fn, tries) => {
    for (let i = 0; i < (tries || 60) && !fn(); i++) await sleep(50);
    return fn();
  };
  try {
    await until(() => {
      const opsHint = document.querySelector('#ve-ops-list p');
      return document.getElementById('ve-stage-msg').classList.contains('hidden') &&
        document.querySelectorAll('#ve-filmstrip .ve-thumb').length > 0 && !!opsHint;
    }, 300);
    document.getElementById('ve-tab-overlays').click();
    await sleep(80);

    const beforeClips = document.querySelectorAll('#ve-clip-list .ve-op-row').length;
    if (beforeClips !== 0) {
      errs.push('475: setup: the clip list was not empty before the limit test, found ' + beforeClips);
    }
    // Every wait below polls the real DOM state instead of sleeping a fixed
    // guess -- a fixed sleep here was too short under load (many probes
    // running at once), flaking this whole check.
    let pickPop = null;
    for (let n = 1; n <= 10; n++) {
      document.getElementById('ve-add-video').click();
      await until(() => {
        pickPop = document.getElementById('ve-add-video-pop');
        return pickPop && !pickPop.classList.contains('hidden') && pickPop.querySelectorAll('button').length === 2;
      }, 100);
      if (!pickPop || pickPop.classList.contains('hidden') || pickPop.querySelectorAll('button').length !== 2) {
        errs.push('475: extra source number ' + n + ' was blocked below the limit of ten');
        break;
      }
      pickPop.querySelectorAll('button')[1].click(); // as its own section
      let posButtons = [];
      await until(() => {
        posButtons = pickPop.querySelectorAll('button');
        return !pickPop.classList.contains('hidden') && posButtons.length === 3;
      }, 100);
      if (pickPop.classList.contains('hidden') || posButtons.length !== 3) {
        errs.push('475: choosing as its own section did not open the position choice for source ' + n);
        break;
      }
      posButtons[1].click(); // at the end
      await until(() => document.querySelectorAll('#ve-clip-list .ve-op-row').length === n, 100);
      if (document.querySelectorAll('#ve-clip-list .ve-op-row').length !== n) {
        errs.push('475: extra source number ' + n + ' was not inserted');
        break;
      }
    }
    const afterFirst = document.querySelectorAll('#ve-clip-list .ve-op-row').length;
    if (afterFirst !== 10) {
      errs.push('475: ten extra sources were not inserted, found ' + afterFirst + ' clip row(s)');
    }

    document.getElementById('ve-add-video').click();
    const toastEl = document.getElementById('ve-toast');
    await until(() => !toastEl.classList.contains('hidden'), 100);
    pickPop = document.getElementById('ve-add-video-pop');
    const popOpened = pickPop && !pickPop.classList.contains('hidden') && pickPop.querySelectorAll('button').length;
    if (popOpened) {
      errs.push('475: an eleventh extra source was still allowed once the limit of ten was reached');
    }
    if (toastEl.classList.contains('hidden') || !toastEl.textContent || !toastEl.textContent.includes('10')) {
      errs.push('475: the limit toast did not report the limit of ten, got: ' + toastEl.textContent);
    }
    if (/^ve[A-Z][A-Za-z]+$/.test((toastEl.textContent || '').trim())) {
      errs.push('475: the limit toast rendered a raw i18n key: ' + toastEl.textContent);
    }
    const afterSecond = document.querySelectorAll('#ve-clip-list .ve-op-row').length;
    if (afterSecond !== 10) {
      errs.push('475: a rejected extra source still changed the clip list, found ' + afterSecond + ' row(s)');
    }
  } catch (e) { errs.push('475 probe: ' + e.message); }
  errs.push(...(window.__SMOKE_ERRORS__ || []));
  const pre = document.createElement('pre');
  pre.id = 'SMOKE';
  pre.textContent = JSON.stringify(errs);
  document.body.appendChild(pre);
})();
</script>
"""


# 413: the statistics/backups window's retention overview -- one row per
# kept-data category, in the fixed order the spec names, each with an amount,
# how long it is kept (an in-place control while its feature is on) and a cleanup button.
RETENTION_PANEL_PROBE = """
<script>
(async () => {
  const errs = [];
  const sleep = (ms) => new Promise(r => setTimeout(r, ms));
  const waitFor = async (pred, tries) => {
    for (let i = 0; i < tries; i++) { if (pred()) return true; await sleep(100); }
    return pred();
  };
  try {
    const cm = document.getElementById('confirm-modal');
    for (let i = 0; i < 80 && cm.classList.contains('hidden'); i++) await sleep(100);
    if (!cm.classList.contains('hidden')) { document.getElementById('confirm-cancel').click(); await sleep(300); }

    document.getElementById('gear').click();
    await sleep(150);
    document.getElementById('settings-backup-btn').click();
    await sleep(300);
    if (document.getElementById('settings-backup').classList.contains('hidden')) {
      errs.push('413: the backups page did not open');
    }

    const order = ['copyHistory', 'clipInbox', 'trash', 'recordings', 'discardedRecordings', 'tempExports', 'editStates'];
    const rows = [...document.querySelectorAll('#retention-panel [data-setting-row^="retention-"]')];
    const gotOrder = rows.map((r) => r.dataset.settingRow.replace('retention-', ''));
    if (gotOrder.join(',') !== order.join(',')) {
      errs.push('413: the retention rows are not in the grouped order (by number, then by age), got: ' + gotOrder.join(','));
    }

    const trashRow = document.querySelector('#retention-panel [data-setting-row="retention-trash"]');
    const trashAmount = trashRow && trashRow.querySelector('.storage-size');
    if (!trashAmount || !trashAmount.textContent.includes('3')) {
      errs.push('413: the trash row amount does not show the stubbed count of three: ' + (trashAmount && trashAmount.textContent));
    }
    if (/^retention[A-Z][A-Za-z]+$/.test((trashAmount && trashAmount.textContent || '').trim())) {
      errs.push('413: the trash row amount rendered a raw i18n key: ' + trashAmount.textContent);
    }

    const discardedRow = document.querySelector('#retention-panel [data-setting-row="retention-discardedRecordings"]');
    const discardedCleanBtn = discardedRow && discardedRow.querySelector('.retention-clean');
    if (!discardedCleanBtn || !discardedCleanBtn.disabled) {
      errs.push('413: the discarded-recordings cleanup button should be disabled when its count is zero');
    }

    // The trash row keeps its retention in place: a keep-for list that writes the
    // setting, no jump button to the expert menu.
    const keepSel = trashRow.querySelector('select.retention-keep');
    if (!keepSel) {
      errs.push('413: the trash row has no in-place keep-for list');
    } else {
      if (keepSel.value !== '30') errs.push('413: the trash keep-for list should read 30, got ' + keepSel.value);
      window.__SMOKE_ARGS__.length = 0;
      keepSel.value = '7';
      keepSel.dispatchEvent(new Event('change', { bubbles: true }));
      await sleep(250);
      const sets = (window.__SMOKE_ARGS__ || []).filter(([c, a]) => c === 'set_ui_value' && a && a.key === 'trashRetentionDays');
      if (!sets.length || sets[sets.length - 1][1].value !== 7) {
        errs.push('413: changing the trash keep-for list did not store 7 for trashRetentionDays: ' + JSON.stringify(sets));
      }
    }
    const rawJump = [...document.querySelectorAll('#retention-panel .import-preview-actions button')]
      .filter((b) => /retentionJumpToSetting|go to setting|zur einstellung/i.test(b.textContent));
    if (rawJump.length) errs.push('413: a retention row still shows a go-to-setting button');
    const histInput = document.querySelector('#retention-panel [data-setting-row="retention-copyHistory"] input[type=number]');
    if (!histInput || histInput.value !== '100') {
      errs.push('413: the copy history row should hold a number field with the stored limit 100: ' + (histInput && histInput.value));
    }

    // The cleanup-button round trip on the redrawn panel.
    const trashRow2 = document.querySelector('#retention-panel [data-setting-row="retention-trash"]');
    const trashCleanBtn = trashRow2.querySelector('.retention-clean');
    trashCleanBtn.click();
    await sleep(250);
    const toastEl = document.getElementById('toast');
    if (!toastEl.classList.contains('show') || !toastEl.textContent.includes('3')) {
      errs.push('413: the cleanup toast did not report the stubbed removed count of three: ' + toastEl.textContent);
    }
    if (/^retention[A-Z][A-Za-z]+$/.test((toastEl.textContent || '').trim())) {
      errs.push('413: the cleanup toast rendered a raw i18n key: ' + toastEl.textContent);
    }
  } catch (e) { errs.push('413 probe: ' + e.message); }
  errs.push(...(window.__SMOKE_ERRORS__ || []));
  const pre = document.createElement('pre');
  pre.id = 'SMOKE';
  pre.textContent = JSON.stringify(errs);
  document.body.appendChild(pre);
})();
</script>
"""
