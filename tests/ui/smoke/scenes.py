"""The large movements leave the page as it was: nothing of an old page, a travelling tile or the
drop folder stays behind, however fast one follows the other, and none of it takes a press. A
dropped tile glides on from where it was held. The
second boot runs with reduced motion, where nothing of all this may appear, the third one starts
into the tray, where the tiles rise once the window is first shown and never again."""
from .arprobe import make_ar_probe

BODY = r"""
    await bootReady();
    const ed = await import('./editorSession.js');
    const sc = await import('./scenes.js');
    const df = await import('./dropFolder.js');
    const MOTION = %s;
    const say = (ok, text) => { if (!ok) errs.push('%s: ' + text); };
    const left = () => document.querySelectorAll('.page-leaving, .tile-growth, .drop-folder').length;
    const views = () => [...document.querySelectorAll('.view-btn')];
    await sleep(700);
    const grid = document.getElementById('grid');
    const home = grid.querySelectorAll('.tile').length;

    views()[1].click();
    await sleep(20);
    const ghost = document.querySelector('.page-leaving');
    say(!!ghost === MOTION, 'the old view ' + (MOTION ? 'does not leave' : 'moves without motion'));
    const at = grid.parentElement.getBoundingClientRect(); // the grid itself is still on its way
    const hit = document.elementFromPoint(at.left + 60, at.top + 60);
    say(hit && !hit.closest('.page-leaving'), 'the leaving view takes the press: ' + (hit && hit.className) + ' at ' + at.left + ',' + at.top);
    if (ghost) say(ghost.inert && !ghost.id && ghost.querySelector('.tile'), 'the leaving view is empty or within reach');
    for (const i of [0, 1, 0]) { views()[i].click(); await sleep(40); }
    say(document.querySelectorAll('.page-leaving').length <= 1, 'fast switching piles up old views');
    await sleep(1500); // virtual time gives no frames: the timer ends each movement
    say(!left(), 'an old view stays behind');
    say(grid.querySelectorAll('.tile').length === home, 'the first view did not come back whole');

    const tile = grid.querySelector('.tile[data-id]');
    const film = document.createElement('video');
    film.src = 'none.mp4';
    film.autoplay = true;
    tile.append(film);
    const dialog = document.querySelector('#modal > .modal');
    await ed.editPrompt(tile.dataset.id);
    say(!!document.querySelector('.tile-growth') === MOTION, 'the tile ' + (MOTION ? 'does not grow' : 'grows without motion'));
    say(!!document.activeElement.closest('#modal'), 'the editor has no focus while it opens');
    ed.closeModal();
    say(getComputedStyle(dialog).opacity === '1' || !MOTION, 'the closing dialog is gone before the sheet covers it');
    say(!document.querySelector('.tile-growth video[src], .tile-growth video[autoplay]'), 'the travelling tile plays its video again');
    say(document.querySelectorAll('.tile-growth').length === (MOTION ? 1 : 0), 'closing while opening leaves a second sheet');
    await sleep(1500); // virtual time gives no frames: the timer ends each movement
    say(!left() && !visible(document.getElementById('modal')), 'the closed editor leaves something behind');
    await ed.editPrompt(tile.dataset.id);
    await sleep(1500); // virtual time gives no frames: the timer ends each movement
    say(!left() && dialog.getAnimations().length === 0, 'the open editor is still held by its movement');
    ed.closeModal();
    await sleep(1500); // virtual time gives no frames: the timer ends each movement

    const frame = document.querySelector('#settings > .modal');
    document.getElementById('gear').click();
    await sleep(500);
    document.getAnimations().forEach((a) => a.finish()); // no frames either: the dialog stands open now
    const pages = ['settings-main', 'settings-expert', 'settings-backup'].map((id) => document.getElementById(id));
    for (const id of ['expert-open', 'expert-back', 'settings-backup-btn', 'expert-back', 'expert-open']) {
      document.getElementById(id).click();
      await sleep(40);
    }
    say(pages[0].inert === MOTION, 'the leaving settings page is ' + (MOTION ? 'within reach' : 'held without motion'));
    await sleep(1500); // virtual time gives no frames: the timer ends each movement
    say(pages.filter((p) => p.offsetWidth).length === 1 && pages[1].offsetWidth > 0, 'not exactly the expert page is shown');
    say(pages.every((p) => !p.inert && p.style.position === ''), 'a settings page keeps the marks of its movement');
    say(frame.style.position === '' && frame.style.overflowY === '', 'the settings dialog keeps the marks of a movement');
    // A page that is still fetching keeps the dialog's size instead of folding it up first.
    document.getElementById('expert-back').click();
    await sleep(1500);
    for (const id of ['settings-backup-btn', 'settings-stats-btn']) {
      const before = frame.offsetHeight;
      let least = before;
      document.getElementById(id).click();
      for (let i = 0; i < 30; i++) { least = Math.min(least, frame.offsetHeight); await sleep(10); }
      say(!MOTION || least >= before - 1, id + ': the dialog folds up to ' + least + ' of ' + before + ' before the page is there');
      await sleep(1500);
      say(!frame.classList.contains('resizing') && frame.style.height === '' && frame.style.minHeight === '', id + ': the dialog keeps a held size');
      document.getElementById('expert-back').click();
      await sleep(1500);
    }
    document.getElementById('expert-open').click();
    await sleep(1500);
    const rows = document.getElementById('expert-flags');
    // Two tabs that both fill the window leave the dialog as it is: take the first that does not.
    for (let i = 1; i < document.querySelectorAll('#expert-tabs-bar .expert-tab').length; i++) {
      document.querySelectorAll('#expert-tabs-bar .expert-tab')[i].click();
      await sleep(40);
      if (!MOTION || frame.classList.contains('resizing')) break;
      await sleep(1500);
    }
    if (MOTION) {
      say(frame.classList.contains('resizing'), 'the chosen expert tab does not change the size of the dialog: nothing is tested');
      say(rows.style.height !== '', 'the expert page is laid out anew in every frame of the resize');
    }
    await sleep(1500); // virtual time gives no frames: the timer ends each movement
    say(!left(), 'an old expert tab stays behind');
    say(rows.style.height === '' && rows.style.width === '', 'the expert page keeps a held size');

    df.folderFollows(5, 5);
    say(document.querySelectorAll('.drop-folder').length === (MOTION ? 1 : 0), 'the drop folder ' + (MOTION ? 'is missing' : 'shows without motion'));
    df.folderTakes(200, 200);
    await sleep(900);
    say(!left(), 'the drop folder stays after a drop');
    df.folderFollows(5, 5);
    df.folderLeaves();
    await sleep(400);
    say(!left(), 'the drop folder stays after the file left');
    say(!sc.fadePending(), 'a theme change is still waiting');
"""

