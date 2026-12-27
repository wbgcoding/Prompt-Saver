SECTION = """\
    // P20: the library preview's line count is an expert value (default 2),
    // not a hardcoded CSS number.
    if (getComputedStyle(document.documentElement).getPropertyValue('--lib-preview-lines').trim() !== '2') {
      out.errors.push('the library preview line-count CSS var is not applied');
    }
    // 707: an automatic tile text wraps and grows to the largest size that fits its
    // box, with no cap below the box: a short name fills the tile, a long one wraps
    // without overflowing. Driven through the real fitTileText on detached tiles.
    {
      let fit707 = null;
      try { fit707 = (await import('./tiles.js')).fitTileText; } catch (e) { out.errors.push('707: tiles.js not importable: ' + e); }
      if (fit707) {
        const host707 = document.createElement('div');
        host707.style.cssText = 'position:fixed;left:0;top:0;width:200px;visibility:hidden;';
        document.body.appendChild(host707);
        const lines707 = (el) => { const rg = document.createRange(); rg.selectNodeContents(el); return new Set([...rg.getClientRects()].map((q) => Math.round(q.top))).size; };
        for (const [label707, text707] of [['short', 'Prompt 2'], ['long', 'Write a friendly reply to the customer about the delayed order and offer a discount']]) {
          const tile707 = document.createElement('div');
          // No .tile class: its padding would narrow the name below the measured box.
          tile707.dataset.fitMode = 'auto';
          const nm707 = document.createElement('span');
          nm707.className = 'tile-name';
          nm707.textContent = text707;
          tile707.appendChild(nm707);
          host707.appendChild(tile707);
          fit707(tile707, 200, 96);
          const px707 = parseFloat(nm707.style.fontSize);
          if (nm707.scrollHeight > 96 || nm707.scrollWidth > 200) out.errors.push('707: the ' + label707 + ' name overflows its box (' + nm707.scrollWidth + 'x' + nm707.scrollHeight + ')');
          if (label707 === 'short' && !(px707 > 32)) out.errors.push('707: the short name stays small at ' + px707 + 'px instead of filling the tile');
          if (label707 === 'long' && lines707(nm707) < 2) out.errors.push('707: the long name did not wrap');
        }
        host707.remove();
      }
    }
    // P32: font/size are advanced options now: the style row sits inside the
    // collapsed Advanced body, after the prompt text. A pure DOM-order check.
    {
      const styleRow = document.getElementById('modal-style-row');
      const advBody = document.getElementById('modal-advanced-body');
      const textWrap = document.getElementById('modal-text-wrap');
      if (!styleRow || !advBody || !textWrap) {
        out.errors.push('the editor is missing the style row, advanced body or text wrap');
      } else {
        if (!advBody.contains(styleRow)) out.errors.push('the font/size row is not inside the advanced options');
        if (!(textWrap.compareDocumentPosition(styleRow) & Node.DOCUMENT_POSITION_FOLLOWING)) {
          out.errors.push('the font/size row is not below the prompt text');
        }
      }
    }
    // The tab strip is the piece the header used to crush: below ~700px it kept a
    // ~45px sliver of a 244px strip, and every tab after the first became untouchable.
    const strip = document.getElementById('views');
    if (strip && !strip.classList.contains('hidden')) {
      const stripTabs = [...strip.querySelectorAll('.view-btn:not(.view-overflow)')];
      const widest = Math.max(0, ...stripTabs.map(t => t.getBoundingClientRect().width));
      if (strip.clientWidth < Math.min(widest, 90)) {
        out.layout.push('main window: the view tab strip is only ' + strip.clientWidth +
          'px wide (one tab is ' + Math.round(widest) + 'px)');
      }
      const missed = stripTabs.filter(t => !canHit(t));
      if (missed.length) {
        out.layout.push('main window: ' + missed.length + ' of ' + stripTabs.length +
          ' view tabs cannot be clicked');
      }
      strip.scrollLeft = 0;
    }
    // fav249: a favorite tile carries one display-only star in its top-right quarter, a
    // plain tile none; the expert switch removes it.
    {
      const coreF = await import('./core.js');
      const viewsF = await import('./views.js');
      const favOf = (id) => ((coreF.prompts.find((x) => x.id === id)) || {}).favorite === true;
      const tilesF = () => [...document.querySelectorAll('#grid .tile[data-id]:not(.folder-tile)')];
      const stars249 = () => document.querySelectorAll('#grid .tile-fav-badge').length;
      const favTile = tilesF().find((x) => favOf(x.dataset.id));
      const plainTile = tilesF().find((x) => !favOf(x.dataset.id));
      if (!favTile || !plainTile) out.errors.push('fav249: the grid has no favorite and plain tile to compare');
      else {
        const stars = favTile.querySelectorAll('.tile-fav-badge');
        if (stars.length !== 1) out.errors.push('fav249: a favorite tile has ' + stars.length + ' stars, expected 1');
        else {
          const tr = favTile.getBoundingClientRect();
          const sr = stars[0].getBoundingClientRect();
          if (sr.left + sr.width / 2 < tr.left + tr.width / 2 || sr.top + sr.height / 2 > tr.top + tr.height / 2) {
            out.errors.push('fav249: the star is not in the tile top-right quarter');
          }
          if (getComputedStyle(stars[0]).pointerEvents !== 'none') out.errors.push('fav249: the star takes clicks');
        }
        if (plainTile.querySelector('.tile-fav-badge')) out.errors.push('fav249: a plain tile has a star');
        const flags0 = coreF.settings.ui_flags;
        for (const off of ['tileFavBadge']) {
          coreF.settings.ui_flags = { ...(flags0 || {}), [off]: false };
          await viewsF.renderGrid(true);
          if (stars249() !== 0) out.errors.push('fav249: ' + off + ' off still shows ' + stars249() + ' stars');
        }
        coreF.settings.ui_flags = flags0;
        await viewsF.renderGrid(true);
        if (stars249() < 1) out.errors.push('fav249: the stars did not come back after the switches went on again');
      }
    }
    // 772a: the favourite badge follows the tile menu at once, both ways, and keeps the
    // stored state when the write is refused.
    {
      const core772 = await import('./core.js');
      const menus772 = await import('./gridMenus.js');
      const tile772 = (id) => document.querySelector('#grid .tile[data-id="' + id + '"]');
      const id772 = [...document.querySelectorAll('#grid .tile[data-id]:not(.folder-tile)')].map((el) => el.dataset.id)
        .find((i) => (core772.prompts.find((p) => p.id === i) || {}).favorite !== true);
      const toggle772 = async () => {
        const r = tile772(id772).getBoundingClientRect();
        menus772.openTileCtx(id772, r.left + 10, r.top + 10, false);
        await sleep(120);
        document.querySelector('#ctx [data-act="favorite"]').click();
        await sleep(250);
      };
      const badges772 = () => tile772(id772).querySelectorAll('.tile-fav-badge').length;
      if (!id772) out.errors.push('772a: the grid has no plain tile to mark');
      else {
        await toggle772();
        if (badges772() !== 1) out.errors.push('772a: the tile has ' + badges772() + ' badges after adding the favourite');
        await toggle772();
        if (badges772() !== 0) out.errors.push('772a: the badge stays after removing the favourite');
        const keep772 = window.__STUB_RESULTS__.set_favorite;
        window.__STUB_RESULTS__.set_favorite = () => { throw 'refused 772'; };
        await toggle772();
        window.__STUB_RESULTS__.set_favorite = keep772;
        if (badges772() !== 0) out.errors.push('772a: a refused favourite write left a badge on the tile');
        if ((core772.prompts.find((p) => p.id === id772) || {}).favorite === true) out.errors.push('772a: a refused favourite write kept the favourite');
      }
    }
    // 772b: the keyboard ring stays on a tile that is rebuilt because its picture arrived.
    {
      const core772 = await import('./core.js');
      const tiles772 = await import('./tiles.js');
      const flow772 = await import('./copyFlow.js');
      const views772 = await import('./views.js');
      const old772 = document.querySelector('#grid .tile[data-id]:not(.folder-tile)');
      const p772 = core772.prompts.find((p) => p.id === old772.dataset.id);
      const image772 = p772.image;
      p772.image = 'data:image/gif;base64,R0lGODlhAQABAIAAAAAAAP///yH5BAEAAAAALAAAAAABAAEAAAIBRAA7';
      old772.dataset[core772.IMG_WAIT] = p772.id;
      flow772.focusTile(p772.id);
      tiles772.scheduleImagePaint();
      await sleep(300);
      const next772 = document.querySelector('#grid .tile[data-id="' + p772.id + '"]');
      if (next772 === old772) out.errors.push('772b: the waiting tile was not repainted');
      else if (!next772.classList.contains('kb-focus')) out.errors.push('772b: the repainted tile lost the keyboard ring');
      // The stub hands out the same objects: leave no image key behind.
      if (image772 === undefined) delete p772.image; else p772.image = image772;
      flow772.clearKbFocus();
      await views772.renderGrid(true);
    }
    // 772c: switching a toolbar menu entry off and on keeps the keyboard focus on it.
    {
      const menus772 = await import('./gridMenus.js');
      menus772.openToolbarMenu(20, 20);
      await sleep(150);
      const second772 = () => menus772.toolbarMenu.querySelectorAll('button')[1];
      second772().focus();
      for (const pass of ['off', 'on']) {
        const before = second772();
        if (document.activeElement !== before) break;
        document.activeElement.click();
        await sleep(300);
        if (second772() === before) out.errors.push('772c: the menu was not rebuilt after switching ' + pass);
        if (document.activeElement !== second772()) out.errors.push('772c: switching the entry ' + pass + ' lost the keyboard focus');
      }
      if (document.activeElement !== second772()) {
        // Put the tool back on for the checks that follow.
        if (second772().getAttribute('aria-checked') === 'false') { second772().click(); await sleep(300); }
      }
      menus772.closeToolbarMenu();
    }
    // fb257: the untinted folder tile has a visible frame in every built-in theme
    // (border against the page background, WCAG contrast of at least 1.45).
    {
      const themeMod = await import('./theme.js');
      const rootF = document.documentElement;
      const prevTheme = rootF.getAttribute('data-theme');
      const noMotion = document.createElement('style');
      noMotion.textContent = '* { transition: none !important; animation: none !important; }';
      document.head.appendChild(noMotion);
      const toRgb = (css) => {
        const m = /^color[(]srgb ([0-9.e-]+) ([0-9.e-]+) ([0-9.e-]+)/.exec(css);
        if (m) return [Number(m[1]), Number(m[2]), Number(m[3])];
        const n = /^rgba?[(]([0-9.]+)[, ]+([0-9.]+)[, ]+([0-9.]+)/.exec(css);
        return n ? [Number(n[1]) / 255, Number(n[2]) / 255, Number(n[3]) / 255] : null;
      };
      const lum = (c) => { const f = (v) => (v <= 0.03928 ? v / 12.92 : Math.pow((v + 0.055) / 1.055, 2.4)); return 0.2126 * f(c[0]) + 0.7152 * f(c[1]) + 0.0722 * f(c[2]); };
      const ratio = (a, b) => { const x = lum(a), y = lum(b); return (Math.max(x, y) + 0.05) / (Math.min(x, y) + 0.05); };
      const folderF = document.querySelector('#grid .folder-tile:not(.tinted)');
      if (!folderF) out.errors.push('fb257: no untinted folder tile on the grid (fixture)');
      else {
        for (const themeId of themeMod.BUILTIN_THEMES) {
          rootF.setAttribute('data-theme', themeId);
          await sleep(60);
          const border = toRgb(getComputedStyle(folderF).borderTopColor);
          const page = toRgb(getComputedStyle(document.body).backgroundColor);
          if (!border || !page) { out.errors.push('fb257: ' + themeId + ': colour not readable: ' + getComputedStyle(folderF).borderTopColor + ' on ' + getComputedStyle(document.body).backgroundColor); continue; }
          const r257 = ratio(border, page);
          if (r257 < 1.45) out.errors.push('fb257: the folder frame in ' + themeId + ' has contrast ' + r257.toFixed(2) + ', want 1.45');
        }
      }
      if (prevTheme === null) rootF.removeAttribute('data-theme'); else rootF.setAttribute('data-theme', prevTheme);
      noMotion.remove();
    }
    // F27: the grid folder draws its own cell, hides its members as tiles and opens
    // a popover holding them.
    const fTile = document.querySelector('.tile.folder-tile');
    if (!fTile) {
      out.errors.push('the grid folder has no tile');
    } else {
      if (document.querySelector('.tile[data-id="p4"]')) {
        out.errors.push('a prompt inside the folder is still a tile of its own');
      }
      // 708: a folder is a normal card: the size of a neighbouring prompt tile, the
      // surface colour, a preview without a plate of its own and the title at the bottom.
      {
        const prompt708 = document.querySelector('.tile:not(.folder-tile)[data-id]');
        const fr708 = fTile.getBoundingClientRect();
        if (prompt708) {
          const pr708 = prompt708.getBoundingClientRect();
          if (Math.abs(fr708.width - pr708.width) > 1 || Math.abs(fr708.height - pr708.height) > 1) {
            out.errors.push('708: the folder tile is ' + Math.round(fr708.width) + 'x' + Math.round(fr708.height) + ', a prompt tile ' + Math.round(pr708.width) + 'x' + Math.round(pr708.height));
          }
        } else out.errors.push('708: no prompt tile next to the folder to compare with');
        const probe708 = document.createElement('div');
        probe708.style.background = 'var(--surface)';
        document.body.appendChild(probe708);
        const surface708 = getComputedStyle(probe708).backgroundColor;
        probe708.remove();
        if (!fTile.classList.contains('tinted') && getComputedStyle(fTile).backgroundColor !== surface708) {
          out.errors.push('708: the folder tile is ' + getComputedStyle(fTile).backgroundColor + ', not the surface colour ' + surface708);
        }
        const mini708 = fTile.querySelector('.folder-mini');
        const title708 = fTile.querySelector('.folder-title');
        if (mini708 && getComputedStyle(mini708).backgroundColor !== 'rgba(0, 0, 0, 0)') out.errors.push('708: the folder preview still has a plate of its own');
        if (mini708) {
          const mr708 = mini708.getBoundingClientRect();
          if (mr708.right > fr708.right + 1 || mr708.bottom > fr708.bottom + 1 || mr708.left < fr708.left - 1 || mr708.top < fr708.top - 1) out.errors.push('708: the folder preview leaves its tile');
        }
        if (mini708 && title708) {
          const tr708 = title708.getBoundingClientRect();
          if (tr708.top < mini708.getBoundingClientRect().bottom - 1) out.errors.push('708: the folder title does not sit below the preview');
          if (tr708.bottom > fr708.bottom + 1) out.errors.push('708: the folder title leaves its tile');
        }
      }
      // 364-shift: a new folder needs Shift held over a tile's centre; without it the tile is only
      // swapped (nothing arms). Dropping onto an existing folder tile works without a key.
      {
        const plain364 = [...document.querySelectorAll('.tile:not(.folder-tile)[data-id]')];
        const a364 = plain364[0], b364 = plain364[1];
        const mid364 = (el) => { const r = el.getBoundingClientRect(); return [r.left + r.width / 2, r.top + r.height / 2]; };
        if (!a364 || !b364) out.errors.push('364-shift: need two plain tiles to drag');
        else {
          const [ax, ay] = mid364(a364), [bx, by] = mid364(b364), [fx, fy] = mid364(fTile);
          const move364 = (x, y, shift) => window.dispatchEvent(new PointerEvent('pointermove', { bubbles: true, clientX: x, clientY: y, shiftKey: shift }));
          const armed364 = (el) => el.classList.contains('folder-arm') || el.classList.contains('folder-arming');
          a364.dispatchEvent(new PointerEvent('pointerdown', { bubbles: true, button: 0, clientX: ax, clientY: ay }));
          move364(ax + 14, ay + 14, false);
          move364(bx, by, false);
          await sleep(450);
          if (armed364(b364)) out.errors.push('364-shift: a tile centre armed a folder without Shift');
          const hint364 = document.querySelector('.folder-drag-hint');
          if (!hint364 || !hint364.classList.contains('show') || !hint364.textContent.trim()) out.errors.push('364-shift: no Shift hint over a tile centre');
          window.dispatchEvent(new KeyboardEvent('keydown', { key: 'Shift', shiftKey: true, bubbles: true }));
          await sleep(450);
          if (!b364.classList.contains('folder-arm')) out.errors.push('364-shift: Shift held over a tile centre did not arm a folder');
          if (hint364 && hint364.classList.contains('show')) out.errors.push('364-shift: the hint stays while Shift is held');
          window.dispatchEvent(new KeyboardEvent('keyup', { key: 'Shift', shiftKey: false, bubbles: true }));
          await sleep(100);
          if (armed364(b364)) out.errors.push('364-shift: releasing Shift left the folder armed');
          move364(fx, fy, false);
          await sleep(450);
          if (!fTile.classList.contains('folder-arm')) out.errors.push('364-shift: an existing folder did not arm without Shift');
          window.dispatchEvent(new PointerEvent('pointercancel', { bubbles: true }));
          await sleep(120);
          if (armed364(fTile) || (hint364 && hint364.classList.contains('show'))) out.errors.push('364-shift: cancelling the drag left the arm or the hint');
        }
      }
      const anchor = fTile.getBoundingClientRect();
      fTile.dispatchEvent(new PointerEvent('pointerdown', { bubbles: true, button: 0, clientX: 5, clientY: 5 }));
      window.dispatchEvent(new PointerEvent('pointerup', { bubbles: true, button: 0, clientX: 5, clientY: 5 }));
      await sleep(200);
      const pop = document.querySelector('.tile-folder-pop:not(.hidden)');
      const members = pop ? pop.querySelectorAll('.folder-member-tile').length : 0;
      if (members !== 5) out.errors.push('the open folder shows ' + members + ' of 5 entries');
      // 30: a member is as big as a grid tile (the folder cell) whenever three of
      // them fit the window side by side, and no member's name overflows its cell.
      if (pop) {
        // Layout sizes, not rects: the popover's pop-in animation scales it for a moment.
        const m30 = pop.querySelector('.folder-member-tile');
        const cellRect = m30 && { width: m30.offsetWidth, height: m30.offsetHeight };
        const fitsThree = 3 * anchor.width + 2 * 6 + 18 <= window.innerWidth * 0.96;
        if (!cellRect) {
          out.errors.push('30: the open folder has no member tile to measure');
        } else if (fitsThree && (Math.abs(cellRect.width - anchor.width) > 1.5 || Math.abs(cellRect.height - anchor.height) > 1.5)) {
          out.errors.push('30: a folder member is ' + Math.round(cellRect.width) + 'x' + Math.round(cellRect.height) + ', not the grid tile size ' + Math.round(anchor.width) + 'x' + Math.round(anchor.height));
        } else if (!fitsThree && 3 * cellRect.width > window.innerWidth) {
          out.errors.push('30: three folder members are wider than the window (' + Math.round(cellRect.width) + ' each)');
        }
        // Compare rendered rects, not scrollHeight/clientHeight: the auto-fit
        // text-box-trim on .tile-name.fit intentionally reports a layout height
        // smaller than its line box (optical centering) without actually
        // clipping any glyph, so that pairing is not a reliable overflow signal.
        const overflowing = [...pop.querySelectorAll('.folder-member-tile')].filter((btn) => {
          const nameEl = btn.querySelector('.tile-name');
          if (!nameEl || getComputedStyle(nameEl).display === 'none') return false;
          const b = btn.getBoundingClientRect(), n = nameEl.getBoundingClientRect();
          return n.left < b.left - 1 || n.right > b.right + 1 || n.top < b.top - 1 || n.bottom > b.bottom + 1;
        });
        if (overflowing.length) out.errors.push('30: ' + overflowing.length + ' folder member name(s) overflow their cell');
      }
      // The popover opens beside its tile when the rows fit there. Where they do not, it
      // may open over the tile (the grid is dimmed behind it) but then shows every row
      // inside the window without scrolling.
      if (pop) {
        const r = pop.getBoundingClientRect();
        const clear = r.top >= anchor.bottom - 1 || r.bottom <= anchor.top + 1 ||
          (pop.scrollHeight <= pop.clientHeight + 1 && r.top >= -1 && r.bottom <= window.innerHeight + 1);
        if (!clear) {
          out.errors.push('the folder popover covers the tile it belongs to (' +
            Math.round(r.top) + '..' + Math.round(r.bottom) + ' vs tile ' +
            Math.round(anchor.top) + '..' + Math.round(anchor.bottom) + ')');
        }
      }
      layoutScan('grid folder');
      // A member's context menu opens above the open folder, not behind its layer, and a
      // double right-click on a member opens the editor like on a grid tile.
      if (pop) {
        const mem = pop.querySelector('.folder-member-tile');
        const mr = mem.getBoundingClientRect();
        mem.dispatchEvent(new MouseEvent('contextmenu', { bubbles: true, cancelable: true, clientX: mr.left + 10, clientY: mr.top + 10 }));
        await sleep(150);
        const ctx = document.getElementById('ctx');
        if (!ctx || ctx.classList.contains('hidden')) {
          out.errors.push('a folder member right-click opened no context menu');
        } else {
          const cr = ctx.getBoundingClientRect();
          const hit = document.elementFromPoint(cr.left + cr.width / 2, cr.top + Math.min(cr.height / 2, 20));
          if (!hit || !ctx.contains(hit)) out.errors.push('the folder member context menu sits behind ' + (hit ? (hit.id || hit.className) : 'nothing'));
          document.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true }));
          await sleep(100);
          if (!ctx.classList.contains('hidden')) out.errors.push('Escape left the folder member menu open');
          if (pop.classList.contains('hidden')) out.errors.push('Escape closed the folder before the menu above it');
        }
        const gm = await import('./gridMenus.js');
        const id = mem.dataset.id;
        const t0 = performance.now();
        gm.openTileCtx(id, mr.left + 10, mr.top + 10, true, t0);
        gm.openTileCtx(id, mr.left + 10, mr.top + 10, true, t0 + 120);
        await sleep(250);
        const editor = document.getElementById('modal');
        if (!editor || editor.classList.contains('hidden')) out.errors.push('a double right-click on a folder member did not open the editor');
        if (document.querySelector('.tile-folder-pop:not(.hidden)')) out.errors.push('the folder stays open over the editor after a double right-click');
        if (ctx && !ctx.classList.contains('hidden')) out.errors.push('the context menu stays open after a double right-click');
        if (editor && !editor.classList.contains('hidden')) { document.getElementById('modal-cancel').click(); await sleep(200); }
      }
      document.body.dispatchEvent(new PointerEvent('pointerdown', { bubbles: true, button: 0 }));
      await sleep(120);
      // 70: dragging in the colour picker fires on every pointer-move frame - must
      // paint just this one folder tile in place, not rebuild the whole grid.
      fTile.dispatchEvent(new MouseEvent('contextmenu', { bubbles: true, cancelable: true }));
      await sleep(150);
      const colorBtn = document.querySelectorAll('.tab-menu button')[1];
      if (!colorBtn) {
        out.errors.push('70: the grid folder context menu has no colour option');
      } else {
        colorBtn.click();
        await sleep(150);
        const pick = document.querySelector('.color-pop:not(.hidden)');
        const sv = pick ? pick.querySelector('.cp-sv') : null;
        if (!pick || !sv) {
          out.errors.push('70: the folder colour picker did not open');
        } else {
          const r = sv.getBoundingClientRect();
          sv.dispatchEvent(new PointerEvent('pointerdown', { bubbles: true, pointerId: 1, clientX: r.left + 5, clientY: r.top + 5 }));
          sv.dispatchEvent(new PointerEvent('pointermove', { bubbles: true, pointerId: 1, clientX: r.left + 25, clientY: r.top + 25 }));
          await sleep(30);
          if (document.querySelector('.tile.folder-tile') !== fTile) {
            out.errors.push('70: painting a folder colour rebuilt the whole grid instead of the one tile');
          }
          if (!fTile.style.background) {
            out.errors.push('70: the folder tile did not pick up the live colour preview');
          }
        }
        document.body.dispatchEvent(new PointerEvent('pointerdown', { bubbles: true, button: 0 }));
        await sleep(120);
      }
      // 772d: Escape while a member is being dragged out cancels the drag.
      {
        const press772 = async () => {
          fTile.dispatchEvent(new PointerEvent('pointerdown', { bubbles: true, button: 0, clientX: 5, clientY: 5 }));
          window.dispatchEvent(new PointerEvent('pointerup', { bubbles: true, button: 0, clientX: 5, clientY: 5 }));
          await sleep(200);
          return [...document.querySelectorAll('.tile-folder-pop:not(.hidden) .folder-member-tile')];
        };
        const members772 = await press772();
        if (members772.length !== 5) out.errors.push('772d: the folder opened with ' + members772.length + ' of 5 entries');
        else {
          const r = members772[0].getBoundingClientRect();
          const x = r.left + r.width / 2, y = r.top + r.height / 2;
          members772[0].dispatchEvent(new PointerEvent('pointerdown', { bubbles: true, button: 0, clientX: x, clientY: y }));
          window.dispatchEvent(new PointerEvent('pointermove', { bubbles: true, clientX: x + 40, clientY: y + 40 }));
          if (!document.querySelector('.drag-ghost')) out.errors.push('772d: dragging a member showed no ghost');
          document.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true }));
          await sleep(120);
          if (document.querySelector('.drag-ghost')) out.errors.push('772d: Escape left the drag ghost');
          if (document.body.classList.contains('drag-active')) out.errors.push('772d: Escape left the drag running');
          const free = [...document.querySelectorAll('#grid .cell')].find((c) => !c.firstElementChild);
          const c = (free || fTile).getBoundingClientRect();
          window.dispatchEvent(new PointerEvent('pointerup', { bubbles: true, button: 0, clientX: c.left + c.width / 2, clientY: c.top + c.height / 2 }));
          await sleep(300);
          const left772 = (await press772()).length;
          if (left772 !== 5) out.errors.push('772d: the release after Escape still took a member out (' + left772 + ' of 5 left)');
          document.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true }));
          await sleep(120);
        }
      }
      // Dissolving must not just remove the folder tile - every member has to land
      // back on the grid as its own tile, not vanish into the library.
      fTile.dispatchEvent(new MouseEvent('contextmenu', { bubbles: true, cancelable: true }));
      await sleep(150);
      const dissolveBtn = document.querySelector('.tab-menu button.danger');
      if (!dissolveBtn) {
        out.errors.push('the grid folder context menu has no dissolve option');
      } else {
        dissolveBtn.click();
        await sleep(150);
        const cmDissolve = document.getElementById('confirm-modal');
        if (cmDissolve && !cmDissolve.classList.contains('hidden')) { await click('confirm-ok'); await sleep(250); }
        if (document.querySelector('.tile.folder-tile')) {
          out.errors.push('the folder tile survived dissolving it');
        }
        for (const mid of ['p4', 'p6', 'p8', 'p10', 'p11']) {
          if (!document.querySelector('.tile[data-id="' + mid + '"]')) {
            out.errors.push('dissolving the folder did not bring back ' + mid + ' as a tile');
          }
        }
      }
    }
    // P50: right-clicking a view tab's "Duplicate" entry creates a new, empty view
    // with the same name (+ suffix), color and grid size - cleaned up right after
    // so it doesn't throw off the view-count checks further down.
    {
      const homeTab = document.querySelector('.view-btn[data-view-id="home"]');
      if (!homeTab) {
        out.errors.push('the "home" view tab is missing for the duplicate-view check');
      } else {
        const tabCountBefore = document.querySelectorAll('#views .view-btn:not(.view-add-top):not(.view-more)').length;
        const menuItem = (text) => [...document.querySelectorAll('.tab-menu button[role="menuitem"]')]
          .find(el => el.textContent.trim() === text);
        homeTab.dispatchEvent(new MouseEvent('contextmenu', { bubbles: true }));
        await sleep(150);
        const dupItem = menuItem('Duplicate');
        if (!dupItem) {
          out.errors.push('the view tab context menu has no Duplicate entry');
          // English-only lookup above: under another language this never matches,
          // so the menu has to be closed by hand (its own dismiss listens for a
          // pointerdown outside it) or it leaks into later layout checks, sitting
          // wherever it was opened.
          document.body.dispatchEvent(new PointerEvent('pointerdown', { bubbles: true }));
          await sleep(100);
        } else {
          dupItem.click();
          await sleep(300);
          const tabsAfter = [...document.querySelectorAll('#views .view-btn:not(.view-add-top):not(.view-more)')];
          if (tabsAfter.length !== tabCountBefore + 1) {
            out.errors.push('duplicating a view did not add exactly one tab');
          } else {
            const newTab = tabsAfter.find(b => (b.querySelector('span') || {}).textContent === 'Home (copy)');
            if (!newTab) {
              out.errors.push('the duplicated view is not named "Home (copy)"');
            } else {
              // Clean up: delete the duplicate (one click, undo toast) so later view-count
              // assertions see the same tab bar they expect.
              newTab.dispatchEvent(new MouseEvent('contextmenu', { bubbles: true }));
              await sleep(150);
              const editItem = menuItem('Edit view');
              if (editItem) editItem.click();
              await sleep(200);
              const delBtn = document.getElementById('view-modal-delete');
              if (delBtn && !delBtn.classList.contains('hidden')) {
                delBtn.click(); await sleep(300);
              }
              // 434: the deleted view offers an Undo button - click it and prove the
              // view (name, member) really comes back, not just a bare empty tab.
              const viewUndoToast = document.getElementById('toast');
              const viewUndoBtn = viewUndoToast.querySelector('.toast-btn');
              if (!viewUndoToast.classList.contains('actionable') || !viewUndoBtn) {
                out.errors.push('434: deleting a view did not offer an undo toast');
              } else {
                viewUndoBtn.click();
                await sleep(300);
                const tabsRestored = [...document.querySelectorAll('#views .view-btn:not(.view-add-top):not(.view-more)')];
                if (tabsRestored.length !== tabCountBefore + 1) {
                  out.errors.push('434: undoing a deleted view did not bring the tab back');
                } else if (!tabsRestored.some(b => (b.querySelector('span') || {}).textContent === 'Home (copy)')) {
                  out.errors.push('434: the restored view lost its name');
                }
                if (viewUndoToast.classList.contains('show')) {
                  out.errors.push('434: the view-undo toast is still showing after being clicked');
                }
                // Delete it again for real (no undo this time) so the tab bar ends
                // this check exactly where later view-count assertions expect it.
                const restoredTab = tabsRestored.find(b => (b.querySelector('span') || {}).textContent === 'Home (copy)');
                if (restoredTab) {
                  restoredTab.dispatchEvent(new MouseEvent('contextmenu', { bubbles: true }));
                  await sleep(150);
                  const editItem2 = menuItem('Edit view');
                  if (editItem2) editItem2.click();
                  await sleep(200);
                  const delBtn2 = document.getElementById('view-modal-delete');
                  if (delBtn2 && !delBtn2.classList.contains('hidden')) {
                    delBtn2.click(); await sleep(300);
                  }
                }
              }
              const tabsFinal = document.querySelectorAll('#views .view-btn:not(.view-add-top):not(.view-more)').length;
              if (tabsFinal !== tabCountBefore) {
                out.errors.push('cleanup after the duplicate-view check left an extra tab behind');
              }
            }
          }
        }
      }
    }
    // 9: double-click an empty cell creates a prompt right there instead of typing
    // below and dragging it over. Done on "work" (an untouched, empty view) so it
    // never competes with the folder math above for a free cell.
    const workTab = document.querySelector('.view-btn[data-view-id="work"]');
    if (!workTab) {
      out.errors.push('the "work" view tab is missing for the double-click-create check');
    } else {
      workTab.click();
      await sleep(200);
      // P53: the grid keeps a CSS var of the active view's color, ready for the
      // (default-off) grid-border option even while the flag itself is off.
      if (getComputedStyle(document.documentElement).getPropertyValue('--active-view-color').trim() !== '#ef4444') {
        out.errors.push('the active-view-color CSS var did not follow the switch to "work"');
      }
      const cell00 = document.querySelector('#grid .cell[data-col="0"][data-row="0"]');
      if (!cell00 || cell00.firstElementChild) {
        out.errors.push('expected an empty cell on "work" to double-click-create into');
      } else {
        cell00.dispatchEvent(new MouseEvent('dblclick', { bubbles: true }));
        await sleep(200);
        const modalEl = document.getElementById('modal');
        if (!modalEl || modalEl.classList.contains('hidden')) {
          out.errors.push('double-clicking an empty cell did not open the create dialog');
        } else {
          document.getElementById('modal-name').value = 'Grid Click Prompt';
          document.getElementById('modal-text').value = 'Created by double-click.';
          document.getElementById('modal-confirm').click();
          await sleep(250);
          const placed = document.querySelector('#grid .cell[data-col="0"][data-row="0"] .tile');
          if (!placed) {
            out.errors.push('double-click-create did not land the new prompt on the clicked cell');
          } else if ((placed.querySelector('.tile-name') || {}).textContent !== 'Grid Click Prompt') {
            out.errors.push('the tile on the double-clicked cell is not the prompt just created');
          }
          // P89: creating a prompt runs the same near-duplicate check import does.
          await sleep(200);
          const toastEl2 = document.getElementById('toast');
          if (!(toastEl2.textContent || '').toLowerCase().includes('duplicate')) {
            out.errors.push('creating a prompt did not warn about possible duplicates: ' + toastEl2.textContent);
          }
        }
      }
      // 34: a {?} placeholder with no name inside warns before the save goes
      // through, and "save anyway" still lets it through.
      const cell10 = document.querySelector('#grid .cell[data-col="1"][data-row="0"]');
      if (!cell10 || cell10.firstElementChild) {
        out.errors.push('expected a second empty cell on "work" for the empty-variable check');
      } else {
        cell10.dispatchEvent(new MouseEvent('dblclick', { bubbles: true }));
        await sleep(200);
        document.getElementById('modal-name').value = 'Empty Var Prompt';
        document.getElementById('modal-text').value = 'Say {?} please.';
        document.getElementById('modal-confirm').click();
        await sleep(200);
        const cm = document.getElementById('confirm-modal');
        if (!cm || cm.classList.contains('hidden')) {
          out.errors.push('saving a prompt with an unnamed {?} variable did not warn');
        } else {
          if (document.getElementById('confirm-title').textContent !== 'Empty placeholder') {
            out.errors.push('the empty-variable warning has the wrong title');
          }
          document.getElementById('confirm-cancel').click(); // back to editing, not saved
          await sleep(150);
          if (document.getElementById('modal').classList.contains('hidden')) {
            out.errors.push('cancelling the empty-variable warning closed the editor instead of returning to it');
          } else {
            document.getElementById('modal-confirm').click(); // through again
            await sleep(200);
            document.getElementById('confirm-ok').click(); // save anyway
            await sleep(250);
            if (!document.querySelector('#grid .cell[data-col="1"][data-row="0"] .tile')) {
              out.errors.push('"save anyway" did not actually save the prompt');
            }
          }
        }
      }
      // A name or body that looks like markup must render as literal text, never
      // as a real element -- the one place a raw HTML string could ever reach the
      // page (the Markdown preview) escapes up front; every other renderer here
      // uses textContent, so this proves the tile path stays that way too.
      const xssCell = document.querySelector('#grid .cell[data-col="2"][data-row="0"]');
      if (!xssCell || xssCell.firstElementChild) {
        out.errors.push('expected a third empty cell on "work" for the injected-markup check');
      } else {
        xssCell.dispatchEvent(new MouseEvent('dblclick', { bubbles: true }));
        await sleep(200);
        document.getElementById('modal-name').value = XSS_NAME;
        document.getElementById('modal-text').value = XSS_TEXT;
        document.getElementById('modal-confirm').click();
        await sleep(250);
        const xssTile = document.querySelector('#grid .cell[data-col="2"][data-row="0"] .tile');
        if (!xssTile) {
          out.errors.push('the injected-markup prompt was not placed on the grid');
        } else {
          const tileName = xssTile.querySelector('.tile-name');
          if (!tileName || tileName.textContent !== XSS_NAME) {
            out.errors.push('the grid tile does not show injected markup as literal text');
          } else if (tileName.querySelector('img') || tileName.querySelector('script')) {
            out.errors.push('the grid tile turned injected markup into a real element');
          }
        }
      }
      const homeTab = document.querySelector('.view-btn[data-view-id="home"]');
      if (homeTab) { homeTab.click(); await sleep(200); }
    }
    await click('library-btn');
    layoutScan('library');
    mustReach('library', '#library .modal-head-actions > button');
    {
      const xssRow = [...document.querySelectorAll('#library-list .lib-item')]
        .find((r) => (r.querySelector('.lib-name') || {}).textContent === XSS_NAME);
      if (!xssRow) {
        out.errors.push('the injected-markup prompt is missing from the library list');
      } else if (xssRow.querySelector('.lib-name img') || xssRow.querySelector('.lib-name script')) {
        out.errors.push('the library row turned injected markup into a real element');
      }
    }
    // 17: "last edited" sort - from the last_edited_map fixture (p3 newest, then
    // p1, then p9; everything else - including the favorited p0/p5/p10, which
    // float to the top independently of this sort - has no version row and
    // sorts to the end).
    {
      const sortSel = document.getElementById('library-sort');
      if (!sortSel || ![...sortSel.options].some(o => o.value === 'lastEdited')) {
        out.errors.push('the library sort dropdown has no "last edited" option');
      } else {
        sortSel.value = 'lastEdited';
        sortSel.dispatchEvent(new Event('change'));
        await sleep(250);
        const order = [...document.querySelectorAll('#library-list .lib-item')].map(el => el.dataset.id);
        const idx = (id) => order.indexOf(id);
        if (idx('p3') < 0 || idx('p1') < 0 || idx('p9') < 0) {
          out.errors.push('"last edited" sort is missing a fixture prompt: ' + order.join(','));
        } else if (!(idx('p3') < idx('p1') && idx('p1') < idx('p9'))) {
          out.errors.push('"last edited" sort order is wrong: ' + order.join(','));
        } else if (idx('p2') >= 0 && idx('p2') < idx('p9')) {
          out.errors.push('a prompt with no edit history sorted before one that has it');
        }
        sortSel.value = 'default';
        sortSel.dispatchEvent(new Event('change'));
        await sleep(200);
      }
    }
    // 423 setup: 2 disposable tags for the merge check below, added to a single
    // prompt (not the fixture's shared "Draft"/"Work") so later assertions that
    // depend on those two staying exactly as the fixture made them still hold.
    {
      await click('library-select-btn');
      document.querySelector('#library-list .lib-item[data-id="p1"]')?.click();
      await sleep(150);
      const setupAdd = document.getElementById('lib-batch-tag-add');
      if (!setupAdd) {
        out.errors.push('423: the batch tag add button is missing for merge-test setup');
      } else {
        setupAdd.click();
        await sleep(150);
        document.getElementById('confirm-input').value = 'MergeSrcTmp';
        document.getElementById('confirm-ok').click();
        await sleep(150);
        setupAdd.click();
        await sleep(150);
        document.getElementById('confirm-input').value = 'MergeDstTmp';
        document.getElementById('confirm-ok').click();
        await sleep(150);
      }
      document.getElementById('lib-batch-none').click();
      await click('library-select-btn'); // back out of select mode
    }
    // Tags: the filter row lists them, a chip narrows the list, the manager opens.
    const chips = [...document.querySelectorAll('#library-tagbar .tag-filter')];
    if (chips.length < 2) {
      out.errors.push('the library tag filter row is empty');
    } else {
      const before = document.querySelectorAll('#library-list .lib-item').length;
      chips[0].click();
      await sleep(250);
      const after = document.querySelectorAll('#library-list .lib-item').length;
      if (after >= before) out.errors.push('a tag chip did not narrow the library list');
      const active = document.querySelector('#library-tagbar .tag-filter.active');
      if (!active) out.errors.push('the selected tag chip is not marked active');
      else { active.click(); await sleep(200); }
      const mgr = [...document.querySelectorAll('#library-tagbar .tag-action')].pop();
      if (mgr) { mgr.click(); await sleep(250); }
      const tm = document.getElementById('tag-modal');
      if (tm.classList.contains('hidden')) {
        out.errors.push('the tag manager did not open');
      } else if (!document.querySelectorAll('#tag-modal-list .tag-manage-row').length) {
        out.errors.push('the tag manager listed no tags');
      } else {
        const rowFor = (name) => [...document.querySelectorAll('#tag-modal-list .tag-manage-row')]
          .find(r => (r.querySelector('.tag-manage-name') || {}).textContent === name);
        // 423: merge "MergeSrcTmp" into "MergeDstTmp" (the setup above) via the
        // row's Merge button, disposable tags,
        // never the fixture's own "Draft"/"Work" that other checks rely on.
        const srcRow = rowFor('MergeSrcTmp');
        const mergeBtn = srcRow?.querySelector('[data-act="merge"]');
        if (!srcRow || !mergeBtn) {
          out.errors.push('423: the tag manager has no Merge button for "MergeSrcTmp"');
        } else {
          const runMerge = async () => {
            rowFor('MergeSrcTmp').querySelector('[data-act="merge"]').click();
            await sleep(150);
            document.getElementById('confirm-input').value = 'MergeDstTmp';
            document.getElementById('confirm-ok').click(); // target picker: the only dialog
            await sleep(250);
          };
          await runMerge();
          if (!document.getElementById('confirm-modal').classList.contains('hidden')) {
            out.errors.push('676: a second confirmation dialog opened after picking the merge target');
          }
          if (rowFor('MergeSrcTmp')) out.errors.push('423: "MergeSrcTmp" is still listed after merging it into "MergeDstTmp"');
          // The merge ran at once and its toast carries an Undo that brings the
          // source tag back; then merge again so the later checks start as before.
          const mergeUndoBtn = document.getElementById('toast').querySelector('.toast-btn');
          if (!mergeUndoBtn) {
            out.errors.push('676: merging two tags did not offer an undo toast');
          } else {
            mergeUndoBtn.click();
            await sleep(400);
            if (!rowFor('MergeSrcTmp')) out.errors.push('676: undoing a tag merge did not bring the source tag back');
            if (!rowFor('MergeDstTmp')) out.errors.push('676: undoing a tag merge lost the target tag');
            await runMerge();
            if (rowFor('MergeSrcTmp')) out.errors.push('676: merging again after an undo left the source tag listed');
          }
          const stillShown = [...document.querySelectorAll('#library-list .tag-mark')].some((c) => c.textContent === 'MergeSrcTmp');
          if (stillShown) out.errors.push('423: a library row still shows the merged-away tag');
        }
        // 434: deleting a tag offers an Undo button, and clicking it re-adds the
        // tag text to every prompt that had it. Uses the same disposable
        // "MergeDstTmp" tag the merge check above just produced.
        const dstRow = rowFor('MergeDstTmp');
        const delBtn = dstRow?.querySelector('[data-act="delete"]');
        if (!dstRow || !delBtn) {
          out.errors.push('434: the tag manager has no Delete button for "MergeDstTmp"');
        } else {
          delBtn.click();
          await sleep(150);
          document.getElementById('confirm-ok').click();
          await sleep(250);
          if (rowFor('MergeDstTmp')) out.errors.push('434: "MergeDstTmp" is still listed after deleting it');
          const tagUndoToast = document.getElementById('toast');
          const tagUndoBtn = tagUndoToast.querySelector('.toast-btn');
          if (!tagUndoToast.classList.contains('actionable') || !tagUndoBtn) {
            out.errors.push('434: deleting a tag did not offer an undo toast');
          } else {
            tagUndoBtn.click();
            await sleep(300);
            if (!rowFor('MergeDstTmp')) out.errors.push('434: undoing a deleted tag did not bring it back');
            const chipBack = [...document.querySelectorAll('#library-list .tag-mark')].some((c) => c.textContent === 'MergeDstTmp');
            if (!chipBack) out.errors.push('434: undoing a deleted tag did not restore it on the prompt row');
            if (tagUndoToast.classList.contains('show')) {
              out.errors.push('434: the tag-undo toast is still showing after being clicked');
            }
            // Delete it again for real (no undo) so the tag list ends this
            // check the way it started, minus the disposable merge source.
            const dstRow2 = rowFor('MergeDstTmp');
            const delBtn2 = dstRow2?.querySelector('[data-act="delete"]');
            if (delBtn2) {
              delBtn2.click();
              await sleep(150);
              document.getElementById('confirm-ok').click();
              await sleep(250);
            }
          }
        }
      }
      await click('tag-modal-close');
    }
    // 402: with many views, the tabs that do not fit move into a "More views" menu, the
    // active view's tab stays on the bar and nothing is left scrolling sideways.
    {
      const core402 = await import('./core.js');
      const views402 = await import('./views.js');
      const keep402 = { views: core402.settings.views, active: core402.settings.active_view };
      core402.settings.views = Array.from({ length: 20 }, (_, i) => ({ id: 'v402-' + i, name: 'View number ' + (i + 1), cols: 4, rows: 3, layouts: {}, color: '', members: [] }));
      core402.settings.active_view = 'v402-15';
      views402.renderViews();
      await sleep(150);
      const bar402 = document.getElementById('views');
      const more402 = bar402.querySelector('.view-more');
      const shown402 = [...bar402.querySelectorAll('.view-btn[data-view-id]:not(.view-overflow)')];
      if (!more402) {
        out.errors.push('402: 20 views at ' + window.innerWidth + ' px show no "More views" button');
      } else {
        if (!shown402.some((b) => b.dataset.viewId === 'v402-15')) out.errors.push('402: the active view has no tab on the bar');
        if (shown402.length < 1 || shown402.length >= 20) out.errors.push('402: ' + shown402.length + ' of 20 tabs on the bar');
        if (bar402.scrollWidth > bar402.clientWidth + 1 && bar402.clientWidth > 200) out.errors.push('402: the bar still scrolls sideways (' + bar402.scrollWidth + ' of ' + bar402.clientWidth + ', ' + shown402.length + ' tabs)');
        if (!more402.getAttribute('aria-label')) out.errors.push('402: the "More views" button has no label');
        const order402 = shown402.map((b) => Number(b.dataset.viewId.slice(5)));
        if (order402.some((n, i) => i && n < order402[i - 1])) out.errors.push('402: the tabs on the bar lost their order');
        more402.click();
        await sleep(150);
        const items402 = [...document.querySelectorAll('.tab-menu:not(.hidden) button[role="menuitem"]')];
        if (items402.length !== 20 - shown402.length) out.errors.push('402: the menu lists ' + items402.length + ' views, ' + (20 - shown402.length) + ' are hidden');
        if (items402.some((b) => shown402.some((s) => s.textContent.trim() === b.textContent.trim()))) out.errors.push('402: the menu lists a view that is on the bar');
        document.body.dispatchEvent(new PointerEvent('pointerdown', { bubbles: true }));
        await sleep(100);
      }
      core402.settings.views = keep402.views;
      core402.settings.active_view = keep402.active;
      views402.renderViews();
      await sleep(100);
    }
    // view keyboard probe: the view dialog, the tabs and grid folders work by keyboard.
    {
      const R = window.__STUB_RESULTS__;
      const core = await import('./core.js');
      const views = await import('./views.js');
      const folders = await import('./gridFolders.js');
      const inv = window.__TAURI__.core.invoke;
      const key = (el, k) => el.dispatchEvent(new KeyboardEvent('keydown', { key: k, bubbles: true, cancelable: true }));
      const vm = views.viewModal;
      const open = () => !vm.root.classList.contains('hidden');
      const listOpen = () => !views.numPop.classList.contains('hidden');
      const tab = (id) => document.querySelector('#views .view-btn[data-view-id="' + id + '"]');
      const onTab = (id) => !!tab(id) && document.activeElement === tab(id);
      const fail = (m) => out.errors.push('view keys: ' + m);
      // Nothing else may be open, or it takes the first Escape.
      for (let i = 0; i < 3 && document.querySelector('.modal-backdrop:not(.hidden), #confirm-modal:not(.hidden)'); i++) { key(document.body, 'Escape'); await sleep(100); }
      const start = core.settings.active_view;
      if (core.settings.views.length < 2) core.assignSettings(await inv('add_view', { name: 'Keys', color: '' }));
      core.assignSettings(await inv('set_active_view', { id: start }));
      await views.renderGrid(true);
      const a = start;
      const b = core.settings.views.find((v) => v.id !== a).id;
      const view = (id) => core.settings.views.find((v) => v.id === id);

      // Escape closes the number list only.
      views.openViewModal(view(a));
      vm.cols.focus();
      if (!listOpen()) fail('the columns box opens no list');
      key(vm.cols, 'Escape');
      if (listOpen()) fail('Escape left the number list open');
      if (!open()) fail('Escape in the number list closed the view dialog');
      key(vm.cols, 'Escape');
      if (open()) fail('a second Escape left the view dialog open');

      // The header boxes: Escape closes the list and keeps the selection.
      const qg = document.getElementById('qg-cols');
      core.gridSelected.add('keep');
      document.getElementById('quick-grid').style.display = 'flex';
      qg.focus();
      if (!listOpen()) fail('the header box opens no list');
      key(qg, 'Escape');
      if (listOpen()) fail('Escape left the header list open');
      if (!core.gridSelected.has('keep')) fail('Escape in the header list cleared the selection');
      core.gridSelected.delete('keep');
      qg.blur();
      document.getElementById('quick-grid').style.display = '';

      // Switching a view by its tab keeps the focus on that tab.
      tab(b).focus();
      tab(b).click();
      await sleep(500);
      if (!onTab(b)) fail('the focus left the tab after switching the view');
      tab(a).click();
      await sleep(500);

      // Closing the dialog returns the focus, also to a rebuilt tab and through the tab menu.
      tab(a).focus();
      views.openViewModal(view(a));
      key(vm.name, 'Escape');
      if (!onTab(a)) fail('closing the view dialog lost the focus');
      tab(a).focus();
      views.openViewModal(view(a));
      views.renderViews();
      key(vm.name, 'Escape');
      if (!onTab(a)) fail('closing the view dialog lost the focus after the tabs were rebuilt');
      tab(a).focus();
      tab(a).dispatchEvent(new MouseEvent('contextmenu', { bubbles: true, cancelable: true }));
      const edit = [...document.querySelectorAll('.tab-menu:not(.hidden) button')].find((x) => x.textContent.trim() === core.t('editViewTitle'));
      edit.focus();
      edit.click();
      key(vm.name, 'Escape');
      if (!onTab(a)) fail('closing a dialog opened from the tab menu lost the focus');

      // Closing while the save runs still stores colour and size for that view.
      const orig = { rename_view: R.rename_view, set_view_color: R.set_view_color, set_view_grid: R.set_view_grid };
      const seen = [];
      let release;
      const gate = new Promise((r) => { release = r; });
      R.rename_view = async (x) => { await gate; return orig.rename_view(x); };
      for (const cmd of ['set_view_color', 'set_view_grid']) R[cmd] = (x) => { seen.push([cmd, x.id]); return orig[cmd](x); };
      views.openViewModal(view(a));
      vm.confirm.click();
      key(vm.name, 'Escape');
      views.openViewModal(view(b));
      release();
      await sleep(400);
      if (seen.length !== 2 || seen.some(([, id]) => id !== a)) fail('a dialog closed during the save lost colour or size: ' + JSON.stringify(seen));
      if (!open()) fail('a late save closed the dialog of another view');
      views.closeViewModal();
      Object.assign(R, orig);

      // Enter works again on a tab after one was dragged with the mouse.
      const r = tab(a).getBoundingClientRect();
      const at = (y) => ({ button: 0, bubbles: true, clientX: r.left + 3, clientY: y });
      tab(a).dispatchEvent(new PointerEvent('pointerdown', at(r.top + 3)));
      window.dispatchEvent(new PointerEvent('pointermove', at(r.top + 200)));
      window.dispatchEvent(new PointerEvent('pointerup', at(r.top + 200)));
      await sleep(50);
      tab(b).click();
      await sleep(500);
      if (core.settings.active_view !== b) fail('a tab ignores the keyboard after a tab drag');
      tab(a).click();
      await sleep(500);

      // Closing a grid folder puts the focus on its tile, and Enter opens it again.
      const before = core.settings.tile_folders || [];
      const ids = core.prompts.slice(0, 2).map((p) => p.id);
      core.settings.tile_folders = [...before, { id: 'kbf', name: 'KB', color: '', view_id: a, cell: [0, 0], members: ids }];
      const holder = document.querySelector('#grid .cell');
      const kept = [...holder.childNodes];
      const tile = folders.buildFolderTile(core.settings.tile_folders.at(-1));
      holder.replaceChildren(tile);
      folders.openTileFolderPop(core.settings.tile_folders.at(-1), tile);
      const pop = folders.tileFolderPop;
      pop.querySelector('.folder-member-tile').focus();
      key(document.activeElement, 'Escape');
      if (!pop.classList.contains('hidden')) fail('Escape left the grid folder open');
      if (document.activeElement !== tile) fail('closing the grid folder lost the focus');
      // The grid keys rest under an open dialog: set aside what earlier steps left open.
      const left = [...document.querySelectorAll('.overlay:not(.hidden)')];
      left.forEach((o) => o.classList.add('hidden'));
      key(tile, 'Enter');
      if (pop.classList.contains('hidden')) fail('Enter on the folder tile does not open it again: ' + left.map((o) => o.id).join());
      folders.closeTileFolderPop();
      left.forEach((o) => o.classList.remove('hidden'));
      core.settings.tile_folders = before;
      holder.replaceChildren(...kept);
      await views.renderGrid(true);
    }
    // end of view keyboard probe
    // 810: a tile pushed out of its cell takes a free one, the cell an archived prompt keeps
    // is given away only when no other is left, and the enlarge button seats who has none.
    {
      const core810 = await import('./core.js');
      const views810 = await import('./views.js');
      const tiles810 = await import('./tiles.js');
      const lib810 = await import('./library.js');
      const inv810 = window.__TAURI__.core.invoke;
      const home810 = core810.settings.active_view;
      const multi810 = core810.settings.ui_flags.multiViewPrompt === true;
      // The tag name is stored on first use; without it nothing counts as archived.
      const text810 = core810.txt('archiveTag');
      const tag810 = (await import('./librarySearch.js')).archiveTagName();
      await inv810('set_ui_text', { key: 'archiveTag', value: tag810 });
      const [a, b, c, d, z, e] = core810.prompts.filter((p) => !(p.tags || []).length && !p.secret && !p.locked).slice(0, 6).map((p) => p.id);
      let view810 = null;
      const at = (id) => (views810.layoutOf(views810.activeView())[id] || []).join(',');
      const drop = async () => {
        for (const f of core810.settings.tile_folders.filter((f) => f.view_id === view810)) await inv810('delete_tile_folder', { id: f.id });
        await inv810('delete_view', { id: view810 });
      };
      const fresh = async (layout, folderCell) => {
        if (view810) await drop();
        view810 = (await inv810('add_view', { name: 'V810', color: '' })).active_view;
        await inv810('set_view_grid', { id: view810, cols: 2, rows: 2 });
        await inv810('set_layout', { viewId: view810, cols: 2, rows: 2, layout });
        if (folderCell) await inv810('save_tile_folder', { id: '', name: 'F810', color: '', viewId: view810, cell: folderCell, members: [c, d] });
        await views810.renderGrid();
      };
      await inv810('set_ui_flag', { key: 'multiViewPrompt', enabled: true });
      await inv810('batch_prompts', { ids: [z], action: 'tag-add', tag: tag810 });
      if (!e) out.errors.push('810: the fixture has no six plain prompts');

      await fresh({ [a]: [0, 0] });
      await tiles810.placeTile(b, 0, 0);
      if (at(b) !== '0,0' || !at(a)) out.errors.push('810: the pushed tile got no cell on a grid with free ones (a=' + at(a) + ', b=' + at(b) + ')');

      await fresh({ [a]: [0, 0], [z]: [1, 0] });
      await tiles810.placeTile(b, 0, 0);
      if (at(a) !== '0,1' || at(z) !== '1,0') out.errors.push('810: the pushed tile did not take a truly empty cell first (a=' + at(a) + ', z=' + at(z) + ')');

      await fresh({ [a]: [0, 0], [z]: [1, 0] });
      await tiles810.placeTile(b, 1, 0);
      if (at(b) !== '1,0' || !at(z) || at(z) === '1,0') out.errors.push('810: a drop on the kept cell removed the archived place while cells were free (z=' + at(z) + ')');

      await fresh({ [a]: [0, 0], [b]: [1, 0], [c]: [0, 1], [z]: [1, 1] });
      await tiles810.placeTile(d, 0, 0);
      if (at(a) !== '1,1' || at(z)) out.errors.push('810: with only a kept cell free the pushed tile did not take it (a=' + at(a) + ', z=' + at(z) + ')');

      await fresh({ [a]: [0, 0], [b]: [1, 0], [c]: [0, 1], [z]: [1, 1] });
      lib810.renderLibrary();
      await sleep(150);
      const add810 = document.querySelector('#library-list .lib-item[data-id="' + d + '"] .lib-add');
      if (!add810) out.errors.push('810: the library row has no add button');
      else {
        add810.click();
        await sleep(250);
        if (at(d) !== '1,1' || at(z)) out.errors.push('810: the add button does not use the kept cell of an otherwise full grid (d=' + at(d) + ', z=' + at(z) + ')');
      }
      // The archived prompt comes back: it has no cell, the notice says so, the button seats it.
      await inv810('batch_prompts', { ids: [z], action: 'tag-remove', tag: tag810 });
      await views810.renderGrid();
      const notice810 = document.getElementById('grid-overflow');
      if (notice810.classList.contains('hidden')) out.errors.push('810: no notice for the returned prompt without a cell');
      document.getElementById('grid-overflow-grow').click();
      await sleep(250);
      if (!at(z)) out.errors.push('810: enlarging did not seat the returned prompt');
      await inv810('batch_prompts', { ids: [z], action: 'tag-add', tag: tag810 });

      await fresh({ [a]: [0, 0], [b]: [1, 0] });
      await inv810('set_layout', { viewId: view810, cols: 2, rows: 2, layout: { [a]: [0, 0] } });
      await views810.renderGrid();
      document.getElementById('grid-overflow-grow').click();
      await sleep(250);
      const v810 = views810.activeView();
      if (!at(b) || v810.cols !== 2 || v810.rows !== 2) out.errors.push('810: with enough cells the button does not seat the member (b=' + at(b) + ', ' + v810.cols + 'x' + v810.rows + ')');

      // A kept cell counts as used for the size: the button still grows the grid.
      await fresh({ [a]: [0, 0], [b]: [1, 0], [c]: [0, 1], [d]: [1, 1] });
      await inv810('set_layout', { viewId: view810, cols: 2, rows: 2, layout: { [a]: [0, 0], [b]: [1, 0], [c]: [0, 1], [z]: [1, 1] } });
      await views810.renderGrid();
      document.getElementById('grid-overflow-grow').click();
      await sleep(250);
      if (!at(d)) out.errors.push('810: the button does nothing when a kept cell holds the last place');

      const folderCell810 = () => ((core810.settings.tile_folders.find((f) => f.view_id === view810) || {}).cell || []).join(',');
      await fresh({ [a]: [0, 0], [z]: [1, 0] }, [5, 5]);
      if (folderCell810() !== '0,1' || at(z) !== '1,0') out.errors.push('810: a moved folder did not take a truly empty cell first (folder ' + folderCell810() + ', z=' + at(z) + ')');
      await fresh({ [a]: [0, 0], [b]: [1, 0], [z]: [0, 1], [e]: [1, 1] }, [5, 5]);
      await sleep(150);
      if (folderCell810() !== '0,1' || at(z)) out.errors.push('810: on a full grid the folder did not take over the kept cell (folder ' + folderCell810() + ', z=' + at(z) + ')');

      // 811: a state answer on its way never goes back in time, and a redraw from local state
      // writes nothing back.
      {
        const folders811 = await import('./gridFolders.js');
        const real = window.__TAURI__.core.invoke;
        const sent = [];
        let held = null;
        let refuse = false;
        let fetches = 0;
        let release = () => {};
        window.__TAURI__.core.invoke = async (cmd, args, opts) => {
          sent.push(cmd);
          if (cmd === 'get_state') fetches++;
          if (refuse && cmd === 'save_tile_folder') throw 'save-failed';
          const answer = await real(cmd, args, opts);
          if (cmd === 'get_state' && held === 'next') {
            held = new Promise((r) => { release = r; });
            await held;
          }
          return answer;
        };
        const stored = () => (core810.settings.tile_folders.find((f) => f.view_id === view810) || null);

        await fresh({ [a]: [0, 0] });
        held = 'next';
        const fetching = views810.renderGrid();
        await sleep(50);
        const placing = tiles810.placeTile(a, 1, 0);
        await sleep(50);
        release();
        await Promise.all([fetching, placing]);
        await sleep(150);
        if (at(a) !== '1,0') out.errors.push('811: a state answer from before the drop moved the tile back (a=' + at(a) + ')');

        await fresh({ [a]: [0, 0] });
        views810.layoutOf(views810.activeView())['ghost811'] = [1, 1];
        sent.length = 0;
        await views810.renderGrid(true);
        await sleep(100);
        if (sent.includes('set_layout')) out.errors.push('811: a redraw from local state wrote the layout back');

        await fresh({ [a]: [0, 0] }, [1, 0]);
        const before = stored();
        const renaming = folders811.renameTileFolder(before);
        await sleep(150);
        await inv810('save_tile_folder', { id: before.id, name: before.name, color: before.color, viewId: view810, cell: before.cell, members: [c, d, e] });
        core810.assignSettings(await inv810('get_settings'));
        document.getElementById('confirm-input').value = 'R811';
        document.getElementById('confirm-ok').click();
        await renaming;
        await sleep(100);
        const after = stored();
        if (!after || after.name !== 'R811' || !after.members.includes(e)) out.errors.push('811: the rename undid what arrived while the dialog was open (' + JSON.stringify(after && [after.name, after.members.length]) + ')');

        folders811.closeTileFolderPop();
        const loose = folders811.buildFolderTile(stored());
        folders811.openTileFolderPop(stored(), loose);
        await sleep(100);
        const member = folders811.tileFolderPop.querySelector('.folder-member-tile');
        if (!member || member.offsetWidth <= 70) out.errors.push('811: a folder pressed during a redraw opens with tiny members (' + (member && member.offsetWidth) + ')');
        folders811.closeTileFolderPop();

        // A refused folder repair says so once, it does not fetch and repair for ever.
        await inv810('save_tile_folder', { id: stored().id, name: 'F810', color: '', viewId: view810, cell: [5, 5], members: [c, d] });
        refuse = true;
        fetches = 0;
        await views810.renderGrid();
        await sleep(400);
        if (fetches > 3) out.errors.push('811: a refused folder repair keeps fetching (' + fetches + ')');
        refuse = false;
        window.__TAURI__.core.invoke = real;
      }

      await drop();
      await inv810('batch_prompts', { ids: [z], action: 'tag-remove', tag: tag810 });
      await inv810('set_ui_flag', { key: 'multiViewPrompt', enabled: multi810 });
      await inv810('set_ui_text', { key: 'archiveTag', value: text810 });
      await inv810('set_active_view', { id: home810 });
      await views810.renderGrid();
      await sleep(100);
    }
    // The rotation badge follows entries that change outside the editor.
    {
      const coreR = await import('./core.js');
      const invR = window.__TAURI__.core.invoke;
      const tileR = [...document.querySelectorAll('#grid .tile[data-id]')].find((el) =>
        coreR.prompts.some((p) => p.id === el.dataset.id && !(p.variants || []).length && !p.secret));
      if (!tileR) out.errors.push('badge refresh: no plain tile to work with');
      else {
        const idR = tileR.dataset.id;
        const badgeR = () => (document.querySelector('#grid .tile[data-id="' + idR + '"] .tile-rotate-badge') || {}).textContent;
        for (const [variants, want] of [[['Two'], '1/2'], [['Two', 'Three'], '1/3']]) {
          await invR('update_prompt', { id: idR, variants });
          window.__FIRE__('store-synced', null);
          await sleep(400);
          if (badgeR() !== want) out.errors.push('badge refresh: the badge shows "' + badgeR() + '" instead of "' + want + '"');
        }
        await invR('update_prompt', { id: idR, variants: [] });
        window.__FIRE__('store-synced', null);
        await sleep(400);
      }
    }
"""
