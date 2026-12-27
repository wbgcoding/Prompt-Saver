"""Single-boot probes for the grid, the pill and the folder window: tile drag onto a view tab, badges, wording, parked marker, drag-out and size races."""


# 420: dragging a grid tile onto a view tab. Its own boot, same reasoning as
# SEAL_PROBE above: the fixture's "work" view is shrunk to its own single cell
# (window.__DRAG_VIEW_TEST__, see tauri_stub.js) so one placement fills it,
# and the whole scenario needs a fixture shape the main sweep no longer has by
# the time it gets this far.
DRAG_VIEW_PROBE = """
<script>
(async () => {
  const errs = [];
  const sleep = (ms) => new Promise(r => setTimeout(r, ms));
  const beat = setInterval(() => {
    document.documentElement.style.setProperty('--drag-view-tick', String(Date.now()));
    document.body.getBoundingClientRect();
  }, 40);
  const visible = (el) => !!el && !el.classList.contains('hidden');
  const callsFor = (cmd) => (window.__SMOKE_ARGS__ || []).filter(([c]) => c === cmd).map(([, a]) => a);
  const tabFor = (id) => document.querySelector('.view-btn[data-view-id="' + id + '"]');
  const tileEl = (id) => document.querySelector('#grid .tile[data-id="' + id + '"]');
  const selectTile = (id) => { const btn = tileEl(id) && tileEl(id).querySelector('.tile-select'); if (btn) btn.click(); };
  const centre = (el) => { const r = el.getBoundingClientRect(); return [r.left + r.width / 2, r.top + r.height / 2]; };
  const switchToTab = async (id) => {
    tabFor(id).click();
    await sleep(250);
  };
  const ptr = (type, x, y, el, extra) => (el || window).dispatchEvent(new PointerEvent(type, Object.assign({
    bubbles: true, cancelable: true, button: 0, isPrimary: true, pointerId: 6, clientX: x, clientY: y,
  }, extra || {})));
  // Presses a tile and drags it toward (tx, ty) -- past the reorder threshold,
  // then onto the target -- without releasing yet.
  const dragTileTo = async (tile, tx, ty) => {
    const [sx, sy] = centre(tile);
    ptr('pointerdown', sx, sy, tile);
    ptr('pointermove', sx + 8, sy - 8, tile);
    await sleep(80);
    ptr('pointermove', tx, ty, window);
    await sleep(80);
  };
  const endDrag = async (x, y, ctrl) => {
    ptr('pointerup', x, y, window, ctrl ? { ctrlKey: true } : {});
    await sleep(300);
  };
  try {
    const cm = document.getElementById('confirm-modal');
    for (let i = 0; i < 80 && !visible(cm); i++) await sleep(100);
    if (visible(cm)) { document.getElementById('confirm-cancel').click(); await sleep(300); }

    const viewsBar = document.getElementById('views');
    if (!visible(viewsBar)) {
      errs.push('the view switcher is not visible for the drag-to-view check');
    } else if (!tabFor('home') || !tabFor('work') || !tabFor('notes') || !tabFor('archive')) {
      errs.push('the fixture does not show the expected home/work/notes/archive tabs');
    } else {
      // ---- fill "work" (shrunk to 1x1) so it counts as a full target ---------
      tabFor('work').click();
      await sleep(200);
      const workCell = document.querySelector('#grid .cell[data-col="0"][data-row="0"]');
      if (!workCell || workCell.firstElementChild) {
        errs.push('expected "work" to offer one empty cell to fill for the full-target check');
      } else {
        workCell.dispatchEvent(new MouseEvent('dblclick', { bubbles: true }));
        await sleep(200);
        document.getElementById('modal-name').value = 'Work Filler Tile';
        document.getElementById('modal-text').value = 'Fills the only cell in work.';
        document.getElementById('modal-confirm').click();
        await sleep(300);
      }
      const fillerTile = document.querySelector('#grid .cell[data-col="0"][data-row="0"] .tile');
      if (!fillerTile) {
        errs.push('"work" has no tile after filling its only cell');
      } else {
        const fillerId = fillerTile.dataset.id;
        tabFor('home').click();
        await sleep(200);

        // ---- a full target refuses the whole drop, and says so -----------------
        const homeTileP0 = tileEl('p0');
        if (!homeTileP0) {
          errs.push('fixture tile "p0" is missing from "home" for the full-target check');
        } else {
          window.__SMOKE_ARGS__.length = 0;
          await dragTileTo(homeTileP0, ...centre(tabFor('work')));
          if (!tabFor('work').classList.contains('tab-drop')) {
            errs.push('dragging a tile over a view tab does not highlight it');
          }
          await endDrag(...centre(tabFor('work')));
          const fullCalls = callsFor('batch_prompts').filter(a => a && a.action === 'moveView' && a.viewId === 'work');
          if (!fullCalls.length) errs.push('dropping on a full view never asked the backend to move it there');
          const toastText = (document.getElementById('toast').textContent || '');
          if (!toastText.includes('Work') || !toastText.includes('1')) {
            errs.push('a full target view did not toast which view and how many cells are missing: "' + toastText + '"');
          }
          if (!tileEl('p0')) errs.push('a rejected move removed the tile from its own view anyway');
          tabFor('work').click();
          await sleep(200);
          if (tileEl('p0')) errs.push('a rejected move placed the tile in the full target view');
          if (!tileEl(fillerId)) errs.push('a rejected move disturbed the tile already filling the target');
          tabFor('home').click();
          await sleep(200);
        }
      }

      // ---- Ctrl copies: the source keeps the tile ----------------------------
      const homeTileP1 = tileEl('p1');
      if (!homeTileP1 || !tabFor('notes')) {
        errs.push('missing fixture tile or the notes tab for the copy check');
      } else {
        window.__SMOKE_ARGS__.length = 0;
        await dragTileTo(homeTileP1, ...centre(tabFor('notes')));
        if (!tabFor('notes').classList.contains('tab-drop')) {
          errs.push('dragging a tile over a view tab does not highlight it (copy check)');
        }
        const [nx, ny] = centre(tabFor('notes'));
        ptr('pointermove', nx, ny, window, { ctrlKey: true });
        await sleep(80);
        await endDrag(nx, ny, true); // Ctrl held: copy, not move
        const addCalls = callsFor('batch_prompts').filter(a => a && a.action === 'addView' && a.viewId === 'notes');
        if (!addCalls.some(a => (a.ids || []).includes('p1'))) {
          errs.push('Ctrl-dropping on a view tab did not copy the tile there');
        }
        if (!tileEl('p1')) errs.push('copying a tile removed it from the source view');
        await switchToTab('notes');
        if (!tileEl('p1')) errs.push('the copied tile is missing from the target view');
        tabFor('home').click();
        await sleep(200);
      }

      // ---- the same without Ctrl moves instead of copying --------------------
      const homeTileP2 = tileEl('p2');
      if (!homeTileP2 || !tabFor('archive')) {
        errs.push('missing fixture tile or the archive tab for the move check');
      } else {
        window.__SMOKE_ARGS__.length = 0;
        await dragTileTo(homeTileP2, ...centre(tabFor('archive')));
        const [ax, ay] = centre(tabFor('archive'));
        ptr('pointermove', ax, ay, window);
        await sleep(80);
        await endDrag(ax, ay);
        const moveCalls = callsFor('batch_prompts').filter(a => a && a.action === 'moveView' && a.viewId === 'archive');
        if (!moveCalls.some(a => a.fromViewId === 'home' && (a.ids || []).includes('p2'))) {
          errs.push('dropping on a view tab did not move the tile there');
        }
        if (tileEl('p2')) errs.push('moving a tile left it behind in the source view');
        await switchToTab('archive');
        if (!tileEl('p2')) errs.push('the moved tile is missing from the target view');
        tabFor('home').click();
        await sleep(200);
      }

      // ---- dropping on the view already on screen does nothing, no message ---
      const homeTileP3 = tileEl('p3');
      if (!homeTileP3) {
        errs.push('fixture tile "p3" is missing from "home" for the same-view check');
      } else {
        window.__SMOKE_ARGS__.length = 0;
        await dragTileTo(homeTileP3, ...centre(tabFor('home')));
        await endDrag(...centre(tabFor('home')));
        if (callsFor('batch_prompts').length) {
          errs.push('dropping a tile on its own view\\'s tab called the backend anyway');
        }
        if (!tileEl('p3')) errs.push('dropping a tile on its own view removed it');
      }

      // ---- a multi-select drag moves every selected tile together, not just --
      // ---- the one the drag started on; Ctrl copies the whole selection too --
      selectTile('p5');
      selectTile('p7');
      const homeTileP5 = tileEl('p5');
      if (!homeTileP5 || !tileEl('p7')) {
        errs.push('fixture tiles "p5"/"p7" are missing from "home" for the multi-select move check');
      } else {
        window.__SMOKE_ARGS__.length = 0;
        await dragTileTo(homeTileP5, ...centre(tabFor('notes')));
        const [nx2, ny2] = centre(tabFor('notes'));
        ptr('pointermove', nx2, ny2, window);
        await sleep(80);
        await endDrag(nx2, ny2);
        const moveIds = callsFor('batch_prompts')
          .filter(a => a && a.action === 'moveView' && a.viewId === 'notes')
          .flatMap(a => a.ids || []);
        if (!(moveIds.includes('p5') && moveIds.includes('p7'))) {
          errs.push('dragging one of two selected tiles did not move both of them: ' + JSON.stringify(moveIds));
        }
        if (tileEl('p5') || tileEl('p7')) {
          errs.push('a multi-select move left a selected tile behind in the source view');
        }
        await switchToTab('notes');
        if (!tileEl('p5') || !tileEl('p7')) {
          errs.push('a multi-select move did not place both selected tiles in the target view');
        }
        tabFor('home').click();
        await sleep(200);
      }
      selectTile('p9');
      selectTile('p3');
      const homeTileP9 = tileEl('p9');
      if (!homeTileP9 || !tileEl('p3')) {
        errs.push('fixture tiles "p9"/"p3" are missing from "home" for the multi-select copy check');
      } else {
        window.__SMOKE_ARGS__.length = 0;
        await dragTileTo(homeTileP9, ...centre(tabFor('archive')));
        const [ax2, ay2] = centre(tabFor('archive'));
        ptr('pointermove', ax2, ay2, window, { ctrlKey: true });
        await sleep(80);
        await endDrag(ax2, ay2, true);
        const copyIds = callsFor('batch_prompts')
          .filter(a => a && a.action === 'addView' && a.viewId === 'archive')
          .flatMap(a => a.ids || []);
        if (!(copyIds.includes('p9') && copyIds.includes('p3'))) {
          errs.push('Ctrl-dragging one of two selected tiles did not copy both of them: ' + JSON.stringify(copyIds));
        }
        if (!tileEl('p9') || !tileEl('p3')) {
          errs.push('a multi-select copy removed a selected tile from the source view');
        }
        await switchToTab('archive');
        if (!tileEl('p9') || !tileEl('p3')) {
          errs.push('a multi-select copy did not place both selected tiles in the target view');
        }
        tabFor('home').click();
        await sleep(200);
      }

      // ---- with multiple views on, "Add to view" adds and keeps the old place --
      document.getElementById('library-btn').click();
      await sleep(400);
      document.getElementById('library-select-btn').click();
      await sleep(200);
      const libRow = document.querySelector('#library-list .lib-item[data-id="p3"]');
      if (!libRow) errs.push('p3 has no library row for the "Add to view" check');
      else {
        libRow.click();
        await sleep(100);
        document.getElementById('lib-batch-view').value = 'notes';
        window.__SMOKE_ARGS__.length = 0;
        document.getElementById('lib-batch-addview').click();
        await sleep(400);
        const libActions = callsFor('batch_prompts').map(a => a.action);
        if (libActions.join() !== 'addView') errs.push('"Add to view" with multiple views on did not add: ' + libActions.join());
      }
      document.getElementById('library-select-btn').click();
      await sleep(100);
      document.getElementById('library-close').click();
      await sleep(300);

      // ---- 479: a second view-tab drop attempted while the first is still open
      // must be refused outright -- letting it through is how a tile used to end
      // up placed in the first target AND stripped by the second's stale source.
      window.__SMOKE_ARGS__.length = 0;
      window.__BATCH_PROMPTS_GATE__ = [];
      const raceTileA = tileEl('p0');
      const raceTileB = tileEl('p3');
      if (!raceTileA || !raceTileB || !tabFor('notes') || !tabFor('archive')) {
        errs.push('missing fixture tile or view tab for the overlapping-drop check');
      } else {
        await dragTileTo(raceTileA, ...centre(tabFor('notes')));
        const [rnx, rny] = centre(tabFor('notes'));
        ptr('pointermove', rnx, rny, window);
        await sleep(80);
        await endDrag(rnx, rny);
        if (window.__BATCH_PROMPTS_GATE__.length !== 1) {
          errs.push('the first view-tab drop did not reach the backend as expected');
        }
        // The first call's own answer is still held open on purpose -- a
        // second drop attempted right now is exactly the race 479 closes.
        await dragTileTo(raceTileB, ...centre(tabFor('archive')));
        const [rax, ray] = centre(tabFor('archive'));
        ptr('pointermove', rax, ray, window);
        await sleep(80);
        await endDrag(rax, ray);
        if (window.__BATCH_PROMPTS_GATE__.length !== 1) {
          errs.push('a second view-tab drop reached the backend while the first was still open');
        }
        if (!tileEl('p3')) errs.push('a refused second drop moved the tile out of "home" anyway');
        window.__BATCH_PROMPTS_GATE__[0](); // let the first (only) call's answer land
        await sleep(300);
        if (tileEl('p0')) errs.push('the accepted first drop never moved the tile out of "home"');
        await switchToTab('notes');
        if (!tileEl('p0')) errs.push('the accepted first drop is missing from its target view');
        tabFor('home').click();
        await sleep(200);
        if (tileEl('p0')) errs.push('the moved tile ended up in two views at once');
      }

      // ---- 479: a stale response (dispatched before a later one, but answered
      // after it) must never overwrite what the later one already applied.
      window.__BATCH_PROMPTS_GATE__ = [];
      const staleTileA = tileEl('p9');
      const staleTileB = tileEl('p1');
      if (!staleTileA || !staleTileB || typeof window.__runViewMutation !== 'function') {
        errs.push('missing fixture tile or the exposed view-mutation core for the stale-response check');
      } else {
        const callA = window.__runViewMutation(['p9'], 'archive', 'home', false, window.__nextViewMutationSeq());
        const callB = window.__runViewMutation(['p1'], 'notes', 'home', false, window.__nextViewMutationSeq());
        if (window.__BATCH_PROMPTS_GATE__.length !== 2) {
          errs.push('the stale-response check did not reach the backend twice as expected');
        } else {
          window.__BATCH_PROMPTS_GATE__[1](); // the later call answers first
          await callB;
          if (tileEl('p1')) errs.push('the later view move did not remove the tile from "home"');
          window.__BATCH_PROMPTS_GATE__[0](); // the earlier call answers last -- must be discarded
          await callA;
          if (tileEl('p1')) {
            errs.push('a stale response brought a tile back into "home" after a newer move already removed it');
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


# With "Prompt in multiple views" off (the default), neither Ctrl on a view-tab
# drop nor the library's "Add to view" may leave a prompt in two views.
ONE_VIEW_PROBE = r"""
    await bootReady();
    const tabFor = (id) => document.querySelector('.view-btn[data-view-id="' + id + '"]');
    const tile = document.querySelector('#grid .tile[data-id="p1"]');
    const tab = tabFor('notes');
    const [sx, sy] = centre(tile);
    const [tx, ty] = centre(tab);
    ptr('pointerdown', sx, sy, tile);
    ptr('pointermove', sx + 20, sy + 20, window);
    ptr('pointermove', tx, ty, window, { ctrlKey: true });
    await sleep(100);
    const ghost = document.querySelector('.will-copy');
    if (ghost) errs.push('the drag ghost promises a copy while multiple views are off');
    const hint = tab.title;
    if (/ctrl/i.test(hint)) errs.push('the hint still offers Ctrl to copy: ' + hint);
    window.__SMOKE_ARGS__.length = 0;
    ptr('pointerup', tx, ty, window, { ctrlKey: true });
    await sleep(400);
    const drops = callsFor('batch_prompts').map(a => a.action);
    if (drops.join() !== 'moveView') errs.push('Ctrl drop with multiple views off did not move: ' + drops.join());
    if (document.querySelector('#grid .tile[data-id="p1"]')) errs.push('the moved tile stayed in its old view');

    document.getElementById('library-btn').click();
    await sleep(400);
    document.getElementById('library-select-btn').click();
    await sleep(200);
    document.querySelector('#library-list .lib-item[data-id="p3"]').click();
    await sleep(100);
    document.getElementById('lib-batch-view').value = 'archive';
    window.__SMOKE_ARGS__.length = 0;
    document.getElementById('lib-batch-addview').click();
    await sleep(400);
    const adds = callsFor('batch_prompts');
    if (adds.map(a => a.action).join() !== 'moveView') errs.push('"Add to view" with multiple views off did not move: ' + adds.map(a => a.action).join());
    else if (adds[0].fromViewId) errs.push('"Add to view" must leave the source empty, sent ' + adds[0].fromViewId);
    const views = SETTINGS.views.filter(v => (v.members || []).includes('p3')).map(v => v.id);
    if (views.join() !== 'archive') errs.push('p3 sits in ' + views.join() + ' instead of archive alone');