# Classic script, so it runs before the app's own modules: the backend answers that the window
# stays in the tray, as it does after a start with --minimized.
TRAY = r"""
    const real = window.__TAURI__.core.invoke;
    window.__TAURI__.core.invoke = window.__TAURI__.invoke = async (cmd, args, opts) => {
      const res = await real(cmd, args, opts);
      return cmd === 'show_main_window' ? false : res;
    };
    await bootReady();
    const tiles = [...document.querySelectorAll('#grid .cell > .tile')];
    const rising = () => tiles.filter((el) => el.getAnimations().some((a) => a.effect.getKeyframes().some((k) => k.translate))).length;
    const say = (ok, text) => { if (!ok) errs.push('scn03: ' + text); };
    await until(() => (window.__SMOKE_CALLS__ || []).includes('show_main_window'));
    await sleep(200);
    say(tiles.length > 1, 'no tiles to rise');
    say(!rising() && tiles.every((el) => getComputedStyle(el).opacity === '1'), 'the hidden window plays or holds its rise');
    window.__FIRE__('main-showing');
    say(rising() === tiles.length, 'the first show raises ' + rising() + ' of ' + tiles.length + ' tiles');
    for (const el of tiles) el.getAnimations().forEach((a) => a.finish()); // virtual time holds them still
    say(!rising() && tiles.every((el) => getComputedStyle(el).opacity === '1'), 'a tile is still held after its rise');
    window.__FIRE__('main-showing');
    window.dispatchEvent(new Event('focus'));
    say(!rising(), 'the tiles rise again at a later show');
"""

MENUS = r"""
    await bootReady();
    const { placePopover } = await import('./popover.js');
    const say = (ok, text) => { if (!ok) errs.push('scn04: ' + text); };
    const el = document.createElement('div');
    el.className = 'ctx hidden';
    el.innerHTML = '<button>One</button>'.repeat(5);
    document.body.append(el);
    const settle = () => el.getAnimations().forEach((a) => a.finish());
    const rolled = () => Number(getComputedStyle(el).getPropertyValue('--rolled'));
    for (const [y, up] of [[80, '0'], [innerHeight - 60, '1']]) {
      await sleep(50);
      placePopover(el, { left: 200, right: 240, top: y, bottom: y + 30 });
      say(el.style.getPropertyValue('--roll-up') === up, 'the menu at ' + y + ' unrolls the wrong way');
      say(rolled() > 0.9 && getComputedStyle(el).opacity === '1', 'the menu does not start rolled in and solid: ' + rolled());
      settle();
      say(rolled() === 0 && !getComputedStyle(el).clipPath.includes('100%'), 'the open menu stays clipped');
      el.classList.add('hidden');
      say(getComputedStyle(el).display !== 'none', 'the menu is gone before it rolled in');
      settle();
      say(getComputedStyle(el).display === 'none', 'the closed menu stays');
    }
    el.remove();
    const gear = document.querySelector('#gear > svg');
    const turn = () => { gear.getAnimations().forEach((a) => a.finish()); return getComputedStyle(gear).rotate; };
    document.getElementById('gear').click();
    say(turn() === '90deg', 'the gear does not turn with the settings: ' + turn());
    document.getElementById('settings-close').click();
    say(turn() === 'none', 'the gear does not turn back: ' + turn());
"""

