"""Findings suite, screenshot editor part one: saves, resizes, spotlight, step numbers, nudging and the bottom bar."""
from .arprobe import make_ar_probe
from .findings_snip_common import BA_COMMON, BA_SEED
from .harness import LANG_PRELOADS


def run(browser, tmp):
    failed = 0
    ar_probe = make_ar_probe(browser, tmp)

    failed += ar_probe('ba597a', 'screenshot editor: a failed save keeps the unedited file and says so', 'index', '1000x780', BA_SEED, BA_COMMON + r"""
    if (!(await baOpen('C:/shots/first.png'))) { errs.push('597: the editor did not open'); }
    else {
      RESULTS.save_screenshot_now = () => null;
      RESULTS.delete_screenshot_file = () => true;
      await baTool('pen'); await baDrag(20, 20, 90, 70);
      window.__SMOKE_ARGS__.length = 0;
      document.getElementById('toast').textContent = '';
      document.getElementById('snip-edit-apply').click(); await baAsk('confirm-ok'); await sleep(500);
      if (!callsFor('save_screenshot_now').length) errs.push('597: fixture: Apply did not try to save the edited shot');
      if (callsFor('delete_screenshot_file').length) errs.push('597: the unedited file was deleted although the edited shot was not saved');
      if (!/could not be saved/i.test(document.getElementById('toast').textContent)) errs.push('597: no error toast after the failed save, toast is ' + JSON.stringify(document.getElementById('toast').textContent));
    }
""")
    failed += ar_probe('ba597b', 'screenshot editor: a good save removes the old file only after the new one exists, never the new one itself', 'index', '1000x780', BA_SEED, BA_COMMON + r"""
    if (!(await baOpen('C:/shots/first.png'))) { errs.push('597: the editor did not open'); }
    else {
      RESULTS.save_screenshot_now = () => 'C:/shots/second.png';
      RESULTS.delete_screenshot_file = () => true;
      await baTool('pen'); await baDrag(20, 20, 90, 70);
      window.__SMOKE_ARGS__.length = 0;
      document.getElementById('snip-edit-apply').click(); await baAsk('confirm-ok'); await sleep(500);
      const order = (window.__SMOKE_ARGS__ || []).map(([c]) => c).filter((c) => c === 'save_screenshot_now' || c === 'delete_screenshot_file');
      if (order.join() !== 'save_screenshot_now,delete_screenshot_file') errs.push('597: expected save then delete, got ' + order.join());
      const sv = callsFor('save_screenshot_now')[0];
      if (!sv || sv.replace !== 'C:/shots/first.png') errs.push('705: the edited save must ask to replace the auto-saved file, got ' + JSON.stringify(sv && sv.replace));
      const del = callsFor('delete_screenshot_file')[0];
      if (!del || del.path !== 'C:/shots/first.png') errs.push('597: the wrong file was deleted: ' + JSON.stringify(del));
      // the same name comes back (same second): the old path is the new file, it must stay
      window.__FIRE__('snip-captured', { data_url: captureFixture(), path: 'C:/shots/same.png', name: 'same.png' });
      await sleep(400);
      RESULTS.save_screenshot_now = () => 'C:/shots/same.png';
      await baTool('pen'); await baDrag(20, 20, 90, 70);
      window.__SMOKE_ARGS__.length = 0;
      document.getElementById('snip-edit-apply').click(); await baAsk('confirm-ok'); await sleep(500);
      if (callsFor('delete_screenshot_file').length) errs.push('597: the freshly saved file was deleted because it reused the old name');
    }
""")
    failed += ar_probe('ba86', 'screenshot capture: a failed clipboard write or folder save is told to the user', 'index', '1000x780', BA_SEED, BA_COMMON + r'''
    await bootReady();
    const toastText = () => document.getElementById('toast').textContent;
    const fire = async (extra) => {
      document.getElementById('toast').textContent = '';
      window.__FIRE__('snip-captured', Object.assign({ data_url: captureFixture(), path: '', name: 'x.png' }, extra));
      await sleep(400);
      document.getElementById('snip-edit-close')?.click();
      await sleep(150);
    };
    await fire({});
    if (/clipboard|saved/i.test(toastText())) errs.push('86: a clean capture showed a notice: ' + JSON.stringify(toastText()));
    await fire({ clipboard_failed: true });
    if (!/clipboard could not be written/i.test(toastText())) errs.push('86: no notice for the failed clipboard write, toast is ' + JSON.stringify(toastText()));
    await fire({ save_failed: true });
    if (!/could not be saved to the folder/i.test(toastText())) errs.push('86: no notice for the failed folder save, toast is ' + JSON.stringify(toastText()));
    await fire({ clipboard_failed: true, save_failed: true });
    if (!/clipboard could not be written/i.test(toastText()) || !/saved to the folder/i.test(toastText())) errs.push('86: both failures must be told, toast is ' + JSON.stringify(toastText()));
''')
    failed += ar_probe('ba594', 'screenshot editor: moving, resizing or deleting a finished shape is one undo step of its own', 'index', '1000x780', '', BA_COMMON + r"""
    if (!(await baOpen(''))) { errs.push('594: the editor did not open'); }
    else {
      // rows of the arrow (y 30) and of the rectangle border (y 75), sampled in a small band
      const hasInk = (img, x, y) => { for (let d = -3; d <= 3; d++) { if (!near(img.px(x, y + d), BGC, 30)) return true; } return false; };
      await baTool('arrow'); await baDrag(20, 30, 120, 30);
      await baTool('rect'); await baDrag(20, 75, 120, 105);
      await baTool('arrow');
      let img = await baExport();
      if (!img || !hasInk(img, 60, 30) || !hasInk(img, 60, 75)) errs.push('594: fixture: arrow and rectangle are not both drawn');
      // drag the arrow down by 20
      await baDrag(60, 30, 60, 50);
      img = await baExport();
      if (!hasInk(img, 60, 50) || hasInk(img, 60, 22)) errs.push('594: fixture: the drag did not move the arrow');
      await baUndo();
      img = await baExport();
      if (!hasInk(img, 60, 30)) errs.push('594: undo did not bring the moved arrow back to its place');
      if (hasInk(img, 60, 50)) errs.push('594: the arrow is still at the moved place after undo');
      if (!hasInk(img, 60, 75)) errs.push('594: undo removed the rectangle instead of the move');
      await baRedo();
      img = await baExport();
      if (!hasInk(img, 60, 50) || hasInk(img, 60, 22)) errs.push('594: redo did not move the arrow again');
      if (!hasInk(img, 60, 75)) errs.push('594: redo lost the rectangle');
      // resize the rectangle by its corner handle, then undo
      await baTool('rect');
      await baClick(70, 75);
      await baDrag(120, 105, 160, 112);
      img = await baExport();
      if (!hasInk(img, 140, 112)) errs.push('594: fixture: the rectangle was not resized');
      await baUndo();
      img = await baExport();
      if (hasInk(img, 140, 112)) errs.push('594: undo left the rectangle at its enlarged size');
      if (!hasInk(img, 60, 50)) errs.push('594: undoing the resize also undid the earlier arrow move');
      // delete the rectangle through the right-click menu, then undo
      const pop = await baCtx(60, 75);
      if (!pop) { errs.push('594: fixture: no context menu over the rectangle'); }
      else {
        pop.querySelector('button.danger').click(); await sleep(80);
        img = await baExport();
        if (hasInk(img, 60, 75)) errs.push('594: fixture: Delete did not remove the rectangle');
        await baUndo();
        img = await baExport();
        if (!hasInk(img, 60, 75)) errs.push('594: undo did not bring the deleted rectangle back');
        await baRedo();
        img = await baExport();
        if (hasInk(img, 60, 75)) errs.push('594: redo did not delete the rectangle again');
      }
    }
""")
    failed += ar_probe('ba555', 'screenshot editor: Ctrl+Z while a shape is being dragged waits, the move lands on a shape still in the list', 'index', '1000x780', '', BA_COMMON + r'''
    if (!(await baOpen(''))) { errs.push('555: the editor did not open'); }
    else {
      const hasInk = (img, x, y) => { for (let d = -3; d <= 3; d++) { if (!near(img.px(x, y + d), BGC, 30)) return true; } return false; };
      await baTool('rect'); await baDrag(20, 75, 120, 105);
      let img = await baExport();
      if (!img || !hasInk(img, 60, 75)) errs.push('555: fixture: the rectangle is not drawn');
      const live = document.getElementById('snip-edit-live');
      let a = baPt(60, 75);
      baPtr('pointerdown', a[0], a[1], live);
      a = baPt(60, 85); baPtr('pointermove', a[0], a[1], live);
      baKey('z', { ctrlKey: true }); await sleep(40);
      a = baPt(60, 95); baPtr('pointermove', a[0], a[1], live);
      baPtr('pointerup', a[0], a[1], window);
      await sleep(60);
      img = await baExport();
      if (!hasInk(img, 60, 95)) errs.push('555: the rectangle is gone after Ctrl+Z during its move');
      // one undo brings it back to where it was, the next one removes it: no dead step
      await baUndo();
      img = await baExport();
      if (!hasInk(img, 60, 75) || hasInk(img, 60, 95)) errs.push('555: the first undo did not put the rectangle back');
      await baUndo();
      img = await baExport();
      if (hasInk(img, 60, 75)) errs.push('555: the second undo did not remove the rectangle');
    }
''')
    failed += ar_probe('ba1798', 'screenshot editor: a slow image decode finishing after a newer open does not take the editor over', 'index', '1000x780', '', BA_COMMON + r'''
    await bootReady();
    const slowCv = document.createElement('canvas'); slowCv.width = 300; slowCv.height = 150;
    slowCv.getContext('2d').fillRect(0, 0, 300, 150);
    const slowUrl = slowCv.toDataURL('image/png');
    const RealImage = window.Image;
    const srcSet = Object.getOwnPropertyDescriptor(HTMLImageElement.prototype, 'src').set;
    // the first shot's decode is held back for 600 ms, as a large file would be
    window.Image = function () {
      const i = new RealImage();
      Object.defineProperty(i, 'src', { set(v) { if (v === slowUrl) setTimeout(() => srcSet.call(i, v), 600); else srcSet.call(i, v); } });
      return i;
    };
    window.__FIRE__('snip-captured', { data_url: slowUrl, path: '', name: 'slow.png' });
    await sleep(100);
    window.__FIRE__('snip-captured', { data_url: captureFixture(), path: '', name: 'fast.png' });
    await sleep(1000);
    window.Image = RealImage;
    const cv = document.getElementById('snip-edit-base');
    if (document.getElementById('snip-edit').classList.contains('hidden')) errs.push('1798: the editor did not open');
    else if (cv.width !== BAW) errs.push('1798: the editor shows the slower, older image (' + cv.width + ' wide), expected the newer one (' + BAW + ')');
''')
    failed += ar_probe('ba592a', 'screenshot editor: undoing a committed crop clears the crop box, export is the full image', 'index', '1000x780', '', BA_COMMON + r"""
    if (!(await baOpen(''))) { errs.push('592: the editor did not open'); }
    else {
      await baTool('crop'); await baCropTo(60, 30, 140, 90);
      await sleep(80); // the last edge drag already committed the crop; Enter would now apply the editor
      let img = await baExport();
      if (!img || img.w !== 80 || img.h !== 60) errs.push('592: fixture: the crop did not export 80x60, got ' + (img ? img.w + 'x' + img.h : 'nothing'));
      // each dragged edge is one crop step
      for (let i = 0; i < 4; i++) await baUndo();
      img = await baExport();
      if (!img || img.w !== BAW || img.h !== BAH) errs.push('592: after undo the export is ' + (img ? img.w + 'x' + img.h : 'nothing') + ', expected the full ' + BAW + 'x' + BAH);
      if (!document.getElementById('snip-edit-undo').disabled) errs.push('592: exporting pushed the undone crop back onto the undo stack');
      for (let i = 0; i < 4; i++) await baRedo();
      img = await baExport();
      if (!img || img.w !== 80 || img.h !== 60) errs.push('592: redo did not bring the crop back, export is ' + (img ? img.w + 'x' + img.h : 'nothing'));
    }
""")
    failed += ar_probe('ba592b', 'screenshot editor: a resize keeps the crop box and the exported crop in step', 'index', '1000x780', '', BA_COMMON + r"""
    if (!(await baOpen(''))) { errs.push('592: the editor did not open'); }
    else {
      await baTool('crop'); await baCropTo(100, 60, 180, 110);
      await baScale50();
      const img = await baExport();
      if (!img || img.w !== 40 || img.h !== 25) errs.push('592: after a 50 percent resize the crop should export 40x25, got ' + (img ? img.w + 'x' + img.h : 'nothing'));
    }
""")
    failed += ar_probe('ba596', 'screenshot editor: a resize with the Original locked on keeps every annotation', 'index', '1000x780', '', BA_COMMON + r"""
    if (!(await baOpen(''))) { errs.push('596: the editor did not open'); }
    else {
      const hasInk = (img, x, y) => { for (let d = -3; d <= 3; d++) { if (!near(img.px(x, y + d), BGC, 30)) return true; } return false; };
      await baTool('arrow'); await baDrag(20, 30, 120, 30);
      const orig = document.getElementById('snip-edit-original');
      orig.dispatchEvent(new PointerEvent('pointerdown', { bubbles: true, pointerId: 1 }));
      document.dispatchEvent(new PointerEvent('pointerup', { bubbles: true, pointerId: 1 }));
      await sleep(80);
      if (!orig.classList.contains('active')) errs.push('596: fixture: a tap on Original did not lock it on');
      await baScale50();
      let img = await baExport();
      if (!img || img.w !== 100 || img.h !== 60) errs.push('596: fixture: the export is not 100x60 after the resize');
      else if (!hasInk(img, 50, 15)) errs.push('596: the arrow is gone after resizing while Original was locked on');
      await baUndo();
      img = await baExport();
      if (!img || img.w !== BAW || !hasInk(img, 100, 30)) errs.push('596: undoing the resize did not bring the arrow back at full size');
    }
""")
    failed += ar_probe('ba593', 'screenshot editor: a resize with a crop set does not bake the crop dimming into the image', 'index', '1000x780', '', BA_COMMON + r"""
    if (!(await baOpen(''))) { errs.push('593: the editor did not open'); }
    else {
      await baTool('crop'); await baCropTo(60, 30, 140, 90);
      await sleep(80); // the last edge drag already committed the crop; Enter would now apply the editor
      await baTool('arrow');
      await baScale50();
      await baTool('crop');
      baKey('Escape'); await sleep(80);
      const img = await baExport();
      if (!img || img.w !== 100 || img.h !== 60) errs.push('593: fixture: expected the full 100x60 image, got ' + (img ? img.w + 'x' + img.h : 'nothing'));
      else {
        for (const [x, y] of [[0, 0], [99, 59], [5, 50]]) {
          if (!near(img.px(x, y), BGC, 6)) errs.push('593: pixel ' + x + ',' + y + ' is ' + JSON.stringify(img.px(x, y)) + ', the capture is ' + JSON.stringify(BGC) + ' (the crop dimming was baked in)');
        }
      }
    }
""")
    failed += ar_probe('ba595', 'screenshot editor: step numbers go on counting after a resize', 'index', '1000x780', '', BA_COMMON + r"""
    if (!(await baOpen(''))) { errs.push('595: the editor did not open'); }
    else {
      await baTool('step');
      await baClick(30, 100); await baClick(60, 100); await baClick(90, 100);
      await baScale50();
      const drawn = [];
      const orig = CanvasRenderingContext2D.prototype.fillText;
      CanvasRenderingContext2D.prototype.fillText = function (text) { drawn.push(String(text)); return orig.apply(this, arguments); };
      await baClick(40, 50);
      CanvasRenderingContext2D.prototype.fillText = orig;
      if (drawn.join() !== '4') errs.push('595: the marker placed after the resize reads ' + JSON.stringify(drawn) + ', expected 4');
      // a second resize keeps the count as well
      await baScale50();
      drawn.length = 0;
      CanvasRenderingContext2D.prototype.fillText = function (text) { drawn.push(String(text)); return orig.apply(this, arguments); };
      await baClick(20, 25);
      CanvasRenderingContext2D.prototype.fillText = orig;
      if (drawn.join() !== '5') errs.push('595: after a second resize the next marker reads ' + JSON.stringify(drawn) + ', expected 5');
    }
""")
    failed += ar_probe('ba598', 'screenshot editor: a spotlight offers no Duplicate, so two never dim each other', 'index', '1000x780', '', BA_COMMON + r"""
    if (!(await baOpen(''))) { errs.push('598: the editor did not open'); }
    else {
      await baTool('spotlight'); await baDrag(40, 30, 120, 80);
      let img = await baExport();
      if (!img || near(img.px(5, 5), BGC, 8) || !near(img.px(42, 32), BGC, 8)) errs.push('598: fixture: the spotlight does not dim the outside and keep the inside clear');
      const pop = await baCtx(80, 55);
      if (!pop) { errs.push('598: fixture: no context menu over the spotlight'); }
      else {
        const shown = [...pop.querySelectorAll('button')].filter((b) => !b.classList.contains('hidden') && b.offsetParent !== null);
        if (shown.length !== 1 || !shown[0].classList.contains('danger')) errs.push('598: the spotlight menu offers ' + JSON.stringify(shown.map((b) => b.textContent)) + ', expected only Delete');
      }
      // a rectangle keeps both entries
      document.dispatchEvent(new PointerEvent('pointerdown', { bubbles: true }));
      await baTool('rect'); await baDrag(20, 100, 60, 115);
      const pop2 = await baCtx(40, 100);
      const shown2 = pop2 ? [...pop2.querySelectorAll('button')].filter((b) => b.offsetParent !== null) : [];
      if (shown2.length !== 2) errs.push('598: fixture: a rectangle menu shows ' + shown2.length + ' entries, expected Duplicate and Delete');
    }
""")
    failed += ar_probe('ba599', 'screenshot editor: a capture that arrives while Apply saves keeps its own file and state', 'index', '1000x780', BA_SEED, BA_COMMON + r"""
    if (!(await baOpen('C:/shots/first.png'))) { errs.push('599: the editor did not open'); }
    else {
      let release = null;
      RESULTS.save_screenshot_now = () => new Promise((res) => { release = () => res('C:/shots/e1.png'); });
      RESULTS.delete_screenshot_file = () => true;
      await baTool('pen'); await baDrag(20, 20, 90, 70);
      window.__SMOKE_ARGS__.length = 0;
      document.getElementById('snip-edit-apply').click(); await baAsk('confirm-ok'); await sleep(150);
      // a hotkey capture lands while the re-encode is still running
      window.__FIRE__('snip-captured', { data_url: captureFixture(), path: 'C:/shots/new.png', name: 'new.png' });
      await sleep(400);
      if (!release) { errs.push('599: fixture: the save never started'); }
      else {
        release(); await sleep(300);
        const dels = callsFor('delete_screenshot_file').map((a) => a.path);
        if (dels.includes('C:/shots/new.png')) errs.push('599: the new capture file was deleted: ' + dels.join());
        if (!dels.includes('C:/shots/first.png')) errs.push('599: the replaced unedited file was not removed: ' + dels.join());
        if (document.getElementById('snip-edit').classList.contains('hidden')) errs.push('599: the stale close hid the editor of the new capture');
        // applying the new capture must delete its own file, never the first edit's file
        RESULTS.save_screenshot_now = () => 'C:/shots/e2.png';
        await baTool('pen'); await baDrag(20, 20, 90, 70);
        window.__SMOKE_ARGS__.length = 0;
        document.getElementById('snip-edit-apply').click(); await baAsk('confirm-ok'); await sleep(400);
        const dels2 = callsFor('delete_screenshot_file').map((a) => a.path);
        if (dels2.join() !== 'C:/shots/new.png') errs.push('599: applying the new capture deleted ' + JSON.stringify(dels2) + ', expected only its own file');
      }
    }
""")
    failed += ar_probe('ba600', 'screenshot editor: undoing a delete puts the shape back in its place even after a crop changed the list', 'index', '1000x780', '', BA_COMMON + r"""
    if (!(await baOpen(''))) { errs.push('600: the editor did not open'); }
    else {
      const baText = async (x, y, word) => {
        await baClick(x, y);
        const ti = document.getElementById('snip-edit-text-input');
        ti.value = word;
        ti.dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', bubbles: true, cancelable: true }));
        await sleep(60);
      };
      await baTool('crop'); await baCropTo(10, 10, 190, 110);
      await sleep(80); // the last edge drag already committed the crop; Enter would now apply the editor
      await baTool('text');
      await baText(30, 90, 'AAA'); await baText(120, 90, 'BBB');
      const pop = await baCtx(32, 94);
      const del = pop && pop.querySelector('button.danger');
      if (!del) { errs.push('600: fixture: no delete entry over the first text'); }
      else {
        del.click(); await sleep(80);
        // discarding the crop drops it from the list, every index behind it moves
        await baTool('crop');
        baKey('Escape'); await sleep(80);
        await baUndo(); // the discard is an undo step of its own
        await sleep(60);
        const drawn = [];
        const orig = CanvasRenderingContext2D.prototype.fillText;
        CanvasRenderingContext2D.prototype.fillText = function (text) { drawn.push(String(text)); return orig.apply(this, arguments); };
        await baUndo();
        CanvasRenderingContext2D.prototype.fillText = orig;
        if (drawn.join() !== 'AAA,BBB') errs.push('600: the texts are drawn in the order ' + JSON.stringify(drawn) + ', the restored one must come first');
      }
    }
""")
    failed += ar_probe('ba601', 'screenshot editor: a run of arrow-key nudges is one undo step and redo keeps it', 'index', '1000x780', '', BA_COMMON + r"""
    if (!(await baOpen(''))) { errs.push('601: the editor did not open'); }
    else {
      const hasInk = (img, x, y) => { for (let d = -3; d <= 3; d++) { if (!near(img.px(x + d, y), BGC, 30)) return true; } return false; };
      await baTool('rect'); await baDrag(20, 75, 120, 105);
      let img = await baExport();
      if (!hasInk(img, 20, 90)) errs.push('601: fixture: the rectangle is not drawn');
      baKey('ArrowRight', { shiftKey: true }); baKey('ArrowRight', { shiftKey: true }); await sleep(60);
      img = await baExport();
      if (hasInk(img, 20, 90)) errs.push('601: fixture: the nudges did not move the rectangle');
      await baUndo();
      img = await baExport();
      if (!hasInk(img, 20, 90)) errs.push('601: undo did not take the nudges back');
      if (!hasInk(img, 60, 75)) errs.push('601: undo removed the rectangle, the nudges were more than one step');
      await baRedo();
      img = await baExport();
      if (hasInk(img, 20, 90)) errs.push('601: redo dropped the nudges');
      await baUndo(); await baUndo();
      img = await baExport();
      if (hasInk(img, 60, 75)) errs.push('601: the second undo did not remove the rectangle');
    }
""")
    failed += ar_probe('bl649', 'screenshot editor: a tool starts with the size it was last used at, and a change is saved', 'index', '1000x780', r"""<script>window.__SEED_SETTINGS__ = { ui_texts: { snipToolSizes: '{"pen":{"width":10},"marker":{"width":999},"rect":"junk"}' } };</script>
""", BA_COMMON + r"""
    if (!(await baOpen(''))) { errs.push('649: the editor did not open'); }
    else {
      const widthOf = () => { const i = document.querySelector('#snip-edit-context .snip-edit-field input'); return i ? i.value : '(no field)'; };
      await baTool('pen');
      if (widthOf() !== '10') errs.push('649: pen starts at ' + widthOf() + ', the remembered size is 10');
      await baTool('marker');
      if (widthOf() !== '18') errs.push('649: marker with an out-of-range remembered size starts at ' + widthOf() + ', expected 18');
      await baTool('rect');
      if (widthOf() !== '4') errs.push('649: rect with a broken entry starts at ' + widthOf() + ', expected 4');
      await baTool('line');
      if (widthOf() !== '4') errs.push('649: line with nothing remembered starts at ' + widthOf() + ', expected 4');
      window.__SMOKE_ARGS__ = [];
      document.querySelector('#snip-edit-context .snip-edit-width-btn:last-child').click();
      await sleep(700);
      const saved = (window.__SMOKE_ARGS__ || []).filter(([cmd, a]) => cmd === 'set_ui_text' && a && a.key === 'snipToolSizes');
      const last = saved.length ? saved[saved.length - 1][1].value : '';
      let parsed = null;
      try { parsed = JSON.parse(last); } catch (e) { parsed = null; }
      if (!parsed || !parsed.line || parsed.line.width !== 8) errs.push('649: choosing the large width did not save line width 8: ' + last);
      else if (!parsed.pen || parsed.pen.width !== 10) errs.push('649: saving line dropped the remembered pen size: ' + last);
    }
""")
    failed += ar_probe('bz978', 'screenshot editor: changing the pen size moves nothing, rebuilds nothing and keeps the focus', 'index', '1000x780', '', BA_COMMON + r"""
    // 978: a size change updates the panel where it stands.
    if (!(await baOpen(''))) { errs.push('978: the editor did not open'); }
    else {
      await baTool('pen');
      const panel = document.getElementById('snip-edit-context');
      const field = () => panel.querySelector('.snip-edit-field input');
      const rectOf = (el) => { const r = el.getBoundingClientRect(); return [r.left, r.top, r.width, r.height].map((v) => Math.round(v * 10) / 10).join(',') };
      const before = { panel: rectOf(panel), input: field(), win: [window.innerWidth, window.innerHeight].join('x'), firstChild: panel.firstElementChild };
      const sizeAfter = [];
      const presets = [...panel.querySelectorAll('.snip-edit-width-btn')];
      for (let i = 0; i < 10; i++) {
        if (i % 2 === 0) {
          const b = presets[i % 3];
          b.focus(); b.click(); await sleep(30);
          if (document.activeElement !== b) errs.push('978: clicking a size button moved the focus (round ' + i + ')');
        } else {
          const f = field(); f.focus(); f.value = String(3 + i * 2);
          f.dispatchEvent(new Event('change', { bubbles: true })); await sleep(30);
          if (document.activeElement !== f) errs.push('978: typing a size moved the focus (round ' + i + ')');
        }
        if (field() !== before.input) errs.push('978: the width field was rebuilt in round ' + i);
        if (panel.firstElementChild !== before.firstChild) errs.push('978: the panel content was rebuilt in round ' + i);
        if (rectOf(panel) !== before.panel) errs.push('978: the panel rect changed in round ' + i + ': ' + before.panel + ' -> ' + rectOf(panel));
        sizeAfter.push(field().value);
      }
      if (window.innerWidth + 'x' + window.innerHeight !== before.win) errs.push('978: the window size changed');
      presets[2].click(); await sleep(30);
      if (field().value !== '14') errs.push('978: the large button left the field at ' + field().value + ', expected 14');
      if (!presets[2].classList.contains('sel') || presets[0].classList.contains('sel') || presets[1].classList.contains('sel')) errs.push('978: the selected size button does not follow the large button');
      const f = field(); f.value = '6'; f.dispatchEvent(new Event('change', { bubbles: true })); await sleep(30);
      if (!presets[1].classList.contains('sel') || presets[2].classList.contains('sel')) errs.push('978: typing the medium size does not select the medium button');
      f.value = '9'; f.dispatchEvent(new Event('change', { bubbles: true })); await sleep(30);
      if (presets.some((b) => b.classList.contains('sel'))) errs.push('978: a size between the presets leaves a button selected');
      if (getComputedStyle(panel).contain.indexOf('layout') < 0) errs.push('978: the panel has no layout containment: ' + getComputedStyle(panel).contain);
      if (panel.getBoundingClientRect().width < 240) errs.push('978: the panel is narrower than its minimum width');
    }
""")
    failed += ar_probe('bz979', 'screenshot editor: the text box is narrow, black on white and the committed text lands where it was typed', 'index', '1000x780', '', BA_COMMON + r"""
    // 979: the box wraps the typed text; the committed text sits exactly where the box showed it.
    if (!(await baOpen(''))) { errs.push('979: the editor did not open'); }
    else {
      await baTool('text');
      const base = document.getElementById('snip-edit-base');
      const cr = base.getBoundingClientRect(), z = cr.width / base.width;
      await baClick(60, 50);
      const ti = document.getElementById('snip-edit-text-input');
      if (ti.classList.contains('hidden')) { errs.push('979: the text tool did not open the box'); }
      else {
        ti.value = 'Hi'; ti.dispatchEvent(new Event('input', { bubbles: true })); await sleep(40);
        const cs = getComputedStyle(ti), tr = ti.getBoundingClientRect();
        if (tr.width >= 80) errs.push('979: the box for "Hi" is ' + Math.round(tr.width) + ' px wide, expected under 80');
        // The input shows the text tool's background (white or none, none being transparent), so either is right here.
        if (!['rgb(255, 255, 255)', 'rgba(0, 0, 0, 0)'].includes(cs.backgroundColor) || cs.color !== 'rgb(0, 0, 0)') errs.push('979: the box is ' + cs.color + ' on ' + cs.backgroundColor + ', expected black on white or transparent');
        const fontPx = parseFloat(cs.fontSize);
        if (Math.abs(tr.height - (fontPx * 1.25 + 2)) > 0.6) errs.push('979: the box is ' + tr.height + ' px high, expected ' + (fontPx * 1.25 + 2));
        const boxX = (tr.left + 1 + 4 - cr.left) / z, boxY = (tr.top + 1 - cr.top) / z;
        const drawn = [];
        const orig = CanvasRenderingContext2D.prototype.fillText;
        CanvasRenderingContext2D.prototype.fillText = function (text, x, y) { drawn.push({ text: String(text), x, y }); return orig.apply(this, arguments); };
        ti.dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', bubbles: true, cancelable: true }));
        await sleep(120);
        CanvasRenderingContext2D.prototype.fillText = orig;
        const hit = drawn.filter((d) => d.text === 'Hi').pop();
        if (!hit) errs.push('979: the committed text was not drawn');
        else {
          if (Math.abs(hit.x - boxX) > 1) errs.push('979: the text lands at x ' + hit.x + ', the box showed it at ' + boxX.toFixed(2));
          if (Math.abs(hit.y - boxY) > 1) errs.push('979: the text lands at y ' + hit.y + ', the box showed it at ' + boxY.toFixed(2));
        }
      }
    }
""")
    failed += ar_probe('x53', 'screenshot editor: arrow keys nudge the shape whatever has the focus, the hint stays off the image', 'index', '1000x780', '', BA_COMMON + r"""
    if (!(await baOpen(''))) { errs.push('x53: the editor did not open'); }
    else {
      // leftmost inked column on a row through the rectangle
      const leftEdge = async () => {
        const img = await baExport();
        for (let x = 0; x < BAW; x++) if (!near(img.px(x, 90), BGC, 30)) return x;
        return -1;
      };
      // a real key goes to the focused element, falling back to the body
      const press = (key, extra) => {
        const el = document.activeElement || document.body;
        el.dispatchEvent(new KeyboardEvent('keydown', Object.assign({ key, bubbles: true, cancelable: true }, extra || {})));
      };
      const nudge3 = async (label) => {
        const before = await leftEdge();
        const on = document.activeElement && (document.activeElement.id || document.activeElement.tagName);
        press('ArrowRight'); press('ArrowRight'); press('ArrowRight'); await sleep(60);
        const moved = (await leftEdge()) - before;
        if (moved !== 3) errs.push('x53: ' + label + ': three ArrowRight moved the shape by ' + moved + ' (focus on ' + on + '), expected 3');
      };
      await baTool('rect'); await baDrag(20, 75, 120, 105);
      await nudge3('right after drawing');
      document.querySelector('#snip-edit-tools button[data-tool="rect"]').focus();
      await nudge3('a tool button has the focus');
      document.getElementById('snip-edit-undo').focus();
      await nudge3('the undo button has the focus');
      const ctrl = document.querySelector('#snip-edit-context button');
      if (!ctrl) errs.push('x53: fixture: the context bar has no button');
      else { ctrl.click(); ctrl.focus(); await sleep(60); await nudge3('a context button was clicked'); }
      const sl = document.querySelector('#snip-edit-context input[type=range]');
      if (sl) { sl.focus(); await nudge3('a slider has the focus'); }
      // an existing shape selected with the pointer
      await baTool('pen'); await baTool('rect');
      await baClick(70, 75);
      await nudge3('an existing shape was selected');
      // after undo, selecting again
      await baUndo();
      await baClick(70, 75);
      await nudge3('after undo and selecting again');
      // the hint takes no row of its own: it floats over the bottom edge of the image area and takes no click
      const hintBox = document.getElementById('snip-edit-nudge-hint');
      const hintTxt = hintBox.firstElementChild.getBoundingClientRect();
      const area = document.getElementById('snip-edit-canvas-wrap').getBoundingClientRect();
      const barTop = document.getElementById('snip-edit-apply').parentElement.getBoundingClientRect().top;
      if (hintBox.getBoundingClientRect().height > 0.5) errs.push('x53: the hint reserves a line of ' + hintBox.getBoundingClientRect().height + 'px');
      if (Math.abs(area.bottom - barTop) > 1) errs.push('x53: a gap of ' + (barTop - area.bottom) + 'px between the image area and the bar');
      if (hintTxt.bottom > area.bottom + 0.5 || hintTxt.top < area.top) errs.push('x53: the hint is not inside the image area (' + hintTxt.top + '..' + hintTxt.bottom + ' of ' + area.top + '..' + area.bottom + ')');
      if (getComputedStyle(hintBox.firstElementChild).pointerEvents !== 'none' && getComputedStyle(hintBox).pointerEvents !== 'none') errs.push('x53: the hint takes clicks');
    }
""")
    failed += ar_probe('gfsnip', 'screenshot editor: nudge target after a text move or handle grab, keys owned by a slider, the shape menu and a checkbox', 'index', '1000x780', '', BA_COMMON + r"""
    if (!(await baOpen(''))) { errs.push('gfsnip: the editor did not open'); }
    else {
      const hintOn = () => !document.querySelector('#snip-edit-nudge-hint > *').classList.contains('hidden');
      const press = (el, key, extra) => el.dispatchEvent(new KeyboardEvent('keydown', Object.assign({ key, bubbles: true, cancelable: true }, extra || {})));
      const editorOpen = () => !document.getElementById('snip-edit').classList.contains('hidden');
      // text: drag it, the arrows and F2 keep working on it
      await baTool('text');
      await baClick(30, 90);
      const ti = document.getElementById('snip-edit-text-input');
      ti.value = 'AAA';
      ti.dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', bubbles: true, cancelable: true }));
      await sleep(60);
      await baTool('text');
      await baDrag(32, 94, 62, 94);
      if (!hintOn()) errs.push('gfsnip-text: no nudge hint after dragging a text box');
      press(document.body, 'F2'); await sleep(60);
      if (document.getElementById('snip-edit-text-input').classList.contains('hidden')) errs.push('gfsnip-text: F2 did not reopen the dragged text');
      baKey('Escape'); await sleep(60);
      // a resized shape stays the nudge target and Escape only deselects it
      await baTool('rect'); await baDrag(20, 20, 100, 50);
      await baTool('pen'); await baTool('rect');
      await baClick(60, 20); // select the finished rectangle, its handles show
      await baDrag(100, 50, 120, 60);
      if (!hintOn()) errs.push('gfsnip-handle: no nudge hint after resizing by a handle');
      baKey('Escape'); await sleep(60);
      if (!editorOpen()) errs.push('gfsnip-handle: Escape after a handle resize closed the editor');
      if (hintOn()) errs.push('gfsnip-handle: Escape after a handle resize did not deselect');
      // the spotlight dim slider keeps its arrow keys
      await baTool('spotlight'); await baDrag(40, 70, 90, 110);
      const dim = document.querySelector('#snip-edit-context input[type=range]');
      if (!dim) errs.push('gfsnip-range: fixture: no dim slider');
      else {
        dim.focus();
        if (!press(dim, 'ArrowLeft')) errs.push('gfsnip-range: ArrowLeft on the dim slider was prevented');
      }
      // the shape menu owns every key
      await baTool('rect'); await baDrag(20, 75, 60, 90);
      const pop = await baCtx(40, 82);
      if (!pop) errs.push('gfsnip-menu: fixture: no menu');
      else {
        const inked = async () => { const img = await baExport(); return !near(img.px(40, 75), BGC, 30) || !near(img.px(40, 76), BGC, 30); };
        const had = await inked();
        baKey('z', { ctrlKey: true }); await sleep(60);
        if (!had) errs.push('gfsnip-menu: fixture: the rectangle is not drawn');
        else if (!(await inked()) || !baCtxPop()) errs.push('gfsnip-menu: Ctrl+Z acted while the shape menu was open');
        baKey('Escape'); await sleep(60);
      }
      // a keyboard-focused checkbox keeps Space
      document.getElementById('snip-edit-scale').click(); await sleep(150);
      const cb = document.querySelector('.snip-scale-pop input[type=checkbox]');
      if (!cb) errs.push('gfsnip-space: fixture: no checkbox in the scale popover');
      else {
        cb.focus();
        if (!press(cb, ' ')) errs.push('gfsnip-space: Space on a checkbox was prevented');
        if (document.getElementById('snip-edit-canvas-wrap').classList.contains('panning')) errs.push('gfsnip-space: Space on a checkbox started panning');
      }
    }
""")
    # The bottom bar of the screenshot editor keeps every label down to the smallest window in every language (it wraps to a second line instead), and nothing sits between the image area and it.
    failed += ar_probe('bsnbar96', 'screenshot editor: every bottom button keeps its label, at most two rows, nothing outside the window, no gap above the bar at the minimum window size in every language', 'index', '680x460', BA_SEED + LANG_PRELOADS, BA_COMMON + r"""
    if (!(await baOpen('C:/shots/first.png'))) { errs.push('bsnbar96: the editor did not open'); }
    else {
      const core = await import('./core.js');
      const wc = await import('./windowChrome.js');
      const bar = document.getElementById('snip-edit-apply').parentElement;
      const wrap = document.getElementById('snip-edit-canvas-wrap');
      const ids = ['snip-edit-saveas', 'snip-edit-keep', 'snip-edit-retry', 'snip-edit-apply'];
      for (const code of ['en', 'de', 'es', 'fr', 'it', 'pt', 'pl', 'zh', 'ja', 'nl', 'tr', 'ro']) {
        await core.setLang(code);
        wc.applyI18n();
        await sleep(200);
        const mids = [];
        for (const id of ids) {
          const el = document.getElementById(id);
          if (getComputedStyle(el).display === 'none') { errs.push('bsnbar96 ' + code + ': ' + id + ' is not shown'); continue; }
          const r = el.getBoundingClientRect();
          mids.push((r.top + r.bottom) / 2);
          if (!el.textContent.trim() && !el.querySelector('.snip-edit-act-text')?.textContent.trim()) errs.push('bsnbar96 ' + code + ': ' + id + ' has no label');
          const txt = el.querySelector('.snip-edit-act-text') || el;
          if (getComputedStyle(txt).display === 'none' || txt.getBoundingClientRect().width < 8) errs.push('bsnbar96 ' + code + ': the label of ' + id + ' is hidden');
          if (r.left < -0.5 || r.right > innerWidth + 0.5) errs.push('bsnbar96 ' + code + ': ' + id + ' is outside the window (' + Math.round(r.left) + '..' + Math.round(r.right) + ')');
        }
        // Buttons of different heights share a row with slightly different tops: a new row starts at a jump of more than half a button.
        const rows = mids.sort((a, b) => a - b).filter((m, i, all) => i === 0 || m - all[i - 1] > 12).length;
        if (rows > 2) errs.push('bsnbar96 ' + code + ': the buttons run over ' + rows + ' rows');
        const gap = bar.getBoundingClientRect().top - wrap.getBoundingClientRect().bottom;
        if (Math.abs(gap) > 1) errs.push('bsnbar96 ' + code + ': ' + gap.toFixed(1) + 'px between the image area and the bar');
      }
    }
""")
    failed += ar_probe('ba563a', 'screenshot editor: the image reaches the save and copy commands as raw png bytes with header parameters', 'index', '1000x780', BA_SEED, BA_COMMON + r"""
    await bootReady();
    window.__FIRE__('snip-captured', { data_url: captureFixture(), path: 'C:/shots/Caf\u00e9 1.png', name: 'ba.png', stem: 'Screenshot-Caf\u00e9-2026-01-01_00-00-00' });
    await sleep(400);
    RESULTS.save_screenshot_now = () => 'C:/shots/Caf\u00e9 1.png';
    RESULTS.delete_screenshot_file = () => true;
    await baTool('pen'); await baDrag(20, 20, 90, 70);
    window.__SMOKE_RAW__ = [];
    document.getElementById('snip-edit-apply').click(); await baAsk('confirm-ok'); await sleep(500);
    const raw = (cmd) => (window.__SMOKE_RAW__ || []).filter((r) => r.cmd === cmd);
    const sv = raw('save_screenshot_now');
    if (sv.length !== 1) errs.push('563: expected one raw save, got ' + sv.length);
    else {
      if (sv[0].head.join() !== '137,80,78,71') errs.push('563: the save body does not start with the png signature: ' + sv[0].head.join());
      if (sv[0].size < 50) errs.push('563: the save body is only ' + sv[0].size + ' bytes');
      const h = sv[0].headers;
      if (decodeURIComponent(h['x-stem'] || '') !== 'Screenshot-Caf\u00e9-2026-01-01_00-00-00') errs.push('563: x-stem is ' + JSON.stringify(h['x-stem']));
      if (decodeURIComponent(h['x-replace'] || '') !== 'C:/shots/Caf\u00e9 1.png') errs.push('563: x-replace is ' + JSON.stringify(h['x-replace']));
      if (Object.values(h).some((v) => /[^\x20-\x7e]/.test(v))) errs.push('563: a header value is not plain ASCII: ' + JSON.stringify(h));
      if ('x-format' in h) errs.push('563: an unset format was sent: ' + h['x-format']);
    }
    const cp = raw('copy_image_data');
    if (cp.length !== 1 || cp[0].head.join() !== '137,80,78,71') errs.push('563: the final clipboard copy is not one raw png (' + cp.length + ' calls)');
    else if ('x-transient' in cp[0].headers) errs.push('563: the final copy was marked transient');
    // Save as: the picked format travels in a header.
    window.__FIRE__('snip-captured', { data_url: captureFixture(), path: '', name: 'b.png' });
    await sleep(400);
    RESULTS.save_screenshot_as = () => 'D:/x/out.jpg';
    await baTool('pen'); await baDrag(20, 20, 90, 70);
    window.__SMOKE_RAW__ = [];
    document.getElementById('snip-edit-saveas').click(); await sleep(80); document.querySelector('.snip-save-pop button.current').click(); await sleep(300);
    const sa = raw('save_screenshot_as');
    if (sa.length !== 1 || !sa[0].headers['x-format'] || sa[0].head.join() !== '137,80,78,71') errs.push('563: Save as did not send a raw png with x-format: ' + JSON.stringify(sa));
""")
    failed += ar_probe('ba563b', 'screenshot editor: a 4K screenshot is saved as one raw png body and then copied from that same picture', 'index', '1000x780', BA_SEED, BA_COMMON + r"""
    await bootReady();
    // A screenshot-like 4K image: flat areas, a gradient and some text, so the png is a real size.
    const big = document.createElement('canvas'); big.width = 3840; big.height = 2160;
    const bg = big.getContext('2d');
    const grad = bg.createLinearGradient(0, 0, 3840, 2160); grad.addColorStop(0, '#223355'); grad.addColorStop(1, '#ddeeff');
    bg.fillStyle = grad; bg.fillRect(0, 0, 3840, 2160);
    for (let i = 0; i < 400; i++) { bg.fillStyle = 'hsl(' + (i * 37 % 360) + ',60%,' + (30 + i % 40) + '%)'; bg.fillRect((i * 97) % 3600, (i * 53) % 2000, 200, 120); }
    bg.fillStyle = '#000'; bg.font = '28px sans-serif';
    for (let y = 40; y < 2160; y += 36) bg.fillText('The quick brown fox jumps over the lazy dog ' + y, 40, y);
    window.__FIRE__('snip-captured', { data_url: big.toDataURL('image/png'), path: 'C:/shots/big.png', name: 'big.png', stem: 'Screenshot-big' });
    await until(() => visible(document.getElementById('snip-edit')), 100);
    await sleep(800);
    RESULTS.save_screenshot_now = () => 'C:/shots/big.png';
    RESULTS.delete_screenshot_file = () => true;
    await baTool('pen'); await baDrag(200, 200, 900, 500);
    window.__SMOKE_RAW__ = [];
    document.getElementById('snip-edit-apply').click(); await baAsk('confirm-ok');
    await until(() => (window.__SMOKE_RAW__ || []).some((r) => r.cmd === 'copy_image_data'), 200);
    const raw = (cmd) => (window.__SMOKE_RAW__ || []).filter((r) => r.cmd === cmd);
    const sv = raw('save_screenshot_now'), cp = raw('copy_image_data');
    if (sv.length !== 1) errs.push('563: the 4K save reached the backend ' + sv.length + ' times');
    else {
      if (sv[0].size < 100000) errs.push('563: fixture: the 4K png is only ' + sv[0].size + ' bytes');
      if (sv[0].head.join() !== '137,80,78,71') errs.push('563: the 4K save body is not a png');
    }
    if (cp.length !== 1) errs.push('563: the clipboard copy was made ' + cp.length + ' times');
    else if (sv.length === 1 && cp[0].size !== sv[0].size) errs.push('563: the copy is another encode of the same picture (' + cp[0].size + ' vs ' + sv[0].size + ' bytes)');
""")
    return failed