"""


# 376: the small keyboard badge on a tile whose prompt carries its own hotkey.
# Its own boot, same reasoning as the probes above -- the fixture's p0 already
# carries a hotkey and nothing later in the main sweep needs it still bound.
TILE_HOTKEY_BADGE_PROBE = """
<script>
(async () => {
  const errs = [];
  const sleep = (ms) => new Promise(r => setTimeout(r, ms));
  const beat = setInterval(() => {
    document.documentElement.style.setProperty('--hk-badge-tick', String(Date.now()));
    document.body.getBoundingClientRect();
  }, 40);
  try {
    const cm = document.getElementById('confirm-modal');
    for (let i = 0; i < 80 && cm.classList.contains('hidden'); i++) await sleep(100);
    if (!cm.classList.contains('hidden')) { document.getElementById('confirm-cancel').click(); await sleep(300); }

    const badgeCount = (id) => document.querySelectorAll('.tile[data-id="' + id + '"] .tile-hotkey-badge').length;

    const withHotkey = badgeCount('p0');
    if (withHotkey !== 1) errs.push('376: prompt p0 has a hotkey but shows ' + withHotkey + ' badge(s) instead of 1');
    const withoutHotkey = badgeCount('p1');
    if (withoutHotkey !== 0) errs.push('376: prompt p1 has no hotkey but shows ' + withoutHotkey + ' badge(s)');

    const badge = document.querySelector('.tile[data-id="p0"] .tile-hotkey-badge');
    const title = badge ? (badge.getAttribute('title') || '') : '';
    if (!title || title === 'tileHotkeyBadgeTitle' || !title.includes('9')) {
      errs.push('376: the hotkey badge title reads "' + title + '" instead of the formatted combination');
    }
    if (badge && badge.getAttribute('aria-label') !== title) {
      errs.push('376: the hotkey badge title and aria-label do not match');
    }
    if (badge && (badge.tabIndex >= 0 || badge.tagName === 'BUTTON' || badge.tagName === 'A')) {
      errs.push('376: the hotkey badge is focusable or clickable, it should be pure information');
    }

    // Switching the flag off must remove the badge live, not just after reload.
    document.getElementById('gear').click();
    await sleep(200);
    document.getElementById('expert-open').click();
    await sleep(300);
    let row = null;
    for (const tb of [...document.querySelectorAll('#expert-tabs-bar .expert-tab')]) {
      tb.click();
      await sleep(80);
      row = [...document.querySelectorAll('#expert-flags .switch-field')]
        .find(r => (r.querySelector('span') || {}).textContent === 'Hotkey badge');
      if (row) break;
    }
    const cb = row && row.querySelector('input.switch');
    if (!cb) {
      errs.push('376: no expert-menu switch found for the hotkey badge');
    } else {
      if (!cb.checked) errs.push('376: the hotkey badge flag does not ship on');
      cb.checked = false;
      cb.dispatchEvent(new Event('change'));
      await sleep(300);
      const left = badgeCount('p0');
      if (left !== 0) errs.push('376: switching the flag off left ' + left + ' badge(s) on the tile');
    }
  } catch (e) { errs.push('376 probe: ' + e.message); }
  clearInterval(beat);
  const pre = document.createElement('pre');
  pre.id = 'SMOKE';
  pre.textContent = JSON.stringify(errs);
  document.body.appendChild(pre);
})();
</script>
"""


# 459: demo mode -- window.__DEMO_TEST__ models booting straight into an
# already-active demo session (what a start with the demo argument
# looks like from the window's side; the swap itself and the sample library's
# own content are Rust-side and covered there). Its own boot, same reasoning
# as the probes above.
DEMO_PROBE = """
<script>
(async () => {
  const errs = [];
  const sleep = (ms) => new Promise(r => setTimeout(r, ms));
  try {
    const cm = document.getElementById('confirm-modal');
    for (let i = 0; i < 80 && cm.classList.contains('hidden'); i++) await sleep(100);
    if (!cm.classList.contains('hidden')) { document.getElementById('confirm-cancel').click(); await sleep(300); }

    const banner = document.getElementById('demo-mode-banner');
    if (!banner || getComputedStyle(banner).display === 'none') {
      errs.push('459: the demo-mode marker is not visible while demo mode is on');
    } else if (!banner.textContent.trim()) {
      errs.push('459: the demo-mode marker has no text');
    }

    // There is no switch for it anywhere in the expert menu: the start argument is the only way
    // in and out, so nothing here may call a switching command either.
    window.__SMOKE_CALLS__ = [];
    document.getElementById('gear').click();
    await sleep(200);
    document.getElementById('expert-open').click();
    await sleep(300);
    for (const tb of [...document.querySelectorAll('#expert-tabs-bar .expert-tab')]) {
      tb.click();
      await sleep(80);
      const row = [...document.querySelectorAll('#expert-flags .switch-field')]
        .find((r) => (r.querySelector('span') || {}).textContent === 'Demo mode');
      if (row) errs.push('459: the expert menu still offers a demo mode switch');
    }
    if (window.__SMOKE_CALLS__.some((c) => /demo_mode/.test(c))) {
      errs.push('459: the window called a demo switching command');
    }
  } catch (e) { errs.push('459 probe: ' + e.message); }
  const pre = document.createElement('pre');
  pre.id = 'SMOKE';
  pre.textContent = JSON.stringify(errs);
  document.body.appendChild(pre);
})();
</script>
"""


# 375: pill folders and grid folders are two separate mechanisms, but the
# "take it apart" menu entry must read and look the same in both. Its own
# boot, same reasoning as SEAL_PROBE above: the fixture already carries one
# grid folder by default, and nothing later in the main sweep needs it
# left standing.
FOLDER_WORDING_PROBE = """
<script>
(async () => {
  const errs = [];
  // Declared here, not inside the try below, so the final report line can
  // still read gridDissolve even if the try block threw partway through.
  let gridDissolve = null;
  const sleep = (ms) => new Promise(r => setTimeout(r, ms));
  const beat = setInterval(() => {
    document.documentElement.style.setProperty('--wording-tick', String(Date.now()));
    document.body.getBoundingClientRect();
  }, 40);
  try {
    const cm = document.getElementById('confirm-modal');
    for (let i = 0; i < 80 && cm.classList.contains('hidden'); i++) await sleep(100);
    if (!cm.classList.contains('hidden')) { document.getElementById('confirm-cancel').click(); await sleep(300); }

    const readDissolve = (menu) => {
      const btn = menu ? menu.querySelector('button.danger') : null;
      const icon = btn ? btn.querySelector('.menu-icon') : null;
      return btn ? { label: btn.textContent.trim(), icon: icon ? icon.innerHTML : null } : null;
    };

    const fTile = document.querySelector('.tile.folder-tile');
    if (!fTile) {
      errs.push('375: no grid folder in the fixture to compare');
    } else {
      fTile.dispatchEvent(new MouseEvent('contextmenu', { bubbles: true, cancelable: true }));
      await sleep(150);
      gridDissolve = readDissolve(document.querySelector('.tab-menu:not(.hidden)'));
      document.body.dispatchEvent(new PointerEvent('pointerdown', { bubbles: true, button: 0 }));
      await sleep(120);
      if (!gridDissolve) errs.push('375: the grid folder context menu has no ungroup option');
    }
  } catch (e) { errs.push('375 probe: ' + e.message); }
  clearInterval(beat);
  const pre = document.createElement('pre');
  pre.id = 'SMOKE';
  // gridDissolve travels out too -- 483 uses it as the pill folder's own
  // expectation, since the pill boots as a separate page and cannot read this
  // window's DOM directly.
  pre.textContent = JSON.stringify({ errs, gridDissolve });
  document.body.appendChild(pre);
})();
</script>
"""


# 483: the pill folder window's own "ungroup" entry, checked against the grid
# folder's reading that FOLDER_WORDING_PROBE captured above -- 375 asked for one
# language and one icon across all three folder kinds, but the wording probe
# above never looked at this window, so it could drift without any test
# noticing.
PILL_WORDING_PROBE = """
<script>
(async () => {
  const errs = [];
  const sleep = (ms) => new Promise(r => setTimeout(r, ms));
  const beat = setInterval(() => {
    document.documentElement.style.setProperty('--pill-wording-tick', String(Date.now()));
    document.body.getBoundingClientRect();
  }, 40);
  const until = async (fn) => { for (let i = 0; i < 80 && !fn(); i++) await sleep(100); return fn(); };
  try {
    const ready = await until(() => document.getElementById('fname').textContent !== '');
    if (!ready) errs.push('the folder window never rendered its state');
    // The label/icon are filled in by the window's own async translation load
    // (applyTexts), separate from the state fetch fname above waits on -- wait
    // for that to land before opening the menu, or the button reads empty.
    const textsReady = await until(() => !!document.getElementById('menu-dissolve').querySelector('.menu-label'));
    if (!textsReady) errs.push('the folder window never applied its own translations');
    document.getElementById('icon').dispatchEvent(
      new MouseEvent('contextmenu', { bubbles: true, cancelable: true })
    );
    await sleep(150);
    const btn = document.getElementById('menu-dissolve');
    const icon = btn ? btn.querySelector('.menu-icon') : null;
    const label = btn ? btn.querySelector('.menu-label') : null;
    if (!btn || !label || label.textContent.trim() === '') {
      errs.push('the pill folder has no ungroup entry in its context menu');
    }
    const pillDissolve = btn ? { label: label ? label.textContent.trim() : '', icon: icon ? icon.innerHTML : null } : null;
    const pre = document.createElement('pre');
    pre.id = 'SMOKE';
    pre.textContent = JSON.stringify({ errs, pillDissolve });
    document.body.appendChild(pre);
  } catch (e) {
    errs.push('483 pill wording probe: ' + e.message);
    const pre = document.createElement('pre');
    pre.id = 'SMOKE';
    pre.textContent = JSON.stringify({ errs, pillDissolve: null });
    document.body.appendChild(pre);
  }
  clearInterval(beat);
})();
</script>
"""


# Folder window, drag-out on: a modifier-click that never moves is a plain copy,
# the same rule the pill states. No OS drag starts, so the click must not vanish.
FOLDER_DRAGOUT_PROBE = """
<script>
(async () => {
  const errs = [];
  const sleep = (ms) => new Promise(r => setTimeout(r, ms));
  const calls = () => (window.__SMOKE_CALLS__ = window.__SMOKE_CALLS__ || []);
  const until = async (fn) => { for (let i = 0; i < 80 && !fn(); i++) await sleep(100); return fn(); };
  try {
    await until(() => document.getElementById('fname').textContent !== '');
    const invoke = window.__TAURI__.core.invoke;
    await invoke('set_ui_flag', { key: 'autoPaste', enabled: false });
    await invoke('set_ui_flag', { key: 'dragOut', enabled: true });
    window.__FIRE__('settings-changed');
    await sleep(100);
    document.getElementById('icon').dispatchEvent(new MouseEvent('mousedown', { bubbles: true, button: 0 }));
    window.dispatchEvent(new MouseEvent('mouseup', { bubbles: true, button: 0 }));
    const pop = document.getElementById('pop');
    await until(() => !pop.classList.contains('hidden'));
    const tile = document.querySelector('#grid .folder-member');
    if (!tile) {
      errs.push('the open folder rendered no members');
    } else {
      calls().length = 0;
      tile.dispatchEvent(new MouseEvent('mousedown', { bubbles: true, button: 0, buttons: 1, altKey: true }));
      window.dispatchEvent(new MouseEvent('mouseup', { bubbles: true, button: 0, buttons: 0 }));
      await until(() => calls().includes('copy_prompt'));
      if (!calls().includes('copy_prompt')) errs.push('a modifier-click without movement did not copy the member');
    }
  } catch (e) { errs.push('probe: ' + e.message); }
  errs.push(...(window.__SMOKE_ERRORS__ || []));
  const pre = document.createElement('pre');
  pre.id = 'SMOKE';
  pre.textContent = JSON.stringify(errs);
  document.body.appendChild(pre);
})();
</script>
"""


# Pill window: closing the menu (Escape) while a size button's set_float_scale is
# still in flight must not leave an uncaught error behind. The probe wraps invoke
# before the window script captures it, so it can hold that one call back.
FLOAT_SCALE_RACE_PROBE = """
<script>
(() => {
  const real = window.__TAURI__.core.invoke;
  window.__SCALE_GATE__ = [];
  window.__TAURI__.core.invoke = async (cmd, args) => {
    const out = await real(cmd, args);
    if (cmd === 'set_float_scale' && window.__HOLD_SCALE__) {
      await new Promise((resolve) => window.__SCALE_GATE__.push(resolve));
    }
    return out;
  };
})();
(async () => {
  const errs = [];
  const sleep = (ms) => new Promise(r => setTimeout(r, ms));
  const calls = () => (window.__SMOKE_CALLS__ = window.__SMOKE_CALLS__ || []);
  const until = async (fn) => { for (let i = 0; i < 80 && !fn(); i++) await sleep(50); return fn(); };
  try {
    await until(() => calls().includes('resize_float_pill'));
    window.dispatchEvent(new MouseEvent('contextmenu', { bubbles: true, cancelable: true }));
    const menu = document.getElementById('menu');
    await until(() => !menu.classList.contains('hidden'));
    if (menu.classList.contains('hidden')) errs.push('the pill menu did not open');
    window.__HOLD_SCALE__ = true;
    document.querySelector('#menu [data-scale="2"]').click();
    await until(() => window.__SCALE_GATE__.length > 0);
    if (!window.__SCALE_GATE__.length) errs.push('the size button never called set_float_scale');
    window.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true }));
    await sleep(100);
    window.__HOLD_SCALE__ = false;
    window.__SCALE_GATE__.forEach((resolve) => resolve());
    await sleep(200);
  } catch (e) { errs.push('probe: ' + e.message); }
  errs.push(...(window.__SMOKE_ERRORS__ || []));
  const pre = document.createElement('pre');
  pre.id = 'SMOKE';
  pre.textContent = JSON.stringify(errs);
  document.body.appendChild(pre);
})();
</script>
"""


# 411: the parked marker on a pill/folder whose saved screen is gone. Its own
# boot (window.__FLOAT_PARKED__ = true), same reasoning as the store-sealing
# and drag-view fixtures above: is_float_parked is only ever asked once at
# boot, a state the main sweep's default fixture never sets up.
PARKED_BADGE_PROBE = """
<script>
(async () => {
  const errs = [];
  const sleep = (ms) => new Promise(r => setTimeout(r, ms));
  const until = async (fn) => { for (let i = 0; i < 80 && !fn(); i++) await sleep(50); return fn(); };
  try {
    // Not the badge's title: like every other pill/folder label, it waits on
    // the lazily imported translations, which never resolve under this
    // harness's virtual clock (see FLOAT_PROBE above) -- visibility alone,
    // set straight from the boot-time is_float_parked call, is what this checks.
    const badge = document.getElementById('parked-badge');
    await until(() => !badge.classList.contains('hidden'));
    if (badge.classList.contains('hidden')) {
      errs.push('411: the parked marker never appeared on a button whose screen is gone');
    }
  } catch (e) { errs.push('411 probe: ' + e.message); }
  const pre = document.createElement('pre');
  pre.id = 'SMOKE';
  pre.textContent = JSON.stringify(errs);
  document.body.appendChild(pre);
})();
</script>
"""


# 411: the float-recall expert action reaches the backend. Its own boot (a
# plain index.html start is enough; the action does not depend on any pill or
# folder actually being parked, only on the floating feature being on, which
# ships on by default). expert-open's click handler only attaches once init()'s
# async settings fetch resolves; a fixed short wait can lose that race under
# load, so the open is retried instead of assumed.
FLOAT_RECALL_PROBE = """
<script>
(async () => {
  const errs = [];
  const sleep = (ms) => new Promise(r => setTimeout(r, ms));
  const calls = () => (window.__SMOKE_CALLS__ = window.__SMOKE_CALLS__ || []);
  try {
    document.getElementById('settings').classList.remove('hidden');
    await sleep(50);
    const findBtn = () => document.querySelector('.expert-action[data-action="float-recall"]');
    let opened = false;
    for (let i = 0; i < 40 && !opened; i++) {
      document.getElementById('expert-open').click();
      await sleep(100);
      opened = !document.getElementById('settings-expert').classList.contains('hidden');
    }
    if (!opened) errs.push('411: the expert menu never opened');
    let btn = findBtn();
    for (const tb of [...document.querySelectorAll('#expert-tabs-bar .expert-tab')]) {
      if (btn) break;
      tb.click();
      await sleep(150);
      btn = findBtn();
    }
    if (!btn) {
      errs.push('411: float-recall expert action not found in any tab');
    } else {
      calls().length = 0;
      btn.click();
      await sleep(150);
      if (!calls().includes('float_recall')) errs.push('411: clicking the recall action never called float_recall');
    }
  } catch (e) { errs.push('411 probe: ' + e.message); }
  const pre = document.createElement('pre');
  pre.id = 'SMOKE';
  pre.textContent = JSON.stringify(errs);
  document.body.appendChild(pre);
})();
</script>
"""


CAP_NEEDS_ADMIN_PROBE = """
<script>
(async () => {
  const errs = [];
  const sleep = (ms) => new Promise(r => setTimeout(r, ms));
  const beat = setInterval(() => {
    document.documentElement.style.setProperty('--cap-admin-tick', String(Date.now()));
    document.body.getBoundingClientRect();
  }, 40);
  try {
    const cm = document.getElementById('confirm-modal');
    for (let i = 0; i < 80 && cm.classList.contains('hidden'); i++) await sleep(100);
    if (!cm.classList.contains('hidden')) { document.getElementById('confirm-cancel').click(); await sleep(300); }

    // A machine that refuses even the read-only listing shows the elevate
    // button first -- clicking it is what actually attempts the UAC prompt,
    // where the two distinct outcomes (378) diverge.
    window.__OCR_CAPS_ELEV__ = true;

    document.getElementById('gear').click();
    await sleep(200);
    document.getElementById('expert-open').click();
    await sleep(300);
    let openBtn = null;
    for (const tb of [...document.querySelectorAll('#expert-tabs-bar .expert-tab')]) {
      tb.click();
      await sleep(80);
      openBtn = document.querySelector('.expert-action[data-action="ocr-langs-open"]');
      if (openBtn) break;
    }
    if (!openBtn) {
      errs.push('378: OCR "manage languages" action not found in the expert menu');
    } else {
      const runScenario = async (errorCode, expectRetry) => {
        window.__OCR_ELEV_ERROR__ = errorCode;
        openBtn.click();
        await sleep(150);
        const modal = document.getElementById('ocr-langs-modal');
        if (!modal || modal.classList.contains('hidden')) {
          errs.push('378 (' + errorCode + '): OCR langs modal did not open');
          return;
        }
        const elevBtn = document.querySelector('#ocr-langs-body .ghost-btn');
        if (!elevBtn) {
          errs.push('378 (' + errorCode + '): no elevate button on the initial "needs elevation" notice');
        } else {
          elevBtn.click();
          await sleep(100);
          const okBtn = document.getElementById('confirm-ok');
          if (!okBtn || okBtn.offsetParent === null) {
            errs.push('378 (' + errorCode + '): elevation button did not explain itself first');
          } else {
            okBtn.click();
            await sleep(200);
            const hint = document.querySelector('#ocr-langs-body .hint');
            if (!hint || !hint.textContent.trim()) {
              errs.push('378 (' + errorCode + '): no message shown after the elevation attempt failed');
            } else {
              const wantsText = expectRetry
                ? 'An administrator has to allow this. Ask someone with administrator rights to run the installation, then try again.'
                : 'Language pack installation is blocked on this computer.';
              if (!hint.textContent.includes(wantsText)) {
                errs.push('482 (' + errorCode + '): message does not match the decided wording, got: ' + hint.textContent);
              }
            }
            const retryBtn = document.querySelector('#ocr-langs-body .ghost-btn');
            if (expectRetry && !retryBtn) {
              errs.push('378 (' + errorCode + '): retry button missing for a transient failure');
            }
            if (!expectRetry && retryBtn) {
              errs.push('378 (' + errorCode + '): retry button shown even though this account can never elevate');
            }
          }
        }
        document.getElementById('ocr-langs-close-x').click();
        await sleep(100);
      };

      // The refused case: this account can never elevate -- no retry button.
      await runScenario('ocr-elevate-no-rights', false);
      // The transient case: a real declined/failed attempt -- retry stays.
      await runScenario('ocr-elevate-cancelled', true);
    }
    window.__OCR_CAPS_ELEV__ = false;
    window.__OCR_ELEV_ERROR__ = null;
  } catch (e) { errs.push('378 probe: ' + e.message); }
  clearInterval(beat);
  const pre = document.createElement('pre');
  pre.id = 'SMOKE';
  pre.textContent = JSON.stringify(errs);
  document.body.appendChild(pre);
})();
</script>
"""