LICENSES = r"""
    await bootReady();
    const say = (ok, text) => { if (!ok) errs.push('scn05: ' + text); };
    document.getElementById('gear').click();
    document.getElementById('about-btn').click();
    await sleep(300);
    const head = document.getElementById('about-licenses');
    const list = document.getElementById('about-licenses-body');
    const box = list.closest('.about-box');
    // Virtual time gives no frames: every movement is brought to its end, and told so, by hand.
    const settle = () => {
      const all = document.getAnimations();
      all.forEach((a) => a.finish()); // all of them first: finishing a cancelled one would revive it
      all.forEach((a) => a.onfinish?.());
    };
    const restsAt = async (done) => { for (let i = 0; i < 60 && !done(); i++) { settle(); await sleep(50); } return done(); };
    const still = () => !box.getAnimations({ subtree: true }).length;
    const shown = () => getComputedStyle(list).display !== 'none';
    settle();
    const narrow = box.offsetWidth;
    head.click();
    const wide = box.offsetWidth;
    say(wide > narrow, 'the dialog is not wide at once as the list opens: ' + narrow + ' to ' + wide);
    await sleep(20);
    say(await restsAt(still), 'the opening list never comes to rest');
    head.click();
    await sleep(20);
    say(shown(), 'the list is gone before it rolled up');
    say(box.offsetWidth === wide, 'the dialog narrows to ' + box.offsetWidth + ' of ' + wide + ' while the list still shows');
    say(await restsAt(() => !shown() && box.offsetWidth === narrow), 'the closed list leaves the dialog at ' + box.offsetWidth + ' instead of ' + narrow);
    head.click();
    await sleep(20);
    say(await restsAt(still), 'the list opened again never comes to rest');
    head.click();
    await sleep(20);
    head.click();
    await sleep(20);
    say(await restsAt(still) && shown() && box.offsetWidth === wide, 'a list opened again on its way does not stay wide: ' + box.offsetWidth);
"""

