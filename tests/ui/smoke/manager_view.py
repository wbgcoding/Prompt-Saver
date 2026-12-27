"""Media manager large view: a click on a tile shows the file big in the same window, with
stepping, the edit and copy actions, delete that moves on, and the way back to the grid."""
from .arprobe import make_ar_probe

# Waits for the manager grid of the kind asked for.
BOOT = r"""
    const tiles = () => document.querySelectorAll('#mm-grid .mm-tile');
    const kindReady = async (k) => {
      await until(() => tiles().length > 0, 200);
      if (k === 'screenshots') window.__FIRE__('manager-kind', 'screenshots');
      await until(() => tiles().length > 0 && tiles()[0].dataset.name.startsWith(k === 'screenshots' ? 'Screenshot' : 'Recording'), 200);
      await sleep(150);
    };
    const viewOpen = () => !document.getElementById('mm-view').classList.contains('hidden');
    const name = () => document.getElementById('mm-view-name').textContent;
    const key = (k, target) => (target || document.activeElement || document.body).dispatchEvent(new KeyboardEvent('keydown', { key: k, bubbles: true, cancelable: true }));
"""


def run(browser, tmp):
    ar_probe = make_ar_probe(browser, tmp)
    failed = 0
    # A click on a screenshot opens the large view in the window, with its picture, position and actions.
    failed += ar_probe('bmv01', 'manager: a click on a screenshot shows it large with its actions', 'manager', '880x600', '', BOOT + r"""
    await kindReady('screenshots');
    const second = tiles()[1].dataset.name;
    tiles()[1].click();
    await until(() => viewOpen(), 40);
    if (!viewOpen()) throw new Error('bmv01: the large view did not open');
    if (name() !== second) errs.push('bmv01: shows ' + name() + ' instead of ' + second);
    await until(() => document.querySelector('#mm-view-stage img'), 40);
    const img = document.querySelector('#mm-view-stage img');
    if (!img || !img.src.startsWith('data:')) errs.push('bmv01: no picture from media_preview_image in the stage');
    if (!callsFor('media_preview_image').some((a) => a.name === second)) errs.push('bmv01: media_preview_image was not asked for ' + second);
    if (!document.getElementById('mm-view-pos').textContent.includes('2')) errs.push('bmv01: position text is ' + document.getElementById('mm-view-pos').textContent);
    if (document.querySelector('.mm-toolbar').offsetParent || document.querySelector('.mm-scroll').offsetParent) errs.push('bmv01: the grid is still visible behind the large view');
    if (!document.getElementById('mm-view-player').classList.contains('hidden')) errs.push('bmv01: a screenshot offers the player button');
    if (callsFor('media_open_in_main').length) errs.push('bmv01: a plain click opened the editor');
    document.getElementById('mm-view-copy').click();
    await sleep(100);
    if (!callsFor('media_copy_image').some((a) => a.name === second)) errs.push('bmv01: Copy did not copy the picture');
    document.getElementById('mm-view-edit').click();
    await sleep(100);
    if (!callsFor('media_open_in_main').some((a) => a.name === second && a.kind === 'screenshots')) errs.push('bmv01: Edit did not open the screenshot in the editor');
    """)
    # Arrow keys step through the files, Escape goes back to the grid with the shown file focused.
    failed += ar_probe('bmv02', 'manager: arrows step through the large view, Escape returns to the grid', 'manager', '880x600', '', BOOT + r"""
    await kindReady('screenshots');
    const names = [...tiles()].map((t) => t.dataset.name);
    tiles()[0].click();
    await until(() => viewOpen(), 40);
    if (!document.getElementById('mm-view-prev').disabled) errs.push('bmv02: Previous is enabled on the first file');
    key('ArrowRight', document.body); await sleep(50);
    key('ArrowRight', document.body); await sleep(50);
    if (name() !== names[2]) errs.push('bmv02: two steps right show ' + name() + ', expected ' + names[2]);
    key('ArrowLeft', document.body); await sleep(50);
    if (name() !== names[1]) errs.push('bmv02: one step back shows ' + name());
    key('Escape', document.body); await sleep(100);
    if (viewOpen()) errs.push('bmv02: Escape did not close the large view');
    if (!document.querySelector('.mm-scroll').offsetParent) errs.push('bmv02: the grid did not come back');
    if (document.activeElement?.dataset?.name !== names[1]) errs.push('bmv02: focus is not on the last shown file');
    if (document.getElementById('mm-view-stage').childElementCount) errs.push('bmv02: the stage still holds content after closing');
    """)
    # A recording in a format the webview plays gets a video element; leaving the view drops its source.
    failed += ar_probe('bmv03', 'manager: a recording plays in the large view and lets go of its file on close', 'manager', '880x600', '', BOOT + r"""
    await kindReady('recordings');
    const mp4 = [...tiles()].find((t) => t.dataset.name.endsWith('.mp4'));
    const mkv = [...tiles()].find((t) => t.dataset.name.endsWith('.mkv'));
    mp4.click();
    await until(() => document.querySelector('#mm-view-stage video'), 40);
    const v = document.querySelector('#mm-view-stage video');
    if (!v) throw new Error('bmv03: no video element for an mp4');
    if (!v.controls) errs.push('bmv03: the video has no controls');
    if (document.getElementById('mm-view-player').classList.contains('hidden')) errs.push('bmv03: no player button for a recording');
    document.getElementById('mm-view-back').click();
    await sleep(100);
    if (v.getAttribute('src')) errs.push('bmv03: the video kept its source after closing');
    mkv.click();
    await until(() => document.querySelector('#mm-view-stage .mm-view-msg'), 40);
    if (!document.querySelector('#mm-view-stage .mm-view-msg button')) errs.push('bmv03: an mkv shows no way to open it in the player');
    """)
    # A missing poster is no sign of a missing ffmpeg, and an unreachable folder is not an empty one.
    failed += ar_probe('bmv13', 'manager: a damaged video shows no ffmpeg note, an unreachable folder keeps its list and says so', 'manager', '880x600',
        '<script>window.IntersectionObserver = class { constructor(cb) { this.cb = cb; this.on = true; }'
        ' observe(t) { setTimeout(() => this.on && this.cb([{ isIntersecting: true, target: t }]), 0); }'
        ' unobserve() {} disconnect() { this.on = false; } };</script>', BOOT + r"""
    const real = window.__TAURI__.core.invoke;
    let gone = false;
    window.__TAURI__.core.invoke = (cmd, args) => {
      if (cmd === 'media_poster') return Promise.resolve(null);
      if (gone && (cmd === 'list_media' || cmd === 'media_list_discarded')) return Promise.reject('folder-unreachable:X:\\recs');
      return real(cmd, args);
    };
    await kindReady('recordings');
    await sleep(400);
    if (!document.getElementById('mm-note').classList.contains('hidden')) errs.push('bmv13: a video without a poster brought up the ffmpeg note');
    const shown = tiles().length;
    gone = true;
    await sleep(2300);
    window.dispatchEvent(new Event('focus'));
    await sleep(300);
    if (tiles().length !== shown) errs.push('bmv13: the list was dropped, ' + tiles().length + ' of ' + shown + ' tiles left');
    window.__FIRE__('manager-kind', 'screenshots');
    await sleep(500);
    const text = document.getElementById('mm-empty-text').textContent;
    if (document.getElementById('mm-empty').classList.contains('hidden') || !text.includes('X:\\recs')) errs.push('bmv13: an unreachable folder reads as: ' + text);
    """)
    # Delete in the large view moves the file away and shows the next one; the last one closes the view.
    failed += ar_probe('bmv04', 'manager: Delete in the large view moves on to the next file', 'manager', '880x600', '', BOOT + r"""
    await kindReady('screenshots');
    const names = [...tiles()].map((t) => t.dataset.name);
    const base = await window.__TAURI__.core.invoke('list_media', { kind: 'screenshots' });
    tiles()[0].click();
    await until(() => viewOpen(), 40);
    window.__MM_FILES__ = base.filter((f) => f.name !== names[0]);
    document.getElementById('mm-view-del').click();
    await until(() => name() === names[1], 60);
    if (!callsFor('media_discard').some((a) => (a.names || []).includes(names[0]))) errs.push('bmv04: Delete did not discard ' + names[0]);
    if (!viewOpen()) errs.push('bmv04: the view closed instead of moving on');
    if (name() !== names[1]) errs.push('bmv04: after Delete it shows ' + name() + ', expected ' + names[1]);
    window.__MM_FILES__ = [];
    document.getElementById('mm-view-del').click();
    await until(() => !viewOpen(), 60);
    if (viewOpen()) errs.push('bmv04: deleting the last file left the view open');
    """)
    # Opening a recording, and stepping to another one, starts playback.
    failed += ar_probe('bmv05', 'manager: a recording starts playing when opened and when stepped to', 'manager', '880x600', '', BOOT + r"""
    let plays = 0;
    HTMLMediaElement.prototype.play = function () { plays++; return Promise.resolve(); };
    await kindReady('recordings');
    const mp4s = [...tiles()].filter((t) => t.dataset.name.endsWith('.mp4'));
    mp4s[0].click();
    await until(() => document.querySelector('#mm-view-stage video'), 40);
    if (plays < 1) errs.push('bmv05: opening an mp4 did not call play()');
    const before = plays;
    document.getElementById('mm-view-next').click();
    await sleep(150);
    const nextName = document.getElementById('mm-view-name').textContent;
    if (!nextName.endsWith('.mp4')) errs.push('bmv05: the next file is ' + nextName + ', not a second mp4');
    if (plays < before + 1) errs.push('bmv05: stepping to a second mp4 did not call play()');
    """)
    # Wheel zooms the picture around the cursor, drag pans it, double click and 0 restore it, stepping resets it.
    failed += ar_probe('bmv06', 'manager: the large view zooms with the wheel, pans, and resets on double click and on stepping', 'manager', '880x600', '', BOOT + r"""
    await kindReady('screenshots');
    tiles()[0].click();
    await until(() => document.querySelector('#mm-view-stage img'), 40);
    const stage = document.getElementById('mm-view-stage');
    const img = () => document.querySelector('#mm-view-stage img');
    const scaleOf = (el) => { const m = /scale\(([0-9.]+)\)/.exec(el.style.transform || ''); return m ? parseFloat(m[1]) : 1; };
    const shift = (el) => { const m = /translate\((-?[0-9.]+)px, (-?[0-9.]+)px\)/.exec(el.style.transform || ''); return m ? [parseFloat(m[1]), parseFloat(m[2])] : [0, 0]; };
    const r = img().getBoundingClientRect();
    const cx = r.left + r.width * 0.75, cy = r.top + r.height * 0.5;
    const wheel = (dy) => img().dispatchEvent(new WheelEvent('wheel', { deltaY: dy, clientX: cx, clientY: cy, bubbles: true, cancelable: true }));
    if (scaleOf(img()) !== 1) errs.push('bmv06: the picture starts zoomed');
    wheel(-300);
    const z1 = scaleOf(img());
    if (!(z1 > 1.2)) errs.push('bmv06: wheel up did not zoom in, scale ' + z1);
    if (!stage.classList.contains('zoomed')) errs.push('bmv06: the stage is not marked zoomed (grab cursor)');
    wheel(-100000);
    if (scaleOf(img()) > 8.0001) errs.push('bmv06: zoom went past 8x: ' + scaleOf(img()));
    if (scaleOf(img()) < 7.9) errs.push('bmv06: zoom did not reach 8x: ' + scaleOf(img()));
    wheel(100);
    if (!(scaleOf(img()) < 8)) errs.push('bmv06: wheel down did not zoom out');
    const before = shift(img());
    const pointer = (type, x, y) => img().dispatchEvent(new PointerEvent(type, { pointerId: 7, button: 0, clientX: x, clientY: y, bubbles: true, cancelable: true }));
    pointer('pointerdown', cx, cy);
    pointer('pointermove', cx - 40, cy - 30);
    pointer('pointermove', cx - 60, cy - 50);
    // A wheel turn in the middle of the drag: the next move goes on from the new zoom.
    wheel(100);
    const mid = shift(img()), midScale = scaleOf(img());
    pointer('pointermove', cx - 64, cy - 50);
    const next = shift(img());
    if (scaleOf(img()) !== midScale) errs.push('bmv06: moving after a wheel turn mid-drag changed the zoom');
    if (Math.abs(next[0] - mid[0]) > 6 || Math.abs(next[1] - mid[1]) > 2) errs.push('bmv06: the picture jumped after a wheel turn mid-drag: ' + mid + ' -> ' + next);
    pointer('pointerup', cx - 64, cy - 50);
    const after = shift(img());
    if (before[0] === after[0] && before[1] === after[1]) errs.push('bmv06: dragging did not move the zoomed picture');
    if (stage.classList.contains('panning')) errs.push('bmv06: the stage still shows the panning cursor after the drag');
    img().dispatchEvent(new MouseEvent('dblclick', { clientX: cx, clientY: cy, bubbles: true, cancelable: true }));
    if (scaleOf(img()) !== 1 || img().style.transform) errs.push('bmv06: double click did not restore fit, transform ' + img().style.transform);
    img().dispatchEvent(new MouseEvent('dblclick', { clientX: cx, clientY: cy, bubbles: true, cancelable: true }));
    if (!(scaleOf(img()) >= 2)) errs.push('bmv06: double click at fit did not zoom in');
    key('0', document.body);
    if (scaleOf(img()) !== 1) errs.push('bmv06: key 0 did not restore fit');
    key('+', document.body);
    if (!(scaleOf(img()) > 1)) errs.push('bmv06: key + did not zoom in');
    key('-', document.body);
    if (scaleOf(img()) !== 1) errs.push('bmv06: key - did not zoom back out to fit');
    wheel(-300);
    if (!(scaleOf(img()) > 1)) errs.push('bmv06: could not zoom again before stepping');
    const here = name();
    key('ArrowRight', document.body);
    await until(() => name() !== here && document.querySelector('#mm-view-stage img'), 60);
    if (scaleOf(img()) !== 1 || img().style.transform) errs.push('bmv06: stepping kept the zoom, transform ' + img().style.transform);
    if (stage.classList.contains('zoomed')) errs.push('bmv06: stepping kept the zoomed cursor');
    wheel(-300);
    key('Escape', document.body);
    await sleep(100);
    tiles()[0].click();
    await until(() => document.querySelector('#mm-view-stage img'), 40);
    if (scaleOf(img()) !== 1) errs.push('bmv06: reopening the view kept the zoom');
    """)
    # A tile shows its date and its size and resolution as two single-line rows with the full text as tooltip.
    failed += ar_probe('bmv07', 'manager: a tile shows two fixed meta lines, single line with a tooltip', 'manager', '880x600', '', BOOT + r"""
    await kindReady('recordings');
    await sleep(600);
    const tile = tiles()[0];
    const rows = tile.querySelectorAll('.mm-meta > .mm-meta-line');
    if (rows.length !== 2) throw new Error('bmv07: expected 2 meta lines, found ' + rows.length);
    for (const row of rows) {
      const cs = getComputedStyle(row);
      if (cs.whiteSpace !== 'nowrap' || cs.textOverflow !== 'ellipsis') errs.push('bmv07: a meta line can wrap: ' + cs.whiteSpace + ' ' + cs.textOverflow);
      if (!row.title || row.title !== row.textContent) errs.push('bmv07: a meta line has no tooltip with its full text');
      if (row.getBoundingClientRect().height > 20) errs.push('bmv07: a meta line is taller than one line');
    }
    if (/\d+\s?[x×]\s?\d+/.test(rows[0].textContent)) errs.push('bmv07: the resolution sits on the date line');
    const shot = [...tiles()].find((t) => /\d+×\d+/.test(t.querySelector('.mm-meta').textContent));
    if (shot && !/\d+×\d+/.test(shot.querySelectorAll('.mm-meta-line')[1].textContent)) errs.push('bmv07: the resolution is not on line 2');
    """)
    # A zoomed video hides its native controls (they would scale off the stage) and shows them again at fit.
    failed += ar_probe('bmv08', 'manager: a zoomed video hides its controls and gets them back at fit', 'manager', '880x600', '', BOOT + r"""
    await kindReady('recordings');
    const mp4 = [...tiles()].find((t) => t.dataset.name.endsWith('.mp4'));
    mp4.click();
    await until(() => document.querySelector('#mm-view-stage video'), 40);
    const vid = () => document.querySelector('#mm-view-stage video');
    const box = () => vid().getBoundingClientRect();
    const cx = box().left + box().width / 2, cy = box().top + 40;
    const wheel = (dy, y) => vid().dispatchEvent(new WheelEvent('wheel', { deltaY: dy, clientX: cx, clientY: y, bubbles: true, cancelable: true }));
    if (!vid().controls) errs.push('bmv08: a video at fit has no controls');
    wheel(-300, box().bottom - 10);
    if (vid().style.transform) errs.push('bmv08: the wheel over the control bar zoomed the video');
    wheel(-300, cy);
    if (!/scale\(/.test(vid().style.transform || '')) errs.push('bmv08: the wheel did not zoom the video');
    if (vid().controls) errs.push('bmv08: a zoomed video still shows its controls');
    key('0', document.body);
    if (vid().style.transform) errs.push('bmv08: key 0 did not restore fit');
    if (!vid().controls) errs.push('bmv08: the controls did not come back at fit');
    wheel(-300, cy);
    if (vid().controls) errs.push('bmv08: controls shown after zooming again');
    vid().dispatchEvent(new MouseEvent('dblclick', { clientX: cx, clientY: cy, bubbles: true, cancelable: true }));
    if (!vid().controls) errs.push('bmv08: double click back to fit left the controls off');
    wheel(-300, cy);
    document.getElementById('mm-view-next').click();
    if (!vid() || !vid().controls) errs.push('bmv08: the next video has no controls after stepping from a zoomed one');
    """)
    # A relist rebuilds the grid: keyboard focus stays on the tile the user was on, or moves to its neighbour.
    failed += ar_probe('bmv09', 'manager: a relist keeps keyboard focus on the grid and on the neighbour of a removed file', 'manager', '880x600', '', BOOT + r"""
    await kindReady('screenshots');
    const base = await window.__TAURI__.core.invoke('list_media', { kind: 'screenshots' });
    const names = () => [...tiles()].map((t) => t.dataset.name);
    const before = names();
    if (before.length < 6) throw new Error('bmv09: fixture has only ' + before.length + ' files');
    const onTile = () => document.activeElement && document.activeElement.classList && document.activeElement.classList.contains('mm-tile') ? document.activeElement.dataset.name : '(' + (document.activeElement ? document.activeElement.tagName : 'none') + ')';
    // (b) Delete on tile 3 of the grid: focus goes to the file now at that place.
    key('Home', document.body);
    key('ArrowRight', document.body);
    key('ArrowRight', document.body);
    if (onTile() !== before[2]) throw new Error('bmv09: setup failed, focus is on ' + onTile());
    window.__MM_FILES__ = base.filter((f) => f.name !== before[2]);
    key('Delete', tiles()[2]);
    await until(() => names().length === before.length - 1, 60);
    await sleep(100);
    if (onTile() !== before[3]) errs.push('bmv09: after deleting tile 3 focus is on ' + onTile() + ', expected ' + before[3]);
    // (c) Delete on the last tile: focus goes to the new last one.
    const last = names().length - 1;
    const now = names();
    key('End', document.body);
    window.__MM_FILES__ = window.__MM_FILES__.filter((f) => f.name !== now[last]);
    key('Delete', tiles()[last]);
    await until(() => names().length === now.length - 1, 60);
    await sleep(100);
    if (onTile() !== now[last - 1]) errs.push('bmv09: after deleting the last tile focus is on ' + onTile() + ', expected ' + now[last - 1]);
    // (a) A relist that changes nothing leaves DOM focus on the same tile.
    const keep = onTile();
    const listed = callsFor('list_media').length;
    await sleep(2300);
    window.dispatchEvent(new Event('focus'));
    await sleep(300);
    if (callsFor('list_media').length <= listed) errs.push('bmv09: the refocus did not relist, the case proves nothing');
    if (onTile() !== keep) errs.push('bmv09: a refocus relist moved focus from ' + keep + ' to ' + onTile());
    // Focus outside the grid stays outside: typing in the search box is not stolen.
    document.getElementById('mm-search').focus();
    document.getElementById('mm-search').value = 'Screenshot';
    document.getElementById('mm-search').dispatchEvent(new Event('input', { bubbles: true }));
    await sleep(100);
    if (document.activeElement !== document.getElementById('mm-search')) errs.push('bmv09: the grid rebuild took focus from the search box');
    """)
    # A window coming back with an unchanged folder keeps every tile and row, so the click that
    # brought it back still lands; a changed folder rebuilds the grid.
    # The poster observer is replaced: it only reports on a rendered frame, which virtual time does
    # not promise, so a tile might never ask.
    failed += ar_probe('bmv10', 'manager: a refocus with an unchanged list keeps tiles and discarded rows', 'manager', '880x600', '<script>window.__STUB_DELAY_MS__ = { media_poster: 6000 };'
        ' window.IntersectionObserver = class { constructor(cb) { this.cb = cb; this.on = true; }'
        ' observe(t) { setTimeout(() => this.on && this.cb([{ isIntersecting: true, target: t }]), 0); }'
        ' unobserve() {} disconnect() { this.on = false; } };</script>', BOOT + r"""
    await kindReady('screenshots');
    const refocus = async () => { await sleep(2300); window.dispatchEvent(new Event('focus')); await sleep(300); };
    const base = await window.__TAURI__.core.invoke('list_media', { kind: 'screenshots' });
    window.__MM_FILES__ = base;
    window.__MM_DISCARDED__ = [{ name: 'Screenshot_gone.png', size: 2048 }];
    const firstName = tiles()[0].dataset.name;
    const asks = () => callsFor('media_poster').filter((a) => a.name === firstName).length;
    const askedBefore = asks();
    await refocus();
    // The rebuilt tile has to have asked, else no answer is on its way to it.
    await until(() => asks() > askedBefore, 80);
    if (asks() <= askedBefore) throw new Error('bmv10: setup failed, the rebuilt tile never asked for its poster');
    await until(() => !document.getElementById('mm-disc').classList.contains('hidden'), 40);
    document.getElementById('mm-disc-head').click();
    const tile = tiles()[0];
    const row = () => document.querySelector('#mm-disc-list li button');
    const button = row();
    if (!button) throw new Error('bmv10: setup failed, no discarded row');
    if (tile.querySelector('.mm-thumb img')) throw new Error('bmv10: setup failed, the poster was not held back');
    const listed = callsFor('list_media').length;
    const discardedListed = callsFor('media_list_discarded').length;
    await refocus();
    if (callsFor('list_media').length <= listed) errs.push('bmv10: the refocus did not fetch the list');
    if (callsFor('media_list_discarded').length <= discardedListed) errs.push('bmv10: the refocus did not fetch the discarded files');
    if (!tile.isConnected) errs.push('bmv10: an unchanged list rebuilt the tiles');
    if (!button.isConnected) errs.push('bmv10: an unchanged list rebuilt the discarded rows');
    await until(() => !!tile.querySelector('.mm-thumb img'), 160);
    if (!tile.isConnected || !tile.querySelector('.mm-thumb img')) errs.push('bmv10: the poster asked for before the refocus never reached its tile');
    window.__MM_FILES__ = base.slice(1);
    await refocus();
    if (tile.isConnected || tiles().length !== base.length - 1) errs.push('bmv10: a changed list did not rebuild the grid');
    """)
    # A second Delete while the move runs must not open the file again: the open handle can make
    # the move fail. A failed move shows the file again.
    failed += ar_probe('bmv11', 'manager: a second Delete in the large view does not reopen the file being moved', 'manager', '880x600', '', BOOT + r"""
    await kindReady('screenshots');
    const first = tiles()[0].dataset.name;
    const content = () => document.querySelector('#mm-view-stage img, #mm-view-stage video');
    tiles()[0].click();
    await until(() => !!content(), 40);
    window.__STUB_RESULTS__.media_discard = () => [[], 0];
    window.__STUB_DELAY_MS__ = { media_discard: 1500 };
    const del = document.getElementById('mm-view-del');
    del.click();
    await sleep(100);
    del.click();
    await sleep(300);
    if (callsFor('media_discard').length !== 1) errs.push('bmv11: ' + callsFor('media_discard').length + ' discard calls for one file');
    if (content()) errs.push('bmv11: the stage loaded the file again while it was being moved');
    await until(() => !!content(), 60);
    if (!content() || name() !== first) errs.push('bmv11: after a failed move the file is not shown again');
    """)
    # The section can switch while the question is open; the delete still goes to the folder asked about.
    failed += ar_probe('bmv12', 'manager: delete forever keeps the section it was asked in', 'manager', '880x600', '<script>window.__MM_DISCARDED__ = [{ name: "Recording_gone.mp4", size: 2048 }];</script>', BOOT + r"""
    await kindReady('recordings');
    await until(() => !document.getElementById('mm-disc').classList.contains('hidden'), 40);
    document.getElementById('mm-disc-head').click();
    document.querySelectorAll('#mm-disc-list li button')[1].click();
    await until(() => visible(document.getElementById('confirm-modal')), 40);
    window.__FIRE__('manager-kind', 'screenshots');
    await sleep(300);
    if (!visible(document.getElementById('confirm-modal'))) throw new Error('bmv12: the question closed on the section switch');
    document.getElementById('confirm-ok').click();
    await until(() => callsFor('media_delete_now').length > 0, 40);
    const sent = callsFor('media_delete_now')[0];
    if (!sent || sent.kind !== 'recordings') errs.push('bmv12: delete forever went to ' + (sent && sent.kind));
    """)
    return failed
