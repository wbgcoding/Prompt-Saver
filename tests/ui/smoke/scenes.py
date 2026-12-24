"""The large movements leave the page as it was: nothing of an old page, a travelling tile or the
drop folder stays behind, however fast one follows the other, and none of it takes a press. The
second boot runs with reduced motion, where nothing of all this may appear."""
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
    await sleep(600);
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
    await sleep(600);
    say(!left() && !visible(document.getElementById('modal')), 'the closed editor leaves something behind');
    await ed.editPrompt(tile.dataset.id);
    await sleep(600);
    say(!left() && dialog.getAnimations().length === 0, 'the open editor is still held by its movement');
    ed.closeModal();
    await sleep(600);

    const frame = document.querySelector('#settings > .modal');
    document.getElementById('gear').click();
    await sleep(500);
    const pages = ['settings-main', 'settings-expert', 'settings-backup'].map((id) => document.getElementById(id));
    for (const id of ['expert-open', 'expert-back', 'settings-backup-btn', 'expert-back', 'expert-open']) {
      document.getElementById(id).click();
      await sleep(40);
    }
    say(pages[0].inert === MOTION, 'the leaving settings page is ' + (MOTION ? 'within reach' : 'held without motion'));
    await sleep(600);
    say(pages.filter((p) => p.offsetWidth).length === 1 && pages[1].offsetWidth > 0, 'not exactly the expert page is shown');
    say(pages.every((p) => !p.inert && p.style.position === ''), 'a settings page keeps the marks of its movement');
    say(frame.style.position === '' && frame.style.overflowY === '', 'the settings dialog keeps the marks of a movement');
    document.querySelectorAll('#expert-tabs-bar .expert-tab')[2].click();
    await sleep(600);
    say(!left(), 'an old expert tab stays behind');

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


def run(browser, tmp):
    ar_probe = make_ar_probe(browser, tmp)
    failed = ar_probe("scn01", "large movements: fast changes leave nothing behind and take no press",
                      "index", "1000x780", "", BODY % ("true", "scn01"), motion=True)
    return failed + ar_probe("scn02", "large movements: with reduced motion the result is simply there",
                             "index", "1000x780", "", BODY % ("false", "scn02"))