ROWS = r"""
    await bootReady();
    const { settings } = await import('./core.js');
    const { dropdownRow, selectRow, valueRow } = await import('./expertMenuRows.js');
    const { modal } = await import('./core.js');
    const say = (ok, text) => { if (!ok) errs.push('scn06: ' + text); };
    // A focus or hover transition is no fold.
    const moves = (el) => el.getAnimations({ subtree: true }).some((a) => !(a instanceof CSSTransition));
    const settle = () => {
      const all = document.getAnimations();
      all.forEach((a) => a.finish());
      all.forEach((a) => a.onfinish?.());
    };
    const rests = async () => { for (let i = 0; i < 10; i++) { settle(); await sleep(20); } };
    const painted = (el) => getComputedStyle(el).display !== 'none';
    // Both ways: the class says at once what holds, the row itself is still on its way.
    const both = async (name, row, shows, change) => {
      for (const want of [false, true]) {
        change(want);
        await sleep(20);
        say(row.classList.contains('hidden') === !want, name + ': the row is not ' + (want ? 'shown' : 'hidden'));
        say(painted(row) && moves(shows), name + ': the row ' + (want ? 'pops in' : 'is gone at once'));
        await rests();
        say(painted(row) === want && !moves(shows), name + ': the row is not at rest ' + (want ? 'open' : 'closed'));
      }
    };
    document.getElementById('gear').click();
    await sleep(300);
    const auto = document.getElementById('opt-autostart');
    const startmin = document.getElementById('opt-startmin').closest('.field');
    if (!auto.checked) auto.click();
    await rests();
    await both('autostart', startmin, startmin, (on) => { if (auto.checked !== on) auto.click(); });

    const host = document.createElement('div');
    document.getElementById('settings-main').append(host);
    const choose = (row, value) => {
      const sel = row.querySelector('select');
      sel.value = value;
      sel.dispatchEvent(new Event('change', { bubbles: true }));
    };
    settings.ui_texts = { ...(settings.ui_texts || {}), screenshotFormat: 'jpeg', voiceEngine: 'whisper' };
    document.querySelectorAll('[data-setting-row="snipSaveQuality"], [data-setting-row="voiceMic"]').forEach((el) => el.remove());
    const format = dropdownRow('screenshotFormat');
    const quality = valueRow('snipSaveQuality');
    const engine = dropdownRow('voiceEngine');
    const mic = dropdownRow('voiceMic');
    const keep = selectRow('trashRetentionDays');
    host.append(format, quality, engine, mic, keep);
    say(painted(quality) && painted(mic) && !moves(host), 'a row that is only drawn moves');
    await both('screenshot format', quality, quality, (on) => choose(format, on ? 'jpeg' : 'png'));
    const other = [...engine.querySelector('select').options].find((o) => o.value !== 'whisper').value;
    await both('voice engine', mic, mic, (on) => choose(engine, on ? 'whisper' : other));
    const num = keep.querySelector('.expert-num');
    choose(keep, 'custom');
    await rests();
    choose(keep, keep.querySelector('option').value);
    await rests();
    say(!painted(num), 'the number field stays after a preset is chosen');
    choose(keep, 'custom');
    say(document.activeElement === num, 'the number field gets no focus');
    await sleep(20);
    say(painted(num) && moves(keep), 'the number field pops in');
    await rests();
    host.remove();
    document.getElementById('settings-close').click();
    await rests();

    // The quick menu of the dictation button: its rows fold, and it stays at that button.
    const flagsBefore = settings.ui_flags;
    settings.ui_flags = { ...(settings.ui_flags || {}), voice: true, voiceAutoStop: true };
    settings.ui_texts.voiceEngine = 'whisper';
    const button = document.getElementById('voice-btn');
    const pop = document.querySelector('.voice-pop');
    const part = (sel) => pop.querySelector(sel);
    const row = (key) => part('[data-setting-row="' + key + '"]');
    const ENGINE = ['[data-setting-row="voiceMic"]', '.voice-pop-models', '[data-setting-row="whisperGpu"]'];
    const open = async () => {
      button.dispatchEvent(new MouseEvent('contextmenu', { bubbles: true, cancelable: true }));
      await sleep(600);
      await rests();
    };
    const engineTo = (value) => choose(row('voiceEngine'), value);
    const stopSwitch = () => row('voiceAutoStop').querySelector('input.switch');
    await open();
    const online = [...row('voiceEngine').querySelector('select').options].find((o) => o.value !== 'whisper').value;
    const box = () => pop.getBoundingClientRect();
    const above = pop.style.getPropertyValue('--roll-up') === '1';
    say(above, 'quick menu: it does not stand above its button, the place checks below prove nothing');
    const edge = box().bottom;
    const inPlace = (name) => say(Math.abs(box().bottom - edge) < 2 && box().top >= 0 && box().bottom <= button.getBoundingClientRect().top,
      name + ': the menu left its place, ' + Math.round(box().top) + ' to ' + Math.round(box().bottom) + ', edge ' + Math.round(edge));
    const fold = async (name, sels, change) => {
      for (const want of [false, true]) {
        const tall = pop.offsetHeight;
        change(want);
        await sleep(20);
        for (const sel of sels) {
          const el = part(sel);
          say(el.classList.contains('hidden') === !want, name + ': ' + sel + ' is not ' + (want ? 'shown' : 'hidden'));
          say(painted(el) && moves(el), name + ': ' + sel + (want ? ' pops in' : ' is gone at once'));
        }
        await rests();
        for (const sel of sels) {
          const el = part(sel);
          say(painted(el) === want && !moves(el), name + ': ' + sel + ' is not at rest ' + (want ? 'open' : 'closed'));
        }
        say(sels[0] === '.voice-pop-models' || (want ? pop.offsetHeight > tall : pop.offsetHeight < tall), name + ': the height stays ' + tall);
        inPlace(name + (want ? ' open' : ' closed'));
      }
    };
    await fold('quick menu engine', ENGINE, (on) => engineTo(on ? 'whisper' : online));
    await fold('quick menu stop by silence', ['[data-setting-row="voiceAutoStopSec"]'],
      (on) => { if (stopSwitch().checked !== on) stopSwitch().click(); });

    // A reset draws the rows anew; what comes or goes with it still folds.
    engineTo(online);
    await rests();
    row('voiceEngine').querySelector('.expert-row-reset').click();
    await sleep(20);
    say(!row('voiceMic').classList.contains('hidden') && painted(row('voiceMic')) && moves(row('voiceMic')), 'quick menu reset: the rows pop in');
    await rests();
    say(painted(row('voiceMic')) && row('voiceEngine').querySelector('select').value === 'whisper', 'quick menu reset: the rows stay away');
    inPlace('quick menu reset');

    // Pressed again while the row is on its way: the last press holds.
    for (const presses of [3, 2]) {
      const was = stopSwitch().checked;
      for (let i = 0; i < presses; i++) { stopSwitch().click(); await sleep(20); }
      await rests();
      const secs = row('voiceAutoStopSec');
      say(stopSwitch().checked === (was !== (presses % 2 === 1)) && painted(secs) === stopSwitch().checked && !moves(pop),
        'quick menu: ' + presses + ' quick presses end wrong');
      inPlace('quick menu after quick presses');
    }

    // A refused write turns the switch back, and the row follows it.
    if (!stopSwitch().checked) { stopSwitch().click(); await rests(); }
    window.__FLAG_WRITE_FAIL__ = true;
    stopSwitch().click();
    await sleep(100);
    await rests();
    window.__FLAG_WRITE_FAIL__ = false;
    say(stopSwitch().checked && painted(row('voiceAutoStopSec')), 'quick menu: after a refused write the row does not match its switch');

    // Without animations the end state is there at once.
    document.body.classList.add('noflag-animations');
    engineTo(online);
    await sleep(20);
    say(!painted(row('voiceMic')) && !painted(part('.voice-pop-models')) && !moves(pop), 'quick menu without motion: the rows are not gone at once');
    inPlace('quick menu without motion');
    engineTo('whisper');
    await sleep(20);
    say(painted(row('voiceMic')) && !moves(pop), 'quick menu without motion: the rows are not back at once');
    inPlace('quick menu without motion, back');
    document.body.classList.remove('noflag-animations');
    document.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true }));
    await rests();
    settings.ui_flags = flagsBefore; // the dictation button makes the editor taller than this window

    await (await import('./editorSession.js')).editPrompt(document.querySelector('#grid .tile[data-id]').dataset.id);
    await sleep(1500); // virtual time gives no frames: the timer ends the movement
    // Both ways the dialog starts from the size it had, and what stands below the text stays with it.
    const dialog = modal.root.querySelector('.modal');
    const below = document.getElementById('modal-advanced');
    const place = () => [dialog, below].map((el) => { const r = el.getBoundingClientRect(); return [r.top, r.width, el === dialog ? r.height : 0]; }).flat();
    const near = (a, b) => a.every((v, i) => Math.abs(v - b[i]) < 2);
    const size = () => dialog.offsetWidth + 'x' + dialog.offsetHeight;
    await rests();
    const plain = size();
    for (const on of [true, false]) {
      const was = place();
      modal.rotateSwitch.click();
      await sleep(2);
      if (on) say(painted(modal.rotateList) && Number(getComputedStyle(modal.rotateList).opacity) < 1, 'the rotation list pops in');
      say(near(was, place()), 'rotation ' + (on ? 'on' : 'off') + ': the dialog jumps from ' + was.map(Math.round) + ' to ' + place().map(Math.round));
      await sleep(1500);
      await rests();
      say(!dialog.classList.contains('resizing') && (size() === plain) === !on, 'rotation ' + (on ? 'on' : 'off') + ': the dialog rests at ' + size() + ', plain ' + plain);
    }
"""

