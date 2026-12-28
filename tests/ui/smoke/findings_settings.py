"""Findings suite: statistics, settings, hotkey fields, the help dialog, folder tiles and the tile menu."""
from .arprobe import make_ar_probe


def run(browser, tmp):
    failed = 0
    ar_probe = make_ar_probe(browser, tmp)

    failed += ar_probe('bm654', 'usage statistics: a fresh install shows the off hint and a jump button, no switch and no counts; the button opens the expert menu on the statistics switch', 'index', '1000x780', r"""<script>window.__SEED_SETTINGS__ = { ui_flags: { usageStats: undefined } };</script>
""", r"""
    await bootReady();
    document.getElementById('gear').click();
    await sleep(200);
    document.getElementById('settings-stats-btn').click();
    await sleep(600);
    const panel = document.getElementById('stats-panel');
    if (panel.querySelector('.switch')) errs.push('654: the statistics panel still holds a switch');
    if (panel.querySelector('.stat-cards')) errs.push('654: statistics cards show while statistics are off');
    if (!panel.querySelector('.hint')) errs.push('654: the off hint is missing');
    const exportBtn = document.getElementById('stats-export-btn');
    if (exportBtn) errs.push('654: the export row shows while statistics are off');
    const go = document.getElementById('stats-off-open');
    if (!go) errs.push('654: the jump button is missing');
    else {
      go.click();
      await sleep(500);
      if (!visible(document.getElementById('settings-expert'))) errs.push('654: the expert menu did not open');
      if (visible(document.getElementById('settings-stats'))) errs.push('654: the statistics page stayed open');
      const row = document.querySelector('#settings-expert [data-setting-row="usageStats"]');
      if (!row) errs.push('654: the usageStats row is not in the expert menu');
      else {
        if (!row.classList.contains('settings-search-hit')) errs.push('654: the usageStats row is not highlighted');
        window.__SMOKE_ARGS__ = [];
        row.querySelector('input.switch').click();
        await sleep(400);
        const calls = (window.__SMOKE_ARGS__ || []).filter(([cmd, a]) => cmd === 'set_ui_flag' && a && a.key === 'usageStats');
        if (!calls.length || calls[calls.length - 1][1].enabled !== true) errs.push('654: switching statistics on did not store usageStats true');
      }
    }
""")
    failed += ar_probe('bm908', 'hotkey fields: a small X inside the field removes the shortcut, no Clear button', 'index', '880x600', '', r"""
    // 908: the X shows while a shortcut is set and removes only the shortcut.
    await bootReady();
    document.getElementById('gear').click();
    await sleep(300);
    if (document.querySelector('#settings-main .hotkey-row')) errs.push('908: Settings still holds a hotkey input');
    document.getElementById('hotkey-list-btn').click();
    await sleep(250);
    const hk = document.querySelector('.hotkeys-row-global').closest('.hotkeys-row').querySelector('.modal-input');
    const x = hk.parentElement.querySelector('.clear-btn');
    if (!x || !hk.parentElement.classList.contains('hotkey-clear-wrap') || x.parentElement !== hk.parentElement) {
      errs.push('908: the global hotkey X is not inside the field wrapper');
    } else {
      if (!hk.value) errs.push('908: fixture: the global hotkey field is empty');
      x.style.transition = 'none'; // headless frames stall, a running fade would read as a half value
      if (Number(getComputedStyle(x).opacity) <= 0) errs.push('908: the X is invisible while a shortcut is set');
      if (x.textContent.trim()) errs.push('908: the X carries text instead of an icon');
      window.__SMOKE_ARGS__ = [];
      x.click();
      await sleep(400);
      const call = callsFor('set_hotkey').pop();
      if (!call || call.slot !== 'app' || call.combo !== '') errs.push('908: clicking the X did not store an empty hotkey');
      if (hk.value) errs.push('908: the field still holds a shortcut after the X');
      if (Number(getComputedStyle(x).opacity) !== 0) errs.push('908: the X stays visible after the shortcut is gone');
    }
    const mx = document.getElementById('modal-hotkey-clear');
    const mi = document.getElementById('modal-hotkey-input');
    if (!mx || mx.parentElement !== mi.parentElement || !mi.parentElement.classList.contains('hotkey-clear-wrap')) {
      errs.push('908: the editor hotkey X is not inside the field wrapper');
    } else {
      mx.style.transition = 'none';
      mi.value = '';
      if (Number(getComputedStyle(mx).opacity) !== 0) errs.push('908: the editor X shows on an empty field');
      mi.value = 'Ctrl + 9';
      if (Number(getComputedStyle(mx).opacity) <= 0) errs.push('908: the editor X is hidden while a shortcut is set');
    }
    if (document.querySelector('.hotkey-row button.ghost-btn[id$="-clear"]')) errs.push('908: a text Clear button is still in the markup');
""")
    failed += ar_probe('bm909', 'settings: switches in two columns (one below 440px), screenshot saving gone from Settings', 'index', '880x600', '', r"""
    // 909: two switch columns (one when the dialog is narrower than 440px); the screenshot switch lives in the expert menu now.
    await bootReady();
    document.getElementById('gear').click();
    await sleep(300);
    const grids = [...document.querySelectorAll('#settings-main .switch-grid')];
    if (!grids.length) errs.push('909: fixture: no switch grid in the settings');
    for (const g of grids) {
      const tracks = getComputedStyle(g).gridTemplateColumns.split(' ').filter(Boolean).length;
      const want = document.querySelector('#settings .modal').clientWidth < 440 ? 1 : 2;
      if (tracks !== want) errs.push('909: a switch grid has ' + tracks + ' columns, expected ' + want);
    }
    if (document.getElementById('opt-screenshot-folder') || document.getElementById('settings-sec-capture')) errs.push('909: the screenshot switch is still on the Settings page');
""")
    failed += ar_probe('bm909b', 'expert menu: the Screenshot group holds the save-to-folder switch and it stores screenshotSave', 'index', '880x600', '', r"""
    // The switch moved here from Settings; toggling it must still write the same stored setting.
    await bootReady();
    document.getElementById('gear').click();
    await sleep(250);
    document.getElementById('expert-open').click();
    await sleep(300);
    let row = null;
    for (const tb of [...document.querySelectorAll('#expert-tabs-bar .expert-tab')]) {
      tb.click(); await sleep(80);
      row = document.querySelector('#settings-expert [data-setting-row="screenshotSave"]');
      if (row && row.getBoundingClientRect().height) break;
      row = null;
    }
    if (!row) errs.push('909b: the screenshotSave switch is not in the expert menu');
    else {
      const grp = row.closest('.expert-group');
      const title = grp && grp.querySelector('.expert-group-title-btn, .expert-group-title');
      if (!title || !title.textContent.trim().startsWith('Screenshot')) errs.push('909b: the switch is not in the Screenshot group: ' + (title ? title.textContent.trim() : 'no group'));
      const box = row.querySelector('input.switch');
      const before = box.checked;
      window.__SMOKE_ARGS__ = [];
      box.click();
      await sleep(400);
      const calls = (window.__SMOKE_ARGS__ || []).filter(([cmd, a]) => cmd === 'set_ui_flag' && a && a.key === 'screenshotSave');
      if (!calls.length || calls[calls.length - 1][1].enabled !== !before) errs.push('909b: toggling the switch did not store screenshotSave ' + (!before));
    }
""")
    failed += ar_probe('bm910', 'settings: one Import button opens a menu with a file and a folder entry', 'index', '880x600', '', r"""
    // 910: the Import button opens a small menu instead of two buttons.
    await bootReady();
    document.getElementById('gear').click();
    await sleep(300);
    const ib = document.getElementById('import-btn');
    const pop = document.getElementById('import-menu-pop');
    if (document.getElementById('import-folder-btn').closest('#import-menu-pop') !== pop) errs.push('910: the folder entry is not in the menu');
    ib.click();
    await sleep(200);
    if (pop.classList.contains('hidden')) errs.push('910: the Import button did not open its menu');
    if (pop.querySelectorAll('[role=menuitem]').length !== 2) errs.push('910: the import menu does not hold 2 entries');
    if (ib.getAttribute('aria-expanded') !== 'true') errs.push('910: the Import button does not report the open menu');
    document.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true }));
    await sleep(150);
    if (!pop.classList.contains('hidden')) errs.push('910: Escape did not close the import menu');
    if (document.getElementById('settings').classList.contains('hidden')) errs.push('910: Escape closed the settings along with the menu');
    ib.click();
    await sleep(200);
    window.__SMOKE_ARGS__ = [];
    document.getElementById('import-file-btn').click();
    await sleep(300);
    if (!callsFor('preview_import').length) errs.push('910: From file did not start the import preview');
    if (!pop.classList.contains('hidden')) errs.push('910: choosing an entry left the menu open');
""")
    failed += ar_probe('bm912', 'settings: About and the expert menu button share the last System row', 'index', '880x600', '', r"""
    // The System section ends with About (left) and the primary Expert menu button (right),
    // two equal halves across the section.
    await bootReady();
    document.getElementById('gear').click();
    await sleep(300);
    const eo = document.getElementById('expert-open');
    const ab = document.getElementById('about-btn');
    const r = eo.getBoundingClientRect(), ra = ab.getBoundingClientRect();
    if (!(r.width > 0)) errs.push('912: the expert menu button is not visible');
    const fw = document.getElementById('updates-field').getBoundingClientRect();
    if (Math.abs(r.width - ra.width) > 1.5) errs.push('912: About is ' + Math.round(ra.width) + 'px, Expert menu ' + Math.round(r.width) + 'px');
    if (Math.abs(ra.left - fw.left) > 1.5 || Math.abs(r.right - fw.right) > 1.5) errs.push('912: the About/Expert row does not span the System section');
    if (!eo.classList.contains('ghost-btn') || eo.classList.contains('primary-btn')) errs.push('912: the expert menu button is not neutral-styled');
    if (eo !== eo.parentElement.lastElementChild || ab !== eo.parentElement.firstElementChild) errs.push('912: the last System row is not About then Expert menu');
    if (eo.scrollWidth > eo.clientWidth + 1) errs.push('912: the expert menu label is cut');
""")
    failed += ar_probe('bm914', 'settings: the last theme entry opens the editor, keeps the theme and stores nothing', 'index', '880x600', '', r"""
    // 914: "Custom theme..." at the end of the theme list opens the editor.
    await bootReady();
    document.getElementById('gear').click();
    await sleep(300);
    const sel = document.getElementById('theme-select');
    if (document.querySelector('.theme-field button')) errs.push('914: a button is still beside the theme select');
    const last = sel.options[sel.options.length - 1];
    if (!last || last.value !== '__theme-editor') errs.push('914: the last theme option is not the editor entry');
    if (!last.textContent.trim()) errs.push('914: the editor entry has no text');
    const before = sel.value;
    window.__SMOKE_ARGS__ = [];
    sel.value = '__theme-editor';
    sel.dispatchEvent(new Event('change', { bubbles: true }));
    await sleep(400);
    if (document.getElementById('theme-modal').classList.contains('hidden')) errs.push('914: picking the entry did not open the theme editor');
    if (sel.value !== before) errs.push('914: the theme select shows "' + sel.value + '" after the entry, expected "' + before + '"');
    if (callsFor('set_theme').length) errs.push('914: picking the entry stored a theme');
""")
    failed += ar_probe('bm914b', 'settings: with custom themes off the theme list has no editor entry', 'index', '880x600', r"""<script>window.__SEED_SETTINGS__ = { ui_flags: { customThemes: false } };</script>
""", r"""
    await bootReady();
    document.getElementById('gear').click();
    await sleep(300);
    const sel = document.getElementById('theme-select');
    if ([...sel.options].some((o) => o.value === '__theme-editor')) errs.push('914: the editor entry shows although custom themes are off');
""")
    failed += ar_probe('bm916', 'icon size: gone from the settings page and from the expert menu', 'index', '880x600', '', r"""
    // 916: there is one size control, the interface size on the settings page.
    await bootReady();
    document.getElementById('gear').click();
    await sleep(300);
    if ([...document.querySelectorAll('#settings-main select')].some((sl) => sl.id.startsWith('icon-'))) errs.push('916: an icon size select is still on the settings page');
    document.getElementById('expert-open').click();
    await sleep(300);
    for (const tb of document.querySelectorAll('#expert-tabs-bar .expert-tab')) {
      tb.click();
      await sleep(120);
      if (document.querySelector('#expert-flags [data-setting-row="iconScale"]')) errs.push('916: the icon size row is still in the expert menu');
    }
    if (document.documentElement.style.getPropertyValue('--icon-zoom')) errs.push('916: --icon-zoom is still set');
""")
    # The statistics panel keeps its blocks apart: the switch row, the export row and the cards.
    stats_gap_body = r"""
    await bootReady();
    document.getElementById('gear').click();
    await sleep(200);
    document.getElementById('settings-stats-btn').click();
    await sleep(600);
    const exp = document.querySelector('#stats-panel .stats-export-row');
    const cards = document.querySelector('#stats-panel .stat-cards');
    if (!exp || !cards) errs.push('823: a block of the statistics panel is missing (fixture)');
    else {
      const g2 = cards.getBoundingClientRect().top - exp.getBoundingClientRect().bottom;
      if (g2 < 10) errs.push('823: the export row and the cards are ' + g2 + ' px apart');
    }
"""
    for size_823 in ('880x600', '680x460'):
        failed += ar_probe('bs823-' + size_823, '823: statistics panel blocks keep a gap at ' + size_823, 'index', size_823, '<script>window.__SEED_SETTINGS__ = { ui_flags: { usageStats: true } };</script>\n', stats_gap_body)
    # The help dialog's close button sits at the same inset as the settings dialog's.
    help_close_body = r"""
    await bootReady();
    const inset = (id, close) => {
      const m = document.querySelector('#' + id + ' .modal').getBoundingClientRect();
      return Math.round(m.right - document.getElementById(close).getBoundingClientRect().right);
    };
    document.getElementById('gear').click();
    await sleep(300);
    const setIn = inset('settings', 'settings-close');
    document.getElementById('help-open').click();
    await sleep(400);
    const helpIn = inset('help', 'help-close');
    if (Math.abs(setIn - helpIn) > 1) errs.push('824: the help close button sits ' + helpIn + ' px from the dialog edge, the settings one ' + setIn);
"""
    for size_824 in ('880x600', '680x460'):
        failed += ar_probe('bh824-' + size_824, '824: help close button inset matches settings at ' + size_824, 'index', size_824, '', help_close_body)
    # The folder tile shows its members as a grid of mini cards plus a count badge.
    failed += ar_probe('bf250', '250: the folder tile shows mini cards per member and a count badge', 'index', '880x600', '', r"""
    await bootReady();
    const gf = await import('./gridFolders.js');
    const real = document.querySelector('#grid .folder-tile');
    if (!real) errs.push('250: no folder tile on the grid (fixture)');
    else {
      const mini = real.querySelector('.folder-mini');
      const title = real.querySelector('.folder-title');
      const cs = getComputedStyle(real);
      const tr = real.getBoundingClientRect();
      const top = tr.top + parseFloat(cs.borderTopWidth) + parseFloat(cs.paddingTop);
      const mr = mini.getBoundingClientRect();
      const room = title.getBoundingClientRect().top - top;
      if (mr.height / room < 0.75) errs.push('250: the preview fills only ' + Math.round(mr.height / room * 100) + ' percent of the room above the caption');
      if (real.querySelector('.folder-count-badge').textContent !== '5') errs.push('250: five members should show the count 5');
      if (real.querySelectorAll('.folder-card').length !== 5) errs.push('250: five members should show five mini cards');
    }
    const build = (n, w, h) => {
      const box = document.createElement('div');
      box.style.cssText = 'position:fixed;left:0;top:0;z-index:99999;width:' + w + 'px;height:' + h + 'px';
      const ids = Array.from({ length: 12 }, (_, i) => 'p' + i).slice(0, n);
      const tile = gf.buildFolderTile({ id: 'tfx', name: 'X', color: '', view_id: 'home', cell: [0, 0], members: ids });
      box.appendChild(tile);
      document.body.appendChild(box);
      const mini = tile.querySelector('.folder-mini');
      const cards = [...tile.querySelectorAll('.folder-card')];
      const cr = (e) => e.getBoundingClientRect();
      const nameShown = (c) => { const e = c.querySelector('.folder-card-name'); return !!e && getComputedStyle(e).display !== 'none'; };
      const res = {
        badge: tile.querySelector('.folder-count-badge').textContent,
        badgeH: cr(tile.querySelector('.folder-count-badge')).height,
        cards: cards.length,
        side: tile.querySelector('.folder-cards').dataset.side,
        last: cards.length ? cards[cards.length - 1].textContent : '',
        legacy: tile.querySelectorAll('.folder-dot, .folder-dots, .folder-count').length,
        label: mini.getAttribute('aria-label'),
        cardW: cards.length ? cr(cards[0]).width : 0,
        cardH: cards.length ? cr(cards[0]).height : 0,
        named: cards.filter((c) => !c.classList.contains('folder-card-more') && nameShown(c)).length,
        fs: cards.length ? parseFloat(getComputedStyle(cards[0].querySelector('.folder-card-name') || cards[0]).fontSize) : 0,
        inside: cr(mini).bottom <= cr(tile.querySelector('.folder-title')).top + 1 && cr(mini).top >= cr(tile).top - 1,
        cardsInside: cards.every((c) => cr(c).left >= cr(mini).left - 1 && cr(c).right <= cr(mini).right + 1 && cr(c).bottom <= cr(mini).bottom + 1),
        badgeInTile: cr(tile.querySelector('.folder-count-badge')).right <= cr(tile).right + 1 && cr(tile.querySelector('.folder-count-badge')).top >= cr(tile).top - 1,
      };
      box.remove();
      return res;
    };
    for (const n of [2, 3, 4, 5, 9, 12]) {
      for (const [w, h] of [[207, 148], [260, 150], [120, 86]]) {
        const r = build(n, w, h);
        const want = n > 9 ? 9 : n;
        if (r.cards !== want) errs.push('250: ' + n + ' members show ' + r.cards + ' mini cards at ' + w + 'x' + h + ', want ' + want);
        if (r.side !== (n <= 4 ? '2' : '3')) errs.push('250: ' + n + ' members use a ' + r.side + ' column grid');
        if (n > 9 && r.last !== '+' + (n - 8)) errs.push('250: the last cell of ' + n + ' members reads ' + r.last + ', want +' + (n - 8));
        if (r.badge !== String(n)) errs.push('250: ' + n + ' members show the badge ' + r.badge);
        if (r.badgeH < 16 || r.badgeH > 21.5) errs.push('250: the count badge is ' + r.badgeH + ' px tall, want 16 to 21 (the favorite badge size)');
        if (r.legacy) errs.push('250: the old count/dots markup is still drawn');
        if (!r.label || r.label.indexOf(String(n)) < 0) errs.push('250: the preview label does not name the count ' + n + ': ' + r.label);
        if (!r.inside) errs.push('250: ' + n + ' members: the preview is not inside the tile above the title at ' + w + 'x' + h);
        if (!r.cardsInside) errs.push('250: ' + n + ' members: a mini card leaves the preview at ' + w + 'x' + h);
        if (!r.badgeInTile) errs.push('250: ' + n + ' members: the badge leaves the tile at ' + w + 'x' + h);
        if (!(r.cardW > 8 && r.cardH > 4)) errs.push('250: ' + n + ' members: a mini card is only ' + r.cardW + 'x' + r.cardH + ' at ' + w + 'x' + h);
        if (w === 207 && n >= 5 && r.named !== Math.min(n, 8 + (n < 10 ? 1 : 0))) errs.push('250: ' + n + ' members at ' + w + 'x' + h + ' show ' + r.named + ' names, want ' + Math.min(n, 8 + (n < 10 ? 1 : 0)) + ' (cells are wide enough)');
        if (w === 120 && n >= 5 && r.named !== 0) errs.push('250: ' + n + ' members at ' + w + 'x' + h + ' still show ' + r.named + ' names in cells under 44 px');
        if (r.named && r.fs < 9) errs.push('250: a mini card name is ' + r.fs + ' px, below 9');
      }
    }
    const two = build(2, 207, 148);
    if (!(two.cardW > two.cardH * 0.6)) errs.push('250: two members should sit side by side in one row, cards are ' + two.cardW + 'x' + two.cardH);
    // A member colour, an image and a plain prompt each draw their own card.
    const probe = gf.buildFolderTile({ id: 'tfy', name: 'Y', color: '#112233', view_id: 'home', cell: [0, 0], members: ['p0', 'p1'] });
    document.body.appendChild(probe);
    const c0 = probe.querySelector('.folder-card');
    if (getComputedStyle(c0).backgroundColor !== 'rgb(59, 130, 246)') errs.push('250: a coloured member card is ' + getComputedStyle(c0).backgroundColor + ', want its own colour');
    if (!probe.classList.contains('tinted')) errs.push('250: a coloured folder should stay tinted');
    probe.remove();
""")
    # Clear copy history sits on the first line of the library head, beside the tabs.
    lib_head_body = r"""
    await bootReady();
    document.getElementById('library-btn').click(); await sleep(400);
    document.getElementById('library-tab-history').click(); await sleep(400);
    const clr = document.getElementById('journal-clear');
    const hTab = document.getElementById('library-tab-history');
    const cls = document.getElementById('library-close');
    if (!clr || clr.offsetParent === null) errs.push('blh01: Clear copy history is not visible in the history tab');
    else {
      const a = clr.getBoundingClientRect(), b = hTab.getBoundingClientRect(), c = cls.getBoundingClientRect();
      if (Math.abs(a.top - b.top) > 4) errs.push('blh01: Clear sits ' + Math.round(a.top - b.top) + ' px below the tabs row');
      if (a.left < b.right) errs.push('blh01: Clear starts left of the history tab end');
      if (a.right > c.left) errs.push('blh01: Clear overlaps the close button');
      if (Math.abs(c.top - b.top) > 6) errs.push('blh01: the close button is not on the tabs row');
    }
    document.getElementById('library-tab-prompts').click(); await sleep(300);
    if (document.getElementById('journal-clear').offsetParent !== null) errs.push('blh01: Clear copy history shows in the prompts tab');
"""
    for size_lh in ('880x600', '680x460'):
        failed += ar_probe('blh01-' + size_lh, 'library head: Clear copy history shares the first line at ' + size_lh, 'index', size_lh, '<script>window.__SEED_SETTINGS__ = { ui_flags: { clipWatcher: true } };</script>\n', lib_head_body)
    # The favourite star sits in the editor title bar, just left of the close button.
    failed += ar_probe('bed08', 'editor: the favourite star sits in the title bar next to the close button', 'index', '680x460', '', r"""
    await bootReady();
    const t0 = document.querySelector('#grid .tile[data-id]'); const r0 = t0.getBoundingClientRect();
    t0.dispatchEvent(new MouseEvent('contextmenu', { bubbles: true, cancelable: true, clientX: r0.left + 30, clientY: r0.top + 30 }));
    await sleep(300);
    document.querySelector('#ctx [data-act="edit"]').click();
    await sleep(500);
    const fav = document.getElementById('modal-fav'), x = document.getElementById('modal-close-x');
    if (!fav || !fav.parentElement.classList.contains('modal-titlebar')) errs.push('bed08: the star is not inside .modal-titlebar');
    if (fav && fav.nextElementSibling !== x) errs.push('bed08: the star is not right before the close button');
    if (fav && x) {
      const a = fav.getBoundingClientRect(), b = x.getBoundingClientRect();
      const gap = b.left - a.right;
      if (gap < 8 || gap > 24) errs.push('bed08: gap between star and close button is ' + gap);
      if (Math.abs((a.top + a.bottom) / 2 - (b.top + b.bottom) / 2) > 2) errs.push('bed08: star and close button are not vertically centred');
    }
    const nm = document.getElementById('modal-name'), row = document.querySelector('.modal-name-row'), lock = document.getElementById('modal-secret');
    const lockHidden = !lock || lock.classList.contains('hidden') || lock.offsetParent === null;
    const wrap = nm.closest('.clear-wrap') || nm;
    if (lockHidden && Math.abs(wrap.getBoundingClientRect().right - row.getBoundingClientRect().right) > 2) errs.push('bed08: the name field does not reach the right edge of its row');
    """)
    # The two bar-restore buttons draw a centred, mirrored icon.
    failed += ar_probe('brs01', 'bar restore buttons: both icons are centred and the same height', 'index', '880x600', '', r"""
    await bootReady();
    (await import('./windowChrome.js')).setBars(false, false);
    await sleep(300);
    const bb = (id) => document.querySelector('#' + id + ' path').getBBox();
    const t = bb('show-top'), b = bb('show-bottom');
    for (const [n, r] of [['show-top', t], ['show-bottom', b]]) {
      const cy = r.y + r.height / 2;
      if (cy < 11 || cy > 13) errs.push('brs01: ' + n + ' icon centre y is ' + cy);
    }
    if (Math.abs(t.height - b.height) > 0.5) errs.push('brs01: icon heights differ: ' + t.height + ' vs ' + b.height);
    """)
    # The open grid folder dims the grid, has a title row with rename and close, and fits its rows.
    fpop_body = r"""
    await bootReady();
    const folder = document.querySelector('#grid .folder-tile');
    if (!folder) errs.push('251: no folder tile on the grid (fixture)');
    else {
      const openPop = async () => {
        ptr('pointerdown', 5, 5, folder);
        ptr('pointerup', 5, 5, window);
        await sleep(450);
      };
      const popEl = () => document.querySelector('.tile-folder-pop:not(.hidden)');
      const bd = () => document.querySelector('.tile-folder-backdrop');
      const shown = (el) => !!el && getComputedStyle(el).display !== 'none';
      await openPop();
      const pop = popEl();
      if (!pop) errs.push('251: the folder did not open');
      else {
        if (!shown(bd())) errs.push('251: the open folder has no visible backdrop');
        const pr = pop.getBoundingClientRect();
        const members = [...pop.querySelectorAll('.folder-member-tile')];
        if (members.length !== 5) errs.push('251: expected 5 members, found ' + members.length);
        for (const m of members) {
          const r = m.getBoundingClientRect();
          if (r.left < -1 || r.top < -1 || r.right > innerWidth + 1 || r.bottom > innerHeight + 1) errs.push('251: a member leaves the window: ' + JSON.stringify([r.left, r.top, r.right, r.bottom]));
          if (r.left < pr.left - 1 || r.top < pr.top - 1 || r.right > pr.right + 1 || r.bottom > pr.bottom + 1) errs.push('251: a member leaves the popover');
        }
        if (pop.scrollHeight > pop.clientHeight + 1) errs.push('251: the popover scrolls (' + pop.scrollHeight + ' > ' + pop.clientHeight + ')');
        const btns = [...pop.querySelectorAll('.tile-folder-pop-head button')];
        if (btns.length !== 2) errs.push('251: the title row has ' + btns.length + ' buttons, want rename and close');
        else {
          for (const b of btns) if (!(b.getAttribute('aria-label') || '').trim() || !(b.title || '').trim()) errs.push('251: a title row button has no accessible name');
          if (!pop.querySelector('.tile-folder-pop-title')) errs.push('251: no title element');
          btns[1].click();
          await sleep(150);
          if (popEl() || shown(bd())) errs.push('251: the close button left the popover or backdrop visible');
          await openPop();
          if (!popEl()) errs.push('251: the folder did not reopen');
          else {
            ptr('pointerdown', 5, 5, bd());
            await sleep(150);
            if (popEl() || shown(bd())) errs.push('251: a press on the backdrop left the popover or backdrop visible');
          }
        }
        await openPop();
        const member = popEl() && popEl().querySelector('.folder-member-tile[data-id="p6"]');
        // A cell whose centre the open folder covers takes no drop.
        const over = popEl() && popEl().getBoundingClientRect();
        const underPop = (r) => {
          const [x, y] = [(r.left + r.right) / 2, (r.top + r.bottom) / 2];
          return !!over && x >= over.left && x <= over.right && y >= over.top && y <= over.bottom;
        };
        const free = [...document.querySelectorAll('#grid .cell')].filter((c) => !c.querySelector('.tile')).map((c) => ({ c, r: c.getBoundingClientRect() }))
          .find((x) => x.r.left > 0 && x.r.top > 0 && x.r.right < innerWidth && x.r.bottom < innerHeight && !underPop(x.r));
        if (!member || !free) errs.push('251: no member or free cell for the drag-out (fixture)');
        else {
          window.__SMOKE_ARGS__.length = 0;
          const [sx, sy] = centre(member);
          const [tx, ty] = centre(free.c);
          ptr('pointerdown', sx, sy, member);
          ptr('pointermove', sx + 8, sy - 8, member);
          await sleep(60);
          ptr('pointermove', tx, ty, window);
          await sleep(60);
          ptr('pointerup', tx, ty, window);
          await sleep(300);
          if (callsFor('take_out_of_tile_folder').length !== 1) errs.push('251: dragging a member over a free cell did not take it out of the folder');
        }
      }
    }
"""
    for size_251 in ('880x600', '680x460'):
        failed += ar_probe('fpop251-' + size_251, '251: the open grid folder is dimmed, titled and fits at ' + size_251, 'index', size_251, '', fpop_body)
    # The tile menu groups hiding and view placement under one "Views..." entry.
    views_menu_body = r"""
    await bootReady();
    const coreC = await import('./core.js');
    const menuAt = async (id) => {
      tileEl(id).dispatchEvent(new MouseEvent('contextmenu', { bubbles: true, cancelable: true }));
      await sleep(150);
    };
    const shownRow = (act) => { const e = document.querySelector('#ctx [data-act="' + act + '"]'); return !!e && !e.classList.contains('hidden'); };
    const activeId = coreC.settings.active_view;
    await menuAt('p1');
    if (!shownRow('moveTo')) errs.push('252: the tile menu has no Move to entry with two or more views');
    if (shownRow('hide')) errs.push('252: the tile menu still shows a direct hide row next to Views');
    document.querySelector('#ctx [data-act="moveTo"]').click();
    await sleep(200);
    const pop = document.querySelector('.move-pop:not(.hidden)');
    const first = pop && pop.firstElementChild;
    if (!first || first.getAttribute('role') !== 'menuitem') errs.push('252: the Move to popover does not start with the hide row');
    else {
      window.__SMOKE_ARGS__.length = 0;
      first.click();
      await sleep(300);
      // Membership and cell leave together: one removeView for the active view (the
      // backend drops the layout entry too), never a layout-only write.
      const rm = callsFor('batch_prompts').filter((c) => c.action === 'removeView');
      if (rm.length !== 1 || rm[0].viewId !== activeId || (rm[0].ids || []).join() !== 'p1') errs.push('252: the first row did not remove p1 from the active view');
      if (callsFor('set_layout').length) errs.push('252: hiding wrote a layout only, the prompt would stay a view member');
      if (tileEl('p1')) errs.push('252: p1 is still on the grid after hiding it');
    }
    await menuAt('p2');
    document.querySelector('#ctx [data-act="moveTo"]').click();
    await sleep(200);
    const moveRows = [...document.querySelectorAll('.move-pop .view-move-row')];
    if (!document.querySelector('.move-pop .pop-head')) errs.push('252: the Move to popover has no heading');
    if (!document.querySelector('.move-pop .move-folder-row')) errs.push('252: with several views the Move to popover has no Folders section');
    if (document.querySelectorAll('.move-pop .pop-head').length < 2) errs.push('252: the Move to popover does not head both sections');
    if (!moveRows.length) errs.push('252: with multiViewPrompt off the popover offers no move rows');
    else {
      window.__SMOKE_ARGS__.length = 0;
      moveRows[0].click();
      await sleep(300);
      const moves = callsFor('batch_prompts').filter((a) => a && a.action === 'moveView');
      if (moves.length !== 1 || moves[0].fromViewId !== activeId || moves[0].viewId === activeId) errs.push('252: a Move to row did not call batch_prompts moveView: ' + JSON.stringify(moves));
      if (tileEl('p2')) errs.push('252: p2 is still on the grid after moving it to another view');
    }
    coreC.settings.views = coreC.settings.views.filter((v) => v.id === activeId);
    await menuAt('p3');
    if (!shownRow('hide')) errs.push('252: with one view only the hide row must stay a direct entry');
    // One view only: the Move to popover (folders are on) has no Views section left.
    if (shownRow('moveTo')) {
      document.querySelector('#ctx [data-act="moveTo"]').click();
      await sleep(200);
      if (document.querySelector('.move-pop:not(.hidden) .move-pop-hide, .move-pop:not(.hidden) .view-row')) errs.push('252: with one view only the Move to popover still shows the Views section');
      if (!document.querySelector('.move-pop:not(.hidden) .move-folder-row')) errs.push('252: with one view only the Move to popover shows no folder rows');
    }
"""
    failed += ar_probe('ctx252', '252: the tile menu groups hide and move under Move to', 'index', '880x600', '', views_menu_body)
    return failed
