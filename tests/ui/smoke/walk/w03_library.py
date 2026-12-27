SECTION = """\
    // F17: the search also looks inside the private notes. "Moonshot" lives only in
    // one prompt's note, so a hit can only have come from there.
    const q = document.getElementById('library-q');
    if (!q) {
      out.errors.push('the library has no search field');
    } else {
      q.value = 'moonshot';
      q.dispatchEvent(new Event('input', { bubbles: true }));
      await sleep(300);
      const hits = document.querySelectorAll('#library-list .lib-item').length;
      if (hits !== 1) out.errors.push('searching a note matched ' + hits + ' prompts instead of 1');
      // 272: a note-only hit says so and marks nothing; a literal hit in the preview is marked.
      {
        const core272 = await import('./core.js');
        const noteRow272 = document.querySelector('#library-list .lib-item');
        const noteTag272 = noteRow272 && noteRow272.querySelector('.lib-note-hit-tag');
        if (!noteTag272 || noteTag272.textContent !== core272.t('libFoundInNote')) {
          out.errors.push('272: a note-only hit shows no note label: ' + (noteTag272 ? noteTag272.textContent : 'tag missing'));
        }
        if (noteRow272 && noteRow272.querySelector('mark.lib-hit')) out.errors.push('272: a note-only hit marks text in the row');
        const nameBefore272 = new Map([...document.querySelectorAll('#library-list .lib-item')].map((r) => [r.dataset.id, r.querySelector('.lib-name').textContent]));
        q.value = 'Number 3';
        q.dispatchEvent(new Event('input', { bubbles: true }));
        await sleep(300);
        const markRow272 = [...document.querySelectorAll('#library-list .lib-item')].find((r) => {
          const mk = r.querySelector('.lib-text mark.lib-hit');
          return mk && mk.textContent.toLowerCase() === 'number 3';
        });
        if (!markRow272) out.errors.push('272: searching "Number 3" marked no hit in a preview');
        else {
          const id272 = markRow272.dataset.id;
          const label272 = markRow272.querySelector('.lib-name').textContent;
          if (nameBefore272.has(id272) && nameBefore272.get(id272) !== label272) out.errors.push('272: marking a hit changed the name text');
          if (markRow272.querySelector('.lib-name img, .lib-name script')) out.errors.push('272: a marked name holds markup');
        }
        if (document.querySelector('#library-list .lib-note-hit-tag')) out.errors.push('272: a preview hit also shows the note label');
        q.value = 'moonshot';
        q.dispatchEvent(new Event('input', { bubbles: true }));
        await sleep(300);
      }
      q.value = '';
      q.dispatchEvent(new Event('input', { bubbles: true }));
      await sleep(250);
    }
    // P18: a "-word" term excludes matches instead of narrowing to them -
    // "work" alone should hit more prompts than "work -draft".
    if (q) {
      q.value = 'work';
      q.dispatchEvent(new Event('input', { bubbles: true }));
      await sleep(300);
      const withDraft = document.querySelectorAll('#library-list .lib-item').length;
      q.value = 'work -draft';
      q.dispatchEvent(new Event('input', { bubbles: true }));
      await sleep(300);
      const withoutDraft = document.querySelectorAll('#library-list .lib-item').length;
      if (!(withoutDraft < withDraft)) {
        out.errors.push('"-draft" did not exclude anything: ' + withDraft + ' -> ' + withoutDraft);
      }
      q.value = '';
      q.dispatchEvent(new Event('input', { bubbles: true }));
      await sleep(250);
    }
    // 424: tag: and var: are hard filters -- typing one narrows the library
    // to exactly the prompts carrying that tag or placeholder, nothing scored.
    if (q) {
      // Earlier steps above created a couple of untagged test prompts, so the
      // total row count here is not the fixture's original 12 -- the
      // "everyone without Work" count is checked relative to it instead.
      const totalRows = document.querySelectorAll('#library-list .lib-item').length;
      q.value = 'tag:work';
      q.dispatchEvent(new Event('input', { bubbles: true }));
      await sleep(300);
      const tagHits = document.querySelectorAll('#library-list .lib-item').length;
      if (tagHits !== 8) out.errors.push('424: "tag:work" matched ' + tagHits + ' prompts instead of 8');
      q.value = '-tag:work';
      q.dispatchEvent(new Event('input', { bubbles: true }));
      await sleep(300);
      const tagExcludeHits = document.querySelectorAll('#library-list .lib-item').length;
      if (tagExcludeHits !== totalRows - tagHits) {
        out.errors.push('424: "tag:work" and "-tag:work" do not add up to the full list: ' + tagHits + ' + ' + tagExcludeHits + ' != ' + totalRows);
      }
      q.value = 'var:Text';
      q.dispatchEvent(new Event('input', { bubbles: true }));
      await sleep(300);
      const varHits = document.querySelectorAll('#library-list .lib-item').length;
      if (varHits !== 1) out.errors.push('424: "var:Text" matched ' + varHits + ' prompts instead of 1');
      q.value = '';
      q.dispatchEvent(new Event('input', { bubbles: true }));
      await sleep(250);
      // 709: a placeholder reads as [name] in a library row, a reserved one too.
      const toneRow = document.querySelector('#library-list .lib-item[data-id="p5"] .lib-text');
      if (!toneRow || !toneRow.textContent.includes('[tone]') || toneRow.textContent.includes('{?')) {
        out.errors.push('709: the library row of a prompt with a choice variable does not show [tone]: ' + (toneRow ? toneRow.textContent : 'row missing'));
      }
      const dynRow = document.querySelector('#library-list .lib-item[data-id="p3"] .lib-text');
      if (!dynRow || !dynRow.textContent.includes('[date]') || dynRow.textContent.includes('{?')) {
        out.errors.push('709: the library row of a prompt with reserved names does not show [date]: ' + (dynRow ? dynRow.textContent : 'row missing'));
      }
    }
    // 710: "Close after copy" in the library head is a checkbox that follows the flag.
    {
      const closeBox = document.getElementById('library-close-toggle');
      const flagNow = async () => (await window.__TAURI__.core.invoke('get_settings')).ui_flags.closeAfterCopy !== false;
      if (!closeBox || closeBox.type !== 'checkbox') {
        out.errors.push('710: the library close-after-copy control is not a checkbox');
      } else {
        const before = await flagNow();
        if (closeBox.checked !== before) out.errors.push('710: the checkbox does not show the flag: ' + closeBox.checked + ' vs ' + before);
        closeBox.click();
        await sleep(250);
        if ((await flagNow()) === before || closeBox.checked === before) {
          out.errors.push('710: ticking the checkbox did not flip the flag (box ' + closeBox.checked + ', flag ' + (await flagNow()) + ')');
        }
        closeBox.click();
        await sleep(250);
        if ((await flagNow()) !== before || closeBox.checked !== before) {
          out.errors.push('710: ticking the checkbox again did not restore the flag');
        }
      }
    }
    // lay267: sort and select sit in the search row, "Close after copy" in a foot
    // under the list, "Find duplicates" in the title line.
    {
      const topOf267 = (el) => el.getBoundingClientRect().top;
      const q267 = document.getElementById('library-q');
      for (const id of ['library-sort', 'library-select-btn']) {
        const el = document.getElementById(id);
        if (!el || !el.closest('#library-search .lib-toolbar')) {
          out.errors.push('lay267: #' + id + ' is not inside the search row');
        } else if (Math.abs(topOf267(el) - topOf267(q267)) > 4) {
          out.errors.push('lay267: #' + id + ' does not share the top of the search field (' + topOf267(el) + ' vs ' + topOf267(q267) + ')');
        }
      }
      const closeBox267 = document.getElementById('library-close-toggle');
      if (document.getElementById('library-foot')) out.errors.push('437: the library foot is still there');
      if (!closeBox267 || !closeBox267.closest('#library-search .lib-toolbar')) {
        out.errors.push('437: the close-after-copy box is not inside the search toolbar');
      } else if (Math.abs(closeBox267.getBoundingClientRect().top - q267.getBoundingClientRect().top) > q267.getBoundingClientRect().height) {
        out.errors.push('437: the close-after-copy box does not sit on the search line');
      }
      const dup267 = document.getElementById('library-dupes');
      const tabs267 = document.getElementById('library-tabs');
      if (Math.abs(dup267.getBoundingClientRect().top - tabs267.getBoundingClientRect().top) > 4) {
        out.errors.push('lay267: Find duplicates is not on the title line (' + dup267.getBoundingClientRect().top + ' vs ' + tabs267.getBoundingClientRect().top + ')');
      }
      // Every filter off, prompts present: the search row stays, the filter rows go.
      const coreL267 = await import('./core.js');
      const libMod267 = await import('./library.js');
      const flags267 = coreL267.settings.ui_flags;
      coreL267.settings.ui_flags = { ...(flags267 || {}), libraryTypeFilter: false, favorites: false, tags: false };
      libMod267.renderLibrary();
      await sleep(40);
      const search267 = document.getElementById('library-search');
      const tb267 = document.querySelector('#library-search .lib-toolbar');
      if (search267.classList.contains('hidden') || !tb267 || tb267.getBoundingClientRect().height < 10) {
        out.errors.push('lay267: with every filter off the search row is gone');
      }
      if (!document.getElementById('library-filter-rows').classList.contains('hidden')) {
        out.errors.push('lay267: with every filter off the filter rows are still shown');
      }
      coreL267.settings.ui_flags = flags267;
      libMod267.renderLibrary();
      await sleep(40);
      if (document.getElementById('library-filter-rows').classList.contains('hidden')) {
        out.errors.push('lay267: the filter rows did not come back with the flags');
      }
    }
    // 920: the library has no colour filter any more; colours are for looks only.
    if (document.getElementById('library-colors')) out.errors.push('920: the library still has a colour filter');
    // 712: the archive switch is a labelled checkbox beside the sort; its title names the archive tag.
    {
      const archiveBox = document.getElementById('library-archive');
      const archiveWrap = archiveBox ? archiveBox.closest('label') : null;
      const coreA = await import('./core.js');
      const libA = await import('./library.js');
      if (!archiveBox || archiveBox.type !== 'checkbox') out.errors.push('712: the archive control is not a checkbox');
      else {
        const wrapText = archiveWrap.textContent.trim();
        if (wrapText !== coreA.t('showArchived')) out.errors.push('712: the archive switch is not labelled "show archived": "' + wrapText + '"');
        if (!archiveWrap.closest('#library-search .lib-toolbar')) out.errors.push('712: the archive switch is not in the toolbar');
        if (document.getElementById('library-archive-label')) out.errors.push('712: the old archive chip label is still there');
        // 919: the switch names the archive tag it filters by in its title.
        if (!archiveWrap.title.includes(libA.archiveTagName())) out.errors.push('919: the archive switch title does not name the archive tag: "' + archiveWrap.title + '"');
      }
    }
    // 714: the Prompts tab carries the count, the header spans only keep it for readers.
    {
      const promptsTab = document.getElementById('library-tab-prompts');
      const headCount = document.getElementById('library-count');
      const nPrompts = headCount ? headCount.textContent : '';
      const tabText = promptsTab ? promptsTab.textContent.trim() : '';
      if (!nPrompts || !tabText.endsWith('(' + nPrompts + ')')) {
        out.errors.push('714: the Prompts tab does not end with the count (' + nPrompts + '): "' + tabText + '"');
      }
      if (headCount && !headCount.classList.contains('hidden')) out.errors.push('714: the count in the library header is still visible');
    }
    // A library row with an image attachment opens the same actions menu as any
    // other row: edit, edit image, duplicate ... delete, not just "open in editor".
    {
      // Give the fixture row p7 a picture as its attached file for the length of
      // this check (the backend answers, a sync event makes the window refetch).
      const imgPath = 'C:\\\\Pictures\\\\ps-smoke-row.png';
      await window.__TAURI__.core.invoke('update_prompt', { id: 'p7', filePath: imgPath });
      window.__FIRE__('store-synced', null);
      await sleep(400);
      const imgRow = document.querySelector('#library-list .lib-item[data-id="p7"]');
      if (!imgRow) {
        out.errors.push('library image row: the fixture row p7 is missing');
      } else {
        // 713: a text row (colour dot) and a picture row start their title at the same x.
        const dot713 = document.querySelector('#library-list .lib-item > .dot');
        const textRow713 = dot713 && dot713.parentElement;
        const nameOf713 = (row) => row && row.querySelector('.lib-name');
        if (!nameOf713(textRow713) || !nameOf713(imgRow)) {
          out.errors.push('713: the rows to compare are missing');
        } else if (!imgRow.querySelector(':scope > .lib-thumb') || !textRow713.querySelector(':scope > .dot')) {
          out.errors.push('713: the picture row has no thumbnail or the text row no dot, so the alignment proves nothing');
        } else {
          const dx713 = Math.abs(nameOf713(textRow713).getBoundingClientRect().left - nameOf713(imgRow).getBoundingClientRect().left);
          if (dx713 > 1) out.errors.push('713: the title of a text row is ' + dx713.toFixed(1) + ' px off the title of a picture row');
        }
        imgRow.dispatchEvent(new MouseEvent('contextmenu', { bubbles: true, cancelable: true, clientX: 40, clientY: 40 }));
        await sleep(150);
        const ctxMenu = document.getElementById('ctx');
        const shown = (act) => { const b = ctxMenu.querySelector('[data-act="' + act + '"]'); return !!b && !b.classList.contains('hidden'); };
        if (ctxMenu.classList.contains('hidden')) out.errors.push('library image row: the right-click did not open the actions menu');
        else {
          for (const act of ['edit', 'editImage', 'duplicate', 'delete']) {
            if (!shown(act)) out.errors.push('library image row: the menu has no ' + act + ' entry');
          }
          if (shown('editVideo')) out.errors.push('library image row: the menu offers Edit video for a picture');
          if (document.querySelector('.open-editor-pop:not(.hidden)')) out.errors.push('library image row: the old open-in-editor popup opened instead of the menu');
          window.__SMOKE_ARGS__ = [];
          ctxMenu.querySelector('[data-act="editImage"]')?.click();
          await sleep(250);
          const openCall = (window.__SMOKE_ARGS__ || []).find((c) => c[0] === 'open_file_in_editor');
          if (!openCall || openCall[1].path !== imgPath) out.errors.push('library image row: Edit image did not open the attached file in the editor: ' + JSON.stringify(openCall));
        }
        document.body.dispatchEvent(new PointerEvent('pointerdown', { bubbles: true, button: 0 }));
        await sleep(100);
      }
      await window.__TAURI__.core.invoke('update_prompt', { id: 'p7', filePath: '' });
      window.__FIRE__('store-synced', null);
      await sleep(400);
    }
    // 435: archiving a prompt hides it from the browsing library without
    // deleting it. The show-archive toggle brings it back, and an active
    // search query still finds it either way -- "Prompt 12" is unused by any
    // other check, so this block owns it start to finish and restores it.
    {
      const row435 = document.querySelector('#library-list .lib-item[data-id="p11"]');
      if (!row435) {
        out.errors.push('435: "Prompt 12" is missing from the library before the archive check');
      } else {
        const countBefore435 = document.getElementById('library-count').textContent;
        row435.dispatchEvent(new MouseEvent('contextmenu', { bubbles: true, clientX: 40, clientY: 40 }));
        await sleep(150);
        const archiveBtn435 = document.querySelector('#ctx [data-act="archive"]');
        if (!archiveBtn435 || archiveBtn435.classList.contains('hidden')) {
          out.errors.push('435: the archive action is missing from the library row context menu');
        } else {
          archiveBtn435.click();
          await sleep(200);
          if (document.querySelector('#library-list .lib-item[data-id="p11"]')) {
            out.errors.push('435: an archived prompt is still shown in the library list');
          }
          const countAfter435 = document.getElementById('library-count').textContent;
          const nBefore435 = parseInt(countBefore435, 10);
          const nAfter435 = parseInt(countAfter435, 10);
          if (!(nAfter435 < nBefore435)) {
            out.errors.push('435: the library header count did not drop after archiving a prompt: ' + countBefore435 + ' -> ' + countAfter435);
          }
          // The toggle above the list brings archived prompts back into view.
          document.getElementById('library-archive').click();
          await sleep(200);
          if (!document.querySelector('#library-list .lib-item[data-id="p11"]')) {
            out.errors.push('435: the show-archived toggle did not bring the archived prompt back');
          }
          document.getElementById('library-archive').click();
          await sleep(200);
          if (document.querySelector('#library-list .lib-item[data-id="p11"]')) {
            out.errors.push('435: turning the show-archived toggle back off did not hide it again');
          }
          // A search query still finds an archived prompt with the toggle off.
          q.value = 'Prompt 12';
          q.dispatchEvent(new Event('input', { bubbles: true }));
          await sleep(300);
          const row435b = document.querySelector('#library-list .lib-item[data-id="p11"]');
          if (!row435b) {
            out.errors.push('435: searching did not find an archived prompt');
          } else {
            // Unarchive it again, while search still shows it, so later checks
            // see the fixture's original state.
            row435b.dispatchEvent(new MouseEvent('contextmenu', { bubbles: true, clientX: 40, clientY: 40 }));
            await sleep(150);
            const unarchiveBtn435 = document.querySelector('#ctx [data-act="archive"]');
            if (unarchiveBtn435) { unarchiveBtn435.click(); await sleep(200); }
          }
          q.value = '';
          q.dispatchEvent(new Event('input', { bubbles: true }));
          await sleep(250);
          if (!document.querySelector('#library-list .lib-item[data-id="p11"]')) {
            out.errors.push('435: unarchiving did not bring "Prompt 12" back into the normal list');
          }
        }
      }
    }
    // 268: the pin-search button is a pin drawing, not a text glyph.
    {
      const save268 = document.getElementById('library-search-pin');
      if (!save268 || !save268.querySelector('svg')) out.errors.push('268: the pin-search button has no drawing');
      else if (save268.textContent.trim() !== '') out.errors.push('268: the pin-search button still carries text: ' + save268.textContent.trim());
    }
    // tag269: tags in a library row are flat, non-clickable marks beside the name, so a
    // tagged row is no taller than an untagged one with the same text.
    {
      const rows269 = [...document.querySelectorAll('#library-list .lib-item')];
      if (document.querySelector('#library-list .tag-chip')) out.errors.push('tag269: a library row still carries a tag chip');
      const tagged269 = rows269.filter((r) => r.querySelector('.lib-name-row .tag-mark'));
      if (!tagged269.length) out.errors.push('tag269: no row shows a tag mark');
      else {
        const first269 = tagged269[0];
        const marks269 = [...first269.querySelectorAll('.lib-name-row .tag-mark')];
        if (marks269.length > 4) out.errors.push('tag269: a row shows ' + marks269.length + ' marks, at most 4 expected');
        if (marks269.some((x) => getComputedStyle(x.parentElement).pointerEvents !== 'none' || getComputedStyle(x).pointerEvents !== 'none')) {
          out.errors.push('tag269: a tag mark takes clicks');
        }
        const nameTop269 = first269.querySelector('.lib-name').getBoundingClientRect().top;
        const markTop269 = marks269[0].getBoundingClientRect().top;
        if (Math.abs(markTop269 - nameTop269) > 6) out.errors.push('tag269: the first mark is not on the name line (' + markTop269 + ' vs ' + nameTop269 + ')');
        const media269 = (r) => !!r.querySelector('img, video, canvas');
        const textH269 = (r) => Math.round((r.querySelector('.lib-text') || { getBoundingClientRect: () => ({ height: -1 }) }).getBoundingClientRect().height);
        const plain269 = (r) => !r.querySelector('.lib-rotate-tag, .lib-image-hit-tag') && !media269(r);
        const pair269 = tagged269.filter(plain269).map((a) => [a, rows269.find((b) => !b.querySelector('.tag-mark') && plain269(b) && textH269(b) === textH269(a))]).find((x) => x[1]);
        if (!pair269) out.errors.push('tag269: no tagged and untagged text row of equal text height to compare');
        else {
          const hA = pair269[0].getBoundingClientRect().height;
          const hB = pair269[1].getBoundingClientRect().height;
          if (Math.abs(hA - hB) > 1) out.errors.push('tag269: a tagged row is ' + hA + ' px tall, an untagged one ' + hB + ' px');
        }
      }
    }
    // 270: the star of a favourite row is gold without a frame.
    {
      const fav270 = document.querySelector('#library-list .lib-item .lib-fav.active');
      if (!fav270) out.errors.push('270: no favourite row to read');
      else {
        await sleep(300);
        const cs270 = getComputedStyle(fav270);
        if (!(cs270.borderTopColor === 'transparent' || cs270.borderTopColor.endsWith(', 0)'))) out.errors.push('270: the favourite star still has a frame: ' + cs270.borderTopColor);
        if (cs270.color !== 'rgb(245, 179, 1)') out.errors.push('270: the favourite star is not gold: ' + cs270.color);
      }
    }
    // star552: the favourite star is the rightmost action icon of every row and the last one in tab order.
    {
      const rowsStar552 = [...document.querySelectorAll('#library-list .lib-item')].filter((r) => r.querySelector('.lib-fav'));
      if (!rowsStar552.length) out.errors.push('star552: no row with a star to measure');
      for (const r of rowsStar552) {
        const star = r.querySelector('.lib-fav').getBoundingClientRect();
        const others = [...r.querySelectorAll('.lib-add, .lib-edit, .lib-delete')].map((e) => e.getBoundingClientRect());
        if (!others.length || star.width < 1) { out.errors.push('star552: a row has no measurable action icons'); break; }
        if (others.some((b) => b.right > star.right + 0.5)) { out.errors.push('star552: an action icon sits right of the star (star right ' + star.right + ')'); break; }
        const icons = [...r.querySelectorAll('.lib-add, .lib-edit, .lib-fav, .lib-delete')];
        if (!icons[icons.length - 1].classList.contains('lib-fav')) { out.errors.push('star552: the star is not last in DOM order'); break; }
      }
    }
    // 370r: a row's actions show only while the row is hovered, holds focus or is selected; a
    // starred row keeps its star, and the row's tooltip says a click copies.
    {
      const rows370 = [...document.querySelectorAll('#library-list .lib-item')];
      const plain370 = rows370.find((r) => r.querySelector('.lib-edit') && !r.querySelector('.lib-fav.active'));
      const starred370 = rows370.find((r) => r.querySelector('.lib-fav.active'));
      const op370 = (el) => getComputedStyle(el).opacity;
      const noFade370 = document.createElement('style');
      noFade370.textContent = '.row-acts { transition: none !important; }';
      document.head.appendChild(noFade370);
      document.activeElement && document.activeElement.blur && document.activeElement.blur();
      await sleep(350);
      if (!plain370) out.errors.push('370r: no plain row to inspect');
      else {
        const core370 = await import('./core.js');
        for (const sel of ['.lib-edit', '.lib-delete', '.lib-fav']) {
          const el = plain370.querySelector(sel);
          if (el && op370(el) !== '0') out.errors.push('370r: ' + sel + ' is visible without hover or focus (' + op370(el) + ')');
        }
        if (plain370.dataset.tipHint !== core370.t('rowClickCopies')) out.errors.push('370r: the library row does not say a click copies: ' + plain370.dataset.tipHint);
        plain370.querySelector('.lib-edit').focus();
        await sleep(350);
        for (const sel of ['.lib-edit', '.lib-delete']) {
          if (op370(plain370.querySelector(sel)) !== '1') out.errors.push('370r: ' + sel + ' stays hidden while the row holds focus');
        }
        plain370.querySelector('.lib-edit').blur();
        await sleep(350);
        if (op370(plain370.querySelector('.lib-edit')) !== '0') out.errors.push('370r: the actions did not hide again after the focus left');
      }
      if (starred370 && op370(starred370.querySelector('.lib-fav')) !== '1') out.errors.push('370r: a starred row lost its star at rest');
      noFade370.remove();
    }
    // 369r: library rows are compact (about 44px with a one-line preview), so more prompts fit.
    {
      const lst369 = document.getElementById('library-list');
      const rows369 = [...document.querySelectorAll('#library-list .lib-item')];
      if (!rows369.length) out.errors.push('369r: no list rows to measure');
      else {
        const hs369 = rows369.map((r) => Math.round(r.getBoundingClientRect().height));
        if (Math.min(...hs369) > 50) out.errors.push('369r: library rows are not compact, the smallest is ' + Math.min(...hs369) + 'px');
      }
    }
    // 438r: the header controls of the library share one height.
    {
      const ids438 = ['library-q', 'library-sort', 'library-select-btn', 'library-type', 'library-fav'];
      const hs438 = ids438.map((id) => {
        const el = document.getElementById(id);
        return el ? Math.round(el.getBoundingClientRect().height) : -1;
      });
      if (hs438.some((h) => h < 0)) out.errors.push('438r: a library header control is missing');
      else if (Math.max(...hs438) - Math.min(...hs438) > 1) out.errors.push('438r: the library header controls differ in height: ' + ids438.map((id, i) => id + '=' + hs438[i]).join(' '));
      else if (hs438[0] < 34) out.errors.push('438r: the header control height is below 34px: ' + hs438[0]);
    }
    // 371r: the type filter is one dropdown, and it shares a line with the star and the tag chips.
    {
      const sel371 = document.getElementById('library-type');
      const rowsNow371 = () => document.querySelectorAll('#library-list .lib-item').length;
      if (document.getElementById('library-types')) out.errors.push('371r: the old type chips are still there');
      if (!sel371) out.errors.push('371r: the type dropdown is missing');
      else {
        const vals371 = [...sel371.options].map((o) => o.value).join(',');
        if (vals371 !== 'all,text,image,video,pdf,file') out.errors.push('371r: the type options are ' + vals371);
        const label371 = sel371.closest('label') && sel371.closest('label').querySelector('[data-i18n="libTypeLabel"]');
        if (!label371 || !label371.textContent.trim()) out.errors.push('371r: the type dropdown has no visible label');
        const all371 = rowsNow371();
        sel371.value = 'video';
        sel371.dispatchEvent(new Event('change'));
        await sleep(300);
        const video371 = rowsNow371();
        if (!(video371 >= 1 && video371 < all371)) out.errors.push('371r: picking Video did not narrow the list (' + all371 + ' -> ' + video371 + ')');
        sel371.value = 'all';
        sel371.dispatchEvent(new Event('change'));
        await sleep(300);
        if (rowsNow371() !== all371) out.errors.push('371r: picking All did not bring the list back (' + rowsNow371() + ' vs ' + all371 + ')');
        const fav371 = document.getElementById('library-fav');
        const top371 = sel371.getBoundingClientRect().top;
        if (Math.abs(fav371.getBoundingClientRect().top - top371) > 12) out.errors.push('371r: the star is not on the type dropdown line');
        const tagChip371 = document.querySelector('#library-tagbar button');
        if (tagChip371 && Math.abs(tagChip371.getBoundingClientRect().top - top371) > 14) out.errors.push('371r: the tag chips are not on the type dropdown line');
      }
    }
    // 436: a pinned search keeps a query, its active tag filters and the current sort
    // together. Pinning, restoring from the dropdown, persistence, the cap and unpinning are
    // all self-contained here and end with no pin left.
    {
      const pinBtn436 = document.getElementById('library-search-pin');
      const firstTagChip436 = document.querySelector('#library-tagbar .tag-chip.tag-filter');
      if (!pinBtn436 || !firstTagChip436) {
        out.errors.push('436: the pin-search button or a tag filter chip is missing');
      } else {
        // Every tag toggle rebuilds #library-tagbar from scratch, so a chip
        // reference from before that rebuild is stale -- always look it back
        // up by its name instead of holding onto the DOM node.
        const tagName436 = firstTagChip436.textContent;
        const findTagChip436 = () => [...document.querySelectorAll('#library-tagbar .tag-chip.tag-filter')].find((c) => c.textContent === tagName436);
        const openList436 = async () => {
          q.value = '';
          q.dispatchEvent(new Event('input', { bubbles: true }));
          await sleep(200);
          q.dispatchEvent(new Event('pointerdown'));
          await sleep(120);
          const pop = [...document.querySelectorAll('.search-suggest')].find((p) => !p.classList.contains('hidden'));
          return pop ? [...pop.querySelectorAll('.search-suggest-item')] : [];
        };
        const pinned436 = (rows) => rows.filter((r) => r.dataset.pinned === '1');
        q.value = 'zzpin436';
        q.dispatchEvent(new Event('input', { bubbles: true }));
        await sleep(250);
        findTagChip436().click();
        await sleep(150);
        const sortSel436 = document.getElementById('library-sort');
        const sortBefore436 = sortSel436.value;
        const altSort436 = [...sortSel436.options].map((o) => o.value).find((v) => v !== sortBefore436);
        if (altSort436) {
          sortSel436.value = altSort436;
          sortSel436.dispatchEvent(new Event('change', { bubbles: true }));
          await sleep(150);
        }
        pinBtn436.click();
        await sleep(200);
        let rows436 = await openList436();
        if (!pinned436(rows436).some((r) => r.dataset.term === 'zzpin436')) {
          out.errors.push('436: pinning a search did not add a pinned row to the dropdown');
        }
        // Forget the search, then bring it back with one click on the pinned row.
        q.value = '';
        q.dispatchEvent(new Event('input', { bubbles: true }));
        await sleep(200);
        findTagChip436().click(); // deselect
        await sleep(150);
        if (altSort436) { sortSel436.value = sortBefore436; sortSel436.dispatchEvent(new Event('change', { bubbles: true })); await sleep(150); }
        rows436 = await openList436();
        pinned436(rows436).find((r) => r.dataset.term === 'zzpin436')?.click();
        await sleep(250);
        if (q.value !== 'zzpin436') out.errors.push('436: picking a pinned search did not restore the query text');
        if (!findTagChip436()?.classList.contains('active')) out.errors.push('436: picking a pinned search did not restore its tag filter');
        if (altSort436 && sortSel436.value !== altSort436) out.errors.push('436: picking a pinned search did not restore its sort');
        // Leave the tag filter the way this block found it, so later checks see
        // the full, unfiltered library list again.
        findTagChip436()?.click();
        await sleep(150);
        // Persists across closing and reopening the library.
        await click('library-close');
        await sleep(150);
        await click('library-btn');
        await sleep(250);
        rows436 = await openList436();
        if (!pinned436(rows436).some((r) => r.dataset.term === 'zzpin436')) {
          out.errors.push('436: a pinned search did not survive closing and reopening the library');
        }
        // The cap: nine more reach the limit of ten, the eleventh is refused with a toast.
        for (let i = 2; i <= 10; i++) {
          q.value = 'zzpin436-' + i;
          q.dispatchEvent(new Event('input', { bubbles: true }));
          await sleep(120);
          pinBtn436.click();
          await sleep(80);
        }
        rows436 = await openList436();
        if (pinned436(rows436).length !== 10) out.errors.push('436: expected exactly 10 pinned searches at the cap, found ' + pinned436(rows436).length);
        const toastBefore436 = document.getElementById('toast').textContent;
        q.value = 'zzpin436-11';
        q.dispatchEvent(new Event('input', { bubbles: true }));
        await sleep(120);
        pinBtn436.click();
        await sleep(200);
        const toastAfter436 = document.getElementById('toast').textContent;
        if (toastAfter436 === toastBefore436 || !toastAfter436.includes('10')) {
          out.errors.push('436: the at-cap message did not name the limit');
        }
        rows436 = await openList436();
        if (pinned436(rows436).length !== 10) out.errors.push('436: a refused pin past the cap changed the pinned count');
        // Unpinning through the pin button moves the row out of the pinned part.
        const unpin436 = pinned436(rows436).find((r) => r.dataset.term === 'zzpin436-2');
        unpin436?.querySelector('.search-suggest-pin')?.click();
        await sleep(150);
        rows436 = [...document.querySelectorAll('.search-suggest:not(.hidden) .search-suggest-item')];
        if (pinned436(rows436).some((r) => r.dataset.term === 'zzpin436-2')) out.errors.push('436: unpinning left the row in the pinned part');
        if (!rows436.some((r) => r.dataset.term === 'zzpin436-2' && r.dataset.pinned !== '1')) out.errors.push('436: an unpinned search is not listed among the recents');
        // Clean up every pin this block created, through the x so nothing lands in the recents.
        let guard436 = 0;
        while (guard436 < 15) {
          rows436 = await openList436();
          const first = pinned436(rows436)[0];
          if (!first) break;
          first.querySelector('.search-suggest-del').click();
          await sleep(100);
          guard436++;
        }
        rows436 = await openList436();
        if (pinned436(rows436).length) out.errors.push('436: deleting the pins did not empty the pinned part again');
        q.value = '';
        q.dispatchEvent(new Event('input', { bubbles: true }));
        await sleep(200);
      }
    }
    // P25: the 2 most-used tags across the fixture (Work, Draft) are offered as
    // one-click chips on an untagged prompt, and vanish once actually added.
    {
      const row = document.querySelector('#library-list .lib-item[data-id="p2"]');
      const editBtn = row && row.querySelector('.lib-edit');
      if (!editBtn) {
        out.errors.push('library row p2 has no edit icon for the quickadd check');
      } else {
        editBtn.click();
        await sleep(250);
        // 28: tags now live inside the "Advanced options" collapsible.
        document.getElementById('modal-advanced-head').click();
        await sleep(200);
        const qa = document.getElementById('modal-tag-quickadd');
        const chips = qa ? [...qa.querySelectorAll('.tag-chip')] : [];
        const names = chips.map(c => (c.querySelector('.tag-chip-label') || {}).textContent);
        if (!names.includes('Work') || !names.includes('Draft')) {
          out.errors.push('the tag quick-add row is missing an expected tag: ' + names.join(','));
        }
        const workChip = chips.find(c => (c.querySelector('.tag-chip-label') || {}).textContent === 'Work');
        if (workChip) {
          workChip.click();
          await sleep(150);
          const assigned = [...document.querySelectorAll('#modal-tag-chips .tag-chip-label')].map(s => s.textContent);
          if (!assigned.includes('Work')) out.errors.push('clicking a quick-add tag did not add it to the prompt');
          const stillOffered = [...document.querySelectorAll('#modal-tag-quickadd .tag-chip-label')].map(s => s.textContent);
          if (stillOffered.includes('Work')) out.errors.push('an already-added tag is still offered in quick-add');
        }
        // The tag makes the editor dirty, so closing asks first: discard, or the
        // pending question and the open editor would leak into the next checks.
        document.getElementById('modal-close-x').click();
        await sleep(200);
        const discardAsk = document.getElementById('confirm-modal');
        if (discardAsk && !discardAsk.classList.contains('hidden')) {
          document.getElementById((document.getElementById('confirm-alt').classList.contains('hidden') ? 'confirm-ok' : 'confirm-alt')).click();
          await sleep(200);
        }
      }
    }
    // The batch colour row follows a palette changed since it was first built.
    {
      const core = await import('./core.js');
      const before = [...core.COLORS];
      await click('library-select-btn');
      await click('library-select-btn');
      core.assignCOLORS(['', '#123456', ...before.slice(2)]);
      await click('library-select-btn');
      const first = document.querySelector('#lib-batch-colors .swatch:not(.none):not(.custom):not(.more)');
      if (!first || first.style.background !== 'rgb(18, 52, 86)') {
        out.errors.push('the batch colour row keeps the old palette: ' + (first && first.style.background));
      }
      await click('library-select-btn');
      core.assignCOLORS(before);
    }
    // 339: library batch bar's export control -- same select+button pattern
    // as the settings page, now also offering JSON, gated on a real selection.
    {
      await click('library-select-btn');
      document.getElementById('lib-batch-all').click();
      await sleep(150);
      const fmtSel = document.getElementById('lib-batch-format');
      const expBtn = document.getElementById('lib-batch-export');
      if (!fmtSel || !expBtn) {
        out.errors.push('the library batch bar export control (format select + button) is missing');
      } else {
        const optValues = [...fmtSel.options].map(o => o.value);
        if (!['csv', 'txt', 'json'].every(v => optValues.includes(v))) {
          out.errors.push('the library batch export select is missing csv/txt/json, has: ' + optValues.join(','));
        }
        window.__EXPORT_CALL__ = null;
        fmtSel.value = 'txt';
        fmtSel.dispatchEvent(new Event('change', { bubbles: true }));
        expBtn.click();
        await sleep(200);
        if (!window.__EXPORT_CALL__ || window.__EXPORT_CALL__.format !== 'txt') {
          out.errors.push('the library batch export did not call export_prompts with format "txt"');
        }
        if (window.__EXPORT_CALL__ && (!Array.isArray(window.__EXPORT_CALL__.ids) || !window.__EXPORT_CALL__.ids.length)) {
          out.errors.push('the library batch export did not pass the selected ids');
        }
      }
      // 422: batch tag add/remove, still on the same "select all" from above.
      {
        const addBtn = document.getElementById('lib-batch-tag-add');
        const removeBtn = document.getElementById('lib-batch-tag-remove');
        if (!addBtn || addBtn.classList.contains('hidden') || !removeBtn || removeBtn.classList.contains('hidden')) {
          out.errors.push('422: the batch tag add/remove buttons are missing or hidden with tags enabled');
        } else {
          const selectedIds = [...document.querySelectorAll('.lib-item.lib-selected')].map((el) => el.dataset.id);
          addBtn.click();
          await sleep(150);
          document.getElementById('confirm-input').value = 'Smoke422';
          document.getElementById('confirm-ok').click();
          await sleep(150);
          const rows = [...document.querySelectorAll('.lib-item')].filter((el) => selectedIds.includes(el.dataset.id));
          if (!rows.length || !rows.every((el) => el.textContent.includes('Smoke422'))) {
            out.errors.push('422: adding a tag to the selection did not show it on every selected row');
          }
          // 434: undo the batch tag-add - the toast's Undo button inverts it
          // through the same batch_prompts command, tag-remove this time.
          const addUndoToast = document.getElementById('toast');
          const addUndoBtn = addUndoToast.querySelector('.toast-btn');
          if (!addUndoToast.classList.contains('actionable') || !addUndoBtn) {
            out.errors.push('434: a batch tag-add did not offer an undo toast');
          } else {
            addUndoBtn.click();
            await sleep(200);
            const rowsAfterUndo = [...document.querySelectorAll('.lib-item')].filter((el) => selectedIds.includes(el.dataset.id));
            if (rowsAfterUndo.some((el) => el.textContent.includes('Smoke422'))) {
              out.errors.push('434: undoing a batch tag-add left the tag showing on a row');
            }
          }
          // Add it back so the tag-remove half below has something to remove.
          addBtn.click();
          await sleep(150);
          document.getElementById('confirm-input').value = 'Smoke422';
          document.getElementById('confirm-ok').click();
          await sleep(150);
          removeBtn.click();
          await sleep(150);
          document.getElementById('confirm-input').value = 'Smoke422';
          document.getElementById('confirm-ok').click();
          await sleep(150);
          const rows2 = [...document.querySelectorAll('.lib-item')].filter((el) => selectedIds.includes(el.dataset.id));
          if (rows2.some((el) => el.textContent.includes('Smoke422'))) {
            out.errors.push('422: removing the tag left it showing on a row');
          }
          // 434: undo the batch tag-remove - inverted back to tag-add, then
          // removed again for real (no undo) so the fixture ends up clean.
          const rmUndoToast = document.getElementById('toast');
          const rmUndoBtn = rmUndoToast.querySelector('.toast-btn');
          if (!rmUndoToast.classList.contains('actionable') || !rmUndoBtn) {
            out.errors.push('434: a batch tag-remove did not offer an undo toast');
          } else {
            rmUndoBtn.click();
            await sleep(200);
            const rowsRestored = [...document.querySelectorAll('.lib-item')].filter((el) => selectedIds.includes(el.dataset.id));
            if (!rowsRestored.length || !rowsRestored.every((el) => el.textContent.includes('Smoke422'))) {
              out.errors.push('434: undoing a batch tag-remove did not bring the tag back');
            }
            removeBtn.click();
            await sleep(150);
            document.getElementById('confirm-input').value = 'Smoke422';
            document.getElementById('confirm-ok').click();
            await sleep(150);
            const rowsFinal = [...document.querySelectorAll('.lib-item')].filter((el) => selectedIds.includes(el.dataset.id));
            if (rowsFinal.some((el) => el.textContent.includes('Smoke422'))) {
              out.errors.push('434: the fixture still carries "Smoke422" after the batch tag undo checks');
            }
          }
        }
      }
      // 434: batch delete offers an Undo button too - restore_prompt per id
      // through the same trash-restore path a single trash row uses. Narrowed
      // to one fixture prompt (p8, otherwise unreferenced past this point) so
      // this does not disturb the rest of the fixture library.
      {
        document.getElementById('lib-batch-none').click();
        await sleep(100);
        const p8Row = document.querySelector('.lib-item[data-id="p8"]');
        if (!p8Row) {
          out.errors.push('434: fixture prompt p8 is missing for the batch-delete-undo check');
        } else {
          p8Row.click();
          await sleep(100);
          const delBatchBtn = document.getElementById('lib-batch-delete');
          delBatchBtn.click(); await sleep(250);
          if (!document.getElementById('confirm-modal').classList.contains('hidden')) {
            out.errors.push('677: the library batch delete opened a dialog');
          }
          if (document.querySelector('.lib-item[data-id="p8"]')) {
            out.errors.push('434: batch delete did not remove p8 from the library list');
          }
          const delUndoToast = document.getElementById('toast');
          const delUndoBtn = delUndoToast.querySelector('.toast-btn');
          if (!delUndoToast.classList.contains('actionable') || !delUndoBtn) {
            out.errors.push('434: a batch delete did not offer an undo toast');
          } else {
            window.__SMOKE_ARGS__ = [];
            delUndoBtn.click();
            await sleep(300);
            if (!window.__SMOKE_ARGS__.some(([cmd, args]) => cmd === 'restore_prompts_batch' && args && Array.isArray(args.placements) && args.placements.some((pl) => pl.id === 'p8'))) {
              out.errors.push('434: undoing a batch delete did not restore p8 with its placement snapshot');
            }
            if (!document.querySelector('.lib-item[data-id="p8"]')) {
              out.errors.push('434: undoing a batch delete did not bring p8 back to the library list');
            }
          }
        }
      }
      // 677: the library row's trash button acts on the first click, shows Undo
      // and no dialog; Undo sends the placement snapshot back.
      {
        const rowDel = document.querySelector('.lib-item[data-id="p8"] .lib-delete');
        if (!rowDel) {
          out.errors.push('677: the library row of p8 has no trash button');
        } else {
          window.__SMOKE_ARGS__ = [];
          rowDel.click();
          await sleep(300);
          if (!document.getElementById('confirm-modal').classList.contains('hidden')) {
            out.errors.push('677: the library row trash button opened a dialog');
          }
          if (!window.__SMOKE_ARGS__.some(([cmd, args]) => cmd === 'delete_prompt' && args && args.id === 'p8')) {
            out.errors.push('677: the library row trash button did not delete on the first click');
          }
          const rowUndo = document.getElementById('toast').querySelector('.toast-btn');
          if (!rowUndo) {
            out.errors.push('677: the library row delete offered no undo toast');
          } else {
            window.__SMOKE_ARGS__ = [];
            rowUndo.click();
            await sleep(300);
            if (!window.__SMOKE_ARGS__.some(([cmd, args]) => cmd === 'restore_prompts_batch' && args && args.placements && args.placements.some((pl) => pl.id === 'p8'))) {
              out.errors.push('677: undoing the library row delete did not restore p8 with its placement');
            }
          }
        }
      }
      document.getElementById('lib-batch-none').click();
      await click('library-select-btn'); // back out of select mode
    }
    // Paging: a store larger than one page draws its rows a page at a time, while select-all
    // and a shift-range still act on the whole filtered order, and rows drawn later come up
    // already selected.
    {
      const corePg = await import('./core.js');
      const libPg = await import('./library.js');
      const keepPg = corePg.prompts;
      const basePg = keepPg.find((x) => x.id === 'p1') || keepPg[0];
      const manyPg = Array.from({ length: 450 }, (_, i) => ({
        ...basePg, id: 'pg' + i, name: 'Paged ' + String(i).padStart(3, '0'), text: 'paged body ' + i,
        favorite: false, tags: [], file_path: '', icon_path: '', variants: [], has_image: false,
        copy_image: false, secret: false, locked: false, media_duration_ms: 0,
      }));
      const rowsPg = () => document.querySelectorAll('#library-list .lib-item').length;
      corePg.assignPrompts([...keepPg, ...manyPg]);
      libPg.renderLibrary();
      await sleep(150);
      const totalPg = libPg.libDisplayOrder.length;
      if (totalPg < 450) out.errors.push('paging: the display order holds ' + totalPg + ' ids, expected the whole filtered list');
      if (rowsPg() >= totalPg || rowsPg() < 100) out.errors.push('paging: ' + rowsPg() + ' rows built at once for ' + totalPg + ' prompts');
      await click('library-select-btn');
      document.getElementById('lib-batch-all').click();
      await sleep(100);
      if (libPg.libSelected.size !== totalPg) out.errors.push('paging: select all picked ' + libPg.libSelected.size + ' of ' + totalPg);
      const listPg = document.getElementById('library-list');
      // Headless Chrome may stop producing frames for a while, and both the sentinel observer and the
      // scroll event wait for a frame; dispatching the scroll event drives the scroll backup directly.
      for (let i = 0; i < 240 && rowsPg() < totalPg; i++) { listPg.scrollTop = listPg.scrollHeight; listPg.dispatchEvent(new Event('scroll')); await sleep(250); }
      if (rowsPg() !== totalPg) out.errors.push('paging: scrolling to the end drew ' + rowsPg() + ' of ' + totalPg + ' rows');
      if (document.querySelectorAll('#library-list .lib-item:not(.lib-selected)').length) out.errors.push('paging: a row drawn after select all is not marked selected');
      document.getElementById('lib-batch-none').click();
      listPg.scrollTop = 0;
      libPg.renderLibrary();
      await sleep(150);
      const farPg = libPg.libDisplayOrder[Math.min(399, totalPg - 1)];
      if (document.querySelector('#library-list .lib-item[data-id="' + farPg + '"]')) out.errors.push('paging: the far row is already drawn, the range check proves nothing');
      libPg.toggleLibSelect(libPg.libDisplayOrder[0], false);
      libPg.toggleLibSelect(farPg, true);
      if (libPg.libSelected.size !== Math.min(400, totalPg)) out.errors.push('paging: a range to an undrawn row picked ' + libPg.libSelected.size);
      document.getElementById('lib-batch-none').click();
      await click('library-select-btn'); // back out of select mode
      corePg.assignPrompts(keepPg);
      libPg.renderLibrary();
      await sleep(100);
    }
    // Saving an edit with the library open keeps the rows paged in and the scroll position.
    {
      const coreK = await import('./core.js');
      const libK = await import('./library.js');
      const stubK = window.__STUB_RESULTS__;
      const realStateK = stubK.get_state, realGetK = stubK.get_prompt, realUpdateK = stubK.update_prompt;
      const keepK = coreK.prompts;
      const baseK = keepK.find((x) => x.id === 'p1') || keepK[0];
      const manyK = Array.from({ length: 250 }, (_, i) => ({
        ...baseK, id: 'kp' + i, name: 'Kept ' + String(i).padStart(3, '0'), text: 'kept body ' + i,
        favorite: false, tags: [], file_path: '', icon_path: '', variants: [], has_image: false,
        copy_image: false, secret: false, locked: false, media_duration_ms: 0,
      }));
      stubK.get_state = (a) => { const s = realStateK(a); return { ...s, prompts: [...s.prompts, ...manyK.map((p) => ({ ...p }))] }; };
      stubK.get_prompt = (a) => { const m = manyK.find((x) => x.id === a.id); return m ? { ...m, image: '' } : realGetK(a); };
      stubK.update_prompt = (a) => {
        const m = manyK.find((x) => x.id === a.id);
        if (!m) return realUpdateK(a);
        Object.assign(m, a.name !== undefined && { name: a.name }, a.text !== undefined && { text: a.text });
        return { ...m };
      };
      coreK.assignPrompts([...keepK, ...manyK.map((p) => ({ ...p }))]);
      libK.renderLibrary();
      await sleep(150);
      const listK = document.getElementById('library-list');
      const idK = libK.libDisplayOrder[149];
      const rowK = () => listK.querySelector('.lib-item[data-id="' + idK + '"]');
      for (let i = 0; i < 40 && !rowK(); i++) { listK.scrollTop = listK.scrollHeight; listK.dispatchEvent(new Event('scroll')); await sleep(100); }
      if (!rowK()) out.errors.push('keep place: row 150 was never drawn');
      else {
        rowK().scrollIntoView({ block: 'center' });
        await sleep(100);
        const topK = listK.scrollTop;
        rowK().querySelector('.lib-edit').click();
        await sleep(400);
        const nameK = document.getElementById('modal-name');
        nameK.value += ' x';
        nameK.dispatchEvent(new Event('input', { bubbles: true }));
        await click('modal-confirm');
        await sleep(400);
        if (!document.getElementById('modal').classList.contains('hidden')) out.errors.push('keep place: the editor stayed open after saving');
        if (!rowK()) out.errors.push('keep place: saving dropped row 150 from the library');
        if (Math.abs(listK.scrollTop - topK) > 4) out.errors.push('keep place: saving moved the library from ' + topK + ' to ' + listK.scrollTop);
      }
      stubK.get_state = realStateK;
      stubK.get_prompt = realGetK;
      stubK.update_prompt = realUpdateK;
      coreK.assignPrompts(keepK);
      listK.scrollTop = 0;
      libK.renderLibrary();
      await sleep(100);
    }
    // The two probes below delete prompts for a moment: the grid gets its arrangement back after them.
    const viewsKeep = await import('./views.js');
    const layoutKeep = JSON.parse(JSON.stringify(viewsKeep.layoutOf(viewsKeep.activeView())));
    // A prompt deleted outside this window leaves the selection count.
    {
      const coreS = await import('./core.js');
      const libS = await import('./library.js');
      const stubS = window.__STUB_RESULTS__;
      const realStateS = stubS.get_state;
      await click('library-select-btn');
      const rowsS = [...document.querySelectorAll('#library-list .lib-item')].slice(0, 2);
      rowsS.forEach((r) => r.click());
      await sleep(150);
      const goneS = rowsS[1].dataset.id;
      const countS = () => document.getElementById('lib-batch-count').textContent;
      const wantS = (n) => coreS.t('selectedCount').replace('{n}', String(n));
      if (countS() !== wantS(2)) out.errors.push('deleted selection: two rows do not count as two: ' + countS());
      stubS.get_state = (a) => { const s = realStateS(a); return { ...s, prompts: s.prompts.filter((p) => p.id !== goneS) }; };
      window.__FIRE__('store-synced', null);
      await sleep(400);
      if (countS() !== wantS(1) || libS.libSelected.has(goneS)) out.errors.push('deleted selection: a prompt the sync deleted still counts: ' + countS());
      if (!document.getElementById('lib-batch-compare').disabled) out.errors.push('deleted selection: compare stays on with one prompt left');
      stubS.get_state = realStateS;
      window.__FIRE__('store-synced', null);
      await sleep(400);
      document.getElementById('lib-batch-none').click();
      await click('library-select-btn');
    }
    // A batch delete followed by a drag out of the library leaves no tile of a deleted prompt.
    {
      const idsD = [...document.querySelectorAll('#grid .tile[data-id]')].map((el) => el.dataset.id)
        .filter((id) => document.querySelector('#library-list .lib-item[data-id="' + id + '"]')).slice(0, 2);
      if (idsD.length < 2) out.errors.push('drag after batch: fewer than two grid prompts to work with');
      else {
        const rowOf = (id) => document.querySelector('#library-list .lib-item[data-id="' + id + '"]');
        await click('library-select-btn');
        rowOf(idsD[0]).click();
        await sleep(100);
        await click('lib-batch-delete');
        await sleep(200);
        const undoD = document.getElementById('toast').querySelector('.toast-btn');
        await click('library-select-btn');
        const row = rowOf(idsD[1]);
        const box = row.getBoundingClientRect();
        const atD = (x, y) => ({ bubbles: true, button: 0, clientX: x, clientY: y });
        row.dispatchEvent(new PointerEvent('pointerdown', atD(box.left + 60, box.top + 8)));
        window.dispatchEvent(new PointerEvent('pointermove', atD(box.left + 90, box.top + 48)));
        await sleep(400);
        if (document.querySelector('#grid .tile[data-id="' + idsD[0] + '"]')) out.errors.push('drag after batch: the deleted prompt still has a tile');
        window.dispatchEvent(new PointerEvent('pointerup', atD(1, 1)));
        await sleep(200);
        if (!undoD) out.errors.push('drag after batch: the delete offered no undo');
        else { undoD.click(); await sleep(300); }
        await click('library-btn');
        if (!rowOf(idsD[0])) out.errors.push('drag after batch: undo did not bring the prompt back');
      }
    }
    await window.__TAURI__.core.invoke('set_layout', { viewId: viewsKeep.activeView().id, cols: viewsKeep.activeView().cols, rows: viewsKeep.activeView().rows, layout: layoutKeep });
    await viewsKeep.renderGrid();
    await sleep(200);
    await click('library-close');
    await click('library-btn');
    await click('library-tab-history');
    layoutScan('copy history');
    mustReach('copy history', '#library .modal-head > #journal-clear');
"""