# Carried tiles, scn12 with motion and scn13 without. Every drop is let go off the cell's middle, so
# a tile that jumps and one that glides differ by 30 and 20 px.
DROP = r"""
    await bootReady();
    const MOTION = %s;
    const say = (ok, text) => { if (!ok) errs.push('%s: ' + text); };
    await sleep(700);
    const grid = document.getElementById('grid');
    const ids = () => [...grid.querySelectorAll('.tile[data-id]')].map((t) => t.dataset.id);
    const free = () => [...grid.querySelectorAll('.cell')].filter((c) => !c.firstElementChild);
    const corner = (el) => { const r = el.getBoundingClientRect(); return [r.left, r.top]; };
    const rest = (cell) => { const r = cell.getBoundingClientRect(); return [r.left + cell.clientLeft, r.top + cell.clientTop]; };
    const near = (a, b) => Math.abs(a[0] - b[0]) < 2 && Math.abs(a[1] - b[1]) < 2;
    const ghost = () => document.querySelector('.drag-ghost');
    const finish = async () => { document.getAnimations().forEach((a) => a.finish()); await sleep(100); };
    const clean = (what) => say(!ghost() && !grid.querySelector('.dragging') && !document.body.classList.contains('drag-active')
      && !grid.querySelector('.drag-over'), what + ': the drag leaves something behind');
    // Holds the tile off the middle of the cell and lets go; returns where the drag picture was.
    const drop = async (id, cell) => {
      const [x, y] = centre(cell);
      await dragTo(tileEl(id), x + 30, y + 20);
      const held = corner(ghost());
      ptr('pointerup', x + 30, y + 20, window);
      return held;
    };
    // The end of a drop, read in the same task: no picture left, the tile in its new cell and
    // shown where the picture was, or at once at rest with reduced motion.
    const landed = (what, id, cell, held) => {
      const tile = tileEl(id);
      say(tile.parentElement === cell, what + ': the tile is not in its cell');
      clean(what);
      const want = MOTION ? held : rest(cell);
      say(near(corner(tile), want), what + ': the tile is at ' + corner(tile).map(Math.round) + ', not at ' + want.map(Math.round));
      say(getComputedStyle(tile).opacity === '1', what + ': the tile is dimmed');
      say(!MOTION || getComputedStyle(tile).zIndex === '5', what + ': the tile passes under its neighbours');
      say(MOTION || !tile.getAnimations().length, what + ': the tile moves with reduced motion');
    };

    const [a, b, c, d, e] = ids();
    let cell = free()[0];
    landed('drop', a, cell, await drop(a, cell));
    await finish();
    say(near(corner(tileEl(a)), rest(cell)) && !tileEl(a).getAnimations().length, 'drop: the tile does not come to rest in its cell');

    const from = tileEl(b).parentElement;
    const to = tileEl(c).parentElement;
    const before = rest(to);
    landed('swap', b, to, await drop(b, to));
    say(tileEl(c).parentElement === from, 'swap: the other tile did not take the free cell');
    say(near(corner(tileEl(c)), MOTION ? before : rest(from)), 'swap: the other tile does not set off from its old cell');
    await finish();
    say(near(corner(tileEl(b)), rest(to)) && near(corner(tileEl(c)), rest(from)), 'swap: the tiles do not come to rest');

    // Pressed while it still glides, near the far corner, and moved once the glide is over.
    cell = free()[0];
    await drop(d, cell);
    const flying = tileEl(d).getBoundingClientRect();
    const [px, py] = [flying.right - 3, flying.bottom - 3];
    ptr('pointerdown', px, py, tileEl(d));
    await finish();
    ptr('pointermove', px + 8, py - 8, tileEl(d));
    const picture = ghost().getBoundingClientRect();
    say(picture.left <= px + 8 && px + 8 <= picture.right + 1 && picture.top <= py - 8 && py - 8 <= picture.bottom + 1,
      'a drag begun during the glide: the pointer is beside the drag picture');
    const next = free()[0];
    const [nx, ny] = centre(next);
    ptr('pointermove', nx + 30, ny + 20, window);
    const held = corner(ghost());
    ptr('pointerup', nx + 30, ny + 20, window);
    landed('second drop', d, next, held);
    await finish();
    say(near(corner(tileEl(d)), rest(next)), 'second drop: the tile does not come to rest');
    say(grid.querySelectorAll('.tile[data-id="' + d + '"]').length === 1, 'second drop: the tile is there twice');

    // Onto a folder's cell without Shift: the folder is saved first and takes the cell left.
    const folder = grid.querySelector('.folder-tile');
    const spot = folder.parentElement;
    const home = tileEl(e).parentElement;
    let seen = null;
    const watch = new MutationObserver(() => {
      if (seen || tileEl(e)?.parentElement !== spot) return;
      seen = { at: corner(tileEl(e)), picture: !!ghost() };
    });
    watch.observe(grid, { childList: true, subtree: true });
    const inHand = await drop(e, spot);
    say(!!ghost() === tileEl(e).classList.contains('dragging'), 'folder cell: while the folder is saved the tile shows beside its picture');
    await sleep(400);
    watch.disconnect();
    say(!!seen && !seen.picture, 'folder cell: the tile did not take the cell, or the picture stayed');
    if (seen) say(near(seen.at, MOTION ? inHand : rest(spot)), 'folder cell: the tile is at ' + seen.at.map(Math.round) + ', held at ' + inHand.map(Math.round));
    say(folder.parentElement === home, 'folder cell: the folder did not take the cell left');
    await finish();
    say(near(corner(tileEl(e)), rest(spot)), 'folder cell: the tile does not come to rest');
    clean('folder cell');

    // The folder tile itself, onto a free cell: held until it is saved, then it glides on.
    const folderTile = () => grid.querySelector('.folder-tile');
    // The redraw builds the cells anew, so the cell is looked up by its place.
    const spare = free()[0];
    const open = () => grid.querySelector('.cell[data-col="' + spare.dataset.col + '"][data-row="' + spare.dataset.row + '"]');
    const [ox, oy] = centre(spare);
    let shown = null;
    const look = new MutationObserver(() => {
      if (shown || folderTile()?.parentElement !== open()) return;
      shown = { at: corner(folderTile()), picture: !!ghost() };
    });
    look.observe(grid, { childList: true, subtree: true });
    await dragTo(folderTile(), ox + 30, oy + 20);
    const carried = corner(ghost());
    ptr('pointerup', ox + 30, oy + 20, window);
    await sleep(60);
    const early = folderTile().parentElement === open() ? corner(folderTile()) : null;
    await sleep(400);
    look.disconnect();
    say(!!shown && !shown.picture, 'folder drop: the folder did not take the cell, or the picture stayed');
    if (MOTION && early) say(!near(early, rest(open())) || near(carried, rest(open())), 'folder drop: the folder jumps into its cell');
    await finish();
    say(near(corner(folderTile()), rest(open())), 'folder drop: the folder does not come to rest');
    clean('folder drop');

    // A refused layout: the tile is back in its old cell and nothing of the drag is left.
    const real = window.__TAURI__.core.invoke;
    let refused = false;
    window.__TAURI__.core.invoke = async (cmd, args, opts) => {
      if (cmd === 'set_layout' && !refused) { refused = true; await sleep(60); throw new Error('denied'); }
      return real(cmd, args, opts);
    };
    const id = ids()[0];
    const back = () => [tileEl(id).parentElement.dataset.col, tileEl(id).parentElement.dataset.row].join();
    const old = back();
    await drop(id, free()[0]);
    say(back() !== old, 'refused: the drop did not move the tile: nothing is tested');
    await sleep(600);
    await finish();
    say(refused && back() === old, 'refused: the tile does not return');
    say(near(corner(tileEl(id)), rest(tileEl(id).parentElement)), 'refused: the returned tile is not at rest');
    clean('refused');
    window.__TAURI__.core.invoke = real;
"""


