SECTION = """\
    // 81: colour-pick toast shows all three notations as separate copy chips.
    {
      window.__SMOKE_ARGS__ = window.__SMOKE_ARGS__ || [];
      const before = window.__SMOKE_ARGS__.length;
      window.__FIRE__('color-picked', { text: '#1A2B3C', hex: '#1A2B3C', rgb: 'rgb(26,43,60)', hsl: 'hsl(210,40%,17%)' });
      await sleep(150);
      const toastEl2 = document.getElementById('toast');
      const chips = [...toastEl2.querySelectorAll('.toast-chip')];
      if (chips.length !== 3) {
        out.errors.push('the colour-pick toast does not show all three notations (found ' + chips.length + ')');
      } else {
        const labels = chips.map(c => c.textContent);
        if (!labels.includes('#1A2B3C') || !labels.includes('rgb(26,43,60)') || !labels.includes('hsl(210,40%,17%)')) {
          out.errors.push('the colour-pick toast chips show the wrong values: ' + labels.join('|'));
        }
        const hexChipBefore = chips.find(c => c.textContent === '#1A2B3C');
        if (!hexChipBefore.classList.contains('is-current')) {
          out.errors.push('the colour-pick toast did not mark the initially-copied chip as current');
        }
        const rgbChip = chips.find(c => c.textContent === 'rgb(26,43,60)');
        rgbChip.click();
        await sleep(120);
        const copyCall = window.__SMOKE_ARGS__.slice(before)
          .find(([cmd, args]) => cmd === 'copy_text' && args && args.text === 'rgb(26,43,60)');
        if (!copyCall) {
          out.errors.push('clicking a colour-toast chip did not copy that exact notation');
        }
        if (!toastEl2.classList.contains('show')) {
          out.errors.push('clicking a colour-toast chip closed the toast (should stay open for more clicks)');
        }
        // 169: clicking a different chip must move the "current" mark onto it.
        if (!rgbChip.classList.contains('is-current') || hexChipBefore.classList.contains('is-current')) {
          out.errors.push('clicking rgb chip did not move is-current from hex to rgb');
        }
        if (rgbChip.getAttribute('aria-pressed') !== 'true' || hexChipBefore.getAttribute('aria-pressed') !== 'false') {
          out.errors.push('chip aria-pressed did not follow the current pick');
        }
      }
      toastEl2.classList.remove('show'); // don't linger into later blocks
    }
    // Exercise the interactions that rebuild the menu: collapsing a group and
    // flipping switches (gated ones re-render, plain ones must not).
    // Collapsing must flip a class, not rebuild the list - rebuilding is what made
    // the menu flicker. Marking the node proves it survived the round trip.
    const grp = document.querySelector('#expert-flags .expert-group');
    const head = grp && grp.querySelector('.expert-group-title.collapsible');
    if (head) {
      grp.dataset.mark = '1';
      head.click(); await sleep(120);
      head.click(); await sleep(120);
      const now = document.querySelector('#expert-flags .expert-group');
      if (!now || now.dataset.mark !== '1') out.errors.push('collapsing rebuilt the expert list (flicker)');
    }
    for (const sw of [...document.querySelectorAll('#expert-flags input.switch')].slice(0, 4)) {
      sw.click();
      await sleep(150);
    }
    // Backups live in their own dialog now, reached from settings.
    document.getElementById('expert-back').click();
    await sleep(250);
    // The settings keep one import/export row with the backup manager button at its
    // end; the file-based backup buttons are gone from here. Measured live.
    {
      const settingsEl = document.getElementById('settings');
      const wasHidden = settingsEl.classList.contains('hidden');
      settingsEl.classList.remove('hidden');
      await sleep(150);
      const field = document.getElementById('impexp-field');
      const rows = field ? field.querySelectorAll('.export-row') : [];
      if (rows.length !== 1) out.errors.push('settings: expected one import/export row, found ' + rows.length);
      else {
        const kids = [...rows[0].children];
        if (kids[kids.length - 2].id !== 'settings-backup-btn' || kids[kids.length - 1].id !== 'settings-stats-btn') out.errors.push('settings: the backup manager and statistics buttons do not end the import/export row');
        const eb = document.getElementById('export-btn').getBoundingClientRect(), bb = document.getElementById('settings-backup-btn').getBoundingClientRect();
        if (!bb.width || !bb.height) out.errors.push('settings: the backup manager button has no size');
        else if (!(bb.left > eb.right - 1 || bb.top > eb.bottom - 1)) out.errors.push('settings: the backup manager button does not follow the export button');
      }
      // 726: Export sits after Import in the same row.
      {
        const ifb = document.getElementById('import-btn').getBoundingClientRect();
        const eb726 = document.getElementById('export-btn').getBoundingClientRect();
        if (!(eb726.left >= ifb.right - 1 || eb726.top >= ifb.bottom - 1)) out.errors.push('726: the Export button is not after Import');
      }
      if (document.getElementById('export-all') || document.getElementById('import-all')) out.errors.push('settings: the old save/import backup buttons are still in the settings row');
      if (wasHidden) settingsEl.classList.add('hidden');
    }
    // 903: the usage statistics are a page of the settings dialog, reached from the main
    // page. It shows the figure cards, the most used prompts by name and the never used ones;
    // the backup page is not involved and no overlay sits above the settings.
    {
      const sm = document.getElementById('settings-stats');
      const settingsOpen = !document.getElementById('settings').classList.contains('hidden');
      const waitFor = async (fn) => { for (let i = 0; i < 40 && !fn(); i++) await sleep(50); return fn(); };
      document.getElementById('settings-stats-btn').click();
      await sleep(250);
      if (sm.classList.contains('hidden')) {
        out.errors.push('903: the statistics page did not open from the settings');
      } else {
        layoutScan('statistics');
        mustReach('statistics', '#expert-back');
        if (!document.getElementById('settings-backup').classList.contains('hidden')) out.errors.push('903: the backup page is open next to the statistics');
        if (!document.getElementById('stats-panel').closest('#settings-stats')) out.errors.push('903: the statistics panel is not inside its own page');
        const stray = [...document.querySelectorAll('.overlay:not(.hidden)')].map((o) => o.id).filter((id) => id !== 'settings');
        if (stray.length) out.errors.push('376: an overlay sits above the settings on the statistics page: ' + stray.join(','));
        if (document.getElementById('stats-modal') || document.getElementById('backup-modal')) out.errors.push('376: the old statistics or backup overlay is still in the page');
        // 45: a re-render used to render into the inner panel from the previous render
        // instead of the real container, nesting one deeper each time. The top-N picker
        // re-renders the panel; re-query fresh each time, a re-render replaces the subtree.
        const topStart = document.getElementById('stats-topn')?.value;
        for (const v of ['20', topStart]) {
          const sel = document.getElementById('stats-topn');
          if (!sel || !v) break;
          sel.value = v;
          sel.dispatchEvent(new Event('change', { bubbles: true }));
          await sleep(150);
        }
        const bodies = document.querySelectorAll('#stats-panel .stats-panel-body');
        if (bodies.length !== 1) out.errors.push('toggling stats twice left ' + bodies.length + ' stats-panel-body elements instead of 1');
        const cardEls = document.querySelectorAll('#stats-panel .stat-cards .stat-card');
        if (cardEls.length !== 4) out.errors.push('the statistics show ' + cardEls.length + ' figure cards instead of 4');
        const lists = [...document.querySelectorAll('#stats-panel .stat-bars')];
        const names = lists[0] ? [...lists[0].querySelectorAll('.stat-bar-name')].map((n) => n.textContent) : [];
        if (names.join(',') !== 'Prompt 1,Prompt 2,Prompt 3') out.errors.push('903: the most used list does not show the prompt names: ' + names.join(','));
        // The 14-day chart: one column per day, the newest marked as today, day numbers on the
        // user's calendar (12 to 25), counts above the non-empty days only.
        const cols = [...document.querySelectorAll('#stats-panel .stat-daily-chart .stat-daily-col')];
        if (cols.length !== 14) out.errors.push('the 14-day chart shows ' + cols.length + ' days');
        else {
          const days = cols.map((c) => c.querySelector('.stat-daily-day').textContent).join(',');
          if (days !== '12,13,14,15,16,17,18,19,20,21,22,23,24,25') out.errors.push('the 14-day chart day labels are ' + days);
          if (!cols[13].classList.contains('today')) out.errors.push('the last chart column is not marked as today');
          if (cols[0].querySelector('.stat-daily-val').textContent !== '' || cols[7].querySelector('.stat-daily-val').textContent !== '4') out.errors.push('the chart counts are wrong');
          // The busiest day gets the full bar height and its count sits right on top of the bar.
          const bar7 = cols[7].querySelector('.stat-daily-bar').getBoundingClientRect();
          const val7 = cols[7].querySelector('.stat-daily-val').getBoundingClientRect();
          const slot7 = cols[7].querySelector('.stat-daily-slot').getBoundingClientRect();
          if (bar7.height < 50) out.errors.push('the busiest day bar is only ' + Math.round(bar7.height) + 'px tall');
          if (val7.top < slot7.top - 1 || Math.abs(bar7.top - val7.bottom) > 4) out.errors.push('the busiest day count does not sit on its bar inside the chart');
          const cr = document.querySelector('#stats-panel .stat-daily-chart').getBoundingClientRect();
          if (cols.some((c) => c.getBoundingClientRect().right > cr.right + 1)) out.errors.push('a chart column sticks out of the chart');
        }
        // Tools: labelled, most used first, an unknown key falls back to its name.
        const tools = lists[1] ? [...lists[1].querySelectorAll('.stat-bar-name')].map((n) => n.textContent) : [];
        if (tools.length !== 3 || tools[0] !== 'Screenshot taken' || tools[1] !== 'Text recognized') out.errors.push('the tool list reads ' + tools.join(','));
        if (document.querySelector('#stats-panel .stat-overview-split')) out.errors.push('903: the statistics still carry the overview block');
        if (document.querySelector('#stats-panel .stat-local-only')) out.errors.push('the statistics still carry the stays-on-this-computer note');
        // 906: the list length is a choice of 5, 10 or 20.
        const topSel = document.getElementById('stats-topn');
        if (!topSel) {
          out.errors.push('906: the most used list has no length choice');
        } else {
          const opts = [...topSel.options].map((o) => o.value).join(',');
          if (opts !== '5,10,20') out.errors.push('906: the list length options are ' + opts + ' instead of 5,10,20');
          if (document.querySelector('#stats-panel .stats-topn-row')) out.errors.push('906: the old number field is still there');
          window.__SMOKE_ARGS__ = [];
          topSel.value = '20';
          topSel.dispatchEvent(new Event('change', { bubbles: true }));
          await sleep(150);
          const setCall = (window.__SMOKE_ARGS__ || []).find((c) => c[0] === 'set_ui_value' && c[1] && c[1].key === 'statsTopN');
          if (!setCall || setCall[1].value !== 20) out.errors.push('906: picking 20 did not store statsTopN 20');
          if (document.getElementById('stats-topn')?.value !== '20') out.errors.push('906: the list length choice did not keep 20');
        }
        // The period pills: 30 days is the default, each pill asks for its own day count, keeps
        // the choice as a ui text and swaps the chart heading and the cards.
        const chips = () => [...document.querySelectorAll('#stats-panel .stats-period-row .expert-chip')];
        if (chips().map((c) => c.dataset.period).join(',') !== '7,30,365,all') out.errors.push('the period pills are ' + chips().map((c) => c.dataset.period).join(','));
        else if (chips().find((c) => c.classList.contains('active'))?.dataset.period !== '30') out.errors.push('the period does not start at 30 days');
        for (const [key, days, cols, cardsN] of [['7', 7, 7, 4], ['365', 365, 52, 4], ['all', 0, 4, 4], ['30', 30, 14, 4]]) {
          window.__SMOKE_ARGS__ = [];
          chips().find((c) => c.dataset.period === key)?.click();
          await waitFor(() => document.querySelector('#stats-panel .stats-period-row .expert-chip.active')?.dataset.period === key
            && document.querySelectorAll('#stats-panel .stat-daily-col').length === cols);
          const calls = window.__SMOKE_ARGS__ || [];
          const asked = calls.find((c) => c[0] === 'usage_stats');
          if (!asked || asked[1].periodDays !== days) out.errors.push('period ' + key + ' asked for ' + JSON.stringify(asked && asked[1]));
          const saved = calls.find((c) => c[0] === 'set_ui_text' && c[1] && c[1].key === 'statsPeriod');
          if (!saved || saved[1].value !== key) out.errors.push('period ' + key + ' was not saved');
          const n = document.querySelectorAll('#stats-panel .stat-daily-col').length;
          if (n !== cols) out.errors.push('period ' + key + ' draws ' + n + ' chart columns instead of ' + cols);
          const nCards = document.querySelectorAll('#stats-panel .stat-cards .stat-card').length;
          if (nCards !== cardsN) out.errors.push('period ' + key + ' shows ' + nCards + ' cards instead of ' + cardsN);
          const hasNote = !!document.querySelector('#stats-panel .stats-tools-note');
          if (hasNote === (key === 'all')) out.errors.push('period ' + key + ': the tools all-time note is ' + (hasNote ? 'shown' : 'missing'));
        }
        // 407: the export button rides the same switch as the rest of the dashboard.
        if (!document.getElementById('stats-export-btn')) out.errors.push('407: the statistics export button is missing while statistics are on');
        const findToggle = () => document.querySelector('#stats-panel .stats-head-row .switch-field input');
        if (findToggle()) {
          findToggle().click();
          await waitFor(() => !document.getElementById('stats-export-btn'));
          if (document.getElementById('stats-export-btn')) out.errors.push('407: the statistics export button is still there with statistics off');
          if (document.querySelector('#stats-panel .stat-cards')) out.errors.push('903: the figures stay on screen with statistics off');
          const t2 = findToggle();
          if (t2) {
            t2.click(); // back on: statistics stays on for the rest of the walk
            await waitFor(() => !!document.getElementById('stats-export-btn'));
          }
          if (!document.getElementById('stats-export-btn')) out.errors.push('407: the statistics export button did not come back with statistics re-enabled');
        }
        // A never used prompt opens the library IN FRONT of the statistics dialog,
        // which stays open so it can be returned to.
        const cand = document.querySelector('#stats-panel .stat-cleanup-item');
        if (!cand) {
          out.errors.push('the statistics list no cleanup candidates');
        } else {
          cand.click();
          await sleep(300);
          const lib = document.getElementById('library');
          if (lib.classList.contains('hidden')) out.errors.push('a cleanup candidate does not open the library');
          if (sm.classList.contains('hidden')) out.errors.push('the statistics dialog was closed instead of stepped in front of');
          // The stacking layer is the settings overlay, not its stats body (z-index auto).
          const libZ = Number(getComputedStyle(lib).zIndex);
          const settingsZ = Number(getComputedStyle(document.getElementById('settings')).zIndex);
          if (Number.isNaN(libZ) || Number.isNaN(settingsZ) || libZ <= settingsZ) {
            out.errors.push('the library opens behind the statistics dialog (z ' + libZ + ' vs ' + settingsZ + ')');
          }
          document.getElementById('library-close').click();
          await sleep(150);
          if (document.body.classList.contains('library-front')) out.errors.push('the raised-library state outlives the library');
          if (sm.classList.contains('hidden')) out.errors.push('there is no statistics dialog left to jump back to');
        }
        // Escape steps back to the main page, the settings stay.
        document.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true }));
        await sleep(100);
        if (!sm.classList.contains('hidden')) out.errors.push('903: Escape did not leave the statistics page');
        if (settingsOpen && document.getElementById('settings').classList.contains('hidden')) out.errors.push('903: Escape closed the settings along with the statistics');
        if (document.getElementById('settings-main').classList.contains('hidden')) out.errors.push('376: Escape on the statistics page did not land on the main page');
      }
      if (!sm.classList.contains('hidden')) { document.getElementById('expert-back').click(); await sleep(100); }
    }
    document.getElementById('settings-backup-btn').click();
    await sleep(400);
    const bm = document.getElementById('settings-backup');
    document.querySelector('#settings .modal').scrollTop = 0; // an earlier visit may have left it scrolled
    if (bm.classList.contains('hidden')) {
      out.errors.push('the backups page did not open');
    } else if (!document.getElementById('backup-panel').children.length) {
      out.errors.push('the backups page stayed empty');
    } else if (!document.getElementById('storage-panel').children.length) {
      // 414: usage, storage and backups are three separate sections of the
      // same window, in that order.
      out.errors.push('414: the backups page has no storage section');
    } else if ([...document.querySelectorAll('.overlay:not(.hidden)')].some((o) => o.id !== 'settings')) {
      out.errors.push('376: an overlay sits above the settings on the backup page');
    } else {
      layoutScan('backups');
      mustReach('backups', '#expert-back');
      // The overview card holds Back up now, Open in Explorer, Export backup,
      // Import backup, in that order, inside the card and without overlap.
      {
        const col = document.querySelector('#backup-panel .backup-overview .backup-actions');
        const kids = col ? [...col.children].filter(c => c.tagName === 'BUTTON') : [];
        if (kids.length !== 4 || !kids[0].classList.contains('backup-now-btn') || kids[2].id !== 'backup-save-file' || kids[3].id !== 'backup-import-file') {
          out.errors.push('backup manager: the overview does not hold the four backup buttons in order: ' + kids.map(k => k.id || k.className).join(','));
        } else {
          const cr = col.getBoundingClientRect();
          const rs = kids.map(k => k.getBoundingClientRect());
          rs.forEach((r, i) => {
            const k = kids[i];
            if (!r.width || !r.height) out.errors.push('backup manager: a backup button has no size: ' + (k.id || k.className));
            if (r.left < cr.left - 1 || r.right > cr.right + 1) out.errors.push('backup manager: a backup button sticks out of its row: ' + (k.id || k.className));
            for (let j = 0; j < i; j++) {
              const o = rs[j];
              if (r.left < o.right - 1 && o.left < r.right - 1 && r.top < o.bottom - 1 && o.top < r.bottom - 1) out.errors.push('backup manager: the backup buttons overlap: ' + (k.id || k.className));
            }
          });
        }
        const titles = [...document.querySelectorAll('#backup-panel .backup-card-title')].map(h => h.textContent.trim());
        if (titles.length < 4) out.errors.push('backup manager: expected overview, schedule, keep and password cards, got ' + titles.join(' | '));
        if (document.querySelectorAll('#backup-panel .backup-overview .stat-card').length !== 4) out.errors.push('backup manager: the overview does not show 4 figure cards');
      }
      // The Windows-account binding card: says the data is bound to the account and offers a
      // password-protected export for another PC. Without a backup password the button asks
      // for one first (an empty answer asks again); with one it exports at once.
      {
        const bind = document.querySelector('#backup-panel .backup-bind-card');
        const bbtn = document.getElementById('backup-for-other-pc');
        if (!bind || !bbtn) {
          out.errors.push('bind card: the backup page has no Windows-account card with its export button');
        } else {
          if (!bind.textContent.includes('After reinstalling Windows or on another PC you need an exported backup.')) out.errors.push('bind card: the explanation text is missing: ' + bind.textContent);
          if (bbtn.textContent !== 'Back up for another PC…') out.errors.push('bind card: the button reads ' + bbtn.textContent);
          if (!bind.contains(bbtn)) out.errors.push('bind card: the button is outside the card');
          const R = window.__STUB_RESULTS__;
          const had = R.has_backup_password;
          const cm = document.getElementById('confirm-modal');
          const calls = () => (window.__SMOKE_CALLS__ || []).slice(mark);
          R.has_backup_password = () => false;
          let mark = (window.__SMOKE_CALLS__ || []).length;
          document.getElementById('backup-for-other-pc').click();
          await sleep(150);
          if (cm.classList.contains('hidden') || document.getElementById('confirm-input-row').classList.contains('hidden')) out.errors.push('bind card: no password prompt opened without a backup password');
          if (calls().includes('export_all')) out.errors.push('bind card: exported before a password was given');
          document.getElementById('confirm-ok').click(); // empty answer
          await sleep(150);
          if (cm.classList.contains('hidden')) out.errors.push('bind card: an empty password closed the prompt');
          if (calls().includes('export_all')) out.errors.push('bind card: exported with an empty password');
          // A short password or a repeat that differs keeps Continue off.
          const fill = (el, v) => { el.value = v; el.dispatchEvent(new Event('input', { bubbles: true })); };
          const okBtn = document.getElementById('confirm-ok');
          fill(document.getElementById('confirm-input'), 'short');
          await sleep(80);
          if (!okBtn.disabled) out.errors.push('bind card: a password under 15 characters can be confirmed');
          const rep = document.getElementById('confirm-input2');
          if (!rep || rep.closest('.hidden')) out.errors.push('bind card: the repeat field is missing');
          fill(document.getElementById('confirm-input'), 'pw-for-other-pc');
          fill(rep, 'pw-for-other-pX');
          await sleep(80);
          if (!okBtn.disabled) out.errors.push('bind card: a repeat that differs can be confirmed');
          fill(rep, 'pw-for-other-pc');
          await sleep(80);
          if (okBtn.disabled) out.errors.push('bind card: a matching 15 character password cannot be confirmed');
          okBtn.click();
          await sleep(250);
          const seq = calls().filter((c) => c === 'set_backup_password' || c === 'export_all');
          if (seq.join(',') !== 'set_backup_password,export_all') out.errors.push('bind card: the password is not stored before the export: ' + seq.join(','));
          const setArgs = (window.__SMOKE_ARGS__ || []).filter((a) => a[0] === 'set_backup_password').pop();
          if (!setArgs || !setArgs[1] || setArgs[1].password !== 'pw-for-other-pc' || setArgs[1].confirm !== 'pw-for-other-pc') out.errors.push('bind card: the typed password was not the one stored');
          // A dismissed prompt exports nothing.
          mark = (window.__SMOKE_CALLS__ || []).length;
          document.getElementById('backup-for-other-pc').click();
          await sleep(150);
          document.getElementById('confirm-cancel').click();
          await sleep(150);
          if (calls().includes('export_all') || calls().includes('set_backup_password')) out.errors.push('bind card: cancelling the prompt still wrote or exported');
          // A failing password check counts as "no password": the prompt opens instead of
          // the export running with the fixed key.
          R.has_backup_password = () => { throw new Error('ipc down'); };
          mark = (window.__SMOKE_CALLS__ || []).length;
          document.getElementById('backup-for-other-pc').click();
          await sleep(150);
          if (cm.classList.contains('hidden')) out.errors.push('bind card: a failing password check skipped the prompt');
          if (calls().includes('export_all')) out.errors.push('bind card: exported although the password check failed');
          document.getElementById('confirm-cancel').click();
          await sleep(150);
          // With a password already set the export starts directly.
          R.has_backup_password = () => true;
          mark = (window.__SMOKE_CALLS__ || []).length;
          document.getElementById('backup-for-other-pc').click();
          await sleep(250);
          if (!cm.classList.contains('hidden')) out.errors.push('bind card: asked for a password although one is set');
          if (!calls().includes('export_all')) out.errors.push('bind card: the export did not start with a password set');
          R.has_backup_password = had;
        }
      }
      // P63: the consequence of forgetting the backup password is spelled out
      // right where the field is, not just in a toast after saving it.
      const pwHint = document.querySelector('#backup-panel .backup-pw-hint');
      if (!pwHint || !pwHint.textContent.trim()) {
        out.errors.push('the backup password field has no forget-consequence warning');
      }
      // Schedule and keep cards side by side above the one-column breakpoint.
      {
        const sc = document.querySelector('#backup-panel .backup-schedule');
        const kp = document.querySelector('#backup-panel .backup-keep');
        if (!sc || !kp) out.errors.push('the backup settings lack the schedule or keep card');
        else if (window.innerWidth > 720 && Math.abs(sc.getBoundingClientRect().top - kp.getBoundingClientRect().top) > 1) out.errors.push('the schedule and keep cards are not side by side');
      }
      // 65: opens the snapshot folder - must exist and never throw.
      const openFolderBtn = [...document.querySelectorAll('#backup-panel .ghost-btn')]
        .find(b => b.textContent === 'Open in Explorer');
      if (!openFolderBtn) {
        out.errors.push('the "open backups folder" button is missing');
      } else {
        openFolderBtn.click();
        await sleep(120);
        if (!(window.__SMOKE_CALLS__ || []).includes('open_backups_folder')) {
          out.errors.push('the "open backups folder" button did not call the backend');
        }
        // 102: "Back up now" used to shrink to its own text while "Open in
        // Explorer" (a plain ghost-btn) took the full column width.
        const nowBtn = document.querySelector('#backup-panel .backup-now-btn');
        if (!nowBtn) {
          out.errors.push('the "create backup" button is missing');
        } else if (Math.abs(nowBtn.getBoundingClientRect().width - openFolderBtn.getBoundingClientRect().width) > 1) {
          out.errors.push('102: create-backup width ' + Math.round(nowBtn.getBoundingClientRect().width) +
            'px does not match open-folder width ' + Math.round(openFolderBtn.getBoundingClientRect().width) + 'px');
        }
      }
      if (document.querySelectorAll('#backup-list-host .backup-details .backup-detail').length !== 4) {
        out.errors.push('the backup detail line does not show oldest, span, largest and smallest');
      }
      // 414: the sections appear in the fixed order backups, retention, list,
      // troubleshooting, and the storage section lists every row the backend sent
      // with a "measure again" button to force a fresh scan.
      {
        const sections = [...document.querySelectorAll('#settings-backup > div')].map((d) => d.id);
        if (sections.join(',') !== 'backup-panel,retention-panel,backup-list-host,troubleshooting-panel') {
          out.errors.push('903: the sections are not in backups/retention/list/troubleshooting order (' + sections.join(',') + ')');
        }
        // 381: storage and error log sit in a section that starts closed, the list has its own.
        const tsBody = document.getElementById('troubleshooting-body');
        const tsHead = document.querySelector('#troubleshooting-head-slot .backup-list-head');
        if (!tsBody || !tsHead) out.errors.push('381: the troubleshooting section is missing');
        else {
          if (!tsBody.classList.contains('hidden') || tsHead.classList.contains('open')) out.errors.push('381: the troubleshooting section does not start closed');
          if (!tsBody.querySelector('#storage-panel')) out.errors.push('381: storage is not inside the troubleshooting section');
          if (tsBody.querySelector('#backup-list-host') || !document.querySelector('#backup-list-host .backup-row')) out.errors.push('381: the restore list has no section of its own');
          tsHead.click();
          await sleep(100);
          if (tsBody.classList.contains('hidden')) out.errors.push('381: the troubleshooting head does not open the section');
        }
        const rows = document.querySelectorAll('#storage-panel .storage-row');
        if (rows.length !== 10) {
          out.errors.push('414: the storage section does not list 10 rows (found ' + rows.length + ')');
        }
        const shotsRow = [...rows].find((r) => r.querySelector('.storage-open-btn') && /Manage screenshots/.test(r.textContent));
        if (!shotsRow) out.errors.push('82: the storage section has no Manage screenshots action on the screenshots row');
        if (!document.getElementById('storage-remeasure-btn')) {
          out.errors.push('414: the storage section has no "measure again" button');
        }
      }
      // A stored password shows as dots - as a placeholder, never as a value.
      const pw = document.querySelector('#backup-panel .backup-pw-wrap .modal-input');
      if (!pw || pw.type !== 'password' || pw.value !== '' || !/^•+$/.test(pw.placeholder)) {
        out.errors.push('a stored backup password is not shown as empty dots');
      }
      // The keep card: a stepper for the newest N, a switch for one backup per period with its
      // tier steppers (built only while the switch is on), and one sentence that says what the
      // current values keep and delete. The newest N stay active with the switch on: the
      // backend always keeps them and adds the periods on top.
      const settle = async (fn) => { for (let i = 0; i < 60 && !fn(); i++) await sleep(50); return fn(); };
      const keepInput = () => document.querySelector('#backup-panel .backup-keep-row input[type=number]');
      const gfsSwitch = () => [...document.querySelectorAll('#backup-panel .switch-field')]
        .find((l) => l.querySelector('span')?.textContent.trim() === 'Keep one per period')
        ?.querySelector('input[type=checkbox]');
      const tierNode = () => document.querySelector('#backup-panel .backup-tier-grid');
      const summary = () => document.querySelector('#backup-panel .ret-summary')?.textContent || '';
      if (!keepInput() || !gfsSwitch()) {
        out.errors.push('the backup panel is missing the retention field or the per-period switch');
      } else {
        if (keepInput().value !== '10') out.errors.push('backupKeep does not default to 10: ' + keepInput().value);
        if (keepInput().disabled) out.errors.push('the retention field is disabled while the per-period switch is off');
        if (tierNode()) out.errors.push('the tier steppers are shown while the per-period switch is off');
        if (!summary().includes('up to 10')) out.errors.push('the summary does not state the 10 newest backups: ' + summary());
        keepInput().value = '15';
        keepInput().dispatchEvent(new Event('change', { bubbles: true }));
        await sleep(200);
        if (keepInput().value !== '15') out.errors.push('the retention field did not accept 15');
        if (!summary().includes('up to 15')) out.errors.push('the summary did not follow the new count: ' + summary());
        gfsSwitch().click();
        if (!await settle(() => tierNode())) {
          out.errors.push('turning on the per-period switch did not show the tier steppers');
        } else {
          if (tierNode().querySelectorAll('input[type=number]').length !== 4) {
            out.errors.push('the per-period switch does not show 4 tier steppers');
          }
          if (!/plus one per period for the last 3 days, 4 weeks, 6 months,? and 1 year/.test(summary())) {
            out.errors.push('the summary does not list the four default tiers: ' + summary());
          }
          // 46: a typed 0 in a min-0 stepper (a tier, "none") used to silently reset to the
          // default via Number(raw) || def, since 0 is falsy.
          const tierInput = tierNode().querySelector('input[type=number]');
          tierInput.value = '0';
          tierInput.dispatchEvent(new Event('change', { bubbles: true }));
          await sleep(80);
          if (tierInput.value !== '0') {
            out.errors.push('typing 0 in a min-0 number field reset to ' + tierInput.value + ' instead of staying 0');
          }
          if (/3 days/.test(summary())) out.errors.push('the summary still names a tier set to 0: ' + summary());
        }
        if (keepInput().disabled || keepInput().closest('.backup-keep-row').classList.contains('is-disabled')) {
          out.errors.push('the retention field is greyed out while the per-period switch is on');
        }
        gfsSwitch().click();
        if (!await settle(() => !tierNode())) {
          out.errors.push('turning off the per-period switch did not remove the tier steppers');
        }
        if (keepInput().disabled) out.errors.push('the retention field stayed disabled after turning the per-period switch off');
        if (keepInput().value !== '15') out.errors.push('the retention value was lost while the per-period switch was on: ' + keepInput().value);
        // 99: a row that differs from its default (15 vs 10) gets a reset icon that
        // restores it and then disappears again -- reused from the main expert menu.
        const keepReset = () => {
          const b = keepInput()?.closest('.backup-keep-row')?.querySelector('.expert-row-reset');
          return b && !b.classList.contains('hidden') ? b : null;
        };
        if (!keepReset()) {
          out.errors.push('backupKeep at 15 (default 10) shows no reset button');
        } else {
          keepReset().click();
          if (!await settle(() => keepInput()?.value === '10')) {
            out.errors.push('clicking the backupKeep reset button did not restore 10: ' + keepInput()?.value);
          }
          if (keepReset()) out.errors.push('the backupKeep reset button is still visible after resetting to default');
        }
      }
      // 61: the count column doubles as a click-to-expand toggle for the backup's
      // prompt names, when the backend supplied any (the fixture's first entry has
      // two, the second - an "older build" stand-in - has none).
      const rows = () => [...document.querySelectorAll('#backup-list-host .backup-row')];
      const withNames = rows()[0];
      const withoutNames = rows()[1];
      if (!withNames || !withoutNames) {
        out.errors.push('the backup list does not show both fixture rows');
      } else {
        const toggle = withNames.querySelector('.backup-count-toggle');
        if (!toggle) {
          out.errors.push('a backup with names has no clickable count toggle');
        } else {
          const box = withNames.nextElementSibling;
          if (!box || !box.classList.contains('backup-names-list') || !box.classList.contains('hidden')) {
            out.errors.push('the names box is not collapsed by default');
          } else {
            toggle.click();
            await sleep(150);
            if (box.classList.contains('hidden')) out.errors.push('clicking the count did not reveal the names');
            // 103: real li rows (name / type chip / char count), not one comma string.
            const li = [...box.querySelectorAll('li.backup-name-row')];
            if (li.length !== 2) {
              out.errors.push('the expanded list does not show 2 real li rows (found ' + li.length + ')');
            } else {
              const text = box.textContent;
              if (!text.includes('Draft reply') || !text.includes('Meeting notes')) {
                out.errors.push('the expanded list is missing a fixture name: ' + text);
              }
              if (!li[0].querySelector('.backup-name-row-kind') || !li[0].querySelector('.backup-name-row-chars')) {
                out.errors.push('a backup name row is missing its type chip or char count');
              }
              if (li[1].querySelector('.backup-name-row-chars').textContent !== '\u2013') {
                out.errors.push('a zero-char (legacy-cache) row does not show the placeholder dash');
              }
            }
            if (box.scrollWidth > box.clientWidth + 1) {
              out.errors.push('the expanded names list overflows horizontally');
            }
            toggle.click();
            await sleep(150);
            if (!box.classList.contains('hidden')) out.errors.push('clicking the count again did not collapse the names');
          }
        }
        if (withoutNames.querySelector('.backup-count-toggle')) {
          out.errors.push('a backup with no names still shows a count toggle');
        }
      }
    }
    // The X is positioned against its wrapper, so a field narrower than the wrapper
    // pushes it outside the box it belongs to.
    for (const w of document.querySelectorAll('#settings-backup .clear-wrap')) {
      const inp = w.querySelector('input');
      if (!inp) continue;
      const ir = inp.getBoundingClientRect(), br = w.querySelector('.clear-btn').getBoundingClientRect();
      if (ir.width && br.width && (br.right > ir.right || br.left < ir.left)) {
        out.errors.push('the clear button sits outside its field (' + (inp.name || inp.type) + ')');
      }
    }
    // Save on an empty field must do nothing at all, and removing a stored password
    // must ask first - it puts new backups back on the built-in key.
    const pwSave = document.querySelector('#backup-panel .backup-pw-save');
    const pwRemove = document.querySelector('#backup-panel .backup-pw-remove');
    const confirmEl = document.getElementById('confirm-modal');
    if (!pwSave || !pwRemove) {
      out.errors.push('backup password row is missing its save or remove button');
    } else {
      if (pwRemove.classList.contains('hidden')) out.errors.push('no remove button although a password is set');
      // A confirm dialog left over from the take-over check would fake a hit below.
      confirmEl.classList.add('hidden');
      pwSave.click();
      await sleep(300);
      if (!confirmEl.classList.contains('hidden')) {
        out.errors.push('Save on an empty password field starts a destructive action');
        document.getElementById('confirm-cancel').click();
        await sleep(200);
      }
      pwRemove.click();
      await sleep(300);
      if (confirmEl.classList.contains('hidden')) {
        out.errors.push('removing the backup password does not ask for confirmation');
      } else {
        document.getElementById('confirm-cancel').click();
        await sleep(200);
      }
    }
    // Restoring a managed backup relies on the safety snapshot restore_backup takes
    // itself; a separate create_backup first would rotate the chosen snapshot away
    // when the list is full, so the UI must not send one.
    {
      const calls = () => (window.__SMOKE_CALLS__ = window.__SMOKE_CALLS__ || []);
      calls().length = 0;
      const restoreBtn = [...document.querySelectorAll('#backup-list-host button')]
        .find(b => b.textContent.trim() === 'Restore');
      if (!restoreBtn) {
        out.errors.push('the backup list has no Restore button');
      } else {
        restoreBtn.click();
        await sleep(200);
        // 70: both checkboxes default to checked - confirming as-is restores "all".
        const dataCb = document.getElementById('confirm-cb-data');
        const settingsCb = document.getElementById('confirm-cb-settings');
        if (!dataCb || !settingsCb) {
          out.errors.push('the restore confirm dialog has no data/settings checkboxes');
        } else if (!dataCb.checked || !settingsCb.checked) {
          out.errors.push('the restore checkboxes are not both checked by default');
        }
        await click('confirm-ok'); // the restore confirmation itself
        await sleep(200);
        if (!calls().includes('restore_backup')) out.errors.push('restoring did not call restore_backup at all');
        const allArgs = (window.__SMOKE_ARGS__ || []).find(c => c[0] === 'restore_backup');
        if (!allArgs || allArgs[1].scope !== 'all') {
          out.errors.push('both checkboxes checked must restore scope "all", got ' + (allArgs && allArgs[1].scope));
        }
        if (calls().includes('create_backup')) {
          out.errors.push('restoring must not run its own create_backup (it could rotate the chosen snapshot away)');
        }
      }
    }
    // 70: unchecking one checkbox switches to a selective restore scope.
    {
      const restoreBtn = [...document.querySelectorAll('#backup-list-host button')]
        .find(b => b.textContent.trim() === 'Restore');
      if (restoreBtn) {
        window.__SMOKE_ARGS__ = [];
        restoreBtn.click();
        await sleep(200);
        document.getElementById('confirm-cb-settings').click(); // uncheck - data only
        await click('confirm-ok');
        await sleep(200);
        const dataArgs = (window.__SMOKE_ARGS__ || []).find(c => c[0] === 'restore_backup');
        if (!dataArgs || dataArgs[1].scope !== 'data') {
          out.errors.push('unchecking settings must restore scope "data", got ' + (dataArgs && dataArgs[1].scope));
        }
      }
    }
    // 70: unchecking both leaves nothing to restore - the confirm button must refuse.
    {
      const restoreBtn = [...document.querySelectorAll('#backup-list-host button')]
        .find(b => b.textContent.trim() === 'Restore');
      if (restoreBtn) {
        restoreBtn.click();
        await sleep(200);
        document.getElementById('confirm-cb-data').click();
        document.getElementById('confirm-cb-settings').click();
        await sleep(100);
        if (!document.getElementById('confirm-ok').disabled) {
          out.errors.push('unchecking both restore checkboxes must disable the confirm button');
        }
        document.getElementById('confirm-cancel').click();
        await sleep(150);
      }
    }
    // 448: a snapshot's content viewer shows real counts, its own list can be
    // searched and sorted, and restoring from inside it reuses restoreBackup()
    // rather than a second path -- same command, same confirm dialog.
    {
      const settleContent = async (fn) => { for (let i = 0; i < 60 && !fn(); i++) await sleep(50); return fn(); };
      const row0 = document.querySelectorAll('#backup-list-host .backup-row')[0];
      const contentBox = document.querySelectorAll('#backup-list-host .backup-content')[0];
      const viewBtn = row0 && [...row0.querySelectorAll('button')].find(b => b.textContent.trim() === 'View content');
      if (!row0 || !contentBox || !viewBtn) {
        out.errors.push('the backup row has no View content button or content box');
      } else {
        if (!contentBox.classList.contains('hidden')) {
          out.errors.push('a backup content box starts open instead of collapsed');
        }
        viewBtn.click();
        const loaded = await settleContent(() => !contentBox.classList.contains('hidden') && contentBox.querySelector('.stat-card'));
        if (!loaded) {
          out.errors.push('clicking View content never revealed the stat cards');
        } else {
          const cardText = [...contentBox.querySelectorAll('.stat-card')].map(c => c.textContent).join(' | ');
          if (contentBox.querySelectorAll('.stat-card').length !== 6) {
            out.errors.push('the content viewer does not show all six stat cards: ' + cardText);
          }
          if (!cardText.includes('3') || !cardText.includes('2.6.0') || !cardText.includes('Yes')) {
            out.errors.push('the stat cards do not reflect the fixture data: ' + cardText);
          }
          const nameOf = (r) => r.querySelector('.backup-content-cell-name').textContent;
          const dataRows = () => [...contentBox.querySelectorAll('.backup-content-rows .backup-content-row')];
          if (dataRows().length !== 3) {
            out.errors.push('the content table does not list all three fixture entries: ' + dataRows().map(nameOf).join(', '));
          }
          const search = contentBox.querySelector('.backup-content-search');
          search.value = 'apple';
          search.dispatchEvent(new Event('input'));
          await sleep(100);
          if (dataRows().length !== 1 || nameOf(dataRows()[0]) !== 'Apple pie recipe') {
            out.errors.push('searching apple did not narrow the list to the one matching entry: ' + dataRows().map(nameOf).join(', '));
          }
          search.value = '';
          search.dispatchEvent(new Event('input'));
          await sleep(100);
          const nameHead = contentBox.querySelector('.backup-content-head .backup-content-cell-name');
          if (!nameHead) {
            out.errors.push('the content table has no clickable name column header');
          } else {
            // The table opens already sorted by name ascending, so the header
            // shows as sorted before it is ever clicked.
            let names = dataRows().map(nameOf);
            if (names[0] !== 'Apple pie recipe' || !nameHead.classList.contains('sorted')) {
              out.errors.push('the content table does not open sorted by name ascending: ' + names.join(', '));
            }
            nameHead.click(); // same column again -- flips to descending
            await sleep(100);
            names = dataRows().map(nameOf);
            if (names[0] !== 'Meeting notes' || !nameHead.classList.contains('sorted-desc')) {
              out.errors.push('sorting by name descending does not put Meeting notes first: ' + names.join(', '));
            }
            nameHead.click(); // back to ascending
            await sleep(100);
            names = dataRows().map(nameOf);
            if (names[0] !== 'Apple pie recipe' || nameHead.classList.contains('sorted-desc')) {
              out.errors.push('clicking name a second time did not return to ascending: ' + names.join(', '));
            }
          }
          const dateHead = contentBox.querySelector('.backup-content-head .backup-content-cell-date');
          if (dateHead) {
            dateHead.click(); // new column -- starts ascending
            await sleep(100);
            let names = dataRows().map(nameOf);
            if (names[names.length - 1] !== 'Meeting notes') {
              out.errors.push('sorting by date ascending does not put the never-edited entry last: ' + names.join(', '));
            }
            dateHead.click(); // same column again -- flips to descending
            await sleep(100);
            names = dataRows().map(nameOf);
            if (names[names.length - 1] !== 'Meeting notes') {
              out.errors.push('sorting by date descending does not put the never-edited entry last: ' + names.join(', '));
            }
          }
          search.value = 'no such prompt exists anywhere';
          search.dispatchEvent(new Event('input'));
          await sleep(100);
          const emptyHint = contentBox.querySelector('.backup-content-empty');
          if (dataRows().length !== 0 || !emptyHint || emptyHint.classList.contains('hidden')) {
            out.errors.push('a search with no matches does not show the empty-list hint');
          }
          search.value = '';
          search.dispatchEvent(new Event('input'));
          await sleep(100);
          window.__SMOKE_ARGS__ = [];
          const contentRestoreBtn = contentBox.querySelector('.backup-content-toolbar button');
          if (!contentRestoreBtn) {
            out.errors.push('the content viewer toolbar has no restore button');
          } else {
            contentRestoreBtn.click();
            await sleep(200);
            if (document.getElementById('confirm-modal').classList.contains('hidden')) {
              out.errors.push('restoring from the content viewer does not open the restore confirm dialog');
            } else {
              await click('confirm-ok');
              await sleep(200);
              const args = (window.__SMOKE_ARGS__ || []).find(c => c[0] === 'restore_backup');
              if (!args || args[1].name !== '2026-07-25_18-30-00') {
                out.errors.push('restoring from the content viewer targeted the wrong backup: ' + (args && args[1].name));
              }
            }
          }
        }
      }
    }
    await click('expert-back');
    // Restoring a password-protected backup: the prompt must appear, reject a wrong
    // password with a new message, then accept the right one and confirm the result.
    const until = async (fn) => { for (let i = 0; i < 40 && !fn(); i++) await sleep(100); return fn(); };
    const pwShown = () => !document.getElementById('confirm-input-row').classList.contains('hidden');
    const scopeShown = () => document.getElementById('confirm-cb-data') && !document.getElementById('confirm-modal').classList.contains('hidden');
    document.getElementById('settings-backup-btn').click();
    await sleep(400);
    document.getElementById('backup-import-file').click();
    // 107: a scope-pick dialog (data/settings checkboxes, both preselected) now
    // comes first -- confirm it before the password prompt can appear.
    if (!await until(scopeShown)) {
      out.errors.push('no scope-pick dialog before a full import');
    } else {
      await click('confirm-ok');
    }
    if (!await until(pwShown)) {
      out.errors.push('no password prompt for a protected backup');
    } else {
      const field = document.getElementById('confirm-input');
      if (field.type !== 'password') out.errors.push('password field is not masked');
      // 440: the reveal eye is an ordinary tab stop right after the field, inside the dialog's
      // focus trap (same selector), and it names itself for a screen reader.
      {
        const eye440 = document.getElementById('confirm-input-eye');
        const stops440 = [...document.getElementById('confirm-modal').querySelectorAll('button, input, [tabindex]:not([tabindex="-1"]), select, textarea, a[href]')]
          .filter((el) => !el.disabled && el.offsetParent !== null);
        if (eye440.tabIndex !== 0) out.errors.push('440: the password eye is not a tab stop (tabIndex ' + eye440.tabIndex + ')');
        if (stops440.indexOf(eye440) !== stops440.indexOf(field) + 1) out.errors.push('440: Tab from the password field does not land on the eye');
        eye440.focus();
        if (document.activeElement !== eye440) out.errors.push('440: the password eye cannot take focus');
        if (!eye440.getAttribute('aria-label')) out.errors.push('440: the password eye has no accessible name');
      }
      document.getElementById('confirm-input-eye').click();
      if (field.type !== 'text') out.errors.push('the eye does not reveal the password');
      document.getElementById('confirm-input-eye').click();
      field.value = 'nope';
      document.getElementById('confirm-ok').click();
      await sleep(150);
      if (!await until(pwShown)) out.errors.push('a wrong password did not re-open the prompt');
      document.getElementById('confirm-input').value = 'letmein';
      document.getElementById('confirm-ok').click();
      const done = await until(() => document.getElementById('confirm-msg').textContent.includes('12'));
      if (!done) out.errors.push('no import confirmation after the right password');
      // F20: hotkeys the restore had to give up are named, not silently dropped.
      else if (!/hotkey/i.test(document.getElementById('confirm-msg').textContent)) {
        out.errors.push('the import summary does not mention the dropped hotkeys');
      }
      await click('confirm-ok');
    }
    if (!document.getElementById('settings-backup').classList.contains('hidden')) { await click('expert-back'); await sleep(150); }
"""
