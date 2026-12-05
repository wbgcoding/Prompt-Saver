"""Findings suite: the main-window probes generated from the review findings, each with its own boot.

The probes are spread over findings_settings, findings_snip_edit, findings_snip_close and
findings_snip_tools by topic; this module holds the grid, folder, expert-menu and camera ones and
runs the others."""
from .arprobe import make_ar_probe
from . import findings_snip_edit
from . import findings_snip_close
from . import findings_settings
from . import findings_snip_tools

def run(browser, tmp):
    failed = 0
    ar_probe = make_ar_probe(browser, tmp)

    failed += ar_probe('f1', 'grid folder: a tile dropped on its cell sends the folder to the vacated cell', 'index', '1000x780', '', r"""
    await bootReady();
    const folderCell = () => { const c = document.querySelector('#grid .cell .folder-tile'); return c ? [Number(c.parentElement.dataset.col), Number(c.parentElement.dataset.row)] : null; };
    const tabFor = (id) => document.querySelector('.view-btn[data-view-id="' + id + '"]');
    const before = folderCell();
    if (!before || before[0] !== 0 || before[1] !== 1) errs.push('563-1: fixture folder not at [0,1], got ' + JSON.stringify(before));
    // p9 sits at [1,2]; the first free cell after the move would be [2,1], not the vacated one
    const srcCell = tileEl('p9').parentElement;
    const old = [Number(srcCell.dataset.col), Number(srcCell.dataset.row)];
    await dragTo(tileEl('p9'), ...centre(cellEl(0, 1)));
    await endDrag(...centre(cellEl(0, 1)));
    const p9At = tileEl('p9').parentElement;
    if (p9At.dataset.col !== '0' || p9At.dataset.row !== '1') errs.push('563-1: the drop did not land p9 on [0,1]');
    // a full render from the stored layout, as any later refresh does
    tabFor('work').click(); await sleep(250);
    tabFor('home').click(); await sleep(300);
    const after = folderCell();
    if (!after || after[0] !== old[0] || after[1] !== old[1]) {
      errs.push('563-1: dropping a tile on the folder cell should put the folder on the vacated cell ' + JSON.stringify(old) + ', got ' + JSON.stringify(after));
    }
""")
    failed += ar_probe('f2', 'grid undo toast: a tab switch before Undo leaves both views alone', 'index', '1000x780', '', r"""
    await bootReady();
    const tabFor = (id) => document.querySelector('.view-btn[data-view-id="' + id + '"]');
    const before = JSON.stringify(layoutRead());
    function layoutRead() {
      const o = {};
      document.querySelectorAll('#grid .cell .tile:not(.folder-tile)').forEach((t) => { o[t.dataset.id] = t.parentElement.dataset.col + ',' + t.parentElement.dataset.row; });
      return o;
    }
    // p9 (cell 1,2) moves to the empty cell 2,2 and the undo toast appears
    await dragTo(tileEl('p9'), ...centre(cellEl(2, 2)));
    await endDrag(...centre(cellEl(2, 2)));
    const movedTo = tileEl('p9') && tileEl('p9').parentElement;
    if (!movedTo || movedTo.dataset.col !== '2' || movedTo.dataset.row !== '2') errs.push('563-2: the move to 2,2 did not happen');
    const btn = document.querySelector('#toast .toast-btn');
    if (!btn) { errs.push('563-2: no undo toast after the move'); }
    else {
      tabFor('work').click(); await sleep(300);
      const work = JSON.stringify(layoutRead());
      window.__SMOKE_ARGS__.length = 0;
      btn.click(); await sleep(300);
      const removes = callsFor('batch_prompts').filter((a) => a && a.action === 'removeView');
      const layouts = callsFor('set_layout');
      if (removes.length) errs.push('563-2: Undo after a tab switch removed the prompt from another view: ' + JSON.stringify(removes));
      if (layouts.length) errs.push('563-2: Undo after a tab switch rewrote the layout of the view on screen');
      if (JSON.stringify(layoutRead()) !== work) errs.push('563-2: the view on screen changed by Undo');
      tabFor('home').click(); await sleep(300);
      const p9 = tileEl('p9') && tileEl('p9').parentElement;
      if (!p9 || p9.dataset.col !== '2' || p9.dataset.row !== '2') errs.push('563-2: the original view lost the moved tile position');
    }
""")
    failed += ar_probe('f4', 'grid selection: switching to another view clears it', 'index', '1000x780', '', r"""
    await bootReady();
    const bar = document.getElementById('grid-batch-bar');
    tileEl('p1').querySelector('.tile-select').click();
    await sleep(150);
    if (bar.classList.contains('hidden')) errs.push('563-4: selecting a tile did not show the batch bar (fixture)');
    const other = [...document.querySelectorAll('.view-btn')].find((b) => !b.classList.contains('active'));
    if (!other) errs.push('563-4: no second view tab (fixture)');
    else {
      other.click();
      await sleep(250);
      if (!bar.classList.contains('hidden')) errs.push('563-4: the batch bar stayed visible after switching the view');
      if (document.body.classList.contains('grid-selecting')) errs.push('563-4: the grid stayed in selection mode after switching the view');
    }
""")
    failed += ar_probe('f4b', 'grid selection: Escape with the tile menu open closes the menu and keeps the selection', 'index', '1000x780', '', r"""
    await bootReady();
    tileEl('p1').querySelector('.tile-select').click();
    await sleep(150);
    tileEl('p1').dispatchEvent(new MouseEvent('contextmenu', { bubbles: true, cancelable: true, clientX: 60, clientY: 60 }));
    await sleep(150);
    const ctx = document.getElementById('ctx');
    if (ctx.classList.contains('hidden')) errs.push('f4b: fixture: the tile menu did not open');
    document.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true, cancelable: true }));
    await sleep(150);
    if (!ctx.classList.contains('hidden')) errs.push('f4b: Escape left the tile menu open');
    if (!document.body.classList.contains('grid-selecting')) errs.push('f4b: Escape for the menu also cleared the selection');
""")
    failed += ar_probe('copyfail', 'a copy the clipboard refuses says so instead of claiming it was copied', 'index', '1000x780', '<script>window.__SEED_SETTINGS__ = { ui_flags: { ocrAutoCopy: true } };</script>\n', r"""
    await bootReady();
    RESULTS.copy_text = () => false;
    document.getElementById('toast').textContent = '';
    window.__FIRE__('ocr-captured', { text: 'hello', lang: 'en' });
    await sleep(300);
    if (!document.getElementById('ocr-autocopy-note').classList.contains('hidden')) errs.push('copyfail: the OCR result says the text is on the clipboard after a refused copy');
    if (!/clipboard could not be written/i.test(document.getElementById('toast').textContent)) errs.push('copyfail: a refused OCR auto-copy showed no notice, toast is ' + JSON.stringify(document.getElementById('toast').textContent));
    RESULTS.copy_text = () => true;
    window.__FIRE__('ocr-captured', { text: 'again', lang: 'en' });
    await sleep(300);
    if (document.getElementById('ocr-autocopy-note').classList.contains('hidden')) errs.push('copyfail: a good auto-copy no longer shows the note');
""")
    failed += ar_probe('f11', 'folder popover member: a click in chain mode picks the prompt for the chain', 'index', '1000x780', '', r"""
    await bootReady();
    const click = async (el) => { const [x, y] = centre(el); ptr('pointerdown', x, y, el); ptr('pointerup', x, y, window); await sleep(300); };
    // The chain starts from the tile menu of p0, which also picks p0 as the first step.
    tileEl('p0').dispatchEvent(new MouseEvent('contextmenu', { bubbles: true, cancelable: true, clientX: 60, clientY: 60 }));
    document.querySelector('#ctx [data-act="chain"]').click();
    await sleep(300);
    const copies = () => callsFor('copy_text').map((a) => a && a.text);
    if (!copies().some((x) => /number 1[.]/.test(x || ''))) errs.push('563-11: fixture: the chain pick of p0 did not copy its text, got ' + JSON.stringify(copies()));
    await click(document.querySelector('#grid .folder-tile'));
    const member = document.querySelector('.folder-member-tile[data-id="p4"]');
    if (!member) { errs.push('563-11: the folder popover did not open'); }
    else {
      await click(member);
      const last = copies().pop() || '';
      if (!(/number 1[.]/.test(last) && /number 5[.]/.test(last))) errs.push('563-11: a member click in chain mode replaced the chain text instead of adding a step, clipboard now: ' + JSON.stringify(last));
    }
""")
    failed += ar_probe('f10', 'folder popover member: a fast second click pastes like the grid tile', 'index', '1000x780', '<script>window.__SEED_SETTINGS__ = { ui_flags: { autoPaste: true } };</script>\n', r"""
    await bootReady();
    const click = async (el) => { const [x, y] = centre(el); ptr('pointerdown', x, y, el); ptr('pointerup', x, y, window); await sleep(60); };
    await click(document.querySelector('#grid .folder-tile'));
    await sleep(200);
    const member = document.querySelector('.folder-member-tile[data-id="p4"]');
    if (!member) { errs.push('563-10: the folder popover did not open'); }
    else {
      window.__SMOKE_ARGS__.length = 0;
      await click(member);
      await click(member);
      await sleep(300);
      if (!callsFor('copy_prompt').length) errs.push('563-10: the first member click did not copy');
      if (!callsFor('paste_into_previous').length) errs.push('563-10: a fast second member click did not paste into the previous window');
    }
""")
    failed += ar_probe('pastefail-folder', 'folder window member: a refused auto-paste says so instead of staying silent', 'folder', '520x420', '', r"""
    await until(() => document.getElementById('fname').textContent !== '', 100);
    RESULTS.paste_into_previous = () => { throw 'no-target'; };
    document.getElementById('icon').dispatchEvent(new MouseEvent('mousedown', { bubbles: true, button: 0 }));
    window.dispatchEvent(new MouseEvent('mouseup', { bubbles: true, button: 0 }));
    const pop = document.getElementById('pop');
    await until(() => !pop.classList.contains('hidden'), 100);
    const tile = document.querySelector('#grid .folder-member');
    if (!tile) { errs.push('pastefail: the open folder rendered no members'); }
    else {
      for (let i = 0; i < 2; i++) {
        tile.dispatchEvent(new MouseEvent('mousedown', { bubbles: true, button: 0, buttons: 1 }));
        window.dispatchEvent(new MouseEvent('mouseup', { bubbles: true, button: 0, buttons: 0 }));
        await sleep(60);
      }
      await sleep(200);
      if (!callsFor('paste_into_previous').length) errs.push('pastefail: fixture: the second click did not try to paste');
      const note = tile.querySelector('.member-ok').textContent;
      if (!/No window to paste into/.test(note)) errs.push('pastefail: a refused paste showed ' + JSON.stringify(note) + ' on the member');
      if (!/No window to paste into/.test(document.getElementById('live').textContent)) errs.push('pastefail: the live region did not announce the refused paste');
    }
""")
    failed += ar_probe('pastefail-pill', 'pill: a refused auto-paste says so instead of staying silent', 'floating', '240x60', '', r"""
    await until(() => document.getElementById('feedback').textContent !== '', 100);
    RESULTS.paste_into_previous = () => { throw 'focus-failed'; };
    for (let i = 0; i < 2; i++) {
      document.getElementById('pill').dispatchEvent(new MouseEvent('mousedown', { bubbles: true, button: 0 }));
      window.dispatchEvent(new MouseEvent('mouseup', { bubbles: true, button: 0 }));
      await sleep(80);
    }
    await sleep(200);
    if (!callsFor('paste_into_previous').length) errs.push('pastefail: fixture: the second click did not try to paste');
    const note = document.getElementById('feedback').textContent;
    if (!/Couldn.t focus the target window/.test(note)) errs.push('pastefail: a refused paste showed ' + JSON.stringify(note) + ' on the pill');
""")
    failed += ar_probe('draftvariants', 'crash-draft restore: entries the user removed stay removed', 'index', '1000x780', '<script>window.__EDITOR_DRAFT_FIXTURE__ = { promptId: "p10", name: "Prompt 11", text: "Example prompt body number 11, first entry.", variants: "[]", updatedAt: Math.floor(Date.now() / 1000) - 120 };</script>\n', r"""
    const cm = document.getElementById('confirm-modal');
    let shown = false;
    for (let i = 0; i < 60 && !shown; i++) {
      await sleep(300);
      if (cm.classList.contains('hidden')) continue;
      if (/restore/i.test(document.getElementById('confirm-title').textContent)) { shown = true; break; }
      document.getElementById('confirm-cancel').click();
    }
    if (!shown) { errs.push('draftvariants: no recovery question appeared'); }
    else {
      document.getElementById('confirm-ok').click();
      await sleep(600);
      if (document.getElementById('modal').classList.contains('hidden')) errs.push('draftvariants: the editor did not open on restore');
      const rows = document.querySelectorAll('#modal-rotate-entries .rotate-entry-input').length;
      if (rows !== 0) errs.push('draftvariants: the restored editor brought back ' + rows + ' entries the draft had removed');
    }
""")
    failed += ar_probe('f13', 'folder popover member: missing file banner like the grid tile', 'index', '1000x780', '', r"""
    await bootReady();
    const click = async (el) => { const [x, y] = centre(el); ptr('pointerdown', x, y, el); ptr('pointerup', x, y, window); await sleep(200); };
    window.__FIRE__('missing-files', ['p11']);
    await sleep(100);
    await click(document.querySelector('#grid .folder-tile'));
    const member = () => document.querySelector('.folder-member-tile[data-id="p11"]');
    if (!member()) { errs.push('563-13: the folder popover did not open'); }
    else {
      if (!member().classList.contains('file-missing')) errs.push('563-13: a member whose file is missing has no file-missing class');
      const banner = member().querySelector('.tile-error');
      if (!banner) errs.push('563-13: a member with an attached file has no missing-file banner element');
      else if (getComputedStyle(banner).display === 'none') errs.push('563-13: the missing-file banner of a member is not shown');
      window.__FIRE__('missing-files', []);
      await sleep(100);
      if (member().classList.contains('file-missing')) errs.push('563-13: the open popover kept file-missing after the file came back');
      window.__FIRE__('missing-files', ['p11']);
      await sleep(100);
      if (!member().classList.contains('file-missing')) errs.push('563-13: the open popover did not pick up a file going missing');
    }
""")
    failed += ar_probe('f14', 'folder popover member: per-prompt font, size and ink like the grid tile', 'index', '1000x780', '', r"""
    await bootReady();
    const click = async (el) => { const [x, y] = centre(el); ptr('pointerdown', x, y, el); ptr('pointerup', x, y, window); await sleep(200); };
    PROMPTS[4].font_size = 20;
    PROMPTS[4].font = 'mono';
    PROMPTS[6].font_size = 1;
    PROMPTS[8].color = '#fde047';
    const tabFor = (id) => document.querySelector('.view-btn[data-view-id="' + id + '"]');
    tabFor('work').click(); await sleep(250);
    tabFor('home').click(); await sleep(300);
    await click(document.querySelector('#grid .folder-tile'));
    const m = (id) => document.querySelector('.folder-member-tile[data-id="' + id + '"]');
    if (!m('p4')) { errs.push('563-14: the folder popover did not open'); }
    else {
      const l4 = m('p4').querySelector('.tile-name');
      if (l4.style.fontSize !== '20px') errs.push('563-14: a fixed-size prompt label has font size ' + JSON.stringify(l4.style.fontSize) + ', expected 20px');
      if (m('p4').dataset.fitMode !== 'fixed') errs.push('563-14: fitMode of a fixed-size member is ' + m('p4').dataset.fitMode);
      if (!l4.style.fontFamily) errs.push('563-14: the per-prompt font family is not applied to the member label');
      if (m('p6').dataset.fitMode !== 'auto') errs.push('563-14: fitMode of an auto-size member is ' + m('p6').dataset.fitMode);
      const ink = m('p8').style.color;
      if (ink !== 'rgb(0, 0, 0)' && ink !== '#000' && ink !== 'black') errs.push('563-14: a light tinted member has ink ' + JSON.stringify(ink) + ', expected a dark one');
    }
""")
    failed += ar_probe('g2', 'expert menu: reset all keeps a running demo session, and no row can switch it', 'index', '1000x780', '<script>window.__DEMO_TEST__ = true;</script>\n', r"""
    await bootReady();
    document.getElementById('gear').click();
    await sleep(200);
    document.getElementById('expert-open').click();
    await sleep(300);
    // no expert row, in any tab, offers the demo marker
    for (const tb of [...document.querySelectorAll('#expert-tabs-bar .expert-tab')]) {
      tb.click(); await sleep(80);
      const hit = [...document.querySelectorAll('#expert-flags .switch-field span')].some((s) => s.textContent === 'Demo mode');
      if (hit) errs.push('564-2: an expert tab still shows a demo mode switch');
    }
    // reset all: the backend keeps the marker in the reset's own write, the page writes no flag back
    window.__SMOKE_ARGS__.length = 0;
    const rb = document.querySelector('#expert-flags [data-action="expert-reset"]');
    rb.click(); await sleep(150);
    rb.click(); await sleep(500);
    const seq = (window.__SMOKE_ARGS__ || []).filter(([c, a]) => c === 'reset_expert' || (c === 'set_ui_flag' && a.key === 'demoMode'));
    if (!seq.length || seq[0][0] !== 'reset_expert') errs.push('564-2: reset all did not run reset_expert');
    if (seq.some(([c]) => c === 'set_ui_flag')) errs.push('564-2: reset all wrote the demo marker through set_ui_flag');
    const banner = document.getElementById('demo-mode-banner');
    if (!banner || getComputedStyle(banner).display === 'none') errs.push('564-2: reset all left a running demo session without its marker');
""")
    failed += ar_probe('g4', 'expert menu: video folder numbers follow the folder, a late answer for an old folder is ignored', 'index', '1000x780', '', r"""
    await bootReady();
    const gates = [];
    RESULTS.video_folder_stats = (a) => new Promise((res) => gates.push({ dir: a.dir, res }));
    document.getElementById('gear').click(); await sleep(200);
    document.getElementById('expert-open').click(); await sleep(300);
    const statsEl = () => document.querySelector('.path-video-stats');
    for (const tb of [...document.querySelectorAll('#expert-tabs-bar .expert-tab')]) {
      tb.click(); await sleep(80);
      if (statsEl()) break;
    }
    if (!statsEl()) { errs.push('564-4: the video folder row was not found'); }
    else {
      const line = () => statsEl().querySelector('span').textContent;
      const change = async (dir) => {
        window.__PICK_FOLDER__ = dir;
        statsEl().parentElement.querySelector('.path-btns button').click();
        await sleep(300);
      };
      if (gates.length < 1) errs.push('564-4: opening the row did not ask for the folder stats');
      gates[0].res([2, 2048]);
      await sleep(200);
      if (!/\b2\b/.test(line())) errs.push('564-4: fixture: first folder numbers missing: ' + line());
      await change('C:\Videos\B');
      if (/\b2\b/.test(line())) errs.push('564-4: the old folder numbers stayed on screen after picking another folder: ' + line());
      if (statsEl().querySelector('button').disabled) errs.push('564-4: the manage button is off while the folder is not measured yet');
      await change('C:\Videos\C');
      const byDir = (d) => gates.find((g) => g.dir === d);
      if (!byDir('C:\Videos\B') || !byDir('C:\Videos\C')) errs.push('564-4: fixture: both folder reads were not started');
      else {
        byDir('C:\Videos\C').res([7, 7168]);
        await sleep(200);
        byDir('C:\Videos\B').res([5, 5120]);
        await sleep(200);
        if (!/\b7\b/.test(line())) errs.push('564-4: a late answer for an older folder replaced the current numbers: ' + line());
      }
    }
""")
    failed += ar_probe('g6', 'expert menu: the sync readout is asked again each time the menu opens', 'index', '1000x780', '<script>window.__SEED_SETTINGS__ = { ui_flags: { promptSync: true } };</script>\n', r"""
    await bootReady();
    document.getElementById('gear').click(); await sleep(200);
    window.__SMOKE_ARGS__.length = 0;
    document.getElementById('expert-open').click(); await sleep(400);
    for (const tb of [...document.querySelectorAll('#expert-tabs-bar .expert-tab')]) {
      tb.click(); await sleep(80);
      if (document.querySelector('.path-sync-stats')) break;
    }
    if (!document.querySelector('.path-sync-stats')) errs.push('564-6: the sync readout row was not found');
    const asked = () => callsFor('sync_status').length;
    const first = asked();
    if (first < 1) errs.push('564-6: opening the menu did not ask for the sync status');
    document.getElementById('expert-back').click(); await sleep(200);
    document.getElementById('expert-open').click(); await sleep(400);
    for (const tb of [...document.querySelectorAll('#expert-tabs-bar .expert-tab')]) {
      tb.click(); await sleep(80);
      if (document.querySelector('.path-sync-stats')) break;
    }
    if (asked() <= first) errs.push('564-6: reopening the menu reused the first answer of the session (' + asked() + ' request(s))');
""")
    failed += ar_probe('g33', 'language dialog: a running install stays busy after the dialog is closed and reopened', 'index', '1000x780', '', r"""
    await bootReady();
    window.__OCR_CAPS_TEST__ = [
      { name: 'Language.OCR~~~ja-JP~0.0.1.0', tag: 'ja-JP', label: 'Japanese', state: 'NotPresent', version: '0.0.1.0', download_size: 1000000, install_size: null },
    ];
    RESULTS.ocr_install_result = () => null;
    document.getElementById('gear').click(); await sleep(200);
    document.getElementById('expert-open').click(); await sleep(300);
    let opener = null;
    for (const tb of [...document.querySelectorAll('#expert-tabs-bar .expert-tab')]) {
      tb.click(); await sleep(80);
      opener = [...document.querySelectorAll('#expert-flags .expert-action')].find((r) => /languages/i.test(r.textContent) && r.closest('.expert-group') && /text recognition|ocr|image/i.test(r.closest('.expert-group').textContent));
      if (opener) break;
    }
    if (!opener) { errs.push('564-33: the language dialog opener was not found'); }
    else {
      const modal = document.getElementById('ocr-langs-modal');
      const btn = () => document.querySelector('#ocr-langs-body .ocr-lang-row .ghost-btn');
      opener.click(); await sleep(300);
      if (!btn()) { errs.push('564-33: no download button in the dialog'); }
      else {
        btn().click(); await sleep(200);
        document.getElementById('confirm-ok').click(); await sleep(400);
        if (!btn().disabled) errs.push('564-33: fixture: the row is not busy while the install runs');
        document.getElementById('ocr-langs-close-x').click(); await sleep(200);
        opener.click(); await sleep(400);
        if (!btn()) errs.push('564-33: no download button after reopening');
        else if (!btn().disabled) errs.push('564-33: after reopening the dialog the Download button is enabled while the install still runs');
        const started = callsFor('ocr_install_language').length;
        if (started !== 1) errs.push('564-33: expected one install start, got ' + started);
      }
    }
""")
    failed += ar_probe('g35', 'hotkey field: a refused capture leaves the global hotkeys off while the field has focus', 'index', '1000x780', '', r"""
    await bootReady();
    document.getElementById('gear').click(); await sleep(250);
    document.getElementById('hotkey-list-btn').click(); await sleep(250);
    const input = document.querySelector('.hotkeys-row-global').closest('.hotkeys-row').querySelector('.modal-input');
    input.focus(); await sleep(150);
    const capture = () => callsFor('set_hotkey_capture');
    if (!capture().some((a) => a && a.active === true)) errs.push('564-35: fixture: focusing the field did not switch capture on');
    window.__SMOKE_ARGS__.length = 0;
    input.dispatchEvent(new KeyboardEvent('keydown', { key: 'b', ctrlKey: true, altKey: true, bubbles: true, cancelable: true }));
    await sleep(400);
    if (!callsFor('set_hotkey').some((a) => a && a.slot === 'app')) errs.push('564-35: fixture: the keydown did not reach the app hotkey setter');
    if (document.activeElement !== input) errs.push('564-35: fixture: the field lost the focus');
    if (!capture().some((a) => a && a.active === true)) errs.push('564-35: after a refused combination the hotkeys were not taken off again while the field still has focus');
""")
    failed += ar_probe('m1', 'create dialog: saving with an empty text keeps the dialog and what was typed', 'index', '1000x780', '', r"""
    await bootReady();
    const empty = [...document.querySelectorAll('#grid .cell')].find((c) => !c.firstElementChild);
    if (!empty) { errs.push('564-m1: no empty cell in the fixture'); }
    else {
      empty.dispatchEvent(new MouseEvent('dblclick', { bubbles: true })); await sleep(250);
      const modal = document.getElementById('modal');
      if (modal.classList.contains('hidden')) errs.push('564-m1: fixture: the create dialog did not open');
      document.getElementById('modal-name').value = 'Keep this name';
      document.getElementById('modal-text').value = '';
      window.__SMOKE_ARGS__.length = 0;
      document.getElementById('modal-confirm').click(); await sleep(300);
      if (modal.classList.contains('hidden')) errs.push('564-m1: saving with an empty text closed the dialog and dropped the typed name');
      else if (document.getElementById('modal-name').value !== 'Keep this name') errs.push('564-m1: the typed name was lost');
      if (callsFor('add_prompt').length) errs.push('564-m1: an empty prompt was saved');
      if (!modal.classList.contains('hidden') && document.activeElement !== document.getElementById('modal-text')) errs.push('564-m1: the text field was not focused for the missing text');
      if (document.getElementById('modal-confirm').disabled) errs.push('564-m1: Save stayed disabled after the refused save');
    }
""")
    failed += ar_probe('s1', 'screenshot editor: undoing a resize does not unlock operations behind the undo limit', 'index', '1000x780', '', r"""
    await bootReady();
    const cv = document.createElement('canvas'); cv.width = 200; cv.height = 120;
    const g = cv.getContext('2d'); g.fillStyle = '#88aacc'; g.fillRect(0, 0, 200, 120);
    window.__FIRE__('snip-captured', { data_url: cv.toDataURL('image/png'), path: '', name: 'undo.png' });
    await sleep(400);
    const edit = document.getElementById('snip-edit');
    if (edit.classList.contains('hidden')) { errs.push('564-s1: the editor did not open'); }
    else {
      document.querySelector('#snip-edit-tools button[data-tool="pen"]').click(); await sleep(50);
      const live = document.getElementById('snip-edit-live');
      const undo = document.getElementById('snip-edit-undo');
      const r = live.getBoundingClientRect();
      for (let i = 0; i < 52; i++) {
        const x = r.left + 10 + (i % 20) * 3, y = r.top + 10 + (i % 20) * 4;
        live.dispatchEvent(new PointerEvent('pointerdown', { bubbles: true, button: 0, pointerId: 1, clientX: x, clientY: y }));
        live.dispatchEvent(new PointerEvent('pointermove', { bubbles: true, pointerId: 1, clientX: x + 6, clientY: y + 6 }));
        window.dispatchEvent(new PointerEvent('pointerup', { bubbles: true, pointerId: 1, clientX: x + 6, clientY: y + 6 }));
        await sleep(20);
      }
      let plain = 0;
      // a plain count of how far undo walks with no resize, for comparison
      document.getElementById('snip-edit-scale').click(); await sleep(150);
      const pop = document.querySelector('.snip-scale-pop');
      const half = [...pop.querySelectorAll('.snip-scale-presets button')].find((b) => b.textContent === '50%');
      half.click(); await sleep(50);
      pop.querySelector('.primary-btn').click(); await sleep(250);
      let steps = 0;
      while (!undo.disabled && steps < 80) { undo.click(); steps++; await sleep(15); }
      // 52 strokes, limit 50: the scale itself plus the 50 newest strokes can be undone
      if (steps !== 51) errs.push('564-s1: undo walked ' + steps + ' steps after a resize, expected 51 (the resize and fifty strokes)');
      const redo = document.getElementById('snip-edit-redo');
      let redos = 0;
      while (!redo.disabled && redos < 80) { redo.click(); redos++; await sleep(15); }
      if (redos !== 51) errs.push('564-s1: redo walked ' + redos + ' steps, expected 51');
      if (undo.disabled) errs.push('564-s1: Undo stayed disabled after redoing the resize');
    }
""")
    # ---- camera window: finish phase, refused editor, refused folder, missing permission handler ----
    cam_pre = """<script>
window.__CAMX = { gum: 0, closes: 0, markGate: null, editor: null, pickDir: null, setDirFail: false, permFailed: false };
</script>
"""
    cam_common = r"""
    const w0 = window.__TAURI__.webviewWindow.getCurrentWebviewWindow;
    window.__TAURI__.webviewWindow.getCurrentWebviewWindow = () => new Proxy(w0(), {
      get: (t, k) => (k === 'close' ? async () => { window.__CAMX.closes++; } : (typeof t[k] === 'function' ? t[k].bind(t) : t[k])),
    });
    class FakeRec {
      static isTypeSupported() { return true; }
      constructor() { this.state = 'inactive'; window.__REC = this; }
      start() { this.state = 'recording'; setTimeout(() => { if (this.onstart) this.onstart(); }, 0); }
      stop() { this.state = 'inactive'; if (this.onstop) this.onstop(); }
      emit(text) { this.ondataavailable({ data: new Blob([text]) }); }
    }
    window.MediaRecorder = FakeRec;
    if (!navigator.mediaDevices) { navigator.mediaDevices = new EventTarget(); }
    navigator.mediaDevices.getUserMedia = () => { window.__CAMX.gum++; return Promise.resolve(new MediaStream()); };
    navigator.mediaDevices.enumerateDevices = () => Promise.resolve([]);
    const origInvoke = window.__TAURI__.core.invoke;
    window.__TAURI__.core.invoke = async (cmd, args) => {
      const r = await origInvoke(cmd, args);
      if (cmd === 'camera_begin_recording') return { path: 'C:/r/rec-cam-1.webm' };
      if (cmd === 'camera_mark_finishing' && window.__CAMX.markGate) await window.__CAMX.markGate;
      if (cmd === 'camera_finish_recording') return { path: args.path };
      if (cmd === 'camera_permission_failed') return window.__CAMX.permFailed;
      if (cmd === 'open_video_editor') return window.__CAMX.editor;
      if (cmd === 'pick_folder') return window.__CAMX.pickDir;
      if (cmd === 'set_dir' && args.kind === 'recording' && window.__CAMX.setDirFail) throw 'dir-not-picked';
      return r;
    };
    const startBtn = document.getElementById('cam-start-btn');
    const statusText = document.getElementById('cam-status-text');
    const noDevice = document.getElementById('cam-no-device');
    const bootCam = async () => {
      await until(() => startBtn.textContent.trim());
      window.__FIRE__('camera-permission-ready', null);
      return until(() => !startBtn.disabled);
    };
    const takeStopped = async () => {
      startBtn.click();
      await until(() => window.__REC && window.__REC.state === 'recording');
      window.__REC.emit('a');
      document.getElementById('cam-stop-btn').click();
    };
"""
    failed += ar_probe('cam1', 'camera window: during the finish a device change keeps Start off and a close waits for the saved take', 'camera', '420x620', cam_pre, cam_common + r"""
    if (!(await bootCam())) errs.push('cam1: Start never became enabled');
    let release;
    window.__CAMX.markGate = new Promise((r) => { release = r; });
    await takeStopped();
    await sleep(100);
    const before = window.__CAMX.gum;
    navigator.mediaDevices.dispatchEvent(new Event('devicechange'));
    await sleep(300);
    if (!startBtn.disabled) errs.push('cam1: a device change during the finish re-enabled Start');
    if (window.__CAMX.gum !== before) errs.push('cam1: the preview was restarted during the finish');
    document.getElementById('cam-close').click();
    await sleep(100);
    if (window.__CAMX.closes !== 0) errs.push('cam1: the window closed before the take was saved');
    release();
    await until(() => window.__CAMX.closes > 0, 100);
    if (window.__CAMX.closes !== 1) errs.push('cam1: the window did not close after the finish (' + window.__CAMX.closes + ')');
    if (callsFor('open_video_editor').length !== 1) errs.push('cam1: the saved take was not handed to the editor');
""")
    failed += ar_probe('cam2', 'camera window: a refused editor hand-off shows where the take is', 'camera', '420x620', cam_pre, cam_common + r"""
    if (!(await bootCam())) errs.push('cam2: Start never became enabled');
    window.__CAMX.editor = false;
    await takeStopped();
    await until(() => statusText.textContent.trim(), 100);
    if (!statusText.textContent.includes('C:/r/rec-cam-1.webm')) errs.push('cam2: the status does not name the kept take: ' + JSON.stringify(statusText.textContent));
""")
    failed += ar_probe('cam3', 'camera window: a folder that was not saved is not shown as the target', 'camera', '420x620', cam_pre, cam_common + r"""
    await bootCam();
    const pathEl = document.getElementById('cam-folder-path');
    const shown = pathEl.textContent;
    window.__CAMX.pickDir = 'C:/new-folder';
    window.__CAMX.setDirFail = true;
    document.getElementById('cam-folder-btn').click();
    await until(() => statusText.textContent.trim(), 100);
    if (pathEl.textContent !== shown) errs.push('cam3: the unsaved folder is shown: ' + pathEl.textContent);
    if (!statusText.textContent.trim()) errs.push('cam3: the refusal is not shown');
    window.__CAMX.setDirFail = false;
    document.getElementById('cam-folder-btn').click();
    await until(() => pathEl.textContent === 'C:/new-folder', 100);
    if (pathEl.textContent !== 'C:/new-folder') errs.push('cam3: a saved folder is not shown');
""")
    failed += ar_probe('cam4', 'camera window: a permission handler that could not attach shows the no-camera notice', 'camera', '420x620', cam_pre, cam_common + r"""
    await until(() => startBtn.textContent.trim());
    window.__FIRE__('camera-permission-failed', null);
    await sleep(100);
    if (noDevice.classList.contains('hidden')) errs.push('cam4: no notice after the failure event');
    if (!startBtn.disabled) errs.push('cam4: Start is enabled without a handler');
""")
    failed += ar_probe('cam4b', 'camera window: a failure that happened before the page listened is read from the flag', 'camera', '420x620', cam_pre.replace('permFailed: false', 'permFailed: true'), cam_common + r"""
    await until(() => !noDevice.classList.contains('hidden'), 100);
    if (noDevice.classList.contains('hidden')) errs.push('cam4b: the flag was not asked for');
    if (!startBtn.disabled) errs.push('cam4b: Start is enabled without a handler');
""")
    failed += ar_probe('ocrconv', 'recording dialog: a job-tagged progress tick from the video editor does not move the converting status', 'index', '1000x780', '<script>window.__SEED_SETTINGS__ = { ui_texts: { recFormat: "webm" } };</script>\n', r"""
    await bootReady();
    const $ = (id) => document.getElementById(id);
    window.__STUB_DELAY_MS__ = { convert_recording: 900 };
    window.__FIRE__('recording-captured', { path: 'C:/fake/raw.mp4' });
    await until(() => visible($('rec-modal')) && /Converting/.test($('rec-modal-status').textContent), 60);
    window.__FIRE__('recording-convert-progress', { ms: 3200 });
    await sleep(60);
    if (!$('rec-modal-status').textContent.includes('3s')) errs.push('ocrconv: fixture: an untagged tick did not reach the status, got ' + JSON.stringify($('rec-modal-status').textContent));
    window.__FIRE__('recording-convert-progress', { job: 'export', ms: 41000 });
    await sleep(60);
    if ($('rec-modal-status').textContent.includes('41s')) errs.push('ocrconv: the editor export tick moved the converting status: ' + JSON.stringify($('rec-modal-status').textContent));
""")
    failed += ar_probe('ocridx', 'read existing pictures: a machine without a recognition language gets the language toast, not a raw error', 'index', '1000x780', '<script>window.__SEED_SETTINGS__ = { ui_flags: { ocrIndex: true } };</script>\n', r"""
    await bootReady();
    RESULTS.ocr_index_backfill = () => { throw 'ocr-no-language'; };
    document.getElementById('gear').click();
    await sleep(200);
    document.getElementById('expert-open').click();
    await sleep(300);
    let btn = null;
    for (const tb of document.querySelectorAll('#expert-tabs-bar .expert-tab')) {
      tb.click(); await sleep(80);
      btn = document.querySelector('#expert-flags [data-action="ocr-index-backfill"]');
      if (btn) break;
    }
    if (!btn) { errs.push('ocridx: fixture: the read-existing-pictures button was not found'); }
    else {
      btn.click();
      await sleep(200);
      const toastEl = document.getElementById('toast');
      const act = toastEl && toastEl.querySelector('.toast-btn');
      if (!act || !/language/i.test(act.textContent)) errs.push('ocridx: no language action on the failure toast, got ' + JSON.stringify(toastEl && toastEl.textContent));
      if (toastEl && /^ocr-no-language/.test(toastEl.textContent.trim())) errs.push('ocridx: the raw error key is shown');
    }
""")
    failed += ar_probe('capmenu1', 'screenshot right-click menu: Take screenshot is the first entry and runs the left-click action', 'index', '1000x780', '', r"""
    await bootReady();
    const snip = document.getElementById('snip-btn');
    const pop = document.querySelector('.open-editor-pop');
    const firstShown = () => [...pop.children].find((c) => !c.classList.contains('hidden'));
    window.__SMOKE_ARGS__ = [];
    snip.dispatchEvent(new MouseEvent('contextmenu', { bubbles: true, cancelable: true, button: 2 }));
    await sleep(200);
    const item = document.getElementById('capture-now-item');
    if (!visible(pop)) errs.push('capmenu1: the menu did not open');
    else if (firstShown() !== item) errs.push('capmenu1: the first entry is ' + (firstShown() && firstShown().id));
    else {
      if (item.textContent.trim() !== 'Take screenshot') errs.push('capmenu1: the entry reads ' + item.textContent.trim());
      const sep = item.nextElementSibling;
      if (!sep || !sep.classList.contains('ctx-sep') || !visible(sep)) errs.push('capmenu1: no separator below the entry');
      item.click();
      await until(() => callsFor('open_snip').length > 0, 40);
      if (callsFor('open_snip').length !== 1) errs.push('capmenu1: the entry made ' + callsFor('open_snip').length + ' open_snip calls');
      if (visible(pop)) errs.push('capmenu1: the menu stayed open after the entry');
    }
    const viaMenu = JSON.stringify(callsFor('open_snip')[0]);
    window.__SMOKE_ARGS__ = [];
    snip.click();
    await until(() => callsFor('open_snip').length > 0, 40);
    if (callsFor('open_snip').length !== 1 || JSON.stringify(callsFor('open_snip')[0]) !== viaMenu) errs.push('capmenu1: the left click did not make the same call');
    if (callsFor('set_snip_mode').length) errs.push('capmenu1: the screenshot action armed a capture mode');
    // The other menus do not carry the entry: the library's own open-in-editor menu has none either.
    document.getElementById('record-btn').dispatchEvent(new MouseEvent('contextmenu', { bubbles: true, cancelable: true, button: 2 }));
    await sleep(200);
    if (item.textContent.trim() === 'Take screenshot') errs.push('capmenu1: the record menu shows Take screenshot');
    if (!/Right-click: take one/.test(snip.title)) errs.push('capmenu1: tooltip is ' + JSON.stringify(snip.title));
""")
    failed += ar_probe('capmenu2', 'record right-click menu: Start recording is the first entry and runs the left-click action, Stop recording while one runs', 'index', '1000x780', '', r"""
    await bootReady();
    const rec = document.getElementById('record-btn');
    const pop = document.querySelector('.open-editor-pop');
    const item = document.getElementById('capture-now-item');
    const firstShown = () => [...pop.children].find((c) => !c.classList.contains('hidden'));
    const openMenu = async () => { rec.dispatchEvent(new MouseEvent('contextmenu', { bubbles: true, cancelable: true, button: 2 })); await sleep(200); };
    window.__SMOKE_ARGS__ = [];
    await openMenu();
    if (!visible(pop)) errs.push('capmenu2: the menu did not open');
    else if (firstShown() !== item) errs.push('capmenu2: the first entry is ' + (firstShown() && firstShown().id));
    else {
      if (item.textContent.trim() !== 'Start recording') errs.push('capmenu2: the idle entry reads ' + item.textContent.trim());
      const sep = item.nextElementSibling;
      if (!sep || !sep.classList.contains('ctx-sep') || !visible(sep)) errs.push('capmenu2: no separator below the entry');
      item.click();
      await until(() => callsFor('open_recorder').length > 0, 40);
      if (callsFor('open_recorder').length !== 1) errs.push('capmenu2: the entry made ' + callsFor('open_recorder').length + ' open_recorder calls');
      if (visible(pop)) errs.push('capmenu2: the menu stayed open after the entry');
    }
    window.__SMOKE_ARGS__ = [];
    rec.click();
    await until(() => callsFor('open_recorder').length > 0, 40);
    if (callsFor('open_recorder').length !== 1) errs.push('capmenu2: the left click made ' + callsFor('open_recorder').length + ' open_recorder calls');
    // A running recording: the same entry stops it, like the left click does.
    RESULTS.recording_status = () => ({ paused: false });
    rec.classList.add('is-recording');
    window.__SMOKE_ARGS__ = [];
    await openMenu();
    if (item.textContent.trim() !== 'Stop recording') errs.push('capmenu2: the running entry reads ' + item.textContent.trim());
    item.click();
    await until(() => callsFor('stop_recording').length > 0, 40);
    if (callsFor('stop_recording').length !== 1) errs.push('capmenu2: the running entry made ' + callsFor('stop_recording').length + ' stop_recording calls');
    if (callsFor('open_recorder').length) errs.push('capmenu2: the running entry started a second recording');
    rec.classList.remove('is-recording');
    if (!/Right-click: start,/.test(rec.title)) errs.push('capmenu2: tooltip is ' + JSON.stringify(rec.title));
""")
    failed += ar_probe('ocrmenu1', 'text recognition right-click menu: screenshot and file entries without a clipboard picture, arrows move, Escape closes, the screenshot entry is the left click', 'index', '1000x780', '', r"""
    await bootReady();
    const btn = document.getElementById('ocr-btn');
    const pop = document.querySelector('.ocr-menu-pop');
    const items = () => [...pop.querySelectorAll('button[role="menuitem"]')].filter((b) => !b.classList.contains('hidden'));
    const key = (k, target) => (target || document.activeElement).dispatchEvent(new KeyboardEvent('keydown', { key: k, bubbles: true, cancelable: true }));
    const open = async () => { btn.dispatchEvent(new MouseEvent('contextmenu', { bubbles: true, cancelable: true, button: 2 })); await sleep(250); };
    await open();
    if (!pop || !visible(pop)) errs.push('ocrmenu1: the menu did not open');
    else {
      const labels = items().map((b) => b.textContent.trim());
      if (labels.join('|') !== 'From a screenshot|From a file…') errs.push('ocrmenu1: entries are ' + JSON.stringify(labels));
      if (callsFor('pick_file_path').length) errs.push('ocrmenu1: the right click opened the file picker directly');
      if (!pop.classList.contains('ctx')) errs.push('ocrmenu1: the menu is not a ctx popover');
      const r = pop.getBoundingClientRect();
      if (r.left < 0 || r.top < 0 || r.right > innerWidth || r.bottom > innerHeight) errs.push('ocrmenu1: the menu leaves the window');
      if (document.activeElement !== items()[0]) errs.push('ocrmenu1: the first entry has no focus');
      key('ArrowDown');
      if (document.activeElement !== items()[1]) errs.push('ocrmenu1: ArrowDown did not move to the second entry');
      key('ArrowDown');
      if (document.activeElement !== items()[0]) errs.push('ocrmenu1: ArrowDown did not wrap to the first entry');
      key('ArrowUp');
      if (document.activeElement !== items()[1]) errs.push('ocrmenu1: ArrowUp did not wrap to the last entry');
      key('Escape', document.body);
      await sleep(100);
      if (visible(pop)) errs.push('ocrmenu1: Escape did not close the menu');
    }
    await open();
    document.body.dispatchEvent(new PointerEvent('pointerdown', { bubbles: true, button: 0 }));
    await sleep(100);
    if (visible(pop)) errs.push('ocrmenu1: a click outside did not close the menu');
    // The screenshot entry does what the left click does.
    window.__SMOKE_ARGS__ = [];
    btn.click();
    await until(() => callsFor('open_snip').length > 0, 40);
    const left = JSON.stringify(window.__SMOKE_ARGS__);
    window.__SMOKE_ARGS__ = [];
    await open();
    document.getElementById('ocr-menu-shot').click();
    await until(() => callsFor('open_snip').length > 0, 40);
    if (visible(pop)) errs.push('ocrmenu1: the menu stayed open after the screenshot entry');
    const viaMenu = JSON.stringify(window.__SMOKE_ARGS__.filter(([c]) => c !== 'get_clipboard_image'));
    if (viaMenu !== left) errs.push('ocrmenu1: the screenshot entry made ' + viaMenu + ' instead of ' + left);
    if (!callsFor('set_snip_mode').some((a) => a && a.mode === 'ocr')) errs.push('ocrmenu1: the screenshot entry did not arm text recognition');
    if (!/Right-click: from a screenshot, a file or the clipboard/.test(btn.title)) errs.push('ocrmenu1: tooltip is ' + JSON.stringify(btn.title));
""")
    failed += ar_probe('ocrmenu2', 'text recognition right-click menu: a clipboard picture adds a third entry that reads it directly with the crop step off', 'index', '1000x780',
                       '<script>window.__SEED_SETTINGS__ = { ui_flags: { ocrCropFirst: false } };</script>\n', r"""
    await bootReady();
    const btn = document.getElementById('ocr-btn');
    const pop = document.querySelector('.ocr-menu-pop');
    const items = () => [...pop.querySelectorAll('button[role="menuitem"]')].filter((b) => !b.classList.contains('hidden'));
    const CLIP = 'data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8BQDwAEhQGAhKmMIQAAAABJRU5ErkJggg==';
    RESULTS.get_clipboard_image = () => CLIP;
    RESULTS.ocr_image_data = () => ({ text: 'clipboard words', lang: 'en-US' });
    window.__SMOKE_ARGS__ = [];
    btn.dispatchEvent(new MouseEvent('contextmenu', { bubbles: true, cancelable: true, button: 2 }));
    await sleep(300);
    const labels = items().map((b) => b.textContent.trim());
    if (labels.join('|') !== 'From a screenshot|From a file…|From the clipboard') errs.push('ocrmenu2: entries are ' + JSON.stringify(labels));
    else {
      document.getElementById('ocr-menu-clip').click();
      await until(() => callsFor('ocr_image_data').length > 0, 40);
      const call = callsFor('ocr_image_data')[0];
      if (!call || call.dataUrl !== CLIP) errs.push('ocrmenu2: ocr_image_data got ' + JSON.stringify(call && call.dataUrl));
      if (call && !('lang' in call)) errs.push('ocrmenu2: the recognition settings were not passed');
      await sleep(300);
      if (visible(pop)) errs.push('ocrmenu2: the menu stayed open');
      if (document.getElementById('ocr-result-text').value !== 'clipboard words') errs.push('ocrmenu2: result is ' + JSON.stringify(document.getElementById('ocr-result-text').value));
    }
    document.getElementById('ocr-modal-close').click();
    await sleep(200);
    // A failing read is told through the OCR error toast, not left silent.
    RESULTS.ocr_image_data = () => { throw 'ocr-no-language'; };
    btn.dispatchEvent(new MouseEvent('contextmenu', { bubbles: true, cancelable: true, button: 2 }));
    await sleep(300);
    document.getElementById('ocr-menu-clip').click();
    await sleep(500);
    const toastEl = document.getElementById('toast');
    if (!toastEl || /^ocr-no-language/.test(toastEl.textContent.trim()) || !toastEl.textContent.trim()) errs.push('ocrmenu2: a failed read gave no readable notice: ' + JSON.stringify(toastEl && toastEl.textContent));
    // No picture on the clipboard: the entry is gone again.
    RESULTS.get_clipboard_image = () => null;
    btn.dispatchEvent(new MouseEvent('contextmenu', { bubbles: true, cancelable: true, button: 2 }));
    await sleep(300);
    if (items().length !== 2) errs.push('ocrmenu2: ' + items().length + ' entries after the clipboard was emptied');
""")
    failed += ar_probe('filectx1', 'attach file right-click: a clipboard picture opens the picture dialog, an empty clipboard opens the file picker without a notice', 'index', '1000x780', '', r"""
    await bootReady();
    const btn = document.getElementById('file-btn');
    const ctx = () => btn.dispatchEvent(new MouseEvent('contextmenu', { bubbles: true, cancelable: true, button: 2 }));
    const toastEl = document.getElementById('toast');
    RESULTS.get_clipboard_image = () => 'data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8BQDwAEhQGAhKmMIQAAAABJRU5ErkJggg==';
    window.__SMOKE_ARGS__ = [];
    ctx();
    await sleep(500);
    if (callsFor('pick_file_path').length) errs.push('filectx1: a clipboard picture still opened the file picker');
    if (!visible(document.getElementById('modal'))) errs.push('filectx1: the clipboard picture did not open the dialog');
    document.getElementById('modal-cancel').click();
    await sleep(300);
    RESULTS.get_clipboard_image = () => null;
    window.__SMOKE_ARGS__ = [];
    ctx();
    await until(() => callsFor('pick_file_path').length > 0, 40);
    await sleep(300);
    if (callsFor('pick_file_path').length !== 1) errs.push('filectx1: the empty clipboard made ' + callsFor('pick_file_path').length + ' picker calls');
    if (visible(toastEl) && toastEl.textContent.trim()) errs.push('filectx1: a notice appeared: ' + JSON.stringify(toastEl.textContent));
    if (!/Right-click: from the clipboard, else pick a file/.test(btn.title)) errs.push('filectx1: tooltip is ' + JSON.stringify(btn.title));
""")
    failed += ar_probe('ocrpick', 'text recognition from a file: the picker is limited to image files', 'index', '1000x780', '', r"""
    await bootReady();
    const btn = document.getElementById('ocr-btn');
    if (!btn) { errs.push('ocrpick: fixture: no ocr button'); }
    else {
      btn.dispatchEvent(new MouseEvent('contextmenu', { bubbles: true, cancelable: true, button: 2 }));
      await until(() => visible(document.getElementById('ocr-menu-file').parentElement), 40);
      document.getElementById('ocr-menu-file').click();
      await until(() => callsFor('pick_file_path').length > 0, 40);
      const a = callsFor('pick_file_path')[0];
      if (!a) errs.push('ocrpick: the picker was not opened');
      else if (!a || a.imagesOnly !== true) errs.push('ocrpick: the picker is not limited to images: ' + JSON.stringify(a));
    }
""")
    failed += ar_probe('xcols', 'library columns: a narrow list drops columns instead of squeezing rows', 'index', '880x600', '<script>window.__SEED_SETTINGS__ = { ui_values: { libraryCols: 4 } };</script>\n', r"""
    // xcols: the column cap is a ceiling, a column never gets narrower than its floor
    await bootReady();
    document.getElementById('library-btn').click(); await sleep(500);
    const rows = [...document.querySelectorAll('#library-list .lib-item')];
    if (rows.length < 4) errs.push('xcols: fixture: the library shows fewer than 4 rows');
    else {
      const lefts = new Set(rows.map((r) => Math.round(r.getBoundingClientRect().left)));
      if (lefts.size > 2) errs.push('xcols: ' + lefts.size + ' columns at 880 px, expected at most 2');
      const narrow = rows.filter((r) => r.getBoundingClientRect().width < 319);
      if (narrow.length) errs.push('xcols: ' + narrow.length + ' rows narrower than 320 px');
      const cssCols = getComputedStyle(document.getElementById('library-list')).getPropertyValue('--lib-cols').trim();
      if (cssCols !== '4') errs.push('xcols: --lib-cols is ' + cssCols + ', the setting no longer reaches CSS');
    }
""")
    failed += findings_snip_edit.run(browser, tmp)
    failed += findings_snip_close.run(browser, tmp)
    failed += findings_settings.run(browser, tmp)
    failed += findings_snip_tools.run(browser, tmp)
    return failed