GATES = r"""
    await bootReady();
    const { settings } = await import('./core.js');
    const { jumpToExpertSetting } = await import('./expertMenuControls.js');
    const MOTION = %s;
    const say = (ok, text) => { if (!ok) errs.push('%s: ' + text); };
    const moves = (el) => el.getAnimations({ subtree: true }).some((a) => !(a instanceof CSSTransition));
    const settle = () => {
      const all = document.getAnimations();
      all.forEach((a) => a.finish());
      all.forEach((a) => a.onfinish?.());
    };
    const rests = async () => { for (let i = 0; i < 10; i++) { settle(); await sleep(20); } };
    const painted = (el) => !!el && el.isConnected && getComputedStyle(el).display !== 'none';
    const page = document.getElementById('expert-flags');
    const row = (key) => page.querySelector('[data-setting-row="' + key + '"]');
    const toggle = (key) => row(key).querySelector('input.switch');
    const cardOf = (el) => el.closest('.expert-group');
    const open = async (key) => { jumpToExpertSetting(key, 'flags'); await sleep(400); await rests(); };
    const on = ['voice', 'voiceAutoStop', 'voicePunct', 'captureTools', 'screenshot', 'snipEditSnap', 'screenRecord', 'recStopHotkey'];
    settings.ui_flags = { ...(settings.ui_flags || {}), ...Object.fromEntries(on.map((k) => [k, true])) };

    // One switch, one row: what stays is the same element, with its focus, its text and its place.
    await open('voiceAutoStop');
    const press = toggle('voiceAutoStop');
    const secs = row('voiceAutoStopSec');
    const below = row('voiceMaxMin');
    say(painted(secs) && painted(below), 'the rows of voice input are missing');
    press.focus({ preventScroll: true });
    press.scrollIntoView({ block: 'center', behavior: 'instant' }); // what is out of sight does not move
    const scrolled = page.scrollTop;
    const place = () => below.getBoundingClientRect().top;
    const from = place();
    press.click();
    await sleep(30);
    say(row('voiceAutoStop')?.contains(press) && below.isConnected, 'the switch redraws the rows that stay');
    say(secs.isConnected === MOTION && painted(secs) === MOTION, 'the leaving row is ' + (MOTION ? 'gone at once' : 'still there'));
    if (MOTION) say(moves(cardOf(press)) && Math.abs(place() - from) < 3, 'the rows below jump by ' + Math.round(place() - from) + ' px');
    await rests();
    say(!row('voiceAutoStopSec') && !moves(page), 'the leaving row stays behind');
    say(document.activeElement === press, 'the switch loses the focus');
    say(page.scrollTop === scrolled, 'the page scrolls from ' + scrolled + ' to ' + page.scrollTop);
    const up = place();
    say(up < from - 10, 'the rows below do not move up');
    press.click();
    await sleep(30);
    const back = row('voiceAutoStopSec');
    say(painted(back) && moves(cardOf(back)) === MOTION, 'the row ' + (MOTION ? 'pops in' : 'moves without motion'));
    if (MOTION) say(Math.abs(place() - up) < 3, 'the rows below jump down by ' + Math.round(place() - up) + ' px');
    await rests();
    say(back.previousElementSibling === row('voiceAutoStop') && Math.abs(place() - from) < 1, 'the row comes back at another place');

    // Faster than the fold, both ways round.
    for (const presses of [2, 3, 4]) {
      const want = presses %% 2 ? !press.checked : press.checked;
      for (let i = 0; i < presses; i++) { press.click(); await sleep(30); }
      await rests();
      const found = page.querySelectorAll('[data-setting-row="voiceAutoStopSec"]');
      say(found.length === (want ? 1 : 0) && (!want || painted(found[0])), presses + ' fast presses: ' + found.length + ' rows, switched ' + (want ? 'on' : 'off'));
      say(press.isConnected && !page.querySelector('.unrolling, .motion-edge'), presses + ' fast presses leave a fold behind');
    }
    if (!press.checked) { press.click(); await rests(); }

    // A whole branch goes and comes back in the order of a fresh page.
    const order = () => [...cardOf(row('voice')).querySelectorAll('[data-setting-row], [data-action]')].filter(painted)
      .map((el) => el.dataset.settingRow || el.dataset.action).join();
    const whole = order();
    toggle('voice').click();
    await rests();
    say(!row('voiceInterim') && !row('voiceAutoStop'), 'the branch of a switch stays');
    toggle('voice').click();
    await rests();
    say(order() === whole, 'the branch comes back as ' + order() + ' instead of ' + whole);

    // One switch, two cards.
    await open('screenshot');
    const snap = row('snipEditSnap');
    const delay = row('snipDelayMs');
    const other = cardOf(snap);
    say(painted(snap) && painted(delay) && other !== cardOf(delay), 'the rows of two cards are missing');
    toggle('screenshot').scrollIntoView({ block: 'start', behavior: 'instant' }); // both cards in sight
    const tops = [cardOf(delay), other].map((el) => el.getBoundingClientRect().top);
    toggle('screenshot').click();
    await sleep(30);
    say(other.isConnected === MOTION && painted(snap) === MOTION && painted(delay) === MOTION, 'two cards do not fold as one');
    if (MOTION) say([cardOf(delay), other].every((el, i) => Math.abs(el.getBoundingClientRect().top - tops[i]) < 3), 'one of two cards jumps');
    await rests();
    say(!row('snipEditSnap') && !row('snipDelayMs') && !moves(page), 'a row of two cards stays behind');
    say(!other.isConnected, 'a card without rows stays');
    toggle('screenshot').click();
    await sleep(30);
    say(painted(row('snipEditSnap')) && moves(cardOf(row('snipEditSnap'))) === MOTION, 'the emptied card ' + (MOTION ? 'pops in' : 'moves without motion'));
    await rests();
    say([cardOf(row('snipDelayMs')), cardOf(row('snipEditSnap'))].every((el, i) => Math.abs(el.getBoundingClientRect().top - tops[i]) < 1), 'the emptied card comes back at another place');

    // A shortcut field under its switch.
    await open('recStopHotkey');
    const field = page.querySelector('[data-action="rec-stop-hotkey-row"]');
    say(painted(field), 'the shortcut field cannot be told from others');
    const stop = toggle('recStopHotkey');
    stop.click();
    await sleep(30);
    say(stop.isConnected && painted(field) === MOTION, 'the shortcut field ' + (MOTION ? 'is gone at once' : 'is still there'));
    await rests();
    say(!page.querySelector('[data-action="rec-stop-hotkey-row"]'), 'the shortcut field stays');
"""


