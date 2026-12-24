SECTION = """\
    // 724: the settings page is split into titled sections, in this order, with the
    // English titles (the last one holds the two danger buttons).
    {
      if (document.getElementById('settings').classList.contains('hidden')) await click('gear');
      if (document.getElementById('settings-main').classList.contains('hidden')) {
        await click('expert-back');
        await sleep(50);
      }
      const titles724 = [...document.querySelectorAll('#settings-main .settings-sec-title')]
        .filter((el) => el.getBoundingClientRect().height > 0).map((el) => el.textContent.trim());
      const want724 = ['Appearance', 'Behavior', 'Data', 'System'];
      if (titles724.join('|') !== want724.join('|')) {
        out.errors.push('724: the visible settings section titles are "' + titles724.join('|') + '", expected "' + want724.join('|') + '"');
      }
    }
    // 729: help is the question-mark button in the settings head, left of the close
    // button, visible on the settings page and on the expert page; the expert menu
    // button is the primary button of the System line at normal button size.
    {
      if (document.getElementById('settings').classList.contains('hidden')) await click('gear');
      if (document.getElementById('settings-main').classList.contains('hidden')) {
        await click('expert-back');
        await sleep(50);
      }
      const help729 = document.getElementById('help-open');
      const head729 = document.querySelector('#settings .modal-head');
      const close729 = document.getElementById('settings-close');
      if (!help729 || !head729 || !head729.contains(help729)) {
        out.errors.push('729: help-open is not inside the settings head');
      } else {
        const hr = help729.getBoundingClientRect();
        if (!hr.width || !hr.height) out.errors.push('729: help-open is not visible on the settings page');
        if (!(hr.right <= close729.getBoundingClientRect().left + 1)) out.errors.push('729: help-open is not left of the close button');
        if (!help729.getAttribute('aria-label') || !help729.title) out.errors.push('729: help-open has no accessible name or tooltip');
        const eo729 = document.getElementById('expert-open');
        if (!eo729.classList.contains('ghost-btn') || eo729.classList.contains('primary-btn') || !eo729.closest('#updates-field')) out.errors.push('975: the expert menu button is not a neutral button of the System line');
        const dz385 = document.querySelector('.settings-sec-danger');
        const dzBody385 = dz385 && dz385.querySelector('.settings-btn-row');
        const dzHead385 = dz385 && dz385.querySelector('.backup-list-head');
        if (!dzBody385 || !dzHead385) out.errors.push('385: the reset and delete section has no folding head');
        else {
          if (!dzBody385.classList.contains('hidden') || dzHead385.classList.contains('open')) out.errors.push('385: reset and delete is not closed when settings open');
          dzHead385.click();
          if (dzBody385.classList.contains('hidden') || !dzBody385.querySelector('#reset-settings') || !dzBody385.querySelector('#delete-data')) out.errors.push('385: opening the section does not show both buttons');
          dzHead385.click();
          if (!dzBody385.classList.contains('hidden')) out.errors.push('385: the section does not fold again');
        }
        const nav729 = eo729.parentElement;
        if (!nav729.classList.contains('update-nav') || nav729.lastElementChild !== eo729 || nav729.firstElementChild.id !== 'about-btn') out.errors.push('the System section does not end with About and Expert menu side by side');
        await click('expert-open');
        const hr2 = help729.getBoundingClientRect();
        if (!hr2.width || !hr2.height) out.errors.push('729: help-open is not visible on the expert page');
        await click('expert-back');
      }
    }
    // 730: the screenshot switch is gone from Settings (it lives in the expert menu).
    {
      if (document.getElementById('settings').classList.contains('hidden')) await click('gear');
      if (document.getElementById('settings-main').classList.contains('hidden')) {
        await click('expert-back');
        await sleep(50);
      }
      if (document.getElementById('opt-screenshot-folder')) out.errors.push('730: the screenshot switch is still on the Settings page');
    }
    // 96: the short "Latest X.Y.Z" status keeps the first update line no taller than
    // before, with the longest translation (Romanian).
    // 727: the System section is one line: version status, the check button and the
    // auto-update switch, then About and Expert menu, in English and German at every size.
    {
      if (document.getElementById('settings').classList.contains('hidden')) await click('gear');
      if (document.getElementById('settings-main').classList.contains('hidden')) {
        await click('expert-back');
        await sleep(50);
      }
      const uv = document.getElementById('update-version');
      const aboutBtn = document.getElementById('about-btn');
      const ub = document.getElementById('update-btn');
      const line1 = uv && uv.closest('.update-line');
      if (line1 && aboutBtn && ub) {
        const prevText = uv.textContent;
        uv.textContent = 'Cea mai recenta 2.7.0';
        const lineH = line1.getBoundingClientRect().height;
        uv.textContent = 'Neueste Version bereits installiert';
        const lineHOld = line1.getBoundingClientRect().height;
        if (lineH > lineHOld + 1) {
          out.errors.push('the short status is taller than the old long sentence was: ' + Math.round(lineH) + ' vs ' + Math.round(lineHOld));
        }
        uv.textContent = 'Version 2.7.0';
        // Row 1: check button and version on the left, the auto switch flush right; row 2: About (left) and Expert menu (right) as two equal buttons.
        const field727 = document.getElementById('updates-field');
        const autoGrid727 = field727.querySelector('.update-auto');
        const nav727 = field727.querySelector('.update-nav');
        const sw727 = document.getElementById('opt-autoupdate');
        const ex727 = document.getElementById('expert-open');
        if (!line1.contains(ub) || !line1.contains(uv) || !autoGrid727 || !line1.contains(autoGrid727) || !autoGrid727.contains(sw727) || !nav727 || !nav727.contains(aboutBtn) || !nav727.contains(ex727)) {
          out.errors.push('727: the System section is not laid out in its two rows');
        }
        const rect = (el) => el.getBoundingClientRect();
        const check727 = (label) => {
          const at = label + ' at ' + window.innerWidth + 'px';
          const mids = [ub, uv].map((k) => { const r = rect(k); return r.top + r.height / 2; });
          if (Math.abs(mids[0] - mids[1]) > 4) out.errors.push('727: the check button and version are not on one line in ' + at);
          if (!(rect(uv).left >= rect(ub).right - 1)) out.errors.push('727: the version is not right of the check button in ' + at);
          const cut = [uv, aboutBtn, ub, ex727].filter((el) => el.scrollWidth > el.clientWidth + 1);
          if (cut.length) out.errors.push('727: ' + cut.map((el) => el.id).join(', ') + ' cut in ' + at);
          const fr = rect(field727);
          if (Math.abs(rect(sw727.closest('label')).right - fr.right) > 1.5) out.errors.push('727: the auto update switch is not flush right in ' + at);
          if (window.innerWidth >= 900) {
            const swMid = rect(sw727).top + rect(sw727).height / 2;
            if (Math.abs(swMid - mids[0]) > 6) out.errors.push('727: the auto update switch left the first line in ' + at);
          }
          const ar = rect(aboutBtn), er = rect(ex727);
          if (Math.abs(ar.top - er.top) > 1 || !(er.left >= ar.right - 1)) out.errors.push('727: About and Expert menu are not side by side in ' + at);
          if (Math.abs(ar.width - er.width) > 1.5) out.errors.push('727: About and Expert menu differ in width in ' + at);
          if (Math.abs(ar.left - fr.left) > 1.5 || Math.abs(er.right - fr.right) > 1.5) out.errors.push('727: the About/Expert row does not span the section in ' + at);
          if (ar.top - Math.max(rect(ub).bottom, rect(sw727).bottom) < 8) out.errors.push('727: the About/Expert row has no room above it in ' + at);
          const swLabel727 = sw727.closest('label').querySelector('span');
          if (swLabel727.scrollWidth > swLabel727.clientWidth + 1 || rect(swLabel727).height > 40) out.errors.push('727: the auto update label wraps in ' + at);
        };
        check727('the page language');
        const swSpan727 = sw727.closest('label').querySelector('span');
        const ubLabel727 = ub.querySelector('.btn-label') || ub;
        const prev727 = [aboutBtn.textContent, ubLabel727.textContent, swSpan727.textContent];
        aboutBtn.textContent = 'Über';
        ubLabel727.textContent = 'Updates suchen';
        swSpan727.textContent = 'Automatische Updates';
        uv.textContent = 'Update v2.10.0';
        check727('German');
        [aboutBtn.textContent, ubLabel727.textContent, swSpan727.textContent] = prev727;
        if (document.querySelector('.update-row, .update-actions')) out.errors.push('727: the old update grid markup is still there');
        uv.textContent = prevText;
      } else {
        out.errors.push('update-line, about-btn or update-btn missing from the settings panel');
      }
    }
    // 108: reset-settings and delete-data carry their full labels. In English
    // they stay on one line; a long translation (German "Einstellungen
    // zurücksetzen", Dutch "Alle gegevens verwijderen") may wrap to two lines.
    // The flex-row default stretch means a single wrapped button grows the WHOLE
    // row, so compare against the row's own single-line reference height rather
    // than siblings. 725: both sit in the danger section, red at rest.
    {
      if (document.getElementById('settings-main').classList.contains('hidden')) {
        document.getElementById('expert-open').click();
        await sleep(50);
      }
      const reset = document.getElementById('reset-settings');
      const del = document.getElementById('delete-data');
      const dangerSec = document.querySelector('.settings-sec-danger');
      // The section is folded until opened; open it for the measurements and fold it again after.
      const dzHead725 = dangerSec && dangerSec.querySelector('.backup-list-head');
      const dzClosed725 = !!dzHead725 && !dzHead725.classList.contains('open');
      if (dzClosed725) dzHead725.click();
      if (!reset || !del || !dangerSec) {
        out.errors.push('reset-settings, delete-data or the danger section missing from the settings panel');
      } else if (!dangerSec.contains(reset) || !dangerSec.contains(del)) {
        out.errors.push('725: reset-settings and delete-data are not inside the danger section');
      } else if (reset.getBoundingClientRect().height < 10) {
        out.errors.push('the danger section is not visible at ' + window.innerWidth + 'px');
      } else {
        const prevReset = reset.textContent;
        const prevDel = del.textContent;
        const rowH = () => Math.round(reset.getBoundingClientRect().height);
        reset.textContent = 'Reset';
        del.textContent = 'Delete';
        const baseH = rowH();
        // The full English labels stay on one line.
        reset.textContent = 'Reset settings';
        del.textContent = 'Delete all data';
        if (rowH() > baseH + 1) {
          out.errors.push('the danger buttons wrap with the English labels at ' + window.innerWidth + 'px: ' + baseH + ' -> ' + rowH());
        }
        // Long translations may wrap to two lines, but both buttons grow
        // together, never beyond two lines, and no label spills sideways.
        reset.textContent = 'Einstellungen zurücksetzen';
        del.textContent = 'Alle gegevens verwijderen';
        const longH = rowH();
        const hs = [reset, del].map((b) => Math.round(b.getBoundingClientRect().height));
        const spill = [reset, del].some((b) => b.scrollWidth > b.clientWidth + 1);
        reset.textContent = prevReset;
        del.textContent = prevDel;
        if (longH > baseH * 2) {
          out.errors.push('the danger buttons grow past two lines with long labels at ' + window.innerWidth + 'px: ' + baseH + ' -> ' + longH);
        }
        if (new Set(hs).size > 1) {
          out.errors.push('the danger buttons differ in height with long labels at ' + window.innerWidth + 'px: ' + hs.join('/'));
        }
        if (spill) {
          out.errors.push('a danger button label overflows its button at ' + window.innerWidth + 'px');
        }
        // 725: red at rest, and the last button of the page.
        const probe725 = document.createElement('span');
        probe725.style.color = 'var(--danger-text)';
        document.body.appendChild(probe725);
        const danger725 = getComputedStyle(probe725).color;
        probe725.remove();
        if (getComputedStyle(del).color !== danger725) {
          out.errors.push('725: delete-data is not red at rest: ' + getComputedStyle(del).color + ' vs ' + danger725);
        }
        if (getComputedStyle(reset).color !== danger725) {
          out.errors.push('725: reset-settings is not red at rest: ' + getComputedStyle(reset).color + ' vs ' + danger725);
        }
        const btns725 = document.querySelectorAll('#settings-main button');
        if (btns725[btns725.length - 1] !== del) out.errors.push('725: delete-data is not the last button of the settings page');
        const titles725 = [...document.querySelectorAll('#settings-main .settings-sec-title, #settings-main .settings-sec-danger .backup-list-head')]
          .filter((el) => el.getBoundingClientRect().height > 0).map((el) => el.textContent.trim());
        if (titles725.length !== 5 || titles725[4] !== 'Reset and delete') {
          out.errors.push('725: the visible section titles are "' + titles725.join('|') + '", expected five ending in Reset and delete');
        }
      }
      if (dzClosed725 && dzHead725.classList.contains('open')) dzHead725.click();
    }
    // 109: win-controls and Save share --winctl-w. Also: switching the bar
    // buttons off (barToggles off) must not shift them. Only checked >= 700px:
    // below the header's own ~690px wrap breakpoint, header-actions becomes the
    // SOLE item on its wrapped line and `.header`'s justify-content:space-between
    // has no second item left to space against, so it falls back to packing left
    // instead of right -- a pre-existing quirk outside this point's scope, and
    // exactly why the spec only asks for 900px/1280px here.
    {
      if (!document.getElementById('settings').classList.contains('hidden')) {
        await click('settings-close');
        await sleep(50);
      }
      if (document.getElementById('hide-bottom')) out.errors.push('971: the input bar still has a hide button');
      const winControls = document.querySelector('.win-controls');
      const saveBtn = document.getElementById('save');
      if (document.getElementById('hide-top')) out.errors.push('700: the top bar still has a hide button');
      // 704: each bar button names its own bar in the tooltip and the accessible name.
      for (const [id704, want704] of [['show-bottom', 'Show input bar'], ['show-top', 'Show top bar']]) {
        const el704 = document.getElementById(id704);
        if (!el704) { out.errors.push('704: ' + id704 + ' is missing'); continue; }
        if (el704.getAttribute('aria-label') !== want704) out.errors.push('704: ' + id704 + ' has the accessible name "' + el704.getAttribute('aria-label') + '"');
        if (!(el704.title || '').startsWith(want704)) out.errors.push('704: ' + id704 + ' has the tooltip "' + el704.title + '"');
      }
      // 705: with an empty composer the disabled Save button is plain grey (the
      // surface colour), not a faded accent.
      if (saveBtn) {
        const colorOf705 = (v) => {
          const d = document.createElement('div');
          d.style.background = 'var(' + v + ')';
          document.body.appendChild(d);
          const c = getComputedStyle(d).backgroundColor;
          d.remove();
          return c;
        };
        if (!saveBtn.disabled) out.errors.push('705: the save button is enabled with an empty composer');
        else {
          const bg705 = getComputedStyle(saveBtn).backgroundColor;
          if (bg705 !== colorOf705('--surface-2')) out.errors.push('705: the disabled save button is ' + bg705 + ', not the surface colour');
          if (bg705 === colorOf705('--accent-strong')) out.errors.push('705: the disabled save button still wears the accent colour');
          if (getComputedStyle(saveBtn).opacity !== '1') out.errors.push('705: the disabled save button is faded instead of grey');
        }
      }
      if (!winControls || !saveBtn) {
        out.errors.push('win-controls or save missing');
      } else if (window.innerWidth >= 700) {
        const wcRightBefore = Math.round(winControls.getBoundingClientRect().right);
        const saveRightBefore = Math.round(saveBtn.getBoundingClientRect().right);
        document.body.classList.add('noflag-barToggles');
        const wcRightAfter = Math.round(winControls.getBoundingClientRect().right);
        const saveRightAfter = Math.round(saveBtn.getBoundingClientRect().right);
        document.body.classList.remove('noflag-barToggles');
        if (Math.abs(wcRightAfter - wcRightBefore) > 1 || Math.abs(saveRightAfter - saveRightBefore) > 1) {
          out.errors.push('hiding the bar-toggle buttons shifts win-controls/save at ' + window.innerWidth + 'px');
        }
      }
    }
    // 700 / 701: the top bar keeps five buttons with the chain button, hiding the bar lives in
    // the right-click menu, and the header dividers group content from window controls.
    {
      if (!document.getElementById('settings').classList.contains('hidden')) {
        await click('settings-close');
        await sleep(50);
      }
      const shown = (el) => getComputedStyle(el).display !== 'none';
      const ids = () => [...document.querySelectorAll('.header-actions > button')].filter(shown).map((b) => b.id);
      const got = ids().join(',');
      // Search is hidden below 760px by design.
      const want = window.innerWidth <= 760 ? 'library-btn,chain-btn,pin-top,gear' : 'library-btn,global-search-btn,chain-btn,pin-top,gear';
      if (got !== want) out.errors.push('700: the visible top bar buttons are ' + got);
      if (document.getElementById('grid-tag-btn')) out.errors.push('700: the grid tag filter button is back');
      const chainBtn = document.getElementById('chain-btn');
      if (!shown(chainBtn)) out.errors.push('700: the chain button is hidden while no chain runs');
      // 701: one divider between content and window buttons without the grid size fields.
      const sepInfo = () => [...document.querySelectorAll('.header-actions > .header-sep')].filter(shown).map((s) => Math.round(s.getBoundingClientRect().left));
      const xOf = (id) => document.getElementById(id).getBoundingClientRect().left;
      const hadQuick = document.body.classList.contains('flag-quickGrid');
      document.body.classList.remove('flag-quickGrid');
      const one = sepInfo();
      if (one.length !== 1) {
        out.errors.push('701: expected exactly one header divider without the grid size fields, got ' + one.length);
      } else if (!(one[0] > xOf(shown(document.getElementById('global-search-btn')) ? 'global-search-btn' : 'library-btn') && one[0] < xOf('pin-top'))) {
        out.errors.push('701: the header divider is not between search and pin: ' + one[0]);
      }
      document.body.classList.add('flag-quickGrid');
      if (sepInfo().length !== 2) out.errors.push('701: expected two header dividers with the grid size fields, got ' + sepInfo().length);
      if (!hadQuick) document.body.classList.remove('flag-quickGrid');
      // 972: the logo is plain branding; clicking it opens nothing.
      {
        const logo972 = document.getElementById('app-logo');
        const before972 = (window.__SMOKE_CALLS__ || []).filter((c) => c === 'open_repo').length;
        if (logo972) logo972.click();
        await sleep(100);
        const after972 = (window.__SMOKE_CALLS__ || []).filter((c) => c === 'open_repo').length;
        if (!logo972) out.errors.push('972: the logo is missing');
        else if (after972 !== before972) out.errors.push('972: clicking the logo still opens the project page');
        if (logo972 && getComputedStyle(logo972).cursor === 'pointer') out.errors.push('972: the logo still shows a pointer cursor');
        if (logo972 && logo972.hasAttribute('title')) out.errors.push('972: the logo still has a tooltip');
      }
      // Hide top bar: right-click on the gear, then the menu row.
      const tbMenu = document.querySelector('.toolbar-menu');
      document.getElementById('gear').dispatchEvent(new MouseEvent('contextmenu', { bubbles: true, cancelable: true, clientX: 300, clientY: 40 }));
      await sleep(150);
      let hideRow = tbMenu && [...tbMenu.querySelectorAll('button')].find((b) => b.textContent.trim() === 'Hide top bar');
      // 971: the input bar's row sits directly under the top bar's row and hides the composer.
      if (hideRow) {
        const bottomRow971 = hideRow.nextElementSibling;
        if (!bottomRow971 || bottomRow971.textContent.trim() !== 'Hide input bar') {
          out.errors.push('971: the toolbar menu has no Hide input bar row under Hide top bar');
        } else {
          bottomRow971.click();
          await sleep(150);
          if (!document.body.classList.contains('no-composer')) out.errors.push('971: Hide input bar did not hide the input bar');
          if (document.body.classList.contains('no-header')) out.errors.push('971: Hide input bar also hid the top bar');
          if (!tbMenu.classList.contains('hidden')) out.errors.push('971: the toolbar menu stayed open after Hide input bar');
          await click('show-bottom');
          await sleep(700);
          document.getElementById('gear').dispatchEvent(new MouseEvent('contextmenu', { bubbles: true, cancelable: true, clientX: 300, clientY: 40 }));
          await sleep(150);
          hideRow = [...tbMenu.querySelectorAll('button')].find((b) => b.textContent.trim() === 'Hide top bar');
        }
      }
      if (!tbMenu || tbMenu.classList.contains('hidden')) {
        out.errors.push('700: right-clicking the gear did not open the toolbar menu');
      } else if (!hideRow) {
        out.errors.push('700: the toolbar menu has no Hide top bar row');
      } else {
        hideRow.click();
        await sleep(150);
        if (!document.body.classList.contains('no-header')) out.errors.push('700: Hide top bar did not hide the top bar');
        if (!tbMenu.classList.contains('hidden')) out.errors.push('700: the toolbar menu stayed open after Hide top bar');
        await click('show-top');
      }
      document.querySelector('.brand').dispatchEvent(new MouseEvent('contextmenu', { bubbles: true, cancelable: true, clientX: 120, clientY: 40 }));
      await sleep(150);
      if (!tbMenu || tbMenu.classList.contains('hidden')) out.errors.push('700: right-clicking the top bar did not open the toolbar menu');
      document.body.dispatchEvent(new PointerEvent('pointerdown', { bubbles: true }));
      await sleep(100);
    }
    // 426: a double-click on any of the three bar buttons folds/unfolds both
    // bars together while barToggleBoth stays on; a single click is untouched
    // either way. The second click of a real double-click lands where the first
    // button was and no longer on the button, so dbl() clicks the button at its
    // centre and then the element found at the same point.
    {
      if (!document.getElementById('settings').classList.contains('hidden')) {
        await click('settings-close');
        await sleep(50);
      }
      const clickAt = (el, x, y) => el.dispatchEvent(new MouseEvent('click', { bubbles: true, cancelable: true, clientX: x, clientY: y, view: window }));
      const dbl = async (id, twice) => {
        const el = document.getElementById(id);
        const r = el.getBoundingClientRect();
        const x = r.left + r.width / 2, y = r.top + r.height / 2;
        clickAt(el, x, y);
        await sleep(60);
        if (twice) clickAt(document.elementFromPoint(x, y) || document.body, x, y);
        await sleep(600);
      };
      const bothHidden = () => document.body.classList.contains('no-header') && document.body.classList.contains('no-composer');
      const bothShown = () => !document.body.classList.contains('no-header') && !document.body.classList.contains('no-composer');
      // Hiding lives in the toolbar menu: input bar first, then the top bar (the
      // menu opens from the top bar, so it has to stay until last).
      const hideVia = async (label) => {
        document.getElementById('gear').dispatchEvent(new MouseEvent('contextmenu', { bubbles: true, cancelable: true, clientX: 300, clientY: 40 }));
        await sleep(150);
        const row = [...document.querySelectorAll('.toolbar-menu button')].find((b) => b.textContent.trim() === label);
        if (row) row.click();
        else out.errors.push('426: the toolbar menu has no row ' + label);
        await sleep(600);
      };
      await hideVia('Hide input bar');
      await hideVia('Hide top bar');
      if (!bothHidden()) out.errors.push('426: hiding both bars through the toolbar menu failed');
      await dbl('show-bottom', true);
      if (!bothShown()) out.errors.push('426: double-clicking show-bottom did not unfold both bars');
      // Switch barToggleBoth off through its real expert switch, same idiom as
      // the prompt-hotkey-paste option above.
      const expertRow426 = async (label) => {
        const hit = () => [...document.querySelectorAll('#expert-flags .switch-field')]
          .find(r => ((r.querySelector('span') || {}).textContent || '').includes(label));
        if (hit()) return hit();
        for (const tb of [...document.querySelectorAll('#expert-tabs-bar .expert-tab')]) {
          tb.click();
          await sleep(200);
          if (hit()) return hit();
        }
        return null;
      };
      document.getElementById('settings').classList.remove('hidden');
      await click('expert-open');
      const bothRow = await expertRow426('restores both bars');
      if (!bothRow) {
        out.errors.push('426: the double-click-folds-both option is missing from the expert menu');
      } else {
        bothRow.querySelector('input.switch').click();
        await sleep(200);
        await click('expert-back');
        document.getElementById('settings').classList.add('hidden');
        await hideVia('Hide input bar');
        await hideVia('Hide top bar');
        await dbl('show-bottom', true);
        if (!document.body.classList.contains('no-header')) {
          out.errors.push('426: double-click still unfolded the other bar with the option off');
        }
        if (document.body.classList.contains('no-composer')) {
          out.errors.push('426: the plain single click stopped working with the option off');
        }
        // Bring the top bar back, then put the option back for the rest of the run.
        await click('show-top');
        document.getElementById('settings').classList.remove('hidden');
        await click('expert-open');
        const backRow = await expertRow426('restores both bars');
        if (backRow) { backRow.querySelector('input.switch').click(); await sleep(200); }
        const firstTab426 = document.querySelector('#expert-tabs-bar .expert-tab');
        if (firstTab426) { firstTab426.click(); await sleep(200); }
        await click('expert-back');
        document.getElementById('settings').classList.add('hidden');
      }
    }
    // 822: the second click of a double-click is recognised by position and time, not
    // by a dblclick event. Both clicks on the restore button within 500 ms and 8 px
    // unfold both bars; the same two clicks 700 ms apart, or 40 px apart, bring back
    // the input bar only.
    {
      const clickAt = (el, x, y) => el.dispatchEvent(new MouseEvent('click', { bubbles: true, cancelable: true, clientX: x, clientY: y, view: window }));
      const hideVia = async (label) => {
        document.getElementById('gear').dispatchEvent(new MouseEvent('contextmenu', { bubbles: true, cancelable: true, clientX: 300, clientY: 40 }));
        await sleep(150);
        const row = [...document.querySelectorAll('.toolbar-menu button')].find((b) => b.textContent.trim() === label);
        if (row) row.click();
        await sleep(600);
      };
      const reset = async () => {
        if (document.body.classList.contains('no-composer')) clickAt(document.getElementById('show-bottom'), 300, 300);
        await sleep(100);
        if (document.body.classList.contains('no-header')) clickAt(document.getElementById('show-top'), 300, 300);
        await sleep(700);
      };
      const pair = async (gap, dx) => {
        await reset();
        await hideVia('Hide input bar');
        await hideVia('Hide top bar');
        const hb = document.getElementById('show-bottom');
        const r = hb.getBoundingClientRect();
        const x = r.left + r.width / 2, y = r.top + r.height / 2;
        clickAt(hb, x, y);
        await sleep(gap);
        const second = document.elementFromPoint(x + dx, y) || document.body;
        let reached = 0;
        const seen = () => { reached++; };
        window.addEventListener('pointerdown', seen);
        second.dispatchEvent(new PointerEvent('pointerdown', { bubbles: true, cancelable: true, clientX: x + dx, clientY: y }));
        window.removeEventListener('pointerdown', seen);
        clickAt(second, x + dx, y);
        await sleep(60);
        return [document.body.classList.contains('no-header'), document.body.classList.contains('no-composer'), reached];
      };
      const quick = await pair(60, 0);
      if (quick[0] || quick[1]) out.errors.push('822: two quick clicks on show-bottom did not unfold both bars: ' + quick);
      if (quick[2] !== 0) out.errors.push('822: the press of the second click still reached the page under the pointer');
      const pressed = await pair(60, 40);
      if (pressed[2] !== 1) out.errors.push('822: a press 40 px away was held back');
      const slow = await pair(700, 0);
      if (!slow[0] || slow[1]) out.errors.push('822: two clicks 700 ms apart changed more than the composer: ' + slow);
      const apart = await pair(60, 40);
      if (!apart[0] || apart[1]) out.errors.push('822: a second click 40 px away changed more than the composer: ' + apart);
      await reset();
      if (document.body.classList.contains('no-header') || document.body.classList.contains('no-composer')) {
        out.errors.push('822: the bars did not come back after the checks');
      }
    }
    // 427: a synthesised "copy" sound plays on every successful copy -- exactly
    // once, only while the switch is on, never at volume 0. A stand-in
    // AudioContext counts real oscillator starts; four different prompt ids
    // keep the per-prompt copy cooldown out of the way without touching it.
    {
      window.__BEEP_COUNT__ = 0;
      window.AudioContext = window.webkitAudioContext = function () {
        return {
          currentTime: 0,
          createOscillator: () => ({ frequency: { value: 0 }, connect() { return this; }, start() { window.__BEEP_COUNT__++; }, stop() {} }),
          createGain: () => ({ gain: { setValueAtTime() {}, linearRampToValueAtTime() {} }, connect() { return this; } }),
          destination: {},
        };
      };
      const expertRow427 = async (label) => {
        const hit = () => [...document.querySelectorAll('#expert-flags .switch-field')]
          .find(r => ((r.querySelector('span') || {}).textContent || '').includes(label));
        if (hit()) return hit();
        for (const tb of [...document.querySelectorAll('#expert-tabs-bar .expert-tab')]) {
          tb.click();
          await sleep(200);
          if (hit()) return hit();
        }
        return null;
      };
      const valueRow427 = () => [...document.querySelectorAll('#expert-flags .value-field')]
        .find(r => ((r.querySelector('.value-head span') || {}).textContent || '').includes('Copy sound volume'));
      document.getElementById('settings').classList.remove('hidden');
      await click('expert-open');
      const soundRow = await expertRow427('Sound on copy');
      if (!soundRow) {
        out.errors.push('427: the copy-sound option is missing from the expert menu');
      } else {
        soundRow.querySelector('input.switch').click();
        await sleep(200);
        window.__FIRE__('prompt-hotkey', 'p0');
        await sleep(300);
        if (window.__BEEP_COUNT__ !== 1) out.errors.push('427: turning copySound on did not play a beep on copy: ' + window.__BEEP_COUNT__);
        window.__FIRE__('prompt-hotkey', 'p2');
        await sleep(300);
        if (window.__BEEP_COUNT__ !== 2) out.errors.push('427: a second copy did not play a second beep: ' + window.__BEEP_COUNT__);
        // Volume 0 must play nothing.
        const volRow = valueRow427();
        if (!volRow) {
          out.errors.push('427: the copy-sound-volume slider is missing from the expert menu');
        } else {
          const slider = volRow.querySelector('input.value-range');
          slider.value = 0;
          slider.dispatchEvent(new Event('input', { bubbles: true }));
          slider.dispatchEvent(new Event('change', { bubbles: true }));
          await sleep(200);
        }
        window.__FIRE__('prompt-hotkey', 'p4');
        await sleep(300);
        if (window.__BEEP_COUNT__ !== 2) out.errors.push('427: volume 0 still played a beep: ' + window.__BEEP_COUNT__);
        // Switching the option off must play nothing either, even back at a normal volume.
        if (volRow) {
          const slider = volRow.querySelector('input.value-range');
          slider.value = 30;
          slider.dispatchEvent(new Event('input', { bubbles: true }));
          slider.dispatchEvent(new Event('change', { bubbles: true }));
          await sleep(200);
        }
        // Re-fetch the row: copySound gates copySoundVolume's visibility, so its own
        // switch is a GATING_FLAGS member and toggling it just rebuilt the whole
        // tab -- the earlier `soundRow` element is now detached from the document.
        const soundRowOff = await expertRow427('Sound on copy');
        if (soundRowOff) soundRowOff.querySelector('input.switch').click();
        await sleep(200);
        window.__FIRE__('prompt-hotkey', 'p6');
        await sleep(300);
        if (window.__BEEP_COUNT__ !== 2) out.errors.push('427: copySound off still played a beep: ' + window.__BEEP_COUNT__);
        const firstTab427 = document.querySelector('#expert-tabs-bar .expert-tab');
        if (firstTab427) { firstTab427.click(); await sleep(200); }
      }
      await click('expert-back');
      document.getElementById('settings').classList.add('hidden');
    }
    // 431: the password-skip switch and its length slider are gone, also once the
    // clipboard inbox itself is on; the skip is always active.
    {
      const valueRow431 = (label) => [...document.querySelectorAll('#expert-flags .value-field')]
        .find(r => ((r.querySelector('.value-head span') || {}).textContent || '').includes(label));
      document.getElementById('settings').classList.remove('hidden');
      await click('expert-open');
      const watcherRow = await expertRow('Record copies from other apps');
      if (!watcherRow) {
        out.errors.push('431: the record-copies option is missing from the expert menu');
      } else {
        watcherRow.querySelector('input.switch').click();
        await sleep(200);
        if (await expertRow('Skip likely passwords')) {
          out.errors.push('431: the password-skip switch is still in the expert menu');
        }
        if (valueRow431('Password guess minimum length')) {
          out.errors.push('431: the minimum-length slider is still in the expert menu');
        }
        // Switching the inbox off with items still collected asks once whether to
        // keep them (the fixture's inbox holds one item). Every answer is probed:
        // keep, delete and Escape; the last leaves the switch off, the shipped default.
        const confirmBox431 = document.getElementById('confirm-modal');
        const clipCalls431 = (cmd) => (window.__SMOKE_ARGS__ || []).filter(([c]) => c === cmd).length;
        const switchWatcher431 = async (answer) => {
          const row = await expertRow('Record copies from other apps');
          const sw = row && row.querySelector('input.switch');
          if (!sw) { out.errors.push('431: the record-copies switch vanished'); return false; }
          window.__SMOKE_ARGS__ = [];
          sw.click();
          await sleep(300);
          if (sw.checked) return true; // switched on: nothing to answer
          if (confirmBox431.classList.contains('hidden')) {
            out.errors.push('431: switching the inbox off with items did not ask what to do with them');
            return false;
          }
          if (answer === 'keep') document.getElementById('confirm-cancel').click();
          else if (answer === 'delete') document.getElementById('confirm-ok').click();
          else document.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true }));
          await sleep(300);
          if (!confirmBox431.classList.contains('hidden')) {
            out.errors.push('431: the inbox keep/delete question stayed open after the answer ' + answer);
            confirmBox431.classList.add('hidden');
          }
          const cleared = clipCalls431('clip_inbox_clear');
          if (answer === 'delete' && cleared !== 1) out.errors.push('431: deleting the collected items called clip_inbox_clear ' + cleared + ' times');
          if (answer !== 'delete' && cleared !== 0) out.errors.push('431: answer ' + answer + ' still cleared the inbox');
          return true;
        };
        await switchWatcher431('keep');
        await switchWatcher431('on');
        await switchWatcher431('delete');
        await switchWatcher431('on');
        await switchWatcher431('escape');
        const watcherEnd431 = await expertRow('Record copies from other apps');
        if (watcherEnd431 && watcherEnd431.querySelector('input.switch').checked) {
          out.errors.push('431: the inbox switch did not end up off');
        }
        await sleep(200);
        const firstTab431 = document.querySelector('#expert-tabs-bar .expert-tab');
        if (firstTab431) { firstTab431.click(); await sleep(150); }
      }
      await click('expert-back');
      document.getElementById('settings').classList.add('hidden');
    }
    // 108: Save must fit --winctl-w in every language. A word that is too long
    // widens the button instead of overflowing it, so its width is compared with
    // the one it has for the English word.
    {
      const saveBtn = document.getElementById('save');
      if (saveBtn) {
        const prev = saveBtn.textContent;
        saveBtn.textContent = 'Save';
        const fixed = saveBtn.getBoundingClientRect().width;
        if (!fixed) out.errors.push('108: the save button is not showing at ' + window.innerWidth + 'px');
        for (const word of ['Speichern', 'Enregistrer', 'Guardar', 'Salva', 'Salvar', 'Zapisz', 'Opslaan', 'Kaydet', 'Salveaza', '保存']) {
          saveBtn.textContent = word;
          if (saveBtn.getBoundingClientRect().width > fixed + 1) {
            out.errors.push('save button overflows with "' + word + '" at ' + window.innerWidth + 'px');
          }
        }
        saveBtn.textContent = prev;
      }
    }
    // 275: the longest translation of About, Check for updates and the version
    // status in each UI language must not overflow its own box, at the
    // two smallest viewports the suite runs.
    if (window.innerWidth <= 740) {
      const aboutBtn = document.getElementById('about-btn');
      const updateBtn = document.getElementById('update-btn');
      const updateVersion = document.getElementById('update-version');
      if (!aboutBtn || !updateBtn || !updateVersion) {
        out.errors.push('about-btn, update-btn or update-version missing at ' + window.innerWidth + 'px');
      } else {
        // Hidden settings give every control an empty box, which "fits" any text.
        const settings275 = document.getElementById('settings');
        const field275 = document.getElementById('updates-field');
        settings275.classList.remove('hidden');
        if (!aboutBtn.clientWidth || !updateBtn.clientWidth) {
          out.errors.push('275: the update controls are not showing at ' + window.innerWidth + 'px');
        }
        const fits = (el) => el.scrollHeight <= el.clientHeight + 1 && el.scrollWidth <= el.clientWidth + 1;
        const prevAbout = aboutBtn.textContent;
        for (const word of ['About', 'Über', 'Acerca de', 'Informazioni', 'Sobre', 'O programie', '关于', 'バージョン情報', 'Over', 'Hakkında', 'Despre', 'À propos']) {
          aboutBtn.textContent = word;
          if (!fits(aboutBtn)) out.errors.push('about-btn overflows with "' + word + '" at ' + window.innerWidth + 'px');
        }
        aboutBtn.textContent = prevAbout;
        const updateLabel = updateBtn.querySelector('.btn-label') || updateBtn;
        const prevUpdate = updateLabel.textContent;
        for (const word of ['Check for updates', 'Update suchen', 'Buscar actualizaciones', 'Cerca aggiornamenti',
          'Verificar atualizações', 'Sprawdź aktualizacje', '检查更新', 'アップデートを確認', 'Controleren op updates',
          'Güncellemeleri denetle', 'Caută actualizări', 'Rechercher des mises à jour']) {
          updateLabel.textContent = word;
          // The button grows with its label, so it can only overflow the field around it.
          const past = updateBtn.getBoundingClientRect().right > field275.getBoundingClientRect().right + 1;
          if (past || !fits(updateBtn)) out.errors.push('update-btn overflows with "' + word + '" at ' + window.innerWidth + 'px');
        }
        updateLabel.textContent = prevUpdate;
        const prevVersion = updateVersion.textContent;
        for (const word of ['Version 2.7.0', 'Version 2.7.0', 'Versión 2.7.0', 'Versione 2.7.0', 'Versão 2.7.0',
          'Wersja 2.7.0', '版本 2.7.0', 'バージョン 2.7.0', 'Versie 2.7.0', 'Sürüm 2.7.0', 'Versiunea 2.7.0']) {
          updateVersion.textContent = word;
          if (!fits(updateVersion)) {
            out.errors.push('update-version is cut off or wraps with "' + word + '" at ' + window.innerWidth + 'px');
          }
        }
        updateVersion.textContent = prevVersion;
        settings275.classList.add('hidden');
      }
    }
    // The changelog popup renders the release Markdown instead of dumping it, and
    // grows with the text rather than clipping it.
    await click('update-btn');
    await sleep(750);
    await click('update-version');
    const notes = document.getElementById('update-modal-notes');
    if (document.getElementById('update-modal').classList.contains('hidden')) {
      out.errors.push('the changelog popup did not open');
    } else {
      if (!notes.querySelector('h3') || !notes.querySelector('li') || !notes.querySelector('table')) {
        out.errors.push('the changelog is not rendered as markup');
      }
      if (/[#*`|]/.test(notes.textContent)) {
        out.errors.push('raw Markdown left in the changelog: ' + notes.textContent.slice(0, 60));
      }
      if (notes.textContent.includes('9.9.9')) out.errors.push('the changelog repeats the version from its own title');
      if (notes.scrollHeight > notes.clientHeight + 1 && getComputedStyle(notes).overflowY !== 'auto') {
        out.errors.push('long release notes cannot be scrolled');
      }
      await click('update-modal-cancel');
    }
    // The appearance scales are user-tunable, so the layout has to survive them being
    // raised - the same guards once more with modal/icon/composer zoom at 130%.
    const zoomed = document.documentElement.style;
    document.getElementById('settings').classList.add('hidden');
    for (const v of ['--modal-zoom', '--composer-zoom', '--primary-zoom']) {
      zoomed.setProperty(v, '1.3');
    }
    await sleep(400);
    layoutScan('main window at 130% scale');
    mustReach('main window at 130% scale', '.win-btn, .composer > button');
    await click('library-btn');
    layoutScan('library at 130% scale');
    await click('library-close');
    document.getElementById('settings').classList.remove('hidden');
    await sleep(250);
    layoutScan('settings at 130% scale');
    // Clipped away by a dialog that cannot scroll counts as unreachable: elementFromPoint
    // respects the clip, and scrollIntoView has nothing to scroll.
    mustReach('settings at 130% scale', '#settings-main button, #settings-main select');
    // 516: the redesigned About dialog at 130% scale.
    document.getElementById('about-btn').click();
    await sleep(150);
    if (window.__ABOUT_FITS_CHECK__) window.__ABOUT_FITS_CHECK__('130% scale');
    document.getElementById('about-ok').click();
    await sleep(120);
    await click('expert-open');
    layoutScan('expert menu at 130% scale');
    // Indentation is the only thing that says which setting belongs to which
    // toggle. Every nested row has to actually step in, one level per depth.
    for (const el of document.querySelectorAll('#expert-flags .expert-sub')) {
      const depth = Number(el.style.getPropertyValue('--expert-depth') || 0);
      const inset = parseFloat(getComputedStyle(el).marginLeft) || 0;
      if (!(depth > 0)) out.layout.push('expert menu: a nested row carries no depth');
      else if (inset < depth * 10) {
        out.layout.push('expert menu: a depth-' + depth + ' row is indented ' +
          Math.round(inset) + 'px, so it does not read as nested');
      }
    }
    await click('expert-back');
    document.getElementById('settings').classList.add('hidden');
    for (const v of ['--modal-zoom', '--composer-zoom', '--primary-zoom']) {
      zoomed.removeProperty(v);
    }
    await sleep(300);
    // Leave the theme editor open so the scans below measure its real layout.
    document.getElementById('settings').classList.remove('hidden');
    {
      const themeSel914 = document.getElementById('theme-select');
      themeSel914.value = '__theme-editor';
      themeSel914.dispatchEvent(new Event('change', { bubbles: true }));
      await sleep(250);
    }
    // Every dropdown and swatch in the theme editor is anchored low in the window -
    // exactly where a popover used to open past the bottom edge. Open the LAST of
    // each kind, which is the worst case, and let the popover scan judge it.
    const lastVisible = (sel) => [...document.querySelectorAll(sel)]
      .filter(e => e.getClientRects().length).pop();
    for (const [sel, what] of [['#theme-modal select', 'theme editor dropdown'],
                               ['#theme-modal .theme-swatch', 'theme editor colour']]) {
      const el = lastVisible(sel);
      if (!el) {
        out.errors.push(what + ': no visible control to open');
        continue;
      }
      el.dispatchEvent(new MouseEvent('mousedown', { bubbles: true }));
      el.click();
      await sleep(250);
      layoutScan(what);
      document.body.dispatchEvent(new PointerEvent('pointerdown', { bubbles: true }));
      await sleep(150);
    }
    await click('theme-modal-close');
"""