FRESH = r"""
    // Every switch that shows or hides rows, off and on again: what the menu then shows is what a
    // new drawing of it would show, in every row that stayed.
    await bootReady();
    const { flagState, settings } = await import('./core.js');
    const { EXPERT_TABS, FLAG_GATES } = await import('./expertConfig.js');
    const { EXPERT_COLORS } = await import('./expertMenuLive.js');
    const { GATING_FLAGS } = await import('./expertMenuRegistry.js');
    const { expertTabIndexOf, jumpToExpertSetting } = await import('./expertMenuControls.js');
    const { renderExpert } = await import('./expertMenu.js');
    const TAG = '%s';
    const say = (ok, text) => { if (!ok) errs.push(TAG + ': ' + text); };
    const page = document.getElementById('expert-flags');
    const row = (key) => page.querySelector('[data-setting-row="' + key + '"]');
    // Text, attributes and the state of each control; numbered ids and marks of an open list are no content.
    const NOISE = ['id', 'for', 'aria-controls', 'aria-expanded', 'aria-haspopup', 'aria-activedescendant', 'data-select-picker'];
    const look = (el) => {
      const attrs = [...el.attributes].filter((a) => !NOISE.includes(a.name) && !(a.name === 'style' && !a.value))
        .map((a) => a.name + '=' + (a.name === 'class' ? [...el.classList].filter((c) => c !== 'settings-search-hit').sort().join(' ') : a.value)).sort();
      const state = 'value' in el ? [el.value, el.checked, el.disabled].join('/') : '';
      const own = [...el.childNodes].filter((n) => n.nodeType === 3).map((n) => n.data).join('');
      return [el.tagName + ' ' + attrs.join(' ') + ' ' + state + ' ' + own, ...[...el.children].flatMap(look)];
    };
    const picture = () => [...page.querySelectorAll('.expert-group')].sort((a, b) => a.dataset.group.localeCompare(b.dataset.group)).flatMap(look);
    const same = (name) => {
      const shown = picture();
      renderExpert();
      const fresh = picture();
      const at = fresh.findIndex((line, i) => line !== shown[i]);
      say(at < 0 && shown.length === fresh.length, name + ': shows "' + (shown[at] || 'nothing').slice(0, 160) + '" instead of "' + (fresh[at] || 'nothing').slice(0, 160) + '"');
    };
    const gates = [...new Set([...GATING_FLAGS, ...Object.values(EXPERT_COLORS).map((c) => c.gate).filter(Boolean)])];
    const known = new Set(EXPERT_TABS.flatMap((tab) => tab.groups.flatMap((g) => (g.flags || []).map((f) => f.key || f))));
    %s
    let tested = 0;
    let folded = 0;
    for (const key of gates.filter((k) => known.has(k)).sort((a, b) => expertTabIndexOf(a, 'flags') - expertTabIndexOf(b, 'flags'))) {
      // A switch below others that are off is reached by switching those on first.
      for (let up = FLAG_GATES[key]; up; up = FLAG_GATES[up.replace('!', '')]) settings.ui_flags[up.replace('!', '')] = up[0] !== '!';
      jumpToExpertSetting(key, 'flags');
      await sleep(20);
      if (!row(key)) { say(false, key + ' has no row'); continue; }
      for (const way of [1, 2]) {
        const want = !flagState(key);
        const press = row(key).querySelector('input.switch');
        press.click();
        await sleep(20);
        const ask = document.getElementById('confirm-modal');
        if (visible(ask)) { document.getElementById('confirm-ok').click(); await sleep(20); }
        say(flagState(key) === want, key + ' does not switch');
        folded += press.isConnected ? 1 : 0;
        same(key + (want ? ' on' : ' off'));
      }
      tested += 1;
    }
    say(tested > 20, 'only ' + tested + ' switches were tried');
    say(folded > tested * 1.8, 'only ' + folded + ' of ' + tested * 2 + ' presses left the rows where they are');

    // Changed from elsewhere since the menu was drawn: the next fold shows it as well.
    settings.ui_flags = { ...settings.ui_flags, voice: true, voiceAutoStop: true };
    jumpToExpertSetting('voiceAutoStop', 'flags');
    await sleep(20);
    settings.ui_values = { ...(settings.ui_values || {}), voiceMaxMin: 17 };
    settings.ui_flags.voiceSounds = !flagState('voiceSounds');
    row('voiceAutoStop').querySelector('input.switch').click();
    await sleep(20);
    same('a value and a switch changed from elsewhere');
"""


def run(browser, tmp):
    ar_probe = make_ar_probe(browser, tmp)
    failed = ar_probe("scn01", "large movements: fast changes leave nothing behind and take no press",
                      "index", "1000x780", "", BODY % ("true", "scn01"), motion=True)
    failed += ar_probe("scn03", "large movements: after a start into the tray the tiles rise at the first show only",
                       "index", "1000x780", "", TRAY, motion=True)
    failed += ar_probe("scn04", "menus unroll out of their control and roll back in, the gear turns with the settings",
                       "index", "1000x780", "", MENUS, motion=True)
    failed += ar_probe("scn05", "the About dialog keeps its width until the license list has rolled up",
                       "index", "1000x780", "", LICENSES, motion=True)
    failed += ar_probe("scn06", "rows that a switch or a choice shows and hides fold both ways",
                       "index", "1000x780", "", ROWS, motion=True)
    failed += ar_probe("scn12", "a dropped tile glides from the pointer into its cell and leaves no second picture",
                       "index", "1000x780", "", DROP % ("true", "scn12"), motion=True)
    failed += ar_probe("scn13", "with reduced motion a dropped tile is simply in its cell",
                       "index", "1000x780", "", DROP % ("false", "scn13"))

    failed += ar_probe("scn07", "a switch in the expert menu folds its rows and leaves the others alone",
                       "index", "1000x780", "", GATES % ("true", "scn07"), motion=True)
    failed += ar_probe("scn08", "a switch in the expert menu: with reduced motion the rows are simply there",
                       "index", "1000x780", "", GATES % ("false", "scn08"))
    every = "settings.ui_flags = { ...(settings.ui_flags || {}), ...Object.fromEntries(gates.map((k) => [k, true])) };"
    other = ("settings.ui_flags = {}; settings.ui_texts = { ...(settings.ui_texts || {}), voiceEngine: 'whisper', "
             "screenshotFormat: 'jpeg', recQuality: 'lossless', recFormat: 'gif' };")
    failed += ar_probe("scn09", "after each switch the expert menu shows what a new drawing shows, all features on",
                       "index", "1000x780", "", FRESH % ("scn09", every))
    failed += ar_probe("scn10", "after each switch the expert menu shows what a new drawing shows, as shipped",
                       "index", "1000x780", "", FRESH % ("scn10", other))
    return failed + ar_probe("scn02", "large movements: with reduced motion the result is simply there",
                             "index", "1000x780", "", BODY % ("false", "scn02"))
